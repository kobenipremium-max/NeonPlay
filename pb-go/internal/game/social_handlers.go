package game

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"
	"unicode/utf16"

	"github.com/jackc/pgx/v5/pgxpool"

	"pb-go/internal/auth"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

func writeU16ZCount(w *pb.Writer, s string) {
	u := utf16.Encode([]rune(s))
	for _, ch := range u {
		w.WriteH(ch)
	}
	w.WriteH(0)
}

func BanState(ctx context.Context, mgr *Manager, p *shared.Account) string {
	if p == nil {
		return ""
	}
	if p.Access == shared.AccessBanned {
		return "ban"
	}
	nowMs := time.Now().UnixMilli()
	if IsMuted(mgr, p, nowMs) > 0 {
		return "mute"
	}
	if mgr != nil && mgr.DB != nil && mgr.DB.Pool != nil {
		row, err := shared.QueryOneMap(ctx, mgr.DB.Pool,
			`SELECT type FROM base_ban_history WHERE (owner_id=$1 OR player_id=$1) AND expire_date > $2 ORDER BY object_id DESC LIMIT 1`,
			p.PlayerID, time.Now())
		if err == nil && row != nil {
			if strings.EqualFold(shared.AsStr(row["type"]), "MUTE") {
				return "mute"
			}
			return "ban"
		}
	}
	return ""
}

func slotValidMessage(a, b *SlotModel) bool {
	if a == nil || b == nil {
		return false
	}
	isWait := func(s *SlotModel) bool {
		return s.State == SlotStateNORMAL || s.State == SlotStateREADY
	}
	if isWait(a) && isWait(b) {
		return true
	}
	if a.State < SlotStateLOAD || b.State < SlotStateLOAD {
		return false
	}
	if a.SpecGM || b.SpecGM ||
		(a.DeathState&DeadUseChat) != 0 ||
		((a.DeathState&DeadDead) != 0 && (b.DeathState&DeadDead) != 0) ||
		(a.Spectator && b.Spectator) {
		return true
	}
	if (a.DeathState&DeadAlive) == 0 || (b.DeathState&DeadAlive) == 0 {
		return false
	}
	return !a.Spectator && !b.Spectator
}

func LobbyChatAck(sessionID uint32, nick string, nickColor int, gm bool, msg string) []byte {
	w := pb.NewWriter(64 + len(msg)*2).WriteH(2571).WriteD(sessionID).WriteC(uint8(len([]rune(nick)) + 1))
	writeU16Z(w, nick)
	w.WriteC(uint8(nickColor))
	if gm {
		w.WriteC(1)
	} else {
		w.WriteC(0)
	}
	w.WriteH(uint16(len([]rune(msg)) + 1))
	writeU16Z(w, msg)
	return w.Bytes()
}

func RoomChatAck(typ, slot int, gm bool, msg string) []byte {
	w := pb.NewWriter(32 + len(msg)*2).WriteH(3606).WriteH(uint16(typ)).WriteD(uint32(slot))
	if gm {
		w.WriteC(1)
	} else {
		w.WriteC(0)
	}
	w.WriteD(uint32(len([]rune(msg)) + 1))
	writeU16Z(w, msg)
	return w.Bytes()
}

func (c *GameClient) handleChat(r *pb.Reader) {
	// Op 2384
	chatTypeC, e1 := r.ReadH()
	if e1 != nil {
		return
	}
	chatType := int(chatTypeC)
	strLen, e2 := r.ReadH()
	if e2 != nil {
		return
	}
	text, e3 := r.ReadU(int(strLen) * 2)
	if e3 != nil {
		text, _ = r.ReadU(r.Remaining())
	}
	text = CleanChatText(text)
	if text == "" {
		return
	}
	p := c.Player
	if p == nil || c.IsLoading {
		return
	}

	if strings.HasPrefix(text, ":") && p.IsGM() {
		if c.TryGMCommand(text) {
			return
		}
	}
	if strings.HasPrefix(text, "/") {
		if c.TryPlayerCommand(text, chatType) {
			return
		}
	}

	nowMs := time.Now().UnixMilli()
	if BanState(c.Ctx(), c.Mgr, p) == "ban" {
		c.Session.Send(auth.AnnounceAck("Your account is banned."))
		return
	}
	if rem := IsMuted(c.Mgr, p, nowMs); rem > 0 || BanState(c.Ctx(), c.Mgr, p) == "mute" {
		if rem > 0 {
			c.SendSystemChat(fmt.Sprintf("Voce esta silenciado por mais %d segundos.", rem))
		} else {
			c.Session.Send(auth.AnnounceAck("You are muted and cannot chat."))
		}
		return
	}

	if !p.IsGM() {
		fr := c.Flood.Check(nowMs)
		if !fr.OK {
			if fr.Notice {
				c.SendSystemChat(fmt.Sprintf("Aguarde %d segundos para enviar novas mensagens.", fr.MutedFor))
			}
			return
		}
		if c.Mgr.ChatFilter != nil {
			text = c.Mgr.ChatFilter.FilterText(text)
		}
	}

	gm := p.UseChatGM(p.HideGMColor)
	rm := roomOf(p)

	switch chatType {
	case 7: // Clan war team chat -> 6929 TEAM_CHATTING_ACK
		if len([]rune(text)) > 60 {
			return
		}
		if mt := c.Mgr.FindClanTeamByPlayer(p.PlayerID); mt != nil {
			pkt := TeamChatAck(p.Nickname, text, 0)
			for _, m := range mt.Members() {
				c.Mgr.SendAccount(m, pkt)
			}
		}
	case 5: // Clan chat -> 855 CS_CHATTING_ACK
		if p.ClanID > 0 {
			c.Mgr.SendToClan(p.ClanID, ClanChatAck(p.Nickname, gm, p.NickColor, text))
		}
	case 4: // Room team chat (slotValidMessage enforced)
		if rm != nil {
			rm.Mu.Lock()
			RingPush(rm, ChatLine{T: nowMs, Slot: p.SlotID, Nick: p.Nickname, Type: chatType, Text: text})
			me := rm.GetSlot(p.SlotID)
			pkt := RoomChatAck(chatType, p.SlotID, gm, text)
			var targets []*shared.Account
			for _, s := range rm.Slots {
				if s == nil || s.PlayerID <= 0 || me == nil || s.Team != me.Team {
					continue
				}
				if a := rm.Svc.GetAccount(s.PlayerID); a != nil && slotValidMessage(me, s) {
					targets = append(targets, a)
				}
			}
			rm.SendToPlayers(pkt, targets)
			rm.Mu.Unlock()
		}
	default:
		if rm != nil {
			rm.Mu.Lock()
			RingPush(rm, ChatLine{T: nowMs, Slot: p.SlotID, Nick: p.Nickname, Type: chatType, Text: text})
			me := rm.GetSlot(p.SlotID)
			pkt := RoomChatAck(chatType, p.SlotID, gm, text)
			var targets []*shared.Account
			for _, s := range rm.Slots {
				if s == nil || s.PlayerID <= 0 || me == nil {
					continue
				}
				if a := rm.Svc.GetAccount(s.PlayerID); a != nil && slotValidMessage(me, s) {
					targets = append(targets, a)
				}
			}
			rm.SendToPlayers(pkt, targets)
			rm.Mu.Unlock()
		} else if ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID); ch != nil {
			pkt := LobbyChatAck(p.SessionID, p.Nickname, p.NickColor, gm, text)
			for _, a := range ch.LobbySnapshot() {
				c.Mgr.SendAccount(a, pkt)
			}
		}
	}
}

