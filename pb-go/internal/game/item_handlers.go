package game

import (
	"context"
	"encoding/binary"
	"fmt"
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

func readObjectID(r *pb.Reader) (int64, error) {
	if r.Remaining() >= 8 {
		return r.ReadQ()
	}
	id, err := r.ReadD()
	if err != nil {
		return 0, err
	}
	if r.Remaining() == 1 {
		_, _ = r.ReadC()
	}
	return int64(id), nil
}

func isActivatableEquipment(itemID int) bool {
	cls := itemID / 100000
	return (cls >= 1 && cls <= 8) || (cls >= 9 && cls <= 14) || cls == 15 || cls == 27 || (cls >= 30 && cls <= 35)
}

func itemAuthAckPacket(ctx context.Context, pool *pgxpool.Pool, now time.Time, code uint32, item *shared.ItemsModel, p *shared.Account) []byte {
	if item != nil && code == 1 {
		cls := shared.GetIDStatics(item.ID, 1)
		switch cls {
		case 17, 18, 20, 37:
			if item.Count > 1 && item.Equip == shared.ItemEquipDurable {
				item.Count--
				if pool != nil {
					_, _ = pool.Exec(ctx, `UPDATE player_items SET count=$1 WHERE object_id=$2 AND owner_id=$3`, item.Count, item.ObjectID, p.PlayerID)
				}
			} else {
				if pool != nil {
					shared.DeleteDB(ctx, pool, "player_items", "object_id", []int64{item.ObjectID}, "owner_id", p.PlayerID)
				}
				removeInvItemFromSlice(p, item.ObjectID)
				item.ID = 0
				item.Count = 0
			}
		case 36:
			// Inventory expansion items handle deletion directly inside runItemAuth.
		default:
			item.Equip = shared.ItemEquipTemporary
		}
	} else {
		code = 0x80000000
	}
	w := pb.NewWriter(32).WriteH(1051).WriteD(code)
	if code != 1 || item == nil {
		return w.Bytes()
	}
	w.WriteD(shared.NowNum(now, "yyMMddHHmm")).WriteD(uint32(item.ObjectID))
	if item.Category == shared.ItemCatCoupon && item.ID == 0 {
		w.WriteD(0).WriteC(1).WriteD(0)
	} else {
		w.WriteD(uint32(item.ID)).WriteC(uint8(item.Equip)).WriteD(item.Count)
	}
	return w.Bytes()
}

func removeInvItemFromSlice(p *shared.Account, objID int64) {
	if p == nil || p.Inventory == nil {
		return
	}
	for i, cur := range p.Inventory.Items {
		if cur.ObjectID == objID {
			p.Inventory.Items = append(p.Inventory.Items[:i], p.Inventory.Items[i+1:]...)
			return
		}
	}
}

func (c *GameClient) removeInvItemLocked(objID int64) {
	removeInvItemFromSlice(c.Player, objID)
}

func activateDurableItemLocked(ctx context.Context, pool *pgxpool.Pool, now time.Time, item *shared.ItemsModel, p *shared.Account, checkDB bool) bool {
	if item.Equip != shared.ItemEquipDurable {
		return true
	}
	exp := shared.NowNum(now.Add(time.Duration(item.Count)*time.Second), "yyMMddHHmm")
	if pool != nil {
		_, err := pool.Exec(ctx, `UPDATE player_items SET count=$1, equip=$2 WHERE object_id=$3 AND owner_id=$4`,
			exp, shared.ItemEquipTemporary, item.ObjectID, p.PlayerID)
		if err != nil && checkDB {
			return false
		}
	}
	item.Equip = shared.ItemEquipTemporary
	item.Count = exp
	return true
}

func utf16Arg(buf []byte) string {
	n := len(buf) / 2
	u := make([]uint16, 0, n)
	for i := 0; i+1 < len(buf); i += 2 {
		ch := uint16(buf[i]) | (uint16(buf[i+1]) << 8)
		if ch == 0 {
			break
		}
		u = append(u, ch)
	}
	return string(utf16.Decode(u))
}

func changeEquipErrAck(errCode uint32) []byte {
	return pb.NewWriter(8).WriteH(6150).WriteD(errCode).WriteH(0).Bytes()
}

func changeStateSlotAck(slot int) []byte {
	return pb.NewWriter(12).WriteH(6153).WriteH(0).WriteD(0).WriteC(20).WriteC(uint8(slot)).Bytes()
}

func plusPointAck(total, added int) []byte {
	return pb.NewWriter(16).WriteH(1077).WriteH(0).WriteC(0).WriteD(uint32(total)).WriteD(uint32(added)).Bytes()
}

func capsuleAck(indices []int, couponID int) []byte {
	w := pb.NewWriter(32).WriteH(1067).WriteH(0).WriteC(uint8(len(indices)))
	for _, idx := range indices {
		w.WriteC(uint8(idx))
	}
	return w.WriteC(uint8(len(indices))).WriteD(uint32(couponID)).Bytes()
}

func maxUpgradeAck(errCode uint32, p *shared.Account, slots int) []byte {
	if errCode == 0 && p != nil {
		return pb.NewWriter(20).WriteH(3337).WriteH(0).WriteD(0).WriteH(0).WriteH(0).WriteH(uint16(slots)).WriteD(uint32(p.Cash)).Bytes()
	}
	return pb.NewWriter(8).WriteH(3337).WriteH(0).WriteD(errCode).Bytes()
}

// ---- 1055: Delete item ----

func (c *GameClient) handleDeleteItem(r *pb.Reader) {
	// Op 1055: client sends `D objectId` (4B) or `Q objectId` (8B)
	objID, err := readObjectID(r)
	if err != nil {
		return
	}
	p := c.Player
	if p == nil || c.IsLoading {
		return
	}
	pool := c.dbPool()
	code := uint32(1)
	var extraPkts [][]byte

	p.Mu.Lock()
	it := p.Inventory.GetItemByObject(objID)
	if it == nil {
		code = 0x80000000
	} else if shared.GetIDStatics(it.ID, 1) == 16 {
		changedBonus := shared.RemoveBonuses(p, it.ID)
		if changedBonus && pool != nil {
			shared.UpdatePlayerBonus(c.Ctx(), pool, p.PlayerID, p.Bonus.Bonuses, p.Bonus.FreePass)
		}
		switch it.ID {
		case 1600014:
			if pool == nil || shared.Update1(c.Ctx(), pool, "player_bonus", "crosshair_color", 4, "owner_id", p.PlayerID) {
				p.Bonus.CrosshairColor = 4
				extraPkts = append(extraPkts, InvItemDataAck(p), MyInfoBasicAck(p, p.Clan))
			} else {
				code = 0x80000000
			}
		case 1600009:
			if pool == nil || shared.Update1(c.Ctx(), pool, "player_bonus", "fake_rank", shared.NoFakeRank, "owner_id", p.PlayerID) {
				p.Bonus.FakeRank = shared.NoFakeRank
				extraPkts = append(extraPkts, InvItemDataAck(p), MyInfoBasicAck(p, p.Clan))
			} else {
				code = 0x80000000
			}
		case 1600187:
			if pool == nil || shared.Update1(c.Ctx(), pool, "player_bonus", "muzzle_color", 0, "owner_id", p.PlayerID) {
				p.Bonus.MuzzleColor = 0
				extraPkts = append(extraPkts, InvItemDataAck(p))
			} else {
				code = 0x80000000
			}
		case 1600205:
			if pool == nil || shared.Update1(c.Ctx(), pool, "player_bonus", "nick_border_color", 0, "owner_id", p.PlayerID) {
				p.Bonus.NickBorderColor = 0
				extraPkts = append(extraPkts, InvItemDataAck(p))
			} else {
				code = 0x80000000
			}
		case 1600006:
			code = 0x80000000
		case 1600010, 1600186:
			if p.Bonus.FakeNick != "" &&
				(pool == nil || (shared.Update1(c.Ctx(), pool, "accounts", "nickname", p.Bonus.FakeNick, "player_id", p.PlayerID) &&
					shared.Update1(c.Ctx(), pool, "player_bonus", "fake_nick", "", "owner_id", p.PlayerID))) {
				p.Nickname = p.Bonus.FakeNick
				p.Bonus.FakeNick = ""
				extraPkts = append(extraPkts, InvItemDataAck(p), MyInfoBasicAck(p, p.Clan))
			} else {
				code = 0x80000000
			}
		}
		if c.Mgr != nil && c.Mgr.Data != nil {
			if flag := c.Mgr.Data.Coupons[it.ID]; flag > 0 && (p.Effects&flag) == flag {
				p.Effects -= flag
				if pool != nil {
					shared.Update1(c.Ctx(), pool, "accounts", "coupon_effect", strconv.FormatUint(p.Effects, 10), "player_id", p.PlayerID)
				}
			}
		}
	} else if shared.GetItemCategory(it.ID) == shared.ItemCatCharacter {
		if pool != nil {
			shared.RemoveCharacter(c.Ctx(), pool, p, it.ID)
		}
	}

	if code == 1 && it != nil {
		mask := shared.CheckEquipedItems(p.Equipment, p.Inventory.Items, false)
		if mask > 0 && pool != nil {
			cols, vals := shared.EquipmentColumns(p.Equipment, mask)
			shared.UpdateDB(c.Ctx(), pool, "player_equipments", "owner_id", p.PlayerID, cols, vals)
		}
		if pool == nil || shared.DeleteDB(c.Ctx(), pool, "player_items", "object_id", []int64{it.ObjectID}, "owner_id", p.PlayerID) {
			c.removeInvItemLocked(it.ObjectID)
		} else {
			code = 0x80000000
		}
	}
	p.Mu.Unlock()

	for _, pkt := range extraPkts {
		c.sendPacket(pkt)
	}
	if code == 1 {
		if rm := roomOf(p); rm != nil {
			rm.Mu.Lock()
			rm.UpdateSlotsInfo()
			rm.Mu.Unlock()
		}
	}
	outOID := uint32(0)
	if code == 1 {
		outOID = uint32(objID)
	}
	c.sendPacket(pb.NewWriter(12).WriteH(1059).WriteD(code).WriteD(outOID).Bytes())
}

// ---- 1050: Single equip / emoticon / fallback to 1047 ----

func (c *GameClient) handleEquipItem(r *pb.Reader) {
	// Op 1050: D objectId, C slot (or Q objectId)
	objID, err := readObjectID(r)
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
	it := p.Inventory.GetItemByObject(objID)
	if it == nil {
		p.Mu.Unlock()
		c.sendPacket(changeEquipErrAck(0x80000000))
		return
	}
	k := shared.GetIDStatics(it.ID, 1)
	if k == 41 {
		wasDurable := it.Equip == shared.ItemEquipDurable
		ok := activateDurableItemLocked(c.Ctx(), pool, now, it, p, true)
		var pkts [][]byte
		if ok && wasDurable {
			pkts = append(pkts, itemAuthAckPacket(c.Ctx(), pool, now, 1, it, p))
		}
		if ok {
			slotIdx := -1
			already := false
			for i, cur := range p.Equipment.Emoticons {
				if cur == it.ID {
					already = true
					break
				}
				if cur == 0 && slotIdx < 0 {
					slotIdx = i
				}
			}
			if !already {
				if slotIdx < 0 {
					slotIdx = 0
				}
				p.Equipment.Emoticons[slotIdx] = it.ID
				if pool != nil {
					shared.Update1(c.Ctx(), pool, "player_equipments", fmt.Sprintf("emoticon_%d", slotIdx), it.ID, "owner_id", p.PlayerID)
				}
			}
			pkts = append(pkts, ChangeInventoryAck(p))
		}
		p.Mu.Unlock()
		for _, pkt := range pkts {
			c.sendPacket(pkt)
		}
		if ok {
			c.sendPacket(changeEquipErrAck(0))
		} else {
			c.sendPacket(changeEquipErrAck(0x80000000))
		}
		return
	}

	if !isActivatableEquipment(it.ID) {
		p.Mu.Unlock()
		c.runItemAuth(objID)
		return
	}

	wasDurable := it.Equip == shared.ItemEquipDurable
	ok := activateDurableItemLocked(c.Ctx(), pool, now, it, p, true)
	var pkts [][]byte
	if ok && wasDurable {
		pkts = append(pkts, itemAuthAckPacket(c.Ctx(), pool, now, 1, it, p))
		if k == 6 {
			if ch := p.Character.GetCharacter(it.ID); ch != nil {
				pkts = append(pkts, changeStateSlotAck(ch.Slot))
			}
		}
	}
	p.Mu.Unlock()

	if ok {
		if rm := roomOf(p); rm != nil {
			rm.Mu.Lock()
			if s := rm.GetSlot(p.SlotID); s != nil {
				s.Equipment = p.Equipment
			}
			rm.UpdateSlotsInfo()
			rm.Mu.Unlock()
		}
	}
	for _, pkt := range pkts {
		c.sendPacket(pkt)
	}
	if ok {
		c.sendPacket(changeEquipErrAck(0))
	} else {
		c.sendPacket(changeEquipErrAck(0x80000000))
	}
}

// ---- 1047: Item auth / activation ----

func (c *GameClient) handleItemAuth(r *pb.Reader) {
	objID, err := readObjectID(r)
	if err != nil {
		return
	}
	c.runItemAuth(objID)
}

func (c *GameClient) runItemAuth(objID int64) {
	p := c.Player
	if p == nil || c.IsLoading {
		return
	}
	now := c.Mgr.Cfg.Now()
	pool := c.dbPool()

	p.Mu.Lock()
	it := p.Inventory.GetItemByObject(objID)
	if it == nil {
		p.Mu.Unlock()
		c.sendPacket(itemAuthAckPacket(c.Ctx(), pool, now, 0x80000000, nil, p))
		return
	}
	if it.Category == shared.ItemCatCoupon && len(p.Inventory.Items) >= 1500 {
		p.Mu.Unlock()
		c.sendPacket(itemAuthAckPacket(c.Ctx(), pool, now, 0x80001029, nil, p))
		return
	}

	var prePkts [][]byte
	var errCode uint32 = 1
	id := it.ID

	switch {
	case id == 1800049:
		s := p.Statistic.ByKind(shared.StatSeason)
		if pool == nil || shared.UpdateDB(c.Ctx(), pool, "player_stat_seasons", "owner_id", p.PlayerID,
			[]string{"kills_count", "deaths_count", "headshots_count", "total_kills"},
			[]any{0, 0, s["headshotsCount"], s["totalKillsCount"]}) {
			s["killsCount"] = 0
			s["deathsCount"] = 0
			prePkts = append(prePkts, MyInfoRecordAck(p))
		} else {
			errCode = 0x80000000
		}

	case id == 1800048:
		s := p.Statistic.ByKind(shared.StatSeason)
		if pool == nil || shared.UpdateDB(c.Ctx(), pool, "player_stat_seasons", "owner_id", p.PlayerID,
			[]string{"matches", "match_wins", "match_loses", "match_draws", "total_matches"},
			[]any{0, 0, 0, 0, s["totalMatchesCount"]}) {
			s["matches"] = 0
			s["matchWins"] = 0
			s["matchLoses"] = 0
			s["matchDraws"] = 0
			prePkts = append(prePkts, MyInfoRecordAck(p))
		} else {
			errCode = 0x80000000
		}

	case id == 1800050:
		s := p.Statistic.ByKind(shared.StatSeason)
		if pool == nil || shared.Update1(c.Ctx(), pool, "player_stat_seasons", "escapes_count", 0, "owner_id", p.PlayerID) {
			s["escapesCount"] = 0
			prePkts = append(prePkts, MyInfoRecordAck(p))
		} else {
			errCode = 0x80000000
		}

	case id == 1800053 || id == 1800055 || id == 1800056:
		errCode = c.applyClanItemLocked(pool, p, id, &prePkts)

	case id >= 1800114 && id <= 1800118:
		amts := []int{500, 1000, 5000, 10000, 30000}
		amt := amts[id-1800114]
		if debitOrCreditMoney(c.Ctx(), pool, p, amt, 0, 0) {
			prePkts = append(prePkts, plusPointAck(amt, p.Gold))
		} else {
			errCode = 0x80000000
		}

	case id == 1801145:
		tagsOpts := []int{1, 2, 3, 4, 5, 10, 15, 25, 30}
		rr := rand.Intn(len(tagsOpts))
		if debitOrCreditMoney(c.Ctx(), pool, p, 0, 0, tagsOpts[rr]) {
			prePkts = append(prePkts, auth.PointCashAck(0, p.Cash, p.Gold, p.Tags), capsuleAck([]int{rr}, 1801145))
		} else {
			errCode = 0x80000000
		}

	case it.Category == shared.ItemCatCoupon && c.Mgr != nil && c.Mgr.Data != nil && c.Mgr.Data.RandomBoxes[id] != nil:
		var jackpotPkts [][]byte
		errCode = c.openRandomBoxLocked(pool, now, p, id, &prePkts, &jackpotPkts)
		if len(jackpotPkts) > 0 {
			p.Mu.Unlock()
			for _, jp := range jackpotPkts {
				c.Mgr.BroadcastAll(jp)
			}
			p.Mu.Lock()
		}

	default:
		k := shared.GetIDStatics(id, 1)
		sub := shared.GetIDStatics(id, 2)
		num := shared.GetIDStatics(id, 3)
		switch {
		case isActivatableEquipment(id):
			if it.Equip == shared.ItemEquipDurable {
				activateDurableItemLocked(c.Ctx(), pool, now, it, p, false)
				if k == 6 {
					if ch := p.Character.GetCharacter(it.ID); ch != nil {
						prePkts = append(prePkts, changeStateSlotAck(ch.Slot))
					}
				}
			} else {
				errCode = 0x80000000
			}
		case k == 16 && (shared.IsMaintenanceEffectItem(id) || (c.Mgr != nil && c.Mgr.Data != nil && c.Mgr.Data.Coupons[id] > 0)):
			if p.Bonus == nil {
				p.Bonus = shared.NewPlayerBonus()
			}
			beforeB, beforeFP := p.Bonus.Bonuses, p.Bonus.FreePass
			if it.Equip == shared.ItemEquipDurable {
				activateDurableItemLocked(c.Ctx(), pool, now, it, p, false)
			}
			shared.AddBonusesForEffect(p, id)
			if (p.Bonus.Bonuses != beforeB || p.Bonus.FreePass != beforeFP) && pool != nil {
				shared.UpdatePlayerBonus(c.Ctx(), pool, p.PlayerID, p.Bonus.Bonuses, p.Bonus.FreePass)
			}
			if c.Mgr != nil && c.Mgr.Data != nil {
				if flag := c.Mgr.Data.Coupons[id]; flag > 0 && (p.Effects&flag) != flag {
					p.Effects |= flag
					if pool != nil {
						shared.Update1(c.Ctx(), pool, "accounts", "coupon_effect", strconv.FormatUint(p.Effects, 10), "player_id", p.PlayerID)
					}
				}
			}
			prePkts = append(prePkts, InventoryGetInfoAck(1, p, []*shared.ItemsModel{it}))
			errCode = 1
		case k == 17:
			errCode = c.applyBuffCouponLocked(pool, now, p, it, &prePkts)
		case k == 20:
			gold := num*100 + sub*100000
			if debitOrCreditMoney(c.Ctx(), pool, p, gold, 0, 0) {
				prePkts = append(prePkts, plusPointAck(gold, p.Gold))
			} else {
				errCode = 0x80000000
			}
		case k == 37:
			exp := num*10 + sub*100000
			if !c.couponIncreaseBPLocked(exp) {
				errCode = 0x80000000
			}
		case k == 36:
			slots := 0
			if id == 3601005 {
				slots = 50
			}
			if slots <= 0 || p.InventoryPlus+slots > 400 || (pool != nil && !shared.Update1(c.Ctx(), pool, "accounts", "inventory_plus", p.InventoryPlus+slots, "player_id", p.PlayerID)) {
				errCode = 0x80000000
			} else if pool != nil && !shared.DeleteDB(c.Ctx(), pool, "player_items", "object_id", []int64{it.ObjectID}, "owner_id", p.PlayerID) {
				shared.Update1(c.Ctx(), pool, "accounts", "inventory_plus", p.InventoryPlus, "player_id", p.PlayerID)
				errCode = 0x80000000
			} else {
				p.InventoryPlus += slots
				c.removeInvItemLocked(it.ObjectID)
				it.ID = 0
				it.Count = 0
				prePkts = append(prePkts, maxUpgradeAck(0, p, slots), auth.AnnounceAck(fmt.Sprintf("Capacidade do inventário ampliada em %d espaços.", slots)))
			}
		case k == 18 && id != 1800047 && id != 1800051 && id != 1800052 && id != 1800085:
			errCode = c.openDefaultGachaBoxLocked(pool, now, p, id, &prePkts)
		default:
			errCode = 0x80000000
		}
	}

	ackPkt := itemAuthAckPacket(c.Ctx(), pool, now, errCode, it, p)
	p.Mu.Unlock()

	for _, pkt := range prePkts {
		c.sendPacket(pkt)
	}
	c.sendPacket(ackPkt)
}

func (c *GameClient) applyClanItemLocked(pool *pgxpool.Pool, p *shared.Account, id int, prePkts *[][]byte) uint32 {
	if p.ClanID <= 0 || pool == nil {
		return 0x80001056
	}
	cl, err := shared.QueryOneMap(c.Ctx(), pool, `SELECT id, owner_id, max_players, point FROM system_clan WHERE id=$1`, p.ClanID)
	if err != nil || cl == nil {
		return 0x80001056
	}
	isOwner := shared.AsInt64(cl["owner_id"]) == p.PlayerID
	switch id {
	case 1800053:
		if !isOwner {
			return 0x80000000
		}
		if _, err := pool.Exec(c.Ctx(), `UPDATE system_clan SET matches=0, match_wins=0, match_loses=0 WHERE id=$1`, p.ClanID); err != nil {
			return 0x80000000
		}
		*prePkts = append(*prePkts, pb.NewWriter(4).WriteH(909).Bytes())
		return 1
	case 1800055:
		if !isOwner {
			return 0x80001056
		}
		maxP := shared.AsInt(cl["max_players"])
		if maxP+50 > 250 || !shared.Update1(c.Ctx(), pool, "system_clan", "max_players", maxP+50, "id", p.ClanID) {
			return 0x80001056
		}
		*prePkts = append(*prePkts, pb.NewWriter(8).WriteH(873).WriteD(0).WriteC(uint8(maxP+50)).Bytes())
		return 1
	default: // 1800056
		if shared.AsInt(cl["point"]) == 1000 || !shared.Update1(c.Ctx(), pool, "system_clan", "point", 1000, "id", p.ClanID) {
			return 0x80001056
		}
		*prePkts = append(*prePkts, pb.NewWriter(4).WriteH(910).Bytes())
		return 1
	}
}

func addBonusesForEffect(p *shared.Account, itemID int) {
	shared.AddBonusesForEffect(p, itemID)
}

func (c *GameClient) applyBuffCouponLocked(pool *pgxpool.Pool, now time.Time, p *shared.Account, item *shared.ItemsModel, prePkts *[][]byte) uint32 {
	eff := 1600000 + shared.GetIDStatics(item.ID, 3)
	days := shared.GetIDStatics(item.ID, 2)
	var marker *shared.ItemsModel
	for _, x := range p.Inventory.Items {
		if x.ID == eff && x.Equip == shared.ItemEquipTemporary && x.ObjectID != item.ObjectID {
			marker = x
			break
		}
	}
	var flag uint64
	if c.Mgr != nil && c.Mgr.Data != nil {
		flag = c.Mgr.Data.Coupons[eff]
	}
	if flag > 0 && (p.Effects&flag) == flag && marker == nil {
		return 0x80000000
	}
	if marker == nil {
		beforeB, beforeFP := p.Bonus.Bonuses, p.Bonus.FreePass
		addBonusesForEffect(p, eff)
		if flag > 0 && (p.Effects&flag) != flag {
			p.Effects |= flag
			if pool != nil {
				shared.Update1(c.Ctx(), pool, "accounts", "coupon_effect", strconv.FormatUint(p.Effects, 10), "player_id", p.PlayerID)
			}
		}
		if (p.Bonus.Bonuses != beforeB || p.Bonus.FreePass != beforeFP) && pool != nil {
			shared.UpdatePlayerBonus(c.Ctx(), pool, p.PlayerID, p.Bonus.Bonuses, p.Bonus.FreePass)
		}
		model := shared.NewItemsModel(eff, item.Name+" [Active]", shared.ItemEquipTemporary, shared.NowNum(now.Add(time.Duration(days)*24*time.Hour), "yyMMddHHmm"))
		if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, model, p) {
			*prePkts = append(*prePkts, InventoryGetInfoAck(0, p, []*shared.ItemsModel{model}))
		}
	} else {
		base := shared.ConvertDate(strconv.FormatUint(uint64(marker.Count), 10), now.Location())
		marker.Count = shared.NowNum(base.Add(time.Duration(days)*24*time.Hour), "yyMMddHHmm")
		if pool != nil {
			_, _ = pool.Exec(c.Ctx(), `UPDATE player_items SET count=$1 WHERE object_id=$2 AND owner_id=$3`, marker.Count, marker.ObjectID, p.PlayerID)
		}
		*prePkts = append(*prePkts, InventoryGetInfoAck(1, p, []*shared.ItemsModel{marker}))
	}
	return 1
}

