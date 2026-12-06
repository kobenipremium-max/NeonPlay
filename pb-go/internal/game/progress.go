package game

import (
	"context"
	"strconv"
	"strings"
	"time"

	"pb-go/internal/auth"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

const (
	MTNone            = 0
	MTBombs           = 1
	MTDefuse          = 2
	MTEnter           = 12
	MTWin             = 13
	MTDefeat          = 14
	MTKill            = 15
	MTDeath           = 16
	MTKillHeadshot    = 27
	MTPiercing        = 28
	MTDoubleKill      = 29
	MTTripleKill      = 30
	MTChainKills      = 31
	MTKillWeaponClass = 40
	MTKillWeapon      = 41
	MTSpecialWeapon   = 42
	MTHit             = 50
	MTDamage          = 51
	MTPlaytime        = 52
)

type MissionKillInfo struct {
	WeaponID   int
	WeaponCls  int
	Headshot   bool
	Piercing   bool
	DoubleKill bool
	TripleKill bool
	ChainKills bool
	VictimSlot int
}

type MissionBattleResult struct {
	Win        bool
	Kills      int
	Deaths     int
	Headshots  int
	BombPlant  int
	BombDefuse int
	Damage     int
	Hits       int
}

func (c *GameClient) CompleteMissionKills(r *RoomModel, s *SlotModel, info MissionKillInfo) {
	p := c.Player
	if p == nil || p.Mission == nil {
		return
	}
	slot := p.Mission.Current()
	if slot == nil || slot.IsEmpty() {
		return
	}
	cards := c.Mgr.Data.GetMissionCards(slot.CardSetID, slot.CurrentCard)
	if len(cards) == 0 {
		return
	}
	for _, mc := range cards {
		if mc.ArrayIdx < 0 || mc.ArrayIdx >= len(slot.Progress) {
			continue
		}
		if int(slot.Progress[mc.ArrayIdx]) >= mc.MissionLimit {
			continue
		}
		match := false
		switch mc.MissionType {
		case MTKill:
			match = true
		case MTKillWeaponClass:
			match = mc.WeaponReq == 0 || mc.WeaponReq == info.WeaponCls
		case MTKillWeapon:
			match = mc.WeaponReqID == 0 || mc.WeaponReqID == info.WeaponID
		case MTKillHeadshot:
			match = info.Headshot && (mc.WeaponReq == 0 || mc.WeaponReq == info.WeaponCls)
		case MTPiercing:
			match = info.Piercing
		case MTDoubleKill:
			match = info.DoubleKill
		case MTTripleKill:
			match = info.TripleKill
		case MTChainKills:
			match = info.ChainKills
		case MTSpecialWeapon:
			match = info.WeaponID == mc.WeaponReqID || (mc.WeaponReq != 0 && mc.WeaponReq == info.WeaponCls)
		}
		if !match {
			continue
		}
		if mc.MapID > 0 && r != nil && r.MapID != mc.MapID {
			continue
		}
		slot.Progress[mc.ArrayIdx]++
		if s != nil {
			s.MissionsCompleted = true
		}
		c.Session.Send(pb.NewWriter(16).WriteH(2359).WriteC(uint8(slot.CardSetID)).WriteC(uint8(mc.ArrayIdx)).WriteC(slot.Progress[mc.ArrayIdx]).Bytes())
	}
}

func (c *GameClient) CompleteMissionBattle(r *RoomModel, s *SlotModel, res MissionBattleResult) {
	p := c.Player
	if p == nil || p.Mission == nil {
		return
	}
	slot := p.Mission.Current()
	if slot == nil || slot.IsEmpty() {
		return
	}
	cards := c.Mgr.Data.GetMissionCards(slot.CardSetID, slot.CurrentCard)
	for _, mc := range cards {
		if mc.ArrayIdx < 0 || mc.ArrayIdx >= len(slot.Progress) {
			continue
		}
		if int(slot.Progress[mc.ArrayIdx]) >= mc.MissionLimit {
			continue
		}
		if mc.MapID > 0 && r != nil && r.MapID != mc.MapID {
			continue
		}
		add := 0
		switch mc.MissionType {
		case MTDeath:
			add = res.Deaths
		case MTWin:
			if res.Win {
				add = 1
			}
		case MTEnter:
			add = 1
		case MTBombs:
			add = res.BombPlant
		case MTDefuse:
			add = res.BombDefuse
		case MTHit:
			add = res.Hits
		case MTDamage:
			add = res.Damage
		}
		if add <= 0 {
			continue
		}
		cur := int(slot.Progress[mc.ArrayIdx]) + add
		if cur > mc.MissionLimit {
			cur = mc.MissionLimit
		}
		slot.Progress[mc.ArrayIdx] = byte(cur)
		if s != nil {
			s.MissionsCompleted = true
		}
		c.Session.Send(pb.NewWriter(16).WriteH(2359).WriteC(uint8(slot.CardSetID)).WriteC(uint8(mc.ArrayIdx)).WriteC(slot.Progress[mc.ArrayIdx]).Bytes())
	}
}

func (c *GameClient) FinishMissions(r *RoomModel, s *SlotModel) {
	p := c.Player
	if p == nil || p.Mission == nil || s == nil || !s.MissionsCompleted {
		return
	}
	now := c.Mgr.Cfg.Now()
	slot := p.Mission.Current()
	if slot == nil || slot.IsEmpty() {
		return
	}
	cards := c.Mgr.Data.GetMissionCards(slot.CardSetID, slot.CurrentCard)
	if len(cards) == 0 {
		return
	}
	allDone := true
	for _, mc := range cards {
		if mc.ArrayIdx < 0 || mc.ArrayIdx >= len(slot.Progress) || int(slot.Progress[mc.ArrayIdx]) < mc.MissionLimit {
			allDone = false
			break
		}
	}
	if allDone {
		c.GenerateMissionAwards(slot, now)
	}
	slotIdx := p.Mission.ActualMission
	if slotIdx < 0 || slotIdx >= shared.MissionSlots {
		slotIdx = 0
	}
	if c.Mgr != nil && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		shared.UpdatePlayerMissionSlotProgress(c.Ctx(), c.Mgr.DB.Pool, p.PlayerID, slotIdx, slot.Progress[:], slot.CurrentCard, slot.CardSetID)
	}
	s.MissionsCompleted = false
}

