package game

import (
	"context"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"

	"pb-go/internal/auth"
	"pb-go/internal/config"
	"pb-go/internal/db"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

// ---- Profile static data loaded from DB & Config/Filters/Nicks.txt ----

type titleAwardEntry struct {
	TitleID int
	Item    *shared.ItemsModel
}

type redeemTicket struct {
	Token        string
	Type         string
	TicketCount  int
	PlayerRation int
	Gold         int
	Cash         int
	Tags         int
	Rewards      []int
}

type profileStaticData struct {
	mu          sync.RWMutex
	loaded      bool
	titles      map[int]titleDef
	titleAwards []titleAwardEntry
	tickets     []redeemTicket
	nickFilters []string
	minNick     int
	maxNick     int
}

var profileStore = &profileStaticData{
	minNick: 4,
	maxNick: 16,
}

func (m *Manager) LoadProfileData(ctx context.Context) {
	pool := m.dbPool()
	titles := make(map[int]titleDef)
	var awards []titleAwardEntry
	var tickets []redeemTicket

	if pool != nil {
		if rows, err := shared.QueryMaps(ctx, pool, `SELECT * FROM system_titles`); err == nil {
			for _, x := range rows {
				id := shared.AsInt(x["id"])
				if id <= 0 {
					continue
				}
				titles[id] = titleDef{
					ID:      id,
					ClassID: shared.AsInt(x["class_id"]),
					Ribbon:  shared.AsInt(x["ribbon"]),
					Ensign:  shared.AsInt(x["ensign"]),
					Medal:   shared.AsInt(x["medal"]),
					Master:  shared.AsInt(x["master_medal"]),
					Rank:    shared.AsInt(x["rank"]),
					Slot:    shared.AsInt(x["slot"]),
					Req1:    shared.AsInt(x["req_title_1"]),
					Req2:    shared.AsInt(x["req_title_2"]),
				}
			}
		}
		if rows, err := shared.QueryMaps(ctx, pool, `SELECT title_id, item_id, item_count, equip_type, item_name FROM system_title_awards ORDER BY title_id ASC, ordinal ASC`); err == nil {
			for _, x := range rows {
				awards = append(awards, titleAwardEntry{
					TitleID: shared.AsInt(x["title_id"]),
					Item:    shared.NewItemsModel(shared.AsInt(x["item_id"]), shared.AsStr(x["item_name"]), shared.AsInt(x["equip_type"]), shared.AsU32(x["item_count"])),
				})
			}
		}
		if rows, err := shared.QueryMaps(ctx, pool, `SELECT token, type, ticket_count, player_ration, gold_reward, cash_reward, tags_reward FROM system_redeem_codes ORDER BY token ASC`); err == nil {
			for _, x := range rows {
				pr := shared.AsInt(x["player_ration"])
				if pr <= 0 {
					pr = 1
				}
				tickets = append(tickets, redeemTicket{
					Token:        shared.AsStr(x["token"]),
					Type:         shared.AsStr(x["type"]),
					TicketCount:  shared.AsInt(x["ticket_count"]),
					PlayerRation: pr,
					Gold:         shared.AsInt(x["gold_reward"]),
					Cash:         shared.AsInt(x["cash_reward"]),
					Tags:         shared.AsInt(x["tags_reward"]),
				})
			}
			if rwRows, err := shared.QueryMaps(ctx, pool, `SELECT token, type, good_id FROM system_redeem_code_rewards ORDER BY token ASC, ordinal ASC`); err == nil {
				for _, x := range rwRows {
					tkTok := shared.AsStr(x["token"])
					tkTyp := shared.AsStr(x["type"])
					gid := shared.AsInt(x["good_id"])
					for i := range tickets {
						if tickets[i].Token == tkTok && tickets[i].Type == tkTyp {
							tickets[i].Rewards = append(tickets[i].Rewards, gid)
						}
					}
				}
			}
		}
	}

	var filters []string
	minN, maxN := 4, 16
	if m != nil && m.Cfg != nil && m.Cfg.ConfigDir != "" {
		if raw, err := os.ReadFile(filepath.Join(m.Cfg.ConfigDir, "Filters", "Nicks.txt")); err == nil {
			for _, line := range strings.Split(string(raw), "\n") {
				t := strings.TrimSpace(strings.TrimSuffix(line, "\r"))
				if t != "" {
					filters = append(filters, t)
				}
			}
		}
		if m.Cfg.MinUserSize > 0 {
			minN = m.Cfg.MinUserSize
		}
		if maxN < minN {
			maxN = 16
		}
	}

	profileStore.mu.Lock()
	if len(titles) > 0 {
		profileStore.titles = titles
		profileStore.loaded = true
	}
	profileStore.titleAwards = awards
	profileStore.tickets = tickets
	profileStore.nickFilters = filters
	profileStore.minNick = minN
	profileStore.maxNick = maxN
	profileStore.mu.Unlock()
}

func lookupTitleDef(id int) (titleDef, bool) {
	profileStore.mu.RLock()
	if profileStore.loaded && len(profileStore.titles) > 0 {
		d, ok := profileStore.titles[id]
		profileStore.mu.RUnlock()
		return d, ok
	}
	profileStore.mu.RUnlock()
	d, ok := titleCatalog[id]
	return d, ok
}

var defaultTitleAwards = map[int][]titleAwardEntry{
	13: {{TitleID: 13, Item: shared.NewItemsModel(2700014, "Beret Title Assault", shared.ItemEquipPermanent, 1)}},
	19: {{TitleID: 19, Item: shared.NewItemsModel(2700016, "Beret Title Sniper", shared.ItemEquipPermanent, 1)}},
	25: {{TitleID: 25, Item: shared.NewItemsModel(2700017, "Beret Title Submachine", shared.ItemEquipPermanent, 1)}},
	34: {{TitleID: 34, Item: shared.NewItemsModel(2700015, "Beret Title Handgun", shared.ItemEquipPermanent, 1)}},
	39: {{TitleID: 39, Item: shared.NewItemsModel(2700018, "Beret Title Shotgun", shared.ItemEquipPermanent, 1)}},
}

func titleAwardsFor(id int) []*shared.ItemsModel {
	profileStore.mu.RLock()
	var out []*shared.ItemsModel
	for _, a := range profileStore.titleAwards {
		if a.TitleID == id && a.Item != nil {
			out = append(out, a.Item.Clone())
		}
	}
	profileStore.mu.RUnlock()
	if len(out) == 0 {
		for _, a := range defaultTitleAwards[id] {
			if a.Item != nil {
				out = append(out, a.Item.Clone())
			}
		}
	}
	return out
}

// EnsureOwnedTitleAwardsLocked backfills missing permanent title award items (e.g. Major berets) for unlocked titles.
// Caller must hold a.Mu.
func (m *Manager) EnsureOwnedTitleAwardsLocked(ctx context.Context, a *shared.Account, now time.Time) []*shared.ItemsModel {
	if a == nil || a.Title == nil || a.Inventory == nil {
		return nil
	}
	var pool *pgxpool.Pool
	var shop *shared.ShopStore
	if m != nil {
		pool = m.dbPool()
		shop = m.Shop
	}
	var granted []*shared.ItemsModel
	for tid := 1; tid <= 44; tid++ {
		if (a.Title.Flags & (uint64(1) << uint(tid))) == 0 {
			continue
		}
		for _, aw := range titleAwardsFor(tid) {
			if aw == nil || aw.ID <= 0 {
				continue
			}
			if a.Inventory.GetItem(aw.ID) != nil {
				continue
			}
			if createItemModel(ctx, pool, shop, now, aw, a) {
				granted = append(granted, aw)
			}
		}
	}
	return granted
}

// ---- Characters 6145 / 6151 ----

func (c *GameClient) handleCharacterCreate(r *pb.Reader) {
	// Op 6145 / 6146: C, C len, U name, C, D goodId, C buyType, C
	if _, err := r.ReadC(); err != nil {
		return
	}
	nameLen, err := r.ReadC()
	if err != nil {
		return
	}
	name, err := r.ReadU(int(nameLen) * 2)
	if err != nil {
		return
	}
	if _, err := r.ReadC(); err != nil {
		return
	}
	goodID, err := r.ReadD()
	if err != nil {
		return
	}
	buyType, err := r.ReadC()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil || c.IsLoading {
		return
	}
	now := c.Mgr.Cfg.Now()
	pool := c.dbPool()
	p.Mu.Lock()
	if len(p.Inventory.Items) >= 1500 || len(p.Character.Characters) >= 150 {
		p.Mu.Unlock()
		c.sendPacket(CreateCharaAck(0x800010b9, 0, nil, nil))
		return
	}
	goods, totalGold, totalCash, ok := resolveCartGoods(c.Mgr.Shop, []cartItem{{goodID: int(goodID), buyType: int(buyType)}})
	if !ok || len(goods) == 0 || goods[0].Item == nil {
		p.Mu.Unlock()
		c.sendPacket(CreateCharaAck(0x80001017, 0, nil, nil))
		return
	}
	if totalGold > p.Gold || totalCash > p.Cash {
		p.Mu.Unlock()
		c.sendPacket(CreateCharaAck(0x80001018, 0, nil, nil))
		return
	}
	if totalGold > 0 || totalCash > 0 {
		if !debitOrCreditMoney(c.Ctx(), pool, p, -totalGold, -totalCash, 0) {
			errCode := uint32(0x80001019)
			if totalGold > p.Gold || totalCash > p.Cash {
				errCode = 0x80001018
			}
			p.Mu.Unlock()
			c.sendPacket(CreateCharaAck(errCode, 0, nil, nil))
			return
		}
	}
	model := goods[0].Item.Clone()
	var invPkt, charaPkt []byte
	if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, model, p) {
		invPkt = InventoryGetInfoAck(0, p, []*shared.ItemsModel{model})
		if ch := createCharacterWithPool(c.Ctx(), pool, now, p, model, name); ch != nil {
			charaPkt = CreateCharaAck(0, 1, ch, p)
		} else {
			charaPkt = CreateCharaAck(0x80000000, 255, nil, nil)
		}
	} else {
		charaPkt = CreateCharaAck(0x80000000, 255, nil, nil)
	}
	p.Mu.Unlock()

	if len(invPkt) > 0 {
		c.sendPacket(invPkt)
	}
	if len(charaPkt) > 0 {
		c.sendPacket(charaPkt)
	}
}