// ---- 1052: Inventory Use Item (13 cosmetic/consumable effects) ----

func (c *GameClient) handleUseItem(r *pb.Reader) {
	objID32, err := r.ReadSignedD()
	if err != nil {
		return
	}
	argLen, err := r.ReadC()
	if err != nil {
		return
	}
	buf, err := r.ReadB(int(argLen))
	if err != nil {
		return
	}
	p := c.Player
	if p == nil || c.IsLoading {
		return
	}
	objID := int64(objID32)
	now := c.Mgr.Cfg.Now()
	pool := c.dbPool()

	p.Mu.Lock()
	it := p.Inventory.GetItemByObject(objID)
	eff := 0
	if it != nil {
		eff = 1600000 + shared.GetIDStatics(it.ID, 3)
	}
	isCosmetic := it != nil && (it.ID > 1700000 || (shared.GetIDStatics(it.ID, 1) == 16 &&
		(eff == 1600187 || eff == 1600009 || eff == 1600205 || eff == 1600006 || eff == 1600010 || eff == 1600014)))
	switch eff {
	case 1600005, 1600006, 1600009, 1600010, 1600014, 1600047, 1600051, 1600052, 1600085, 1600187, 1600193, 1600205, 1600186:
	default:
		isCosmetic = false
	}
	if !isCosmetic {
		p.Mu.Unlock()
		c.runItemAuth(objID)
		return
	}

	exp := shared.NowNum(now.Add(time.Duration(shared.GetIDStatics(it.ID, 2))*24*time.Hour), "yyMMddHHmm")
	var u32 uint32
	if len(buf) >= 4 {
		u32 = binary.LittleEndian.Uint32(buf[:4])
	}
	arg := int(u32)
	if eff != 1600005 && eff != 1600052 && eff != 1600187 {
		if len(buf) > 0 {
			arg = int(buf[0])
		} else {
			arg = 0
		}
	}
	name := utf16Arg(buf)

	var prePkts [][]byte
	var roomPkts [][]byte
	var clanBroadcastID int
	var clanBroadcastPkts [][]byte
	var clanMarkUpdate *uint32
	var clanNameUpdate *string
	var clanNameColorUpdate *int
	var clanEffectUpdate *int
	var notifyClanChange bool
	var notifyFriends bool
	code := uint32(1)

	grantMarker := func(label string) {
		m := shared.NewItemsModel(eff, label+" [Active]", shared.ItemEquipTemporary, exp)
		if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p) {
			prePkts = append(prePkts, InventoryGetInfoAck(0, p, []*shared.ItemsModel{m}))
		}
	}

	switch eff {
	case 1600006:
		if pool == nil || shared.Update1(c.Ctx(), pool, "accounts", "nick_color", arg, "player_id", p.PlayerID) {
			p.NickColor = arg
			prePkts = append(prePkts, InvItemDataAck(p), MyInfoBasicAck(p, p.Clan))
			grantMarker("Name Color")
			roomPkts = append(roomPkts, pb.NewWriter(8).WriteH(3629).WriteD(uint32(p.SlotID)).WriteC(uint8(p.NickColor)).Bytes())
		} else {
			code = 0x80000000
		}
	case 1600009:
		if arg < 51 && p.Rank-10 <= arg && arg <= p.Rank+10 && (pool == nil || shared.Update1(c.Ctx(), pool, "player_bonus", "fake_rank", arg, "owner_id", p.PlayerID)) {
			p.Bonus.FakeRank = arg
			prePkts = append(prePkts, InvItemDataAck(p), MyInfoBasicAck(p, p.Clan))
			grantMarker("Fake Rank")
		} else {
			code = 0x80000000
		}
	case 1600014:
		if pool == nil || shared.Update1(c.Ctx(), pool, "player_bonus", "crosshair_color", arg, "owner_id", p.PlayerID) {
			p.Bonus.CrosshairColor = arg
			prePkts = append(prePkts, InvItemDataAck(p))
			grantMarker("Crosshair Color")
		} else {
			code = 0x80000000
		}
	case 1600187:
		if pool == nil || shared.Update1(c.Ctx(), pool, "player_bonus", "muzzle_color", arg, "owner_id", p.PlayerID) {
			p.Bonus.MuzzleColor = arg
			prePkts = append(prePkts, InvItemDataAck(p))
			grantMarker("Muzzle Color")
			roomPkts = append(roomPkts, pb.NewWriter(8).WriteH(3671).WriteD(uint32(p.SlotID)).WriteH(uint16(arg)).Bytes())
		} else {
			code = 0x80000000
		}
	case 1600205:
		if pool == nil || shared.Update1(c.Ctx(), pool, "player_bonus", "nick_border_color", arg, "owner_id", p.PlayerID) {
			p.Bonus.NickBorderColor = arg
			prePkts = append(prePkts, InvItemDataAck(p))
			grantMarker("Nick Border Color")
			roomPkts = append(roomPkts, pb.NewWriter(8).WriteH(3639).WriteD(uint32(p.SlotID)).WriteC(uint8(arg)).Bytes())
		} else {
			code = 0x80000000
		}
	case 1600052:
		if p.ClanID > 0 && pool != nil {
			cl, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT owner_id FROM system_clan WHERE id=$1`, p.ClanID)
			cntRow, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT COUNT(*) AS n FROM system_clan WHERE logo=$1`, int64(u32))
			if cl != nil && shared.AsInt64(cl["owner_id"]) == p.PlayerID && shared.AsInt(cntRow["n"]) == 0 &&
				shared.Update1(c.Ctx(), pool, "system_clan", "logo", int64(u32), "id", p.ClanID) {
				v := u32
				clanMarkUpdate = &v
				clanBroadcastID = p.ClanID
				clanBroadcastPkts = append(clanBroadcastPkts, pb.NewWriter(8).WriteH(867).WriteD(u32).Bytes())
			} else {
				code = 0x80000000
			}
		} else {
			code = 0x80000000
		}
	case 1600005:
		if p.ClanID > 0 && pool != nil {
			cl, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT owner_id FROM system_clan WHERE id=$1`, p.ClanID)
			if cl != nil && shared.AsInt64(cl["owner_id"]) == p.PlayerID && shared.Update1(c.Ctx(), pool, "system_clan", "name_color", arg, "id", p.ClanID) {
				v := arg
				clanNameColorUpdate = &v
				clanBroadcastID = p.ClanID
				p.Clan.NameColor = arg
				prePkts = append(prePkts, pb.NewWriter(8).WriteH(902).WriteC(uint8(arg)).Bytes(), MyInfoBasicAck(p, p.Clan))
			} else {
				code = 0x80000000
			}
		} else {
			code = 0x80000000
		}
	case 1600010, 1600186:
		rn := len([]rune(name))
		if rn < 4 || rn > 16 {
			code = 0x80000000
		} else {
			old := p.Nickname
			if pool == nil || (shared.Update1(c.Ctx(), pool, "player_bonus", "fake_nick", old, "owner_id", p.PlayerID) &&
				shared.Update1(c.Ctx(), pool, "accounts", "nickname", name, "player_id", p.PlayerID)) {
				p.Bonus.FakeNick = old
				p.Nickname = name
				prePkts = append(prePkts, InvItemDataAck(p), changeNickAck(name), MyInfoBasicAck(p, p.Clan))
				wRoom := pb.NewWriter(80).WriteH(3599).WriteD(uint32(p.SlotID))
				_ = auth.CSWriteU(wRoom, p.Nickname, 66)
				wRoom.WriteC(uint8(p.NickColor))
				roomPkts = append(roomPkts, wRoom.Bytes())
				grantMarker("Fake Nick")
			} else {
				code = 0x80000000
			}
		}
	case 1600047:
		rn := len([]rune(name))
		if rn < 4 || rn > 16 || p.Inventory.GetItem(1600010) != nil {
			code = 0x80000000
		} else {
			taken := false
			if pool != nil {
				row, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT COUNT(*) AS n FROM accounts WHERE nickname=$1`, name)
				taken = row != nil && shared.AsInt(row["n"]) > 0
			}
			if taken {
				code = 0x80000113
			} else if pool == nil || shared.Update1(c.Ctx(), pool, "accounts", "nickname", name, "player_id", p.PlayerID) {
				old := p.Nickname
				if pool != nil {
					_, _ = pool.Exec(c.Ctx(), `INSERT INTO base_nick_history(owner_id, old_nick, new_nick, change_date, motive) VALUES($1, $2, $3, $4, $5)`,
						p.PlayerID, old, name, shared.NowNum64(now, "yyMMddHHmm"), "Nickname changed (Item)")
				}
				p.Nickname = name
				prePkts = append(prePkts, changeNickAck(name), MyInfoBasicAck(p, p.Clan))
				wRoom := pb.NewWriter(80).WriteH(3599).WriteD(uint32(p.SlotID))
				_ = auth.CSWriteU(wRoom, p.Nickname, 66)
				wRoom.WriteC(uint8(p.NickColor))
				roomPkts = append(roomPkts, wRoom.Bytes())
				notifyClanChange = p.ClanID > 0
				notifyFriends = true
			} else {
				code = 0x80000000
			}
		}
	case 1600051:
		rn := len([]rune(name))
		if p.ClanID > 0 && pool != nil && rn > 0 && rn <= 16 {
			cl, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT owner_id FROM system_clan WHERE id=$1`, p.ClanID)
			cntRow, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT COUNT(*) AS n FROM system_clan WHERE name=$1`, name)
			if cl != nil && shared.AsInt64(cl["owner_id"]) == p.PlayerID && shared.AsInt(cntRow["n"]) == 0 &&
				shared.Update1(c.Ctx(), pool, "system_clan", "name", name, "id", p.ClanID) {
				v := name
				clanNameUpdate = &v
				clanBroadcastID = p.ClanID
				wClan := pb.NewWriter(40).WriteH(864)
				_ = auth.CSWriteU(wClan, name, 34)
				clanBroadcastPkts = append(clanBroadcastPkts, wClan.Bytes())
			} else {
				code = 0x80000000
			}
		} else {
			code = 0x80000000
		}
	case 1600085:
		rm := roomOf(p)
		if rm == nil {
			code = 0x80000000
		} else {
			rm.Mu.Lock()
			s := rm.GetSlot(arg)
			var target *shared.Account
			if s != nil && s.PlayerID > 0 {
				target = rm.Svc.GetAccount(s.PlayerID)
			}
			var userItemPkt []byte
			if target != nil {
				userItemPkt = buildRoomUserItemAck(rm, target)
			}
			rm.Mu.Unlock()
			if len(userItemPkt) > 0 {
				prePkts = append(prePkts, userItemPkt)
			} else {
				code = 0x80000000
			}
		}
	case 1600193:
		if p.ClanID > 0 && pool != nil {
			cl, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT owner_id FROM system_clan WHERE id=$1`, p.ClanID)
			if cl != nil && shared.AsInt64(cl["owner_id"]) == p.PlayerID && shared.Update1(c.Ctx(), pool, "system_clan", "effects", arg, "id", p.ClanID) {
				v := arg
				clanEffectUpdate = &v
				clanBroadcastID = p.ClanID
				p.Clan.Effect = arg
				clanBroadcastPkts = append(clanBroadcastPkts, pb.NewWriter(8).WriteH(982).WriteC(uint8(arg)).Bytes())
				prePkts = append(prePkts, MyInfoBasicAck(p, p.Clan))
			} else {
				code = 0x80000000
			}
		} else {
			code = 0x80000000
		}
	default:
		code = 0x80000000
	}

	ackPkt := itemAuthAckPacket(c.Ctx(), pool, now, code, it, p)
	p.Mu.Unlock()

	if clanBroadcastID > 0 && c.Mgr != nil {
		for _, m := range c.Mgr.ClanOnlineMembers(clanBroadcastID) {
			m.Mu.Lock()
			if clanMarkUpdate != nil {
				m.Clan.Logo = *clanMarkUpdate
			}
			if clanNameUpdate != nil {
				m.Clan.Name = *clanNameUpdate
			}
			if clanNameColorUpdate != nil {
				m.Clan.NameColor = *clanNameColorUpdate
			}
			if clanEffectUpdate != nil {
				m.Clan.Effect = *clanEffectUpdate
			}
			m.Mu.Unlock()
			for _, cpkt := range clanBroadcastPkts {
				c.Mgr.SendAccount(m, cpkt)
			}
		}
	}
	if len(roomPkts) > 0 {
		if rm := roomOf(p); rm != nil {
			rm.Mu.Lock()
			all := rm.GetAllPlayers(-1, -1, -1)
			for _, rp := range roomPkts {
				rm.SendToPlayers(rp, all)
			}
			rm.UpdateSlotsInfo()
			rm.Mu.Unlock()
		}
	}
	if notifyClanChange && c.Mgr != nil {
		c.Mgr.UpdateClanOnlineStatus(p, true)
	}
	if notifyFriends && c.Mgr != nil {
		c.Mgr.SyncPlayerToFriends(p)
	}
	for _, pkt := range prePkts {
		c.sendPacket(pkt)
	}
	c.sendPacket(ackPkt)
}

func changeNickAck(nick string) []byte {
	rn := auth.UTF16Len(nick)
	w := pb.NewWriter(8 + rn*2).WriteH(1836).WriteC(uint8(rn))
	w.WriteU(nick, rn*2)
	return w.Bytes()
}

func buildRoomUserItemAck(rm *RoomModel, t *shared.Account) []byte {
	t.Mu.Lock()
	defer t.Mu.Unlock()
	e := t.Equipment
	inv := t.Inventory
	ts := rm.GetSlot(t.SlotID)
	chara := e.CharaRedID
	if ts != nil && rm.ValidateTeam(ts.Team, ts.Team) != TeamFR {
		chara = e.CharaBlueID
	}
	w := pb.NewWriter(256).WriteH(3647).WriteH(0).WriteB(auth.EquipmentDataChara(inv, e.AccessoryID)).WriteH(0)
	w.WriteC(3).
		WriteB(auth.EquipmentDataChara(inv, e.DinoItem)).
		WriteB(auth.EquipmentDataChara(inv, e.SprayID)).
		WriteB(auth.EquipmentDataChara(inv, e.NameCardID))
	for _, b := range auth.CharaBlock(t, chara) {
		w.WriteB(b)
	}
	return w.Bytes()
}

// ---- 1045 / 1048: Buy & Gift goods ----

func parseCartItems(r *pb.Reader) ([]cartItem, bool) {
	cnt, err := r.ReadC()
	if err != nil || int(cnt) == 0 || int(cnt) > 10 {
		return nil, false
	}
	cart := make([]cartItem, 0, int(cnt))
	for i := 0; i < int(cnt); i++ {
		if _, e := r.ReadC(); e != nil {
			return nil, false
		}
		gid, e1 := r.ReadD()
		bt, e2 := r.ReadC()
		if _, e3 := r.ReadC(); e3 != nil {
			return nil, false
		}
		if _, e4 := r.ReadQ(); e4 != nil {
			return nil, false
		}
		if e1 != nil || e2 != nil {
			return nil, false
		}
		cart = append(cart, cartItem{goodID: int(gid), buyType: int(bt)})
	}
	return cart, true
}

func (c *GameClient) handleBuyGoods(r *pb.Reader) {
	// Op 1045: C n, n * { C, D goodId, C buyType, C, Q }
	cart, ok := parseCartItems(r)
	if !ok {
		return
	}
	c.executeBuyCart(cart)
}

func (c *GameClient) executeBuyCart(cart []cartItem) {
	p := c.Player
	if p == nil || c.IsLoading || len(cart) == 0 {
		return
	}
	now := c.Mgr.Cfg.Now()
	pool := c.dbPool()
	p.Mu.Lock()
	if len(p.Inventory.Items) >= 1500 {
		failAck := GoodsBuyAck(0, nil, p, 0x800010b9, now)
		p.Mu.Unlock()
		c.sendPacket(failAck)
		return
	}
	buyGoods, totalGold, totalCash, ok := resolveCartGoods(c.Mgr.Shop, cart)
	if !ok {
		failAck := GoodsBuyAck(0, nil, p, 0x80001017, now)
		p.Mu.Unlock()
		c.sendPacket(failAck)
		return
	}
	if totalGold > p.Gold || totalCash > p.Cash {
		failAck := GoodsBuyAck(0, nil, p, 0x80001018, now)
		p.Mu.Unlock()
		c.sendPacket(failAck)
		return
	}
	if totalGold > 0 || totalCash > 0 {
		if !debitOrCreditMoney(c.Ctx(), pool, p, -totalGold, -totalCash, 0) {
			errCode := uint32(0x80001019)
			if totalGold > p.Gold || totalCash > p.Cash {
				errCode = 0x80001018
			}
			failAck := GoodsBuyAck(0, nil, p, errCode, now)
			p.Mu.Unlock()
			c.sendPacket(failAck)
			return
		}
	}

	var outPkts [][]byte
	for _, g := range buyGoods {
		if g.Item == nil {
			continue
		}
		model := g.Item.Clone()
		if g.Item.ID/100000 == 6 && p.Character.GetCharacter(g.Item.ID) == nil {
			if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, model, p) {
				outPkts = append(outPkts, InventoryGetInfoAck(0, p, []*shared.ItemsModel{model}))
				if ch := createCharacterWithPool(c.Ctx(), pool, now, p, model, model.Name); ch != nil {
					outPkts = append(outPkts, CreateCharaAck(0, 3, ch, p))
				}
			}
		} else if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, model, p) {
			outPkts = append(outPkts, InventoryGetInfoAck(0, p, []*shared.ItemsModel{model}))
		}
	}
	buyAck := GoodsBuyAck(1, buyGoods, p, 0, now)
	p.Mu.Unlock()

	for _, pkt := range outPkts {
		c.sendPacket(pkt)
	}
	c.sendPacket(buyAck)
}

func (c *GameClient) handleGoodsGift(r *pb.Reader) {
	// Op 1048: cart, C textLen, U text, C nickLen, U nick -> 1049 + 1061
	cart, ok := parseCartItems(r)
	if !ok {
		return
	}
	tLen, e1 := r.ReadC()
	if e1 != nil {
		return
	}
	text, _ := r.ReadU(int(tLen) * 2)
	nLen, e2 := r.ReadC()
	if e2 != nil {
		return
	}
	nick, _ := r.ReadU(int(nLen) * 2)
	nick = strings.TrimSpace(nick)
	text = CleanChatText(text)
	p := c.Player
	if p == nil || c.IsLoading {
		return
	}
	if nick == "" || strings.EqualFold(nick, p.Nickname) {
		c.executeBuyCart(cart)
		return
	}

	now := c.Mgr.Cfg.Now()
	pool := c.dbPool()
	fail := func(code uint32) {
		c.sendPacket(GoodsBuyAck(0, nil, p, code, now))
	}

	pid, to, okNick := c.Mgr.findRealAccountByNick(c.Ctx(), nick)
	if !okNick || pid <= 0 || pid == p.PlayerID {
		fail(0x80001019)
		return
	}
	if to != nil {
		to.Mu.Lock()
		toInvCount := len(to.Inventory.Items)
		to.Mu.Unlock()
		if toInvCount >= 1500 {
			fail(0x800010b9)
			return
		}
	} else {
		if pool != nil {
			invRow, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT COUNT(*) AS n FROM player_items WHERE owner_id=$1`, pid)
			if invRow != nil && shared.AsInt(invRow["n"]) >= 1500 {
				fail(0x800010b9)
				return
			}
		}
		to = &shared.Account{PlayerID: pid, Nickname: nick}
	}
	if pool != nil {
		row, _ := shared.QueryOneMap(c.Ctx(), pool, `SELECT COUNT(*) AS n FROM player_messages WHERE owner_id=$1`, pid)
		if row != nil && shared.AsInt(row["n"]) >= 100 {
			fail(0x800010b9)
			return
		}
	}

	buyGoods, totalGold, totalCash, ok := resolveCartGoods(c.Mgr.Shop, cart)
	if !ok {
		fail(0x80001017)
		return
	}
	for _, g := range buyGoods {
		if g.Tag == shared.ItemTagEvent && g.Item != nil && shared.GetIDStatics(g.Item.ID, 1) == 37 {
			fail(0x80001019)
			return
		}
	}

	p.Mu.Lock()
	if totalGold > p.Gold || totalCash > p.Cash {
		p.Mu.Unlock()
		fail(0x80001018)
		return
	}
	if totalGold > 0 || totalCash > 0 {
		if !debitOrCreditMoney(c.Ctx(), pool, p, -totalGold, -totalCash, 0) {
			errCode := uint32(0x80001019)
			if totalGold > p.Gold || totalCash > p.Cash {
				errCode = 0x80001018
			}
			p.Mu.Unlock()
			fail(errCode)
			return
		}
	}
	giftAck := GoodsBuyAck(0, nil, nil, 0, now) // placeholder overridden below
	_ = giftAck
	p.Mu.Unlock()

	sentAll := true
	for _, g := range buyGoods {
		okNote := c.Mgr.CreateNote(c.Ctx(), to, NoteEntry{
			SenderID:   int64(g.ID),
			SenderName: p.Nickname,
			Type:       2,
			Text:       text,
			Days:       15,
		})
		if !okNote {
			sentAll = false
		}
	}
	if !sentAll {
		p.Mu.Lock()
		debitOrCreditMoney(c.Ctx(), pool, p, totalGold, totalCash, 0)
		p.Mu.Unlock()
		fail(0x80000000)
		return
	}

	p.Mu.Lock()
	ack := GoodsGiftAck(buyGoods, p, now)
	pc := auth.PointCashAck(0, p.Cash, p.Gold, p.Tags)
	p.Mu.Unlock()
	c.sendPacket(ack)
	c.sendPacket(pc)
}

