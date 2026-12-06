package game

import (
	"encoding/binary"
	"log"
	"os"
	"strings"
	"time"

	"pb-go/internal/auth"
	"pb-go/internal/match/core"
	matchsrv "pb-go/internal/match/server"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
	"pb-go/internal/ticket"
)

const (
	barefistID         = 323001
	charaDeathMax      = 10
	kmPiercing         = 1
	kmMassKill         = 2
	kmChainStopper     = 4
	kmHeadshot         = 8
	kmChainHeadshot    = 16
	kmChainSlugger     = 32
	kmSuicide          = 64
	kmObjectDefense    = 128
	c4TimeSec           = 42
	MatchExpMultiplier  = shared.MatchExpMultiplier
	MatchGoldMultiplier = shared.MatchGoldMultiplier
)

var (
	bombFuseDuration   = time.Duration(c4TimeSec) * time.Second
	bombSyncInterval   = time.Second
	roundRestartDelay  = 8 * time.Second
	teamSwapStartDelay = 5250 * time.Millisecond
)

func killScore(flag int) int {
	switch flag {
	case kmPiercing, kmMassKill:
		return 6
	case kmChainStopper:
		return 8
	case kmHeadshot:
		return 10
	case kmChainHeadshot:
		return 14
	case kmChainSlugger:
		return 6
	case kmSuicide:
		return 0
	case kmObjectDefense:
		return 7
	default:
		return 5
	}
}

func stopCountDownLocked(r *RoomModel, typ int, refresh bool) {
	if r.State != RoomStateCOUNTDOWN {
		return
	}
	r.State = RoomStateREADY
	if refresh {
		r.UpdateRoomInfo()
	}
	if r.CountdownTimer != nil {
		r.CountdownTimer.Stop()
		r.CountdownTimer = nil
	}
	r.SendToPlayers(CountdownAck(typ), r.GetAllPlayers(-1, -1))
}

func stopCountDownBySlotLocked(r *RoomModel, slotID int) {
	if r.State != RoomStateCOUNTDOWN {
		return
	}
	if slotID == r.Leader {
		stopCountDownLocked(r, 255, true)
		return
	}
	leader := r.Slots[r.Leader]
	if leader == nil {
		return
	}
	if r.RoomType == RoomCondFreeForAll {
		if r.GetReadyPlayers() < 2 {
			r.ChangeSlotState(r.Leader, SlotStateNORMAL, false)
			stopCountDownLocked(r, 254, true)
		}
		return
	}
	otherTeam := TeamCT
	if leader.Team == TeamCT {
		otherTeam = TeamFR
	}
	if r.GetPlayingPlayers(otherTeam, SlotStateREADY, 0, -1) == 0 {
		r.ChangeSlotState(r.Leader, SlotStateNORMAL, false)
		stopCountDownLocked(r, 254, true)
	}
}

func readyCountsLocked(r *RoomModel) (fr, ct, enemies int) {
	ffa := 0
	for _, s := range r.Slots {
		if s.State != SlotStateREADY {
			continue
		}
		if s.PlayerID > 0 && r.Svc != nil {
			if a := r.Svc.GetAccount(s.PlayerID); a != nil && a.IsBotSim {
				continue
			}
		}
		if r.RoomType == RoomCondFreeForAll && s.ID != r.Leader {
			ffa++
			continue
		}
		if s.Team == TeamFR {
			fr++
		} else {
			ct++
		}
	}
	if r.RoomType == RoomCondFreeForAll {
		enemies = ffa
	} else if r.Leader%2 == 0 {
		enemies = ct
	} else {
		enemies = fr
	}
	return fr, ct, enemies
}

func check4vs4Locked(r *RoomModel, leader bool, fr, ct int) bool {
	if !leader {
		return fr+ct >= 8
	}
	excess := fr + ct + 1 - 8
	if excess <= 0 {
		return false
	}
	for i := 15; i >= 0 && excess > 0; i-- {
		if i == r.Leader {
			continue
		}
		if r.Slots[i].State == SlotStateREADY {
			r.Slots[i].State = SlotStateNORMAL
			excess--
		}
	}
	r.UpdateSlotsInfo()
	return true
}

func (c *GameClient) handleCreateRoom(r *pb.Reader) {
	p := c.Player
	if p == nil || p.Nickname == "" {
		c.sendPacket(CreateRoomAck(0x80000000, nil))
		return
	}
	body, _ := r.ReadB(r.Remaining())
	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		// A retry can arrive after the room was committed but before the client saw its ACK.
		if rm == c.lastCreatedRoom && string(body) == c.lastCreateBody &&
			!rm.Destroyed && rm.State == RoomStateREADY && rm.Leader == 0 && p.SlotID == 0 &&
			rm.Slots[0].PlayerID == p.PlayerID {
			ack := CreateRoomAck(0, rm)
			slots := SlotInfoAck(rm, false)
			rm.Mu.Unlock()
			c.sendPacket(ack)
			c.sendPacket(slots)
			return
		}
		rm.Mu.Unlock()
		c.sendPacket(CreateRoomAck(0x80000000, nil))
		return
	}
	r = pb.NewReader(body)
	// Op 3592: exact layout from roomHandlers.ts:170-177
	_, _ = r.ReadD()
	name, _ := r.ReadU(46)
	mapID, _ := r.ReadC()
	rule, _ := r.ReadC()
	stage, _ := r.ReadC()
	roomType, _ := r.ReadC()
	reqState, _ := r.ReadC()
	countPlayers, _ := r.ReadC()
	slotCount, _ := r.ReadC()
	ping, _ := r.ReadC()
	weaponsFlag, _ := r.ReadH()
	stageFlag, _ := r.ReadD()
	_, _ = r.ReadH()
	newInt, _ := r.ReadD()
	_, _ = r.ReadH()
	_, _ = r.ReadU(66)
	killTime, _ := r.ReadD()
	limit, _ := r.ReadC()
	watchRule, _ := r.ReadC()
	balanceType, _ := r.ReadH()
	rndMaps, _ := r.ReadB(24)
	cdByte, _ := r.ReadC()
	cd := 3
	if cdByte == 0 {
		cd = 5
	}
	leaderAddr, _ := r.ReadB(4)
	killCam, _ := r.ReadC()
	_, _ = r.ReadH()
	password, _ := r.ReadS(4)
	_, _ = r.ReadB(68)
	aiCount, _ := r.ReadC()
	aiLevel, _ := r.ReadC()
	aiType, _ := r.ReadC()

	now := c.Mgr.Cfg.Now()
	if p.DurationSince("createRoom", now) < 4.0 {
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	if ch == nil {
		c.sendPacket(CreateRoomAck(0x80000000, nil))
		return
	}
	p.Touch("createRoom", now)

	ch.Mu.Lock()
	roomID := ch.NextFreeRoomIDLocked()
	if roomID < 0 {
		ch.Mu.Unlock()
		c.sendPacket(CreateRoomAck(0x80000000, nil))
		return
	}
	rm := NewRoomModel(roomID, ch, c.Mgr, c.Mgr)
	rm.Name = strings.TrimSpace(name)
	if rm.Name == "" {
		rm.Name = "Room"
	}
	rm.MapID = int(mapID)
	rm.Rule = int(rule)
	rm.Stage = int(stage)
	rm.RoomType = int(roomType)
	rm.GenerateSeed()
	if int(reqState) < RoomStateREADY {
		rm.State = RoomStateREADY
	} else {
		rm.State = int(reqState)
	}
	rm.LeaderName = p.Nickname
	rm.Ping = int(ping)
	rm.WeaponsFlag = int(weaponsFlag)
	rm.Flag = int(stageFlag)
	rm.NewInt = int(newInt)
	bot := rm.IsBotMode()
	if bot && rm.ChannelType == 4 {
		ch.Mu.Unlock()
		c.sendPacket(CreateRoomAck(0x8000107d, nil))
		return
	}
	rm.KillTime = int(killTime)
	if ch.Type == 4 {
		rm.Limit = 1
	} else {
		rm.Limit = int(limit)
	}
	if rm.RoomType == RoomCondAce {
		rm.WatchRuleFlag = 142
	} else {
		rm.WatchRuleFlag = int(watchRule)
	}
	rm.BalanceType = int(balanceType)
	copy(rm.RandomMaps[:], rndMaps)
	rm.CountdownIG = cd
	copy(rm.LeaderAddr[:], leaderAddr)
	rm.KillCam = int(killCam)
	rm.Password = strings.TrimSpace(password)
	if bot {
		rm.AICount = int(aiCount)
		rm.AILevel = int(aiLevel)
		rm.AIType = int(aiType)
	}
	rm.SetSlotCount(int(slotCount), true, false)
	rm.CountPlayers = int(countPlayers)
	rm.CountMaxSlots = int(slotCount)

	// The room is new and unpublished. Keep it locked until its owner is seated.
	rm.Mu.Lock()
	ch.AddRoomLocked(rm)
	ch.Mu.Unlock()

	if rm.AddPlayer(p, -1) < 0 {
		rm.Destroyed = true
		ch.RemoveRoom(rm.RoomID)
		rm.Mu.Unlock()
		c.sendPacket(CreateRoomAck(0x80000000, nil))
		return
	}

	p.LastRoomPage = 0
	p.LastPlayerPage = 0
	c.lastCreatedRoom, c.lastCreateBody = rm, string(body)
	ack := CreateRoomAck(0, rm)
	var slots []byte
	if bot {
		slots = SlotInfoAck(rm, false)
	}
	rm.Mu.Unlock()
	c.sendPacket(ack)
	if slots != nil {
		c.sendPacket(slots)
	}
}

