package core

import (
	"encoding/hex"
	"encoding/json"
	"math"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"pb-go/internal/proto/matchudp"
)

type sentPkt struct {
	peer string
	data []byte
	rel  bool
}

type recSink struct {
	sent  []sentPkt
	games []GameSyncOut
	kicks []string
	warns []string
	logs  []string
}

func (s *recSink) Send(peer string, data []byte, rel bool) {
	cp := append([]byte(nil), data...)
	s.sent = append(s.sent, sentPkt{peer: peer, data: cp, rel: rel})
}
func (s *recSink) Game(m GameSyncOut)       { s.games = append(s.games, m) }
func (s *recSink) Log(line string)          { s.logs = append(s.logs, line) }
func (s *recSink) Warn(line string)         { s.warns = append(s.warns, line) }
func (s *recSink) Kick(peer, reason string) { s.kicks = append(s.kicks, peer) }

func loadTestData(t *testing.T) *MatchData {
	t.Helper()
	d, err := LoadMatchData(filepath.Join("..", "..", "..", "..", "PBLabs", "src", "host", "data", "matchData.json"))
	if err != nil {
		t.Fatalf("LoadMatchData: %v", err)
	}
	return d
}

func loadVectors(t *testing.T) (actions, c2s, s2c []byte) {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join("..", "..", "..", "..", "PBLabs", "src", "net", "test", "match-vectors.json"))
	if err != nil {
		t.Fatalf("read vectors: %v", err)
	}
	var v struct {
		Actions     string `json:"actions"`
		C2SDatagram string `json:"c2sDatagram"`
		S2CDatagram string `json:"s2cDatagram"`
	}
	if err := json.Unmarshal(raw, &v); err != nil {
		t.Fatalf("parse vectors: %v", err)
	}
	actions, _ = hex.DecodeString(v.Actions)
	c2s, _ = hex.DecodeString(v.C2SDatagram)
	s2c, _ = hex.DecodeString(v.S2CDatagram)
	return
}

func serverMatchCfg() *MatchConfig {
	c := DefaultConfig()
	c.AntiScript = false
	c.CheckLoadout = false
	c.FireRateCap = false
	return &c
}

func TestBaseWriteCodeVectorParity(t *testing.T) {
	actions, _, s2c := loadVectors(t)
	h, ok := matchudp.ReadHeader(s2c)
	if !ok {
		t.Fatal("bad s2c header")
	}
	blob := matchudp.BitwiseDecrypt(s2c[25:int(h.Length)], (int(h.Length)%6)+1)
	rnd := make([]byte, 7)
	copy(rnd[0:4], s2c[13:17])
	copy(rnd[4:7], blob[0:3])

	c := New(&recSink{}, Options{CipherBytes: func() []byte { return rnd }})
	out := c.BaseWriteCode(s2c[0], actions, s2c[1], h.Time, s2c[6], s2c[9], s2c[10], s2c[11])
	if hex.EncodeToString(out) != hex.EncodeToString(s2c) {
		t.Fatalf("BaseWriteCode mismatch:\ngot:  %x\nwant: %x", out, s2c)
	}
}