func whisperErrAck(nick, text string, errCode uint32) []byte {
	w := pb.NewWriter(96).WriteH(1827).WriteD(errCode).WriteC(uint8(errCode & 0xff))
	_ = auth.CSWriteU(w, nick, 66)
	if errCode == 0 {
		w.WriteH(uint16(len([]rune(text)) + 1))
		writeU16Z(w, text)
	}
	return w.Bytes()
}

func (c *GameClient) handleWhisper(op uint16, r *pb.Reader) {
	// Op 1826 {U nick(66), H len, U text} / 1828 {Q targetId, U nick(66), H len, U text}
	var targetID int64
	if op == 1828 {
		id, err := r.ReadQ()
		if err != nil {
			return
		}
		targetID = id
	}
	targetNick, err := r.ReadU(66)
	if err != nil {
		return
	}
	targetNick = strings.TrimSpace(targetNick)
	msgLen, e2 := r.ReadH()
	if e2 != nil {
		return
	}
	msg, _ := r.ReadU(int(msgLen) * 2)
	p := c.Player
	if p == nil || strings.EqualFold(p.Nickname, targetNick) {
		return
	}
	if len([]rune(msg)) > 60 {
		return
	}
	nowMs := time.Now().UnixMilli()
	if !p.IsGM() {
		fr := c.Flood.Check(nowMs)
		if !fr.OK {
			if fr.Notice {
				c.SendSystemChat(fmt.Sprintf("Aguarde %d segundos para enviar novas mensagens.", fr.MutedFor))
			}
			return
		}
	}
	if b := BanState(c.Ctx(), c.Mgr, p); b != "" {
		if b == "ban" {
			c.Session.Send(auth.AnnounceAck("Your account is banned."))
		} else {
			c.Session.Send(auth.AnnounceAck("You are muted and cannot send whispers."))
		}
		return
	}
	msg = CleanChatText(msg)
	if msg == "" {
		return
	}
	var target *shared.Account
	if op == 1828 && targetID > 0 {
		target = c.Mgr.GetAccount(targetID)
	} else {
		target = c.Mgr.FindRealOnlineByNick(targetNick)
	}
	if target == nil || target.IsBotSim || !target.IsOnline || (op == 1826 && !strings.EqualFold(target.Nickname, targetNick)) {
		c.Session.Send(whisperErrAck(targetNick, msg, 0x80000000))
		return
	}
	if c.Mgr.ChatFilter != nil && !p.IsGM() {
		msg = c.Mgr.ChatFilter.FilterText(msg)
	}
	c.SendWhisperPacket(target, msg)
}

func (c *GameClient) SendWhisperPacket(target *shared.Account, msg string) {
	p := c.Player
	if p == nil || target == nil {
		return
	}
	w2 := pb.NewWriter(128).WriteH(1830)
	_ = auth.CSWriteU(w2, p.Nickname, 66)
	if p.UseChatGM(p.HideGMColor) {
		w2.WriteC(1)
	} else {
		w2.WriteC(0)
	}
	w2.WriteC(0).WriteH(uint16(len([]rune(msg)) + 1))
	writeU16Z(w2, msg)
	w2.WriteC(0)
	c.Mgr.SendAccount(target, w2.Bytes())
	if tc := c.Mgr.GetClient(target.PlayerID); tc != nil {
		tc.LastWhisperFrom = p.Nickname
	}
	c.LastWhisperFrom = target.Nickname
}

type friendInfoData struct {
	Nickname  string
	Rank      int
	NickColor int
	Online    bool
	Status    uint32
	ClanLogo  uint32
}

