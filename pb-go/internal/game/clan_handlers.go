package game

import (
	"context"
	"encoding/binary"
	"fmt"
	"math"
	"math/rand"
	"strconv"
	"strings"
	"time"
	"unicode/utf16"

	"github.com/jackc/pgx/v5/pgxpool"

	"pb-go/internal/auth"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

type clanRow struct {
	ID             int
	Name           string
	Logo           uint32
	Info           string
	News           string
	OwnerID        int64
	Rank           int
	Exp            int
	Points         int
	CreateDate     int
	MaxPlayers     int
	NameColor      int
	Effects        int
	Matches        int
	Wins           int
	Loses          int
	Authority      int
	RankLimit      int
	MinAge         int
	MaxAge         int
	JoinPermission int
}

const (
	clanNoteInvite       = 1
	clanNoteInviteAccept = 2
	clanNoteInviteDeny   = 3
	clanNoteJoinAccept   = 4
	clanNoteJoinDeny     = 5
	clanNoteSecession    = 6
	clanNoteDeportation  = 7
	clanNoteMaster       = 8
	clanNoteStaff        = 9
	clanNoteRegular      = 10

	noteTypeClan    = 4
	noteTypeClanAsk = 5
)

var medalSteps = [][4]uint32{
	{500, 2, 1, 0x3E4CCCCD}, {700, 3, 1, 0x3D4CCCCD}, {1000, 5, 1, 0x3E4CCCCD}, {1300, 8, 1, 0x3D4CCCCD},
	{1700, 2, 2, 0x3F000000}, {2000, 3, 2, 0x3DCCCCCD}, {2500, 5, 2, 0x3E99999A}, {3000, 8, 2, 0x3DA3D70A},
	{4000, 4, 1, 0x40000000}, {5000, 7, 1, 0x3E99999A}, {6000, 2, 3, 0x3F400000}, {7000, 3, 3, 0x3E19999A},
	{8000, 5, 3, 0x3F000000}, {10000, 8, 3, 0x3DF5C28F}, {12000, 4, 2, 0x40400000}, {14000, 7, 2, 0x3F000000},
	{16000, 1, 1, 0x3E4CCCCD}, {18000, 2, 4, 0x3F800000}, {20000, 3, 4, 0x3E4CCCCD}, {23000, 5, 4, 0x3F333333},
	{25000, 8, 4, 0x3E19999A}, {28000, 4, 3, 0x40800000}, {30000, 7, 3, 0x3F333333}, {32000, 1, 2, 0x3F000000},
	{35000, 4, 4, 0x40A00000}, {37000, 7, 4, 0x3F666666}, {40000, 1, 3, 0x3F400000}, {43000, 6, 1, 0x3D4CCCCD},
	{45000, 1, 4, 0x3F800000}, {50000, 6, 2, 0x3DCCCCCD},
}

func clanUnit(n int) int {
	switch {
	case n >= 250:
		return 7
	case n >= 200:
		return 6
	case n >= 150:
		return 5
	case n >= 100:
		return 4
	case n >= 50:
		return 3
	case n >= 30:
		return 2
	case n >= 10:
		return 1
	default:
		return 0
	}
}

func clanStatusU64(status uint32, online bool) uint64 {
	ch := status & 0xff
	room := (status >> 8) & 0xff
	srv := (status >> 16) & 0xff
	cm := (status >> 24) & 0xff
	st := uint32(friendStateOnline)
	var rr, cc, ss uint32
	if !online {
		st = friendStateOffline
	} else if room != 255 && !(cm != 255 || room == 255) {
		st = friendStateRoom
		rr = room
		cc = ch
	} else if (cm != 255 || room == 255) && ch != 255 {
		st = friendStateLobby
		cc = ch
	}
	if online && srv != 255 {
		ss = srv
	}
	low := ((st & 0xff) << 28) | ((ss & 0xff) << 20) | ((cc & 0xff) << 12) | (rr & 0xfff)
	var high uint64
	if cm != 255 {
		high = uint64(cm + 1)
	}
	return (high << 32) | uint64(low)
}

func writeUTF16Raw(w *pb.Writer, s string) {
	for _, u := range utf16.Encode([]rune(s)) {
		w.WriteH(u)
	}
}

func rowToClan(x map[string]any) *clanRow {
	if x == nil {
		return nil
	}
	maxP := shared.AsInt(x["max_players"])
	if maxP <= 0 {
		maxP = 50
	}
	pts := 1000
	if x["point"] != nil {
		pts = shared.AsInt(x["point"])
	}
	return &clanRow{
		ID:             shared.AsInt(x["id"]),
		Name:           shared.AsStr(x["name"]),
		Logo:           shared.AsU32(x["logo"]),
		Info:           shared.AsStr(x["info"]),
		News:           shared.AsStr(x["news"]),
		OwnerID:        shared.AsInt64(x["owner_id"]),
		Rank:           shared.AsInt(x["rank"]),
		Exp:            shared.AsInt(x["exp"]),
		Points:         pts,
		CreateDate:     shared.AsInt(x["create_date"]),
		MaxPlayers:     maxP,
		NameColor:      shared.AsInt(x["name_color"]),
		Effects:        shared.AsInt(x["effects"]),
		Matches:        shared.AsInt(x["matches"]),
		Wins:           shared.AsInt(x["match_wins"]),
		Loses:          shared.AsInt(x["match_loses"]),
		Authority:      shared.AsInt(x["authority"]),
		RankLimit:      shared.AsInt(x["rank_limit"]),
		MinAge:         shared.AsInt(x["min_age_limit"]),
		MaxAge:         shared.AsInt(x["max_age_limit"]),
		JoinPermission: shared.AsInt(x["join_permission"]),
	}
}

func clanByID(ctx context.Context, pool *pgxpool.Pool, id int) *clanRow {
	if id <= 0 || pool == nil {
		return nil
	}
	x, err := shared.QueryOneMap(ctx, pool, `SELECT * FROM system_clan WHERE id=$1`, id)
	if err != nil || x == nil {
		return nil
	}
	return rowToClan(x)
}

func allClansDB(ctx context.Context, pool *pgxpool.Pool) []*clanRow {
	if pool == nil {
		return nil
	}
	rows, err := shared.QueryMaps(ctx, pool, `SELECT * FROM system_clan ORDER BY id ASC`)
	if err != nil {
		return nil
	}
	out := make([]*clanRow, 0, len(rows))
	for _, r := range rows {
		if cl := rowToClan(r); cl != nil {
			out = append(out, cl)
		}
	}
	return out
}

func (m *Manager) clanAccountLookup(ctx context.Context, pid int64) *shared.Account {
	if a := m.GetAccount(pid); a != nil && !a.IsBotSim {
		return a
	}
	if m.DB == nil || m.DB.Pool == nil {
		return nil
	}
	a, err := shared.GetAccountDB(ctx, m.DB.Pool, "player_id", pid, 31, false, m.Cfg.Now())
	if err != nil {
		return nil
	}
	return a
}

func (m *Manager) isRealOnline(a *shared.Account) bool {
	if a == nil || a.IsBotSim {
		return false
	}
	return m.GetClient(a.PlayerID) != nil
}

func (m *Manager) clanMessageCount(ctx context.Context, pid int64) int {
	if m.DB == nil || m.DB.Pool == nil {
		return 0
	}
	row, err := shared.QueryOneMap(ctx, m.DB.Pool, `SELECT COUNT(*) AS n FROM player_messages WHERE owner_id=$1`, strconv.FormatInt(pid, 10))
	if err != nil || row == nil {
		return 0
	}
	return shared.AsInt(row["n"])
}

func isClanStaff(p *shared.Account, cl *clanRow) bool {
	if p == nil || cl == nil {
		return false
	}
	return (p.ClanAccess >= 1 && p.ClanAccess <= 2) || p.PlayerID == cl.OwnerID
}

func clanMedalInfoAck() []byte {
	w := pb.NewWriter(16 + 2*8 + len(medalSteps)*12*2).WriteH(991).WriteD(0).WriteC(0)
	for _, slot := range []uint32{1, 2} {
		w.WriteD(slot).WriteD(uint32(len(medalSteps)))
		for _, st := range medalSteps {
			w.WriteD(st[0]).WriteH(uint16(st[1])).WriteH(uint16(st[2])).WriteD(st[3])
		}
	}
	return w.Bytes()
}

func ClanChatAck(nick string, gm bool, nickColor int, text string) []byte {
	nRunes := len([]rune(nick))
	tRunes := len([]rune(text))
	w := pb.NewWriter(64 + tRunes*2).WriteH(855).WriteC(uint8(nRunes + 1))
	writeU16Z(w, nick)
	if gm {
		w.WriteC(1)
	} else {
		w.WriteC(0)
	}
	w.WriteC(uint8(nickColor))
	w.WriteC(uint8(tRunes + 1))
	writeU16Z(w, text)
	return w.Bytes()
}

func ClanMemberInfoAckBytes(ctx context.Context, pool *pgxpool.Pool, p *shared.Account) []byte {
	if p == nil || p.ClanID <= 0 || pool == nil {
		return pb.NewWriter(8).WriteH(845).WriteC(0).Bytes()
	}
	rows, _ := shared.QueryMaps(ctx, pool, `
		SELECT a.player_id, a.nickname, a.rank, a.online, a.status,
		       COALESCE(s.clan_match_wins,0) AS w, COALESCE(s.clan_match_loses,0) AS l,
		       COALESCE(e.namecard_id,0) AS nc, COALESCE(b.nick_border_color,0) AS nb
		FROM accounts a
		LEFT JOIN player_stat_clans s ON s.owner_id=a.player_id
		LEFT JOIN player_equipments e ON e.owner_id=a.player_id
		LEFT JOIN player_bonus b ON b.owner_id=a.player_id
		WHERE a.clan_id=$1 AND a.player_id<>$2`, p.ClanID, p.PlayerID)
	valid := make([]map[string]any, 0, len(rows))
	for _, x := range rows {
		if shared.AsStr(x["nickname"]) != "" && shared.AsInt64(x["player_id"]) >= 1 {
			valid = append(valid, x)
		}
	}
	w := pb.NewWriter(16 + len(valid)*96).WriteH(845).WriteC(uint8(len(valid)))
	for _, x := range valid {
		nick := shared.AsStr(x["nickname"])
		w.WriteC(uint8(len([]rune(nick)) + 1))
		writeU16Z(w, nick)
		w.WriteI64(shared.AsInt64(x["player_id"]))
		w.WriteQ(clanStatusU64(shared.AsU32(x["status"]), shared.AsBool(x["online"])))
		w.WriteC(uint8(shared.AsInt(x["rank"])))
		w.WriteD(uint32(shared.AsInt(x["w"])))
		w.WriteD(uint32(shared.AsInt(x["l"])))
		w.WriteD(uint32(shared.AsInt(x["nc"])))
		w.WriteC(uint8(shared.AsInt(x["nb"])))
		w.WriteD(10).WriteD(20).WriteD(30)
	}
	return w.Bytes()
}

func (m *Manager) clanMemberInsertAck(ctx context.Context, a *shared.Account) []byte {
	w := pb.NewWriter(128).WriteH(847).WriteC(uint8(len([]rune(a.Nickname)) + 1))
	writeU16Z(w, a.Nickname)
	w.WriteI64(a.PlayerID)
	w.WriteQ(clanStatusU64(a.Status.Buffer(), m.isRealOnline(a)))
	w.WriteC(uint8(a.GetRank())).WriteC(uint8(a.NickColor))
	var wins, loses int
	if m.DB != nil && m.DB.Pool != nil {
		if row, err := shared.QueryOneMap(ctx, m.DB.Pool, `SELECT clan_match_wins AS w, clan_match_loses AS l FROM player_stat_clans WHERE owner_id=$1`, a.PlayerID); err == nil && row != nil {
			wins = shared.AsInt(row["w"])
			loses = shared.AsInt(row["l"])
		}
	}
	nc := 0
	if a.Equipment != nil {
		nc = a.Equipment.NameCardID
	}
	nb := 0
	if a.Bonus != nil {
		nb = a.Bonus.NickBorderColor
	}
	w.WriteD(uint32(wins)).WriteD(uint32(loses)).WriteD(uint32(nc)).WriteC(uint8(nb)).WriteD(10).WriteD(20).WriteD(30)
	return w.Bytes()
}

func clipUTF8Bytes(s string, maxBytes int) []byte {
	if len(s) <= maxBytes {
		return []byte(s)
	}
	cut := 0
	for i := range s {
		if i > maxBytes {
			break
		}
		cut = i
	}
	return []byte(s[:cut])
}

func clanExpBounds(rank, curExp int) (prevExp, nextExp uint32) {
	clanRankMu.RLock()
	nextVal := clanRankNeed[rank]
	var prevVal int
	if rank > 0 {
		prevVal = clanRankNeed[rank-1]
	}
	clanRankMu.RUnlock()
	if nextVal <= 0 {
		nextVal = (rank + 1) * 50000
		if curExp >= nextVal {
			nextVal = curExp + 10000
		}
	}
	if prevVal < 0 || prevVal >= nextVal {
		prevVal = 0
	}
	return uint32(prevVal), uint32(nextVal)
}

func encodeClanDetailTail(prevExp, nextExp uint32, highlights [5]struct {
	nick      string
	nickColor int
	value     uint32
}) []byte {
	tail := make([]byte, 148)
	tail[0] = 0x53 // 'S': extended Sorotan + EXP bounds block
	binary.LittleEndian.PutUint32(tail[1:5], prevExp)
	binary.LittleEndian.PutUint32(tail[5:9], nextExp)
	for i := 0; i < 5; i++ {
		off := 9 + i*27
		copy(tail[off:off+22], clipUTF8Bytes(highlights[i].nick, 22))
		tail[off+22] = uint8(highlights[i].nickColor)
		binary.LittleEndian.PutUint32(tail[off+23:off+27], highlights[i].value)
	}
	return tail
}

func (m *Manager) clanHighlights(ctx context.Context, cl *clanRow, ownerNick string, ownerColor int) [5]struct {
	nick      string
	nickColor int
	value     uint32
} {
	var out [5]struct {
		nick      string
		nickColor int
		value     uint32
	}
	for i := range out {
		out[i].nick = ownerNick
		out[i].nickColor = ownerColor
	}
	if cl == nil || m == nil || m.DB == nil || m.DB.Pool == nil {
		return out
	}
	rows, err := shared.QueryMaps(ctx, m.DB.Pool, `
		SELECT a.player_id, a.nickname, a.nick_color, a.exp,
		       COALESCE(b.kills_count,0) AS kills,
		       COALESCE(b.deaths_count,0) AS deaths,
		       COALESCE(b.matches,0) AS matches,
		       COALESCE(b.match_wins,0) AS wins
		FROM accounts a
		LEFT JOIN player_stat_basics b ON b.owner_id=a.player_id
		WHERE a.clan_id=$1
		ORDER BY (CASE WHEN a.player_id=$2 THEN 0 ELSE 1 END), a.exp DESC`, cl.ID, cl.OwnerID)
	if err != nil || len(rows) == 0 {
		return out
	}
	bestVal := [5]int64{-1, -1, -1, -1, -1}
	bestOwner := [5]bool{}
	for _, r := range rows {
		nick := shared.AsStr(r["nickname"])
		if nick == "" {
			continue
		}
		color := shared.AsInt(r["nick_color"])
		isOwner := shared.AsInt64(r["player_id"]) == cl.OwnerID
		expV := shared.AsInt64(r["exp"])
		killsV := shared.AsInt64(r["kills"])
		deathsV := shared.AsInt64(r["deaths"])
		winsV := shared.AsInt64(r["wins"])
		matchesV := shared.AsInt64(r["matches"])
		var kdScaled int64
		if killsV > 0 || deathsV > 0 {
			denom := float64(deathsV)
			if denom < 1 {
				denom = 1
			}
			kdScaled = int64(math.Round((float64(killsV) / denom) * 100.0))
		}
		vals := [5]int64{expV, killsV, winsV, kdScaled, matchesV}
		for i, v := range vals {
			if v < 0 {
				v = 0
			}
			if v > bestVal[i] || (v == bestVal[i] && isOwner && !bestOwner[i]) {
				bestVal[i] = v
				bestOwner[i] = isOwner
				out[i].nick = nick
				out[i].nickColor = color
				if v > math.MaxUint32 {
					out[i].value = math.MaxUint32
				} else {
					out[i].value = uint32(v)
				}
			}
		}
	}
	return out
}

func (m *Manager) clanDetailAck(ctx context.Context, echo uint32, cl *clanRow) []byte {
	blob := pb.NewWriter(1620)
	if cl != nil && m.DB != nil && m.DB.Pool != nil {
		owner, _ := shared.QueryOneMap(ctx, m.DB.Pool, `SELECT nickname, nick_color, rank FROM accounts WHERE player_id=$1`, cl.OwnerID)
		ownerNick := shared.AsStr(owner["nickname"])
		ownerColor := shared.AsInt(owner["nick_color"])
		n := shared.GetClanPlayers(ctx, m.DB.Pool, cl.ID)
		blob.WriteD(uint32(cl.ID))
		auth.CSWriteU(blob, cl.Name, 34)
		blob.WriteC(uint8(cl.Rank)).WriteC(uint8(n)).WriteC(uint8(cl.MaxPlayers)).WriteD(uint32(cl.CreateDate)).WriteD(cl.Logo)
		blob.WriteC(uint8(cl.NameColor)).WriteC(uint8(cl.Effects)).WriteC(uint8(clanUnit(n)))
		blob.WriteD(uint32(cl.Exp)).WriteI64(cl.OwnerID).Zeros(4)
		auth.CSWriteU(blob, ownerNick, 66)
		blob.WriteC(uint8(ownerColor)).WriteC(uint8(shared.AsInt(owner["rank"])))
		auth.CSWriteU(blob, cl.Info, 510)
		blob.Zeros(41)
		blob.WriteC(uint8(cl.JoinPermission)).WriteC(uint8(cl.RankLimit)).WriteC(uint8(cl.MaxAge)).WriteC(uint8(cl.MinAge)).WriteC(uint8(cl.Authority))
		auth.CSWriteU(blob, cl.News, 510)
		blob.WriteD(uint32(cl.Points)).WriteD(uint32(cl.Wins)).WriteD(uint32(cl.Loses)).Zeros(96)
		blob.WriteD(uint32(cl.Matches)).WriteD(uint32(cl.Wins)).WriteD(uint32(cl.Loses)).WriteD(0).WriteD(0).Zeros(20)
		blob.Zeros(48).Zeros(48).WriteD(0).WriteD(0).WriteC(0).WriteD(uint32(cl.Rank))
		prevExp, nextExp := clanExpBounds(cl.Rank, cl.Exp)
		blob.WriteB(encodeClanDetailTail(prevExp, nextExp, m.clanHighlights(ctx, cl, ownerNick, ownerColor)))
	}
	raw := blob.Bytes()
	full := make([]byte, 1607)
	copy(full, raw)
	return pb.NewWriter(1616).WriteH(801).WriteD(echo).WriteB(full).Bytes()
}

func (m *Manager) clanAcceptResultAck(ctx context.Context, cl *clanRow, owner *shared.Account, count int) []byte {
	ownerNick, ownerColor, ownerRank := "", 0, 0
	if owner != nil {
		ownerNick = owner.Nickname
		ownerColor = owner.NickColor
		ownerRank = owner.GetRank()
	}
	unit := 0
	if m.DB != nil && m.DB.Pool != nil {
		unit = clanUnit(shared.GetClanPlayers(ctx, m.DB.Pool, cl.ID))
	}
	w := pb.NewWriter(1300).WriteH(824).WriteD(uint32(cl.ID))
	auth.CSWriteU(w, cl.Name, 34)
	w.WriteC(uint8(cl.Rank)).WriteC(uint8(count)).WriteC(uint8(cl.MaxPlayers)).WriteD(uint32(cl.CreateDate)).WriteD(cl.Logo)
	w.WriteC(uint8(cl.NameColor)).WriteC(uint8(cl.Effects)).WriteC(uint8(unit))
	w.WriteD(uint32(cl.Exp)).WriteD(10).WriteI64(cl.OwnerID)
	auth.CSWriteU(w, ownerNick, 66)
	w.WriteC(uint8(ownerColor)).WriteC(uint8(ownerRank))
	auth.CSWriteU(w, cl.Info, 510)
	auth.CSWriteU(w, "Temp", 42)
	w.WriteC(uint8(cl.RankLimit)).WriteC(uint8(cl.MinAge)).WriteC(uint8(cl.MaxAge)).WriteC(uint8(cl.Authority))
	auth.CSWriteU(w, cl.News, 510)
	w.WriteD(uint32(cl.Matches)).WriteD(uint32(cl.Wins)).WriteD(uint32(cl.Loses))
	w.WriteD(uint32(cl.Matches)).WriteD(uint32(cl.Wins)).WriteD(uint32(cl.Loses))
	return w.Bytes()
}

func (m *Manager) sendClanNote(ctx context.Context, owner *shared.Account, cl *clanRow, sender int64, clanNote int, noteType int, text string) {
	if owner == nil || cl == nil {
		return
	}
	m.CreateNote(ctx, owner, NoteEntry{
		SenderID:   sender,
		SenderName: cl.Name,
		Type:       noteType,
		Text:       text,
		ClanID:     cl.ID,
		ClanNote:   clanNote,
		Days:       15,
	})
}

func (c *GameClient) handleClanEnter() {
	p := c.Player
	if p == nil {
		return
	}
	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		rm.ChangeSlotState(p.SlotID, SlotStateCLAN, false)
		rm.UpdateSlotsInfo()
		rm.Mu.Unlock()
	}
	req := 0
	if p.ClanID == 0 && p.Nickname != "" && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		if row, err := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT clan_id FROM system_clan_invites WHERE player_id=$1 LIMIT 1`, strconv.FormatInt(p.PlayerID, 10)); err == nil && row != nil {
			req = shared.AsInt(row["clan_id"])
		}
	}
	id := p.Clan.ID
	if req > 0 {
		id = req
	}
	w := pb.NewWriter(32).WriteH(770).WriteD(0).WriteD(uint32(id)).WriteD(uint32(p.ClanAccess))
	if !(id != 0 && p.ClanAccess != 0) {
		n := len(allClansDB(c.Ctx(), c.Mgr.DB.Pool))
		pages := (n + 14) / 15
		w.WriteD(uint32(n)).WriteC(15).WriteH(uint16(pages)).WriteD(uint32(shared.NowNum64(c.Mgr.Cfg.Now(), "MMddHHmmss")))
	}
	c.sendPacket(w.Bytes())
	c.sendPacket(clanMedalInfoAck())
	if p.Clan.ID > 0 && req == 0 {
		if cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.Clan.ID); cl != nil {
			c.sendPacket(c.Mgr.clanDetailAck(c.Ctx(), 0, cl))
		}
	}
}

func (c *GameClient) handleClanLeave() {
	p := c.Player
	if p == nil {
		return
	}
	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		rm.ChangeSlotState(p.SlotID, SlotStateNORMAL, true)
		rm.Mu.Unlock()
	}
	c.sendPacket(ErrAck(772, 0))
}

func (c *GameClient) handleClanList(r *pb.Reader) {
	var start int
	if r.Remaining() >= 2 {
		sc, _ := r.ReadC()
		start = int(sc)
		nLen, _ := r.ReadC()
		_, _ = r.ReadU(int(nLen) * 2)
		_, _ = r.ReadC()
		_, _ = r.ReadC()
	}
	clans := allClansDB(c.Ctx(), c.Mgr.DB.Pool)
	if start < 0 {
		start = 0
	}
	if start > len(clans) {
		start = len(clans)
	}
	end := start + 15
	if end > len(clans) {
		end = len(clans)
	}
	rows := clans[start:end]
	w := pb.NewWriter(64 + len(rows)*128).WriteH(1000).WriteD(0).WriteH(uint16(len(rows))).WriteH(uint16(len(clans))).WriteH(uint16(start))
	for _, cl := range rows {
		w.WriteD(uint32(cl.ID)).WriteC(uint8(len([]rune(cl.Name)) + 1))
		writeU16Z(w, cl.Name)
		w.WriteD(cl.Logo).WriteH(uint16(len([]rune(cl.Info)) + 1))
		writeU16Z(w, cl.Info)
		w.WriteC(0)
	}
	pkt := w.Bytes()
	c.sendPacket(pkt)
}

func (c *GameClient) handleClanDetail(r *pb.Reader) {
	p := c.Player
	if p == nil {
		return
	}
	id := p.ClanID
	echo := uint32(0)
	if r.Remaining() >= 4 {
		v, _ := r.ReadD()
		id = int(v)
	}
	if r.Remaining() >= 1 {
		ec, _ := r.ReadC()
		echo = uint32(ec)
	}
	p.FindClanID = id
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, id)
	if cl == nil {
		return
	}
	c.sendPacket(c.Mgr.clanDetailAck(c.Ctx(), echo, cl))
}

func (c *GameClient) handleClanSimpleInfo(r *pb.Reader) {
	id32, err := r.ReadD()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	p.FindClanID = int(id32)
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, int(id32))
	errCode := uint32(0)
	if cl == nil {
		errCode = 0x80000000
	}
	w := pb.NewWriter(128).WriteH(1002).WriteD(0).WriteH(0).WriteD(errCode)
	if cl != nil {
		n := shared.GetClanPlayers(c.Ctx(), c.Mgr.DB.Pool, cl.ID)
		nameRunes := []rune(cl.Name)
		if len(nameRunes) > 33 {
			nameRunes = nameRunes[:33]
		}
		name := string(nameRunes)
		w.WriteD(uint32(cl.Points)).WriteC(uint8(cl.NameColor)).WriteD(uint32(cl.Loses)).WriteD(uint32(cl.Wins)).WriteD(uint32(cl.Matches))
		w.WriteD(cl.Logo).WriteC(uint8(clanUnit(n))).WriteC(uint8(cl.MaxPlayers)).WriteC(uint8(n)).WriteC(uint8(len(nameRunes)))
		writeUTF16Raw(w, name)
		w.WriteI64(cl.OwnerID).WriteC(uint8(cl.Rank))
	}
	c.sendPacket(w.Bytes())
}

func (c *GameClient) handleClanMemberContext() {
	p := c.Player
	if p == nil {
		return
	}
	id := p.ClanID
	if id == 0 {
		id = p.FindClanID
	}
	if id == 0 {
		c.sendPacket(ErrAck(803, 0xffffffff))
		return
	}
	n := shared.GetClanPlayers(c.Ctx(), c.Mgr.DB.Pool, id)
	pages := (n + 13) / 14
	c.sendPacket(pb.NewWriter(16).WriteH(803).WriteD(0).WriteC(uint8(n)).WriteC(14).WriteC(uint8(pages)).WriteD(uint32(shared.NowNum64(c.Mgr.Cfg.Now(), "MMddHHmmss"))).Bytes())
}

func (c *GameClient) handleClanMemberList(r *pb.Reader) {
	page := 0
	if r.Remaining() >= 1 {
		pg, _ := r.ReadC()
		page = int(pg)
	}
	p := c.Player
	if p == nil {
		return
	}
	id := p.ClanID
	if id == 0 {
		id = p.FindClanID
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, id)
	if cl == nil {
		c.sendPacket(ErrAck(805, 0xffffffff))
		return
	}
	allRows, _ := shared.QueryMaps(c.Ctx(), c.Mgr.DB.Pool, `
		SELECT a.player_id, a.nickname, a.nick_color, a.rank, a.online, a.clan_access, a.clan_date, a.status,
		       COALESCE(s.clan_match_wins,0) AS w, COALESCE(s.clan_match_loses,0) AS l, COALESCE(e.namecard_id,0) AS nc
		FROM accounts a
		LEFT JOIN player_stat_clans s ON s.owner_id=a.player_id
		LEFT JOIN player_equipments e ON e.owner_id=a.player_id
		WHERE a.clan_id=$1`, cl.ID)
	start := page * 14
	if start < 0 || start >= len(allRows) {
		start = len(allRows)
	}
	end := start + 14
	if end > len(allRows) {
		end = len(allRows)
	}
	rows := allRows[start:end]
	w := pb.NewWriter(16 + len(rows)*114).WriteH(805).WriteD(0).WriteC(uint8(page)).WriteC(uint8(len(rows)))
	for _, x := range rows {
		pid := shared.AsInt64(x["player_id"])
		online := shared.AsBool(x["online"])
		st := shared.AsU32(x["status"])
		if live := c.Mgr.GetAccount(pid); live != nil && c.Mgr.isRealOnline(live) {
			online = true
			st = live.Status.Buffer()
		}
		w.WriteI64(pid)
		auth.CSWriteU(w, shared.AsStr(x["nickname"]), 66)
		w.WriteC(uint8(shared.AsInt(x["rank"])))
		w.WriteC(uint8(shared.AsInt(x["clan_access"])))
		w.WriteQ(clanStatusU64(st, online))
		w.WriteD(shared.AsU32(x["clan_date"]))
		w.WriteC(uint8(shared.AsInt(x["nick_color"])))
		w.WriteD(uint32(shared.AsInt(x["w"])))
		w.WriteD(uint32(shared.AsInt(x["l"])))
		w.WriteD(uint32(shared.AsInt(x["nc"])))
		w.WriteC(0).WriteD(10).WriteD(20).WriteD(30)
	}
	c.sendPacket(w.Bytes())
}

func (c *GameClient) handleClanCreate(r *pb.Reader) {
	_, _ = r.ReadD()
	name, _ := r.ReadU(34)
	info, _ := r.ReadU(510)
	logo := uint32(0)
	if r.Remaining() >= 4 {
		logo, _ = r.ReadD()
	}
	name = strings.TrimSpace(name)
	info = strings.TrimSpace(info)
	p := c.Player
	if p == nil {
		return
	}
	sendCreateAck := func(errCode uint32, cl *clanRow) {
		w := pb.NewWriter(1600).WriteH(807).WriteD(errCode)
		if errCode == 0 && cl != nil {
			w.WriteD(uint32(cl.ID))
			auth.CSWriteU(w, cl.Name, 34)
			w.WriteC(uint8(cl.Rank)).WriteC(1).WriteC(uint8(cl.MaxPlayers)).WriteD(uint32(cl.CreateDate)).WriteD(cl.Logo).Zeros(11).WriteI64(cl.OwnerID)
			w.WriteS(p.Nickname, 66)
			w.WriteC(uint8(p.NickColor)).WriteC(uint8(p.GetRank()))
			auth.CSWriteU(w, cl.Info, 510)
			auth.CSWriteU(w, "Temp", 42)
			w.WriteC(uint8(cl.RankLimit)).WriteC(uint8(cl.MinAge)).WriteC(uint8(cl.MaxAge)).WriteC(uint8(cl.Authority))
			auth.CSWriteU(w, "", 510)
			w.Zeros(44)
			var f64Buf [8]byte
			binary.LittleEndian.PutUint64(f64Buf[:], math.Float64bits(float64(cl.Points)))
			w.WriteB(f64Buf[:])
			binary.LittleEndian.PutUint64(f64Buf[:], math.Float64bits(60.0))
			w.WriteB(f64Buf[:])
			w.Zeros(16)
			binary.LittleEndian.PutUint64(f64Buf[:], math.Float64bits(float64(cl.Points)))
			w.WriteB(f64Buf[:])
			binary.LittleEndian.PutUint64(f64Buf[:], math.Float64bits(60.0))
			w.WriteB(f64Buf[:])
			w.Zeros(80).Zeros(66).WriteD(uint32(p.Gold))
		}
		c.sendPacket(w.Bytes())
	}

	if c.Mgr.DB == nil || c.Mgr.DB.Pool == nil {
		sendCreateAck(0x80001048, nil)
		return
	}
	invRow, _ := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT COUNT(*) AS n FROM system_clan_invites WHERE player_id=$1`, strconv.FormatInt(p.PlayerID, 10))
	if p.ClanID > 0 || shared.AsInt(invRow["n"]) > 0 {
		sendCreateAck(0x8000105c, nil)
		return
	}
	if p.Gold < c.Mgr.Cfg.MinCreateGold || p.GetRank() < c.Mgr.Cfg.MinCreateRank {
		sendCreateAck(0x8000104a, nil)
		return
	}
	dupName, _ := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT COUNT(*) AS n FROM system_clan WHERE name=$1`, name)
	if name == "" || shared.AsInt(dupName["n"]) > 0 {
		sendCreateAck(0x8000105a, nil)
		return
	}
	if logo == 0 || logo == 0xffffffff {
		for tryIdx := 0; tryIdx < 64; tryIdx++ {
			bc := uint32(1 + rand.Intn(10))
			bi := uint32(1 + rand.Intn(27))
			si := uint32(1 + rand.Intn(81))
			sc := uint32(1 + rand.Intn(10))
			cand := (bc << 24) | (bi << 16) | (si << 8) | sc
			dupRow, _ := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT COUNT(*) AS n FROM system_clan WHERE logo=$1`, int64(cand))
			if shared.AsInt(dupRow["n"]) == 0 {
				logo = cand
				break
			}
		}
	}
	dupLogo, _ := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT COUNT(*) AS n FROM system_clan WHERE logo=$1`, int64(logo))
	if logo == 0 || logo == 0xffffffff || shared.AsInt(dupLogo["n"]) > 0 {
		sendCreateAck(0x80000000, nil)
		return
	}
	maxClans := c.Mgr.Cfg.MaxActiveClans
	if maxClans > 0 && len(allClansDB(c.Ctx(), c.Mgr.DB.Pool)) > maxClans {
		sendCreateAck(0x80001055, nil)
		return
	}
	p.Mu.Lock()
	paid := shared.AddMoney(c.Ctx(), c.Mgr.DB.Pool, p, -c.Mgr.Cfg.MinCreateGold, 0, p.Tags)
	p.Mu.Unlock()
	if !paid {
		sendCreateAck(0x8000104a, nil)
		return
	}
	todayNum := int(shared.NowNum64(c.Mgr.Cfg.Now(), "yyyyMMdd"))
	var id int
	err := c.Mgr.DB.Pool.QueryRow(c.Ctx(),
		`INSERT INTO system_clan (name, owner_id, create_date, info, best_exp, best_participants, best_wins, best_kills, best_headshots, logo)
		 VALUES ($1, $2, $3, $4, '0-0', '0-0', '0-0', '0-0', '0-0', $5) RETURNING id`,
		name, strconv.FormatInt(p.PlayerID, 10), todayNum, info, int64(logo)).Scan(&id)
	if err != nil {
		p.Mu.Lock()
		shared.AddMoney(c.Ctx(), c.Mgr.DB.Pool, p, c.Mgr.Cfg.MinCreateGold, 0, p.Tags)
		p.Mu.Unlock()
		sendCreateAck(0x80001048, nil)
		return
	}
	if !shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "accounts", "player_id", p.PlayerID,
		[]string{"clan_access", "clan_date", "clan_id"}, []any{1, todayNum, id}) {
		sendCreateAck(0x80001048, nil)
		return
	}
	if id <= 0 {
		sendCreateAck(0x8000104b, nil)
		return
	}
	p.Mu.Lock()
	p.ClanID = id
	p.ClanAccess = 1
	p.ClanDate = uint32(todayNum)
	p.Clan = shared.GetClanDB(c.Ctx(), c.Mgr.DB.Pool, id)
	p.Mu.Unlock()
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, id)
	sendCreateAck(0, cl)
}

func (c *GameClient) handleClanJoinRequest(r *pb.Reader) {
	cid32, err := r.ReadD()
	if err != nil {
		return
	}
	tLen, _ := r.ReadC()
	text, _ := r.ReadU(int(tLen) * 2)
	p := c.Player
	if p == nil {
		return
	}
	clanID := int(cid32)
	ack := func(e uint32) {
		w := pb.NewWriter(12).WriteH(813).WriteD(e)
		if int32(e) >= 0 {
			w.WriteD(uint32(clanID))
		}
		c.sendPacket(w.Bytes())
	}
	if p.ClanID > 0 || p.Nickname == "" {
		ack(0x8000105c)
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, clanID)
	if cl == nil {
		ack(0x80000000)
		return
	}
	if cl.RankLimit > p.GetRank() {
		ack(0x8000107b)
		return
	}
	cntRow, _ := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT COUNT(*) AS n FROM system_clan_invites WHERE clan_id=$1`, clanID)
	if shared.AsInt(cntRow["n"]) >= 100 {
		ack(0x80001057)
		return
	}
	_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(), `DELETE FROM system_clan_invites WHERE player_id=$1`, strconv.FormatInt(p.PlayerID, 10))
	_, execErr := c.Mgr.DB.Pool.Exec(c.Ctx(),
		`INSERT INTO system_clan_invites(clan_id, player_id, invite_date, text) VALUES($1, $2, $3, $4)`,
		clanID, strconv.FormatInt(p.PlayerID, 10), int(shared.NowNum64(c.Mgr.Cfg.Now(), "yyyyMMdd")), text)
	if execErr != nil {
		ack(0x80001068)
		return
	}
	ack(0)
}