func (c *GameClient) handleCharacterDelete(r *pb.Reader) {
	// Op 6151 -> 6152 + 2453 GetCharaInfoAck
	slotIdx, e1 := r.ReadC()
	if e1 != nil {
		return
	}
	p := c.Player
	if p == nil || c.IsLoading {
		return
	}
	pool := c.dbPool()
	p.Mu.Lock()
	ch := p.Character.GetCharacterSlot(int(slotIdx))
	var it *shared.ItemsModel
	if ch != nil {
		it = p.Inventory.GetItem(ch.ID)
	}
	if ch == nil || it == nil || len(p.Character.Characters) <= 2 {
		p.Mu.Unlock()
		c.sendPacket(pb.NewWriter(8).WriteH(6152).WriteD(0x800010a7).Bytes())
		return
	}
	if pool != nil {
		okC := shared.DeletePlayerCharacter(c.Ctx(), pool, ch.ObjectID, p.PlayerID)
		okI := shared.DeleteDB(c.Ctx(), pool, "player_items", "object_id", []int64{it.ObjectID}, "owner_id", p.PlayerID)
		if !okC || !okI {
			p.Mu.Unlock()
			c.sendPacket(pb.NewWriter(8).WriteH(6152).WriteD(0x800010a7).Bytes())
			return
		}
	}
	kept := make([]*shared.CharacterModel, 0, len(p.Character.Characters))
	for _, x := range p.Character.Characters {
		if x != ch {
			kept = append(kept, x)
		}
	}
	p.Character.Characters = kept
	c.removeInvItemLocked(it.ObjectID)
	for i, x := range p.Character.Characters {
		if x.Slot != i {
			x.Slot = i
			if pool != nil {
				shared.UpdatePlayerCharacter(c.Ctx(), pool, i, x.ObjectID, p.PlayerID)
			}
		}
	}
	typ := (it.ID % 100000) / 1000
	if it.ID >= 632001 && it.ID <= 632999 {
		typ = 1
	}
	if it.ID >= 664001 && it.ID <= 664999 {
		typ = 2
	}
	w := pb.NewWriter(16).WriteH(6152).WriteD(0).WriteC(slotIdx).WriteD(uint32(it.ObjectID))
	skipAck := false
	if typ == 1 || typ == 2 {
		eqID := p.Equipment.CharaRedID
		if typ == 2 {
			eqID = p.Equipment.CharaBlueID
		}
		eq := p.Character.GetCharacter(eqID)
		if eq == nil {
			skipAck = true
		} else {
			w.WriteD(uint32(eq.Slot))
		}
	}
	charaInfoPkt := auth.GetCharaInfoAck(p)
	p.Mu.Unlock()

	if !skipAck {
		c.sendPacket(w.Bytes())
	}
	c.sendPacket(charaInfoPkt)
}

