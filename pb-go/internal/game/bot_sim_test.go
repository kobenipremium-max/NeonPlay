package game

import (
	"context"
	"testing"
	"time"

	"pb-go/internal/config"
	"pb-go/internal/shared"
)

func TestBotSim1000PopulationAndHumanJoinPvPRoom(t *testing.T) {
	if GMMark != "\x01GM" {
		t.Fatalf("expected GMMark=\\x01GM, got %q", GMMark)
	}
	for _, mp := range proDeathmatchMaps {
		if mp.MapID == 16 || mp.MapID <= 0 {
			t.Fatalf("invalid 16-player map in proDeathmatchMaps: %+v", mp)
		}
	}
	for _, mp := range proBombMaps {
		if mp.MapID <= 0 {
			t.Fatalf("invalid map in proBombMaps: %+v", mp)
		}
	}

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	mgr := NewManager(ctx, &config.Config{}, nil, nil, nil, nil, nil, nil, nil)
	for i := 0; i < 10; i++ {
		mgr.channels[1] = append(mgr.channels[1], &ChannelModel{ServerID: 1, ID: i, Type: 1, MaxRooms: 20})
	}
	for i := 0; i < 5; i++ {
		mgr.channels[2] = append(mgr.channels[2], &ChannelModel{ServerID: 2, ID: i, Type: 1, MaxRooms: 20})
	}

	sim := mgr.StartBotSim(ctx, 1000)
	if sim == nil {
		t.Fatal("expected BotSim non-nil")
	}
	st := mgr.SimStats()
	if !st.Enabled || st.BotPlayers != 1000 || st.TotalOnline < 1000 {
		t.Fatalf("unexpected bot stats: %+v", st)
	}
	if st.ActiveRooms < 28 || st.WaitingRooms == 0 || st.BattleRooms == 0 {
		t.Fatalf("expected room density with mix of waiting and battle rooms, got %+v", st)
	}

	// Verify Server 1 concentrates bots in the 3 active channels (0=PC, 5=Mobile, 9=Cross-Play)
	if mgr.channels[1][1].PlayersLen() != 0 {
		t.Fatalf("expected unused Server 1 ch 1 to have 0 bots, got %d", mgr.channels[1][1].PlayersLen())
	}
	for _, cid := range []int{0, 5, 9} {
		if mgr.channels[1][cid].PlayersLen() < 60 {
			t.Fatalf("expected >=60 bots in server 1 ch %d, got %d", cid, mgr.channels[1][cid].PlayersLen())
		}
	}
	ch0 := mgr.channels[1][0]
	if ch0.PlayersLen() < 60 {
		t.Fatalf("expected >=60 bots in server 1 ch 0, got %d", ch0.PlayersLen())
	}
	rms := ch0.RoomsSnapshot()
	if len(rms) != 5 {
		t.Fatalf("expected 5 bot PvP rooms in server 1 ch 0, got %d", len(rms))
	}
	if rms[0].RoomID < 10 {
		t.Fatalf("expected bot rooms to occupy IDs >= 10 so human rooms sit at top, got roomID=%d", rms[0].RoomID)
	}

	// A human creating a room in ch0 gets RoomID 0 (ahead of bot rooms 10..19)
	ch0.Mu.Lock()
	humanRoomID := ch0.NextFreeRoomIDLocked()
	ch0.Mu.Unlock()
	if humanRoomID != 0 {
		t.Fatalf("expected human room to get RoomID 0 ahead of bot rooms, got %d", humanRoomID)
	}
	seenModes := map[int]bool{}
	var targetBattleRoom *RoomModel
	for _, r := range rms {
		if r.IsBotMode() || r.Stage != 0 {
			t.Fatalf("expected pure PvP Stage=0 bot room, got room=%d stage=%d", r.RoomID, r.Stage)
		}
		if r.BalanceType != 1 || r.Limit != 0 {
			t.Fatalf("expected auto balance=1 and Limit=0, got bal=%d limit=%d", r.BalanceType, r.Limit)
		}
		seenModes[r.RoomType] = true
		frCnt, ctCnt := 0, 0
		for _, sl := range r.Slots {
			if sl == nil || sl.PlayerID <= 0 {
				continue
			}
			if sl.Team == TeamFR {
				frCnt++
			} else {
				ctCnt++
			}
			acc := mgr.GetAccount(sl.PlayerID)
			if acc == nil || (acc.Equipment.PartHead == 0 && acc.Equipment.PartFace == 0) {
				t.Fatalf("expected bot %d to wear Cash headgear/mask", sl.PlayerID)
			}
		}
		if frCnt < 2 || ctCnt < 2 {
			t.Fatalf("expected bots on both teams in room %d, got fr=%d ct=%d", r.RoomID, frCnt, ctCnt)
		}
		if r.State == RoomStateBATTLE && targetBattleRoom == nil {
			targetBattleRoom = r
		}
	}
	if !seenModes[RoomCondDeathMatch] || !seenModes[RoomCondBomb] {
		t.Fatalf("expected both DeathMatch and Bomb rooms among bot rooms, got %+v", seenModes)
	}
	if targetBattleRoom == nil {
		targetBattleRoom = rms[0]
	}

	// Simulate a real human joining a bot-created PvP room (even while bots are in BATTLE state)
	human := shared.NewAccount(time.Now())
	human.PlayerID = 777
	human.Nickname = "VickyPro"
	human.SlotID = -1
	human.IsBotSim = false
	mgr.mu.Lock()
	mgr.accounts[human.PlayerID] = human
	mgr.mu.Unlock()

	rm := targetBattleRoom
	rm.Mu.Lock()
	slot := rm.AddPlayer(human, -1)
	if slot < 0 {
		rm.Mu.Unlock()
		t.Fatalf("human failed to join bot PvP room (slot=%d)", slot)
	}
	if rm.Leader >= 0 && rm.Leader < len(rm.Slots) {
		if leader := rm.Svc.GetAccount(rm.Slots[rm.Leader].PlayerID); leader != nil && leader.IsBotSim {
			if rm.State >= RoomStateCOUNTDOWN {
				rm.State = RoomStateREADY
				rm.FrKills = 0
				rm.CtKills = 0
				rm.FrRounds = 0
				rm.CtRounds = 0
				rm.StartTick = 0
				for _, sl := range rm.Slots {
					if sl != nil && sl.PlayerID > 0 && sl.PlayerID != human.PlayerID {
						sl.State = SlotStateREADY
					}
				}
			}
			rm.SetNewLeader(slot, SlotStateEMPTY, -1, false)
			rm.LeaderName = human.Nickname
		}
	}
	if rm.Leader != slot || rm.State != RoomStateREADY {
		rm.Mu.Unlock()
		t.Fatalf("expected human leader=%d state=READY, got leader=%d state=%d", slot, rm.Leader, rm.State)
	}

	fr, ct, enemies := readyCountsLocked(rm)
	if fr != 0 || ct != 0 || enemies != 0 {
		rm.Mu.Unlock()
		t.Fatalf("expected readyCountsLocked to ignore IsBotSim bots, got fr=%d ct=%d enemies=%d", fr, ct, enemies)
	}
	allySim, enemySim := simBotReadyCountsLocked(rm, rm.Slots[slot].Team)
	if allySim == 0 || enemySim == 0 {
		rm.Mu.Unlock()
		t.Fatalf("expected bots ready on BOTH teams in PvP room, got allySim=%d enemySim=%d", allySim, enemySim)
	}

	rm.Slots[slot].State = SlotStateREADY
	startBattleLocked(mgr, rm, false)
	if rm.Slots[slot].State != SlotStateLOAD {
		rm.Mu.Unlock()
		t.Fatalf("expected human slot %d -> SlotStateLOAD, got %d", slot, rm.Slots[slot].State)
	}
	for _, sl := range rm.Slots {
		if sl != nil && sl.PlayerID > 0 && sl.PlayerID != human.PlayerID && sl.State == SlotStateLOAD {
			rm.Mu.Unlock()
			t.Fatalf("unexpected bot slot %d entered SlotStateLOAD", sl.ID)
		}
	}
	rm.Mu.Unlock()
}

