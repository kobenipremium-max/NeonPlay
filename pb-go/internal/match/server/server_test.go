package server

import (
	"bytes"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/gorilla/websocket"

	"pb-go/internal/match/core"
	"pb-go/internal/proto/matchudp"
	"pb-go/internal/ticket"
)

func dialMatchClient(t *testing.T, wsBase, roomKey string, slot int, tok string) *websocket.Conn {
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
	}
	if err := json.Unmarshal(raw, &ready); err != nil || ready.T != "ready" || ready.Mode != "dedicated" {
		t.Fatalf("unexpected ready frame: %s", string(raw))
	}
	return ws
}

func TestDedicatedMatchE2E(t *testing.T) {
	data, err := core.LoadMatchData(filepath.Join("..", "..", "..", "..", "PBLabs", "src", "host", "data", "matchData.json"))
	if err != nil {
		t.Fatalf("LoadMatchData: %v", err)
	}
	secretStr := "00112233445566778899aabbccddeeff"
	sec := ticket.SecretFromEnv(secretStr)
	srv := New(Config{TicketSecretRaw: secretStr, Data: data})
	ts := httptest.NewServer(srv.Handler())
	defer ts.Close()

	wsBase := "ws" + strings.TrimPrefix(ts.URL, "http")
	key := matchudp.RoomKey{UniqueRoomID: (1 << 20) | 7, RoomSeed: (36 << 20) | (1 << 12) | 4}
	roomKey := RoomKeyString(key.UniqueRoomID, key.RoomSeed)

	tok0 := ticket.MintSignalTicket(sec, roomKey, 0, 1001, ticket.SignalTTL, time.Now())
	tok1 := ticket.MintSignalTicket(sec, roomKey, 1, 1002, ticket.SignalTTL, time.Now())

	// Bad ticket must be rejected with close 4005
	badConn, _, err := websocket.DefaultDialer.Dial(fmt.Sprintf("%s/match?room=%s&slot=2", wsBase, roomKey), nil)
	if err != nil {
		t.Fatalf("dial bad client: %v", err)
	}
	_ = badConn.WriteMessage(websocket.TextMessage, []byte(`{"t":"auth","ticket":"bad.sig"}`))
	_, _, badErr := badConn.ReadMessage()
	if badErr == nil || !websocket.IsCloseError(badErr, 4005) {
		t.Fatalf("expected close 4005 on bad ticket, got %v", badErr)
	}
	_ = badConn.Close()

	c0 := dialMatchClient(t, wsBase, roomKey, 0, tok0)
	defer c0.Close()
	c1 := dialMatchClient(t, wsBase, roomKey, 1, tok1)
	defer c1.Close()

	// Test ping/pong RTT telemetry frame
	_ = c0.WriteMessage(websocket.TextMessage, []byte(`{"t":"ping","t0":1234.5}`))
	mt, pongRaw, err := c0.ReadMessage()
	if err != nil || mt != websocket.TextMessage || !strings.Contains(string(pongRaw), `"pong"`) {
		t.Fatalf("expected pong text frame, got mt=%d raw=%s err=%v", mt, string(pongRaw), err)
	}

	// Internal RespawnSync for both slots (matching low byte of playerId: 1001&0xff = 233, 1002&0xff = 234)
	postInternal := func(path string, body any) {
		b, _ := json.Marshal(body)
		req, _ := http.NewRequest(http.MethodPost, ts.URL+path, bytes.NewReader(b))
		req.Header.Set("X-PB-Node", secretStr)
		req.Header.Set("Content-Type", "application/json")
		resp, err := http.DefaultClient.Do(req)
		if err != nil || resp.StatusCode != 200 {
			t.Fatalf("POST %s failed: resp=%v err=%v", path, resp, err)
		}
		_ = resp.Body.Close()
	}
	a0, a1 := 1001&0xff, 1002&0xff
	ls := 0
	w := &core.WeaponsLoadout{Primary: 103004, Secondary: 601002003, Melee: 702001001}
	postInternal("/internal/respawn", core.RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: time.Now().UnixMilli() - 1000, Type: 0, Round: 1, Slot: 0, RespawnCount: 1, AccountID: &a0, CharaID: intPtr(602002), Weapons: w, LeaderSlot: &ls})
	postInternal("/internal/respawn", core.RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: time.Now().UnixMilli() - 1000, Type: 0, Round: 1, Slot: 1, RespawnCount: 1, AccountID: &a1, CharaID: intPtr(602002), Weapons: w, LeaderSlot: &ls})

	// Register 65 -> Connect 66
	_ = c0.WriteMessage(websocket.BinaryMessage, matchudp.BuildHandshake(matchudp.OpRegister, 0, uint8(a0), key))
	_ = c1.WriteMessage(websocket.BinaryMessage, matchudp.BuildHandshake(matchudp.OpRegister, 1, uint8(a1), key))

	for i, conn := range []*websocket.Conn{c0, c1} {
		mt, dg, err := conn.ReadMessage()
		if err != nil || mt != websocket.BinaryMessage || dg[0] != matchudp.OpConnect {
			t.Fatalf("client %d expected CONNECT (66), got mt=%d dg=%x err=%v", i, mt, dg, err)
		}
	}

	// Client 0 sends movement + hit on slot 1 (damage 33) -> Client 1 receives PVE 4
	hp := uint16(100)
	actBytes := matchudp.EncodeUserAction(0, matchudp.ActionOut{
		PosRot: &matchudp.PosRot{X: 12.5, Y: 1.75, Z: -30.25, Yaw: 1.2, Pitch: -0.3},
		HP:     &hp,
		Hits:   []matchudp.HitInfo{{Start: [3]float32{0, 1.5, 0}, End: [3]float32{1, 1.5, 0}, VictimSlot: 1, Damage: 33, Part: 1, ObjectType: 1, WeaponID: 103004}},
	})
	pvp := matchudp.BuildGameData(matchudp.MatchHeader{Slot: 0, Time: 1.25, Respawn: 1, AccountID: uint8(a0)}, actBytes, key, nil)
	if err := c0.WriteMessage(websocket.BinaryMessage, pvp); err != nil {
		t.Fatalf("send pvp: %v", err)
	}

	mt, relayed, err := c1.ReadMessage()
	if err != nil || mt != websocket.BinaryMessage {
		t.Fatalf("client 1 expected PVE binary, got mt=%d err=%v", mt, err)
	}
	h, decActs, ok := matchudp.DecodeServerGameData(relayed)
	if !ok || h.Opcode != matchudp.OpPVE {
		t.Fatalf("DecodeServerGameData failed: ok=%v op=%d", ok, h.Opcode)
	}
	acts := matchudp.DecodeActions(decActs)
	if len(acts) < 2 || acts[0].PosRot == nil || acts[0].PosRot.X != 12.5 {
		t.Fatalf("unexpected relayed posRot: %+v", acts)
	}
	var hp1 *uint16
	for _, a := range acts {
		if a.Slot == 1 && a.HP != nil && a.PosRot == nil {
			hp1 = a.HP
		}
	}
	if hp1 == nil || *hp1 != 67 {
		t.Fatalf("expected victim slot 1 hp=67, got %+v", acts)
	}

	// Internal kick closes slot 1 with 4003
	postInternal("/internal/kick", map[string]any{"key": roomKey, "slot": 1})
	_, _, kickErr := c1.ReadMessage()
	if kickErr == nil || !websocket.IsCloseError(kickErr, 4003) {
		t.Fatalf("expected close 4003 after kick, got %v", kickErr)
	}

	// Internal end closes remaining room peer (slot 0) with 1001
	postInternal("/internal/end", map[string]any{"uniqueRoomId": key.UniqueRoomID, "roomSeed": key.RoomSeed})
	_, _, endErr := c0.ReadMessage()
	if endErr == nil || !websocket.IsCloseError(endErr, 1001) {
		t.Fatalf("expected close 1001 after end, got %v", endErr)
	}
}