func (c *GameClient) handleJoinRoom(r *pb.Reader) {
	// Op 3585
	roomID, err := r.ReadD()
	if err != nil {
		return
	}
	pwd, _ := r.ReadS(4)
	pwd = strings.TrimSpace(pwd)
	_, _ = r.ReadC() // bypass byte ignored
	stealth := false
	if r.Remaining() >= 1 {
		b, _ := r.ReadC()
		stealth = b == 1
	}
	p := c.Player
	if p == nil {
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	if p.Nickname == "" || p.Room != nil || ch == nil {
		c.Session.Send(JoinRoomAck(0x80001004, nil, nil))
		return
	}
	rm := ch.GetRoom(int(roomID))
	if rm == nil || rm.GetLeader() == nil {
		c.Session.Send(JoinRoomAck(0x80001004, nil, nil))
		return
	}
	if rm.RoomType == RoomCondTutorial {
		c.Session.Send(JoinRoomAck(0x8000107c, nil, nil))
		return
	}

	rm.Mu.Lock()
	if rm.Password != "" && pwd != rm.Password && p.Rank != 53 && !p.IsGM() {
		rm.Mu.Unlock()
		c.Session.Send(JoinRoomAck(0x80001005, nil, nil))
		return
	}
	if rm.Limit == 1 && rm.State >= RoomStateCOUNTDOWN && !p.IsGM() {
		rm.Mu.Unlock()
		c.Session.Send(JoinRoomAck(0x80001013, nil, nil))
		return
	}
	for _, kid := range rm.KickedPlayersVote {
		if kid == p.PlayerID && !p.IsGM() {
			rm.Mu.Unlock()
			c.Session.Send(JoinRoomAck(0x8000100c, nil, nil))
			return
		}
	}
	if kickedAt, ok := rm.KickedPlayersHost[p.PlayerID]; ok && !p.IsGM() {
		elapsed := (time.Now().UnixMilli() - kickedAt) / 1000
		if elapsed < int64(c.Mgr.Cfg.IntervalEnterRoomAfterKickSeconds) {
			rm.Mu.Unlock()
			c.Session.Send(JoinRoomAck(0x8000100c, nil, nil))
			return
		}
	}

	slot := -1
	if stealth && p.IsGM() {
		slot = rm.AddStealthPlayer(p)
	} else {
		joinTeam := -1
		if rm.IsBotMode() {
			joinTeam = TeamFR
			if rm.Leader >= 0 && rm.Leader < len(rm.Slots) && rm.Slots[rm.Leader].PlayerID > 0 && rm.Svc != nil {
				if ldr := rm.Svc.GetAccount(rm.Slots[rm.Leader].PlayerID); ldr != nil && !ldr.IsBotSim {
					joinTeam = rm.Slots[rm.Leader].Team
				}
			}
		} else if rm.BalanceType > 0 {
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
			if frCnt <= ctCnt {
				joinTeam = TeamFR
			} else {
				joinTeam = TeamCT
			}
		}
		slot = rm.AddPlayer(p, joinTeam)
		if slot < 0 && joinTeam >= 0 {
			slot = rm.AddPlayer(p, -1)
		}
		if slot < 0 {
			slot = c.Mgr.replaceExternalBotLocked(rm, p, joinTeam)
		}
	}
	if slot < 0 {
		rm.Mu.Unlock()
		c.Session.Send(JoinRoomAck(0x80001003, nil, nil))
		return
	}
	if !p.IsBotSim && rm.Svc != nil {
		myTeam := rm.Slots[slot].Team
		evicted := false
		if rm.IsBotMode() {
			for _, sl := range rm.Slots {
				if sl == nil || sl.PlayerID <= 0 || sl.PlayerID == p.PlayerID || sl.Team == myTeam {
					continue
				}
				if b := rm.Svc.GetAccount(sl.PlayerID); b != nil && b.IsBotSim {
					sl.ResetSlot()
					sl.PlayerID = 0
					sl.Equipment = nil
					sl.State = SlotStateEMPTY
					b.Room = nil
					b.SlotID = -1
					b.Status.RoomID = 255
					ch.AddToLobby(b)
					evicted = true
				}
			}
		}
		if rm.Leader >= 0 && rm.Leader < len(rm.Slots) {
			if leader := rm.Svc.GetAccount(rm.Slots[rm.Leader].PlayerID); leader == nil || leader.IsBotSim {
				hasOtherHumanInBattle := false
				for _, sl := range rm.Slots {
					if sl != nil && sl.PlayerID > 0 && sl.PlayerID != p.PlayerID && sl.State >= SlotStateLOAD {
						if a := rm.Svc.GetAccount(sl.PlayerID); a != nil && !a.IsBotSim {
							hasOtherHumanInBattle = true
							break
						}
					}
				}
				if !hasOtherHumanInBattle && rm.State >= RoomStateCOUNTDOWN {
					rm.State = RoomStateREADY
					rm.FrKills = 0
					rm.CtKills = 0
					rm.FrRounds = 0
					rm.CtRounds = 0
					rm.StartTick = 0
					for _, sl := range rm.Slots {
						if sl != nil && sl.PlayerID > 0 && sl.PlayerID != p.PlayerID {
							sl.State = SlotStateREADY
						}
					}
				}
				rm.SetNewLeader(slot, SlotStateEMPTY, -1, false)
				rm.LeaderName = p.Nickname
				evicted = true
			}
		}
		if evicted {
			rm.UpdateSlotsInfo()
		}
	}
	p.LastRoomPage = 0
	p.LastPlayerPage = 0
	ch.RemoveFromLobby(p)
	onePkt := SlotOneInfoAck(p, rm)
	joinPkt := JoinRoomAck(0, p, rm)
	others := rm.GetAllPlayersExceptPid(p.PlayerID)
	rm.SendAboutSlot(p.SlotID, onePkt, others)
	rm.Mu.Unlock()

	c.Session.Send(joinPkt)
	c.Mgr.SyncPlayerToFriends(p)
}

func (m *Manager) IsExternalBotUsername(username string) bool {
	_, ok := m.externalBots[strings.ToLower(username)]
	return ok
}

func (m *Manager) isExternalBot(p *shared.Account) bool {
	return m.IsExternalBotUsername(p.Username)
}

func (m *Manager) replaceExternalBotLocked(rm *RoomModel, player *shared.Account, preferredTeam int) int {
	if player.IsBotSim || m.isExternalBot(player) || rm.Svc == nil || rm.IsBotMode() ||
		(rm.State != RoomStateREADY && rm.State != RoomStateBATTLE) {
		return -1
	}
	var bot *shared.Account
	best := 3
	for _, slot := range rm.Slots[:16] {
		if slot.PlayerID == 0 || slot.SpecGM {
			continue
		}
		candidate := rm.Svc.GetAccount(slot.PlayerID)
		if candidate == nil || !m.isExternalBot(candidate) {
			continue
		}
		priority := 0
		if preferredTeam >= 0 && slot.Team != preferredTeam {
			priority++
		}
		if slot.ID == rm.Leader {
			priority += 2
		}
		if bot == nil || priority < best {
			bot, best = candidate, priority
		}
	}
	if bot == nil {
		return -1
	}

	seat := rm.GetSlot(bot.SlotID)
	if seat.ID == rm.Leader && rm.State == RoomStateREADY {
		for _, slot := range rm.Slots[:16] {
			if slot.PlayerID != 0 && slot.ID != seat.ID {
				rm.SetNewLeader(slot.ID, SlotStateEMPTY, seat.ID, false)
				rm.SendToPlayers(ErrAck(3616, uint32(slot.ID)), rm.GetAllPlayers(-1, -1, -1))
				break
			}
		}
	}
	// Use ordinary disconnect so the match socket accepts the next occupant of the same slot.
	removePlayerLocked(m, rm, bot, true, 0)
	return rm.AddPlayer(player, seat.Team)
}

func (c *GameClient) handleChangeRoomInfo(r *pb.Reader) {
	// Op 3640
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	_, _ = r.ReadD()
	name, _ := r.ReadU(46)
	mapID, _ := r.ReadC()
	rule, _ := r.ReadC()
	stage, _ := r.ReadC()
	roomType, _ := r.ReadC()
	_, _ = r.ReadC()
	_, _ = r.ReadC()
	slotCount, _ := r.ReadC()
	_, _ = r.ReadC()
	weaponsFlag, _ := r.ReadH()
	flag, _ := r.ReadD()
	_, _ = r.ReadH()
	_, _ = r.ReadD()
	_, _ = r.ReadH()
	_, _ = r.ReadU(66)
	killTime, _ := r.ReadD()
	limit, _ := r.ReadC()
	watchRule, _ := r.ReadC()
	balanceType, _ := r.ReadH()
	var rndMaps []byte
	var countdown, killCam, aiCount, aiLevel uint8
	var leaderAddr []byte
	var applyPwd bool
	var newPwd string
	if r.Remaining() >= 24+1+4+1+2 {
		rndMaps, _ = r.ReadB(24)
		countdown, _ = r.ReadC()
		leaderAddr, _ = r.ReadB(4)
		killCam, _ = r.ReadC()
		_, _ = r.ReadH()
	}
	if r.Remaining() >= 2 {
		aiCount, _ = r.ReadC()
		aiLevel, _ = r.ReadC()
	}
	if r.Remaining() >= 5 {
		if ap, err := r.ReadC(); err == nil && ap == 1 {
			applyPwd = true
			newPwd, _ = r.ReadS(4)
		}
	}

	rm.Mu.Lock()
	if rm.Leader != p.SlotID && !p.IsGM() {
		rm.Mu.Unlock()
		return
	}
	mapOrModeChanged := rm.MapID != int(mapID) || rm.Rule != int(rule) || rm.Stage != int(stage) || rm.RoomType != int(roomType) || rm.WeaponsFlag != int(weaponsFlag)
	if strings.TrimSpace(name) != "" {
		rm.Name = strings.TrimSpace(name)
	}
	rm.MapID = int(mapID)
	rm.Rule = int(rule)
	rm.Stage = int(stage)
	rm.RoomType = int(roomType)
	rm.WeaponsFlag = int(weaponsFlag)
	rm.Flag = int(flag)
	rm.KillTime = int(killTime)
	rm.Limit = int(limit)
	rm.WatchRuleFlag = int(watchRule)
	rm.BalanceType = int(balanceType)
	if len(rndMaps) == 24 {
		copy(rm.RandomMaps[:], rndMaps)
	}
	if countdown > 0 {
		rm.CountdownIG = int(countdown)
	}
	if len(leaderAddr) == 4 {
		copy(rm.LeaderAddr[:], leaderAddr)
	}
	rm.KillCam = int(killCam)
	if applyPwd {
		rm.Password = strings.TrimSpace(newPwd)
	}
	if rm.IsBotMode() {
		if aiCount > 0 {
			rm.AICount = int(aiCount)
		}
		if aiLevel > 0 {
			rm.AILevel = int(aiLevel)
		}
	}
	if slotCount > 0 && slotCount <= 16 {
		rm.SetSlotCount(int(slotCount), false, true)
	}
	if mapOrModeChanged {
		for _, sl := range rm.Slots {
			if sl != nil && sl.ID != rm.Leader && sl.PlayerID != 0 && sl.State == SlotStateREADY {
				sl.State = SlotStateNORMAL
			}
		}
	}
	rm.UpdateRoomInfo()
	rm.SendToPlayers(RoomOptionInfoAck(rm), rm.GetAllPlayers(-1, 0))
	rm.UpdateSlotsInfo()
	rm.Mu.Unlock()
}

func (c *GameClient) handlePersonalTeamChange(r *pb.Reader) {
	// Op 3609
	teamReq, e1 := r.ReadSignedD()
	target, e2 := r.ReadC()
	if e1 != nil || e2 != nil {
		return
	}
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil || int(teamReq) == -1 {
		return
	}
	rm.Mu.Lock()
	defer rm.Mu.Unlock()
	if rm.ChangingSlots {
		return
	}
	cur := rm.GetSlot(p.SlotID)
	if cur == nil || cur.State != SlotStateNORMAL {
		return
	}
	rm.ChangingSlots = true
	defer func() { rm.ChangingSlots = false }()

	ns := rm.GetSlot(int(target))
	if ns == nil || ns.Team != int(teamReq) || ns.PlayerID != 0 || ns.State != SlotStateEMPTY {
		return
	}
	if ns.ID >= 16 && !p.IsGM() {
		return
	}
	if cur.Stealth && ns.ID < 16 {
		return
	}
	oldID := cur.ID
	stealth := cur.Stealth
	ns.ResetSlot()
	ns.State = SlotStateNORMAL
	ns.PlayerID = p.PlayerID
	ns.Equipment = p.Equipment
	ns.Stealth = stealth
	if ns.ID == 16 || ns.ID == 17 {
		ns.SpecGM = true
		ns.ViewType = 2
	}
	cur.ResetSlot()
	cur.Stealth = false
	cur.State = SlotStateEMPTY
	cur.PlayerID = 0
	cur.Equipment = nil
	cur.SpecGM = false
	cur.ViewType = 0
	if rm.Leader == oldID {
		rm.LeaderName = p.Nickname
		rm.Leader = ns.ID
	}
	p.SlotID = ns.ID
	pkt := TeamBalanceAck([]SlotChange{{OldID: oldID, NewID: ns.ID, OldState: cur.ClientState(), NewState: ns.ClientState()}}, rm.Leader, 0)
	rm.SendToPlayers(pkt, rm.GetAllPlayers(-1, -1))
	rm.UpdateSlotsInfo()
}

func (c *GameClient) handleTotalTeamChange() {
	// Op 3619
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	rm.Mu.Lock()
	defer rm.Mu.Unlock()
	if rm.Leader != p.SlotID && !p.IsGM() {
		return
	}
	var changes []SlotChange
	for i := 0; i < 16; i += 2 {
		s0 := rm.Slots[i]
		s1 := rm.Slots[i+1]
		if s0.PlayerID == 0 && s1.PlayerID == 0 {
			continue
		}
		tmpPID, tmpState, tmpEq := s0.PlayerID, s0.State, s0.Equipment
		s0.PlayerID, s0.State, s0.Equipment = s1.PlayerID, s1.State, s1.Equipment
		s1.PlayerID, s1.State, s1.Equipment = tmpPID, tmpState, tmpEq
		if s0.PlayerID > 0 {
			if a := c.Mgr.GetAccount(s0.PlayerID); a != nil {
				a.SlotID = s0.ID
			}
		}
		if s1.PlayerID > 0 {
			if a := c.Mgr.GetAccount(s1.PlayerID); a != nil {
				a.SlotID = s1.ID
			}
		}
		if rm.Leader == s0.ID {
			rm.Leader = s1.ID
		} else if rm.Leader == s1.ID {
			rm.Leader = s0.ID
		}
		changes = append(changes, SlotChange{OldID: s1.ID, NewID: s0.ID, OldState: s1.ClientState(), NewState: s0.ClientState()})
	}
	rm.SendToPlayers(TeamBalanceAck(changes, rm.Leader, 2), rm.GetAllPlayers(-1, -1))
	rm.UpdateSlotsInfo()
}

func (c *GameClient) handleChangeSlot(r *pb.Reader) {
	// Op 3604: D slot (0x10000000 bit = open/close flag on slot)
	rawSlot, err := r.ReadD()
	if err != nil {
		return
	}
	slotIdx := int(rawSlot & 0x0fffffff)
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	rm.Mu.Lock()
	if rm.Leader != p.SlotID && !p.IsGM() {
		rm.Mu.Unlock()
		c.Session.Send(ChangeSlotAck(0x800010a6))
		return
	}
	s := rm.GetSlot(int(slotIdx))
	if s == nil {
		rm.Mu.Unlock()
		return
	}
	if s.PlayerID > 0 && s.PlayerID != p.PlayerID {
		if target := c.Mgr.GetAccount(s.PlayerID); target != nil {
			removePlayerLocked(c.Mgr, rm, target, true, 1)
		}
	} else if s.State == SlotStateEMPTY {
		s.State = SlotStateCLOSE
	} else if s.State == SlotStateCLOSE {
		s.State = SlotStateEMPTY
	}
	rm.UpdateSlotsInfo()
	rm.Mu.Unlock()
	c.Session.Send(ChangeSlotAck(0))
}

func (c *GameClient) handleChangeLeader(r *pb.Reader) {
	// Op 3615: D slot
	slotIdx, err := r.ReadD()
	if err != nil {
		return
	}
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	rm.Mu.Lock()
	defer rm.Mu.Unlock()
	if rm.Leader != p.SlotID && !p.IsGM() {
		return
	}
	target := rm.GetSlot(int(slotIdx))
	if target == nil || target.PlayerID == 0 {
		return
	}
	if rm.State >= RoomStateLOADING {
		handoffLeaderLocked(c.Mgr, rm, int(slotIdx))
		return
	}
	rm.SetNewLeader(int(slotIdx), SlotStateEMPTY, -1, false)
	rm.SendToPlayers(ErrAck(3616, uint32(slotIdx)), rm.GetAllPlayers(-1, -1))
	rm.UpdateSlotsInfo()
}

func (c *GameClient) handleRequestMain() {
	// Op 3611
	p := c.Player
	rm := roomOf(p)
	if p == nil {
		return
	}
	if rm == nil {
		c.Session.Send(ErrAck(3612, 0x80000000))
		return
	}
	gm := p.IsGM()
	rm.Mu.Lock()
	defer rm.Mu.Unlock()
	if (rm.State != RoomStateREADY && !gm) || rm.Leader == p.SlotID || rm.GetSlot(p.SlotID) == nil {
		return
	}
	all := rm.GetAllPlayers(-1, -1, -1)
	if len(all) == 0 {
		return
	}
	take := func() {
		if rm.State >= RoomStateLOADING {
			handoffLeaderLocked(c.Mgr, rm, p.SlotID)
			rm.RequestRoomMaster = nil
			return
		}
		rm.SetNewLeader(p.SlotID, SlotStateEMPTY, -1, false)
		rm.SendToPlayers(ErrAck(3616, uint32(p.SlotID)), all)
		rm.UpdateSlotsInfo()
		rm.RequestRoomMaster = nil
	}
	if gm {
		take()
		return
	}
	need := len(all)/2 + 1
	already := false
	for _, pid := range rm.RequestRoomMaster {
		if pid == p.PlayerID {
			already = true
			break
		}
	}
	if !already {
		rm.RequestRoomMaster = append(rm.RequestRoomMaster, p.PlayerID)
		if len(rm.RequestRoomMaster) < need {
			rm.SendToPlayers(ErrAck(3612, uint32(p.SlotID)), all)
		}
	}
	if len(rm.RequestRoomMaster) >= need {
		take()
	}
}

func startBattleLocked(mgr *Manager, r *RoomModel, updInfo bool) {
	if (r.Flag&StageFlagRANDOM_MAP) != 0 && !r.IsBotMode() && mgr.Maps != nil {
		if id := mgr.Maps.PickRandomMap(r.RandomMaps[:], r.Rule); id >= 0 && id != r.MapID {
			r.MapID = id
			r.UpdateRoomInfo()
		}
	}
	r.State = RoomStateLOADING
	r.RequestRoomMaster = nil
	if r.IsBotMode() {
		r.IngameAILevel = r.AILevel
		for _, s := range r.Slots {
			s.AILevel = r.IngameAILevel
		}
	}
	r.StartTick = time.Now().UnixMilli()*10000 + 621355968000000000
	r.StartDate = shared.NowNum(mgr.Cfg.Now(), "yyMMddHHmm")
	bytesNormal := StartGameAck(r, false)
	bytesGM := StartGameAck(r, true)
	for _, a := range r.GetAllPlayers(SlotStateREADY, 0, -1) {
		if a.IsBotSim {
			continue
		}
		s := r.Slots[a.SlotID]
		s.WithHost = true
		s.State = SlotStateLOAD
		s.Missions = a.Mission.Clone()
		if a.IsGM() {
			mgr.SendAccount(a, bytesGM)
		} else {
			mgr.SendAccount(a, bytesNormal)
		}
	}
	if updInfo {
		r.UpdateSlotsInfo()
	}
	r.UpdateRoomInfo()
}

func startCountdownLocked(mgr *Manager, r *RoomModel) {
	r.SendToPlayers(CountdownAck(5), r.GetAllPlayers(-1, -1))
	if r.CountdownTimer != nil {
		r.CountdownTimer.Stop()
	}
	r.CountdownEnd = time.Now().UnixMilli() + 5250
	r.CountdownTimer = time.AfterFunc(5250*time.Millisecond, func() {
		r.Mu.Lock()
		defer r.Mu.Unlock()
		r.CountdownTimer = nil
		if r.State != RoomStateCOUNTDOWN || r.Destroyed {
			return
		}
		if r.Slots[r.Leader] == nil || r.Slots[r.Leader].State != SlotStateREADY {
			stopCountDownLocked(r, 255, true)
			return
		}
		enemyHumans := 0
		leaderTeam := TeamFR
		if r.Slots[r.Leader] != nil {
			leaderTeam = r.Slots[r.Leader].Team
		}
		for _, x := range r.Slots {
			if x == nil || x.PlayerID <= 0 || x.ID == r.Leader || x.SpecGM {
				continue
			}
			if r.Svc != nil {
				if a := r.Svc.GetAccount(x.PlayerID); a != nil && a.IsBotSim {
					continue
				}
			}
			if r.RoomType == RoomCondFreeForAll || x.Team != leaderTeam {
				enemyHumans++
			}
		}
		if enemyHumans > 0 {
			if r.GetCountPlayers() < 2 || r.GetReadyPlayers() < 2 {
				stopCountDownLocked(r, 254, true)
				return
			}
			if r.RoomType != RoomCondFreeForAll && (r.GetPlayingPlayers(TeamFR, SlotStateREADY, 0, -1) == 0 || r.GetPlayingPlayers(TeamCT, SlotStateREADY, 0, -1) == 0) {
				stopCountDownLocked(r, 254, true)
				return
			}
		}
		startBattleLocked(mgr, r, true)
	})
}

func (c *GameClient) handleReadyBattle(r *pb.Reader) {
	// Op 5123
	mode, _ := r.ReadC()
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	if p.DurationSince("readyBattle", now) < 0.7 {
		return
	}

	rm.Mu.Lock()
	if rm.GetLeader() == nil {
		rm.Mu.Unlock()
		return
	}
	s := rm.GetSlot(p.SlotID)
	if s == nil {
		rm.Mu.Unlock()
		return
	}
	s.SpecGM = s.Stealth || (mode == 2 && p.IsGM()) || (rm.RoomType == RoomCondAce && (s.ID < 0 || s.ID > 1))
	if s.Equipment == nil {
		rm.Mu.Unlock()
		c.sendPacket(ReadyBattleAck(0x800010ab))
		return
	}
	var ml *MapMatch
	if c.Mgr.Maps != nil {
		ml = c.Mgr.Maps.GetMapLimit(rm.MapID, rm.Rule)
	}
	bot := rm.IsBotMode()
	fr, ct, enemies := readyCountsLocked(rm)

	if rm.Leader != p.SlotID {
		if rm.Slots[rm.Leader].State >= SlotStateLOAD && rm.IsPreparing() {
			if s.State == SlotStateNORMAL {
				if ml != nil && ml.Limit == 8 && check4vs4Locked(rm, false, fr, ct) {
					rm.Mu.Unlock()
					c.sendPacket(ErrAck(3624, 0))
					return
				}
				rm.ChangeSlotState(s.ID, SlotStateLOAD, true)
				s.Missions = p.Mission.Clone()
				rbPkt := ReadyBattleAck(uint32(s.State))
				sgPkt := StartGameAck(rm, p.IsGM())
				trPkt := StartGameTransAck(rm, s, p)
				rm.SendAboutSlot(s.ID, trPkt, rm.GetAllPlayers(SlotStateREADY, 1, s.ID))
				rm.Mu.Unlock()
				p.Touch("readyBattle", now)
				c.sendPacket(rbPkt)
				c.sendPacket(sgPkt)
				return
			}
		} else if s.State == SlotStateNORMAL {
			rm.ChangeSlotState(s.ID, SlotStateREADY, true)
		} else if s.State == SlotStateREADY {
			rm.ChangeSlotState(s.ID, SlotStateNORMAL, false)
			otherTeam := TeamFR
			if rm.Leader%2 == 0 {
				otherTeam = TeamCT
			}
			if rm.State == RoomStateCOUNTDOWN && rm.GetPlayingPlayers(otherTeam, SlotStateREADY, 0, -1) == 0 {
				rm.ChangeSlotState(rm.Leader, SlotStateNORMAL, false)
				stopCountDownLocked(rm, 254, true)
			}
			rm.UpdateSlotsInfo()
		}
		rm.Mu.Unlock()
		p.Touch("readyBattle", now)
		return
	}

	// Leader clicked Start/Ready
	if rm.State != RoomStateREADY && rm.State != RoomStateCOUNTDOWN {
		rm.Mu.Unlock()
		return
	}
	if ml != nil && ml.Limit == 8 && check4vs4Locked(rm, true, fr, ct) {
		rm.Mu.Unlock()
		c.sendPacket(ErrAck(3624, 0))
		return
	}
	humanReadyOther := 0
	_, simEnemies := simBotReadyCountsLocked(rm, s.Team)
	otherTeamHumans := 0
	for _, x := range rm.Slots {
		if x == nil || x.PlayerID <= 0 || x.ID == s.ID || x.SpecGM {
			continue
		}
		if rm.Svc != nil {
			if a := rm.Svc.GetAccount(x.PlayerID); a != nil && a.IsBotSim {
				continue
			}
		}
		if x.State == SlotStateREADY {
			humanReadyOther++
		}
		if rm.RoomType == RoomCondFreeForAll || x.Team != s.Team {
			otherTeamHumans++
		}
	}
	soloOrSameTeam := !bot && enemies == 0 && simEnemies == 0 && otherTeamHumans == 0 && rm.RoomType != RoomCondAce && (rm.Channel == nil || rm.Channel.Type != 4)
	if enemies == 0 && (bot || rm.RoomType == RoomCondTutorial) {
		rm.ChangeSlotState(s.ID, SlotStateREADY, false)
		startBattleLocked(c.Mgr, rm, false)
		rm.UpdateSlotsInfo()
	} else if !bot && enemies == 0 && simEnemies > 0 {
		rm.ChangeSlotState(s.ID, SlotStateREADY, false)
		startBattleLocked(c.Mgr, rm, false)
		rm.UpdateSlotsInfo()
	} else if soloOrSameTeam {
		rm.ChangeSlotState(s.ID, SlotStateREADY, false)
		startBattleLocked(c.Mgr, rm, false)
		rm.UpdateSlotsInfo()
	} else if !bot && enemies > 0 {
		rm.ChangeSlotState(s.ID, SlotStateREADY, false)
		humanReadyTotal := humanReadyOther + 1
		if humanReadyTotal == 2 && rm.RoomType != RoomCondAce {
			startBattleLocked(c.Mgr, rm, false)
		} else if !rm.ThisModeHaveCD() {
			startBattleLocked(c.Mgr, rm, false)
		} else if rm.State == RoomStateREADY {
			if rm.RoomType == RoomCondAce && (rm.Slots[0].State != SlotStateREADY || rm.Slots[1].State != SlotStateREADY) {
				rm.ChangeSlotState(rm.Leader, SlotStateNORMAL, false)
				stopCountDownLocked(rm, 255, true)
				rm.UpdateSlotsInfo()
				rm.Mu.Unlock()
				c.sendPacket(ReadyBattleAck(0x80001009))
				p.Touch("readyBattle", now)
				return
			}
			rm.State = RoomStateCOUNTDOWN
			rm.UpdateRoomInfo()
			startCountdownLocked(c.Mgr, rm)
		} else if rm.State == RoomStateCOUNTDOWN {
			rm.ChangeSlotState(rm.Leader, SlotStateNORMAL, false)
			stopCountDownLocked(rm, 255, true)
		}
		rm.UpdateSlotsInfo()
	} else if enemies == 0 && !bot {
		rm.Mu.Unlock()
		c.sendPacket(ReadyBattleAck(0x80001009))
		p.Touch("readyBattle", now)
		return
	}
	rm.Mu.Unlock()
	p.Touch("readyBattle", now)
}

func (c *GameClient) handleLoadingStart(r *pb.Reader) {
	// Op 3657 / 3658
	nameLen, _ := r.ReadC()
	name, _ := r.ReadS(int(nameLen))
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		c.Session.Send(LoadingStartAck())
		return
	}

	rm.Mu.Lock()
	var equipPkts [][]byte
	if rm.IsPreparing() {
		s := rm.GetSlot(p.SlotID)
		if s != nil && s.State == SlotStateLOAD {
			s.PreLoadDate = time.Now().UnixMilli()
			rm.ChangeSlotState(s.ID, SlotStateRENDEZVOUS, true)
			rm.MapName = name
			if s.ID == rm.Leader {
				rm.State = RoomStateRENDEZVOUS
				rm.UpdateRoomInfo()
			}
		}
	}
	for _, o := range rm.Slots {
		if o.ID != p.SlotID && (!o.Stealth || p.IsGM()) && o.Equipment != nil && o.PlayerID > 0 && rm.Svc.GetAccount(o.PlayerID) != nil {
			equipPkts = append(equipPkts, UserEquipmentAck(rm, o))
		}
	}
	rm.Mu.Unlock()

	c.Session.Send(LoadingStartAck())
	for _, ep := range equipPkts {
		c.Session.Send(ep)
	}
}

