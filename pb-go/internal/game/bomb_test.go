package game

import (
	"math"
	"sync"
	"testing"
	"time"

	"pb-go/internal/config"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

type bombCapSvc struct {
	mu   sync.Mutex
	accs map[int64]*shared.Account
	sent map[int64][][]byte
}

func (s *bombCapSvc) GetAccount(pid int64) *shared.Account {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.accs[pid]
}

func (s *bombCapSvc) UpdateStatus(*shared.Account) {}

func (s *bombCapSvc) Send(a *shared.Account, b []byte) {
	if a == nil {
		return
	}
	cp := append([]byte(nil), b...)
	s.mu.Lock()
	s.sent[a.PlayerID] = append(s.sent[a.PlayerID], cp)
	s.mu.Unlock()
}

func (s *bombCapSvc) packets(pid int64) [][]byte {
	s.mu.Lock()
	defer s.mu.Unlock()
	out := make([][]byte, len(s.sent[pid]))
	copy(out, s.sent[pid])
	return out
}

func setupBombTestRoom(t *testing.T, killTime int) (*Manager, *RoomModel, *shared.Account, *shared.Account, *bombCapSvc) {
	t.Helper()
	pFR := shared.NewAccount(time.Now())
	pFR.PlayerID = 1001
	pFR.Nickname = "Attacker"
	pCT := shared.NewAccount(time.Now())
	pCT.PlayerID = 1002
	pCT.Nickname = "Defender"

	svc := &bombCapSvc{
		accs: map[int64]*shared.Account{
			pFR.PlayerID: pFR,
			pCT.PlayerID: pCT,
		},
		sent: make(map[int64][][]byte),
	}
	mgr := &Manager{
		Cfg:   &config.Config{},
		Ranks: map[int]PlayerRankInfo{},
	}
	ch := &ChannelModel{ID: 0, ServerID: 1, MaxRooms: 10}
	ch.Mu.Lock()
	rm := NewRoomModel(1, ch, svc, nil)
	rm.RoomType = RoomCondBomb
	rm.KillTime = killTime
	rm.BattleStart = time.Now().UnixMilli()
	rm.State = RoomStateBATTLE
	ch.AddRoomLocked(rm)
	ch.Mu.Unlock()

	if slot := rm.AddPlayer(pFR, TeamFR); slot != 0 {
		t.Fatalf("expected FR slot 0, got %d", slot)
	}
	if slot := rm.AddPlayer(pCT, TeamCT); slot != 1 {
		t.Fatalf("expected CT slot 1, got %d", slot)
	}
	rm.Leader = 0
	rm.Slots[0].State = SlotStateBATTLE
	rm.Slots[1].State = SlotStateBATTLE

	t.Cleanup(func() {
		rm.Mu.Lock()
		rm.Destroyed = true
		rm.StopTimers()
		rm.Mu.Unlock()
	})
	return mgr, rm, pFR, pCT, svc
}

func packetOp(b []byte) int {
	if len(b) < 2 {
		return 0
	}
	return int(b[0]) | (int(b[1]) << 8)
}

func waitUntil(t *testing.T, timeout time.Duration, cond func() bool, msg string) {
	t.Helper()
	deadline := time.Now().Add(timeout)
	for time.Now().Before(deadline) {
		if cond() {
			return
		}
		time.Sleep(5 * time.Millisecond)
	}
	t.Fatalf("timed out: %s", msg)
}

func TestBombInstallExplodesAndRestartsRound(t *testing.T) {
	origFuse, origSync, origRestart, origSwap := bombFuseDuration, bombSyncInterval, roundRestartDelay, teamSwapStartDelay
	bombFuseDuration = 70 * time.Millisecond
	bombSyncInterval = 20 * time.Millisecond
	roundRestartDelay = 60 * time.Millisecond
	teamSwapStartDelay = 20 * time.Millisecond
	defer func() {
		bombFuseDuration, bombSyncInterval, roundRestartDelay, teamSwapStartDelay = origFuse, origSync, origRestart, origSwap
	}()

	mgr, rm, pFR, _, svc := setupBombTestRoom(t, 2) // ROUNDS[2] = 3

	cl := &GameClient{Mgr: mgr, Player: pFR}
	installReq := pb.NewWriter(32).WriteD(0).WriteC(1).WriteD(0).WriteT(1.5).WriteT(2.5).WriteT(3.5).Bytes()
	cl.handleBombInstall(pb.NewReader(installReq))

	rm.Mu.Lock()
	active := rm.ActiveC4
	rm.Mu.Unlock()
	if !active {
		t.Fatal("expected rm.ActiveC4 == true immediately after handleBombInstall")
	}

	// Verify initial 5157 ACK has exact coordinates and unk=42
	var gotInitialInstall bool
	for _, pkt := range svc.packets(pFR.PlayerID) {
		if packetOp(pkt) != 5157 {
			continue
		}
		rd := pb.NewReader(pkt[2:])
		slot, _ := rd.ReadD()
		zone, _ := rd.ReadC()
		unk, _ := rd.ReadH()
		x, _ := rd.ReadT()
		y, _ := rd.ReadT()
		z, _ := rd.ReadT()
		if slot == 0 && zone == 1 && unk == c4TimeSec && math.Abs(float64(x-1.5)) < 1e-4 && math.Abs(float64(y-2.5)) < 1e-4 && math.Abs(float64(z-3.5)) < 1e-4 {
			gotInitialInstall = true
			break
		}
	}
	if !gotInitialInstall {
		t.Fatalf("missing or misaligned initial 5157 BombInstallAck")
	}

	// Wait for resync 5157, explosion 5155 (motive 2), and round 2 restart (5151 + 5153)
	waitUntil(t, 600*time.Millisecond, func() bool {
		var hasResync, hasExplode, hasPreStart, hasStartR2 bool
		for _, pkt := range svc.packets(pFR.PlayerID) {
			switch packetOp(pkt) {
			case 5157:
				rd := pb.NewReader(pkt[2:])
				_, _ = rd.ReadD()
				_, _ = rd.ReadC()
				h16, _ := rd.ReadH()
				if (h16 & 0x8000) != 0 {
					hasResync = true
				}
			case 5155:
				rd := pb.NewReader(pkt[2:])
				w, _ := rd.ReadC()
				m, _ := rd.ReadC()
				if w == TeamFR && m == 2 {
					hasExplode = true
				}
			case 5151:
				hasPreStart = true
			case 5153:
				rd := pb.NewReader(pkt[2:])
				round, _ := rd.ReadC()
				if round == 2 {
					hasStartR2 = true
				}
			}
		}
		return hasResync && hasExplode && hasPreStart && hasStartR2
	}, "expected resync 5157, 5155 motive=2, 5151, and 5153 round=2")

	rm.Mu.Lock()
	frRounds := rm.FrRounds
	rounds := rm.Rounds
	rm.Mu.Unlock()
	if frRounds != 1 || rounds != 2 {
		t.Fatalf("expected FrRounds=1 Rounds=2, got FrRounds=%d Rounds=%d", frRounds, rounds)
	}
}

func TestBombDefuseEndsRoundWithMotive3AndCancelsExplosion(t *testing.T) {
	origFuse, origSync, origRestart := bombFuseDuration, bombSyncInterval, roundRestartDelay
	bombFuseDuration = 80 * time.Millisecond
	bombSyncInterval = 20 * time.Millisecond
	roundRestartDelay = 40 * time.Millisecond
	defer func() {
		bombFuseDuration, bombSyncInterval, roundRestartDelay = origFuse, origSync, origRestart
	}()

	mgr, rm, pFR, pCT, svc := setupBombTestRoom(t, 2) // ROUNDS[2] = 3

	clFR := &GameClient{Mgr: mgr, Player: pFR}
	installReq := pb.NewWriter(32).WriteD(0).WriteC(0).WriteD(0).WriteT(0).WriteT(0).WriteT(0).Bytes()
	clFR.handleBombInstall(pb.NewReader(installReq))

	clCT := &GameClient{Mgr: mgr, Player: pCT}
	uninstallReq := pb.NewWriter(8).WriteD(1).Bytes()
	clCT.handleBombUninstall(pb.NewReader(uninstallReq))

	// Wait past original bombFuseDuration to confirm explosion does not fire
	time.Sleep(110 * time.Millisecond)

	var got5159, gotDefuseEnd, gotExplode bool
	for _, pkt := range svc.packets(pCT.PlayerID) {
		switch packetOp(pkt) {
		case 5159:
			got5159 = true
		case 5155:
			rd := pb.NewReader(pkt[2:])
			w, _ := rd.ReadC()
			m, _ := rd.ReadC()
			if w == TeamCT && m == 3 {
				gotDefuseEnd = true
			}
			if m == 2 {
				gotExplode = true
			}
		}
	}
	if !got5159 || !gotDefuseEnd || gotExplode {
		t.Fatalf("defuse state mismatch: 5159=%v defuseEnd=%v explode=%v", got5159, gotDefuseEnd, gotExplode)
	}
	rm.Mu.Lock()
	ctRounds := rm.CtRounds
	active := rm.ActiveC4
	rm.Mu.Unlock()
	if ctRounds != 1 || active {
		t.Fatalf("expected CtRounds=1 ActiveC4=false, got CtRounds=%d ActiveC4=%v", ctRounds, active)
	}
}

func TestBombTimerSyncIgnoredWhileC4PlantedAndEndsRoundWhenIdle(t *testing.T) {
	origFuse, origSync, origRestart := bombFuseDuration, bombSyncInterval, roundRestartDelay
	bombFuseDuration = 500 * time.Millisecond
	bombSyncInterval = 100 * time.Millisecond
	roundRestartDelay = 40 * time.Millisecond
	defer func() {
		bombFuseDuration, bombSyncInterval, roundRestartDelay = origFuse, origSync, origRestart
	}()

	mgr, rm, pFR, _, svc := setupBombTestRoom(t, 2) // ROUNDS[2] = 3
	rm.Mu.Lock()
	rm.BattleStart = time.Now().Add(-10 * time.Minute).UnixMilli()
	rm.Mu.Unlock()
	clFR := &GameClient{Mgr: mgr, Player: pFR}

	// Plant C4, then send TIMERSYNC 0: must be ignored while ActiveC4 is true
	installReq := pb.NewWriter(32).WriteD(0).WriteC(0).WriteD(0).WriteT(0).WriteT(0).WriteT(0).Bytes()
	clFR.handleBombInstall(pb.NewReader(installReq))

	tsZero := pb.NewWriter(16).WriteD(0).WriteT(0).WriteC(1).WriteC(5).WriteC(0).WriteH(20).Bytes()
	clFR.handleTimerSync(pb.NewReader(tsZero))

	rm.Mu.Lock()
	if !rm.ActiveC4 || rm.CtRounds != 0 || rm.State != RoomStateBATTLE {
		rm.Mu.Unlock()
		t.Fatalf("TIMERSYNC 0 should be ignored while C4 is planted")
	}
	rm.StopBomb()
	rm.Mu.Unlock()

	// Now C4 is not planted: TIMERSYNC 0 ends the round for CT with motive 1
	clFR.handleTimerSync(pb.NewReader(tsZero))

	var gotTimeout bool
	for _, pkt := range svc.packets(pFR.PlayerID) {
		if packetOp(pkt) == 5155 {
			rd := pb.NewReader(pkt[2:])
			w, _ := rd.ReadC()
			m, _ := rd.ReadC()
			if w == TeamCT && m == 1 {
				gotTimeout = true
			}
		}
	}
	if !gotTimeout {
		t.Fatalf("expected 5155 RoundEndAck with winner=TeamCT motive=1 on idle TIMERSYNC 0")
	}
}

func TestBombFinalRoundEndsMatchWithoutDuplicate5155(t *testing.T) {
	origFuse, origSync := bombFuseDuration, bombSyncInterval
	bombFuseDuration = 50 * time.Millisecond
	bombSyncInterval = 20 * time.Millisecond
	defer func() {
		bombFuseDuration, bombSyncInterval = origFuse, origSync
	}()

	mgr, rm, pFR, _, svc := setupBombTestRoom(t, 0) // ROUNDS[0] = 1
	clFR := &GameClient{Mgr: mgr, Player: pFR}

	installReq := pb.NewWriter(32).WriteD(0).WriteC(0).WriteD(0).WriteT(1).WriteT(0).WriteT(2).Bytes()
	clFR.handleBombInstall(pb.NewReader(installReq))

	waitUntil(t, 500*time.Millisecond, func() bool {
		rm.Mu.Lock()
		st := rm.State
		rm.Mu.Unlock()
		return st == RoomStateREADY
	}, "expected final bomb explosion to end match and reset room to READY")

	var cnt5155, cnt5140 int
	var motive5155 uint8
	for _, pkt := range svc.packets(pFR.PlayerID) {
		switch packetOp(pkt) {
		case 5155:
			cnt5155++
			rd := pb.NewReader(pkt[2:])
			_, _ = rd.ReadC()
			motive5155, _ = rd.ReadC()
		case 5140:
			cnt5140++
		}
	}
	if cnt5155 != 1 || motive5155 != 2 || cnt5140 != 1 {
		t.Fatalf("expected exactly one 5155(motive=2) and one 5140, got 5155=%d(motive=%d) 5140=%d", cnt5155, motive5155, cnt5140)
	}
	rm.Mu.Lock()
	rounds := rm.Rounds
	rm.Mu.Unlock()
	if rounds != 1 {
		t.Fatalf("expected rm.Rounds reset to 1, got %d", rounds)
	}
}