// ApplyRankUpsLocked advances a.Rank while a.Exp meets the next rank threshold in m.Ranks.
// Caller must hold a.Mu. Never modifies bot accounts or staff ranks (> 50).
func (m *Manager) ApplyRankUpsLocked(ctx context.Context, a *shared.Account, now time.Time) (rankUpPkts [][]byte, addedItems []*shared.ItemsModel, changed bool) {
	if m == nil || a == nil || a.IsBotSim || a.Rank > 50 {
		return nil, nil, false
	}
	for a.Rank <= 50 {
		need := 0
		goldUp := 0
		if rk, ok := m.Ranks[a.Rank]; ok && rk.OnNextLevel+rk.OnAllExp > 0 {
			need = rk.OnNextLevel + rk.OnAllExp
			goldUp = rk.OnGoldUp
		} else if len(m.Ranks) == 0 {
			need = rankRequiredExp(a.Rank + 1)
			goldUp = 5000
		} else {
			break
		}
		if need <= 0 || a.Exp < need {
			break
		}
		prevRank := a.Rank
		a.Rank++
		a.Gold += goldUp
		a.LastRankUpDate = uint32(shared.NowNum(now, "yyMMddHHmm"))
		changed = true
		pkt := pb.NewWriter(24).
			WriteH(2343).
			WriteD(uint32(a.Rank)).
			WriteD(uint32(prevRank)).
			WriteD(uint32(goldUp)).
			Zeros(6).
			Bytes()
		rankUpPkts = append(rankUpPkts, pkt)
		if m.Shop != nil {
			for _, rw := range shared.RankItems(a.Rank, a.IsGM()) {
				item := rw.Clone()
				created := false
				if m.DB != nil {
					created = createItemModel(ctx, m.DB.Pool, m.Shop, now, item, a)
				} else {
					created = createItemModel(ctx, nil, m.Shop, now, item, a)
				}
				if created {
					addedItems = append(addedItems, item)
				}
			}
		}
	}
	return rankUpPkts, addedItems, changed
}