func (c *GameClient) handleGetUserEquipment(r *pb.Reader) {
	// Op 3665 / 3666
	slotIdx, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil || int(slotIdx) == p.SlotID {
		return
	}
	rm.Mu.Lock()
	o := rm.GetSlot(int(slotIdx))
	var pkt []byte
	if o != nil && (!o.Stealth || p.IsGM()) {
		pkt = UserEquipmentAck(rm, o)
	}
	rm.Mu.Unlock()
	if pkt != nil {
		c.Session.Send(pkt)
	}
}

func simBotSkillForLevel(level int) float64 {
	if level >= 8 && level <= 9 {
		return float64(level) / 10.0
	}
	return 0.85
}

func (c *GameClient) handlePreStartBattle(r *pb.Reader) {
	// Op 5129
	mapID, e1 := r.ReadC()
	rule, e2 := r.ReadC()
	stage, e3 := r.ReadC()
	rt, e4 := r.ReadC()
	if e1 != nil || e2 != nil || e3 != nil || e4 != nil {
		return
	}
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		log.Printf("[preStart] rejected: player=%v room=%v", p != nil, rm != nil)
		c.Session.Send(PreStartBattleAck(nil, nil, "", 0, 0, true))
		return
	}
	now := c.Mgr.Cfg.Now()

	rm.Mu.Lock()
	if rm.Stage != int(stage) || rm.RoomType != int(rt) || rm.MapID != int(mapID) || rm.Rule != int(rule) {
		log.Printf("[preStart] rejected mismatch room=%d slot=%d got=(%d,%d,%d,%d) want=(%d,%d,%d,%d)",
			rm.RoomID, p.SlotID, mapID, rule, stage, rt, rm.MapID, rm.Rule, rm.Stage, rm.RoomType)
		rm.ChangeSlotState(p.SlotID, SlotStateNORMAL, true)
		rm.Mu.Unlock()
		c.Session.Send(KickBattlePlayerAck(0x8000100a))
		c.Session.Send(PreStartBattleAck(nil, nil, "", 0, 0, true))
		return
	}
	s := rm.GetSlot(p.SlotID)
	leaderAcc := rm.GetLeader()
	// Recover cleanly if LOADING_START and PRESTARTBATTLE raced while the room is already preparing.
	if rm.IsPreparing() && s != nil && s.State == SlotStateREADY {
		s.PreLoadDate = time.Now().UnixMilli()
		rm.ChangeSlotState(s.ID, SlotStateRENDEZVOUS, true)
	}
	if s == nil || !rm.IsPreparing() || s.State < SlotStateLOAD || leaderAcc == nil {
		slotState := -1
		if s != nil {
			slotState = int(s.State)
		}
		log.Printf("[preStart] rejected room=%d slot=%d rmState=%d slotState=%d hasLeader=%v",
			rm.RoomID, p.SlotID, rm.State, slotState, leaderAcc != nil)
		if s != nil {
			rm.ChangeSlotState(s.ID, SlotStateNORMAL, true)
			s.StopTiming()
		}
		rm.Mu.Unlock()
		c.Session.Send(KickBattlePlayerAck(0x8000100b))
		c.Session.Send(GiveUpBattleAck(p, 0))
		c.Session.Send(PreStartBattleAck(nil, nil, "", 0, 0, true))
		return
	}

	s.PreStartDate = time.Now().UnixMilli()
	if s.ID == rm.Leader {
		rm.State = RoomStatePRE_BATTLE
		rm.UpdateRoomInfo()
	}
	rm.ChangeSlotState(s.ID, SlotStatePRESTART, true)

	key := matchsrv.RoomKeyString(rm.UniqueRoomID, rm.Seed)
	tok := ticket.MintSignalTicket(c.Mgr.TicketSecret, key, s.ID, p.PlayerID, 0, now)
	advHost := c.Mgr.Cfg.AdvertiseHost
	if advHost == "" {
		advHost = "127.0.0.1"
	}
	preSelf := PreStartBattleAck(p, rm, advHost, 1, c.Mgr.Cfg.MatchPort, true)
	var preLeader []byte
	if s.ID != rm.Leader {
		preLeader = PreStartBattleAck(p, rm, advHost, 1, c.Mgr.Cfg.MatchPort, false)
	}
	var simBotsInfo map[string]any
	if !rm.IsBotMode() {
		allyBots, enemyBots, simRoster := simBotRosterLocked(rm, s.Team)
		if allyBots+enemyBots > 0 {
			simBotsInfo = map[string]any{
				"enemies": enemyBots,
				"allies":  allyBots,
				"skill":   simBotSkillForLevel(rm.AILevel),
				"roster":  simRoster,
			}
		}
	}
	rm.Mu.Unlock()

	sigMsg := map[string]any{
		"t":         "signalTicket",
		"ticket":    tok,
		"matchMode": "dedicated",
	}
	if simBotsInfo != nil {
		sigMsg["simBots"] = simBotsInfo
	}
	if pub := strings.TrimSpace(os.Getenv("PB_MATCH_PUBLIC_URL")); pub != "" {
		sigMsg["matchUrl"] = pub
	}
	c.Session.SendText(sigMsg)
	c.Session.Send(preSelf)
	if preLeader != nil {
		c.Mgr.SendAccount(leaderAcc, preLeader)
	}
}

