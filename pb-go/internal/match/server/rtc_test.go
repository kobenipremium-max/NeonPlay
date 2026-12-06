package server

import (
	"encoding/json"
	"fmt"
	"net/http/httptest"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/gorilla/websocket"
	"github.com/pion/webrtc/v4"

	"pb-go/internal/match/core"
	"pb-go/internal/proto/matchudp"
	"pb-go/internal/ticket"
)

func intPtrTest(v int) *int { return &v }

type rtcTestClient struct {
	ws      *websocket.Conn
	wsMu    sync.Mutex
	pc      *webrtc.PeerConnection
	dcRel   *webrtc.DataChannel
	dcUnrel *webrtc.DataChannel
	binCh   chan []byte
	pongCh  chan string
	wsBinCh chan []byte
	closed  chan struct{}
}

func dialRTCClient(t *testing.T, wsBase, roomKey string, slot int, tok string) *rtcTestClient {
	t.Helper()
	u := fmt.Sprintf("%s/match?room=%s&slot=%d", wsBase, roomKey, slot)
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
		RTC  bool   `json:"rtc"`
	}
	if err := json.Unmarshal(raw, &ready); err != nil || ready.T != "ready" || ready.Mode != "dedicated" || !ready.RTC {
		t.Fatalf("unexpected ready frame: %s", string(raw))
	}

	se := webrtc.SettingEngine{}
	se.SetNetworkTypes([]webrtc.NetworkType{webrtc.NetworkTypeUDP4})
	se.SetIncludeLoopbackCandidate(true)
	api := webrtc.NewAPI(webrtc.WithSettingEngine(se))
	pc, err := api.NewPeerConnection(webrtc.Configuration{})
	if err != nil {
		t.Fatalf("NewPeerConnection: %v", err)
	}

	dcRel, err := pc.CreateDataChannel("rel", &webrtc.DataChannelInit{
		Negotiated: boolPtr(true),
		ID:         u16Ptr(0),
		Ordered:    boolPtr(true),
	})
	if err != nil {
		t.Fatalf("CreateDataChannel rel: %v", err)
	}
	dcUnrel, err := pc.CreateDataChannel("unrel", &webrtc.DataChannelInit{
		Negotiated:     boolPtr(true),
		ID:             u16Ptr(1),
		Ordered:        boolPtr(false),
		MaxRetransmits: u16Ptr(0),
	})
	if err != nil {
		t.Fatalf("CreateDataChannel unrel: %v", err)
	}

	cl := &rtcTestClient{
		ws:      ws,
		pc:      pc,
		dcRel:   dcRel,
		dcUnrel: dcUnrel,
		binCh:   make(chan []byte, 32),
		pongCh:  make(chan string, 8),
		wsBinCh: make(chan []byte, 32),
		closed:  make(chan struct{}),
	}

	relOpen := make(chan struct{})
	unrelOpen := make(chan struct{})
	var relOnce, unrelOnce sync.Once
	dcRel.OnOpen(func() { relOnce.Do(func() { close(relOpen) }) })
	dcUnrel.OnOpen(func() { unrelOnce.Do(func() { close(unrelOpen) }) })

	onDC := func(msg webrtc.DataChannelMessage) {
		if msg.IsString {
			cl.pongCh <- string(msg.Data)
			return
		}
		cp := append([]byte(nil), msg.Data...)
		cl.binCh <- cp
	}
	dcRel.OnMessage(onDC)
	dcUnrel.OnMessage(onDC)

	pc.OnICECandidate(func(c *webrtc.ICECandidate) {
		if c == nil {
			return
		}
		b, _ := json.Marshal(map[string]any{
			"t":         "rtc_ice",
			"candidate": c.ToJSON(),
		})
		cl.wsMu.Lock()
		_ = ws.WriteMessage(websocket.TextMessage, b)
		cl.wsMu.Unlock()
	})

	answerCh := make(chan string, 1)
	go func() {
		defer close(cl.closed)
		for {
			mt, msg, err := ws.ReadMessage()
			if err != nil {
				return
			}
			if mt == websocket.BinaryMessage {
				cl.wsBinCh <- msg
				continue
			}
			var ctrl struct {
				T   string `json:"t"`
				SDP string `json:"sdp"`
			}
			if json.Unmarshal(msg, &ctrl) == nil && ctrl.T == "rtc_answer" {
				select {
				case answerCh <- ctrl.SDP:
				default:
				}
			}
		}
	}()

	offer, err := pc.CreateOffer(nil)
	if err != nil {
		t.Fatalf("CreateOffer: %v", err)
	}
	if err := pc.SetLocalDescription(offer); err != nil {
		t.Fatalf("SetLocalDescription: %v", err)
	}
	offerPayload, _ := json.Marshal(map[string]any{
		"t":   "rtc_offer",
		"sdp": offer.SDP,
	})
	cl.wsMu.Lock()
	err = ws.WriteMessage(websocket.TextMessage, offerPayload)
	cl.wsMu.Unlock()
	if err != nil {
		t.Fatalf("send rtc_offer: %v", err)
	}

	select {
	case ansSDP := <-answerCh:
		if err := pc.SetRemoteDescription(webrtc.SessionDescription{Type: webrtc.SDPTypeAnswer, SDP: ansSDP}); err != nil {
			t.Fatalf("SetRemoteDescription: %v", err)
		}
	case <-time.After(5 * time.Second):
		t.Fatalf("timed out waiting for rtc_answer on slot %d", slot)
	}

	select {
	case <-relOpen:
	case <-time.After(5 * time.Second):
		t.Fatalf("timed out waiting for rel DC open on slot %d", slot)
	}
	select {
	case <-unrelOpen:
	case <-time.After(5 * time.Second):
		t.Fatalf("timed out waiting for unrel DC open on slot %d", slot)
	}
	return cl
}