func TestC2SDatagramRegisterRespawnDamageRelay(t *testing.T) {
	_, c2s, _ := loadVectors(t)
	key := matchudp.RoomKey{UniqueRoomID: 0x00101005, RoomSeed: 0x02401004}
	sink := &recSink{}
	var now int64 = 1_000_000
	c := New(sink, Options{Now: func() int64 { return now }, Config: serverMatchCfg()})
	c.Receive("pA", matchudp.BuildHandshake(matchudp.OpRegister, 3, 42, key))
	c.Receive("pB", matchudp.BuildHandshake(matchudp.OpRegister, 2, 7, key))
	if len(sink.sent) != 2 || sink.sent[0].data[0] != 66 || sink.sent[1].data[0] != 66 {
		t.Fatalf("expected 2 CONNECT packets, got %+v", sink.sent)
	}
	c.Receive("pA", c2s)
	if len(sink.sent) != 2 {
		t.Fatalf("expected drop before respawnSync")
	}
	a3, a2 := 42, 7
	c.RespawnSync(RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: now - 5000, Round: 1, Slot: 3, RespawnCount: 1, AccountID: &a3, CharaID: intPtr(602002)})
	c.RespawnSync(RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: now - 5000, Round: 1, Slot: 2, RespawnCount: 1, AccountID: &a2, CharaID: intPtr(602002)})
	sink.sent = nil
	now += 10
	c.Receive("pA", c2s)
	if len(sink.sent) != 1 || sink.sent[0].peer != "pB" || !sink.sent[0].rel {
		t.Fatalf("expected 1 reliable relay to pB, got %+v", sink.sent)
	}
	_, decActs, ok := matchudp.DecodeServerGameData(sink.sent[0].data)
	if !ok {
		t.Fatal("decode relayed S2C failed")
	}
	acts := matchudp.DecodeActions(decActs)
	var rec3, rec2 *matchudp.ActionIn
	for i := range acts {
		if acts[i].Slot == 3 {
			rec3 = &acts[i]
		} else if acts[i].Slot == 2 {
			rec2 = &acts[i]
		}
	}
	if rec3 == nil || (rec3.Flags&matchudp.EvSoundPosRotation) == 0 || rec3.PosRot.X != 12.5 || rec3.Hits[0].Damage != 33 {
		t.Fatalf("unexpected relayed slot 3 record: %+v", rec3)
	}
	if rec2 == nil || rec2.HP == nil || *rec2.HP != 67 {
		t.Fatalf("unexpected relayed slot 2 hp: %+v", rec2)
	}
}

func TestPendingRespawnBeforeRegisterAndCrossRules(t *testing.T) {
	data := loadTestData(t)
	// RespawnSync arrives BEFORE Register 65 (common in dedicated mode)
	key := matchudp.RoomKey{UniqueRoomID: (1 << 20) | 7, RoomSeed: (36 << 20) | (32 << 12) | 4} // HeadHunter
	sink := &recSink{}
	var now int64 = 1_000_000
	c := New(sink, Options{Now: func() int64 { return now }, Data: data, Config: serverMatchCfg()})
	a1, a2 := 1, 2
	w := &WeaponsLoadout{Primary: 100003001, Secondary: 601002003, Melee: 702001001}
	c.RespawnSync(RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: now - 1000, Round: 1, Slot: 0, RespawnCount: 4, AccountID: &a1, CharaID: intPtr(602002), Weapons: w})
	c.RespawnSync(RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: now - 1000, Round: 1, Slot: 1, RespawnCount: 4, AccountID: &a2, CharaID: intPtr(602002), Weapons: w})

	c.Receive("p0", matchudp.BuildHandshake(matchudp.OpRegister, 0, 1, key))
	c.Receive("p1", matchudp.BuildHandshake(matchudp.OpRegister, 1, 2, key))
	sink.sent = nil
	now += 10
	// Body hit (part=1) in HeadHunter -> clamped to 1 damage (HP 99)
	body := matchudp.EncodeUserAction(0, matchudp.ActionOut{
		Hits: []matchudp.HitInfo{{Start: [3]float32{0, 1.5, 0}, End: [3]float32{1, 1.5, 0}, VictimSlot: 1, Damage: 33, Part: 1, ObjectType: 1, WeaponID: 100003001}},
	})
	c.Receive("p0", matchudp.BuildGameData(matchudp.MatchHeader{Slot: 0, Time: 1, Respawn: 4, AccountID: 1}, body, key, nil))
	if len(sink.sent) != 1 {
		t.Fatalf("expected 1 relay, got %d", len(sink.sent))
	}
	_, dec, ok := matchudp.DecodeServerGameData(sink.sent[0].data)
	if !ok {
		t.Fatal("decode failed")
	}
	acts := matchudp.DecodeActions(dec)
	var hp1 *uint16
	for _, a := range acts {
		if a.Slot == 1 && a.HP != nil && a.PosRot == nil {
			hp1 = a.HP
			break
		}
	}
	if hp1 == nil || *hp1 != 99 {
		t.Fatalf("expected HeadHunter body damage=1 (hp=99), got %+v", acts)
	}
}