func (c *GameClient) handleStartBattle() {
	// Op 5131
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	rm.Mu.Lock()
	if rm.GetLeader() == nil {
		rm.Mu.Unlock()
		return
	}
	if !rm.IsPreparing() {
		rm.ChangeSlotState(p.SlotID, SlotStateNORMAL, true)
		rm.Mu.Unlock()
		c.Session.Send(KickBattlePlayerAck(0x8000100b))
		return
	}
	s := rm.GetSlot(p.SlotID)
	if s == nil || s.State != SlotStatePRESTART {
		if s != nil {
			rm.ChangeSlotState(s.ID, SlotStateNORMAL, true)
		}
		rm.Mu.Unlock()
		c.sendPacket(KickBattlePlayerAck(0x8000100b))
		c.sendPacket(GiveUpBattleAck(p, 0))
		return
	}
	rm.ChangeSlotState(s.ID, SlotStateBATTLE_READY, true)
	s.StopTiming()
	roomPkt := ChangeRoomInfoAck(rm)

	total, fr, ctn, rdy, rFr, rCt := 0, 0, 0, 0, 0, 0
	for _, x := range rm.Slots {
		if x.State < SlotStateLOAD || x.SpecGM {
			continue
		}
		total++
		if x.Team == TeamFR {
			fr++
		} else {
			ctn++
		}
		if x.State >= SlotStateBATTLE_READY {
			rdy++
			if x.Team == TeamFR {
				rFr++
			} else {
				rCt++
			}
		}
	}
	L := rm.Slots[rm.Leader]
	lFR := L != nil && L.Team == TeamFR
	inBattle := rm.State == RoomStateBATTLE
	bot := rm.IsBotMode()
	singleSide := ctn == 0 || fr == 0
	f2 := L != nil && L.State >= SlotStateBATTLE_READY && (bot || singleSide) && (total <= 1 || (lFR && rFr > fr/2) || (!lFR && rCt > ctn/2))
	f3 := L != nil && L.State >= SlotStateBATTLE_READY && rCt > ctn/2 && rFr > fr/2
	f4 := L != nil && L.State >= SlotStateBATTLE_READY && rm.RoomType == RoomCondFreeForAll && rdy >= 2 && total >= 2
	f5 := rm.Channel != nil && rm.Channel.Type == 4 && rdy == total

	if inBattle || f2 || f3 || f4 || f5 {
		executeSpawnReadyPlayersLocked(c.Mgr, rm)
	}
	rm.Mu.Unlock()

	c.sendPacket(roomPkt)
	c.CompleteMissionBattle(rm, s, MissionBattleResult{})
}

func executeSpawnReadyPlayersLocked(mgr *Manager, r *RoomModel) {
	now := time.Now().UnixMilli()
	for _, s := range r.Slots {
		if s.State == SlotStateBATTLE_READY && s.IsPlaying == 0 && s.PlayerID > 0 {
			s.IsPlaying = 1
			s.StartTime = now
			s.State = SlotStateBATTLE
		}
	}
	r.UpdateSlotsInfo()
	if r.State == RoomStatePRE_BATTLE {
		r.BattleStart = now
		r.MatchStart = now
		r.StartTick = now*10000 + 621355968000000000
		if r.SpawnsCount == 0 {
			r.SpawnsCount = 1
		}
		setGameModeSpecificBarsLocked(r)
	}
	b1 := RoundPreStartAck(r, nil)
	b2 := RoundStartAck(r)
	b3 := RecordAck(r)
	allReady := r.GetAllPlayers(SlotStateREADY, 1, -1)
	for _, s := range r.Slots {
		P := r.Svc.GetAccount(s.PlayerID)
		if !(s.State == SlotStateBATTLE && s.IsPlaying == 1 && P != nil) {
			continue
		}
		s.IsPlaying = 2
		s.FirstRespawn = true
		r.Actors[P.PlayerID] = true
		r.SendAboutSlot(s.ID, StartBattleAck(r, s, nil), allReady)
		mgr.SendAccount(P, b1)
		mgr.SendAccount(P, b2)
		if r.State == RoomStateBATTLE {
			mgr.SendAccount(P, b3)
		}
		syncMatchRespawn(mgr, r, s, P, true)
	}
	if r.State == RoomStatePRE_BATTLE {
		r.State = RoomStateBATTLE
		r.UpdateRoomInfo()
	}
	r.UpdateSlotsInfo()
}

func (c *GameClient) handleSendPing(r *pb.Reader) {
	// Op 5146
	b, err := r.ReadB(16)
	if err != nil {
		b, err = r.ReadB(r.Remaining())
		if err != nil {
			return
		}
	}
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	rm.Mu.Lock()
	s := rm.GetSlot(p.SlotID)
	if s == nil || s.State < SlotStateBATTLE_READY {
		rm.Mu.Unlock()
		return
	}
	if rm.State == RoomStateBATTLE && rm.Leader >= 0 && rm.Leader < len(b) {
		rm.Ping = int(b[rm.Leader])
	}
	cp := make([]byte, len(b))
	copy(cp, b)
	rm.PingReports[p.SlotID] = cp
	pkt := PingAck(b)
	all := rm.GetAllPlayers(SlotStateREADY, 1, -1)
	notReady := 0
	for _, a := range all {
		x := rm.Slots[a.SlotID]
		if x != nil && x.State >= SlotStateBATTLE_READY {
			c.Mgr.SendAccount(a, pkt)
		} else {
			notReady++
		}
	}
	if len(all) > 0 && notReady == 0 {
		executeSpawnReadyPlayersLocked(c.Mgr, rm)
	}
	rm.Mu.Unlock()
}

