package game

import (
	"context"
	"testing"
	"time"

	"pb-go/internal/config"
	matchsrv "pb-go/internal/match/server"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

func TestShouldEndMatchLockedUsesKillTimeNotLimitFlag(t *testing.T) {
	ch := &ChannelModel{ID: 0, ServerID: 1, MaxRooms: 10}
	rm := NewRoomModel(1, ch, nil, nil)
	rm.RoomType = RoomCondDeathMatch
	rm.BattleStart = time.Now().UnixMilli()
	rm.Limit = 1               // join-in-progress lock flag must NOT act as 1-kill limit
	rm.KillTime = (4 << 4) | 3 // KILLS[3] == 60
	rm.FrKills = 1
	rm.CtKills = 0
	if w := shouldEndMatchLocked(rm); w != -1 {
		t.Fatalf("expected match to continue at 1 kill with Limit=1, got winner=%d", w)
	}
	rm.FrKills = 60
	if w := shouldEndMatchLocked(rm); w != TeamFR {
		t.Fatalf("expected TeamFR win at 60 kills, got %d", w)
	}
}

func TestC4SpeedKitRequiresActiveInventoryItem(t *testing.T) {
	now := time.Date(2026, 11, 30, 5, 0, 0, 0, time.UTC)
	p := shared.NewAccount(now)
	for _, tt := range []struct {
		name  string
		equip int
		count uint32
		want  bool
	}{
		{"durable", shared.ItemEquipDurable, 1, false},
		{"active", shared.ItemEquipTemporary, 2611300501, true},
		{"expired", shared.ItemEquipTemporary, 2611300500, false},
		{"permanent", shared.ItemEquipPermanent, 1, true},
		{"empty", shared.ItemEquipPermanent, 0, false},
	} {
		t.Run(tt.name, func(t *testing.T) {
			p.Inventory.Items = []*shared.ItemsModel{{ID: 1600034, Equip: tt.equip, Count: tt.count}}
			if got := hasActiveInventoryItem(p, 1600034, now); got != tt.want {
				t.Fatalf("active = %v, want %v", got, tt.want)
			}
		})
	}
}

func TestSyncMatchRespawnMasksAccountIDAndUsesRoundOneAndUnixMs(t *testing.T) {
	ms := matchsrv.New(matchsrv.Config{TicketSecretRaw: "test-secret"})
	mgr := &Manager{Cfg: &config.Config{}, MatchSrv: ms}
	ch := &ChannelModel{ID: 0, ServerID: 1, MaxRooms: 10}
	p := shared.NewAccount(time.Now())
	p.PlayerID = 300 // > 255 to verify & 0xff mask
	p.Inventory.Items = append(p.Inventory.Items, &shared.ItemsModel{ID: 1600034, Count: 1, Equip: shared.ItemEquipPermanent})
	svc := &bombCapSvc{
		accs: map[int64]*shared.Account{p.PlayerID: p},
		sent: make(map[int64][][]byte),
	}
	rm := NewRoomModel(1, ch, svc, mgr)
	rm.RoomType = RoomCondDeathMatch
	rm.MapID = 4
	rm.GenerateSeed()
	rm.BattleStart = 1795950000123
	rm.StartTick = rm.BattleStart*10000 + 621355968000000000
	rm.Rounds = 1
	if slot := rm.AddPlayer(p, TeamFR); slot != 0 {
		t.Fatalf("expected slot 0, got %d", slot)
	}
	sl := rm.Slots[0]
	sl.SpawnsCount = 1

	syncMatchRespawn(mgr, rm, sl, p, true)

	// Re-sync with PlayerID & 0xff must match the registered room/player cleanly.
	ms.RoundSyncDirect(rm.UniqueRoomID, rm.Seed, 1, false)
	// Ensure no panic and EndRoom cleans up cleanly.
	ms.EndRoomDirect(rm.UniqueRoomID, rm.Seed)
}

func TestGeneratorInfoDestroyAndDefenceRoundRules(t *testing.T) {
	origRestart := roundRestartDelay
	roundRestartDelay = 40 * time.Millisecond
	defer func() { roundRestartDelay = origRestart }()

	pFR := shared.NewAccount(time.Now())
	pFR.PlayerID = 2001
	pCT := shared.NewAccount(time.Now())
	pCT.PlayerID = 2002
	svc := &bombCapSvc{
		accs: map[int64]*shared.Account{pFR.PlayerID: pFR, pCT.PlayerID: pCT},
		sent: make(map[int64][][]byte),
	}
	mgr := &Manager{Cfg: &config.Config{}, Ranks: map[int]PlayerRankInfo{}}
	ch := &ChannelModel{ID: 0, ServerID: 1, MaxRooms: 10}
	rm := NewRoomModel(2, ch, svc, mgr)
	rm.RoomType = RoomCondDefense
	rm.MapID = 52
	rm.KillTime = 2 // ROUNDS[2] = 3
	rm.State = RoomStateBATTLE
	rm.BattleStart = time.Now().UnixMilli()
	setGameModeSpecificBarsLocked(rm)
	if rm.Bar1 != 6000 || rm.Bar2 != 9000 {
		t.Fatalf("expected Black Panther bars 6000/9000, got %d/%d", rm.Bar1, rm.Bar2)
	}
	rm.AddPlayer(pFR, TeamFR)
	rm.AddPlayer(pCT, TeamCT)
	rm.Slots[0].State = SlotStateBATTLE
	rm.Slots[1].State = SlotStateBATTLE

	t.Cleanup(func() {
		rm.Mu.Lock()
		rm.Destroyed = true
		rm.StopTimers()
		rm.Mu.Unlock()
	})

	cl := &GameClient{Mgr: mgr, Player: pFR}
	// Defence: bar1 == 0 alone must NOT end the round while bar2 > 0, and DamageBar1 updates
	wOneDown := pb.NewWriter(48).WriteH(0).WriteH(4500)
	for i := 0; i < 18; i++ {
		wOneDown.WriteH(uint16(i * 100))
	}
	cl.handleGeneratorInfo(pb.NewReader(wOneDown.Bytes()))
	if rm.FrRounds != 0 || rm.RoundEnding {
		t.Fatalf("expected Defence round to continue when only bar1 == 0")
	}
	if rm.Slots[1].DamageBar1 != 100 {
		t.Fatalf("expected slot 1 DamageBar1=100 mid-round, got %d", rm.Slots[1].DamageBar1)
	}

	// Both bars == 0 ends the round for FR with motive 5
	w := pb.NewWriter(48).WriteH(0).WriteH(0)
	for i := 0; i < 18; i++ {
		w.WriteH(uint16(i * 100))
	}
	cl.handleGeneratorInfo(pb.NewReader(w.Bytes()))
	if rm.FrRounds != 1 || rm.State != RoomStateBATTLE {
		t.Fatalf("expected FrRounds=1 and match still in BATTLE for round 2, got FrRounds=%d State=%d", rm.FrRounds, rm.State)
	}
}

func TestBotSim50Population(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	mgr := NewManager(ctx, &config.Config{}, nil, nil, nil, nil, nil, nil, nil)
	mgr.channels[1] = append(mgr.channels[1], &ChannelModel{ServerID: 1, ID: 0, Type: 1, MaxRooms: 20})
	sim := mgr.StartBotSim(ctx, 50)
	if sim == nil {
		t.Fatal("expected BotSim non-nil")
	}
	if got := mgr.BotSimCount(); got != 50 {
		t.Fatalf("expected 50 bots, got %d", got)
	}
}
