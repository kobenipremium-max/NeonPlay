package game

import (
	"context"
	"testing"
	"time"

	"pb-go/internal/config"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

func setupPvPTestRoom(t *testing.T, players []struct {
	id   int64
	team int
}) (*Manager, *RoomModel, []*GameClient, *bombCapSvc) {
	t.Helper()
	ctx, cancel := context.WithCancel(context.Background())
	t.Cleanup(cancel)

	svc := &bombCapSvc{
		accs: make(map[int64]*shared.Account),
		sent: make(map[int64][][]byte),
	}
	mgr := NewManager(ctx, &config.Config{}, nil, nil, nil, nil, nil, nil, nil)
	ch := &ChannelModel{ID: 0, ServerID: 1, Type: 1, MaxRooms: 10}
	rm := NewRoomModel(1, ch, svc, mgr)
	rm.RoomType = RoomCondDeathMatch
	rm.Stage = 0 // Pure PvP, no bots
	rm.MapID = 4
	rm.GenerateSeed()

	t.Cleanup(func() {
		rm.Mu.Lock()
		rm.Destroyed = true
		rm.StopTimers()
		rm.Mu.Unlock()
	})

	clients := make([]*GameClient, 0, len(players))
	for i, spec := range players {
		acc := shared.NewAccount(time.Now().Add(-10 * time.Second))
		acc.PlayerID = spec.id
		acc.Nickname = "Player" + string(rune('A'+i))
		acc.Room = rm
		acc.ChannelID = ch.ID
		acc.ServerID = ch.ServerID
		acc.SlotID = -1
		svc.accs[acc.PlayerID] = acc

		slot := rm.AddPlayer(acc, spec.team)
		if slot < 0 {
			t.Fatalf("failed to add player %d to team %d", spec.id, spec.team)
		}
		if i == 0 {
			rm.Leader = slot
		}

		pid := acc.PlayerID
		gc := &GameClient{
			Mgr:    mgr,
			Player: acc,
			sendHook: func(b []byte) {
				svc.Send(acc, b)
			},
		}
		mgr.mu.Lock()
		mgr.accounts[pid] = acc
		mgr.clients[pid] = gc
		mgr.mu.Unlock()
		clients = append(clients, gc)
	}
	return mgr, rm, clients, svc
}

func readAckCode(pkt []byte) (uint16, uint32) {
	r := pb.NewReader(pkt)
	op, _ := r.ReadH()
	if op == 5124 {
		_, _ = r.ReadH()
		_, _ = r.ReadC()
		code, _ := r.ReadD()
		return op, code
	}
	return op, 0
}

func enterPreStart(t *testing.T, rm *RoomModel, clients ...*GameClient) {
	t.Helper()
	for _, gc := range clients {
		sl := rm.GetSlot(gc.Player.SlotID)
		if sl == nil || sl.State != SlotStateLOAD {
			t.Fatalf("expected player %d in SlotStateLOAD before PreStartBattle, got %v", gc.Player.PlayerID, sl)
		}
		sl.State = SlotStatePRESTART
	}
	rm.State = RoomStatePRE_BATTLE
}

func TestPvPRoomStartWithoutBots(t *testing.T) {
	t.Run("1v1_opposing_ready_starts_and_spawns", func(t *testing.T) {
		_, rm, clients, _ := setupPvPTestRoom(t, []struct {
			id   int64
			team int
		}{
			{id: 101, team: TeamFR},
			{id: 102, team: TeamCT},
		})

		// Guest clicks READY
		clients[1].handleReadyBattle(pb.NewReader([]byte{0}))
		if rm.Slots[rm.Leader].State != SlotStateNORMAL {
			t.Fatalf("expected leader normal, got %d", rm.Slots[rm.Leader].State)
		}
		if rm.Slots[clients[1].Player.SlotID].State != SlotStateREADY {
			t.Fatalf("expected guest READY, got %d", rm.Slots[clients[1].Player.SlotID].State)
		}

		// Leader clicks START
		clients[0].handleReadyBattle(pb.NewReader([]byte{0}))
		if rm.State != RoomStateLOADING {
			t.Fatalf("expected RoomStateLOADING, got %d", rm.State)
		}

		// Simulate PreStartBattle having transitioned slots to PRESTART and room to PRE_BATTLE
		enterPreStart(t, rm, clients[0], clients[1])

		// Both complete loading and send STARTBATTLE (Op 5131)
		clients[0].handleStartBattle()
		clients[1].handleStartBattle()
		if rm.State != RoomStateBATTLE {
			t.Fatalf("expected RoomStateBATTLE after both STARTBATTLE, got %d", rm.State)
		}
	})

	t.Run("1v1_opposing_not_ready_returns_error", func(t *testing.T) {
		_, rm, clients, svc := setupPvPTestRoom(t, []struct {
			id   int64
			team int
		}{
			{id: 201, team: TeamFR},
			{id: 202, team: TeamCT},
		})

		clients[0].handleReadyBattle(pb.NewReader([]byte{0}))
		if rm.State != RoomStateREADY {
			t.Fatalf("expected RoomStateREADY, got %d", rm.State)
		}
		pkts := svc.packets(201)
		if len(pkts) == 0 {
			t.Fatal("expected ReadyBattleAck error packet")
		}
		op, code := readAckCode(pkts[len(pkts)-1])
		if op != 5124 || code != 0x80001009 {
			t.Fatalf("expected Op 5124 code 0x80001009, got op=%d code=0x%x", op, code)
		}
	})

	t.Run("solo_player_no_bots_starts_and_spawns", func(t *testing.T) {
		_, rm, clients, _ := setupPvPTestRoom(t, []struct {
			id   int64
			team int
		}{
			{id: 301, team: TeamFR},
		})

		clients[0].handleReadyBattle(pb.NewReader([]byte{0}))
		if rm.State != RoomStateLOADING {
			t.Fatalf("expected RoomStateLOADING for solo PvP room, got %d", rm.State)
		}
		enterPreStart(t, rm, clients[0])
		clients[0].handleStartBattle()
		if rm.State != RoomStateBATTLE {
			t.Fatalf("expected RoomStateBATTLE for solo PvP room, got %d", rm.State)
		}
	})

	t.Run("same_team_players_no_bots_starts_and_spawns", func(t *testing.T) {
		_, rm, clients, _ := setupPvPTestRoom(t, []struct {
			id   int64
			team int
		}{
			{id: 401, team: TeamFR},
			{id: 402, team: TeamFR},
		})

		clients[1].handleReadyBattle(pb.NewReader([]byte{0}))
		clients[0].handleReadyBattle(pb.NewReader([]byte{0}))
		if rm.State != RoomStateLOADING {
			t.Fatalf("expected RoomStateLOADING for same-team PvP room, got %d", rm.State)
		}
		enterPreStart(t, rm, clients[0], clients[1])
		clients[0].handleStartBattle()
		clients[1].handleStartBattle()
		if rm.State != RoomStateBATTLE {
			t.Fatalf("expected RoomStateBATTLE for same-team PvP room, got %d", rm.State)
		}
	})

	t.Run("1v1_bomb_mode_starts_immediately_without_countdown_abort", func(t *testing.T) {
		_, rm, clients, _ := setupPvPTestRoom(t, []struct {
			id   int64
			team int
		}{
			{id: 501, team: TeamFR},
			{id: 502, team: TeamCT},
		})
		rm.RoomType = RoomCondBomb

		clients[1].handleReadyBattle(pb.NewReader([]byte{0}))
		clients[0].handleReadyBattle(pb.NewReader([]byte{0}))
		if rm.State != RoomStateLOADING {
			t.Fatalf("expected RoomStateLOADING for 1v1 Bomb mode, got %d", rm.State)
		}
	})

	t.Run("2v1_same_team_ready_opposing_unready_returns_0x80001009_no_false_countdown", func(t *testing.T) {
		_, rm, clients, svc := setupPvPTestRoom(t, []struct {
			id   int64
			team int
		}{
			{id: 601, team: TeamFR},
			{id: 602, team: TeamFR},
			{id: 603, team: TeamCT},
		})
		rm.RoomType = RoomCondBomb

		// Only teammate is ready; opposing CT is NOT ready
		clients[1].handleReadyBattle(pb.NewReader([]byte{0}))
		clients[0].handleReadyBattle(pb.NewReader([]byte{0}))
		if rm.State != RoomStateREADY {
			t.Fatalf("expected RoomStateREADY (no false countdown), got %d", rm.State)
		}
		pkts := svc.packets(601)
		if len(pkts) == 0 {
			t.Fatal("expected ReadyBattleAck error packet")
		}
		op, code := readAckCode(pkts[len(pkts)-1])
		if op != 5124 || code != 0x80001009 {
			t.Fatalf("expected Op 5124 code 0x80001009, got op=%d code=0x%x", op, code)
		}
	})

	t.Run("countdown_stop_by_slot_checks_opposing_team", func(t *testing.T) {
		_, rm, clients, _ := setupPvPTestRoom(t, []struct {
			id   int64
			team int
		}{
			{id: 701, team: TeamFR},
			{id: 702, team: TeamCT},
			{id: 703, team: TeamCT},
		})
		rm.RoomType = RoomCondBomb
		rm.State = RoomStateCOUNTDOWN
		rm.Slots[rm.Leader].State = SlotStateREADY
		rm.Slots[clients[1].Player.SlotID].State = SlotStateREADY
		rm.Slots[clients[2].Player.SlotID].State = SlotStateREADY

		// Unready one CT while another CT is still READY: countdown stays active
		rm.ChangeSlotState(clients[1].Player.SlotID, SlotStateNORMAL, false)
		stopCountDownBySlotLocked(rm, clients[1].Player.SlotID)
		if rm.State != RoomStateCOUNTDOWN {
			t.Fatalf("expected countdown to stay active while opposing CT still ready, got state %d", rm.State)
		}

		// Unready last opposing CT: countdown must abort
		rm.ChangeSlotState(clients[2].Player.SlotID, SlotStateNORMAL, false)
		stopCountDownBySlotLocked(rm, clients[2].Player.SlotID)
		if rm.State != RoomStateREADY {
			t.Fatalf("expected countdown to abort when opposing team has 0 ready, got state %d", rm.State)
		}
	})

	t.Run("ffa_leader_in_nonzero_slot_starts_when_slot0_ready", func(t *testing.T) {
		_, rm, clients, _ := setupPvPTestRoom(t, []struct {
			id   int64
			team int
		}{
			{id: 801, team: TeamFR}, // slot 0
			{id: 802, team: TeamCT}, // slot 1 -> make leader
		})
		rm.RoomType = RoomCondFreeForAll
		rm.Leader = clients[1].Player.SlotID

		clients[0].handleReadyBattle(pb.NewReader([]byte{0})) // slot 0 ready
		clients[1].handleReadyBattle(pb.NewReader([]byte{0})) // leader in slot 1 starts
		if rm.State != RoomStateLOADING {
			t.Fatalf("expected RoomStateLOADING for FFA with leader in nonzero slot, got %d", rm.State)
		}
	})
}