func (c *GameClient) GenerateMissionAwards(slot *shared.MissionSlot, now time.Time) {
	p := c.Player
	if p == nil || slot == nil || slot.IsEmpty() {
		return
	}
	pool := c.dbPool()
	p.Mu.Lock()
	if cardAw := c.Mgr.Data.GetMissionCardAward(slot.CardSetID, slot.CurrentCard); cardAw != nil {
		p.Exp += cardAw.Exp
		p.Gold += cardAw.Gold
		p.Medal += cardAw.Medal
		p.Ensign += cardAw.Ensign
		p.Ribbon += cardAw.Ribbon
	}
	flags := c.Mgr.Data.MissionCardFlags(slot.CardSetID, slot.Progress[:])
	setDone := true
	for i := 0; i < 10; i++ {
		if len(c.Mgr.Data.GetMissionCards(slot.CardSetID, i)) > 0 && flags[i] == 0 {
			setDone = false
			break
		}
	}
	var added []*shared.ItemsModel
	if setDone {
		if aw := c.Mgr.Data.GetMissionAward(slot.CardSetID); aw != nil {
			p.Exp += aw.Exp
			p.Gold += aw.Gold
			p.MasterMedal += aw.MasterMedal
		}
		for _, it := range c.Mgr.Data.GetMissionItems(slot.CardSetID) {
			m := it.Clone()
			if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p) {
				added = append(added, m)
			}
		}
	}
	var rankPkts [][]byte
	var rankItems []*shared.ItemsModel
	if c.Mgr != nil {
		rankPkts, rankItems, _ = c.Mgr.ApplyRankUpsLocked(c.Ctx(), p, now)
		if len(rankItems) > 0 {
			added = append(added, rankItems...)
		}
	}
	if pool != nil {
		shared.UpdateDB(c.Ctx(), pool, "accounts", "player_id", p.PlayerID,
			[]string{"experience", "gold", "rank", "last_rank_update", "ribbon", "ensign", "medal", "master_medal"},
			[]any{p.Exp, p.Gold, p.Rank, int64(p.LastRankUpDate), p.Ribbon, p.Ensign, p.Medal, p.MasterMedal})
	}
	var invPkt []byte
	if len(added) > 0 {
		invPkt = InventoryGetInfoAck(0, p, added)
	}
	basicPkt := MyInfoBasicAck(p, p.Clan)
	walletPkt := auth.PointCashAck(0, p.Cash, p.Gold, p.Tags)
	medalPkt := MedalInfoAck(p)
	p.Mu.Unlock()

	if len(invPkt) > 0 {
		c.sendPacket(invPkt)
	}
	for _, rp := range rankPkts {
		c.sendPacket(rp)
	}
	c.sendPacket(basicPkt)
	c.sendPacket(walletPkt)
	c.sendPacket(medalPkt)
}

func (c *GameClient) DiscountBattleItems(s *SlotModel) {
	p := c.Player
	if p == nil || s == nil || len(s.ItemUsages) == 0 {
		return
	}
	now := c.Mgr.Cfg.Now()
	p.Mu.Lock()
	shared.DiscountPlayerItems(c.Ctx(), c.Mgr.DB.Pool, c.Mgr.Data, now, p)
	p.Mu.Unlock()
	s.ItemUsages = nil
}

func (c *GameClient) LoadProgressData() {
	p := c.Player
	if p == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	pool := c.dbPool()
	p.Mu.Lock()
	var (
		rankPkts [][]byte
		added    []*shared.ItemsModel
		changed  bool
	)
	if c.Mgr != nil {
		rankPkts, added, changed = c.Mgr.ApplyRankUpsLocked(c.Ctx(), p, now)
	}
	if changed && pool != nil {
		shared.UpdateDB(c.Ctx(), pool, "accounts", "player_id", p.PlayerID,
			[]string{"rank", "gold", "last_rank_update"}, []any{p.Rank, p.Gold, int64(p.LastRankUpDate)})
	}
	var invPkt, basicPkt, walletPkt []byte
	if len(added) > 0 {
		invPkt = InventoryGetInfoAck(0, p, added)
	}
	if changed {
		basicPkt = MyInfoBasicAck(p, p.Clan)
		walletPkt = auth.PointCashAck(0, p.Cash, p.Gold, p.Tags)
	}
	p.Mu.Unlock()
	if len(invPkt) > 0 {
		c.sendPacket(invPkt)
	}
	for _, rp := range rankPkts {
		c.sendPacket(rp)
	}
	if len(basicPkt) > 0 {
		c.sendPacket(basicPkt)
	}
	if len(walletPkt) > 0 {
		c.sendPacket(walletPkt)
	}
}