func (c *GameClient) handleRespawn(r *pb.Reader) {
	// Op 5137: exact layout from roomHandlers.ts:680-689
	f := make([]int, 0, 16)
	for i := 0; i < 7; i++ {
		id, e1 := r.ReadD()
		_, e2 := r.ReadD()
		if e1 != nil || e2 != nil {
			return
		}
		if i < 5 {
			f = append(f, int(id))
		}
	}
	if _, e := r.ReadD(); e != nil {
		return
	}
	if _, e := r.ReadD(); e != nil {
		return
	}
	for i := 0; i < 10; i++ {
		id, e1 := r.ReadD()
		_, e2 := r.ReadD()
		if e1 != nil || e2 != nil {
			return
		}
		f = append(f, int(id))
	}
	wflags, e3 := r.ReadH()
	if e3 != nil {
		return
	}
	lastID, e4 := r.ReadD()
	_, e5 := r.ReadD()
	if e4 != nil || e5 != nil {
		return
	}
	f = append(f, int(lastID))

	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}

	rm.Mu.Lock()
	if p.Room != rm || (rm.State != RoomStateBATTLE && rm.State != RoomStatePRE_BATTLE) {
		rm.Mu.Unlock()
		return
	}
	s := rm.GetSlot(p.SlotID)
	if s == nil || s.State != SlotStateBATTLE {
		rm.Mu.Unlock()
		return
	}
	s.DeathState = DeadAlive
	s.KillsOnLife = 0
	s.LastKillState = 0
	s.RepeatLastState = false
	s.SpawnsCount++
	rm.SpawnsCount++
	s.Equipment = validateRespawnEQ(s, f)
	p.Mu.Lock()
	shared.CheckEquipedItems(s.Equipment, p.Inventory.Items, true)
	owned := make([]int, 0, len(p.Inventory.Items))
	for _, it := range p.Inventory.Items {
		if it != nil && it.Count > 0 {
			owned = append(owned, it.ID)
		}
	}
	p.Mu.Unlock()
	enforced := EnforceRoomWeapons([5]int{
		s.Equipment.WeaponPrimary,
		s.Equipment.WeaponSecondary,
		s.Equipment.WeaponMelee,
		s.Equipment.WeaponExplosive,
		s.Equipment.WeaponSpecial,
	}, owned, rm.WeaponsFlag, rm.Stage)
	s.Equipment.WeaponPrimary = enforced[0]
	s.Equipment.WeaponSecondary = enforced[1]
	s.Equipment.WeaponMelee = enforced[2]
	s.Equipment.WeaponExplosive = enforced[3]
	s.Equipment.WeaponSpecial = enforced[4]
	if wflags&8 != 0 {
		s.ItemUsages = append(s.ItemUsages, s.Equipment.WeaponPrimary)
	}
	if wflags&4 != 0 {
		s.ItemUsages = append(s.ItemUsages, s.Equipment.WeaponSecondary)
	}
	if wflags&2 != 0 {
		s.ItemUsages = append(s.ItemUsages, s.Equipment.WeaponMelee)
	}
	if wflags&1 != 0 {
		s.ItemUsages = append(s.ItemUsages, s.Equipment.WeaponExplosive)
	}
	s.ItemUsages = append(s.ItemUsages, s.Equipment.WeaponSpecial, s.Equipment.PartHead, s.Equipment.PartFace, s.Equipment.BeretItem, s.Equipment.AccessoryID)

	isFirst := s.FirstRespawn
	pkt := RespawnAck(rm, s)
	if s.SpecGM {
		if isFirst {
			c.Session.Send(pkt)
		}
	} else {
		rm.SendToPlayers(pkt, rm.GetAllPlayers(SlotStateBATTLE, 0, -1))
	}
	syncMatchRespawn(c.Mgr, rm, s, p, isFirst)
	s.FirstRespawn = false
	rm.Mu.Unlock()
}

func validateRespawnEQ(s *SlotModel, f []int) *shared.PlayerEquipment {
	e := shared.NewPlayerEquipment()
	if s.Equipment != nil {
		*e = *s.Equipment
	}
	e.WeaponPrimary = f[0]
	e.WeaponSecondary = f[1]
	e.WeaponMelee = f[2]
	e.WeaponExplosive = f[3]
	e.WeaponSpecial = f[4]
	id := f[5]
	cls := id / 100000
	side := (id % 100000) / 1000
	sp := id / 1000
	if cls == 6 {
		if side == 1 || sp == 632 {
			e.CharaRedID = id
		} else if side == 2 || sp == 664 {
			e.CharaBlueID = id
		}
	} else if cls == 15 {
		e.DinoItem = id
	}
	e.PartHead = f[6]
	e.PartFace = f[7]
	e.PartJacket = f[8]
	e.PartPocket = f[9]
	e.PartGlove = f[10]
	e.PartBelt = f[11]
	e.PartHolster = f[12]
	e.PartSkin = f[13]
	e.BeretItem = f[14]
	e.AccessoryID = f[15]
	return e
}

func (c *GameClient) handleDeath(r *pb.Reader) {
	// Op 5135
	killingType, e1 := r.ReadC()
	killsCount, e2 := r.ReadC()
	killerIdx, e3 := r.ReadC()
	weapon, e4 := r.ReadD()
	x, e5 := r.ReadT()
	y, e6 := r.ReadT()
	z, e7 := r.ReadT()
	flag, e8 := r.ReadC()
	unk, e9 := r.ReadC()
	if e1 != nil || e2 != nil || e3 != nil || e4 != nil || e5 != nil || e6 != nil || e7 != nil || e8 != nil || e9 != nil {
		return
	}
	k := &FragInfo{
		KillingType: int(killingType),
		KillsCount:  int(killsCount),
		KillerIdx:   int(killerIdx),
		Weapon:      int(weapon),
		X:           x,
		Y:           y,
		Z:           z,
		Flag:        int(flag),
		Unk:         int(unk),
	}
	for i := 0; i < k.KillsCount; i++ {
		vic, f1 := r.ReadC()
		wc, f2 := r.ReadC()
		hs, f3 := r.ReadC()
		kf, f4 := r.ReadH()
		u1, f5 := r.ReadC()
		fx, f6 := r.ReadT()
		fy, f7 := r.ReadT()
		fz, f8 := r.ReadT()
		as, f9 := r.ReadC()
		unks, f10 := r.ReadB(4)
		if f1 != nil || f2 != nil || f3 != nil || f4 != nil || f5 != nil || f6 != nil || f7 != nil || f8 != nil || f9 != nil || f10 != nil {
			return
		}
		k.Frags = append(k.Frags, FragEntry{
			Victim:      int(vic),
			WeaponClass: int(wc),
			HitspotInfo: int(hs),
			KillFlag:    int(kf),
			Unk:         int(u1),
			X:           fx,
			Y:           fy,
			Z:           fz,
			Assist:      int(as),
			Unks:        unks,
		})
	}
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	rm.Mu.Lock()
	if rm.RoundTimer != nil || rm.State < RoomStateBATTLE {
		rm.Mu.Unlock()
		return
	}
	ks := rm.GetSlot(k.KillerIdx)
	if ks == nil {
		rm.Mu.Unlock()
		return
	}
	suicide := false
	for _, fr := range k.Frags {
		if fr.Victim == k.KillerIdx {
			suicide = true
			break
		}
	}
	score := 0
	wCls := k.Weapon / 100000
	var killerMissions []MissionKillInfo

	for i := range k.Frags {
		fr := &k.Frags[i]
		v := rm.GetSlot(fr.Victim)
		if (fr.HitspotInfo >> 4) > charaDeathMax {
			fr.HitspotInfo = 0x10 | (fr.HitspotInfo & 15)
		}
		dt := fr.HitspotInfo >> 4
		nonSuic := k.KillsCount
		if suicide {
			nonSuic--
		}
		if nonSuic <= 1 {
			typ := 0
			if dt == 1 && wCls == 3 {
				typ = 6
			} else if dt == 3 {
				typ = 4
			}
			if typ == 4 || typ == 6 {
				chain := kmChainHeadshot
				single := kmHeadshot
				if typ == 6 {
					chain = kmChainSlugger
					single = 0
				}
				prevType := ks.LastKillState >> 12
				ks.LastKillState = (typ << 12) | (ks.KillsOnLife + 1)
				if ks.RepeatLastState && prevType == typ {
					if (ks.LastKillState & 0x3fff) > 1 {
						fr.KillFlag |= chain
					} else if single != 0 {
						fr.KillFlag |= single
					}
				} else {
					if single != 0 {
						fr.KillFlag |= single
					}
					ks.RepeatLastState = true
				}
			} else {
				ks.LastKillState = 0
				ks.RepeatLastState = false
			}
		} else {
			if dt == 2 || dt == 5 || dt == 7 || dt == 8 || dt == 9 || wCls == 6 {
				fr.KillFlag |= kmMassKill
			} else {
				fr.KillFlag |= kmPiercing
			}
		}
		if v == nil || (v.DeathState&DeadDead) != 0 {
			continue
		}
		if v.KillsOnLife > 3 {
			fr.KillFlag |= kmChainStopper
		}
		v.AllDeaths++
		if fr.Assist != k.KillerIdx {
			if asSlot := rm.GetSlot(fr.Assist); asSlot != nil {
				asSlot.AllAssists++
			}
		}
		if rm.RoomType != RoomCondFreeForAll {
			if ks.Team != v.Team {
				score += killScore(fr.KillFlag)
				ks.AllKills++
				if ks.DeathState == DeadAlive {
					ks.KillsOnLife++
				}
				if v.Team == TeamFR {
					rm.FrDeaths++
					rm.CtKills++
				} else {
					rm.CtDeaths++
					rm.FrKills++
				}
				if rm.IsDinoMode("DE") {
					if ks.Team == TeamFR {
						rm.FrDino += 4
					} else {
						rm.CtDino += 4
					}
				}
			}
		} else {
			ks.AllKills++
			if ks.DeathState == DeadAlive {
				ks.KillsOnLife++
			}
		}
		v.LastKillState = 0
		v.KillsOnLife = 0
		v.PassSequence = 0
		v.RepeatLastState = false
		v.DeathState = DeadDead
		v.DeathAt = time.Now().UnixMilli()
		rm.Actors[ks.PlayerID] = true
		rm.Actors[v.PlayerID] = true
		isHS := (fr.KillFlag & (kmHeadshot | kmChainHeadshot)) != 0
		if isHS && (rm.RoomType == RoomCondFreeForAll || ks.Team != v.Team) {
			ks.AllHeadshots++
		}
		killerMissions = append(killerMissions, MissionKillInfo{
			WeaponID:   k.Weapon,
			WeaponCls:  wCls,
			Headshot:   isHS,
			Piercing:   (fr.KillFlag & kmPiercing) != 0,
			VictimSlot: fr.Victim,
		})
	}
	k.Score = score
	ks.Score += score
	deathPkt := DeathAck(rm, k, ks)
	players := rm.GetAllPlayers(SlotStateBATTLE, 0, -1)
	rm.SendToPlayers(deathPkt, players)

	killerClient := c.Mgr.GetClient(ks.PlayerID)
	endMatch := shouldEndMatchLocked(rm)
	roundEndMatch, roundMatchWinner := false, -1
	if endMatch < 0 {
		roundEndMatch, roundMatchWinner = checkRoundWipeLocked(c.Mgr, rm)
	}
	rm.Mu.Unlock()

	if killerClient != nil {
		for _, km := range killerMissions {
			killerClient.CompleteMissionKills(rm, ks, km)
		}
	}
	if endMatch >= 0 {
		EndBattleWithWinner(c.Mgr, rm, endMatch)
	} else if roundEndMatch && roundMatchWinner >= 0 {
		endBattleWithWinnerOpts(c.Mgr, rm, roundMatchWinner, false)
	}
}