// ---- 3596 Room Player Info / 2350 RecordInfoDB / 2414 DailyRecord ----

func writeRecordBlocks(w *pb.Writer, a *shared.Account) {
	season := a.Statistic.Season
	if season == nil {
		season = shared.NewStat(shared.StatSeason)
	}
	basic := a.Statistic.Basic
	if basic == nil {
		basic = shared.NewStat(shared.StatBasic)
	}
	for _, s := range []shared.Stat{season, basic} {
		for _, f := range recordFields {
			w.WriteD(uint32(s[f]))
		}
	}
}

func (c *GameClient) handleRoomPlayerInfo(r *pb.Reader) {
	// Op 3596 -> 3597 (TS profileHandlers.ts:173-197 layout)
	slotIdx, err := r.ReadD()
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
	s := rm.GetSlot(int(slotIdx))
	var t *shared.Account
	if s != nil && s.PlayerID > 0 {
		t = rm.Svc.GetAccount(s.PlayerID)
	}
	stage := rm.Stage
	weaponsFlag := rm.WeaponsFlag
	var slotTeam int
	hasSlot := false
	if t != nil {
		if ts := rm.GetSlot(t.SlotID); ts != nil {
			slotTeam = rm.ValidateTeam(ts.Team, ts.Team)
			hasSlot = true
		}
	}
	rm.Mu.Unlock()

	if t == nil {
		return
	}
	t.Mu.Lock()
	w := pb.NewWriter(480).WriteH(3597).WriteH(0).WriteD(0).WriteB(auth.EquipmentDataChara(t.Inventory, t.Equipment.AccessoryID))
	writeRecordBlocks(w, t)
	w.WriteC(3).
		WriteB(auth.EquipmentDataChara(t.Inventory, t.Equipment.DinoItem)).
		WriteB(auth.EquipmentDataChara(t.Inventory, t.Equipment.SprayID)).
		WriteB(auth.EquipmentDataChara(t.Inventory, t.Equipment.NameCardID))
	chara := 0
	if hasSlot {
		if slotTeam == TeamFR {
			chara = t.Equipment.CharaRedID
		} else {
			chara = t.Equipment.CharaBlueID
		}
	}
	blocks := auth.CharaBlock(t, chara)
	if !hasSlot {
		blocks[8] = make([]byte, 8)
	}
	e := t.Equipment
	owned := make([]int, 0, len(t.Inventory.Items))
	for _, it := range t.Inventory.Items {
		if it.Equip != shared.ItemEquipDurable {
			owned = append(owned, it.ID)
		}
	}
	wep := EnforceRoomWeapons([5]int{e.WeaponPrimary, e.WeaponSecondary, e.WeaponMelee, e.WeaponExplosive, e.WeaponSpecial}, owned, weaponsFlag, stage)
	for i := 0; i < 5; i++ {
		blocks[i] = auth.EquipmentDataChara(t.Inventory, wep[i])
	}
	for _, b := range blocks {
		w.WriteB(b)
	}
	w.WriteC(3).Zeros(3)
	_ = auth.WriteUserInfoBasic(w, t, t.Clan, true)
	t.Mu.Unlock()
	c.sendPacket(w.WriteC(0).WriteC(0).Bytes())
}

func (c *GameClient) handleRecordInfoDB(r *pb.Reader) {
	// Op 2350: Q targetId -> 2351
	targetID, err := r.ReadQ()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil || targetID == p.PlayerID || targetID <= 0 {
		return
	}
	t := c.Mgr.GetAccount(targetID)
	if t == nil && c.dbPool() != nil {
		t, _ = shared.GetAccountDB(c.Ctx(), c.dbPool(), "player_id", targetID, 4, false, c.Mgr.Cfg.Now())
	}
	if t == nil {
		return
	}
	t.Mu.Lock()
	w := pb.NewWriter(100).WriteH(2351)
	writeRecordBlocks(w, t)
	t.Mu.Unlock()
	c.sendPacket(w.Bytes())
}

func (c *GameClient) handleDailyRecord() {
	// Op 2414 -> 2415
	p := c.Player
	if p == nil {
		return
	}
	p.Mu.Lock()
	d := p.Statistic.ByKind(shared.StatDaily)
	ev := p.Event
	lpf, lpv := 0, 0
	if ev != nil {
		lpf = ev.LastPlaytimeFinish
		lpv = ev.LastPlaytimeValue
	}
	pkt := pb.NewWriter(64).WriteH(2415).
		WriteH(uint16(d["matches"])).
		WriteH(uint16(d["matchWins"])).
		WriteH(uint16(d["matchLoses"])).
		WriteH(uint16(d["matchDraws"])).
		WriteH(uint16(d["killsCount"])).
		WriteH(uint16(d["headshotsCount"])).
		WriteH(uint16(d["deathsCount"])).
		WriteD(uint32(d["expGained"])).
		WriteD(uint32(d["pointGained"])).
		WriteD(uint32(d["playtime"])).
		WriteC(uint8(lpf)).
		WriteD(uint32(lpv)).
		WriteH(0).WriteD(0).WriteD(0).WriteC(0).WriteD(0).Bytes()
	p.Mu.Unlock()
	c.sendPacket(pkt)
}