func rankRequiredExp(rank int) int {
	if rank <= 0 {
		return 0
	}
	base := []int{
		0, 2000, 5000, 9000, 14000, 21000, 30000, 41000, 54500, 70500,
		89000, 110000, 134000, 161000, 191000, 224000, 260000, 301000, 347000, 398000,
		454000, 516000, 584000, 658000, 738000, 824000, 917000, 1017000, 1124000, 1238000,
		1359000, 1510000, 1691000, 1902000, 2143000, 2414000, 2725000, 3076000, 3467000, 3898000,
		4369000, 4890000, 5461000, 6082000, 6753000, 7474000, 8255000, 9106000, 10037000, 11058000,
		12179000,
	}
	if rank < len(base) {
		return base[rank]
	}
	return 12179000 + (rank-50)*500000
}

func (c *GameClient) UpdateSeasonPass(expEarned int) {
	p := c.Player
	if p == nil || expEarned <= 0 {
		return
	}
	now := c.Mgr.Cfg.Now()
	s := c.Mgr.Data.ActiveSeasonAt(now)
	if s == nil {
		return
	}
	pool := c.dbPool()
	p.Mu.Lock()
	_, oldDone := c.Mgr.Data.BPLevelInfo(p.Battlepass.EarnedPoints)
	p.Battlepass.EarnedPoints += expEarned
	_, newDone := c.Mgr.Data.BPLevelInfo(p.Battlepass.EarnedPoints)
	var added []*shared.ItemsModel
	if newDone > oldDone {
		for lv := oldDone + 1; lv <= newDone; lv++ {
			for _, card := range s.Cards {
				if card.Number == lv {
					if card.NormalCard > 0 {
						if g := c.Mgr.Shop.GetGood(card.NormalCard); g != nil && g.Item != nil {
							m := g.Item.Clone()
							if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p) {
								added = append(added, m)
							}
						}
					}
					if p.Battlepass.HavePremium && card.PremiumCardA > 0 {
						if g := c.Mgr.Shop.GetGood(card.PremiumCardA); g != nil && g.Item != nil {
							m := g.Item.Clone()
							if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p) {
								added = append(added, m)
							}
						}
					}
				}
			}
		}
	}
	if pool != nil {
		shared.Update1(c.Ctx(), pool, "player_battlepass", "earned_points", p.Battlepass.EarnedPoints, "owner_id", p.PlayerID)
	}
	var invPkt []byte
	if len(added) > 0 {
		invPkt = InventoryGetInfoAck(0, p, added)
	}
	p.Mu.Unlock()
	if len(invPkt) > 0 {
		c.sendPacket(invPkt)
	}
}

func (c *GameClient) couponIncreaseBPLocked(exp int) bool {
	p := c.Player
	if p == nil || exp <= 0 || c.Mgr == nil || c.Mgr.Data == nil {
		return false
	}
	s := c.Mgr.Data.ActiveSeasonAt(c.Mgr.Cfg.Now())
	if s == nil {
		return false
	}
	p.Battlepass.EarnedPoints += exp
	if pool := c.dbPool(); pool != nil {
		shared.Update1(c.Ctx(), pool, "player_battlepass", "earned_points", p.Battlepass.EarnedPoints, "owner_id", p.PlayerID)
	}
	return true
}