func (c *GameClient) handleClanCancelRequest() {
	p := c.Player
	if p == nil {
		return
	}
	if c.Mgr.DB == nil || c.Mgr.DB.Pool == nil {
		c.sendPacket(ErrAck(815, 0x80000000))
		return
	}
	_, err := c.Mgr.DB.Pool.Exec(c.Ctx(), `DELETE FROM system_clan_invites WHERE player_id=$1`, strconv.FormatInt(p.PlayerID, 10))
	if err != nil {
		c.sendPacket(ErrAck(815, 0x80000000))
		return
	}
	c.sendPacket(ErrAck(815, 0))
}

func (c *GameClient) handleClanSecession() {
	p := c.Player
	if p == nil {
		return
	}
	if p.ClanID <= 0 {
		c.sendPacket(ErrAck(829, 0x8000105b))
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
	if cl == nil || cl.OwnerID == p.PlayerID {
		c.sendPacket(ErrAck(829, 0x8000105e))
		return
	}
	ok := shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "accounts", "player_id", p.PlayerID, []string{"clan_id", "clan_access"}, []any{0, 0})
	if !ok {
		c.sendPacket(ErrAck(829, 0x8000106b))
		return
	}
	_ = shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "player_stat_clans", "owner_id", p.PlayerID, []string{"clan_matches", "clan_match_wins"}, []any{0, 0})
	leavePkt := pb.NewWriter(12).WriteH(849).WriteI64(p.PlayerID).Bytes()
	for _, a := range c.Mgr.ClanOnlineMembers(p.ClanID) {
		if a.PlayerID != p.PlayerID {
			c.Mgr.SendAccount(a, leavePkt)
		}
	}
	if owner := c.Mgr.clanAccountLookup(c.Ctx(), cl.OwnerID); owner != nil && c.Mgr.clanMessageCount(c.Ctx(), owner.PlayerID) < 100 {
		c.Mgr.sendClanNote(c.Ctx(), owner, cl, p.PlayerID, clanNoteSecession, noteTypeClan, p.Nickname)
	}
	p.Mu.Lock()
	p.ClanID = 0
	p.ClanAccess = 0
	p.Clan = shared.DefaultClanModel()
	p.Mu.Unlock()
	c.ReleaseClanMatchPlayer(p)
	c.sendPacket(ErrAck(829, 0))
}