// ---- 2422 / 2424 / 2425 / 2426 User Detail -> 2438 (+2427) & 2447 -> 2448 ----

func UserDetailAck(errCode uint32, a *shared.Account) []byte {
	w := pb.NewWriter(2330).WriteH(2438).WriteH(0).WriteD(errCode)
	if errCode != 0 || a == nil {
		return w.Bytes()
	}
	s := a.Statistic.Season
	if s == nil {
		s = shared.NewStat(shared.StatSeason)
	}
	w.Zeros(12).WriteI64(a.PlayerID)
	_ = auth.CSWriteU(w, a.Nickname, 66)
	_ = auth.CSWriteU(w, a.Clan.Name, 34)
	w.WriteD(a.Clan.Logo).WriteC(uint8(a.Clan.Effect)).WriteC(0).WriteD(0).WriteD(0)
	for _, f := range []string{"matches", "matchWins", "matchDraws", "matchLoses", "escapesCount", "killsCount", "deathsCount", "headshotsCount", "assistsCount", "mvpCount"} {
		w.WriteD(uint32(s[f]))
	}
	w.Zeros(270).WriteC(uint8(a.NickColor)).WriteC(0).WriteC(0).
		WriteH(uint16(a.Bonus.CrosshairColor)).WriteH(uint16(a.Bonus.MuzzleColor)).Zeros(19).
		WriteC(uint8(a.Bonus.NickBorderColor)).WriteD(uint32(a.Bonus.FakeRank)).WriteD(uint32(a.Bonus.FakeRank)).Zeros(1840)
	return w.Bytes()
}

func (c *GameClient) handleUserDetail(op uint16, r *pb.Reader) {
	p := c.Player
	if p == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	pool := c.dbPool()

	var target *shared.Account
	switch op {
	case 2422:
		sid, err := r.ReadD()
		if err != nil {
			return
		}
		target = c.Mgr.FindRealBySessionID(sid)
		if target != nil {
			target.Mu.Lock()
			pkt := UserDetailAck(0, target)
			target.Mu.Unlock()
			c.sendPacket(pkt)
		}
	case 2424:
		slotIdx, err := r.ReadD()
		if err != nil {
			return
		}
		if rm := roomOf(p); rm != nil {
			rm.Mu.Lock()
			s := rm.GetSlot(int(slotIdx))
			if s != nil && s.PlayerID > 0 {
				target = rm.Svc.GetAccount(s.PlayerID)
			}
			rm.Mu.Unlock()
			if target != nil {
				target.Mu.Lock()
				pkt := UserDetailAck(0, target)
				target.Mu.Unlock()
				c.sendPacket(pkt)
			}
		}
	case 2425:
		pid, err := r.ReadQ()
		if err != nil {
			return
		}
		if pid > 0 && pid != p.PlayerID {
			target = c.Mgr.GetAccount(pid)
			if target == nil && pool != nil {
				target, _ = shared.GetAccountDB(c.Ctx(), pool, "player_id", pid, 20, false, now)
				if target != nil && target.ClanID > 0 {
					target.Clan = shared.GetClanDB(c.Ctx(), pool, target.ClanID)
				}
			}
		}
		if target != nil && p.Nickname != "" {
			target.Mu.Lock()
			pkt := UserDetailAck(0, target)
			target.Mu.Unlock()
			c.sendPacket(pkt)
			c.sendPacket(pb.NewWriter(8).WriteH(2427).WriteH(0).WriteD(0).Bytes())
		} else {
			c.sendPacket(pb.NewWriter(8).WriteH(2427).WriteH(0).WriteD(0x80001803).Bytes())
		}
	case 2426:
		nick, err := r.ReadU(66)
		if err != nil {
			return
		}
		nick = strings.TrimSpace(nick)
		if p.DurationSince("findUser", now) < 1.0 {
			return
		}
		p.FindPlayer = nick
		p.Touch("findUser", now)
		if nick != "" && !strings.EqualFold(nick, p.Nickname) {
			if _, acc, ok := c.Mgr.findRealAccountByNick(c.Ctx(), nick); ok {
				if acc != nil {
					target = acc
				} else if pool != nil {
					target, _ = shared.GetAccountDB(c.Ctx(), pool, "nickname", nick, 20, false, now)
					if target != nil && target.ClanID > 0 {
						target.Clan = shared.GetClanDB(c.Ctx(), pool, target.ClanID)
					}
				}
				if target != nil {
					p.FindPlayer = target.Nickname
					target.Mu.Lock()
					pkt := UserDetailAck(0, target)
					target.Mu.Unlock()
					c.sendPacket(pkt)
				}
			}
		}
	}
}

func (c *GameClient) handleUserSubtask(r *pb.Reader) {
	// Op 2447 -> 2448
	sid, err := r.ReadD()
	if err != nil {
		return
	}
	t := c.Mgr.FindRealBySessionID(sid)
	if t == nil {
		return
	}
	c.sendPacket(pb.NewWriter(16).WriteH(2448).WriteH(0).WriteD(0).WriteC(0).WriteD(t.SessionID).Bytes())
}

// ---- Nickname 1061/1063/1064 check (read-only) & 2326 create/change ----

func (c *GameClient) nickTaken(pool *pgxpool.Pool, nick string, excludePID int64) bool {
	if nick == "" {
		return true
	}
	if pool == nil {
		return false
	}
	row, err := shared.QueryOneMap(c.Ctx(), pool, `SELECT COUNT(*) AS n FROM accounts WHERE LOWER(nickname)=LOWER($1) AND player_id<>$2`, nick, excludePID)
	if err != nil || row == nil {
		return false
	}
	return shared.AsInt(row["n"]) > 0
}

func isNickFiltered(nick string) bool {
	profileStore.mu.RLock()
	defer profileStore.mu.RUnlock()
	for _, f := range profileStore.nickFilters {
		if strings.Contains(strings.ToLower(nick), strings.ToLower(f)) {
			return true
		}
	}
	return false
}