func TestDisconnectSlotDoesNotBlockReconnect(t *testing.T) {
	data, err := core.LoadMatchData(filepath.Join("..", "..", "..", "..", "PBLabs", "src", "host", "data", "matchData.json"))
	if err != nil {
		t.Fatalf("LoadMatchData: %v", err)
	}
	secretStr := "00112233445566778899aabbccddeeff"
	sec := ticket.SecretFromEnv(secretStr)
	srv := New(Config{TicketSecretRaw: secretStr, Data: data})
	ts := httptest.NewServer(srv.Handler())
	defer ts.Close()

	wsBase := "ws" + strings.TrimPrefix(ts.URL, "http")
	key := matchudp.RoomKey{UniqueRoomID: (1 << 20) | 9, RoomSeed: (36 << 20) | (1 << 12) | 4}
	roomKey := RoomKeyString(key.UniqueRoomID, key.RoomSeed)
	tok := ticket.MintSignalTicket(sec, roomKey, 0, 1001, ticket.SignalTTL, time.Now())

	c0 := dialMatchClient(t, wsBase, roomKey, 0, tok)
	srv.DisconnectSlotDirect(roomKey, 0)
	_, _, err = c0.ReadMessage()
	if err == nil || !websocket.IsCloseError(err, 1001) {
		t.Fatalf("expected close 1001 after DisconnectSlotDirect, got %v", err)
	}
	_ = c0.Close()

	// Immediate rematch/reconnect on the same room/slot must succeed (not 4003 KICKED)
	c1 := dialMatchClient(t, wsBase, roomKey, 0, tok)
	_ = c1.Close()
}

func TestEndRoomClearsBlockedSlots(t *testing.T) {
	data, err := core.LoadMatchData(filepath.Join("..", "..", "..", "..", "PBLabs", "src", "host", "data", "matchData.json"))
	if err != nil {
		t.Fatalf("LoadMatchData: %v", err)
	}
	secretStr := "00112233445566778899aabbccddeeff"
	sec := ticket.SecretFromEnv(secretStr)
	srv := New(Config{TicketSecretRaw: secretStr, Data: data})
	ts := httptest.NewServer(srv.Handler())
	defer ts.Close()

	wsBase := "ws" + strings.TrimPrefix(ts.URL, "http")
	key := matchudp.RoomKey{UniqueRoomID: (1 << 20) | 10, RoomSeed: (36 << 20) | (1 << 12) | 4}
	roomKey := RoomKeyString(key.UniqueRoomID, key.RoomSeed)
	tok := ticket.MintSignalTicket(sec, roomKey, 0, 1001, ticket.SignalTTL, time.Now())

	srv.KickSlotDirect(roomKey, 0)
	srv.EndRoomDirect(key.UniqueRoomID, key.RoomSeed)

	c0 := dialMatchClient(t, wsBase, roomKey, 0, tok)
	_ = c0.Close()
}

func intPtr(v int) *int { return &v }