func TestBotSimAutoJoinsHumanDeathmatchAndStarts(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	mgr := NewManager(ctx, &config.Config{}, nil, nil, nil, nil, nil, nil, nil)
	ch0 := &ChannelModel{ServerID: 1, ID: 0, Type: 1, MaxRooms: 20}
	mgr.channels[1] = append(mgr.channels[1], ch0)

	sim := mgr.StartBotSim(ctx, 200)
	if sim == nil {
		t.Fatal("expected BotSim non-nil")
	}

	// Create human normal Deathmatch room (Stage = 0, no password)
	human := shared.NewAccount(time.Now())
	human.PlayerID = 888
	human.Nickname = "VickyDM"
	human.SlotID = -1
	human.IsBotSim = false
	mgr.mu.Lock()
	mgr.accounts[human.PlayerID] = human
	mgr.mu.Unlock()

	ch0.Mu.Lock()
	rmID := ch0.NextFreeRoomIDLocked()
	rm := NewRoomModel(rmID, ch0, mgr, mgr)
	rm.Name = "room of Vicky"
	rm.MapID = 4
	rm.Stage = 0
	rm.RoomType = RoomCondDeathMatch
	rm.BalanceType = 1
	rm.SetSlotCount(16, true, false)
	rm.CountMaxSlots = 16
	ch0.AddRoomLocked(rm)
	ch0.Mu.Unlock()

	rm.Mu.Lock()
	hSlot := rm.AddPlayer(human, TeamFR)
	rm.Leader = hSlot
	rm.Mu.Unlock()

	// Step simulator 3 times: bots must auto-join both teams & auto-ready
	sim.step()
	sim.step()
	sim.step()

	rm.Mu.Lock()
	allyReady, enemyReady := simBotReadyCountsLocked(rm, TeamFR)
	if enemyReady < 2 || allyReady < 1 {
		rm.Mu.Unlock()
		t.Fatalf("expected auto-joined & ready bots on both teams, got ally=%d enemy=%d", allyReady, enemyReady)
	}
	rm.Slots[hSlot].State = SlotStateREADY
	startBattleLocked(mgr, rm, false)
	if rm.Slots[hSlot].State != SlotStateLOAD {
		rm.Mu.Unlock()
		t.Fatalf("expected human slot %d -> SlotStateLOAD", hSlot)
	}
	for _, sl := range rm.Slots {
		if sl != nil && sl.PlayerID > 0 && sl.PlayerID != human.PlayerID && sl.State == SlotStateLOAD {
			rm.Mu.Unlock()
			t.Fatalf("unexpected bot slot %d entered SlotStateLOAD in DM", sl.ID)
		}
	}
	rm.Mu.Unlock()
}