const (
	friendStateSent     = 1
	friendStateReceived = 2
	friendStateOffline  = 3
	friendStateOnline   = 4
	friendStateLobby    = 5
	friendStateRoom     = 8

	friendErrSelf     = 0x80001037
	friendErrFull     = 0x80001038
	friendErrFail     = 0x80001039
	friendErrAlready  = 0x80001041
	friendErrNotFound = 0x80001042
)

func (m *Manager) loadFriendInfo(ctx context.Context, fid int64) *friendInfoData {
	if fid <= 0 {
		return nil
	}
	if a := m.GetAccount(fid); a != nil && !a.IsBotSim {
		return &friendInfoData{
			Nickname:  a.Nickname,
			Rank:      a.GetRank(),
			NickColor: a.NickColor,
			Online:    a.IsOnline,
			Status:    a.Status.Buffer(),
			ClanLogo:  a.Clan.Logo,
		}
	}
	if m.DB == nil || m.DB.Pool == nil {
		return nil
	}
	row, err := shared.QueryOneMap(ctx, m.DB.Pool,
		`SELECT a.nickname, a.rank, a.nick_color, a.online, a.status, COALESCE(c.logo, 4294967295) AS logo
		 FROM accounts a
		 LEFT JOIN system_clan c ON c.id = a.clan_id AND a.clan_id > 0
		 WHERE a.player_id = $1`, fid)
	if err != nil || row == nil {
		return nil
	}
	return &friendInfoData{
		Nickname:  shared.AsStr(row["nickname"]),
		Rank:      shared.AsInt(row["rank"]),
		NickColor: shared.AsInt(row["nick_color"]),
		Online:    shared.AsBool(row["online"]),
		Status:    shared.AsU32(row["status"]),
		ClanLogo:  shared.AsU32(row["logo"]),
	}
}

func friendLocationStatus(info *friendInfoData) uint32 {
	if info == nil || !info.Online {
		return uint32(friendStateOffline) << 28
	}
	ch := info.Status & 0xff
	room := (info.Status >> 8) & 0xff
	srv := (info.Status >> 16) & 0xff
	state := uint32(friendStateOnline)
	rr, cc, ss := uint32(0), uint32(0), uint32(0)
	if room != 255 {
		state = friendStateRoom
		rr = room
		cc = ch
	} else if ch != 255 {
		state = friendStateLobby
		cc = ch
	}
	if srv != 255 {
		ss = srv
	}
	return ((state & 0xff) << 28) | ((ss & 0xff) << 20) | ((cc & 0xff) << 12) | (rr & 0xfff)
}

func friendStatusWord(f shared.FriendModel, info *friendInfoData, stateOverride int) uint32 {
	if f.Removed {
		return uint32(friendStateOffline) << 28
	}
	if f.State > 0 {
		return uint32(f.State) << 28
	}
	if stateOverride > 0 {
		return uint32(stateOverride) << 28
	}
	return friendLocationStatus(info)
}

func (m *Manager) BuildFriendInfoAck(ctx context.Context, list []shared.FriendModel, isAuth bool) []byte {
	w := pb.NewWriter(64 + len(list)*64).WriteH(1810).WriteC(uint8(len(list)))
	for _, f := range list {
		info := m.loadFriendInfo(ctx, f.PlayerID)
		if info == nil || info.Nickname == "" || f.PlayerID <= 0 {
			w.Zeros(31)
			continue
		}
		w.WriteC(uint8(len([]rune(info.Nickname)) + 1))
		writeU16Z(w, info.Nickname)
		w.WriteI64(f.PlayerID)
		w.WriteD(friendStatusWord(f, info, 0))
		if isAuth {
			w.WriteD(0xffffffff)
		} else {
			w.WriteD(0)
		}
		w.WriteC(uint8(info.Rank))
		if isAuth {
			w.Zeros(8)
			w.WriteD(info.ClanLogo)
			w.WriteC(0)
		} else {
			w.Zeros(13)
		}
	}
	return w.Bytes()
}

func (m *Manager) BuildFriendChangeAck(ctx context.Context, cs, idx int, f *shared.FriendModel, stateOverride int, isAuth bool) []byte {
	w := pb.NewWriter(96).WriteH(1815).WriteC(uint8(cs)).WriteC(uint8(idx))
	if (cs == 1 || cs == 4) && f != nil {
		if info := m.loadFriendInfo(ctx, f.PlayerID); info != nil && info.Nickname != "" {
			w.WriteC(uint8(len([]rune(info.Nickname)) + 1))
			writeU16Z(w, info.Nickname)
			w.WriteI64(f.PlayerID)
			w.WriteD(friendStatusWord(*f, info, stateOverride))
			if isAuth {
				w.WriteD(0xffffffff)
			} else {
				w.WriteD(0)
			}
			w.WriteC(uint8(info.Rank))
			w.Zeros(6)
			return w.Bytes()
		}
	}
	w.Zeros(24)
	return w.Bytes()
}

func (m *Manager) friendsOfPlayer(ctx context.Context, pid int64) []shared.FriendModel {
	if a := m.GetAccount(pid); a != nil && !a.IsBotSim {
		return a.Friends
	}
	if m.DB == nil || m.DB.Pool == nil {
		return nil
	}
	rows, err := shared.QueryMaps(ctx, m.DB.Pool, `SELECT object_id, id, state, removed FROM player_friends WHERE owner_id = $1 ORDER BY id`, pid)
	if err != nil {
		return nil
	}
	out := make([]shared.FriendModel, 0, len(rows))
	for _, x := range rows {
		out = append(out, shared.FriendModel{
			PlayerID: shared.AsInt64(x["id"]),
			ObjectID: shared.AsInt64(x["object_id"]),
			State:    shared.AsInt(x["state"]),
			Removed:  shared.AsBool(x["removed"]),
		})
	}
	return out
}

