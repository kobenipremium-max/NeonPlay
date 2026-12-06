package game

import (
	"context"
	"sync"

	"pb-go/internal/auth"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

const (
	clanWarChannelType = 4 // ChannelType.clan

	teamErrFail          = uint32(0x80000000)
	teamErrNotInClan     = uint32(0x8000105b)
	teamErrAlreadyInTeam = uint32(0x80001087)
	teamErrNoMatchID     = uint32(0x80001088)
	teamErrNoSquad       = uint32(0x80001089)
	teamErrNotReady      = uint32(0x80001090)
	teamErrNotFull       = uint32(0x80001091)
	teamErrNotLeader     = uint32(0x80001094)

	clanMatchErrNoTwoClans   = uint32(0x80001071)
	clanMatchErrNeedMembers  = uint32(0x80001072)

	teamStateInvisible = 0
	teamStateReady     = 1
	teamStatePlay      = 2

	teamSlotEmpty  = 0
	teamSlotNormal = 1
	teamSlotReady  = 2
	teamSlotPlay   = 3

	clanWarSeats      = 9
	clanWarMaxMembers = 8
	clanWarMaxTeamIDs = 250
	clanWarMaxSquads  = 25
	clanWarMaxList    = 26
	clanWarPerPage    = 13
	clanWarMaxOpChars = 64
)

type TeamSlot struct {
	Account  *shared.Account
	PlayerID int64
	State    int
}

type ClanTeam struct {
	MatchID   int
	Squad     int
	Capacity  int
	Leader    int
	State     int
	InQueue   bool
	Operation string
	Slots     [clanWarSeats]TeamSlot
	ServerID  int
	ChannelID int
	Clan      shared.ClanModel
	Room      *RoomModel
}

func (t *ClanTeam) Count() int {
	n := 0
	for i := 0; i < clanWarSeats; i++ {
		if t.Slots[i].PlayerID > 0 {
			n++
		}
	}
	return n
}

func (t *ClanTeam) SlotOf(pid int64) int {
	if pid <= 0 {
		return -1
	}
	for i := 0; i < clanWarSeats; i++ {
		if t.Slots[i].PlayerID == pid {
			return i
		}
	}
	return -1
}

func (t *ClanTeam) Members() []*shared.Account {
	out := make([]*shared.Account, 0, clanWarMaxMembers)
	for i := 0; i < clanWarSeats; i++ {
		if t.Slots[i].PlayerID > 0 && t.Slots[i].Account != nil {
			out = append(out, t.Slots[i].Account)
		}
	}
	return out
}

func (m *Manager) FindClanTeamByPlayer(pid int64) *ClanTeam {
	if m == nil || pid <= 0 {
		return nil
	}
	m.ClanMu.Lock()
	defer m.ClanMu.Unlock()
	for _, mt := range m.ClanMatches {
		if mt != nil && mt.SlotOf(pid) >= 0 {
			return mt
		}
	}
	return nil
}

func (m *Manager) channelTeamsLocked(serverID, channelID int) []*ClanTeam {
	out := make([]*ClanTeam, 0)
	for _, mt := range m.ClanMatches {
		if mt != nil && mt.ServerID == serverID && mt.ChannelID == channelID {
			out = append(out, mt)
		}
	}
	return out
}

func freeTeamMatchID(list []*ClanTeam) int {
	for id := 0; id < clanWarMaxTeamIDs; id++ {
		used := false
		for _, t := range list {
			if t.MatchID == id {
				used = true
				break
			}
		}
		if !used {
			return id
		}
	}
	return -1
}

func freeTeamSquad(list []*ClanTeam, clanID int) int {
	for s := 0; s < clanWarMaxSquads; s++ {
		used := false
		for _, t := range list {
			if t.Clan.ID == clanID && t.Squad == s {
				used = true
				break
			}
		}
		if !used {
			return s
		}
	}
	return -1
}

func writeTeamInfo(w *pb.Writer, team *ClanTeam) {
	w.WriteH(uint16(team.MatchID)).WriteC(uint8(team.Squad)).WriteC(uint8(team.State)).WriteC(uint8(team.Capacity)).WriteC(uint8(team.Count()))
}

func createTeamAck(result uint32, team *ClanTeam) []byte {
	w := pb.NewWriter(16).WriteH(6919).WriteH(0).WriteD(result)
	if team != nil {
		writeTeamInfo(w, team)
	} else {
		w.Zeros(6)
	}
	return w.Bytes()
}

func joinTeamAck(result uint32, team *ClanTeam, viewer *shared.Account) []byte {
	w := pb.NewWriter(256).WriteH(6921).WriteH(0).WriteD(result)
	if result != 0 || team == nil {
		return w.Bytes()
	}
	seats := team.Capacity
	if seats > clanWarMaxMembers {
		seats = clanWarMaxMembers
	}
	var rows []int
	for i := 0; i < seats; i++ {
		if team.Slots[i].PlayerID > 0 {
			rows = append(rows, i)
		}
	}
	w.WriteC(uint8(len(rows)))
	for _, i := range rows {
		s := team.Slots[i]
		nick := ""
		rank := 0
		if s.Account != nil {
			nick = s.Account.Nickname
			rank = s.Account.GetRank()
		}
		w.WriteI64(s.PlayerID).WriteC(uint8(rank)).WriteC(uint8(i)).WriteC(0).WriteC(0)
		auth.CSWriteU(w, nick, 66)
		w.WriteC(0).WriteC(0).WriteC(0)
	}
	w.WriteH(uint16(team.MatchID)).WriteC(uint8(team.ChannelID)).WriteC(uint8(team.ServerID)).WriteC(uint8(team.Capacity)).WriteC(uint8(len(rows))).WriteC(uint8(team.Leader))
	auth.CSWriteU(w, team.Clan.Name, 128)
	for i := 0; i < clanWarMaxMembers; i++ {
		if i < seats && team.Slots[i].PlayerID > 0 {
			w.WriteC(1)
		} else {
			w.WriteC(0)
		}
	}
	local := -1
	if viewer != nil {
		local = team.SlotOf(viewer.PlayerID)
	}
	if local >= 0 {
		w.WriteC(uint8(local)).WriteC(1)
	} else {
		w.WriteC(0).WriteC(0)
	}
	return w.Bytes()
}

func teamListCountAck(total int) []byte {
	pages := (total + clanWarPerPage - 1) / clanWarPerPage
	return pb.NewWriter(12).WriteH(6915).WriteH(0).WriteD(uint32(total)).WriteD(uint32(pages)).Bytes()
}

func teamListAck(result uint32, teams []*ClanTeam) []byte {
	w := pb.NewWriter(64 + len(teams)*8).WriteH(6917).WriteH(0).WriteD(result)
	if result != 0 {
		return w.Bytes()
	}
	n := len(teams)
	if n > clanWarMaxList {
		n = clanWarMaxList
	}
	w.WriteC(uint8(n))
	for i := 0; i < n; i++ {
		writeTeamInfo(w, teams[i])
	}
	w.WriteC(uint8(n))
	return w.Bytes()
}

func leaveTeamAck(result uint32, disbanded bool, leftSlot, leaderSlot int) []byte {
	var d uint8
	if disbanded {
		d = 1
	}
	return pb.NewWriter(16).WriteH(6923).WriteH(0).WriteD(result).WriteC(d).WriteC(uint8(leftSlot)).WriteC(uint8(leaderSlot)).Bytes()
}

func teamOperationAck(result uint32, text string) []byte {
	if result != 0 {
		return pb.NewWriter(8).WriteH(6925).WriteD(result).Bytes()
	}
	runes := []rune(text)
	w := pb.NewWriter(16 + len(runes)*2).WriteH(6925).WriteD(0).WriteC(uint8(len(runes)))
	writeUTF16Raw(w, text)
	return w.Bytes()
}

func teamMaxPerAck(result uint32, max int) []byte {
	return pb.NewWriter(16).WriteH(6927).WriteH(0).WriteD(result).WriteC(uint8(max)).Bytes()
}

func TeamChatAck(nick, text string, chatType int) []byte {
	nr := []rune(nick)
	if len(nr) > 33 {
		nr = nr[:33]
		nick = string(nr)
	}
	tr := []rune(text)
	w := pb.NewWriter(16 + (len(nr)+len(tr))*2).WriteH(6929).WriteD(0).WriteC(uint8(len(nr)))
	writeUTF16Raw(w, nick)
	w.WriteC(uint8(chatType)).WriteC(0).WriteC(uint8(len(tr)))
	writeUTF16Raw(w, text)
	return w.Bytes()
}

func matchTeamInfoAck(teams []*ClanTeam) []byte {
	type seatRow struct {
		seat int
		acc  *shared.Account
	}
	var rows []seatRow
	for i, t := range teams {
		if i >= 2 {
			break
		}
		for s := 0; s < clanWarSeats && len(rows) < 18; s++ {
			if t.Slots[s].PlayerID > 0 {
				rows = append(rows, seatRow{seat: s, acc: t.Slots[s].Account})
			}
		}
	}
	listLen := len(teams)
	if listLen > 2 {
		listLen = 2
	}
	w := pb.NewWriter(256).WriteH(6930).WriteH(0).WriteC(uint8(len(rows)))
	for _, r := range rows {
		var k, d int
		if r.acc != nil && r.acc.Statistic != nil && r.acc.Statistic.Basic != nil {
			k = r.acc.Statistic.Basic["killsCount"]
			d = r.acc.Statistic.Basic["deathsCount"]
		}
		w.WriteC(uint8(r.seat)).WriteD(0).WriteD(0).WriteD(uint32(k)).WriteD(uint32(d)).WriteD(0)
	}
	w.WriteC(uint8(listLen))
	for i := 0; i < listLen; i++ {
		t := teams[i]
		w.WriteD(uint32(t.Clan.ID))
		auth.CSWriteU(w, t.Clan.Name, 34)
		w.WriteH(0).WriteC(0).WriteD(0).WriteD(t.Clan.Logo).WriteH(0).WriteD(0).WriteH(1).WriteH(uint16(t.Squad))
	}
	return w.Bytes()
}

func (m *Manager) broadcastTeamRoster(team *ClanTeam) {
	if team == nil {
		return
	}
	for _, a := range team.Members() {
		m.SendAccount(a, joinTeamAck(0, team, a))
	}
}

func (m *Manager) syncTeamPlayerClanStatus(p *shared.Account) {
	if p == nil || p.IsBotSim {
		return
	}
	if m.DB != nil && m.DB.Pool != nil {
		shared.Update1(m.Ctx, m.DB.Pool, "accounts", "status", int64(p.Status.Buffer()), "player_id", p.PlayerID)
	}
	m.UpdateClanOnlineStatus(p, m.GetClient(p.PlayerID) != nil)
}

func (m *Manager) unseatClanTeam(p *shared.Account) (team *ClanTeam, seat int, disbanded bool, ok bool) {
	if m == nil || p == nil {
		return nil, -1, false, false
	}
	m.ClanMu.Lock()
	var found *ClanTeam
	idx := -1
	for i, mt := range m.ClanMatches {
		if mt != nil && mt.SlotOf(p.PlayerID) >= 0 {
			found = mt
			idx = i
			break
		}
	}
	if found == nil {
		m.ClanMu.Unlock()
		return nil, -1, false, false
	}
	seat = found.SlotOf(p.PlayerID)
	found.Slots[seat] = TeamSlot{State: teamSlotEmpty}
	found.InQueue = false
	p.Status.ClanMatchID = 255
	if found.Count() == 0 {
		m.ClanMatches = append(m.ClanMatches[:idx], m.ClanMatches[idx+1:]...)
		disbanded = true
	} else {
		if seat == found.Leader {
			for i := 0; i < found.Capacity && i < clanWarSeats; i++ {
				if found.Slots[i].PlayerID > 0 {
					found.Leader = i
					break
				}
			}
		}
	}
	m.ClanMu.Unlock()
	if !disbanded {
		m.broadcastTeamRoster(found)
	}
	return found, seat, disbanded, true
}

func (c *GameClient) ReleaseClanMatchPlayer(p *shared.Account) {
	if c == nil || c.Mgr == nil || p == nil {
		return
	}
	if _, _, _, ok := c.Mgr.unseatClanTeam(p); ok {
		c.Mgr.syncTeamPlayerClanStatus(p)
	}
}

func (c *GameClient) handleClanMatchList() {
	p := c.Player
	if p == nil {
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	if ch == nil || ch.Type != clanWarChannelType {
		c.sendPacket(teamListAck(teamErrFail, nil))
		return
	}
	c.Mgr.ClanMu.Lock()
	teams := c.Mgr.channelTeamsLocked(p.ServerID, p.ChannelID)
	c.Mgr.ClanMu.Unlock()

	c.sendPacket(teamListCountAck(len(teams)))
	c.sendPacket(teamListAck(0, teams))
	if mine := c.Mgr.FindClanTeamByPlayer(p.PlayerID); mine != nil {
		c.sendPacket(joinTeamAck(0, mine, p))
	}
}

func (c *GameClient) handleClanMatchCreate(r *pb.Reader) {
	capByte, err := r.ReadC()
	if err != nil {
		return
	}
	capacity := int(capByte)
	p := c.Player
	if p == nil {
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	if ch == nil || ch.Type != clanWarChannelType || roomOf(p) != nil {
		c.sendPacket(createTeamAck(teamErrFail, nil))
		return
	}
	if p.ClanID == 0 {
		c.sendPacket(createTeamAck(teamErrNotInClan, nil))
		return
	}
	if capacity < 1 || capacity > clanWarMaxMembers {
		c.sendPacket(createTeamAck(teamErrFail, nil))
		return
	}
	clan := c.Mgr.GetClan(p.ClanID)

	c.Mgr.ClanMu.Lock()
	for _, existing := range c.Mgr.ClanMatches {
		if existing != nil && existing.SlotOf(p.PlayerID) >= 0 {
			c.Mgr.ClanMu.Unlock()
			c.sendPacket(createTeamAck(teamErrAlreadyInTeam, nil))
			return
		}
	}
	chTeams := c.Mgr.channelTeamsLocked(p.ServerID, p.ChannelID)
	matchID := freeTeamMatchID(chTeams)
	if matchID < 0 {
		c.Mgr.ClanMu.Unlock()
		c.sendPacket(createTeamAck(teamErrNoMatchID, nil))
		return
	}
	squad := freeTeamSquad(chTeams, p.ClanID)
	if squad < 0 {
		c.Mgr.ClanMu.Unlock()
		c.sendPacket(createTeamAck(teamErrNoSquad, nil))
		return
	}
	mt := &ClanTeam{
		MatchID:   matchID,
		Squad:     squad,
		Capacity:  capacity,
		Leader:    0,
		State:     teamStateReady,
		ServerID:  p.ServerID,
		ChannelID: p.ChannelID,
		Clan:      clan,
	}
	mt.Slots[0] = TeamSlot{Account: p, PlayerID: p.PlayerID, State: teamSlotNormal}
	p.Status.ClanMatchID = uint8(squad)
	c.Mgr.ClanMatches = append(c.Mgr.ClanMatches, mt)
	c.Mgr.ClanMu.Unlock()

	c.MatchID = mt.MatchID
	c.MatchSlot = 0
	c.sendPacket(createTeamAck(0, mt))
	c.Mgr.broadcastTeamRoster(mt)
	c.Mgr.syncTeamPlayerClanStatus(p)
}

func (c *GameClient) handleClanMatchJoin(r *pb.Reader) {
	matchID, err := r.ReadH()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	if c.Mgr.FindClanTeamByPlayer(p.PlayerID) != nil || roomOf(p) != nil {
		c.sendPacket(joinTeamAck(teamErrFail, nil, nil))
		return
	}
	if p.ClanID == 0 {
		c.sendPacket(joinTeamAck(teamErrNotInClan, nil, nil))
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	if ch == nil || ch.Type != clanWarChannelType {
		c.sendPacket(joinTeamAck(teamErrFail, nil, nil))
		return
	}

	c.Mgr.ClanMu.Lock()
	var target *ClanTeam
	for _, mt := range c.Mgr.ClanMatches {
		if mt != nil && mt.ServerID == p.ServerID && mt.ChannelID == p.ChannelID && mt.MatchID == int(matchID) {
			target = mt
			break
		}
	}
	if target == nil || target.Clan.ID != p.ClanID {
		c.Mgr.ClanMu.Unlock()
		c.sendPacket(joinTeamAck(teamErrFail, nil, nil))
		return
	}
	seat := -1
	for i := 0; i < target.Capacity && i < clanWarSeats; i++ {
		if target.Slots[i].PlayerID == 0 && target.Slots[i].State == teamSlotEmpty {
			target.Slots[i] = TeamSlot{Account: p, PlayerID: p.PlayerID, State: teamSlotNormal}
			p.Status.ClanMatchID = uint8(target.Squad)
			seat = i
			break
		}
	}
	c.Mgr.ClanMu.Unlock()
	if seat < 0 {
		c.sendPacket(joinTeamAck(teamErrFail, nil, nil))
		return
	}
	c.MatchID = target.MatchID
	c.MatchSlot = seat
	c.Mgr.broadcastTeamRoster(target)
	c.Mgr.syncTeamPlayerClanStatus(p)
}

func (c *GameClient) handleClanMatchLeave() {
	p := c.Player
	if p == nil {
		return
	}
	team, seat, disbanded, ok := c.Mgr.unseatClanTeam(p)
	if !ok {
		c.sendPacket(leaveTeamAck(teamErrFail, false, 0xff, 0xff))
		return
	}
	leader := -1
	if !disbanded && team != nil {
		leader = team.Leader
	}
	c.sendPacket(leaveTeamAck(0, disbanded, seat, leader))
	c.Mgr.syncTeamPlayerClanStatus(p)
}

func (c *GameClient) handleChangeOperation(r *pb.Reader) {
	nByte, err := r.ReadC()
	if err != nil {
		return
	}
	n := int(nByte)
	if n > clanWarMaxOpChars {
		n = clanWarMaxOpChars
	}
	text := ""
	if n > 0 {
		text, _ = r.ReadU(n * 2)
	}
	p := c.Player
	if p == nil {
		return
	}
	team := c.Mgr.FindClanTeamByPlayer(p.PlayerID)
	if team == nil || team.SlotOf(p.PlayerID) != team.Leader {
		c.sendPacket(teamOperationAck(teamErrFail, ""))
		return
	}
	c.Mgr.ClanMu.Lock()
	team.Operation = text
	members := team.Members()
	c.Mgr.ClanMu.Unlock()
	pkt := teamOperationAck(0, text)
	for _, m := range members {
		c.Mgr.SendAccount(m, pkt)
	}
}

func (c *GameClient) handleChangeMaxPer(r *pb.Reader) {
	maxB, err := r.ReadC()
	if err != nil {
		return
	}
	max := int(maxB)
	p := c.Player
	if p == nil {
		return
	}
	c.Mgr.ClanMu.Lock()
	var team *ClanTeam
	for _, mt := range c.Mgr.ClanMatches {
		if mt != nil && mt.SlotOf(p.PlayerID) >= 0 {
			team = mt
			break
		}
	}
	if team == nil || team.SlotOf(p.PlayerID) != team.Leader || team.State != teamStateReady || team.InQueue ||
		max < 1 || max > clanWarMaxMembers || max < team.Count() {
		c.Mgr.ClanMu.Unlock()
		c.sendPacket(teamMaxPerAck(teamErrFail, 0))
		return
	}
	for i := max; i < clanWarSeats; i++ {
		if team.Slots[i].PlayerID > 0 {
			c.Mgr.ClanMu.Unlock()
			c.sendPacket(teamMaxPerAck(teamErrFail, 0))
			return
		}
	}
	team.Capacity = max
	members := team.Members()
	c.Mgr.ClanMu.Unlock()
	pkt := teamMaxPerAck(0, max)
	for _, m := range members {
		c.Mgr.SendAccount(m, pkt)
	}
	c.Mgr.broadcastTeamRoster(team)
}

func (c *GameClient) handleCancelMatchmaking() {
	p := c.Player
	if p == nil {
		return
	}
	c.Mgr.ClanMu.Lock()
	var team *ClanTeam
	for _, mt := range c.Mgr.ClanMatches {
		if mt != nil && mt.SlotOf(p.PlayerID) >= 0 {
			team = mt
			break
		}
	}
	if team == nil || team.SlotOf(p.PlayerID) != team.Leader || !team.InQueue {
		c.Mgr.ClanMu.Unlock()
		c.sendPacket(pb.NewWriter(8).WriteH(6935).WriteD(teamErrFail).Bytes())
		return
	}
	team.InQueue = false
	c.Mgr.ClanMu.Unlock()
	c.sendPacket(pb.NewWriter(8).WriteH(6935).WriteD(0).Bytes())
}

func (c *GameClient) handleMatchmaking() {
	p := c.Player
	if p == nil {
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	team := c.Mgr.FindClanTeamByPlayer(p.PlayerID)
	if ch == nil || ch.Type != clanWarChannelType || team == nil || roomOf(p) != nil {
		c.sendPacket(pb.NewWriter(8).WriteH(6933).WriteD(teamErrFail).Bytes())
		return
	}
	if team.SlotOf(p.PlayerID) != team.Leader {
		c.sendPacket(pb.NewWriter(8).WriteH(6933).WriteD(teamErrNotLeader).Bytes())
		return
	}
	if team.State != teamStateReady {
		c.sendPacket(pb.NewWriter(8).WriteH(6933).WriteD(teamErrNotReady).Bytes())
		return
	}
	if team.Count() != team.Capacity {
		c.sendPacket(pb.NewWriter(8).WriteH(6933).WriteD(teamErrNotFull).Bytes())
		return
	}
	c.Mgr.ClanMu.Lock()
	if team.InQueue {
		c.Mgr.ClanMu.Unlock()
		c.sendPacket(pb.NewWriter(8).WriteH(6933).WriteD(teamErrFail).Bytes())
		return
	}
	team.InQueue = true
	c.Mgr.ClanMu.Unlock()
	c.sendPacket(pb.NewWriter(8).WriteH(6933).WriteD(0).Bytes())
	c.Mgr.TryPairClanMatches(p.ServerID, p.ChannelID)
}

func teamReadyForRoom(t *ClanTeam) bool {
	if t == nil || !t.InQueue || t.Room != nil || t.Count() != t.Capacity {
		return false
	}
	members := t.Members()
	if len(members) != t.Capacity {
		return false
	}
	for _, a := range members {
		if roomOf(a) != nil {
			return false
		}
	}
	return true
}

func (m *Manager) TryPairClanMatches(serverID, channelID int) {
	ch := m.GetChannel(serverID, channelID)
	if ch == nil {
		return
	}
	m.ClanMu.Lock()
	var red, blue *ClanTeam
	var q []*ClanTeam
	for _, mt := range m.ClanMatches {
		if mt != nil && mt.ServerID == serverID && mt.ChannelID == channelID && teamReadyForRoom(mt) {
			q = append(q, mt)
		}
	}
	for i := 0; i < len(q) && blue == nil; i++ {
		for j := i + 1; j < len(q); j++ {
			if q[i].Capacity == q[j].Capacity && q[i].Clan.ID != q[j].Clan.ID {
				red, blue = q[i], q[j]
				break
			}
		}
	}
	if red == nil || blue == nil {
		m.ClanMu.Unlock()
		return
	}
	red.InQueue = false
	blue.InQueue = false
	m.ClanMu.Unlock()

	ch.Mu.Lock()
	roomID := ch.NextFreeRoomIDLocked()
	if roomID < 0 {
		ch.Mu.Unlock()
		m.ClanMu.Lock()
		red.InQueue = true
		blue.InQueue = true
		m.ClanMu.Unlock()
		return
	}
	rm := NewRoomModel(roomID, ch, m, m)
	rm.Name = red.Clan.Name + " vs " + blue.Clan.Name
	rm.MapID = 1
	rm.Rule = 0
	rm.Stage = 1
	rm.RoomType = RoomCondDeathMatch
	rm.GenerateSeed()
	rm.State = RoomStateREADY
	rm.LeaderName = red.Clan.Name
	rm.Password = ""
	rm.KillTime = 3
	rm.Limit = 1
	rm.BalanceType = 0
	rm.SetSlotCount(red.Capacity*2, true, false)

	redMembers := red.Members()
	blueMembers := blue.Members()
	for _, a := range redMembers {
		ch.RemoveFromLobby(a)
		rm.AddPlayer(a, TeamFR)
	}
	for _, a := range blueMembers {
		ch.RemoveFromLobby(a)
		rm.AddPlayer(a, TeamCT)
	}
	leaderPid := red.Slots[red.Leader].PlayerID
	for i := 0; i < 16; i++ {
		if rm.Slots[i].PlayerID > 0 && rm.Slots[i].PlayerID == leaderPid {
			rm.Leader = i
			break
		}
	}
	ch.AddRoomLocked(rm)
	rm.ClanMatch = &ClanMatchRef{Teams: [2]*ClanTeam{red, blue}}
	ch.Mu.Unlock()

	m.ClanMu.Lock()
	red.State = teamStatePlay
	blue.State = teamStatePlay
	red.Room = rm
	blue.Room = rm
	for _, t := range []*ClanTeam{red, blue} {
		for i := 0; i < clanWarSeats; i++ {
			if t.Slots[i].PlayerID > 0 {
				t.Slots[i].State = teamSlotReady
			}
		}
	}
	m.ClanMu.Unlock()

	everyone := make([]*shared.Account, 0, len(redMembers)+len(blueMembers))
	everyone = append(everyone, redMembers...)
	everyone = append(everyone, blueMembers...)
	info := matchTeamInfoAck([]*ClanTeam{red, blue})
	created := CreateRoomAck(0, rm)
	slots := SlotInfoAck(rm, false)
	for _, a := range everyone {
		m.SendAccount(a, info)
		m.SendAccount(a, created)
		m.SendAccount(a, slots)
		m.SendAccount(a, JoinRoomAck(0, a, rm))
	}
}

var (
	clanRankMu   sync.RWMutex
	clanRankNeed = map[int]int{}
)

func (m *Manager) LoadClanRanks(ctx context.Context) {
	if m == nil || m.DB == nil || m.DB.Pool == nil {
		return
	}
	rows, err := shared.QueryMaps(ctx, m.DB.Pool, `SELECT id, on_next_level, on_all_exp FROM system_clan_ranks`)
	if err != nil {
		return
	}
	next := make(map[int]int, len(rows))
	for _, r := range rows {
		next[shared.AsInt(r["id"])] = shared.AsInt(r["on_next_level"]) + shared.AsInt(r["on_all_exp"])
	}
	clanRankMu.Lock()
	clanRankNeed = next
	clanRankMu.Unlock()
}

func ApplyClanMatchResult(mgr *Manager, rm *RoomModel, winTeam int) {
	if rm == nil || rm.ClanMatch == nil || mgr == nil {
		return
	}
	type clanAgg struct {
		team    int
		exp     int
		members []*shared.Account
	}
	clans := make(map[int]*clanAgg)
	for i := 0; i < 16; i++ {
		s := rm.Slots[i]
		if s == nil || s.State != SlotStateBATTLE || s.PlayerID == 0 {
			continue
		}
		a := mgr.GetAccount(s.PlayerID)
		if a == nil || a.ClanID == 0 {
			continue
		}
		exp := s.Exp
		if a.Bonus != nil && (a.Bonus.Bonuses&256) == 256 {
			exp = (s.Exp * 3) / 2
		}
		ag := clans[a.ClanID]
		if ag == nil {
			ag = &clanAgg{team: s.Team}
			clans[a.ClanID] = ag
		}
		ag.exp += exp
		ag.members = append(ag.members, a)
	}
	draw := winTeam == TeamDRAW
	for cid, ag := range clans {
		won := !draw && ag.team == winTeam
		kills := rm.FrKills
		rounds := rm.FrRounds
		if ag.team == TeamCT {
			kills = rm.CtKills
			rounds = rm.CtRounds
		}
		k := rounds
		if rm.RoomType == RoomCondDeathMatch {
			k = kills / 20
		}
		delta := 0
		if !draw {
			if won {
				delta = 25 + k
			} else {
				delta = -(40 - k)
			}
		}
		if len(ag.members) > 0 {
			cl := ag.members[0].Clan
			cl.Exp += ag.exp
			clanRankMu.RLock()
			need, ok := clanRankNeed[cl.Rank]
			clanRankMu.RUnlock()
			if ok && cl.Exp >= need {
				cl.Rank = (cl.Rank + 1) & 0xff
			}
			for _, a := range ag.members {
				a.Clan = cl
			}
		}
		if mgr.DB != nil && mgr.DB.Pool != nil {
			winInc, loseInc := 0, 0
			if won {
				winInc = 1
			} else if !draw {
				loseInc = 1
			}
			var newExp, curRank int
			err := mgr.DB.Pool.QueryRow(mgr.Ctx,
				`UPDATE system_clan SET exp = exp + $1, matches = matches + 1, match_wins = match_wins + $2, match_loses = match_loses + $3,
				 point = CASE WHEN $4::boolean AND point = 0 THEN point ELSE point + $5::int END
				 WHERE id = $6 RETURNING exp, rank`,
				ag.exp, winInc, loseInc, !draw && !won, delta, cid).Scan(&newExp, &curRank)
			if err == nil {
				if row, _ := shared.QueryOneMap(mgr.Ctx, mgr.DB.Pool, `SELECT on_next_level, on_all_exp FROM system_clan_ranks WHERE id = $1`, curRank); row != nil {
					need := shared.AsInt(row["on_next_level"]) + shared.AsInt(row["on_all_exp"])
					if newExp >= need {
						_, _ = mgr.DB.Pool.Exec(mgr.Ctx, `UPDATE system_clan SET rank = rank + 1 WHERE id = $1`, cid)
					}
				}
			}
		}
	}
	mgr.ClanMu.Lock()
	for _, mt := range rm.ClanMatch.Teams {
		if mt != nil {
			mt.State = teamStateReady
			mt.Room = nil
			for i := 0; i < clanWarSeats; i++ {
				if mt.Slots[i].PlayerID > 0 {
					mt.Slots[i].State = teamSlotNormal
				}
			}
		}
	}
	mgr.ClanMu.Unlock()
	rm.ClanMatch = nil
}

func (c *GameClient) handleClanMatchContext() {
	p := c.Player
	if p == nil {
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	n := 0
	if ch != nil && p.ClanID > 0 && ch.Type == clanWarChannelType {
		c.Mgr.ClanMu.Lock()
		for _, t := range c.Mgr.channelTeamsLocked(p.ServerID, p.ChannelID) {
			if t.Clan.ID == p.ClanID {
				n++
			}
		}
		c.Mgr.ClanMu.Unlock()
	}
	pages := (n + 12) / 13
	c.sendPacket(pb.NewWriter(8).WriteH(1955).WriteC(uint8(n)).WriteC(13).WriteC(uint8(pages)).Bytes())
}

func (c *GameClient) handleClanMatchResultList(r *pb.Reader) {
	_, _ = r.ReadC()
	p := c.Player
	if p == nil {
		return
	}
	if p.ClanID == 0 {
		c.sendPacket(pb.NewWriter(8).WriteH(1957).WriteC(91).Bytes())
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	var teams []*ClanTeam
	if ch != nil && ch.Type == clanWarChannelType {
		c.Mgr.ClanMu.Lock()
		for _, t := range c.Mgr.channelTeamsLocked(p.ServerID, p.ChannelID) {
			if t.Clan.ID == p.ClanID {
				teams = append(teams, t)
			}
		}
		c.Mgr.ClanMu.Unlock()
	}
	w := pb.NewWriter(64 + len(teams)*96).WriteH(1957).WriteC(uint8(len(teams)))
	if len(teams) > 0 {
		w.WriteC(1).WriteC(0).WriteC(uint8(len(teams)))
		for _, t := range teams {
			info := uint16(t.ChannelID + t.ServerID*10)
			w.WriteH(uint16(t.MatchID)).WriteH(info).WriteH(info).WriteC(uint8(t.State)).WriteC(uint8(t.Squad)).WriteC(uint8(t.Capacity)).WriteC(uint8(t.Count())).WriteC(0).WriteD(uint32(t.Leader))
			leader := t.Slots[t.Leader]
			if leader.Account == nil {
				w.Zeros(76)
			} else {
				w.WriteC(uint8(leader.Account.GetRank()))
				auth.CSWriteU(w, leader.Account.Nickname, 66)
				w.WriteI64(leader.Account.PlayerID).WriteC(uint8(leader.State))
			}
		}
	}
	c.sendPacket(w.Bytes())
}

func (c *GameClient) handleClanSeason() {
	c.sendPacket(pb.NewWriter(256).WriteH(7702).Zeros(242).Bytes())
	c.sendPacket(pb.NewWriter(96).WriteH(3086).WriteH(0).Zeros(83).WriteD(0).Bytes())
}