func (c *GameClient) handleCheckNick(op uint16, r *pb.Reader) {
	// Op 1061, 1063, 1064 -> 1065 (read-only)
	nick, err := r.ReadU(66)
	if err != nil {
		nick, _ = r.ReadU(r.Remaining())
	}
	nick = strings.TrimSpace(nick)
	pool := c.dbPool()
	var errCode uint32
	if op == 1061 {
		if c.nickTaken(pool, nick, 0) {
			errCode = 0x80000113
		}
		c.sendPacket(pb.NewWriter(8).WriteH(1065).WriteD(errCode).Bytes())
		return
	}
	profileStore.mu.RLock()
	minN, maxN := profileStore.minNick, profileStore.maxNick
	profileStore.mu.RUnlock()
	rn := len([]rune(nick))
	if nick == "" || rn < minN || rn > maxN || db.IsReservedNick(nick) || isNickFiltered(nick) {
		c.sendPacket(pb.NewWriter(8).WriteH(1065).WriteD(0x80000000).Bytes())
		return
	}
	if c.nickTaken(pool, nick, 0) {
		errCode = 0x80000113
	}
	c.sendPacket(pb.NewWriter(8).WriteH(1065).WriteD(errCode).Bytes())
}

func (c *GameClient) handleCreateNick(r *pb.Reader) {
	// Op 2326 -> 2327
	nLen, err := r.ReadC()
	if err != nil {
		return
	}
	nick, err := r.ReadU(int(nLen) * 2)
	if err != nil {
		nick, _ = r.ReadU(r.Remaining())
	}
	nick = strings.TrimSpace(nick)
	p := c.Player
	if p == nil {
		return
	}
	sendErr := func(code uint32) {
		c.sendPacket(pb.NewWriter(8).WriteH(2327).WriteH(0).WriteD(code).Bytes())
	}
	profileStore.mu.RLock()
	minN, maxN := profileStore.minNick, profileStore.maxNick
	profileStore.mu.RUnlock()
	rn := len([]rune(nick))
	if p.Nickname != "" || rn < minN || rn > maxN {
		sendErr(0x80000113)
		return
	}
	if db.IsReservedNick(nick) || isNickFiltered(nick) {
		sendErr(0x80001013)
		return
	}
	pool := c.dbPool()
	if c.nickTaken(pool, nick, p.PlayerID) {
		sendErr(0x80000113)
		return
	}
	now := c.Mgr.Cfg.Now()
	if pool != nil && !shared.Update1(c.Ctx(), pool, "accounts", "nickname", nick, "player_id", p.PlayerID) {
		sendErr(0x80001013)
		return
	}
	if pool != nil {
		_, _ = pool.Exec(c.Ctx(),
			`INSERT INTO base_nick_history(owner_id, old_nick, new_nick, change_date, motive) VALUES($1, $2, $3, $4, $5)`,
			p.PlayerID, p.Nickname, nick, shared.NowNum64(now, "yyMMddHHmm"), "First nick choosed")
	}

	p.Mu.Lock()
	p.Nickname = nick
	var initPkts [][]byte
	if c.Mgr != nil && c.Mgr.Data != nil {
		c.Mgr.Data.Mu.RLock()
		basics := append([]*shared.ItemsModel(nil), c.Mgr.Data.Basics...)
		awards := append([]*shared.ItemsModel(nil), c.Mgr.Data.Awards...)
		c.Mgr.Data.Mu.RUnlock()
		for _, b := range basics {
			if b.ID/100000 == 6 && p.Character.GetCharacter(b.ID) == nil {
				m := b.Clone()
				if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p) {
					initPkts = append(initPkts, InventoryGetInfoAck(0, p, []*shared.ItemsModel{m}))
					if ch := createCharacterWithPool(c.Ctx(), pool, now, p, m, m.Name); ch != nil {
						initPkts = append(initPkts, CreateCharaAck(0, 3, ch, p))
					}
				}
			}
		}
		for _, a := range awards {
			m := a.Clone()
			if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p) {
				initPkts = append(initPkts, InventoryGetInfoAck(0, p, []*shared.ItemsModel{m}))
				if a.ID/100000 == 6 && p.Character.GetCharacter(a.ID) == nil {
					if ch := createCharacterWithPool(c.Ctx(), pool, now, p, m, m.Name); ch != nil {
						initPkts = append(initPkts, CreateCharaAck(0, 3, ch, p))
					}
				}
			}
		}
	}
	un := auth.UTF16Len(nick)
	w := pb.NewWriter(64+un*2).WriteH(2327).WriteH(0).WriteD(0).WriteC(1).
		WriteB(auth.EquipmentData(p.Inventory, p.Equipment.DinoItem)).
		WriteC(uint8(un * 2))
	w.WriteU(nick, un*2)
	ackPkt := w.Bytes()
	plusPkt := plusPointAck(p.Gold, p.Gold)
	questPkt := QuestGetInfoAck(c.Mgr.Data, p.Mission)
	p.Mu.Unlock()

	for _, pkt := range initPkts {
		c.sendPacket(pkt)
	}
	c.sendPacket(ackPkt)
	c.sendPacket(plusPkt)
	if len(questPkt) > 0 {
		c.sendPacket(questPkt)
	}
	c.sendPacket(pb.NewWriter(8).WriteH(1810).WriteC(0).Bytes())
}

// ---- Titles 2376 / 2378 / 2380 ----

type titleDef struct {
	ID      int
	ClassID int
	Ribbon  int
	Ensign  int
	Medal   int
	Master  int
	Rank    int
	Slot    int
	Req1    int
	Req2    int
}