func TestAntiCheatAndBotHostRules(t *testing.T) {
	data := loadTestData(t)
	key := matchudp.RoomKey{UniqueRoomID: (1 << 20) | 7, RoomSeed: (36 << 20) | (1 << 12) | 4}
	const (
		k2      = 103004
		cheytac = 105030
		m7      = 301001
		pistol  = 202022
		k400    = 407001
		shotgun = 106001
		kriss   = 104013
		krissDu = 118001
	)

	sink := &recSink{}
	var now int64 = 20_000_000
	cfg := DefaultConfig()
	cfg.StrikeLimit = 3
	c := New(sink, Options{
		Now:    func() int64 { return now },
		Data:   data,
		Config: &cfg,
		HostPeer: func(room *RoomModel, peer string) bool {
			p := room.GetPlayer(room.LeaderSlot)
			return p != nil && p.Client == peer
		},
	})
	peer := func(s int) string { return "p" + string(rune('0'+s)) }
	join := func(s int, w WeaponsLoadout) {
		acc := s + 1
		ls := 0
		c.Receive(peer(s), matchudp.BuildHandshake(matchudp.OpRegister, uint8(s), uint8(acc), key))
		c.RespawnSync(RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: 15_000_000, Round: 1, Slot: s, RespawnCount: 1, AccountID: &acc, CharaID: intPtr(602002), Weapons: &w, LeaderSlot: &ls})
	}
	join(0, WeaponsLoadout{Primary: k2})
	join(1, WeaponsLoadout{Primary: cheytac, Melee: m7})
	join(2, WeaponsLoadout{Primary: k2})

	sendHits := func(from int, hits ...matchudp.HitInfo) []matchudp.HitInfo {
		sink.sent = nil
		body := matchudp.EncodeUserAction(uint16(from), matchudp.ActionOut{Hits: hits})
		c.Receive(peer(from), matchudp.BuildGameData(matchudp.MatchHeader{Slot: uint8(from), Time: 1, Respawn: 1, AccountID: uint8(from + 1)}, body, key, nil))
		if len(sink.sent) == 0 {
			return nil
		}
		_, dec, _ := matchudp.DecodeServerGameData(sink.sent[0].data)
		for _, a := range matchudp.DecodeActions(dec) {
			if int(a.Slot) == from {
				return a.Hits
			}
		}
		return nil
	}

	// Honest K-2 (36) passes, inflated (37) dropped
	if got := len(sendHits(0, matchudp.HitInfo{VictimSlot: 1, Damage: 36, Part: 1, ObjectType: 2, WeaponID: k2})); got != 1 {
		t.Fatalf("expected K-2 36 dmg pass, got %d", got)
	}
	if got := len(sendHits(0, matchudp.HitInfo{VictimSlot: 1, Damage: 37, Part: 1, ObjectType: 2, WeaponID: k2})); got != 0 {
		t.Fatalf("expected K-2 37 dmg drop, got %d", got)
	}
	// Weapon not in loadout (slot 1 tries K-2) dropped
	if got := len(sendHits(1, matchudp.HitInfo{VictimSlot: 0, Damage: 30, Part: 1, ObjectType: 2, WeaponID: k2})); got != 0 {
		t.Fatalf("expected wrong loadout drop, got %d", got)
	}
	// Leader (slot 0) can send AI bot slot 5 record, guest (slot 1) cannot send slot 2 record
	sink.sent = nil
	hp := uint16(100)
	botBody := append(
		matchudp.EncodeUserAction(0, matchudp.ActionOut{HP: &hp}),
		matchudp.EncodeUserAction(5, matchudp.ActionOut{Hits: []matchudp.HitInfo{{VictimSlot: 1, Damage: 27, Part: 1, ObjectType: 2, WeaponID: 100003001}}})...,
	)
	c.Receive(peer(0), matchudp.BuildGameData(matchudp.MatchHeader{Slot: 0, Time: 1, Respawn: 1, AccountID: 1}, botBody, key, nil))
	_, dec, _ := matchudp.DecodeServerGameData(sink.sent[0].data)
	acts := matchudp.DecodeActions(dec)
	if len(acts) != 2 || acts[1].Slot != 5 || len(acts[1].Hits) != 1 {
		t.Fatalf("expected leader bot record relayed, got %+v", acts)
	}

	// Guest (slot 1) forged record for slot 2 is dropped and counts strike
	sink.sent = nil
	forgedBody := append(
		matchudp.EncodeUserAction(1, matchudp.ActionOut{HP: &hp}),
		matchudp.EncodeUserAction(2, matchudp.ActionOut{Hits: []matchudp.HitInfo{{VictimSlot: 0, Damage: 30, Part: 1, ObjectType: 2, WeaponID: k2}}})...,
	)
	c.Receive(peer(1), matchudp.BuildGameData(matchudp.MatchHeader{Slot: 1, Time: 1, Respawn: 1, AccountID: 2}, forgedBody, key, nil))
	_, dec2, _ := matchudp.DecodeServerGameData(sink.sent[0].data)
	if len(matchudp.DecodeActions(dec2)) != 1 {
		t.Fatalf("expected guest forged slot 2 record dropped")
	}

	// 2 more hard strikes on slot 1 triggers kick (strikeLimit=3)
	sendHits(1, matchudp.HitInfo{VictimSlot: 0, Damage: 500, Part: 1, ObjectType: 2, WeaponID: cheytac})
	sendHits(1, matchudp.HitInfo{VictimSlot: 0, Damage: 500, Part: 1, ObjectType: 2, WeaponID: cheytac})
	if len(sink.kicks) != 1 || sink.kicks[0] != peer(1) {
		t.Fatalf("expected peer 1 kicked at 3 strikes, got %+v", sink.kicks)
	}
	if !strings.Contains(strings.Join(sink.warns, "\n"), "slot 0") {
		t.Fatalf("expected warning logged")
	}

	// Fire-rate cap test on K-2
	now += 2000
	relayed := 0
	for i := 0; i < 80; i++ {
		now += 38 // ~26 Hz (2x K-2 fire rate)
		relayed += len(sendHits(0, matchudp.HitInfo{VictimSlot: 2, Damage: 27, Part: 1, ObjectType: 2, WeaponID: k2}))
	}
	if relayed >= 70 || relayed < 40 {
		t.Fatalf("expected fire-rate cap between 40..69 hits, got %d", relayed)
	}
	_ = math.Abs(0)
	_ = shotgun
	_ = pistol
	_ = k400
	_ = kriss
	_ = krissDu
}