func (c *GameClient) handleClanChat(r *pb.Reader) {
	tVal, err := r.ReadH()
	if err != nil {
		return
	}
	nLen, _ := r.ReadH()
	text, _ := r.ReadU(int(nLen) * 2)
	p := c.Player
	if p == nil || tVal != 5 || text == "" || len([]rune(text)) > 60 || p.ClanID <= 0 {
		return
	}
	if p.DurationSince("chatting", c.Mgr.Cfg.Now()) < 1 {
		return
	}
	if st := BanState(c.Ctx(), c.Mgr, p); st == "ban" {
		c.sendPacket(auth.AnnounceAck("Your account is banned."))
		return
	} else if st == "mute" {
		c.sendPacket(auth.AnnounceAck("You are muted and cannot use clan chat."))
		return
	}
	pkt := ClanChatAck(p.Nickname, p.UseChatGM(p.HideGMColor), p.NickColor, text)
	c.Mgr.SendToClan(p.ClanID, pkt)
	p.Mu.Lock()
	p.Touch("chatting", c.Mgr.Cfg.Now())
	p.Mu.Unlock()
}

// ---- extended clan operations (clanHandlers.ts ports) ----

func (c *GameClient) releaseClanMembers(clanID int) {
	if c.Mgr.DB == nil || c.Mgr.DB.Pool == nil {
		return
	}
	_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(), `DELETE FROM system_clan_invites WHERE clan_id=$1`, clanID)
	rows, _ := shared.QueryMaps(c.Ctx(), c.Mgr.DB.Pool, `SELECT player_id FROM accounts WHERE clan_id=$1`, clanID)
	if len(rows) == 0 {
		return
	}
	_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(), `UPDATE accounts SET clan_id=0, clan_access=0 WHERE clan_id=$1`, clanID)
	deportAck := pb.NewWriter(4).WriteH(832).Bytes()
	for _, r := range rows {
		pid := shared.AsInt64(r["player_id"])
		shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "player_stat_clans", "owner_id", pid, []string{"clan_matches", "clan_match_wins"}, []any{0, 0})
		if a := c.Mgr.GetAccount(pid); a != nil && !a.IsBotSim {
			c.ReleaseClanMatchPlayer(a)
			a.Mu.Lock()
			a.ClanID = 0
			a.ClanAccess = 0
			a.Clan = shared.DefaultClanModel()
			a.Mu.Unlock()
			if c.Mgr.isRealOnline(a) {
				c.Mgr.SendAccount(a, deportAck)
			}
		}
	}
}