var titleCatalog = map[int]titleDef{
	1:  {ID: 1, ClassID: 1, Ribbon: 1, Rank: 1, Slot: 1},
	2:  {ID: 2, ClassID: 1, Ribbon: 2, Rank: 2, Slot: 1, Req1: 1},
	3:  {ID: 3, ClassID: 1, Ribbon: 3, Rank: 3, Slot: 1, Req1: 2},
	4:  {ID: 4, ClassID: 1, Ribbon: 4, Rank: 4, Slot: 1, Req1: 3},
	5:  {ID: 5, ClassID: 2, Ensign: 2, Master: 1, Rank: 5, Slot: 2, Req1: 4},
	6:  {ID: 6, ClassID: 4, Ensign: 2, Master: 2, Rank: 5, Slot: 2, Req1: 4},
	7:  {ID: 7, ClassID: 6, Ensign: 2, Master: 1, Rank: 5, Slot: 2, Req1: 4},
	8:  {ID: 8, ClassID: 2, Ensign: 3, Master: 1, Rank: 8, Slot: 2, Req1: 5},
	9:  {ID: 9, ClassID: 2, Medal: 6, Master: 2, Rank: 12, Slot: 2, Req1: 8},
	10: {ID: 10, ClassID: 2, Medal: 14, Master: 4, Rank: 17, Slot: 2, Req1: 9},
	11: {ID: 11, ClassID: 2, Medal: 13, Master: 3, Rank: 21, Slot: 3, Req1: 10, Req2: 28},
	12: {ID: 12, ClassID: 2, Medal: 21, Master: 6, Rank: 26, Slot: 3, Req1: 11},
	13: {ID: 13, ClassID: 2, Medal: 26, Master: 7, Rank: 31, Slot: 3, Req1: 11},
	14: {ID: 14, ClassID: 4, Ensign: 9, Master: 4, Rank: 8, Slot: 2, Req1: 6},
	15: {ID: 15, ClassID: 4, Ensign: 8, Master: 2, Rank: 12, Slot: 2, Req1: 14},
	16: {ID: 16, ClassID: 4, Medal: 14, Master: 4, Rank: 17, Slot: 2, Req1: 15},
	17: {ID: 17, ClassID: 4, Medal: 13, Master: 3, Rank: 21, Slot: 3, Req1: 16, Req2: 32},
	18: {ID: 18, ClassID: 4, Medal: 21, Master: 6, Rank: 26, Slot: 2, Req1: 17},
	19: {ID: 19, ClassID: 4, Medal: 26, Master: 3, Rank: 31, Slot: 3, Req1: 18},
	20: {ID: 20, ClassID: 6, Ensign: 6, Master: 1, Rank: 8, Slot: 2, Req1: 7},
	21: {ID: 21, ClassID: 6, Medal: 20, Master: 2, Rank: 12, Slot: 2, Req1: 20},
	22: {ID: 22, ClassID: 6, Medal: 20, Master: 4, Rank: 17, Slot: 2, Req1: 21},
	23: {ID: 23, ClassID: 6, Ensign: 13, Medal: 23, Master: 21, Rank: 21, Slot: 3, Req1: 22, Req2: 42},
	24: {ID: 24, ClassID: 6, Medal: 28, Master: 6, Rank: 26, Slot: 3, Req1: 23},
	25: {ID: 25, ClassID: 6, Medal: 28, Master: 7, Rank: 31, Slot: 3, Req1: 24},
	26: {ID: 26, ClassID: 3, Ensign: 6, Medal: 1, Rank: 8, Slot: 2, Req1: 5},
	27: {ID: 27, ClassID: 3, Medal: 6, Rank: 12, Slot: 2, Req1: 26},
	28: {ID: 28, ClassID: 3, Ensign: 3, Medal: 14, Rank: 17, Slot: 2, Req1: 27},
	29: {ID: 29, ClassID: 3, Medal: 12, Master: 6, Rank: 31, Slot: 2, Req1: 28},
	30: {ID: 30, ClassID: 5, Ensign: 9, Master: 1, Rank: 8, Slot: 2, Req1: 6},
	31: {ID: 31, ClassID: 5, Medal: 6, Master: 2, Rank: 12, Slot: 2, Req1: 30},
	32: {ID: 32, ClassID: 5, Medal: 14, Master: 3, Rank: 17, Slot: 2, Req1: 31},
	33: {ID: 33, ClassID: 5, Medal: 12, Master: 4, Rank: 26, Slot: 2, Req1: 32},
	34: {ID: 34, ClassID: 5, Medal: 14, Master: 6, Rank: 31, Slot: 2, Req1: 33},
	35: {ID: 35, ClassID: 8, Ensign: 6, Master: 1, Rank: 8, Slot: 2, Req1: 7},
	36: {ID: 36, ClassID: 8, Medal: 8, Master: 2, Rank: 12, Slot: 2, Req1: 35},
	37: {ID: 37, ClassID: 8, Ensign: 10, Master: 4, Rank: 17, Slot: 2, Req1: 36},
	38: {ID: 38, ClassID: 8, Ensign: 13, Master: 5, Rank: 26, Slot: 2, Req1: 37},
	39: {ID: 39, ClassID: 8, Medal: 15, Master: 6, Rank: 31, Slot: 2, Req1: 38},
	40: {ID: 40, ClassID: 7, Medal: 6, Master: 1, Rank: 8, Slot: 2, Req1: 7},
	41: {ID: 41, ClassID: 7, Medal: 7, Master: 2, Rank: 12, Slot: 2, Req1: 40},
	42: {ID: 42, ClassID: 7, Ensign: 20, Master: 3, Rank: 17, Slot: 2, Req1: 41},
	43: {ID: 43, ClassID: 7, Ensign: 12, Master: 5, Rank: 21, Slot: 3, Req1: 42},
	44: {ID: 44, ClassID: 7, Medal: 15, Master: 6, Rank: 31, Slot: 3, Req1: 43},
}