func (m *Manager) findRealAccountByNick(ctx context.Context, nick string) (int64, *shared.Account, bool) {
	if nick == "" {
		return 0, nil, false
	}
	if a := m.FindPlayerByNick(nick); a != nil && !a.IsBotSim {
		return a.PlayerID, a, true
	}
	if m.DB == nil || m.DB.Pool == nil {
		return 0, nil, false
	}
	row, err := shared.QueryOneMap(ctx, m.DB.Pool,
		`SELECT player_id FROM accounts WHERE LOWER(nickname) = LOWER($1) LIMIT 1`, nick)
	if err != nil || row == nil {
		return 0, nil, false
	}
	pid := shared.AsInt64(row["player_id"])
	if pid <= 0 {
		return 0, nil, false
	}
	acc := m.GetAccount(pid)
	if acc != nil && acc.IsBotSim {
		return 0, nil, false
	}
	return pid, acc, true
}

func (m *Manager) addFriendRow(ctx context.Context, ownerID, friendID int64, state int) int {
	list := m.friendsOfPlayer(ctx, ownerID)
	for i := range list {
		if list[i].PlayerID == friendID {
			if list[i].Removed {
				if m.DB != nil && m.DB.Pool != nil {
					if _, err := m.DB.Pool.Exec(ctx, `UPDATE player_friends SET removed = false WHERE owner_id = $1 AND id = $2`, ownerID, friendID); err != nil {
						return -1
					}
				}
				if a := m.GetAccount(ownerID); a != nil && i < len(a.Friends) {
					a.Friends[i].Removed = false
				}
			}
			return 1
		}
	}
	var objID int64
	if m.DB != nil && m.DB.Pool != nil {
		if err := m.DB.Pool.QueryRow(ctx,
			`INSERT INTO player_friends (id, owner_id, state) VALUES ($1, $2, $3) RETURNING object_id`,
			friendID, ownerID, state).Scan(&objID); err != nil {
			return -1
		}
	}
	if a := m.GetAccount(ownerID); a != nil {
		a.Friends = append(a.Friends, shared.FriendModel{
			PlayerID: friendID,
			ObjectID: objID,
			State:    state,
			Removed:  false,
		})
	}
	return 0
}

func friendIndex(list []shared.FriendModel, fid int64) int {
	for i, f := range list {
		if f.PlayerID == fid {
			return i
		}
	}
	return -1
}

func (c *GameClient) handleFriendInvite(op uint16, r *pb.Reader) {
	// Op 1811 (nickname invite) / 1818
	nick, err := r.ReadU(66)
	if err != nil {
		return
	}
	nick = strings.TrimSpace(nick)
	p := c.Player
	if p == nil {
		return
	}
	ackOp := uint16(1812)
	if op == 1818 {
		ackOp = 1819
	}
	sendErr := func(code uint32) {
		c.Session.Send(pb.NewWriter(8).WriteH(ackOp).WriteD(code).Bytes())
	}
	now := c.Mgr.Cfg.Now()
	if nick == "" || strings.EqualFold(nick, p.Nickname) || (op == 1811 && p.DurationSince("friendInvite", now) < 1.0) {
		sendErr(friendErrSelf)
		return
	}
	if len(p.Friends) >= 50 {
		sendErr(friendErrFull)
		return
	}
	targetID, targetAcc, ok := c.Mgr.findRealAccountByNick(c.Ctx(), nick)
	if !ok || targetID <= 0 || targetID == p.PlayerID {
		sendErr(friendErrNotFound)
		return
	}
	if friendIndex(p.Friends, targetID) >= 0 {
		sendErr(friendErrAlready)
		return
	}
	targetFriends := c.Mgr.friendsOfPlayer(c.Ctx(), targetID)
	if len(targetFriends) >= 50 {
		sendErr(friendErrFull)
		return
	}
	num := c.Mgr.addFriendRow(c.Ctx(), targetID, p.PlayerID, friendStateReceived)
	myState := friendStateSent
	if num == 1 {
		myState = 0
	}
	rr := c.Mgr.addFriendRow(c.Ctx(), p.PlayerID, targetID, myState)
	if rr == -1 || num == -1 {
		sendErr(friendErrFail)
		return
	}
	tl := c.Mgr.friendsOfPlayer(c.Ctx(), targetID)
	ti := friendIndex(tl, p.PlayerID)
	mi := friendIndex(p.Friends, targetID)
	if targetAcc != nil && ti >= 0 {
		cs := 1
		if num != 0 {
			cs = 4
		}
		c.Mgr.SendAccount(targetAcc, c.Mgr.BuildFriendChangeAck(c.Ctx(), cs, ti, &tl[ti], 0, false))
	}
	if mi >= 0 {
		c.Session.Send(c.Mgr.BuildFriendChangeAck(c.Ctx(), 1, mi, &p.Friends[mi], 0, false))
	}
	if op == 1811 {
		p.Touch("friendInvite", now)
	}
}

func (c *GameClient) handleFriendList() {
	c.SendFriendList(c.Player)
}

func (c *GameClient) SendFriendList(p *shared.Account) {
	if p == nil {
		return
	}
	c.Session.Send(c.Mgr.BuildFriendInfoAck(c.Ctx(), p.Friends, false))
}