func (c *GameClient) handleCloseClan() {
	p := c.Player
	if p == nil {
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
	errCode := uint32(0x8000106a)
	if cl != nil && cl.OwnerID == p.PlayerID && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		if _, err := c.Mgr.DB.Pool.Exec(c.Ctx(), `DELETE FROM system_clan WHERE id=$1`, cl.ID); err == nil {
			if shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "accounts", "player_id", p.PlayerID, []string{"clan_id", "clan_access"}, []any{0, 0}) &&
				shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "player_stat_clans", "owner_id", p.PlayerID, []string{"clan_matches", "clan_match_wins"}, []any{0, 0}) {
				p.Mu.Lock()
				p.ClanID = 0
				p.ClanAccess = 0
				p.Clan = shared.DefaultClanModel()
				p.Mu.Unlock()
				c.ReleaseClanMatchPlayer(p)
				c.releaseClanMembers(cl.ID)
				errCode = 0
			}
		}
	}
	c.sendPacket(ErrAck(809, errCode))
}

func (c *GameClient) handleCheckJoinAuthority(r *pb.Reader) {
	id, err := r.ReadD()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, int(id))
	if cl == nil {
		c.sendPacket(ErrAck(811, 0x80000000))
		return
	}
	if cl.RankLimit > p.GetRank() {
		c.sendPacket(ErrAck(811, 0x8000107b))
		return
	}
	c.sendPacket(ErrAck(811, 0))
}