func TestSimBotRosterLockedIncludesLobbyNicknames(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	mgr := NewManager(ctx, &config.Config{}, nil, nil, nil, nil, nil, nil, nil)
	ch0 := &ChannelModel{ServerID: 1, ID: 0, Type: 1, MaxRooms: 20}
	mgr.channels[1] = append(mgr.channels[1], ch0)

	human := shared.NewAccount(time.Now())
	human.PlayerID = 101
	human.Nickname = "VickyReal"
	human.SlotID = -1
	human.IsBotSim = false

	botA := shared.NewAccount(time.Now())
	botA.PlayerID = 900010
	botA.Nickname = "RRQ_Vyn01"
	botA.SlotID = -1
	botA.IsBotSim = true

	botB := shared.NewAccount(time.Now())
	botB.PlayerID = 900011
	botB.Nickname = "EVOS_Kage02"
	botB.SlotID = -1
	botB.IsBotSim = true

	mgr.mu.Lock()
	mgr.accounts[human.PlayerID] = human
	mgr.accounts[botA.PlayerID] = botA
	mgr.accounts[botB.PlayerID] = botB
	mgr.mu.Unlock()

	rm := NewRoomModel(1, ch0, mgr, mgr)
	rm.SetSlotCount(16, true, false)

	rm.Mu.Lock()
	hSlot := rm.AddPlayer(human, TeamFR)
	bASlot := rm.AddPlayer(botA, TeamFR)
	bBSlot := rm.AddPlayer(botB, TeamCT)
	ally, enemy, roster := simBotRosterLocked(rm, rm.Slots[hSlot].Team)
	rm.Mu.Unlock()

	if ally != 1 || enemy != 1 {
		t.Fatalf("expected ally=1 enemy=1, got ally=%d enemy=%d", ally, enemy)
	}
	if len(roster) != 2 {
		t.Fatalf("expected 2 bot roster entries, got %d (%+v)", len(roster), roster)
	}
	want := map[int]SimBotRosterEntry{
		bASlot: {Slot: bASlot, Team: TeamFR, Name: "RRQ_Vyn01"},
		bBSlot: {Slot: bBSlot, Team: TeamCT, Name: "EVOS_Kage02"},
	}
	for _, entry := range roster {
		w, ok := want[entry.Slot]
		if !ok {
			t.Fatalf("unexpected roster entry for non-bot or wrong slot: %+v", entry)
		}
		if entry != w {
			t.Fatalf("roster entry mismatch for slot %d: got %+v, want %+v", entry.Slot, entry, w)
		}
		delete(want, entry.Slot)
	}
	if len(want) != 0 {
		t.Fatalf("missing expected bot roster entries: %+v", want)
	}
}