func (c *GameClient) handleAuthGift(r *pb.Reader) {
	// Op 1056: D objectId of gift note -> atomic DELETE RETURNING sender_id -> 1057 + 3334
	id, err := r.ReadD()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil || c.IsLoading || c.Mgr == nil || c.Mgr.Shop == nil {
		return
	}
	pool := c.dbPool()
	now := c.Mgr.Cfg.Now()

	p.Mu.Lock()
	if len(p.Inventory.Items) >= 1500 {
		p.Mu.Unlock()
		c.sendPacket(pb.NewWriter(8).WriteH(1057).WriteD(0x800010b9).Bytes())
		return
	}
	p.Mu.Unlock()

	if pool == nil {
		c.sendPacket(GiftAuthAck(0x80000000, nil))
		return
	}
	var senderID int64
	qErr := pool.QueryRow(c.Ctx(),
		`SELECT sender_id FROM player_messages WHERE object_id=$1 AND owner_id=$2 AND type=2`,
		int64(id), p.PlayerID).Scan(&senderID)
	if qErr != nil || senderID <= 0 {
		c.sendPacket(GiftAuthAck(0x80000000, nil))
		return
	}
	good := c.Mgr.Shop.GetGood(int(senderID))
	if good == nil || good.Item == nil {
		c.sendPacket(GiftAuthAck(0x80000000, nil))
		return
	}

	p.Mu.Lock()
	model := good.Item.Clone()
	var pkts [][]byte
	created := false
	if good.Item.ID/100000 == 6 && p.Character.GetCharacter(good.Item.ID) == nil {
		if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, model, p) {
			created = true
			pkts = append(pkts, InventoryGetInfoAck(0, p, []*shared.ItemsModel{model}))
			if ch := createCharacterWithPool(c.Ctx(), pool, now, p, model, model.Name); ch != nil {
				pkts = append(pkts, CreateCharaAck(0, 3, ch, p))
			}
		}
	} else if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, model, p) {
		created = true
		pkts = append(pkts, InventoryGetInfoAck(0, p, []*shared.ItemsModel{model}))
	}
	if !created {
		p.Mu.Unlock()
		c.sendPacket(GiftAuthAck(0x80000000, nil))
		return
	}
	if _, delErr := pool.Exec(c.Ctx(), `DELETE FROM player_messages WHERE object_id=$1 AND owner_id=$2 AND type=2`, int64(id), p.PlayerID); delErr != nil && c.Mgr.Logger != nil {
		c.Mgr.Logger.Printf("[shop] handleAuthGift delete note %d failed: %v", id, delErr)
	}
	giftAck := GiftAuthAck(1, []*shared.ItemsModel{model})
	p.Mu.Unlock()

	for _, pkt := range pkts {
		c.sendPacket(pkt)
	}
	c.sendPacket(giftAck)
}

