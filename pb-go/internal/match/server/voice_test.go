package server

import (
	"encoding/json"
	"fmt"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/gorilla/websocket"

	"pb-go/internal/ticket"
)

type testVoiceClient struct {
	ws *websocket.Conn
	rx chan []byte
}

func dialVoiceClient(t *testing.T, wsBase, roomKey string, slot int, tok string) *testVoiceClient {
	t.Helper()
	u := fmt.Sprintf("%s/voice?room=%s&slot=%d", wsBase, roomKey, slot)
	ws, _, err := websocket.DefaultDialer.Dial(u, nil)
	if err != nil {
		t.Fatalf("dial %s: %v", u, err)
	}
	authBytes, _ := json.Marshal(map[string]string{"t": "auth", "ticket": tok})
	if err := ws.WriteMessage(websocket.TextMessage, authBytes); err != nil {
		t.Fatalf("send auth: %v", err)
	}
	mt, raw, err := ws.ReadMessage()
	if err != nil || mt != websocket.TextMessage {
		t.Fatalf("expected ready text frame, got mt=%d err=%v", mt, err)
	}
	var ready struct {
		T    string `json:"t"`
		Mode string `json:"mode"`
		Slot int    `json:"slot"`
	}
	if err := json.Unmarshal(raw, &ready); err != nil || ready.T != "ready" || ready.Mode != "voice" || ready.Slot != slot {
		t.Fatalf("unexpected ready frame: %s", string(raw))
	}
	rx := make(chan []byte, 32)
	go func() {
		for {
			mt, data, err := ws.ReadMessage()
			if err != nil {
				close(rx)
				return
			}
			if mt == websocket.BinaryMessage {
				cp := make([]byte, len(data))
				copy(cp, data)
				rx <- cp
			}
		}
	}()
	return &testVoiceClient{ws: ws, rx: rx}
}

func makeVoicePacket(flags byte, claimedSlot byte, seq uint16, payloadBytes int) []byte {
	pkt := make([]byte, voiceHeaderBytes+payloadBytes)
	pkt[0] = flags
	pkt[1] = claimedSlot
	pkt[2] = byte(seq)
	pkt[3] = byte(seq >> 8)
	pkt[7] = 1
	return pkt
}

func readVoiceMsg(t *testing.T, c *testVoiceClient, wait time.Duration) []byte {
	t.Helper()
	select {
	case data, ok := <-c.rx:
		if !ok {
			t.Fatalf("voice connection closed unexpectedly")
		}
		return data
	case <-time.After(wait):
		t.Fatalf("timed out waiting for voice packet")
		return nil
	}
}

func expectNoVoiceMsg(t *testing.T, c *testVoiceClient, wait time.Duration) {
	t.Helper()
	select {
	case data, ok := <-c.rx:
		if ok {
			t.Fatalf("expected no voice packet, got len=%d flags=0x%02x", len(data), data[0])
		}
	case <-time.After(wait):
	}
}