func TestIdempotentRegisterResendsConnect(t *testing.T) {
	key := matchudp.RoomKey{UniqueRoomID: 0x100000, RoomSeed: 0x400004}
	sink := &recSink{}
	c := New(sink, Options{Config: serverMatchCfg()})
	reg := matchudp.BuildHandshake(matchudp.OpRegister, 0, 5, key)
	c.Receive("p0", reg)
	c.Receive("p0", reg)
	if len(sink.sent) != 2 {
		t.Fatalf("expected 2 CONNECT packets for 2 REGISTER packets, got %d", len(sink.sent))
	}
	for i, pkt := range sink.sent {
		if len(pkt.data) == 0 || pkt.data[0] != matchudp.OpConnect {
			t.Fatalf("pkt %d expected CONNECT (66), got %x", i, pkt.data)
		}
	}
}

func intPtr(v int) *int { return &v }

func BenchmarkProcessPVP(b *testing.B) {
	d, err := LoadMatchData(filepath.Join("..", "..", "..", "..", "PBLabs", "src", "host", "data", "matchData.json"))
	if err != nil {
		b.Fatal(err)
	}
	key := matchudp.RoomKey{UniqueRoomID: (1 << 20) | 7, RoomSeed: (36 << 20) | (1 << 12) | 4}
	sink := &recSink{}
	c := New(sink, Options{Data: d})
	for s := 0; s < 8; s++ {
		acc := s + 1
		p := "p" + string(rune('0'+s))
		c.Receive(p, matchudp.BuildHandshake(matchudp.OpRegister, uint8(s), uint8(acc), key))
		c.RespawnSync(RespawnSyncIn{
			UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: 1000, Round: 1,
			Slot: s, RespawnCount: 1, AccountID: &acc, CharaID: intPtr(602002),
			Weapons: &WeaponsLoadout{Primary: 103004, Secondary: 601002003, Melee: 702001001},
		})
	}
	hp := uint16(100)
	body := matchudp.EncodeUserAction(0, matchudp.ActionOut{
		PosRot:      &matchudp.PosRot{X: 10, Y: 1.5, Z: -20, Yaw: 1.1, Pitch: -0.2},
		HP:          &hp,
		ActionState: &matchudp.ActionState{Action: 0x4000, Value: 0, WeaponFlag: 0},
	})
	pkt := matchudp.BuildGameData(matchudp.MatchHeader{Slot: 0, Time: 2.5, Respawn: 1, AccountID: 1}, body, key, nil)
	b.ReportAllocs()
	b.ResetTimer()
	for i := 0; i < b.N; i++ {
		sink.sent = sink.sent[:0]
		c.Receive("p0", pkt)
	}
}