// ---- 8453 / 8454: Buy Season Pass ----

func (c *GameClient) handleBuySeasonPass(r *pb.Reader) {
	p := c.Player
	if p == nil || c.IsLoading {
		return
	}
	errCode := c.HandleBuySeasonPass()
	p.Mu.Lock()
	ack := BuySeasonPassAck(errCode, c.Mgr.Data, p)
	pt := auth.PointCashAck(0, p.Cash, p.Gold, p.Tags)
	info := auth.SeasonChallengeInfoAck(c.Mgr.Data, p)
	p.Mu.Unlock()

	c.sendPacket(ack)
	if errCode == 0 {
		c.sendPacket(pt)
		c.sendPacket(info)
	}
}

// ---- RandomBox open + catalog (2500 -> 2501) ----

func jackpotAck(nick string, boxID, index int) []byte {
	rn := auth.UTF16Len(nick)
	w := pb.NewWriter(32 + rn*2).WriteH(1073).WriteH(0).WriteC(uint8(index)).WriteD(uint32(boxID)).WriteC(uint8(rn))
	w.WriteU(nick, rn*2)
	return w.Bytes()
}

func (c *GameClient) openRandomBoxLocked(pool *pgxpool.Pool, now time.Time, p *shared.Account, boxID int, prePkts, jackpotPkts *[][]byte) uint32 {
	box := c.Mgr.Data.RandomBoxes[boxID]
	if box == nil || len(box.Items) == 0 {
		return 0x80000000
	}
	pct := 1 + rand.Intn(100)
	if pct < box.MinPercent {
		pct = box.MinPercent
	}
	var cand []shared.RandomBoxItem
	for _, bi := range box.Items {
		if pct <= bi.Percent {
			cand = append(cand, bi)
		}
	}
	if len(cand) == 0 {
		cand = box.Items
	}
	chosen := cand[rand.Intn(len(cand))]
	var rewards []shared.RandomBoxItem
	for _, bi := range box.Items {
		if bi.Index == chosen.Index {
			rewards = append(rewards, bi)
		}
	}
	if len(rewards) == 0 {
		rewards = []shared.RandomBoxItem{chosen}
	}

	var won []int
	var models []*shared.ItemsModel
	code := uint32(1)
	for _, rw := range rewards {
		if g := c.Mgr.Shop.GetGood(rw.GoodsID); g != nil && g.Item != nil {
			models = append(models, g.Item.Clone())
			for pos, bi := range box.Items {
				if bi == rw {
					won = append(won, pos)
					break
				}
			}
		} else if rw.Index > 0 && debitOrCreditMoney(c.Ctx(), pool, p, rw.Index, 0, 0) {
			*prePkts = append(*prePkts, plusPointAck(rw.Index, p.Gold))
		} else {
			code = 0x80000000
			break
		}
		if rw.Special {
			*jackpotPkts = append(*jackpotPkts, jackpotAck(p.Nickname, boxID, chosen.Index))
		}
	}
	if len(won) > 20 {
		won = won[:20]
	}
	*prePkts = append(*prePkts, capsuleAck(won, boxID))
	if len(models) > 0 {
		for _, m := range models {
			createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p)
		}
		*prePkts = append(*prePkts, InventoryGetInfoAck(0, p, models))
	}
	return code
}