func (c *GameClient) handleCreateClanCondition() {
	c.sendPacket(pb.NewWriter(8).WriteH(917).WriteC(uint8(c.Mgr.Cfg.MinCreateRank)).WriteD(uint32(c.Mgr.Cfg.MinCreateGold)).Bytes())
}

func (c *GameClient) handleRequestContext() {
	p := c.Player
	if p == nil {
		return
	}
	if p.ClanID <= 0 || c.Mgr.DB == nil || c.Mgr.DB.Pool == nil {
		c.sendPacket(ErrAck(817, 0xffffffff))
		return
	}
	row, _ := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT COUNT(*) AS n FROM system_clan_invites WHERE clan_id=$1`, p.ClanID)
	n := shared.AsInt(row["n"])
	pages := (n + 12) / 13
	c.sendPacket(pb.NewWriter(16).WriteH(817).WriteD(0).WriteC(uint8(n)).WriteC(13).WriteC(uint8(pages)).WriteD(uint32(shared.NowNum64(c.Mgr.Cfg.Now(), "MMddHHmmss"))).Bytes())
}

func (c *GameClient) handleRequestList(r *pb.Reader) {
	pg, _ := r.ReadC()
	page := int(pg)
	p := c.Player
	if p == nil {
		return
	}
	if p.ClanID == 0 || c.Mgr.DB == nil || c.Mgr.DB.Pool == nil {
		c.sendPacket(ErrAck(819, 0xffffffff))
		return
	}
	list, _ := shared.QueryMaps(c.Ctx(), c.Mgr.DB.Pool, `SELECT * FROM system_clan_invites WHERE clan_id=$1`, p.ClanID)
	body := pb.NewWriter(2048)
	stride := 13
	if page != 0 {
		stride = 14
	}
	n := 0
	for i := page * stride; i < len(list); i++ {
		inv := list[i]
		pid := shared.AsInt64(inv["player_id"])
		date := shared.AsU32(inv["invite_date"])
		body.WriteI64(pid)
		if a := c.Mgr.clanAccountLookup(c.Ctx(), pid); a != nil {
			auth.CSWriteU(body, a.Nickname, 66)
			body.WriteC(uint8(a.GetRank())).WriteC(uint8(a.NickColor)).WriteD(date)
			if a.Statistic != nil && a.Statistic.Basic != nil {
				b := a.Statistic.Basic
				body.WriteD(uint32(b["killsCount"])).WriteD(uint32(b["deathsCount"])).WriteD(uint32(b["matches"])).WriteD(uint32(b["matchWins"])).WriteD(uint32(b["matchLoses"]))
			} else {
				body.Zeros(20)
			}
			writeU16Z(body, shared.AsStr(inv["text"]))
		}
		body.WriteD(date)
		n++
		if n == 13 {
			break
		}
	}
	c.sendPacket(pb.NewWriter(2100).WriteH(819).WriteD(0).WriteC(uint8(page)).WriteC(uint8(n)).WriteB(body.Bytes()).Bytes())
}

func (c *GameClient) handleRequestInfo(r *pb.Reader) {
	pid, err := r.ReadQ()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil || c.Mgr.DB == nil || c.Mgr.DB.Pool == nil {
		return
	}
	row, _ := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT text FROM system_clan_invites WHERE clan_id=$1 AND player_id=$2`, p.ClanID, strconv.FormatInt(pid, 10))
	a := c.Mgr.clanAccountLookup(c.Ctx(), pid)
	if a == nil || row == nil {
		c.sendPacket(ErrAck(821, 0x80000000))
		return
	}
	w := pb.NewWriter(256).WriteH(821).WriteD(0).WriteI64(a.PlayerID)
	auth.CSWriteU(w, a.Nickname, 66)
	w.WriteC(uint8(a.GetRank()))
	if a.Statistic != nil && a.Statistic.Basic != nil {
		b := a.Statistic.Basic
		w.WriteD(uint32(b["killsCount"])).WriteD(uint32(b["deathsCount"])).WriteD(uint32(b["matches"])).WriteD(uint32(b["matchWins"])).WriteD(uint32(b["matchLoses"]))
	} else {
		w.Zeros(20)
	}
	writeU16Z(w, shared.AsStr(row["text"]))
	c.sendPacket(w.Bytes())
}