func TestDedicatedWebRTCDataChannelRelayAndFallback(t *testing.T) {
	data, err := core.LoadMatchData(filepath.Join("..", "..", "..", "..", "PBLabs", "src", "host", "data", "matchData.json"))
	if err != nil {
		t.Fatalf("LoadMatchData: %v", err)
	}
	secretStr := "00112233445566778899aabbccddeeff"
	sec := ticket.SecretFromEnv(secretStr)
	srv := New(Config{
		TicketSecretRaw: secretStr,
		UDPAddr:         "127.0.0.1:0",
		Data:            data,
	})
	defer func() { _ = srv.Close() }()
	if srv.UDPAddr() == nil {
		t.Fatalf("expected active UDPAddr")
	}

	ts := httptest.NewServer(srv.Handler())
	defer ts.Close()
	wsBase := "ws" + strings.TrimPrefix(ts.URL, "http")

	key := matchudp.RoomKey{UniqueRoomID: (1 << 20) | 77, RoomSeed: (36 << 20) | (1 << 12) | 4}
	roomKey := RoomKeyString(key.UniqueRoomID, key.RoomSeed)
	tok0 := ticket.MintSignalTicket(sec, roomKey, 0, 2001, ticket.SignalTTL, time.Now())
	tok1 := ticket.MintSignalTicket(sec, roomKey, 1, 2002, ticket.SignalTTL, time.Now())

	c0 := dialRTCClient(t, wsBase, roomKey, 0, tok0)
	defer func() {
		_ = c0.pc.Close()
		_ = c0.ws.Close()
	}()
	c1 := dialRTCClient(t, wsBase, roomKey, 1, tok1)
	defer func() {
		_ = c1.pc.Close()
		_ = c1.ws.Close()
	}()

	// Wait briefly until server side DataChannel OnOpen completes for both slots.
	deadline := time.Now().Add(3 * time.Second)
	for time.Now().Before(deadline) {
		if err := c0.dcUnrel.SendText(`{"t":"ping","t0":42.5}`); err == nil {
			select {
			case p := <-c0.pongCh:
				if strings.Contains(p, `"pong"`) && strings.Contains(p, "42.5") {
					goto pingOK
				}
			case <-time.After(100 * time.Millisecond):
			}
		}
		time.Sleep(25 * time.Millisecond)
	}
	t.Fatalf("timed out waiting for UDP ping/pong on DataChannel")
pingOK:

	a0, a1 := 2001&0xff, 2002&0xff
	ls := 0
	w := &core.WeaponsLoadout{Primary: 103004, Secondary: 601002003, Melee: 702001001}
	srv.RespawnSyncDirect(core.RespawnSyncIn{
		UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed,
		StartTick: time.Now().UnixMilli() - 1000, Type: 0, Round: 1, Slot: 0, RespawnCount: 1,
		AccountID: &a0, CharaID: intPtrTest(602002), Weapons: w, LeaderSlot: &ls,
	})
	srv.RespawnSyncDirect(core.RespawnSyncIn{
		UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed,
		StartTick: time.Now().UnixMilli() - 1000, Type: 0, Round: 1, Slot: 1, RespawnCount: 1,
		AccountID: &a1, CharaID: intPtrTest(602002), Weapons: w, LeaderSlot: &ls,
	})

	// Send OP_REGISTER on reliable UDP DataChannel -> expect OP_CONNECT on UDP DataChannel.
	if err := c0.dcRel.Send(matchudp.BuildHandshake(matchudp.OpRegister, 0, uint8(a0), key)); err != nil {
		t.Fatalf("c0 dcRel Send REGISTER: %v", err)
	}
	if err := c1.dcRel.Send(matchudp.BuildHandshake(matchudp.OpRegister, 1, uint8(a1), key)); err != nil {
		t.Fatalf("c1 dcRel Send REGISTER: %v", err)
	}

	for i, cl := range []*rtcTestClient{c0, c1} {
		select {
		case dg := <-cl.binCh:
			if len(dg) == 0 || dg[0] != matchudp.OpConnect {
				t.Fatalf("client %d expected OP_CONNECT over UDP DC, got %x", i, dg)
			}
		case <-time.After(3 * time.Second):
			t.Fatalf("client %d timed out waiting for OP_CONNECT over UDP DC", i)
		}
	}

	// Send unreliable movement on dcUnrel -> relayed over UDP to c1.
	hp := uint16(100)
	moveAct := matchudp.EncodeUserAction(0, matchudp.ActionOut{
		PosRot: &matchudp.PosRot{X: 7.5, Y: 1.5, Z: -14.0, Yaw: 0.5, Pitch: 0.1},
		HP:     &hp,
	})
	movePkt := matchudp.BuildGameData(matchudp.MatchHeader{Slot: 0, Time: 0.5, Respawn: 1, AccountID: uint8(a0)}, moveAct, key, nil)
	if err := c0.dcUnrel.Send(movePkt); err != nil {
		t.Fatalf("c0 dcUnrel Send move: %v", err)
	}
	select {
	case dg := <-c1.binCh:
		h, dec, ok := matchudp.DecodeServerGameData(dg)
		if !ok || h.Opcode != matchudp.OpPVE {
			t.Fatalf("expected decoded PVE over UDP DC, ok=%v op=%d", ok, h.Opcode)
		}
		acts := matchudp.DecodeActions(dec)
		if len(acts) == 0 || acts[0].PosRot == nil || acts[0].PosRot.X != 7.5 {
			t.Fatalf("unexpected relayed action over UDP DC: %+v", acts)
		}
	case <-time.After(3 * time.Second):
		t.Fatalf("c1 timed out waiting for UDP relayed PVE")
	}

	// Drop c1's WebRTC PeerConnection -> verify c1 seamlessly receives fallback traffic over WebSocket!
	_ = c1.pc.Close()
	deadline = time.Now().Add(2 * time.Second)
	fallbackVerified := false
	for time.Now().Before(deadline) && !fallbackVerified {
		movePkt2 := matchudp.BuildGameData(matchudp.MatchHeader{Slot: 0, Time: 0.8, Respawn: 1, AccountID: uint8(a0)}, moveAct, key, nil)
		_ = c0.dcUnrel.Send(movePkt2)
		select {
		case dg := <-c1.wsBinCh:
			if len(dg) > 0 && dg[0] == matchudp.OpPVE {
				fallbackVerified = true
			}
		case <-time.After(60 * time.Millisecond):
		}
	}
	if !fallbackVerified {
		t.Fatalf("expected fallback WS relay after closing c1 PeerConnection")
	}
}