var defaultGachaGoodsPool = []int{
	10627112, // M1887 PBIC2024 Neon
	10362306, // AUG A3 Cyberpunk Deluxe
	10354312, // AUG A3 EvosGalaxy
	10380906, // AUG A3 PBIC2023
	10407806, // P90 Neon (Limited)
	10505206, // Cheytac M200 GRS
	10554806, // Tactilite T2 PBIC2023
	10602606, // M1887 W GRS
	10633204, // Zombie Slayer PBNC2026 XVI
	20207104, // Glock 18 G.
	30149804, // FangBlade PBNC2026 XVI
	10306304, // AUG A3 E-Sport
	10503004, // Cheytac M200
}

func (c *GameClient) openDefaultGachaBoxLocked(pool *pgxpool.Pool, now time.Time, p *shared.Account, boxID int, prePkts *[][]byte) uint32 {
	var models []*shared.ItemsModel
	if c.Mgr != nil && c.Mgr.Shop != nil {
		var valid []*shared.ItemsModel
		for _, gid := range defaultGachaGoodsPool {
			if g := c.Mgr.Shop.GetGood(gid); g != nil && g.Item != nil {
				valid = append(valid, g.Item.Clone())
			}
		}
		if len(valid) > 0 {
			models = append(models, valid[rand.Intn(len(valid))])
		}
	}
	if len(models) > 0 {
		for _, m := range models {
			createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, m, p)
		}
		*prePkts = append(*prePkts, capsuleAck([]int{0}, boxID), InventoryGetInfoAck(0, p, models))
		return 1
	}
	bonus := 5000 + rand.Intn(10001)
	if debitOrCreditMoney(c.Ctx(), pool, p, bonus, 0, 0) {
		*prePkts = append(*prePkts, capsuleAck([]int{0}, boxID), plusPointAck(bonus, p.Gold))
		return 1
	}
	return 0x80000000
}