func (c *GameClient) handleTitleChange(r *pb.Reader) {
	// Op 2376 -> Ack 2377 (D err, D slots) + 2363 + 2383 + 3334 awards
	titleID, e1 := r.ReadC()
	if e1 != nil {
		return
	}
	p := c.Player
	if p == nil || p.Title == nil {
		return
	}
	tid := int(titleID)
	def, ok := lookupTitleDef(tid)
	now := c.Mgr.Cfg.Now()
	pool := c.dbPool()

	p.Mu.Lock()
	var errCode uint32
	var awardItems []*shared.ItemsModel
	if !ok || tid <= 0 || tid > 44 {
		errCode = 0x80001083
	} else {
		bit := uint64(1) << uint(tid)
		has := func(id int) bool {
			return id <= 0 || (p.Title.Flags&(uint64(1)<<uint(id))) != 0
		}
		if (p.Title.Flags & bit) != 0 {
			errCode = 0x80001082
		} else if p.GetRank() < def.Rank || !has(def.Req1) || !has(def.Req2) ||
			p.Ribbon < def.Ribbon || p.Ensign < def.Ensign || p.Medal < def.Medal || p.MasterMedal < def.Master {
			errCode = 0x80001083
		} else {
			p.Ribbon -= def.Ribbon
			p.Ensign -= def.Ensign
			p.Medal -= def.Medal
			p.MasterMedal -= def.Master
			p.Title.Flags |= bit
			if def.Slot > p.Title.Slots {
				p.Title.Slots = def.Slot
			}
			for _, m := range titleAwardsFor(tid) {
				if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p) {
					awardItems = append(awardItems, m)
				}
			}
			if pool != nil {
				shared.UpdateDB(c.Ctx(), pool, "player_titles", "owner_id", p.PlayerID,
					[]string{"flags", "slots"}, []any{int64(p.Title.Flags), p.Title.Slots})
				shared.UpdateDB(c.Ctx(), pool, "accounts", "player_id", p.PlayerID,
					[]string{"ribbon", "ensign", "medal", "master_medal"},
					[]any{p.Ribbon, p.Ensign, p.Medal, p.MasterMedal})
			}
		}
	}
	slots := p.Title.Slots
	var invPkt, medalPkt, titlePkt []byte
	if errCode == 0 {
		if len(awardItems) > 0 {
			invPkt = InventoryGetInfoAck(0, p, awardItems)
		}
		medalPkt = MedalInfoAck(p)
		titlePkt = TitleInfoAck(p)
	}
	p.Mu.Unlock()

	if len(invPkt) > 0 {
		c.sendPacket(invPkt)
	}
	c.sendPacket(pb.NewWriter(12).WriteH(2377).WriteD(errCode).WriteD(uint32(slots)).Bytes())
	if errCode == 0 {
		c.sendPacket(medalPkt)
		c.sendPacket(titlePkt)
	}
}

func (c *GameClient) handleTitleEquip(r *pb.Reader) {
	// Op 2378 -> Ack 2379 (D err, C slot, C titleId)
	slotIdx, e1 := r.ReadC()
	if e1 != nil {
		return
	}
	titleID, e2 := r.ReadC()
	if e2 != nil {
		return
	}
	p := c.Player
	if p == nil || p.Title == nil {
		return
	}
	tid := int(titleID)
	def, ok := lookupTitleDef(tid)
	pool := c.dbPool()
	p.Mu.Lock()
	var errCode uint32
	if int(slotIdx) < 0 || int(slotIdx) >= 3 || int(slotIdx) >= p.Title.Slots || !ok || tid <= 0 || tid > 44 || (p.Title.Flags&(uint64(1)<<uint(tid))) == 0 {
		errCode = 0x80001083
	} else {
		eq := [3]int{p.Title.Equiped1, p.Title.Equiped2, p.Title.Equiped3}
		for i, cur := range eq {
			if cur == tid {
				errCode = 0x80001084
				break
			}
			if i != int(slotIdx) && cur > 0 {
				if curDef, ok2 := lookupTitleDef(cur); ok2 && curDef.ClassID == def.ClassID {
					errCode = 0x80001085
					break
				}
			}
		}
		if errCode == 0 {
			switch slotIdx {
			case 0:
				p.Title.Equiped1 = tid
			case 1:
				p.Title.Equiped2 = tid
			case 2:
				p.Title.Equiped3 = tid
			}
			if pool != nil {
				shared.UpdateDB(c.Ctx(), pool, "player_titles", "owner_id", p.PlayerID,
					[]string{"equip_slot1", "equip_slot2", "equip_slot3"},
					[]any{p.Title.Equiped1, p.Title.Equiped2, p.Title.Equiped3})
			}
		}
	}
	p.Mu.Unlock()
	c.sendPacket(pb.NewWriter(10).WriteH(2379).WriteD(errCode).WriteC(slotIdx).WriteC(titleID).Bytes())
}

func (c *GameClient) handleTitleRelease(r *pb.Reader) {
	// Op 2380 -> Ack 2381 (D err) + unequip linked beret if equipped
	slotIdx, e1 := r.ReadC()
	if e1 != nil {
		return
	}
	tidByte, _ := r.ReadC()
	tid := int(tidByte)
	p := c.Player
	if p == nil || p.Title == nil || slotIdx >= 3 {
		return
	}
	pool := c.dbPool()
	p.Mu.Lock()
	cur := [3]int{p.Title.Equiped1, p.Title.Equiped2, p.Title.Equiped3}[slotIdx]
	var errCode uint32
	unequippedBeret := false
	if tid < 45 && cur == tid && (pool == nil || shared.Update1(c.Ctx(), pool, "player_titles", "equip_slot"+strconv.Itoa(int(slotIdx)+1), 0, "owner_id", p.PlayerID)) {
		switch slotIdx {
		case 0:
			p.Title.Equiped1 = 0
		case 1:
			p.Title.Equiped2 = 0
		case 2:
			p.Title.Equiped3 = 0
		}
		if beret := p.Equipment.BeretItem; beret > 0 {
			for _, a := range titleAwardsFor(tid) {
				if a.ID == beret {
					if pool == nil || shared.Update1(c.Ctx(), pool, "player_equipments", "beret_item_part", 0, "owner_id", p.PlayerID) {
						p.Equipment.BeretItem = 0
						unequippedBeret = true
					}
					break
				}
			}
		}
	} else {
		errCode = 0x80000000
	}
	p.Mu.Unlock()

	if unequippedBeret {
		if rm := roomOf(p); rm != nil {
			rm.Mu.Lock()
			if s := rm.GetSlot(p.SlotID); s != nil {
				s.Equipment = p.Equipment
			}
			rm.UpdateSlotsInfo()
			rm.Mu.Unlock()
		}
	}
	c.sendPacket(pb.NewWriter(8).WriteH(2381).WriteD(errCode).Bytes())
}