func readClanIDList(r *pb.Reader) []int64 {
	n, err := r.ReadC()
	if err != nil {
		return nil
	}
	ids := make([]int64, 0, int(n))
	for i := 0; i < int(n) && r.Remaining() >= 8; i++ {
		id, _ := r.ReadQ()
		ids = append(ids, id)
	}
	return ids
}

func (c *GameClient) handleAcceptRequest(r *pb.Reader) {
	ids := readClanIDList(r)
	p := c.Player
	if p == nil {
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
	var res uint32
	if cl != nil && isClanStaff(p, cl) && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		count := shared.GetClanPlayers(c.Ctx(), c.Mgr.DB.Pool, cl.ID)
		if count >= cl.MaxPlayers {
			return
		}
		todayNum := uint32(shared.NowNum64(c.Mgr.Cfg.Now(), "yyyyMMdd"))
		for _, id := range ids {
			a := c.Mgr.clanAccountLookup(c.Ctx(), id)
			inv, _ := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT 1 FROM system_clan_invites WHERE clan_id=$1 AND player_id=$2`, cl.ID, strconv.FormatInt(id, 10))
			if a == nil || count >= cl.MaxPlayers || a.ClanID != 0 || inv == nil {
				continue
			}
			online := c.Mgr.isRealOnline(a)
			change := pb.NewWriter(20).WriteH(851).WriteI64(a.PlayerID).WriteQ(clanStatusU64(a.Status.Buffer(), online)).Bytes()
			for _, m := range c.Mgr.ClanOnlineMembers(cl.ID) {
				c.Mgr.SendAccount(m, change)
			}
			a.Mu.Lock()
			a.ClanID = p.ClanID
			a.ClanDate = todayNum
			a.ClanAccess = 3
			a.Mu.Unlock()
			shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "accounts", "player_id", a.PlayerID,
				[]string{"clan_access", "clan_id", "clan_date"}, []any{3, p.ClanID, int(todayNum)})
			_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(), `DELETE FROM system_clan_invites WHERE player_id=$1`, strconv.FormatInt(a.PlayerID, 10))
			if online {
				a.Mu.Lock()
				a.Clan = shared.GetClanDB(c.Ctx(), c.Mgr.DB.Pool, a.ClanID)
				a.Mu.Unlock()
				c.Mgr.SendAccount(a, ClanMemberInfoAckBytes(c.Ctx(), c.Mgr.DB.Pool, a))
				if rm := roomOf(a); rm != nil {
					rm.Mu.Lock()
					rm.SendAboutSlot(a.SlotID, SlotOneInfoAck(a, rm), rm.GetAllPlayers(-1, -1))
					rm.Mu.Unlock()
				}
				owner := c.Mgr.clanAccountLookup(c.Ctx(), cl.OwnerID)
				c.Mgr.SendAccount(a, c.Mgr.clanAcceptResultAck(c.Ctx(), cl, owner, count+1))
			}
			if c.Mgr.clanMessageCount(c.Ctx(), a.PlayerID) < 100 {
				c.Mgr.sendClanNote(c.Ctx(), a, cl, p.PlayerID, clanNoteInviteAccept, noteTypeClan, "")
			}
			res++
			count++
		}
	} else {
		res = 0xffffffff
	}
	c.sendPacket(ErrAck(823, res))
}

func (c *GameClient) handleDenialRequest(r *pb.Reader) {
	ids := readClanIDList(r)
	p := c.Player
	if p == nil {
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
	var n uint32
	if cl != nil && isClanStaff(p, cl) && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		for _, id := range ids {
			if _, err := c.Mgr.DB.Pool.Exec(c.Ctx(), `DELETE FROM system_clan_invites WHERE clan_id=$1 AND player_id=$2`, cl.ID, strconv.FormatInt(id, 10)); err != nil {
				continue
			}
			if c.Mgr.clanMessageCount(c.Ctx(), id) < 100 {
				if a := c.Mgr.clanAccountLookup(c.Ctx(), id); a != nil {
					c.Mgr.sendClanNote(c.Ctx(), a, cl, p.PlayerID, clanNoteInviteDeny, noteTypeClan, "")
				}
			}
			n++
		}
	}
	c.sendPacket(ErrAck(826, n))
}

func (c *GameClient) handleDeportation(r *pb.Reader) {
	ids := readClanIDList(r)
	p := c.Player
	if p == nil {
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
	if cl == nil || !isClanStaff(p, cl) {
		return
	}
	var res uint32
	for _, id := range ids {
		a := c.Mgr.clanAccountLookup(c.Ctx(), id)
		if a != nil && a.ClanID == cl.ID && a.PlayerID != cl.OwnerID && a.PlayerID != p.PlayerID &&
			(p.PlayerID == cl.OwnerID || a.ClanAccess > 2) &&
			shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "accounts", "player_id", a.PlayerID, []string{"clan_id", "clan_access"}, []any{0, 0}) {
			_ = shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "player_stat_clans", "owner_id", a.PlayerID, []string{"clan_matches", "clan_match_wins"}, []any{0, 0})
			del := pb.NewWriter(12).WriteH(849).WriteI64(a.PlayerID).Bytes()
			for _, m := range c.Mgr.ClanOnlineMembers(cl.ID) {
				if m.PlayerID != a.PlayerID {
					c.Mgr.SendAccount(m, del)
				}
			}
			c.ReleaseClanMatchPlayer(a)
			a.Mu.Lock()
			a.ClanID = 0
			a.ClanAccess = 0
			a.Clan = shared.DefaultClanModel()
			a.Mu.Unlock()
			if c.Mgr.clanMessageCount(c.Ctx(), a.PlayerID) < 100 {
				c.Mgr.sendClanNote(c.Ctx(), a, cl, p.PlayerID, clanNoteDeportation, noteTypeClan, "")
			}
			if c.Mgr.isRealOnline(a) {
				c.Mgr.SendAccount(a, pb.NewWriter(4).WriteH(832).Bytes())
			}
			res++
			continue
		}
		res = 0x80001059
		break
	}
	c.sendPacket(ErrAck(831, res))
}

func (c *GameClient) handleCommissionMaster(r *pb.Reader) {
	target, err := r.ReadQ()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil || p.ClanAccess != 1 {
		return
	}
	a := c.Mgr.clanAccountLookup(c.Ctx(), target)
	var errCode uint32
	if a != nil && a.ClanID == p.ClanID && a.PlayerID != p.PlayerID {
		cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
		if cl != nil && cl.OwnerID == p.PlayerID && (a.ClanAccess == 2 || a.ClanAccess == 3) &&
			shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "system_clan", "owner_id", target, "id", cl.ID) &&
			shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "accounts", "clan_access", 1, "player_id", target) &&
			shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "accounts", "clan_access", 2, "player_id", p.PlayerID) {
			a.Mu.Lock()
			a.ClanAccess = 1
			a.Clan.OwnerID = target
			a.Mu.Unlock()
			p.Mu.Lock()
			p.ClanAccess = 2
			p.Clan.OwnerID = target
			p.Mu.Unlock()
			if c.Mgr.clanMessageCount(c.Ctx(), a.PlayerID) < 100 {
				c.Mgr.sendClanNote(c.Ctx(), a, cl, p.PlayerID, clanNoteMaster, noteTypeClan, "")
			}
			if c.Mgr.isRealOnline(a) {
				c.Mgr.SendAccount(a, pb.NewWriter(4).WriteH(835).Bytes())
			}
		} else {
			errCode = 0x80001000
		}
	} else {
		errCode = 0x80000000
	}
	c.sendPacket(ErrAck(834, errCode))
}

func (c *GameClient) handleCommissionRole(r *pb.Reader, from, to int, opAck, resultOp uint16, noteID int, needOwner bool) {
	ids := readClanIDList(r)
	p := c.Player
	if p == nil {
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
	if cl == nil {
		return
	}
	if needOwner {
		if p.ClanAccess != 1 && cl.OwnerID != p.PlayerID {
			return
		}
	} else if !isClanStaff(p, cl) {
		return
	}
	var n uint32
	for _, id := range ids {
		a := c.Mgr.clanAccountLookup(c.Ctx(), id)
		if a == nil || a.ClanID != cl.ID || a.ClanAccess != from {
			continue
		}
		if !shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "accounts", "clan_access", to, "player_id", a.PlayerID) {
			continue
		}
		a.ClanAccess = to
		if c.Mgr.clanMessageCount(c.Ctx(), a.PlayerID) < 100 {
			c.Mgr.sendClanNote(c.Ctx(), a, cl, p.PlayerID, noteID, noteTypeClan, "")
		}
		if c.Mgr.isRealOnline(a) {
			c.Mgr.SendAccount(a, pb.NewWriter(4).WriteH(resultOp).Bytes())
		}
		n++
	}
	c.sendPacket(ErrAck(opAck, n))
}

func (c *GameClient) handleCheckMark(r *pb.Reader) {
	logo, err := r.ReadD()
	if err != nil {
		return
	}
	p := c.Player
	own := uint32(0xffffffff)
	if p != nil {
		if cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID); cl != nil {
			own = cl.Logo
		}
	}
	exists := false
	if c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		row, _ := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT COUNT(*) AS n FROM system_clan WHERE logo=$1`, int64(logo))
		exists = shared.AsInt(row["n"]) > 0
	}
	var errCode uint32
	if p == nil || own == logo || exists {
		errCode = 0x80000000
	}
	c.sendPacket(ErrAck(857, errCode))
}