func (c *GameClient) handleRandomBoxList(r *pb.Reader) {
	// Op 2500: C count, S[33] hash -> 2501 zlib chunks
	_, _ = r.ReadC()
	_, _ = r.ReadS(33)
	p := c.Player
	if p == nil {
		return
	}
	if c.Mgr != nil && c.Mgr.Shop != nil {
		c.Mgr.Shop.Mu.RLock()
		ver := c.Mgr.Shop.CatalogVersion
		c.Mgr.Shop.Mu.RUnlock()
		if !p.LoadedShop || p.ShopCatalogVer != ver {
			p.LoadedShop = true
			p.ShopCatalogVer = ver
			for _, b := range FullCatalog(c.Mgr.Shop, p, true) {
				c.sendPacket(b)
			}
		}
	}
	var raw []byte
	if c.Mgr != nil && c.Mgr.Data != nil {
		c.Mgr.Data.Mu.RLock()
		raw = c.Mgr.Data.RandomBoxRaw
		c.Mgr.Data.Mu.RUnlock()
	}
	if len(raw) == 0 {
		c.sendPacket(pb.NewWriter(16).WriteH(2501).WriteD(0).WriteD(0).WriteD(0).Bytes())
		return
	}
	packed := shared.ZlibCompress(raw)
	if len(packed) == 0 {
		c.sendPacket(pb.NewWriter(16).WriteH(2501).WriteD(0).WriteD(0).WriteD(0).Bytes())
		return
	}
	for off := 0; off < len(packed); off += 8000 {
		end := off + 8000
		if end > len(packed) {
			end = len(packed)
		}
		chunk := packed[off:end]
		c.sendPacket(pb.NewWriter(len(chunk)+16).WriteH(2501).WriteD(uint32(len(packed))).WriteD(uint32(off)).WriteD(uint32(len(chunk))).WriteB(chunk).Bytes())
	}
}