func (c *GameClient) handleFriendAccept(r *pb.Reader) {
	// Op 1816
	idx, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	if int(idx) >= len(p.Friends) || p.Friends[idx].State != friendStateReceived {
		c.Session.Send(pb.NewWriter(10).WriteH(1817).WriteD(0x80000000).Bytes())
		return
	}
	p.Friends[idx].State = 0
	f := p.Friends[idx]
	if c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(), "UPDATE player_friends SET state = 0 WHERE owner_id = $1 AND id = $2", p.PlayerID, f.PlayerID)
	}
	c.Session.Send(c.Mgr.BuildFriendChangeAck(c.Ctx(), 2, int(idx), nil, 0, false))
	c.Session.Send(c.Mgr.BuildFriendChangeAck(c.Ctx(), 4, int(idx), &f, 0, false))

	if c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(), "UPDATE player_friends SET state = 0 WHERE owner_id = $1 AND id = $2", f.PlayerID, p.PlayerID)
	}
	if fc := c.Mgr.GetClient(f.PlayerID); fc != nil && fc.Player != nil {
		if i2 := friendIndex(fc.Player.Friends, p.PlayerID); i2 >= 0 {
			fc.Player.Friends[i2].State = 0
			fc.Session.Send(c.Mgr.BuildFriendChangeAck(c.Ctx(), 4, i2, &fc.Player.Friends[i2], 0, false))
		}
	}
}

func (c *GameClient) handleFriendRemove(r *pb.Reader) {
	// Op 1820
	idx, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	if p.DurationSince("friendDelete", now) < 1.0 {
		return
	}
	if int(idx) >= len(p.Friends) {
		c.Session.Send(pb.NewWriter(10).WriteH(1821).WriteD(0x80000000).Bytes())
		return
	}
	f := p.Friends[idx]
	if c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(), "DELETE FROM player_friends WHERE owner_id = $1 AND id = $2", p.PlayerID, f.PlayerID)
		_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(), "UPDATE player_friends SET removed = true WHERE owner_id = $1 AND id = $2", f.PlayerID, p.PlayerID)
	}
	if fc := c.Mgr.GetClient(f.PlayerID); fc != nil && fc.Player != nil {
		if i2 := friendIndex(fc.Player.Friends, p.PlayerID); i2 >= 0 {
			fc.Player.Friends[i2].Removed = true
			fc.Session.Send(c.Mgr.BuildFriendChangeAck(c.Ctx(), 4, i2, &fc.Player.Friends[i2], 0, false))
		}
	}
	p.Friends = append(p.Friends[:idx], p.Friends[idx+1:]...)
	c.Session.Send(c.Mgr.BuildFriendChangeAck(c.Ctx(), 3, int(idx), nil, 0, false))
	c.Session.Send(pb.NewWriter(10).WriteH(1821).WriteD(0).Bytes())
	c.SendFriendList(p)
	p.Touch("friendDelete", now)
}

// ---- Notes (1921/1930, 1926 -> 1927, 1928 -> 1929, push 1931, Auth list 1925) ----

type NoteEntry struct {
	ObjectID   int64
	SenderID   int64
	SenderName string
	Type       int
	Text       string
	ClanID     int
	ClanNote   int
	Days       int
	State      int
}

func writeNoteBody(w *pb.Writer, n NoteEntry) {
	ask := n.Type == 5
	clan := n.Type == 4
	sLen := len([]rune(n.SenderName))
	tLen := len([]rune(n.Text))
	w.WriteC(uint8(sLen + 1))
	if n.Type == 7 || ask || (clan && n.ClanNote != 0) {
		w.WriteC(0)
	} else {
		w.WriteC(uint8(tLen + 1))
	}
	writeU16Z(w, n.SenderName)
	if !clan && !ask {
		writeU16Z(w, n.Text)
	} else if n.ClanNote >= 4 && n.ClanNote <= 6 {
		w.WriteH(uint16(tLen + 1)).WriteH(uint16(n.ClanNote))
		u := utf16.Encode([]rune(n.Text))
		for _, ch := range u {
			w.WriteH(ch)
		}
		w.WriteC(0)
	} else if n.ClanNote == 0 {
		writeU16Z(w, n.Text)
	} else {
		w.WriteH(3).WriteD(uint32(n.ClanNote)).WriteH(0)
	}
}

func NoteReceiveAck(n NoteEntry) []byte {
	typ := n.Type
	if typ == 5 {
		typ = 6
	}
	state := n.State
	if state == 0 {
		state = 1
	}
	days := n.Days
	if days <= 0 {
		days = 1
	}
	w := pb.NewWriter(128+len(n.Text)*2).WriteH(1931).
		WriteD(uint32(n.ObjectID)).
		WriteI64(n.SenderID).
		WriteC(uint8(typ)).
		WriteC(uint8(state)).
		WriteC(uint8(days)).
		WriteD(uint32(n.ClanID))
	writeNoteBody(w, n)
	return w.Bytes()
}