func shouldEndMatchLocked(r *RoomModel) int {
	if r.ThisModeHaveRounds() {
		return -1
	}
	idx := r.KillTime & 15
	if idx < 0 || idx >= len(KILLS) {
		idx = 3
	}
	killLimit := KILLS[idx]
	if r.FrKills >= killLimit {
		return TeamFR
	}
	if r.CtKills >= killLimit {
		return TeamCT
	}
	if r.GetInBattleTimeLeft() <= 0 {
		if r.FrKills >= r.CtKills {
			return TeamFR
		}
		return TeamCT
	}
	return -1
}

func (c *GameClient) handleTimerSync(r *pb.Reader) {
	// Op 5168
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	timeLeft, e1 := r.ReadD()
	_, _ = r.ReadT()
	roundByte, eRound := r.ReadC() // round
	ping, e4 := r.ReadC()
	_, _ = r.ReadC()
	latency, e6 := r.ReadH()

	rm.Mu.Lock()
	if !rm.IsBotMode() && e4 == nil && e6 == nil {
		if s := rm.GetSlot(p.SlotID); s != nil {
			s.Ping = int(ping)
			s.Latency = int(latency)
		}
	}
	endWinner := -1
	sendRoundEndOnMatch := true
	if rm.State == RoomStateBATTLE {
		allySim, enemySim := simBotCountsLocked(rm, TeamFR)
		isBotOrSim := rm.IsBotMode() || (allySim+enemySim) > 0
		timeOut := rm.GetInBattleTimeLeft() <= 0
		leaderEnd := e1 == nil && p.SlotID == rm.Leader && (timeLeft == 0 || timeLeft > 0x80000000) && (isBotOrSim || rm.GetInBattleTimeLeft() <= 15)
		if rm.ThisModeHaveRounds() {
			if !rm.ActiveC4 && rm.RoundTimer == nil && !rm.RoundEnding && (timeOut || (leaderEnd && (eRound != nil || int(roundByte) == rm.Rounds))) {
				rm.RoundEnding = true
				w := TeamCT
				if rm.IsTeamSwap() && rm.SwapRound {
					w = TeamFR
				}
				if rm.RoomType == RoomCondDestroy {
					if rm.Bar1 > rm.Bar2 {
						w = TeamFR
					} else if rm.Bar1 < rm.Bar2 {
						w = TeamCT
					} else {
						w = TeamDRAW
					}
				}
				if w == TeamFR {
					rm.FrRounds++
				} else if w == TeamCT {
					rm.CtRounds++
				}
				endMatch, matchWinner := battleEndRoundLocked(c.Mgr, rm, w, 1)
				if endMatch {
					endWinner = matchWinner
					sendRoundEndOnMatch = false
				}
			}
		} else if timeOut || leaderEnd {
			if rm.FrKills > rm.CtKills {
				endWinner = TeamFR
			} else if rm.CtKills > rm.FrKills {
				endWinner = TeamCT
			} else if isBotOrSim {
				endWinner = rm.Leader % 2
			} else {
				endWinner = TeamDRAW
			}
		}
	}
	rm.Mu.Unlock()
	if endWinner >= 0 {
		endBattleWithWinnerOpts(c.Mgr, rm, endWinner, sendRoundEndOnMatch)
	}
}

func isSimBotSlotLocked(rm *RoomModel, s *SlotModel) bool {
	if rm == nil || rm.Svc == nil || s == nil || s.PlayerID <= 0 {
		return false
	}
	acc := rm.Svc.GetAccount(s.PlayerID)
	return acc != nil && acc.IsBotSim
}

func setGameModeSpecificBarsLocked(rm *RoomModel) {
	if rm == nil {
		return
	}
	if rm.RoomType == RoomCondDefense {
		if rm.MapID == 52 {
			rm.Bar1 = 6000
			rm.Bar2 = 9000
		}
		return
	}
	if rm.RoomType != RoomCondDestroy {
		return
	}
	switch rm.MapID {
	case 17:
		rm.Bar1, rm.Bar2 = 6000, 6000
	case 44, 51:
		rm.Bar1, rm.Bar2 = 12000, 12000
	}
}

func checkRoundWipeLocked(mgr *Manager, rm *RoomModel) (endMatch bool, matchWinner int) {
	if rm == nil || rm.State != RoomStateBATTLE || rm.RoundEnding || rm.RoundTimer != nil {
		return false, -1
	}
	allySim, enemySim := simBotCountsLocked(rm, TeamFR)
	if rm.IsBotMode() || allySim+enemySim > 0 {
		return false, -1
	}
	switch rm.RoomType {
	case RoomCondBomb, RoomCondAnnihilation:
		var alive [2]int
		for _, s := range rm.Slots {
			if s == nil || s.State != SlotStateBATTLE || s.PlayerID <= 0 || s.Spectator || s.SpecGM {
				continue
			}
			if (s.DeathState&DeadDead) == 0 && (s.Team == TeamFR || s.Team == TeamCT) {
				alive[s.Team]++
			}
		}
		att := TeamFR
		if rm.IsTeamSwap() && rm.SwapRound {
			att = TeamCT
		}
		def := TeamCT
		if att == TeamCT {
			def = TeamFR
		}
		winner := -1
		if alive[def] == 0 {
			winner = att
		} else if alive[att] == 0 && !rm.ActiveC4 {
			winner = def
		}
		if winner < 0 {
			return false, -1
		}
		rm.RoundEnding = true
		if winner == TeamFR {
			rm.FrRounds++
		} else {
			rm.CtRounds++
		}
		return battleEndRoundLocked(mgr, rm, winner, 4)
	case RoomCondAce:
		s0, s1 := rm.GetSlot(0), rm.GetSlot(1)
		out0 := s0 == nil || s0.State != SlotStateBATTLE || (s0.DeathState&DeadDead) != 0
		out1 := s1 == nil || s1.State != SlotStateBATTLE || (s1.DeathState&DeadDead) != 0
		if !out0 && !out1 {
			return false, -1
		}
		rm.RoundEnding = true
		if out0 && out1 {
			return true, TeamDRAW
		}
		winner := TeamFR
		if out0 {
			winner = TeamCT
		}
		if winner == TeamFR {
			rm.FrRounds++
		} else {
			rm.CtRounds++
		}
		return battleEndRoundLocked(mgr, rm, winner, 4)
	default:
		return false, -1
	}
}

func roundRestartLocked(mgr *Manager, rm *RoomModel) {
	for _, s := range rm.Slots {
		if s != nil && s.State == SlotStateBATTLE && s.PlayerID > 0 {
			s.DeathState |= DeadUseChat
			s.Spectator = false
			s.KillsOnLife = 0
			s.LastKillState = 0
			s.PassSequence = 0
			s.RepeatLastState = false
			s.DamageBar1 = 0
			s.DamageBar2 = 0
		}
	}
	if rm.RoundTimer != nil {
		rm.RoundTimer.Stop()
		rm.RoundTimer = nil
	}
	rm.RoundTimer = time.AfterFunc(roundRestartDelay, func() {
		rm.Mu.Lock()
		if rm.Destroyed || rm.State != RoomStateBATTLE {
			rm.RoundTimer = nil
			rm.Mu.Unlock()
			return
		}
		rm.RoundTimer = nil
		rm.RoundEnding = false
		rm.BattleStart = time.Now().UnixMilli()
		setGameModeSpecificBarsLocked(rm)
		for _, s := range rm.Slots {
			if s != nil && s.PlayerID > 0 {
				s.DeathState |= DeadUseChat
				s.Spectator = false
			}
		}
		list := rm.GetAllPlayers(SlotStateBATTLE, 0, -1)
		rm.SendToPlayers(RoundPreStartAck(rm, nil), list)
		idx := rm.KillTime & 15
		if idx < 0 || idx >= len(SWAP_ROUNDS) {
			idx = 2
		}
		if rm.IsTeamSwap() && !rm.SwapRound && rm.FrRounds+rm.CtRounds == SWAP_ROUNDS[idx] {
			rm.SwapRound = true
			if mgr != nil && mgr.MatchSrv != nil {
				mgr.MatchSrv.RoundSyncDirect(rm.UniqueRoomID, rm.Seed, rm.Rounds, rm.SwapRound)
			}
			rm.RoundTimer = time.AfterFunc(teamSwapStartDelay, func() {
				rm.Mu.Lock()
				if !rm.Destroyed && rm.State == RoomStateBATTLE {
					rm.RoundTimer = nil
					rm.SendToPlayers(RoundStartAck(rm), rm.GetAllPlayers(SlotStateBATTLE, 0, -1))
				}
				rm.Mu.Unlock()
			})
		} else {
			if mgr != nil && mgr.MatchSrv != nil {
				mgr.MatchSrv.RoundSyncDirect(rm.UniqueRoomID, rm.Seed, rm.Rounds, rm.SwapRound)
			}
			rm.SendToPlayers(RoundStartAck(rm), list)
		}
		rm.Mu.Unlock()
	})
}

func battleEndRoundLocked(mgr *Manager, rm *RoomModel, winner, motive int) (endMatch bool, matchWinner int) {
	rm.StopBomb()
	rm.SendToPlayers(RoundEndAck(rm, winner, motive), rm.GetAllPlayers(SlotStateBATTLE, 0, -1))
	idx := rm.KillTime & 15
	if idx < 0 || idx >= len(ROUNDS) {
		idx = 2
	}
	lim := ROUNDS[idx]
	if rm.FrRounds < lim && rm.CtRounds < lim {
		rm.Rounds++
		roundRestartLocked(mgr, rm)
		return false, -1
	}
	return true, winner
}

func bombFire(mgr *Manager, rm *RoomModel) {
	if rm == nil {
		return
	}
	rm.Mu.Lock()
	if rm.Destroyed || rm.State != RoomStateBATTLE || !rm.ActiveC4 || rm.RoundEnding {
		rm.Mu.Unlock()
		return
	}
	rm.RoundEnding = true
	winner := TeamFR
	if rm.IsTeamSwap() && rm.SwapRound {
		winner = TeamCT
	}
	if winner == TeamCT {
		rm.CtRounds++
	} else {
		rm.FrRounds++
	}
	endMatch, matchWinner := battleEndRoundLocked(mgr, rm, winner, 2)
	rm.Mu.Unlock()
	if endMatch {
		endBattleWithWinnerOpts(mgr, rm, matchWinner, false)
	}
}

func (c *GameClient) handleBombInstall(r *pb.Reader) {
	// Op 5156: D slot, C zone, D flag, 3T pos
	slot, e1 := r.ReadD()
	zone, e2 := r.ReadC()
	flag, e3 := r.ReadD()
	x, e4 := r.ReadT()
	y, e5 := r.ReadT()
	z, e6 := r.ReadT()
	if e1 != nil || e2 != nil || e3 != nil || e4 != nil || e5 != nil || e6 != nil {
		return
	}
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	rm.Mu.Lock()
	if rm.State != RoomStateBATTLE || rm.RoundTimer != nil || rm.RoundEnding || rm.ActiveC4 || !rm.ThisModeHaveCD() {
		rm.Mu.Unlock()
		return
	}
	s := rm.GetSlot(int(slot))
	humanBattle := s != nil && s.State == SlotStateBATTLE
	botProxy := p.SlotID == rm.Leader && (rm.IsBotMode() || s == nil || s.PlayerID == 0 || isSimBotSlotLocked(rm, s))
	if !humanBattle && !botProxy {
		rm.Mu.Unlock()
		return
	}
	rm.StopBomb()
	rm.ActiveC4 = true
	rm.BombSlot = int(slot)
	rm.BombSite = int(zone)
	rm.BombPos = [3]float32{x, y, z}
	rm.BombEndAt = time.Now().UnixMilli() + bombFuseDuration.Milliseconds()
	if s != nil && s.PlayerID > 0 && !isSimBotSlotLocked(rm, s) {
		s.Objects++
		if rm.Actors == nil {
			rm.Actors = make(map[int64]bool)
		}
		rm.Actors[s.PlayerID] = true
	}
	ackUnk := 0
	if flag == 0 {
		ackUnk = c4TimeSec
	}
	pkt := BombInstallAck(int(slot), int(zone), ackUnk, x, y, z)
	rm.SendToPlayers(pkt, rm.GetAllPlayers(SlotStateBATTLE, 0, -1))
	if rm.RoomType != RoomCondTutorial {
		stopCh := make(chan struct{})
		rm.BombSyncTicker = stopCh
		go func(ch <-chan struct{}) {
			tk := time.NewTicker(bombSyncInterval)
			defer tk.Stop()
			for {
				select {
				case <-ch:
					return
				case <-tk.C:
					rm.Mu.Lock()
					if !rm.ActiveC4 || rm.Destroyed || rm.State != RoomStateBATTLE {
						rm.Mu.Unlock()
						return
					}
					leftMs := rm.BombEndAt - time.Now().UnixMilli()
					if leftMs < 0 {
						leftMs = 0
					}
					tenths := int((leftMs + 50) / 100)
					if tenths > 0x7fff {
						tenths = 0x7fff
					}
					syncPkt := BombInstallAck(rm.BombSlot, rm.BombSite, 0x8000|tenths, rm.BombPos[0], rm.BombPos[1], rm.BombPos[2])
					rm.SendToPlayers(syncPkt, rm.GetAllPlayers(SlotStateBATTLE, 0, -1))
					rm.Mu.Unlock()
				}
			}
		}(stopCh)
		rm.BombTimer = time.AfterFunc(bombFuseDuration, func() {
			bombFire(c.Mgr, rm)
		})
	}
	rm.Mu.Unlock()
}