// ---- 3333: Upgrade inventory slots (+100, 10000 cash) ----

func (c *GameClient) handleInventoryUpgrade() {
	p := c.Player
	if p == nil || c.IsLoading {
		return
	}
	pool := c.dbPool()
	p.Mu.Lock()
	if p.InventoryPlus+100 > 400 {
		p.Mu.Unlock()
		c.sendPacket(maxUpgradeAck(0xfffffffe, nil, 0))
		return
	}
	if p.Cash < 10000 {
		p.Mu.Unlock()
		c.sendPacket(maxUpgradeAck(0x80002760, nil, 0))
		return
	}
	if !debitOrCreditMoney(c.Ctx(), pool, p, 0, -10000, 0) {
		errCode := uint32(0xffffffff)
		if p.Cash < 10000 {
			errCode = 0x80002760
		}
		p.Mu.Unlock()
		c.sendPacket(maxUpgradeAck(errCode, nil, 0))
		return
	}
	if pool == nil || shared.Update1(c.Ctx(), pool, "accounts", "inventory_plus", p.InventoryPlus+100, "player_id", p.PlayerID) {
		p.InventoryPlus += 100
		ack := maxUpgradeAck(0, p, 100)
		p.Mu.Unlock()
		c.sendPacket(ack)
		c.sendPacket(auth.AnnounceAck("Capacidade do inventário ampliada em 100 espaços."))
		return
	}
	debitOrCreditMoney(c.Ctx(), pool, p, 0, 10000, 0)
	p.Mu.Unlock()
	c.sendPacket(maxUpgradeAck(0xffffffff, nil, 0))
}

// ---- 1076: Repair item batch -> 1084 ----