func (m *Manager) CreateNote(ctx context.Context, owner *shared.Account, n NoteEntry) bool {
	if m == nil || owner == nil || owner.IsBotSim {
		return false
	}
	pool := m.dbPool()
	days := n.Days
	if days <= 0 {
		days = 15
	}
	exp := shared.NowNum64(m.Cfg.Now().Add(time.Duration(days)*24*time.Hour), "yyMMddHHmm")
	if pool != nil {
		var oid int64
		err := pool.QueryRow(ctx,
			`INSERT INTO player_messages(owner_id, sender_id, sender_name, clan_id, clan_note, text, type, state, expire_date)
			 VALUES($1, $2, $3, $4, $5, $6, $7, 1, $8) RETURNING object_id`,
			owner.PlayerID, n.SenderID, n.SenderName, n.ClanID, n.ClanNote, n.Text, n.Type, exp).Scan(&oid)
		if err != nil {
			m.Logger.Printf("[social] CreateNote failed: %v", err)
			return false
		}
		n.ObjectID = oid
	}
	n.State = 1
	n.Days = days
	m.SendAccount(owner, NoteReceiveAck(n))
	return true
}

func noteDaysLeft(exp int64, now time.Time) int {
	s := fmt.Sprintf("%010d", exp)
	end := shared.ConvertDate(s, now.Location())
	if end.Year() <= 1 {
		return 1
	}
	d := int((end.Sub(now).Milliseconds() + 86399999) / 86400000)
	if d < 1 {
		return 1
	}
	return d
}

func BuildNoteListAck(ctx context.Context, pool *pgxpool.Pool, now time.Time, ownerID int64) []byte {
	if pool == nil || ownerID <= 0 {
		return nil
	}
	nowNum := shared.NowNum64(now, "yyMMddHHmm")
	_, _ = pool.Exec(ctx, `DELETE FROM player_messages WHERE owner_id=$1 AND expire_date <= $2`, ownerID, nowNum)
	rows, err := shared.QueryMaps(ctx, pool, `SELECT * FROM player_messages WHERE owner_id=$1 ORDER BY object_id ASC`, ownerID)
	if err != nil || len(rows) == 0 {
		return nil
	}
	if len(rows) > 100 {
		rows = rows[:100]
	}
	notes := make([]NoteEntry, 0, len(rows))
	for _, x := range rows {
		notes = append(notes, NoteEntry{
			ObjectID:   shared.AsInt64(x["object_id"]),
			SenderID:   shared.AsInt64(x["sender_id"]),
			SenderName: shared.AsStr(x["sender_name"]),
			Type:       shared.AsInt(x["type"]),
			Text:       shared.AsStr(x["text"]),
			ClanID:     shared.AsInt(x["clan_id"]),
			ClanNote:   shared.AsInt(x["clan_note"]),
			State:      shared.AsInt(x["state"]),
			Days:       noteDaysLeft(shared.AsInt64(x["expire_date"]), now),
		})
	}
	w := pb.NewWriter(256+len(notes)*128).WriteH(1925).WriteC(0).WriteC(uint8(len(notes)))
	for _, n := range notes {
		w.WriteD(uint32(n.ObjectID)).WriteI64(n.SenderID).WriteC(uint8(n.Type)).WriteC(uint8(n.State)).WriteC(uint8(n.Days)).WriteD(uint32(n.ClanID))
	}
	for _, n := range notes {
		writeNoteBody(w, n)
	}
	return w.Bytes()
}

func (c *GameClient) handleNoteRead(r *pb.Reader) {
	// Op 1926 -> Ack 1927
	cnt, err := r.ReadC()
	if err != nil || cnt > 100 {
		return
	}
	ids := make([]int64, 0, int(cnt))
	for i := 0; i < int(cnt) && r.Remaining() >= 4; i++ {
		id, _ := r.ReadD()
		if id > 0 {
			ids = append(ids, int64(id))
		}
	}
	p := c.Player
	if p == nil || len(ids) == 0 {
		return
	}
	pool := c.dbPool()
	if pool != nil {
		exp := shared.NowNum64(c.Mgr.Cfg.Now().Add(7*24*time.Hour), "yyMMddHHmm")
		_, _ = pool.Exec(c.Ctx(), `UPDATE player_messages SET expire_date=$1, state=0 WHERE object_id = ANY($2) AND owner_id=$3`, exp, ids, p.PlayerID)
	}
	w := pb.NewWriter(8+len(ids)*4).WriteH(1927).WriteC(uint8(len(ids)))
	for _, id := range ids {
		w.WriteD(uint32(id))
	}
	c.sendPacket(w.Bytes())
}