func (c *GameClient) handleBombUninstall(r *pb.Reader) {
	// Op 5158
	slot, err := r.ReadD()
	if err != nil {
		return
	}
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	rm.Mu.Lock()
	if rm.State != RoomStateBATTLE || rm.RoundTimer != nil || rm.RoundEnding || !rm.ActiveC4 {
		rm.Mu.Unlock()
		return
	}
	s := rm.GetSlot(int(slot))
	humanBattle := s != nil && s.State == SlotStateBATTLE
	botProxy := p.SlotID == rm.Leader && (rm.IsBotMode() || s == nil || s.PlayerID == 0 || isSimBotSlotLocked(rm, s))
	if !humanBattle && !botProxy {
		rm.Mu.Unlock()
		return
	}
	rm.SendToPlayers(BombUninstallAck(int(slot)), rm.GetAllPlayers(SlotStateBATTLE, 0, -1))
	if rm.RoomType == RoomCondTutorial {
		rm.StopBomb()
		rm.Mu.Unlock()
		return
	}
	if s != nil && s.PlayerID > 0 && !isSimBotSlotLocked(rm, s) {
		s.Objects++
		if rm.Actors == nil {
			rm.Actors = make(map[int64]bool)
		}
		rm.Actors[s.PlayerID] = true
	}
	rm.RoundEnding = true
	winner := TeamCT
	if rm.IsTeamSwap() && rm.SwapRound {
		winner = TeamFR
	}
	if winner == TeamFR {
		rm.FrRounds++
	} else {
		rm.CtRounds++
	}
	endMatch, matchWinner := battleEndRoundLocked(c.Mgr, rm, winner, 3)
	rm.Mu.Unlock()
	if endMatch {
		endBattleWithWinnerOpts(c.Mgr, rm, matchWinner, false)
	}
}

func (c *GameClient) handleGeneratorInfo(r *pb.Reader) {
	// Op 5166: H bar1, H bar2, 18 x H damageBar1
	b1, e1 := r.ReadH()
	b2, e2 := r.ReadH()
	if e1 != nil || e2 != nil {
		return
	}
	var dmg [18]int
	hasDmg := r.Remaining() >= 36
	if hasDmg {
		for i := 0; i < 18; i++ {
			d, err := r.ReadH()
			if err != nil {
				hasDmg = false
				break
			}
			dmg[i] = int(d)
		}
	}
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	rm.Mu.Lock()
	if rm.State != RoomStateBATTLE || rm.RoundTimer != nil || rm.RoundEnding || (rm.RoomType != RoomCondDestroy && rm.RoomType != RoomCondDefense) {
		rm.Mu.Unlock()
		return
	}
	rm.Bar1 = int(b1)
	rm.Bar2 = int(b2)
	if hasDmg {
		for i, sl := range rm.Slots {
			if sl != nil && sl.PlayerID > 0 && sl.State == SlotStateBATTLE {
				sl.DamageBar1 = dmg[i]
				sl.EarnedEXP = sl.DamageBar1 / 600
			}
		}
	}
	rm.SendToPlayers(GeneratorInfoAck(rm), rm.GetAllPlayers(SlotStateBATTLE, 0, -1))
	winner := -1
	if rm.RoomType == RoomCondDefense {
		if rm.Bar1 == 0 && rm.Bar2 == 0 {
			winner = TeamFR
			if rm.IsTeamSwap() && rm.SwapRound {
				winner = TeamCT
			}
		}
	} else {
		if rm.Bar1 == 0 {
			winner = TeamCT
		} else if rm.Bar2 == 0 {
			winner = TeamFR
		}
	}
	endMatch, matchWinner := false, -1
	if winner >= 0 {
		rm.RoundEnding = true
		if winner == TeamFR {
			rm.FrRounds++
		} else {
			rm.CtRounds++
		}
		endMatch, matchWinner = battleEndRoundLocked(c.Mgr, rm, winner, 5)
	}
	rm.Mu.Unlock()
	if endMatch && matchWinner >= 0 {
		endBattleWithWinnerOpts(c.Mgr, rm, matchWinner, false)
	}
}

func (c *GameClient) handleDevBomb(r *pb.Reader) {
	if !c.Mgr.Cfg.DevOps {
		return
	}
	action, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	if action == 1 {
		bombFire(c.Mgr, rm)
		return
	}
	if action == 2 {
		rm.Mu.Lock()
		if rm.State != RoomStateBATTLE || rm.RoomType != RoomCondBomb || rm.RoundTimer != nil || rm.RoundEnding {
			rm.Mu.Unlock()
			return
		}
		rm.RoundEnding = true
		winner := TeamCT
		if rm.IsTeamSwap() && rm.SwapRound {
			winner = TeamFR
		}
		if winner == TeamFR {
			rm.FrRounds++
		} else {
			rm.CtRounds++
		}
		endMatch, matchWinner := battleEndRoundLocked(c.Mgr, rm, winner, 1)
		rm.Mu.Unlock()
		if endMatch {
			endBattleWithWinnerOpts(c.Mgr, rm, matchWinner, false)
		}
	}
}

func (c *GameClient) handleGiveUpBattle() {
	// Op 5133
	p := c.Player
	rm := roomOf(p)
	if p == nil || rm == nil {
		return
	}
	rm.Mu.Lock()
	s := rm.GetSlot(p.SlotID)
	if s == nil {
		rm.Mu.Unlock()
		return
	}
	oldState := s.State
	s.ResetSlot()
	s.State = SlotStateNORMAL
	rm.RunSlotLeftHooks(p.SlotID)

	pkt := GiveUpBattleAck(p, 0)
	players := rm.GetAllPlayers(-1, -1, -1)
	rm.SendToPlayers(pkt, players)
	if rm.Leader == p.SlotID {
		if next := pickBestLeaderLocked(rm, p.SlotID); next >= 0 {
			if rm.State >= RoomStateLOADING {
				handoffLeaderLocked(c.Mgr, rm, next)
			} else {
				rm.SetNewLeader(next, SlotStateEMPTY, p.SlotID, false)
				rm.SendToPlayers(ErrAck(3616, uint32(next)), players)
			}
		}
	}
	rm.UpdateSlotsInfo()

	inBattle := rm.GetPlayingPlayers(-1, SlotStateBATTLE, -1, p.SlotID)
	endBattle := oldState >= SlotStateLOAD && inBattle == 0
	if endBattle {
		rm.StopTimers()
		rm.State = RoomStateREADY
		rm.RunBattleEndHooks()
		rm.UpdateRoomInfo()
	}
	if c.Mgr.MatchSrv != nil {
		key := matchsrv.RoomKeyString(rm.UniqueRoomID, rm.Seed)
		c.Mgr.MatchSrv.DisconnectSlotDirect(key, p.SlotID)
		if endBattle {
			c.Mgr.MatchSrv.EndRoomDirect(rm.UniqueRoomID, rm.Seed)
		}
	}
	roundEndMatch, roundMatchWinner := false, -1
	if !endBattle && oldState == SlotStateBATTLE {
		roundEndMatch, roundMatchWinner = checkRoundWipeLocked(c.Mgr, rm)
	}
	rm.Mu.Unlock()
	if c.Mgr != nil && c.Mgr.DB != nil {
		p.Mu.Lock()
		shared.DiscountPlayerItems(c.Ctx(), c.Mgr.DB.Pool, c.Mgr.Data, c.Mgr.Cfg.Now(), p)
		p.Mu.Unlock()
	}
	if roundEndMatch && roundMatchWinner >= 0 {
		endBattleWithWinnerOpts(c.Mgr, rm, roundMatchWinner, false)
	}
}

func RemovePlayer(mgr *Manager, rm *RoomModel, p *shared.Account, warnAll bool, motive int) {
	if rm == nil || p == nil {
		return
	}
	rm.Mu.Lock()
	defer rm.Mu.Unlock()
	removePlayerLocked(mgr, rm, p, warnAll, motive)
}

func removePlayerLocked(mgr *Manager, rm *RoomModel, p *shared.Account, warnAll bool, motive int) {
	if rm == nil || p == nil {
		return
	}
	slotID := p.SlotID
	s := rm.GetSlot(slotID)
	if s != nil {
		s.ResetSlot()
		s.PlayerID = 0
		s.Equipment = nil
		s.State = SlotStateEMPTY
		s.Stealth = false
		s.SpecGM = false
	}
	p.Room = nil
	p.SlotID = -1
	p.Status.RoomID = 255
	mgr.UpdateAccountStatus(p)

	if rm.Leader == slotID {
		next := pickBestLeaderLocked(rm, slotID)
		if next >= 0 {
			rm.SetNewLeader(next, SlotStateEMPTY, slotID, false)
			rm.SendToPlayers(ErrAck(3616, uint32(next)), rm.GetAllPlayers(-1, -1, -1))
			if mgr.MatchSrv != nil {
				mgr.MatchSrv.SetLeaderSlotDirect(rm.UniqueRoomID, rm.Seed, next)
			}
		}
	}
	rm.RunSlotLeftHooks(slotID)
	if mgr.MatchSrv != nil {
		key := matchsrv.RoomKeyString(rm.UniqueRoomID, rm.Seed)
		if motive == 0 {
			mgr.MatchSrv.DisconnectSlotDirect(key, slotID)
		} else {
			mgr.MatchSrv.KickSlotDirect(key, slotID)
		}
	}

	if warnAll {
		mgr.SendAccount(p, KickBattlePlayerAck(uint32(motive)))
	}
	remaining := rm.GetAllPlayers(-1, -1, -1)
	if len(remaining) == 0 {
		rm.StopTimers()
		rm.Destroyed = true
		if mgr.MatchSrv != nil {
			mgr.MatchSrv.EndRoomDirect(rm.UniqueRoomID, rm.Seed)
		}
		if rm.Channel != nil {
			rm.Channel.RemoveRoom(rm.RoomID)
		}
	} else {
		rm.UpdateSlotsInfo()
		rm.UpdateRoomInfo()
		if rm.State == RoomStateBATTLE {
			if endMatch, matchWinner := checkRoundWipeLocked(mgr, rm); endMatch && matchWinner >= 0 {
				go endBattleWithWinnerOpts(mgr, rm, matchWinner, false)
			}
		}
	}
	if ch := rm.Channel; ch != nil {
		ch.AddToLobby(p)
		mgr.BroadcastLobby(ch, RoomInfoAddAck(rm))
	}
}

func EndBattleForced(mgr *Manager, rm *RoomModel) {
	EndBattleWithWinner(mgr, rm, TeamFR)
}

func EndBattleWithWinner(mgr *Manager, rm *RoomModel, winner int) {
	endBattleWithWinnerOpts(mgr, rm, winner, true)
}