func SeasonUserInfoBytes(d *shared.DataStore, p *shared.Account) []byte {
	var u [21]byte
	if p == nil || p.Battlepass == nil {
		return u[:]
	}
	seasonID := 1
	lvl := 0
	if d != nil {
		d.Mu.RLock()
		s := d.ActiveSeason
		d.Mu.RUnlock()
		if s != nil {
			if sid, err := strconv.Atoi(s.SeasonID); err == nil && sid > 0 {
				seasonID = sid
			}
		}
		lvl, _ = d.BPLevelInfo(p.Battlepass.EarnedPoints)
	}
	u[0] = byte(seasonID)
	u[1] = byte(seasonID >> 8)
	u[2] = byte(seasonID >> 16)
	u[3] = byte(seasonID >> 24)
	u[4] = byte(lvl)
	ep := uint32(p.Battlepass.EarnedPoints)
	u[5] = byte(ep)
	u[6] = byte(ep >> 8)
	u[7] = byte(ep >> 16)
	u[8] = byte(ep >> 24)
	nrm := p.Battlepass.BattlepassNormalLevel
	if nrm < 0 {
		nrm = 0
	} else if nrm > 255 {
		nrm = 255
	}
	prm := p.Battlepass.BattlepassPremiumLevel
	if prm < 0 {
		prm = 0
	} else if prm > 255 {
		prm = 255
	}
	u[9] = byte(nrm)
	u[10] = byte(prm)
	if p.Battlepass.HavePremium {
		u[11] = 1
	}
	return u[:]
}

func BuySeasonPassAck(errCode uint32, d *shared.DataStore, p *shared.Account) []byte {
	w := pb.NewWriter(40).WriteH(8455).WriteH(0).WriteD(errCode)
	if int32(errCode) < 0 {
		return w.Bytes()
	}
	return w.WriteB(SeasonUserInfoBytes(d, p)).WriteD(0).Bytes()
}

func (c *GameClient) HandleBuySeasonPass() uint32 {
	p := c.Player
	if p == nil || c.Mgr == nil || c.Mgr.Data == nil {
		return 0x80000000
	}
	now := c.Mgr.Cfg.Now()
	s := c.Mgr.Data.ActiveSeasonAt(now)
	if s == nil || s.SeasonEnabled != 1 || !s.EnabledForPremium {
		return 0x800010a6
	}
	pool := c.dbPool()
	p.Mu.Lock()
	if p.Battlepass.HavePremium {
		p.Mu.Unlock()
		return 0x800010a7
	}
	price, _ := strconv.Atoi(strings.TrimSpace(s.Price))
	if price <= 0 {
		p.Mu.Unlock()
		return 0x800010a6
	}
	if p.Cash < price {
		p.Mu.Unlock()
		return 0x80001018
	}
	if !debitOrCreditMoney(c.Ctx(), pool, p, 0, -price, 0) {
		p.Mu.Unlock()
		return 0x80001019
	}
	bpID, _ := strconv.Atoi(s.SeasonID)
	targetPrem := p.Battlepass.BattlepassNormalLevel
	if targetPrem > len(s.Cards) {
		targetPrem = len(s.Cards)
	}
	if targetPrem < p.Battlepass.BattlepassPremiumLevel {
		targetPrem = p.Battlepass.BattlepassPremiumLevel
	}
	p.Battlepass.HavePremium = true
	p.Battlepass.BattlepassID = bpID
	oldPrem := p.Battlepass.BattlepassPremiumLevel
	p.Battlepass.BattlepassPremiumLevel = targetPrem
	if pool != nil {
		shared.UpdateDB(c.Ctx(), pool, "player_battlepass", "owner_id", p.PlayerID,
			[]string{"battlepass_premium", "battlepass_id", "battlepass_premium_levels"},
			[]any{true, bpID, targetPrem})
	}
	var added []*shared.ItemsModel
	for i := oldPrem; i < targetPrem && i < len(s.Cards); i++ {
		card := s.Cards[i]
		for _, gid := range []int{card.PremiumCardA, card.PremiumCardB} {
			if gid <= 0 {
				continue
			}
			if g := c.Mgr.Shop.GetGood(gid); g != nil && g.Item != nil {
				m := g.Item.Clone()
				if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p) {
					added = append(added, m)
				}
			}
		}
	}
	var invPkt []byte
	if len(added) > 0 {
		invPkt = InventoryGetInfoAck(0, p, added)
	}
	p.Mu.Unlock()
	if len(invPkt) > 0 {
		c.sendPacket(invPkt)
	}
	return 0
}