func (c *GameClient) handleReplaceClanText(r *pb.Reader, col string, ackOp uint16, dbErr uint32) {
	nLen, _ := r.ReadC()
	text, _ := r.ReadU(int(nLen) * 2)
	p := c.Player
	if p == nil {
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
	var errCode uint32
	if cl != nil && isClanStaff(p, cl) {
		cur := cl.News
		if col == "info" {
			cur = cl.Info
		}
		if cur == text {
			errCode = 0
		} else if !shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "system_clan", col, text, "id", cl.ID) {
			errCode = dbErr
		}
	} else {
		errCode = 0x8000105b
	}
	c.sendPacket(ErrAck(ackOp, errCode))
}

func (c *GameClient) handleReplaceManagement(r *pb.Reader) {
	authority, _ := r.ReadC()
	rankLimit, _ := r.ReadC()
	maxAge, _ := r.ReadC()
	minAge, _ := r.ReadC()
	joinPerm, _ := r.ReadC()
	p := c.Player
	if p == nil {
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
	var errCode uint32
	if cl != nil && cl.OwnerID == p.PlayerID && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(),
			`UPDATE system_clan SET authority=$1, rank_limit=$2, min_age_limit=$3, max_age_limit=$4, join_permission=$5 WHERE id=$6`,
			int(authority), int(rankLimit), int(minAge), int(maxAge), int(joinPerm), cl.ID)
	} else {
		errCode = 0x80000000
	}
	c.sendPacket(ErrAck(869, errCode))
}