func TestValidateWebHitsPreservesHeadZoneAndReinforcedDamage(t *testing.T) {
	var c Core
	stats := ItemStat{Damage: 40, Range: 100}
	for _, tc := range []struct {
		part   uint32
		damage int
		want   bool
	}{
		{hitPartHEAD | 32, 0, true},
		{hitPartHEAD | 32, 200, true},
		{hitPartHEAD | 32, 256, false},
		{hitPartALL, 57, true},
		{hitPartALL, 58, false},
	} {
		h := hitDataInfo{hitIndex: uint32(tc.damage)<<21 | 4<<17 | tc.part<<11 | objTypeUserObject}
		if _, ok := c.validateHitData(tc.damage, h, stats, 103004, 0); ok != tc.want {
			t.Fatalf("part %d damage %d: accept %v, want %v", tc.part, tc.damage, ok, tc.want)
		}
	}
}

func TestLeaderNotImmuneAndSpeedhackDetected(t *testing.T) {
	data, err := LoadMatchData(filepath.Join("..", "..", "..", "..", "PBLabs", "src", "host", "data", "matchData.json"))
	if err != nil {
		t.Fatal(err)
	}
	key := matchudp.RoomKey{UniqueRoomID: 77, RoomSeed: 1}
	sink := &recSink{}
	var now int64 = 10_000_000
	cfg := DefaultConfig()
	cfg.StrikeLimit = 3
	c := New(sink, Options{
		Now:    func() int64 { return now },
		Data:   data,
		Config: &cfg,
		HostPeer: func(room *RoomModel, peer string) bool {
			p := room.GetPlayer(room.LeaderSlot)
			return p != nil && p.Client == peer
		},
	})
	ls := 0
	acc0, acc1 := 1, 2
	c.Receive("p0", matchudp.BuildHandshake(matchudp.OpRegister, 0, uint8(acc0), key))
	c.Receive("p1", matchudp.BuildHandshake(matchudp.OpRegister, 1, uint8(acc1), key))
	w := WeaponsLoadout{Primary: 103004}
	c.RespawnSync(RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: now - 5000, Round: 1, Slot: 0, RespawnCount: 1, AccountID: &acc0, PlayerID: 100, IsGM: false, CharaID: intPtr(602002), Weapons: &w, LeaderSlot: &ls})
	c.RespawnSync(RespawnSyncIn{UniqueRoomID: key.UniqueRoomID, RoomSeed: key.RoomSeed, StartTick: now - 5000, Round: 1, Slot: 1, RespawnCount: 1, AccountID: &acc1, PlayerID: 200, IsGM: false, CharaID: intPtr(602002), Weapons: &w, LeaderSlot: &ls})

	// Non-GM leader (slot 0) sending inflated damage on own slot must accumulate strikes and be kicked
	for i := 0; i < 3; i++ {
		now += 100
		body := matchudp.EncodeUserAction(0, matchudp.ActionOut{
			Hits: []matchudp.HitInfo{{VictimSlot: 1, Damage: 250, Part: 1, ObjectType: 2, WeaponID: 103004}},
		})
		c.Receive("p0", matchudp.BuildGameData(matchudp.MatchHeader{Slot: 0, Time: 1, Respawn: 1, AccountID: uint8(acc0)}, body, key, nil))
	}
	if len(sink.kicks) != 1 || sink.kicks[0] != "p0" {
		t.Fatalf("expected non-GM leader p0 to be kicked after 3 strikes, got %v", sink.kicks)
	}

	// Speedhack bursts on non-GM slot 1 after grace period
	now += 3000
	posSend := func(x float32) {
		body := matchudp.EncodeUserAction(1, matchudp.ActionOut{
			PosRot: &matchudp.PosRot{X: x, Y: 0, Z: 0, Yaw: 0, Pitch: 0},
		})
		c.Receive("p1", matchudp.BuildGameData(matchudp.MatchHeader{Slot: 1, Time: 2, Respawn: 1, AccountID: uint8(acc1)}, body, key, nil))
	}
	posSend(0)
	for step := 1; step <= 12; step++ {
		now += 200
		posSend(float32(step * 15)) // 75 m/s
	}
	if len(sink.kicks) != 2 || sink.kicks[1] != "p1" {
		t.Fatalf("expected speedhack p1 to be kicked, got %v", sink.kicks)
	}
}