func TestVoiceRelay(t *testing.T) {
	secretStr := "00112233445566778899aabbccddeeff"
	sec := ticket.SecretFromEnv(secretStr)
	srv := New(Config{TicketSecretRaw: secretStr})
	ts := httptest.NewServer(srv.Handler())
	defer ts.Close()

	wsBase := "ws" + strings.TrimPrefix(ts.URL, "http")
	roomKey := "100007-2401004"

	// 1. Bad ticket rejected with close 4005.
	badConn, _, err := websocket.DefaultDialer.Dial(fmt.Sprintf("%s/voice?room=%s&slot=0", wsBase, roomKey), nil)
	if err != nil {
		t.Fatalf("dial bad client: %v", err)
	}
	_ = badConn.WriteMessage(websocket.TextMessage, []byte(`{"t":"auth","ticket":"bad.sig"}`))
	_, _, badErr := badConn.ReadMessage()
	if badErr == nil || !websocket.IsCloseError(badErr, 4005) {
		t.Fatalf("expected close 4005 on bad ticket, got %v", badErr)
	}
	_ = badConn.Close()

	tok0 := ticket.MintSignalTicket(sec, roomKey, 0, 1001, ticket.SignalTTL, time.Now())
	tok1 := ticket.MintSignalTicket(sec, roomKey, 1, 1002, ticket.SignalTTL, time.Now())
	tok2 := ticket.MintSignalTicket(sec, roomKey, 2, 1003, ticket.SignalTTL, time.Now())

	c0 := dialVoiceClient(t, wsBase, roomKey, 0, tok0)
	defer c0.ws.Close()
	c1 := dialVoiceClient(t, wsBase, roomKey, 1, tok1)
	defer c1.ws.Close()
	c2 := dialVoiceClient(t, wsBase, roomKey, 2, tok2)
	defer c2.ws.Close()

	// 2. Team-only packet from slot 0 (Red = team 0) must reach slot 2 (Red), overwrite spoofed slot 99 -> 0,
	//    and MUST NOT reach slot 1 (Blue) or echo back to slot 0.
	teamPkt := makeVoicePacket(voiceVersion1, 99, 1, 160)
	if err := c0.ws.WriteMessage(websocket.BinaryMessage, teamPkt); err != nil {
		t.Fatalf("write team voice packet: %v", err)
	}

	rx := readVoiceMsg(t, c2, time.Second)
	if len(rx) != voiceHeaderBytes+160 || rx[1] != 0 || rx[2] != 1 {
		t.Fatalf("unexpected relayed team packet: len=%d slot=%d seq0=%d", len(rx), rx[1], rx[2])
	}
	expectNoVoiceMsg(t, c1, 80*time.Millisecond)
	expectNoVoiceMsg(t, c0, 40*time.Millisecond)

	// 3. All-room packet (voiceFlagAll) from slot 0 reaches BOTH slot 2 and slot 1.
	allPkt := makeVoicePacket(voiceVersion1|voiceFlagAll, 0, 2, 160)
	if err := c0.ws.WriteMessage(websocket.BinaryMessage, allPkt); err != nil {
		t.Fatalf("write all voice packet: %v", err)
	}
	for _, client := range []*testVoiceClient{c1, c2} {
		rx := readVoiceMsg(t, client, time.Second)
		if rx[1] != 0 || rx[2] != 2 || (rx[0]&voiceFlagAll) == 0 {
			t.Fatalf("expected relayed ALL packet, got len=%d flags=0x%02x slot=%d seq=%d", len(rx), rx[0], rx[1], rx[2])
		}
	}

	// 4. Oversized packet (> maxVoiceFrameBytes) within ReadLimit (+64) must be ignored without dropping connection,
	//    followed by valid packet still working.
	oversize := makeVoicePacket(voiceVersion1|voiceFlagAll, 0, 3, maxVoiceFrameBytes-voiceHeaderBytes+16)
	if err := c0.ws.WriteMessage(websocket.BinaryMessage, oversize); err != nil {
		t.Fatalf("write oversize packet: %v", err)
	}
	expectNoVoiceMsg(t, c2, 60*time.Millisecond)

	validAfter := makeVoicePacket(voiceVersion1, 0, 4, 160)
	if err := c0.ws.WriteMessage(websocket.BinaryMessage, validAfter); err != nil {
		t.Fatalf("write valid packet after oversize: %v", err)
	}
	rxAfter := readVoiceMsg(t, c2, time.Second)
	if rxAfter[2] != 4 {
		t.Fatalf("expected valid seq=4 packet after oversize, got seq=%d", rxAfter[2])
	}

	// 5. Disconnect sends end-of-talk frame (voiceFlagEnd) to remaining peers.
	_ = c0.ws.Close()
	for _, client := range []*testVoiceClient{c1, c2} {
		endRx := readVoiceMsg(t, client, time.Second)
		if len(endRx) != voiceHeaderBytes || endRx[1] != 0 || (endRx[0]&voiceFlagEnd) == 0 {
			t.Fatalf("expected end-of-talk frame on disconnect, got rx=%x", endRx)
		}
	}
}