func (c *GameClient) handleRepairItem(r *pb.Reader) {
	// Op 1076: C n, n * D objectId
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
	if p == nil || c.IsLoading || len(ids) == 0 {
		return
	}
	pool := c.dbPool()

	p.Mu.Lock()
	var list []*shared.ItemsModel
	type fixPair struct {
		it  *shared.ItemsModel
		qty uint32
	}
	var fixes []fixPair
	totalGold, totalCash := 0, 0
	var errCode uint32

	for _, oid := range ids {
		it := p.Inventory.GetItemByObject(oid)
		if it == nil {
			errCode = 0x80000110
			continue
		}
		list = append(list, it)
		var rep *shared.ItemsRepair
		if c.Mgr != nil && c.Mgr.Shop != nil {
			c.Mgr.Shop.Mu.RLock()
			for i := range c.Mgr.Shop.Repairs {
				if c.Mgr.Shop.Repairs[i].ID == it.ID {
					cp := c.Mgr.Shop.Repairs[i]
					rep = &cp
					break
				}
			}
			c.Mgr.Shop.Mu.RUnlock()
		}
		if rep == nil {
			errCode = 0x80000110
			continue
		}
		dmg := int(rep.Quantity) - int(it.Count)
		if dmg < 0 {
			dmg = 0
		}
		okCost := false
		if rep.Point <= rep.Cash {
			cost := (rep.Cash * dmg) / 100
			if rep.Cash > rep.Point && p.Cash >= totalCash+cost {
				totalCash += cost
				okCost = true
			}
		} else {
			cost := (rep.Point * dmg) / 100
			if p.Gold >= totalGold+cost {
				totalGold += cost
				okCost = true
			}
		}
		if !okCost {
			errCode = 0x80000110
			continue
		}
		fixes = append(fixes, fixPair{it: it, qty: rep.Quantity})
		errCode = 1
	}
	if len(list) == 0 {
		p.Mu.Unlock()
		return
	}

	var invPkt []byte
	if errCode == 1 && len(fixes) > 0 {
		if debitOrCreditMoney(c.Ctx(), pool, p, -totalGold, -totalCash, 0) {
			for _, fp := range fixes {
				fp.it.Count = fp.qty
				if pool != nil {
					_, _ = pool.Exec(c.Ctx(), `UPDATE player_items SET count=$1 WHERE owner_id=$2 AND id=$3`, fp.it.Count, p.PlayerID, fp.it.ID)
				}
			}
			invPkt = InventoryGetInfoAck(2, p, list)
		} else {
			errCode = 0x80000110
		}
	}
	w := pb.NewWriter(64).WriteH(1084).WriteH(0)
	if errCode == 1 {
		w.WriteC(uint8(len(list)))
		for _, it := range list {
			w.WriteD(uint32(it.ObjectID)).WriteD(uint32(it.ID))
		}
		w.WriteD(uint32(p.Cash)).WriteD(uint32(p.Gold))
	} else {
		w.WriteD(errCode)
	}
	p.Mu.Unlock()

	if len(invPkt) > 0 {
		c.sendPacket(invPkt)
	}
	c.sendPacket(w.Bytes())
}

// ---- Shared inventory/money helpers ----

type cartItem struct {
	goodID  int
	buyType int
}

func (m *Manager) dbPool() *pgxpool.Pool {
	if m != nil && m.DB != nil {
		return m.DB.Pool
	}
	return nil
}

func (c *GameClient) dbPool() *pgxpool.Pool {
	return c.Mgr.dbPool()
}

func resolveCartGoods(shop *shared.ShopStore, cart []cartItem) ([]*shared.GoodsItem, int, int, bool) {
	if shop == nil || len(cart) == 0 {
		return nil, 0, 0, false
	}
	shop.Mu.RLock()
	defer shop.Mu.RUnlock()

	found := make(map[int]bool, len(cart))
	goods := make([]*shared.GoodsItem, 0, len(cart))
	totalGold, totalCash := 0, 0

	pass := func(list []*shared.GoodsItem) bool {
		for _, g := range list {
			if g.Visibility == 4 {
				continue
			}
			for _, ci := range cart {
				if ci.goodID != g.ID || found[g.ID] {
					continue
				}
				if ci.buyType == 2 && g.PriceGold > 1 {
					totalGold += g.PriceGold
				} else if ci.buyType == 1 && g.PriceCash > 1 {
					totalCash += g.PriceCash
				} else if g.PriceCash > 1 {
					totalCash += g.PriceCash
				} else if g.PriceGold > 1 {
					totalGold += g.PriceGold
				} else {
					return false
				}
				goods = append(goods, g)
				found[g.ID] = true
			}
		}
		return true
	}

	if !pass(shop.Buyable) {
		return nil, 0, 0, false
	}
	if len(found) < len(cart) && !pass(shop.All) {
		return nil, 0, 0, false
	}
	if len(found) != len(cart) {
		return nil, 0, 0, false
	}
	return goods, totalGold, totalCash, true
}

func debitOrCreditMoney(ctx context.Context, pool *pgxpool.Pool, p *shared.Account, gold, cash, tags int) bool {
	if pool != nil {
		return shared.AddMoney(ctx, pool, p, gold, cash, tags)
	}
	if p.Gold+gold < 0 || p.Cash+cash < 0 || p.Tags+tags < 0 {
		return false
	}
	p.Gold += gold
	p.Cash += cash
	p.Tags += tags
	return true
}

func createItemModel(ctx context.Context, pool *pgxpool.Pool, shop *shared.ShopStore, now time.Time, model *shared.ItemsModel, p *shared.Account) bool {
	if pool != nil {
		return shared.TryCreateItem(ctx, pool, shop, now, model, p)
	}
	ex := p.Inventory.GetItem(model.ID)
	if ex == nil {
		var maxOID int64 = 999
		for _, cur := range p.Inventory.Items {
			if cur.ObjectID > maxOID {
				maxOID = cur.ObjectID
			}
		}
		model.ObjectID = maxOID + 1
		p.Inventory.Items = append(p.Inventory.Items, model)
		return true
	}
	model.ObjectID = ex.ObjectID
	loc := now.Location()
	if ex.Equip == shared.ItemEquipPermanent {
		model.Equip = ex.Equip
		model.Count = ex.Count
		return true
	}
	if ex.Equip == shared.ItemEquipDurable {
		if shop != nil && shop.IsRepairable(model.ID) {
			model.Count = 100
		} else {
			model.Count = model.Count + ex.Count
		}
	} else if ex.Equip == shared.ItemEquipTemporary {
		exact := shared.ConvertDate(strconv.FormatUint(uint64(ex.Count), 10), loc)
		if exact.Before(now) {
			exact = now
		}
		var nextTime time.Time
		if model.Category == shared.ItemCatCoupon {
			ts := shared.ConvertDate(strconv.FormatUint(uint64(model.Count), 10), loc).Sub(now)
			nextTime = exact.Add(ts)
		} else {
			nextTime = exact.Add(time.Duration(model.Count) * time.Second)
		}
		model.Count = shared.NowNum(nextTime, "yyMMddHHmm")
		model.Equip = shared.ItemEquipTemporary
	}
	ex.Equip = model.Equip
	ex.Count = model.Count
	return true
}

func createCharacterWithPool(ctx context.Context, pool *pgxpool.Pool, now time.Time, p *shared.Account, model *shared.ItemsModel, name string) *shared.CharacterModel {
	if pool != nil {
		return shared.CreateCharacter(ctx, pool, now, p, &shared.ItemsModel{
			ID:       model.ID,
			ObjectID: model.ObjectID,
			Name:     name,
		})
	}
	ch := &shared.CharacterModel{
		ObjectID:   model.ObjectID,
		ID:         model.ID,
		Name:       name,
		Slot:       p.NextCharaSlot(),
		CreateDate: shared.NowNum(now, "yyMMddHHmm"),
		PlayTime:   0,
	}
	p.Character.Characters = append(p.Character.Characters, ch)
	return ch
}

// ---- Inventory / Shop Enter / Leave ----

func (c *GameClient) handleInventoryEnter() {
	p := c.Player
	if p == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	if p.DurationSince("inventoryEnter", now) < 1.0 {
		return
	}
	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		rm.ChangeSlotState(p.SlotID, SlotStateINVENTORY, false)
		stopCountDownBySlotLocked(rm, p.SlotID)
		rm.UpdateSlotsInfo()
		rm.Mu.Unlock()
	}
	c.InventoryOpen = true
	c.Session.Send(InventoryEnterAck(now))
	p.Touch("inventoryEnter", now)
}

func (c *GameClient) handleInventoryLeave() {
	p := c.Player
	if p == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	if p.DurationSince("inventoryLeave", now) < 1.0 {
		return
	}
	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		rm.ChangeSlotState(p.SlotID, SlotStateNORMAL, true)
		rm.Mu.Unlock()
	}
	c.InventoryOpen = false
	c.Session.Send(InventoryLeaveAck())
	p.Touch("inventoryLeave", now)
}

func (c *GameClient) handleShopEnter() {
	p := c.Player
	if p == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	if p.DurationSince("shopEnter", now) < 1.0 {
		return
	}
	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		rm.ChangeSlotState(p.SlotID, SlotStateSHOP, false)
		stopCountDownBySlotLocked(rm, p.SlotID)
		rm.UpdateSlotsInfo()
		rm.Mu.Unlock()
	}
	c.Session.Send(ShopEnterAck(now))
	p.Touch("shopEnter", now)
}

func (c *GameClient) handleShopLeave() {
	p := c.Player
	if p == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	if p.DurationSince("shopLeave", now) < 1.0 {
		return
	}
	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		rm.ChangeSlotState(p.SlotID, SlotStateNORMAL, true)
		rm.Mu.Unlock()
	}
	c.Session.Send(ShopLeaveAck())
	p.Touch("shopLeave", now)
}

func (c *GameClient) sendClanBroadcast(clanID int, pkt []byte) {
	if clanID <= 0 || len(pkt) == 0 {
		return
	}
	c.Mgr.SendToClan(clanID, pkt)
}
