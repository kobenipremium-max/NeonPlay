package game

import (
	"fmt"
	"log"
	"math"
	"time"

	matchsrv "pb-go/internal/match/server"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

type VoteKind string

const (
	VoteKick   VoteKind = "kick"
	VoteLeader VoteKind = "leader"
)

const (
	VoteWindow     = 20 * time.Second
	VoteMinHumans  = 4
	KickCooldownMs = 60000
	LeadCooldownMs = 120000
	MaxLeaderPing  = 120
)

const (
	KickErrFail            = 0x80000000
	KickErrActive          = 0x80001200
	KickErrCooldown        = 0x80001201
	KickErrRank            = 0x80001205
	KickErrFewPlayers      = 0x80001206
	KickErrProtectedTarget = 0x80001207
	KickErrVoted           = 0x80001211

	KickResultRejected  = 2147488000
	KickResultNoAllies  = 2147488001
	KickResultNoEnemies = 2147488002

	LeadErrBadTarget = 0x80002101
	LeadErrHighPing  = 0x80002102
	LeadErrRejected  = 0x80002100
)

type RoomVote struct {
	Kind    VoteKind
	Creator int
	Victim  int
	Motive  int
	Accept  int
	Deny    int
	Allies  int
	Enemies int
	Votes   map[int]bool
	Total   [18]bool
	Timer   *time.Timer
}

func roomOf(a *shared.Account) *RoomModel {
	if a == nil || a.Room == nil {
		return nil
	}
	r, _ := a.Room.(*RoomModel)
	return r
}

func voteRankOK(mgr *Manager, p *shared.Account) bool {
	minRank := 5
	if mgr != nil && mgr.Cfg != nil {
		minRank = mgr.Cfg.VoteMinRank
	}
	return p.Rank >= minRank || p.IsGM()
}

func clearVoteLocked(r *RoomModel) {
	if v := r.ActiveVote; v != nil {
		if v.Timer != nil {
			v.Timer.Stop()
		}
		r.ActiveVote = nil
	}
}

func cooldownLeftLocked(r *RoomModel, kind VoteKind, slot int, nowMs int64) int64 {
	key := fmt.Sprintf("%s:%d", kind, slot)
	if until, ok := r.Cooldowns[key]; ok && until > nowMs {
		return until - nowMs
	}
	return 0
}

func setCooldownLocked(r *RoomModel, kind VoteKind, slot int, durMs, nowMs int64) {
	r.Cooldowns[fmt.Sprintf("%s:%d", kind, slot)] = nowMs + durMs
}

func battleHumansLocked(r *RoomModel) []*SlotModel {
	var out []*SlotModel
	for _, s := range r.Slots {
		if s.PlayerID <= 0 || s.State != SlotStateBATTLE || s.SpecGM {
			continue
		}
		a := r.Svc.GetAccount(s.PlayerID)
		if a != nil && a.SlotID == s.ID {
			out = append(out, s)
		}
	}
	return out
}

func accountOfSlotLocked(r *RoomModel, slot int) *shared.Account {
	s := r.GetSlot(slot)
	if s == nil || s.PlayerID <= 0 {
		return nil
	}
	a := r.Svc.GetAccount(s.PlayerID)
	if a != nil && a.SlotID == slot {
		return a
	}
	return nil
}

func sendBattleLocked(r *RoomModel, pkt []byte, exc ...int) {
	r.SendToPlayers(pkt, r.GetAllPlayers(SlotStateBATTLE, 0, exc...))
}

func cancelVoteLocked(r *RoomModel) {
	v := r.ActiveVote
	if v == nil {
		return
	}
	clearVoteLocked(r)
	op := uint16(5199)
	if v.Kind == VoteLeader {
		op = 9021
	}
	sendBattleLocked(r, pb.NewWriter(4).WriteH(op).Bytes())
}

func StartKickVote(mgr *Manager, p *shared.Account, target, motive int, ack func()) uint32 {
	r := roomOf(p)
	if r == nil {
		return KickErrFail
	}
	r.Mu.Lock()
	if r.State != RoomStateBATTLE {
		r.Mu.Unlock()
		return KickErrFail
	}
	me, vs := r.GetSlot(p.SlotID), r.GetSlot(target)
	if me == nil || vs == nil || me.ID == vs.ID || me.PlayerID != p.PlayerID ||
		me.State != SlotStateBATTLE || vs.State != SlotStateBATTLE || me.SpecGM || vs.SpecGM {
		r.Mu.Unlock()
		return KickErrFail
	}
	victim := accountOfSlotLocked(r, vs.ID)
	if victim == nil {
		r.Mu.Unlock()
		return KickErrFail
	}
	if !voteRankOK(mgr, p) {
		r.Mu.Unlock()
		return KickErrRank
	}
	if r.ActiveVote != nil {
		r.Mu.Unlock()
		return KickErrActive
	}
	nowMs := time.Now().UnixMilli()
	if cooldownLeftLocked(r, VoteKick, me.ID, nowMs) > 0 {
		r.Mu.Unlock()
		return KickErrCooldown
	}
	humans := battleHumansLocked(r)
	if len(humans) < VoteMinHumans {
		r.Mu.Unlock()
		return KickErrFewPlayers
	}
	if (victim.IsGM() || victim.AntiKickGM) && !p.IsGM() {
		r.Mu.Unlock()
		return KickErrProtectedTarget
	}
	setCooldownLocked(r, VoteKick, me.ID, KickCooldownMs, nowMs)
	v := &RoomVote{
		Kind:    VoteKick,
		Creator: me.ID,
		Victim:  vs.ID,
		Motive:  motive & 0xff,
		Accept:  1,
		Deny:    1,
		Votes:   map[int]bool{me.ID: true, vs.ID: true},
	}
	for _, s := range humans {
		v.Total[s.ID] = true
	}
	r.ActiveVote = v
	v.Timer = time.AfterFunc(VoteWindow, func() {
		r.Mu.Lock()
		kickVoteResultLocked(mgr, r, v)
		r.Mu.Unlock()
	})
	if ack != nil {
		ack()
	}
	sendBattleLocked(r, pb.NewWriter(8).WriteH(5193).WriteC(uint8(me.ID)).WriteC(uint8(vs.ID)).WriteC(uint8(v.Motive)).Bytes(), me.ID, vs.ID)
	log.Printf("[vote-go] room #%d vote kick: slot %d -> slot %d (motive %d)", r.RoomID, me.ID, vs.ID, v.Motive)
	r.Mu.Unlock()
	return 0
}

func CastKickVote(mgr *Manager, p *shared.Account, yes bool) uint32 {
	r := roomOf(p)
	if r == nil {
		return KickErrFail
	}
	r.Mu.Lock()
	defer r.Mu.Unlock()
	v := r.ActiveVote
	if v == nil || v.Kind != VoteKick || r.State != RoomStateBATTLE {
		return KickErrFail
	}
	s := r.GetSlot(p.SlotID)
	if s == nil || s.State != SlotStateBATTLE || s.SpecGM || s.PlayerID != p.PlayerID || !v.Total[s.ID] {
		return KickErrFail
	}
	if v.Votes[s.ID] {
		return KickErrVoted
	}
	v.Votes[s.ID] = true
	if yes {
		v.Accept++
		if s.Team != r.Slots[v.Victim].Team {
			v.Enemies++
		} else {
			v.Allies++
		}
	} else {
		v.Deny++
	}
	inGame, votedInGame := 0, 0
	for _, x := range battleHumansLocked(r) {
		if v.Total[x.ID] {
			inGame++
		}
	}
	for id := range v.Votes {
		if id >= 0 && id < 18 && v.Total[id] {
			votedInGame++
		}
	}
	if votedInGame >= inGame {
		kickVoteResultLocked(mgr, r, v)
	} else {
		sendBattleLocked(r, pb.NewWriter(8).WriteH(5201).WriteC(uint8(v.Accept)).WriteC(uint8(v.Deny)).Bytes())
	}
	return 0
}

func kickVoteResultLocked(mgr *Manager, r *RoomModel, v *RoomVote) {
	if r.ActiveVote != v {
		return
	}
	clearVoteLocked(r)
	inGame := 0
	for _, s := range battleHumansLocked(r) {
		if v.Total[s.ID] {
			inGame++
		}
	}
	voted := 0
	for id := range v.Votes {
		if id >= 0 && id < 18 && v.Total[id] && accountOfSlotLocked(r, id) != nil {
			voted++
		}
	}
	pass := v.Accept > v.Deny && v.Enemies > 0 && v.Allies > 0 && voted >= inGame/2
	var errCode uint32
	if !pass {
		if v.Allies == 0 {
			errCode = KickResultNoAllies
		} else if v.Enemies == 0 {
			errCode = KickResultNoEnemies
		} else {
			errCode = KickResultRejected
		}
	}
	var victim *shared.Account
	if pass {
		victim = accountOfSlotLocked(r, v.Victim)
	}
	var nextLeader = -1
	if victim != nil {
		log.Printf("[vote-go] room #%d vote kick passed: slot %d (%s) %d/%d", r.RoomID, v.Victim, victim.Nickname, v.Accept, v.Deny)
		mgr.SendAccount(victim, pb.NewWriter(4).WriteH(5203).Bytes())
		r.KickedPlayersVote = append(r.KickedPlayersVote, victim.PlayerID)
		if r.Leader == v.Victim {
			nextLeader = pickBestLeaderLocked(r, v.Victim)
			if nextLeader >= 0 {
				handoffLeaderLocked(mgr, r, nextLeader)
			}
		}
		if mgr.MatchSrv != nil {
			mgr.MatchSrv.KickSlotDirect(matchsrv.RoomKeyString(r.UniqueRoomID, r.Seed), v.Victim)
		}
		removePlayerLocked(mgr, r, victim, true, 2)
	} else if pass {
		errCode = KickResultRejected
	}
	sendBattleLocked(r, pb.NewWriter(16).WriteH(5197).WriteC(uint8(v.Victim)).WriteC(uint8(v.Accept)).WriteC(uint8(v.Deny)).WriteD(errCode).Bytes())
}

func PingOfLocked(r *RoomModel, slot int) int {
	sum, n := 0, 0
	for from, b := range r.PingReports {
		if from == slot || slot < 0 || slot >= len(b) {
			continue
		}
		v := int(b[slot])
		if v > 0 && v < 255 {
			sum += v
			n++
		}
	}
	if n > 0 {
		return int(math.Round(float64(sum) / float64(n)))
	}
	if len(r.PingReports) > 0 {
		return 255
	}
	if s := r.GetSlot(slot); s != nil && s.Ping > 0 {
		return s.Ping
	}
	return 255
}

func pickBestLeaderLocked(r *RoomModel, exclude int) int {
	best, bestPing := -1, 1<<30
	for _, s := range battleHumansLocked(r) {
		if s.ID == exclude || s.ID == r.Leader {
			continue
		}
		p := PingOfLocked(r, s.ID)
		if p < bestPing {
			best = s.ID
			bestPing = p
		}
	}
	return best
}

func handoffLeaderLocked(mgr *Manager, r *RoomModel, slot int) {
	r.SetNewLeader(slot, SlotStateEMPTY, -1, false)
	r.UpdateSlotsInfo()
	r.SendToPlayers(LeaveP2PAck(r.Leader), r.GetAllPlayers(SlotStateRENDEZVOUS, 1))
	if mgr != nil && mgr.MatchSrv != nil {
		mgr.MatchSrv.SetLeaderSlotDirect(r.UniqueRoomID, r.Seed, slot)
	}
}

func majorityCount(humans int) int {
	return humans/2 + 1
}

func StartLeaderVote(mgr *Manager, p *shared.Account, target int, ack func()) uint32 {
	r := roomOf(p)
	if r == nil {
		return KickErrFail
	}
	r.Mu.Lock()
	defer r.Mu.Unlock()
	if r.State != RoomStateBATTLE {
		return KickErrFail
	}
	me := r.GetSlot(p.SlotID)
	if me == nil || me.State != SlotStateBATTLE || me.SpecGM || me.PlayerID != p.PlayerID {
		return KickErrFail
	}
	if !voteRankOK(mgr, p) {
		return KickErrRank
	}
	humans := battleHumansLocked(r)
	if len(humans) < VoteMinHumans {
		return KickErrFewPlayers
	}
	if r.ActiveVote != nil {
		return KickErrActive
	}
	nowMs := time.Now().UnixMilli()
	if cooldownLeftLocked(r, VoteLeader, me.ID, nowMs) > 0 {
		return KickErrCooldown
	}
	t := target
	if t == 255 {
		t = pickBestLeaderLocked(r, -1)
	} else {
		inHumans := false
		for _, s := range humans {
			if s.ID == t {
				inHumans = true
				break
			}
		}
		if !inHumans || t == r.Leader {
			return LeadErrBadTarget
		}
		if pg := PingOfLocked(r, t); pg > MaxLeaderPing && pg != 255 {
			return LeadErrHighPing
		}
	}
	if t < 0 {
		return LeadErrBadTarget
	}
	setCooldownLocked(r, VoteLeader, me.ID, LeadCooldownMs, nowMs)
	v := &RoomVote{
		Kind:    VoteLeader,
		Creator: me.ID,
		Victim:  t,
		Accept:  1,
		Votes:   map[int]bool{me.ID: true},
	}
	for _, s := range humans {
		v.Total[s.ID] = true
	}
	r.ActiveVote = v
	v.Timer = time.AfterFunc(VoteWindow, func() {
		r.Mu.Lock()
		finishLeaderVoteLocked(mgr, r, v)
		r.Mu.Unlock()
	})
	if ack != nil {
		ack()
	}
	sendBattleLocked(r, pb.NewWriter(8).WriteH(9013).WriteC(uint8(me.ID)).WriteC(uint8(t)).Bytes())
	log.Printf("[vote-go] room #%d leader vote: slot %d proposes slot %d", r.RoomID, me.ID, t)
	evaluateLeaderVoteLocked(mgr, r, v)
	return 0
}

func CastLeaderVote(mgr *Manager, p *shared.Account, yes bool) uint32 {
	r := roomOf(p)
	if r == nil {
		return KickErrFail
	}
	r.Mu.Lock()
	defer r.Mu.Unlock()
	v := r.ActiveVote
	if v == nil || v.Kind != VoteLeader {
		return KickErrFail
	}
	s := r.GetSlot(p.SlotID)
	if s == nil || s.State != SlotStateBATTLE || s.SpecGM || s.PlayerID != p.PlayerID || !v.Total[s.ID] {
		return KickErrFail
	}
	if v.Votes[s.ID] {
		return KickErrVoted
	}
	v.Votes[s.ID] = true
	if yes {
		v.Accept++
	} else {
		v.Deny++
	}
	evaluateLeaderVoteLocked(mgr, r, v)
	return 0
}

func evaluateLeaderVoteLocked(mgr *Manager, r *RoomModel, v *RoomVote) {
	n := 0
	for _, s := range battleHumansLocked(r) {
		if v.Total[s.ID] {
			n++
		}
	}
	need := majorityCount(n)
	if v.Accept >= need || v.Deny > n-need || len(v.Votes) >= n {
		finishLeaderVoteLocked(mgr, r, v)
		return
	}
	sendBattleLocked(r, pb.NewWriter(8).WriteH(9017).WriteC(uint8(v.Accept)).WriteC(uint8(v.Deny)).Bytes())
}

func finishLeaderVoteLocked(mgr *Manager, r *RoomModel, v *RoomVote) {
	if r.ActiveVote != v {
		return
	}
	clearVoteLocked(r)
	humans := 0
	victimPresent := false
	for _, s := range battleHumansLocked(r) {
		if v.Total[s.ID] {
			humans++
			if s.ID == v.Victim {
				victimPresent = true
			}
		}
	}
	approved := v.Accept >= majorityCount(humans) && v.Accept > v.Deny && victimPresent && v.Victim != r.Leader
	var errCode uint32
	if !approved {
		errCode = LeadErrRejected
	}
	sendBattleLocked(r, pb.NewWriter(16).WriteH(9019).WriteC(uint8(v.Victim)).WriteC(uint8(v.Accept)).WriteC(uint8(v.Deny)).WriteD(errCode).Bytes())
	if approved {
		handoffLeaderLocked(mgr, r, v.Victim)
	}
}

func (c *GameClient) handleKickVoteStart(r *pb.Reader) {
	target, err := r.ReadC()
	if err != nil {
		return
	}
	motive, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	acked := false
	code := StartKickVote(c.Mgr, p, int(target), int(motive), func() {
		acked = true
		c.Session.Send(ErrAck(5191, 0))
	})
	if !acked {
		c.Session.Send(ErrAck(5191, code))
	}
}

func (c *GameClient) handleKickVoteCast(r *pb.Reader) {
	vote, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	if code := CastKickVote(c.Mgr, p, vote == 0); code == KickErrVoted {
		c.Session.Send(ErrAck(5195, code))
	}
}

func (c *GameClient) handleLeaderVoteStart(r *pb.Reader) {
	target, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	acked := false
	code := StartLeaderVote(c.Mgr, p, int(target), func() {
		acked = true
		c.Session.Send(ErrAck(9011, 0))
	})
	if !acked {
		c.Session.Send(ErrAck(9011, code))
	}
}

func (c *GameClient) handleLeaderVoteCast(r *pb.Reader) {
	vote, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	c.Session.Send(ErrAck(9015, CastLeaderVote(c.Mgr, p, vote == 0)))
}