func endBattleWithWinnerOpts(mgr *Manager, rm *RoomModel, winner int, sendRoundEnd bool) {
	if rm == nil {
		return
	}
	rm.Mu.Lock()
	if rm.State < RoomStateBATTLE {
		rm.Mu.Unlock()
		return
	}
	rm.StopTimers()
	rm.State = RoomStateBATTLE_END
	if rm.ClanMatch != nil {
		ApplyClanMatchResult(mgr, rm, winner)
	}
	players := rm.GetAllPlayers(SlotStateREADY, 1, -1)
	bot := rm.IsBotMode()
	slotFlag := rm.GetSlotsFlag(true, false)
	resultBuf := make([]byte, 378)
	wasBattle := make(map[int64]bool, len(players))
	type postMatchSync struct {
		acc       *shared.Account
		rankPkts  [][]byte
		invPkt    []byte
		basicPkt  []byte
		walletPkt []byte
	}
	type postMatchClientWork struct {
		pid      int64
		slotCopy SlotModel
		win      bool
		expGain  int
	}
	type postMatchStatWrite struct {
		table   string
		ownerID int64
		vals    []any
	}
	type postMatchAccWrite struct {
		ownerID int64
		exp     int
		gold    int
		rank    int
		rankUp  int64
	}
	var statWrites []postMatchStatWrite
	var accWrites []postMatchAccWrite
	var postWork []postMatchClientWork
	var syncs []postMatchSync
	publicClanExp := make(map[int]int)
	publicClanMembers := make(map[int][]*shared.Account)
	now := mgr.Cfg.Now()
	for _, a := range players {
		if a == nil || a.IsBotSim {
			continue
		}
		if s := rm.GetSlot(a.SlotID); s != nil {
			if s.State == SlotStateBATTLE {
				wasBattle[a.PlayerID] = true
			}
			s.StopTiming()
			baseExp := 150 + s.AllKills*20 + s.EarnedEXP
			baseGold := 200 + s.AllKills*25
			if s.Team == winner {
				baseExp += 100
				baseGold += 150
			}
			// Lock match EXP strictly at MatchExpMultiplier (x25) across all modes without CafePC/item compounding.
			expGain := baseExp * MatchExpMultiplier
			s.EarnedEXP = expGain
			gpGain := baseGold * MatchGoldMultiplier
			if a.CafePC == 1 {
				gpGain += 200
			} else if a.CafePC >= 2 {
				gpGain += 500
			}
			_, gpBoostPct := shared.ComputeMatchBoostPct(a, now)
			if gpBoostPct > 0 {
				gpGain += gpGain * gpBoostPct / 100
			}
			if s.ID >= 0 && s.ID < 18 {
				dispExp := expGain
				if dispExp > 65535 {
					dispExp = 65535
				}
				dispGold := gpGain
				if dispGold > 65535 {
					dispGold = 65535
				}
				binary.LittleEndian.PutUint16(resultBuf[s.ID*2:s.ID*2+2], uint16(dispExp))
				binary.LittleEndian.PutUint16(resultBuf[36+s.ID*2:36+s.ID*2+2], uint16(dispGold))
			}

			a.Mu.Lock()
			nextExp := a.Exp + expGain
			if nextExp > 2000000000 {
				nextExp = 2000000000
			}
			a.Exp = nextExp
			a.Gold += gpGain
			if wasBattle[a.PlayerID] && a.Statistic != nil {
				for _, kind := range []shared.StatKind{shared.StatBasic, shared.StatSeason} {
					st := a.Statistic.ByKind(kind)
					if st == nil {
						st = shared.NewStat(kind)
						a.Statistic.SetByKind(kind, st)
					}
					st["matches"]++
					st["totalMatchesCount"]++
					if winner == TeamDRAW {
						st["matchDraws"]++
					} else if s.Team == winner {
						st["matchWins"]++
					} else {
						st["matchLoses"]++
					}
					st["killsCount"] += s.AllKills
					st["totalKillsCount"] += s.AllKills
					st["deathsCount"] += s.AllDeaths
					st["headshotsCount"] += s.AllHeadshots
					st["assistsCount"] += s.AllAssists
					if mgr.DB != nil && mgr.DB.Pool != nil {
						statWrites = append(statWrites, postMatchStatWrite{
							table:   shared.StatTable(kind),
							ownerID: a.PlayerID,
							vals:    []any{st["matches"], st["totalMatchesCount"], st["matchWins"], st["matchLoses"], st["matchDraws"], st["killsCount"], st["totalKillsCount"], st["deathsCount"], st["headshotsCount"], st["assistsCount"]},
						})
					}
				}
			}
			rPkts, rItems, _ := mgr.ApplyRankUpsLocked(mgr.Ctx, a, now)
			if mgr.DB != nil && mgr.DB.Pool != nil {
				accWrites = append(accWrites, postMatchAccWrite{
					ownerID: a.PlayerID,
					exp:     a.Exp,
					gold:    a.Gold,
					rank:    a.Rank,
					rankUp:  int64(a.LastRankUpDate),
				})
			}
			var invPkt []byte
			if len(rItems) > 0 {
				invPkt = InventoryGetInfoAck(0, a, rItems)
			}
			basicPkt := MyInfoBasicAck(a, a.Clan)
			walletPkt := auth.PointCashAck(0, a.Cash, a.Gold, a.Tags)
			a.Mu.Unlock()
			if wasBattle[a.PlayerID] {
				if rm.ClanMatch == nil && a.ClanID > 0 {
					clanExpGain := baseExp * 5
					if clanExpGain < 500 {
						clanExpGain = 500
					}
					publicClanExp[a.ClanID] += clanExpGain
					publicClanMembers[a.ClanID] = append(publicClanMembers[a.ClanID], a)
				}
				postWork = append(postWork, postMatchClientWork{
					pid:      a.PlayerID,
					slotCopy: *s,
					win:      s.Team == winner,
					expGain:  expGain,
				})
			}
			syncs = append(syncs, postMatchSync{
				acc:       a,
				rankPkts:  rPkts,
				invPkt:    invPkt,
				basicPkt:  basicPkt,
				walletPkt: walletPkt,
			})
		}
	}
	send := mgr.SendAccount
	if rm.Svc != nil {
		send = rm.Svc.Send
	}
	roundEndPkt := RoundEndAck(rm, winner, 1)
	for _, a := range players {
		if a == nil || a.IsBotSim {
			continue
		}
		if sendRoundEnd && wasBattle[a.PlayerID] {
			send(a, roundEndPkt)
		}
		send(a, EndBattleAck(a, rm, winner, slotFlag, 0, bot, resultBuf))
	}
	for _, sy := range syncs {
		for _, pkt := range sy.rankPkts {
			send(sy.acc, pkt)
		}
		if len(sy.invPkt) > 0 {
			send(sy.acc, sy.invPkt)
		}
		send(sy.acc, sy.basicPkt)
		send(sy.acc, sy.walletPkt)
	}
	for _, a := range players {
		if s := rm.GetSlot(a.SlotID); s != nil {
			s.ResetSlot()
			s.State = SlotStateNORMAL
		}
	}
	rm.State = RoomStateREADY
	rm.FrKills, rm.CtKills, rm.FrDeaths, rm.CtDeaths, rm.FrRounds, rm.CtRounds = 0, 0, 0, 0, 0, 0
	rm.Rounds = 1
	rm.SwapRound = false
	rm.RoundEnding = false
	rm.UpdateSlotsInfo()
	rm.UpdateRoomInfo()
	rm.RunBattleEndHooks()
	if mgr.MatchSrv != nil {
		mgr.MatchSrv.EndRoomDirect(rm.UniqueRoomID, rm.Seed)
	}
	rm.Mu.Unlock()
	if mgr.DB != nil && mgr.DB.Pool != nil {
		statCols := []string{"matches", "total_matches", "match_wins", "match_loses", "match_draws", "kills_count", "total_kills", "deaths_count", "headshots_count", "assists_count"}
		for _, sw := range statWrites {
			shared.UpdateDB(mgr.Ctx, mgr.DB.Pool, sw.table, "owner_id", sw.ownerID, statCols, sw.vals)
		}
		accCols := []string{"experience", "gold", "rank", "last_rank_update"}
		for _, aw := range accWrites {
			shared.UpdateDB(mgr.Ctx, mgr.DB.Pool, "accounts", "player_id", aw.ownerID, accCols, []any{aw.exp, aw.gold, aw.rank, aw.rankUp})
		}
		for cid, addExp := range publicClanExp {
			if addExp <= 0 {
				continue
			}
			var newExp, curRank int
			err := mgr.DB.Pool.QueryRow(mgr.Ctx,
				`UPDATE system_clan SET exp = exp + $1 WHERE id = $2 RETURNING exp, rank`,
				addExp, cid).Scan(&newExp, &curRank)
			if err == nil {
				clanRankMu.RLock()
				need, ok := clanRankNeed[curRank]
				clanRankMu.RUnlock()
				if !ok {
					if row, _ := shared.QueryOneMap(mgr.Ctx, mgr.DB.Pool, `SELECT on_next_level, on_all_exp FROM system_clan_ranks WHERE id = $1`, curRank); row != nil {
						need = shared.AsInt(row["on_next_level"]) + shared.AsInt(row["on_all_exp"])
						ok = need > 0
					}
				}
				nextRank := curRank
				if ok && newExp >= need {
					nextRank = (curRank + 1) & 0xff
					_, _ = mgr.DB.Pool.Exec(mgr.Ctx, `UPDATE system_clan SET rank = $1 WHERE id = $2`, nextRank, cid)
				}
				for _, ma := range publicClanMembers[cid] {
					ma.Mu.Lock()
					ma.Clan.Exp = newExp
					ma.Clan.Rank = nextRank
					ma.Mu.Unlock()
				}
			}
		}
	}
	for i := range postWork {
		pw := &postWork[i]
		if cl := mgr.GetClient(pw.pid); cl != nil {
			cl.CompleteMissionBattle(rm, &pw.slotCopy, MissionBattleResult{
				Win:       pw.win,
				Kills:     pw.slotCopy.AllKills,
				Deaths:    pw.slotCopy.AllDeaths,
				Headshots: pw.slotCopy.AllHeadshots,
			})
			cl.FinishMissions(rm, &pw.slotCopy)
			cl.UpdateSeasonPass(pw.expGain)
			cl.DiscountBattleItems(&pw.slotCopy)
		}
	}
}

func hasActiveInventoryItem(p *shared.Account, itemID int, now time.Time) bool {
	if p == nil || p.Inventory == nil {
		return false
	}
	p.Mu.Lock()
	defer p.Mu.Unlock()
	expiryCutoff := shared.NowNum64(now, "yyMMddHHmm")
	for _, it := range p.Inventory.Items {
		if it == nil || it.ID != itemID || it.Count <= 0 {
			continue
		}
		switch it.Equip {
		case shared.ItemEquipPermanent, shared.ItemEquipCafePC:
			return true
		case shared.ItemEquipTemporary:
			if int64(it.Count) > expiryCutoff {
				return true
			}
		}
	}
	return false
}

func syncMatchRespawn(mgr *Manager, r *RoomModel, s *SlotModel, p *shared.Account, isFirst bool) {
	if mgr.MatchSrv == nil || r == nil || s == nil || p == nil {
		return
	}
	eq := s.Equipment
	if eq == nil {
		eq = p.Equipment
	}
	cid := eq.CharaRedID
	if s.Team == TeamCT {
		cid = eq.CharaBlueID
	}
	pid := int(p.PlayerID & 0xff)
	leader := r.Leader
	barefist := r.Stage == KnuckleStage
	startTick := r.BattleStart
	if startTick <= 0 {
		startTick = time.Now().UnixMilli()
	}
	syncType := 2
	if isFirst {
		syncType = 0
	}
	round := r.Rounds
	if round <= 0 {
		round = 1
	}
	in := core.RespawnSyncIn{
		UniqueRoomID: r.UniqueRoomID,
		RoomSeed:     r.Seed,
		StartTick:    startTick,
		Type:         syncType,
		Round:        round,
		Slot:         s.ID,
		RespawnCount: s.SpawnsCount & 0xff,
		AccountID:    &pid,
		PlayerID:     p.PlayerID,
		IsGM:         p.Access >= shared.AccessModerator,
		CharaID:      &cid,
		Accessory:    eq.AccessoryID,
		BarefistOnly: &barefist,
		C4SpeedKit:   hasActiveInventoryItem(p, 1600034, mgr.Cfg.Now()),
		LeaderSlot:   &leader,
		Weapons: &core.WeaponsLoadout{
			Primary:   eq.WeaponPrimary,
			Secondary: eq.WeaponSecondary,
			Melee:     eq.WeaponMelee,
			Explosive: eq.WeaponExplosive,
			Special:   eq.WeaponSpecial,
		},
	}
	mgr.MatchSrv.RespawnSyncDirect(in)
}