// ---- 1091 Redeem Coupon / Voucher -> 1092 ----

func (c *GameClient) handleGiftVoucher(r *pb.Reader) {
	// Op 1091: C len, S token, C type (1=VOUCHER, 0=COUPON) -> 1092 {H 0, D err}
	tokLen, err := r.ReadC()
	if err != nil {
		return
	}
	token, err := r.ReadS(int(tokLen))
	if err != nil {
		return
	}
	typByte, err := r.ReadC()
	if err != nil {
		return
	}
	typStr := "COUPON"
	if typByte == 1 {
		typStr = "VOUCHER"
	}
	p := c.Player
	if p == nil || token == "" {
		return
	}
	pool := c.dbPool()
	now := c.Mgr.Cfg.Now()

	profileStore.mu.RLock()
	var tk *redeemTicket
	for i := range profileStore.tickets {
		if profileStore.tickets[i].Token == token && profileStore.tickets[i].Type == typStr {
			cp := profileStore.tickets[i]
			tk = &cp
			break
		}
	}
	profileStore.mu.RUnlock()

	if tk == nil {
		c.sendPacket(pb.NewWriter(8).WriteH(1092).WriteH(0).WriteD(0x80000000).Bytes())
		return
	}

	var errCode uint32
	if pool != nil {
		cntRow, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT COUNT(used_count) AS n FROM base_redeem_history WHERE used_token=$1`, tk.Token)
		if cntRow != nil && shared.AsInt(cntRow["n"]) >= tk.TicketCount {
			c.sendPacket(pb.NewWriter(8).WriteH(1092).WriteH(0).WriteD(0x80000000).Bytes())
			return
		}
		row, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT object_id, used_count FROM base_redeem_history WHERE used_token=$1 AND owner_id=$2`, tk.Token, p.PlayerID)
		used := 0
		var histOID int64
		if row != nil {
			used = shared.AsInt(row["used_count"])
			histOID = shared.AsInt64(row["object_id"])
		}
		if used >= tk.PlayerRation {
			errCode = 0x80000000
		} else {
			recordUse := func() bool {
				next := used + 1
				if row != nil && histOID != 0 {
					_, e := pool.Exec(c.Ctx(), `UPDATE base_redeem_history SET used_count=$1 WHERE owner_id=$2 AND used_token=$3`, next, p.PlayerID, tk.Token)
					return e == nil
				}
				_, e := pool.Exec(c.Ctx(), `INSERT INTO base_redeem_history(owner_id, used_token, used_count) VALUES($1, $2, $3)`, p.PlayerID, tk.Token, next)
				return e == nil
			}
			if tk.Type == "COUPON" {
				var goods []*shared.GoodsItem
				for _, gid := range tk.Rewards {
					if g := c.Mgr.Shop.GetGood(gid); g != nil && g.Item != nil {
						goods = append(goods, g)
					}
				}
				if len(goods) > 0 && recordUse() {
					var pkts [][]byte
					p.Mu.Lock()
					for _, g := range goods {
						m := g.Item.Clone()
						if g.Item.ID/100000 == 6 && p.Character.GetCharacter(g.Item.ID) == nil {
							if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p) {
								pkts = append(pkts, InventoryGetInfoAck(0, p, []*shared.ItemsModel{m}))
								if ch := createCharacterWithPool(c.Ctx(), pool, now, p, m, m.Name); ch != nil {
									pkts = append(pkts, CreateCharaAck(0, 3, ch, p))
								}
							}
						} else if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p) {
							pkts = append(pkts, InventoryGetInfoAck(0, p, []*shared.ItemsModel{m}))
						}
					}
					p.Mu.Unlock()
					for _, pkt := range pkts {
						c.sendPacket(pkt)
					}
				} else {
					errCode = 0x80000000
				}
			} else if (tk.Gold != 0 || tk.Cash != 0 || tk.Tags != 0) && recordUse() {
				p.Mu.Lock()
				debitOrCreditMoney(c.Ctx(), pool, p, tk.Gold, tk.Cash, tk.Tags)
				pc := auth.PointCashAck(0, p.Cash, p.Gold, p.Tags)
				p.Mu.Unlock()
				c.sendPacket(pc)
			} else {
				errCode = 0x80000000
			}
		}
	}

	c.sendPacket(pb.NewWriter(8).WriteH(1092).WriteH(0).WriteD(errCode).Bytes())
	_ = config.Load
}

func (c *GameClient) handleOptionSave(r *pb.Reader) {
	// Kept for option save packets if any client sends them on Game.
	p := c.Player
	if p == nil || p.Config == nil {
		return
	}
	p.Mu.Lock()
	var cols []string
	var vals []any
	if r.Remaining() >= 4 {
		blood, _ := r.ReadH()
		cross, _ := r.ReadC()
		hand, _ := r.ReadC()
		p.Config.ShowBlood = int(blood)
		p.Config.Crosshair = int(cross)
		p.Config.HandPosition = int(hand)
		cols = append(cols, "show_blood", "crosshair", "hand_pos")
		vals = append(vals, p.Config.ShowBlood, p.Config.Crosshair, p.Config.HandPosition)
	}
	if r.Remaining() >= 8 {
		cf, _ := r.ReadD()
		aud, _ := r.ReadD()
		p.Config.Config = int(cf)
		p.Config.AudioEnable = int(aud)
		cols = append(cols, "configs", "audio_enable")
		vals = append(vals, p.Config.Config, p.Config.AudioEnable)
	}
	if len(cols) > 0 && c.dbPool() != nil {
		shared.UpdateDB(c.Ctx(), c.dbPool(), "player_configs", "owner_id", p.PlayerID, cols, vals)
	}
	p.Mu.Unlock()
	c.sendPacket(pb.NewWriter(10).WriteH(2423).WriteD(0).Bytes())
}