func TestBotSimFills16SlotHumanRoomToMax(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	mgr := NewManager(ctx, &config.Config{}, nil, nil, nil, nil, nil, nil, nil)
	ch0 := &ChannelModel{ServerID: 1, ID: 0, Type: 1, MaxRooms: 20}
	mgr.channels[1] = append(mgr.channels[1], ch0)

	sim := mgr.StartBotSim(ctx, 200)
	if sim == nil {
		t.Fatal("expected BotSim non-nil")
	}

	human := shared.NewAccount(time.Now())
	human.PlayerID = 999
	human.Nickname = "NeonTester"
	human.SlotID = -1
	human.IsBotSim = false
	mgr.mu.Lock()
	mgr.accounts[human.PlayerID] = human
	mgr.mu.Unlock()

	ch0.Mu.Lock()
	rmID := ch0.NextFreeRoomIDLocked()
	rm := NewRoomModel(rmID, ch0, mgr, mgr)
	rm.Name = "Full 16/16 Test"
	rm.MapID = 4
	rm.Stage = 0
	rm.RoomType = RoomCondDeathMatch
	rm.BalanceType = 1
	rm.SetSlotCount(16, true, false)
	rm.CountMaxSlots = 16
	ch0.AddRoomLocked(rm)
	ch0.Mu.Unlock()

	rm.Mu.Lock()
	hSlot := rm.AddPlayer(human, TeamFR)
	rm.Leader = hSlot
	rm.Mu.Unlock()

	for i := 0; i < 6; i++ {
		sim.step()
	}

	rm.Mu.Lock()
	frCnt, ctCnt := 0, 0
	for _, sl := range rm.Slots {
		if sl != nil && sl.ID < 16 && sl.PlayerID > 0 {
			if sl.Team == TeamFR {
				frCnt++
			} else {
				ctCnt++
			}
		}
	}
	total := rm.GetCountPlayers()
	rm.Mu.Unlock()

	if total != 16 || frCnt != 8 || ctCnt != 8 {
		t.Fatalf("expected 16-slot human room to fill 16/16 (8v8), got total=%d (FR=%d, CT=%d)", total, frCnt, ctCnt)
	}
}