func (c *GameClient) handleRoomInvited(r *pb.Reader) {
	sid64, err := r.ReadQ()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	rm := roomOf(p)
	if rm == nil {
		return
	}
	rm.Mu.Lock()
	leader := rm.GetLeader()
	rmID := rm.RoomID
	pwd := rm.Password
	rm.Mu.Unlock()
	if leader == nil || leader.PlayerID != p.PlayerID {
		return
	}
	target := c.Mgr.FindRealBySessionID(uint32(sid64))
	if target == nil || target.PlayerID == p.PlayerID || target.ServerID != p.ServerID || target.ChannelID != p.ChannelID || roomOf(target) != nil {
		return
	}
	w := pb.NewWriter(96).WriteH(3077)
	auth.CSWriteU(w, p.Nickname, 66)
	w.WriteD(uint32(rmID)).WriteI64(p.PlayerID)
	w.WriteS(pwd, 4)
	c.Mgr.SendAccount(target, w.Bytes())
}

func (c *GameClient) handlePageChat(r *pb.Reader) {
	tVal, err := r.ReadH()
	if err != nil {
		return
	}
	nLen, _ := r.ReadH()
	text, _ := r.ReadU(int(nLen) * 2)
	p := c.Player
	if p == nil || tVal != 8 || p.ClanID <= 0 {
		return
	}
	if p.DurationSince("chatting", c.Mgr.Cfg.Now()) < 1 {
		return
	}
	if st := BanState(c.Ctx(), c.Mgr, p); st == "ban" {
		c.sendPacket(auth.AnnounceAck("Your account is banned."))
		return
	} else if st == "mute" {
		c.sendPacket(auth.AnnounceAck("You are muted and cannot use clan page chat."))
		return
	}
	w := pb.NewWriter(64 + len(text)*2).WriteH(887).WriteC(0).WriteC(uint8(len([]rune(p.Nickname)) + 1))
	writeU16Z(w, p.Nickname)
	if p.UseChatGM(p.HideGMColor) {
		w.WriteC(1)
	} else {
		w.WriteC(0)
	}
	w.WriteC(uint8(p.NickColor))
	w.WriteC(uint8(len([]rune(text)) + 1))
	writeU16Z(w, text)
	c.Mgr.SendToClan(p.ClanID, w.Bytes())
	p.Mu.Lock()
	p.Touch("chatting", c.Mgr.Cfg.Now())
	p.Mu.Unlock()
}

func (c *GameClient) handleClanInvite() {
	p := c.Player
	if p == nil || p.ClanID == 0 || p.FindPlayer == "" || p.DurationSince("clanInvite", c.Mgr.Cfg.Now()) < 1 {
		return
	}
	_, target, ok := c.Mgr.findRealAccountByNick(c.Ctx(), p.FindPlayer)
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
	var errCode uint32
	if !ok || target == nil || cl == nil || !isClanStaff(p, cl) {
		errCode = 0x80000000
	} else if target.ClanID == 0 {
		if c.Mgr.clanMessageCount(c.Ctx(), target.PlayerID) >= 100 {
			errCode = 0x80000000
		} else {
			c.Mgr.CreateNote(c.Ctx(), target, NoteEntry{
				SenderID:   p.PlayerID,
				SenderName: cl.Name,
				Type:       noteTypeClanAsk,
				Text:       "",
				ClanID:     p.ClanID,
				ClanNote:   clanNoteInvite,
				Days:       15,
			})
		}
	} else {
		errCode = 0x80000000
	}
	c.sendPacket(ErrAck(889, errCode))
	p.Mu.Lock()
	p.Touch("clanInvite", c.Mgr.Cfg.Now())
	p.Mu.Unlock()
}

func (c *GameClient) handleClanInviteAccept(r *pb.Reader) {
	cid32, err := r.ReadD()
	if err != nil {
		return
	}
	accept, _ := r.ReadC()
	p := c.Player
	if p == nil || p.Nickname == "" {
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, int(cid32))
	if cl == nil {
		c.sendPacket(ErrAck(891, 0x8000105b))
		return
	}
	if p.ClanID > 0 {
		c.sendPacket(ErrAck(891, 0x80001058))
		return
	}
	count := shared.GetClanPlayers(c.Ctx(), c.Mgr.DB.Pool, cl.ID)
	if count >= cl.MaxPlayers {
		c.sendPacket(ErrAck(891, 0x80001056))
		return
	}
	if accept != 0 && accept != 1 {
		return
	}
	var errCode uint32
	owner := c.Mgr.clanAccountLookup(c.Ctx(), cl.OwnerID)
	if owner != nil {
		if c.Mgr.clanMessageCount(c.Ctx(), cl.OwnerID) < 100 {
			nid := clanNoteJoinDeny
			if accept == 1 {
				nid = clanNoteJoinAccept
			}
			c.Mgr.sendClanNote(c.Ctx(), owner, cl, p.PlayerID, nid, noteTypeClan, p.Nickname)
		}
		if accept == 1 {
			todayNum := uint32(shared.NowNum64(c.Mgr.Cfg.Now(), "yyyyMMdd"))
			if shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "accounts", "player_id", p.PlayerID,
				[]string{"clan_id", "clan_access", "clan_date"}, []any{cl.ID, 3, int(todayNum)}) {
				ins := c.Mgr.clanMemberInsertAck(c.Ctx(), p)
				for _, m := range c.Mgr.ClanOnlineMembers(cl.ID) {
					c.Mgr.SendAccount(m, ins)
				}
				p.Mu.Lock()
				p.ClanID = cl.ID
				p.ClanDate = todayNum
				p.ClanAccess = 3
				p.Clan = shared.GetClanDB(c.Ctx(), c.Mgr.DB.Pool, cl.ID)
				p.Mu.Unlock()
				c.sendPacket(ClanMemberInfoAckBytes(c.Ctx(), c.Mgr.DB.Pool, p))
				if rm := roomOf(p); rm != nil {
					rm.Mu.Lock()
					rm.SendAboutSlot(p.SlotID, SlotOneInfoAck(p, rm), rm.GetAllPlayers(-1, -1))
					rm.Mu.Unlock()
				}
				c.sendPacket(c.Mgr.clanAcceptResultAck(c.Ctx(), cl, owner, count+1))
			} else {
				errCode = 0x80000000
			}
		}
	} else {
		errCode = 0x80000000
	}
	c.sendPacket(ErrAck(1922, errCode))
}

func (c *GameClient) handleClanNote(r *pb.Reader) {
	target, _ := r.ReadC()
	nLen, _ := r.ReadC()
	text, _ := r.ReadU(int(nLen) * 2)
	p := c.Player
	if len([]rune(text)) > 120 || p == nil {
		return
	}
	cl := clanByID(c.Ctx(), c.Mgr.DB.Pool, p.ClanID)
	var n uint32
	if cl != nil && cl.OwnerID == p.PlayerID && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		rows, _ := shared.QueryMaps(c.Ctx(), c.Mgr.DB.Pool,
			`SELECT player_id, clan_access FROM accounts WHERE clan_id=$1 AND player_id<>$2`, cl.ID, p.PlayerID)
		for _, x := range rows {
			accLevel := shared.AsInt(x["clan_access"])
			pid := shared.AsInt64(x["player_id"])
			if (target == 0 || (accLevel == 2 && target == 1) || (accLevel == 3 && target == 2)) && c.Mgr.clanMessageCount(c.Ctx(), pid) < 100 {
				n++
				if a := c.Mgr.clanAccountLookup(c.Ctx(), pid); a != nil {
					c.Mgr.sendClanNote(c.Ctx(), a, cl, p.PlayerID, 0, noteTypeClan, text)
				}
			}
		}
	}
	c.sendPacket(ErrAck(893, n))
	if n > 0 {
		c.sendPacket(ErrAck(1922, 0))
	}
	_ = fmt.Sprint
	_ = time.Now
}