func TestConcurrentRoomsRaceFree(t *testing.T) {
	secretStr := "00112233445566778899aabbccddeeff"
	sec := ticket.SecretFromEnv(secretStr)
	srv := New(Config{TicketSecretRaw: secretStr})
	defer func() { _ = srv.Close() }()

	ts := httptest.NewServer(srv.Handler())
	defer ts.Close()
	wsBase := "ws" + strings.TrimPrefix(ts.URL, "http")

	const numRooms = 12
	var wg sync.WaitGroup
	wg.Add(numRooms)
	for rIdx := 0; rIdx < numRooms; rIdx++ {
		go func(idx int) {
			defer wg.Done()
			key := matchudp.RoomKey{UniqueRoomID: uint32((1 << 20) | (idx + 1)), RoomSeed: uint32((36 << 20) | (1 << 12) | idx)}
			roomKey := RoomKeyString(key.UniqueRoomID, key.RoomSeed)
			a0 := (100 + idx*2) & 0xff
			a1 := (101 + idx*2) & 0xff
			tok0 := ticket.MintSignalTicket(sec, roomKey, 0, int64(a0), ticket.SignalTTL, time.Now())
			tok1 := ticket.MintSignalTicket(sec, roomKey, 1, int64(a1), ticket.SignalTTL, time.Now())

			c0 := dialMatchClient(t, wsBase, roomKey, 0, tok0)
			c1 := dialMatchClient(t, wsBase, roomKey, 1, tok1)

			ls := 0
			srv.RespawnSyncDirect(core.RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: time.Now().UnixMilli() - 1000, Type: 0, Round: 1, Slot: 0, RespawnCount: 1, AccountID: &a0, LeaderSlot: &ls})
			srv.RespawnSyncDirect(core.RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: time.Now().UnixMilli() - 1000, Type: 0, Round: 1, Slot: 1, RespawnCount: 1, AccountID: &a1, LeaderSlot: &ls})

			_ = c0.WriteMessage(websocket.BinaryMessage, matchudp.BuildHandshake(matchudp.OpRegister, 0, uint8(a0), key))
			_ = c1.WriteMessage(websocket.BinaryMessage, matchudp.BuildHandshake(matchudp.OpRegister, 1, uint8(a1), key))

			hp := uint16(100)
			act := matchudp.EncodeUserAction(0, matchudp.ActionOut{PosRot: &matchudp.PosRot{X: float32(idx), Y: 1, Z: 2}, HP: &hp})
			for tick := 0; tick < 8; tick++ {
				pkt := matchudp.BuildGameData(matchudp.MatchHeader{Slot: 0, Time: float32(tick) * 0.03, Respawn: 1, AccountID: uint8(a0)}, act, key, nil)
				_ = c0.WriteMessage(websocket.BinaryMessage, pkt)
			}
			// Abruptly end room while reader/writer pumps are active to exercise panic-free teardown.
			srv.EndRoomDirect(key.UniqueRoomID, key.RoomSeed)
			_ = c0.Close()
			_ = c1.Close()
		}(rIdx)
	}
	wg.Wait()
}