func (c *GameClient) handleNoteSend(op uint16, r *pb.Reader) {
	// Op 1921 (by nick) / 1930 (by playerId) -> Ack 1922 {D err}
	p := c.Player
	if p == nil {
		return
	}
	var nick, text string
	var target *shared.Account
	pool := c.dbPool()

	if op == 1921 {
		nLen, e1 := r.ReadC()
		if e1 != nil {
			return
		}
		tLen, e2 := r.ReadC()
		if e2 != nil {
			return
		}
		nick, _ = r.ReadU(int(nLen) * 2)
		text, _ = r.ReadU(int(tLen) * 2)
		nick = strings.TrimSpace(nick)
		if nick == "" || strings.EqualFold(nick, p.Nickname) {
			return
		}
		if b := BanState(c.Ctx(), c.Mgr, p); b != "" {
			if b == "ban" {
				c.Session.Send(auth.AnnounceAck("Your account is banned."))
			} else {
				c.Session.Send(auth.AnnounceAck("You are muted and cannot send notes."))
			}
			return
		}
		if _, acc, ok := c.Mgr.findRealAccountByNick(c.Ctx(), nick); ok {
			if acc != nil {
				target = acc
			} else if pool != nil {
				target, _ = shared.GetAccountDB(c.Ctx(), pool, "nickname", nick, 0, false, c.Mgr.Cfg.Now())
			}
		}
	} else {
		pid, err := r.ReadQ()
		if err != nil || pid == p.PlayerID || pid <= 0 {
			return
		}
		tLen, e2 := r.ReadC()
		if e2 != nil {
			return
		}
		text, _ = r.ReadU(int(tLen) * 2)
		target = c.Mgr.GetAccount(pid)
		if target == nil && pool != nil {
			target, _ = shared.GetAccountDB(c.Ctx(), pool, "player_id", pid, 0, false, c.Mgr.Cfg.Now())
		}
	}

	var errCode uint32
	if target == nil || target.IsBotSim {
		errCode = 0x8000107e
	} else if pool != nil {
		row, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT COUNT(*) AS n FROM player_messages WHERE owner_id=$1`, target.PlayerID)
		if row != nil && shared.AsInt(row["n"]) >= 100 {
			errCode = 0x8000107f
		}
	}
	if errCode == 0 {
		ok := c.Mgr.CreateNote(c.Ctx(), target, NoteEntry{
			SenderID:   p.PlayerID,
			SenderName: p.Nickname,
			Type:       0,
			Text:       text,
			Days:       15,
		})
		if !ok {
			errCode = 0x80000000
		}
	}
	c.sendPacket(pb.NewWriter(8).WriteH(1922).WriteD(errCode).Bytes())
}

func (c *GameClient) handleNoteDelete(r *pb.Reader) {
	// Op 1928 -> Ack 1929
	cnt, err := r.ReadC()
	if err != nil {
		return
	}
	ids := make([]int64, 0, int(cnt))
	for i := 0; i < int(cnt) && r.Remaining() >= 4; i++ {
		id, _ := r.ReadD()
		ids = append(ids, int64(id))
	}
	p := c.Player
	if p == nil {
		return
	}
	var errCode uint32
	if len(ids) == 0 {
		errCode = 0x80000000
	} else if pool := c.dbPool(); pool != nil {
		if _, err := pool.Exec(c.Ctx(), `DELETE FROM player_messages WHERE object_id = ANY($1) AND owner_id=$2`, ids, p.PlayerID); err != nil {
			errCode = 0x80000000
		}
	}
	w := pb.NewWriter(8+len(ids)*4).WriteH(1929).WriteD(errCode).WriteC(uint8(len(ids)))
	for _, id := range ids {
		w.WriteD(uint32(id))
	}
	c.sendPacket(w.Bytes())
}

func missionCardSetPrice(setID int) int {
	switch setID {
	case 1, 2, 3, 13:
		return 0
	case 5, 6, 7, 15:
		return 5000
	case 8:
		return 5400
	case 9:
		return 5800
	case 10:
		return 8300
	case 11:
		return 11000
	case 12:
		return 14000
	case 14:
		return 5500
	case 16:
		return 9500
	case 17:
		return 9000
	default:
		return 5000
	}
}

func missionCardSetMinRank(setID int) int {
	switch setID {
	case 10:
		return 5
	case 11:
		return 17
	case 12:
		return 31
	default:
		return 0
	}
}

func (c *GameClient) handleMissionBuy(r *pb.Reader) {
	// Op 2364 -> Ack 2365 (D err, D gold, C active, 89B questing, D cash)
	cardSetID, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil || p.Mission == nil {
		return
	}
	setID := int(cardSetID)
	var dataStore *shared.DataStore
	if c.Mgr != nil {
		dataStore = c.Mgr.Data
	}
	hasDB := c.Mgr != nil && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil
	p.Mu.Lock()
	var errCode uint32
	bought := 0
	freeSlot := -1
	for i := 0; i < shared.MissionSlots; i++ {
		ms := p.Mission.At(i)
		if ms.IsEmpty() {
			if freeSlot < 0 {
				freeSlot = i
			}
		} else if ms.CardSetID > 0 && ms.CardSetID != 13 {
			bought++
		}
	}
	cost := missionCardSetPrice(setID)
	minRank := missionCardSetMinRank(setID)
	if setID <= 1 || setID == 13 {
		errCode = 0x8000104c
	} else if p.GetRank() < minRank {
		errCode = 0x8000104c
	} else if p.Mission.OwnsCardSet(setID) {
		errCode = 0x8000104d
	} else if bought >= 3 || freeSlot < 0 {
		errCode = 0x8000104e
	} else if p.Gold < cost {
		errCode = 0x8000104c
	} else if hasDB && !shared.AddMoney(c.Ctx(), c.Mgr.DB.Pool, p, -cost, 0, p.Tags) {
		errCode = 0x8000104c
	} else {
		if !hasDB {
			p.Gold -= cost
		}
		ms := p.Mission.At(freeSlot)
		ms.CardSetID = setID
		ms.CurrentCard = 0
		ms.Progress = [shared.MissionProgressSize]byte{}
		p.Mission.ActualMission = freeSlot
		if hasDB {
			shared.UpdatePlayerMissionSlotProgress(c.Ctx(), c.Mgr.DB.Pool, p.PlayerID, freeSlot, ms.Progress[:], 0, ms.CardSetID)
			shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "player_missions", "current_mission", freeSlot, "owner_id", p.PlayerID)
		}
	}
	gold := p.Gold
	cash := p.Cash
	active := p.Mission.ActualMission
	qBlock := auth.QuestingInfo(dataStore, p.Mission)
	p.Mu.Unlock()
	w := pb.NewWriter(108).WriteH(2365).WriteD(errCode)
	if errCode == 0 {
		w.WriteD(uint32(gold)).WriteC(uint8(active)).WriteB(qBlock).WriteD(uint32(cash))
	}
	c.sendPacket(w.Bytes())
}

func (c *GameClient) handleMissionSelect(r *pb.Reader) {
	// Op 2360 (C slot, C card, H cardFlags) -> no ack
	actualIdx, e1 := r.ReadC()
	if e1 != nil {
		return
	}
	cardIdx, e2 := r.ReadC()
	if e2 != nil {
		return
	}
	if r.Remaining() >= 2 {
		_, _ = r.ReadH()
	}
	p := c.Player
	if p == nil || p.Mission == nil {
		return
	}
	hasDB := c.Mgr != nil && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil
	p.Mu.Lock()
	if int(actualIdx) >= 0 && int(actualIdx) < shared.MissionSlots && int(cardIdx) < 10 {
		if ms := p.Mission.At(int(actualIdx)); ms != nil && !ms.IsEmpty() {
			p.Mission.ActualMission = int(actualIdx)
			ms.CurrentCard = int(cardIdx)
			if hasDB {
				shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "player_missions", "current_mission", int(actualIdx), "owner_id", p.PlayerID)
				shared.UpdatePlayerMissionSlotProgress(c.Ctx(), c.Mgr.DB.Pool, p.PlayerID, int(actualIdx), ms.Progress[:], ms.CurrentCard, ms.CardSetID)
			}
		}
	}
	p.Mu.Unlock()
}

func (c *GameClient) handleMissionDelete(r *pb.Reader) {
	// Op 2366 -> Ack 2367 (D err, 89B questing)
	slotIdx, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil || p.Mission == nil {
		return
	}
	var dataStore *shared.DataStore
	if c.Mgr != nil {
		dataStore = c.Mgr.Data
	}
	hasDB := c.Mgr != nil && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil
	p.Mu.Lock()
	var errCode uint32
	if int(slotIdx) < 0 || int(slotIdx) >= shared.MissionSlots {
		errCode = 0x80001050
	} else if ms := p.Mission.At(int(slotIdx)); ms == nil || ms.IsEmpty() {
		errCode = 0x80001050
	} else {
		ms.CardSetID = 0
		ms.CurrentCard = 0
		ms.Progress = [shared.MissionProgressSize]byte{}
		if next := p.Mission.FirstOwnedSlot(); next >= 0 {
			p.Mission.ActualMission = next
		} else {
			p.Mission.ActualMission = 0
		}
		if hasDB {
			shared.UpdatePlayerMissionSlotProgress(c.Ctx(), c.Mgr.DB.Pool, p.PlayerID, int(slotIdx), ms.Progress[:], 0, 0)
			shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "player_missions", "current_mission", p.Mission.ActualMission, "owner_id", p.PlayerID)
		}
	}
	qBlock := auth.QuestingInfo(dataStore, p.Mission)
	p.Mu.Unlock()
	w := pb.NewWriter(96).WriteH(2367).WriteD(errCode)
	if errCode == 0 {
		w.WriteB(qBlock)
	}
	c.sendPacket(w.Bytes())
}

var (
	questPackedMu   sync.Mutex
	questPackedData []byte
)

func (c *GameClient) handleQuestList() {
	// Op 8709 -> Ack 8710 zlib Quest.bin chunks (matches TS socialHandlers.ts:499-509)
	questPackedMu.Lock()
	if questPackedData == nil {
		var raw []byte
		if c.Mgr != nil && c.Mgr.Cfg != nil && c.Mgr.Cfg.DataDir != "" {
			if b, err := os.ReadFile(filepath.Join(c.Mgr.Cfg.DataDir, "Quest.bin")); err == nil && len(b) > 0 && len(b)%16224 == 0 {
				raw = b
			}
		}
		if len(raw) == 0 {
			raw = make([]byte, 16224)
		}
		questPackedData = shared.ZlibCompress(raw)
	}
	packed := questPackedData
	questPackedMu.Unlock()

	w := pb.NewWriter(len(packed)+64).WriteH(8710).WriteD(uint32(len(packed)))
	for off := 0; off < len(packed); off += 8875 {
		end := off + 8875
		if end > len(packed) {
			end = len(packed)
		}
		ch := packed[off:end]
		w.WriteD(uint32(off)).WriteD(uint32(len(ch))).WriteB(ch)
	}
	c.sendPacket(w.Bytes())
}

func (c *GameClient) handleGiftList() {
	// Op 1041 / 1043 -> Ack 1044
	p := c.Player
	pool := c.dbPool()
	if p == nil || pool == nil {
		c.sendPacket(pb.NewWriter(4).WriteH(1044).WriteH(0).Bytes())
		return
	}
	rows, err := shared.QueryMaps(c.Ctx(), pool,
		`SELECT object_id, sender_id, sender_name, text, expire_date FROM player_messages WHERE owner_id=$1 AND type=2 ORDER BY object_id DESC LIMIT 25`,
		p.PlayerID)
	if err != nil || len(rows) == 0 {
		c.sendPacket(pb.NewWriter(4).WriteH(1044).WriteH(0).Bytes())
		return
	}
	now := c.Mgr.Cfg.Now()
	w := pb.NewWriter(64 + len(rows)*64).WriteH(1044).WriteH(uint16(len(rows)))
	for _, r := range rows {
		w.WriteD(uint32(shared.AsInt64(r["object_id"]))).
			WriteD(uint32(shared.AsInt64(r["sender_id"]))).
			WriteC(uint8(noteDaysLeft(shared.AsInt64(r["expire_date"]), now)))
		writeU16Z(w, shared.AsStr(r["sender_name"]))
		writeU16Z(w, shared.AsStr(r["text"]))
	}
	c.sendPacket(w.Bytes())
}


