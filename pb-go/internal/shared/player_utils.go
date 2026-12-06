package shared

import (
	"context"
	"fmt"
	"log"
	"strconv"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"

	"pb-go/internal/config"
)

func ValidateAuthLevel(ctx context.Context, pool *pgxpool.Pool, p *Account) {
	if IsDefinedAccess(p.Access) {
		return
	}
	lvl := p.AuthLevel()
	if Update1(ctx, pool, "accounts", "access_level", lvl, "player_id", p.PlayerID) {
		p.Access = lvl
	}
}

func LoadPlayerInventory(ctx context.Context, pool *pgxpool.Pool, p *Account) {
	items, err := GetPlayerInventoryItems(ctx, pool, p.PlayerID)
	if err != nil {
		log.Printf("[player] LoadPlayerInventory: %v", err)
		return
	}
	p.Inventory.Items = append(p.Inventory.Items, items...)
}

func LoadPlayerMissions(ctx context.Context, pool *pgxpool.Pool, d *DataStore, now time.Time, p *Account) {
	m := GetPlayerMissionsDB(ctx, pool, p.PlayerID)
	if m == nil {
		if CreatePlayerMissionsDB(ctx, pool, p.PlayerID) {
			return
		}
		log.Printf("[player] There was an error when creating Player Missions!")
		return
	}
	p.Mission = m
	if d != nil && d.RunningQuestEvent(now) == nil {
		for _, s := range p.Mission.Slots {
			if s.CardSetID == 13 {
				s.CardSetID = 0
				s.CurrentCard = 0
				s.Progress = [MissionProgressSize]byte{}
			}
		}
		if p.Mission.Current().IsEmpty() {
			p.Mission.ActualMission = p.Mission.FirstOwnedSlot()
		}
	}
}

func CreateCharacter(ctx context.Context, pool *pgxpool.Pool, now time.Time, p *Account, item *ItemsModel) *CharacterModel {
	c := &CharacterModel{
		ObjectID:   item.ObjectID,
		ID:         item.ID,
		Name:       item.Name,
		Slot:       p.NextCharaSlot(),
		CreateDate: NowNum(now, "yyMMddHHmm"),
		PlayTime:   0,
	}
	p.Character.Characters = append(p.Character.Characters, c)
	if !CreatePlayerCharacter(ctx, pool, c, p.PlayerID) {
		log.Printf("[player] CreateCharacter failed (ID: %d)", item.ID)
	}
	return c
}

func RemoveCharacter(ctx context.Context, pool *pgxpool.Pool, p *Account, itemID int) {
	c1 := p.Character.GetCharacter(itemID)
	if c1 == nil {
		return
	}
	slot := 0
	for _, c2 := range p.Character.Characters {
		if c2.Slot != c1.Slot {
			c2.Slot = slot
			UpdatePlayerCharacter(ctx, pool, slot, c2.ObjectID, p.PlayerID)
			slot++
		}
	}
	if !DeletePlayerCharacter(ctx, pool, c1.ObjectID, p.PlayerID) {
		return
	}
	kept := p.Character.Characters[:0]
	for _, c := range p.Character.Characters {
		if c != c1 {
			kept = append(kept, c)
		}
	}
	p.Character.Characters = kept
}

func cafeName(t int) string {
	switch t {
	case 0:
		return "None"
	case 1:
		return "Silver"
	case 2:
		return "Gold"
	case 3:
		return "Unk"
	default:
		return strconv.Itoa(t)
	}
}

func hasCafeAccess(ctx context.Context, pool *pgxpool.Pool, now time.Time, p *Account) (bool, string) {
	if p.IsGM() {
		return true, "GM Special Access"
	}
	vip := GetPlayerVIP(ctx, pool, p.PlayerID)
	if vip == nil {
		if p.CafePC > 0 {
			if pool != nil {
				UpsertPlayerVIP(ctx, pool, p.PlayerID, cafeName(p.CafePC), PermanentVIPExpirate)
			}
			return true, "Auto-Restored Access"
		}
		return false, "Database Not Found!"
	}
	if vip.Expirate >= NowNum(now, "yyMMddHHmm") {
		s := cafeName(p.CafePC)
		if vip.Benefit != s {
			Update1(ctx, pool, "player_vip", "last_benefit", s, "owner_id", p.PlayerID)
		}
		return true, "Valid Access"
	}
	return false, "The Time Has Expired!"
}

func updateCouponEffect(ctx context.Context, pool *pgxpool.Pool, p *Account) bool {
	return Update1(ctx, pool, "accounts", "coupon_effect", strconv.FormatUint(p.Effects, 10), "player_id", p.PlayerID)
}

func RankItems(rank int, gm bool) []*ItemsModel {
	var out []*ItemsModel
	add := func(id int, name string) {
		it := NewItemsModel(id, name, ItemEquipPermanent, 1)
		it.ObjectID = int64(GenStockID(id))
		out = append(out, it)
	}
	if rank >= 46 {
		add(2700008, "Beret S. General")
	}
	if gm {
		add(1700026, "MOD Hat")
	}
	return out
}

func ValidatePlayerInventoryStatus(ctx context.Context, pool *pgxpool.Pool, d *DataStore, now time.Time, p *Account) {
	if d != nil {
		d.Mu.RLock()
		basics := append([]*ItemsModel(nil), d.Basics...)
		d.Mu.RUnlock()
		p.Inventory.Items = append(p.Inventory.Items, basics...)
	}
	p.Inventory.Items = append(p.Inventory.Items, RankItems(p.Rank, p.IsGM())...)
	if p.Nickname != "" {
		snapshot := append([]*ItemsModel(nil), p.Inventory.Items...)
		for _, it := range snapshot {
			if GetIDStatics(it.ID, 1) == 6 && p.Character.GetCharacter(it.ID) == nil {
				CreateCharacter(ctx, pool, now, p, it)
			}
		}
	}
	nowN := NowNum(now, "yyMMddHHmm")
	bonusSynced := false
	for _, it := range p.Inventory.Items {
		if it != nil && (it.Equip == ItemEquipPermanent || (it.Equip == ItemEquipTemporary && it.Count >= nowN)) {
			if AddBonusesForEffect(p, it.ID) {
				bonusSynced = true
			}
		}
	}
	if bonusSynced && p.Bonus != nil && pool != nil {
		UpdatePlayerBonus(ctx, pool, p.PlayerID, p.Bonus.Bonuses, p.Bonus.FreePass)
	}
	ok, why := hasCafeAccess(ctx, pool, now, p)
	var rewards []*ItemsModel
	if d != nil {
		rewards = d.GetPCCafeRewards(p.CafePC)
	}
	if ok {
		p.Inventory.Items = append(p.Inventory.Items, rewards...)
		for _, it := range rewards {
			if GetIDStatics(it.ID, 1) == 6 && p.Character.GetCharacter(it.ID) == nil {
				CreateCharacter(ctx, pool, now, p, it)
			}
			if GetIDStatics(it.ID, 1) == 16 && d != nil {
				d.Mu.RLock()
				flag := d.Coupons[it.ID]
				d.Mu.RUnlock()
				if flag > 0 && (p.Effects&flag) != flag {
					p.Effects |= flag
					updateCouponEffect(ctx, pool, p)
				}
			}
		}
		return
	}
	for _, it := range rewards {
		if GetIDStatics(it.ID, 1) == 6 && p.Character.GetCharacter(it.ID) != nil {
			RemoveCharacter(ctx, pool, p, it.ID)
		}
		if GetIDStatics(it.ID, 1) == 16 && d != nil {
			d.Mu.RLock()
			flag := d.Coupons[it.ID]
			d.Mu.RUnlock()
			if flag > 0 && (p.Effects&flag) == flag {
				p.Effects -= flag
				updateCouponEffect(ctx, pool, p)
			}
		}
	}
	if p.CafePC <= 0 || !Update1(ctx, pool, "accounts", "pc_cafe", 0, "player_id", p.PlayerID) {
		return
	}
	p.CafePC = 0
	if why != "" && DeleteDB(ctx, pool, "player_vip", "owner_id", []int64{p.PlayerID}, "owner_id", p.PlayerID) {
		log.Printf("[player] VIP for UID: %d Nick: %s Deleted Due To %s", p.PlayerID, p.Nickname, why)
	}
	log.Printf("[player] Player PC Cafe was resetted by default into 'None'; (UID: %d Nick: %s)", p.PlayerID, p.Nickname)
}

func buffBonusBit(itemID int) (bonusBit int, freePassBit int) {
	switch itemID {
	case 1600001:
		return 1, 0
	case 1600002:
		return 2, 0
	case 1600003:
		return 4, 0
	case 1600004:
		return 32, 0
	case 1600011, 1600162:
		return 0, 128
	case 1600012:
		return 256, 0
	case 1600037:
		return 8, 0
	case 1600038:
		return 128, 0
	case 1600119:
		return 64, 0
	case 1600201:
		return 512, 0
	case 1600202:
		return 1024, 0
	case 1600203:
		return 2048, 0
	case 1600204:
		return 4096, 0
	default:
		return 0, 0
	}
}

func IsBuffEffectItem(itemID int) bool {
	bit, fp := buffBonusBit(itemID)
	return bit != 0 || fp != 0
}

// IsMaintenanceEffectItem reports whether a class-16 maintenance item activates
// a timed buff/effect (EXP/GP boosts or battle coupons like Quick Change, C4 Speed Kit, Mega HP, Hollow Point).
func IsMaintenanceEffectItem(itemID int) bool {
	if IsBuffEffectItem(itemID) {
		return true
	}
	switch itemID {
	case 1600007, 1600008, 1600026, 1600027, 1600028, 1600029, 1600030, 1600031,
		1600032, 1600033, 1600034, 1600035, 1600036, 1600040, 1600044, 1600064,
		1600065, 1600077, 1600078, 1600079, 1600080, 1600101, 1600163, 1600164,
		1600165, 1600166, 1600167, 1600169, 1600170, 1600182, 1600183, 1600185,
		1600191, 1600211:
		return true
	default:
		return false
	}
}

func AddBonusesForEffect(p *Account, itemID int) bool {
	if p == nil || p.Bonus == nil {
		return false
	}
	b := p.Bonus
	beforeBonuses, beforePass := b.Bonuses, b.FreePass
	bit, fp := buffBonusBit(itemID)
	if bit != 0 {
		b.Bonuses |= bit
	}
	if fp != 0 {
		b.FreePass |= fp
	}
	return b.Bonuses != beforeBonuses || b.FreePass != beforePass
}

func ComputeMatchBoostPct(p *Account, now time.Time) (expPct int, gpPct int) {
	if p == nil {
		return 0, 0
	}
	mask := 0
	if p.Bonus != nil {
		mask = p.Bonus.Bonuses
	}
	if p.Inventory != nil {
		nowN := NowNum(now, "yyMMddHHmm")
		for _, it := range p.Inventory.Items {
			if it == nil {
				continue
			}
			active := it.Equip == ItemEquipPermanent || (it.Equip == ItemEquipTemporary && it.Count >= nowN)
			if !active {
				continue
			}
			if bit, _ := buffBonusBit(it.ID); bit != 0 {
				mask |= bit
			}
		}
	}
	if (mask & 1) != 0 {
		expPct += 10
	}
	if (mask & 2) != 0 {
		expPct += 30
	}
	if (mask & 4) != 0 {
		expPct += 50
	}
	if (mask & 8) != 0 {
		expPct += 100
	}
	if (mask&256) != 0 && p.ClanID > 0 {
		expPct += 50
	}
	if (mask & 512) != 0 {
		expPct += 20
	}
	if (mask & 1024) != 0 {
		expPct += 30
	}
	if (mask & 2048) != 0 {
		expPct += 50
	}
	if (mask & 4096) != 0 {
		expPct += 100
	}
	if (mask & 32) != 0 {
		gpPct += 30
	}
	if (mask & 64) != 0 {
		gpPct += 50
	}
	if (mask & 128) != 0 {
		gpPct += 100
	}
	return expPct, gpPct
}

func RemoveBonuses(p *Account, itemID int) bool {
	if p == nil || p.Bonus == nil {
		return false
	}
	b := p.Bonus
	beforeBonuses, beforePass := b.Bonuses, b.FreePass
	bit, fp := buffBonusBit(itemID)
	if bit != 0 {
		b.Bonuses &^= bit
	}
	if fp != 0 {
		b.FreePass &^= fp
	}
	return b.Bonuses != beforeBonuses || b.FreePass != beforePass
}

func CheckEquipedItems(e *PlayerEquipment, inv []*ItemsModel, battleRules bool) int {
	var f [21]bool
	if e.WeaponPrimary == 103004 {
		f[1] = true
	}
	if battleRules {
		if !f[1] && (e.WeaponPrimary == 105025 || e.WeaponPrimary == 106007) {
			f[1] = true
		}
		if !f[3] && e.WeaponMelee == 323001 {
			f[3] = true
		}
	}
	if e.PartHead == 0 {
		f[8] = true
	}
	if e.PartFace == 0 {
		f[9] = true
	}
	if e.PartJacket == 0 {
		f[10] = true
	}
	if e.PartPocket == 0 {
		f[11] = true
	}
	if e.PartGlove == 0 {
		f[12] = true
	}
	if e.PartBelt == 0 {
		f[13] = true
	}
	if e.PartHolster == 0 {
		f[14] = true
	}
	if e.PartSkin == 0 {
		f[15] = true
	}
	if e.BeretItem == 0 {
		f[16] = true
	}
	if e.DinoItem == 0 {
		f[17] = true
	}
	if e.AccessoryID == 0 {
		f[18] = true
	}
	if e.SprayID == 0 {
		f[19] = true
	}
	if e.NameCardID == 0 {
		f[20] = true
	}
	for _, it := range inv {
		if it.Count <= 0 {
			continue
		}
		id := it.ID
		switch id {
		case e.WeaponPrimary:
			f[1] = true
		case e.WeaponSecondary:
			f[2] = true
		case e.WeaponMelee:
			f[3] = true
		case e.WeaponExplosive:
			f[4] = true
		case e.WeaponSpecial:
			f[5] = true
		case e.CharaRedID:
			f[6] = true
		case e.CharaBlueID:
			f[7] = true
		case e.PartHead:
			f[8] = true
		case e.PartFace:
			f[9] = true
		case e.PartJacket:
			f[10] = true
		case e.PartPocket:
			f[11] = true
		case e.PartGlove:
			f[12] = true
		case e.PartBelt:
			f[13] = true
		case e.PartHolster:
			f[14] = true
		case e.PartSkin:
			f[15] = true
		case e.BeretItem:
			f[16] = true
		case e.DinoItem:
			f[17] = true
		case e.AccessoryID:
			f[18] = true
		case e.SprayID:
			f[19] = true
		case e.NameCardID:
			f[20] = true
		}
		allOK := true
		for i := 1; i <= 20; i++ {
			if !f[i] {
				allOK = false
				break
			}
		}
		if allOK {
			break
		}
	}
	num := 0
	if !f[1] || !f[2] || !f[3] || !f[4] || !f[5] {
		num += 2
	}
	for i := 6; i < 18; i++ {
		if !f[i] {
			num += 1
			break
		}
	}
	if !f[18] || !f[19] || !f[20] {
		num += 3
	}
	if !f[1] {
		e.WeaponPrimary = 103004
	}
	if !f[2] {
		e.WeaponSecondary = 202022
	}
	if !f[3] {
		e.WeaponMelee = 301012
	}
	if !f[4] {
		e.WeaponExplosive = 407001
	}
	if !f[5] {
		e.WeaponSpecial = 508002
	}
	if !f[6] {
		e.CharaRedID = 601001
	}
	if !f[7] {
		e.CharaBlueID = 602002
	}
	if !f[8] {
		e.PartHead = 0
	}
	if !f[9] {
		e.PartFace = 0
	}
	if !f[10] {
		e.PartJacket = 0
	}
	if !f[11] {
		e.PartPocket = 0
	}
	if !f[12] {
		e.PartGlove = 0
	}
	if !f[13] {
		e.PartBelt = 0
	}
	if !f[14] {
		e.PartHolster = 0
	}
	if !f[15] {
		e.PartSkin = 0
	}
	if !f[16] {
		e.BeretItem = 0
	}
	if !f[17] {
		e.DinoItem = 1500511
	}
	if !f[18] {
		e.AccessoryID = 0
	}
	if !f[19] {
		e.SprayID = 0
	}
	if !f[20] {
		e.NameCardID = 0
	}
	return num
}

func EquipmentColumns(e *PlayerEquipment, mask int) ([]string, []any) {
	var cols []string
	var vals []any
	add := func(c string, v int) {
		cols = append(cols, c)
		vals = append(vals, v)
	}
	if (mask & 2) == 2 {
		add("weapon_primary", e.WeaponPrimary)
		add("weapon_secondary", e.WeaponSecondary)
		add("weapon_melee", e.WeaponMelee)
		add("weapon_explosive", e.WeaponExplosive)
		add("weapon_special", e.WeaponSpecial)
	}
	if (mask & 1) == 1 {
		add("chara_red_side", e.CharaRedID)
		add("chara_blue_side", e.CharaBlueID)
		add("part_head", e.PartHead)
		add("part_face", e.PartFace)
		add("part_jacket", e.PartJacket)
		add("part_pocket", e.PartPocket)
		add("part_glove", e.PartGlove)
		add("part_belt", e.PartBelt)
		add("part_holster", e.PartHolster)
		add("part_skin", e.PartSkin)
		add("beret_item_part", e.BeretItem)
		add("dino_item_chara", e.DinoItem)
	}
	if (mask & 3) == 3 {
		add("accesory_id", e.AccessoryID)
		add("spray_id", e.SprayID)
		add("namecard_id", e.NameCardID)
	}
	return cols, vals
}

func DiscountPlayerItems(ctx context.Context, pool *pgxpool.Pool, d *DataStore, now time.Time, p *Account) bool {
	effectsChanged := false
	nowN := NowNum(now, "yyMMddHHmm")
	var removed []int64
	var removedChars []int
	bonuses, freePass := p.Bonus.Bonuses, p.Bonus.FreePass

	kept := make([]*ItemsModel, 0, len(p.Inventory.Items))
	for _, it := range p.Inventory.Items {
		if it.Count <= nowN && it.Equip == ItemEquipTemporary {
			if it.Category == ItemCatCoupon {
				if p.Bonus == nil {
					kept = append(kept, it)
					continue
				}
				if !RemoveBonuses(p, it.ID) {
					switch it.ID {
					case 1600014:
						Update1(ctx, pool, "player_bonus", "crosshair_color", 4, "owner_id", p.PlayerID)
						p.Bonus.CrosshairColor = 4
					case 1600006:
						Update1(ctx, pool, "accounts", "nick_color", 0, "player_id", p.PlayerID)
						p.NickColor = 0
					case 1600009:
						Update1(ctx, pool, "player_bonus", "fake_rank", NoFakeRank, "owner_id", p.PlayerID)
						p.Bonus.FakeRank = NoFakeRank
					case 1600010:
						if len(p.Bonus.FakeNick) > 0 {
							Update1(ctx, pool, "player_bonus", "fake_nick", "", "owner_id", p.PlayerID)
							Update1(ctx, pool, "accounts", "nickname", p.Bonus.FakeNick, "player_id", p.PlayerID)
							p.Nickname = p.Bonus.FakeNick
							p.Bonus.FakeNick = ""
						}
					case 1600187:
						Update1(ctx, pool, "player_bonus", "muzzle_color", 0, "owner_id", p.PlayerID)
						p.Bonus.MuzzleColor = 0
					case 1600205:
						Update1(ctx, pool, "player_bonus", "nick_border_color", 0, "owner_id", p.PlayerID)
						p.Bonus.NickBorderColor = 0
					}
				}
				d.Mu.RLock()
				flag := d.Coupons[it.ID]
				d.Mu.RUnlock()
				if flag > 0 && (p.Effects&flag) == flag {
					p.Effects -= flag
					effectsChanged = true
				}
			}
			removed = append(removed, it.ObjectID)
			if GetIDStatics(it.ID, 1) == 6 {
				removedChars = append(removedChars, it.ID)
			}
			continue
		}
		if it.Count == 0 {
			removed = append(removed, it.ObjectID)
			continue
		}
		kept = append(kept, it)
	}
	p.Inventory.Items = kept

	if len(removed) > 0 {
		for _, id := range removedChars {
			RemoveCharacter(ctx, pool, p, id)
		}
		DeleteDB(ctx, pool, "player_items", "object_id", removed, "owner_id", p.PlayerID)
	}
	if p.Bonus != nil && (p.Bonus.Bonuses != bonuses || p.Bonus.FreePass != freePass) {
		UpdatePlayerBonus(ctx, pool, p.PlayerID, p.Bonus.Bonuses, p.Bonus.FreePass)
	}
	if effectsChanged {
		updateCouponEffect(ctx, pool, p)
	}
	if mask := CheckEquipedItems(p.Equipment, p.Inventory.Items, false); mask > 0 {
		cols, vals := EquipmentColumns(p.Equipment, mask)
		UpdateDB(ctx, pool, "player_equipments", "owner_id", p.PlayerID, cols, vals)
	}
	return true
}

func TryCreateItem(ctx context.Context, pool *pgxpool.Pool, shop *ShopStore, now time.Time, model *ItemsModel, p *Account) bool {
	ex := p.Inventory.GetItem(model.ID)
	if ex == nil {
		var oid int64
		err := pool.QueryRow(ctx,
			`INSERT INTO player_items(owner_id, id, name, count, equip) VALUES($1, $2, $3, $4, $5) RETURNING object_id`,
			p.PlayerID, model.ID, model.Name, int64(model.Count), model.Equip).Scan(&oid)
		if err != nil {
			log.Printf("[player] TryCreateItem INSERT: %v", err)
			return false
		}
		model.ObjectID = oid
		p.Inventory.Items = append(p.Inventory.Items, model)
		return true
	}
	model.ObjectID = ex.ObjectID
	loc := now.Location()
	if ex.Equip == ItemEquipPermanent {
		model.Equip = ex.Equip
		model.Count = ex.Count
		return true
	}
	if ex.Equip == ItemEquipDurable {
		if shop != nil && shop.IsRepairable(model.ID) {
			model.Count = 100
		} else {
			model.Count = model.Count + ex.Count
		}
		if _, err := pool.Exec(ctx, `UPDATE player_items SET count=$1 WHERE owner_id=$2 AND id=$3`, int64(model.Count), p.PlayerID, model.ID); err != nil {
			log.Printf("[player] TryCreateItem UPDATE durable: %v", err)
			return false
		}
	} else if ex.Equip == ItemEquipTemporary {
		exact := ConvertDate(strconv.FormatUint(uint64(ex.Count), 10), loc)
		if exact.Before(now) {
			exact = now
		}
		var nextTime time.Time
		if model.Category == ItemCatCoupon {
			ts := ConvertDate(strconv.FormatUint(uint64(model.Count), 10), loc).Sub(now)
			nextTime = exact.Add(ts)
		} else {
			nextTime = exact.Add(time.Duration(model.Count) * time.Second)
		}
		model.Count = NowNum(nextTime, "yyMMddHHmm")
		model.Equip = ItemEquipTemporary
		if _, err := pool.Exec(ctx, `UPDATE player_items SET count=$1 WHERE owner_id=$2 AND id=$3`, int64(model.Count), p.PlayerID, model.ID); err != nil {
			log.Printf("[player] TryCreateItem UPDATE temp: %v", err)
			return false
		}
	}
	ex.Equip = model.Equip
	ex.Count = model.Count
	return true
}

func CheckGameEvents(ctx context.Context, pool *pgxpool.Pool, cfg *config.Config, d *DataStore, shop *ShopStore, now time.Time, p *Account) (loginGiftAnnounce bool) {
	n0 := NowNum(now, "yyMMddHHmm")
	n1 := NowNum(now, "yyMMdd")
	ev := p.Event
	loc := now.Location()
	if ev != nil {
		if q := d.RunningQuestEvent(now); q != nil {
			lastDate, lastFinish := ev.LastQuestDate, ev.LastQuestFinish
			if int64(ev.LastQuestDate) < q.BeginDate {
				ev.LastQuestDate = 0
				ev.LastQuestFinish = 0
			}
			if ev.LastQuestFinish == 0 {
				if !p.Mission.OwnsCardSet(13) {
					if slot := p.Mission.FindFreeSlot(); slot >= 0 {
						p.Mission.At(slot).CardSetID = 13
					}
				}
				if ev.LastQuestDate == 0 {
					ev.LastQuestDate = n0
				}
			}
			if ev.LastQuestDate != lastDate || ev.LastQuestFinish != lastFinish {
				UpdateDB(ctx, pool, "player_events", "owner_id", p.PlayerID,
					[]string{"last_quest_date", "last_quest_finish"}, []any{int64(ev.LastQuestDate), ev.LastQuestFinish})
			}
		}
		if lg := d.RunningLoginEvent(now); lg != nil {
			if int64(ev.LastLoginDate) < lg.BeginDate {
				ev.LastLoginDate = 0
				Update1(ctx, pool, "player_events", "last_login_date", 0, "owner_id", p.PlayerID)
			}
			lastLoginDay := NowNum(ConvertDate(strconv.FormatUint(uint64(ev.LastLoginDate), 10), loc), "yyMMdd")
			if lastLoginDay < n1 {
				delivered, failed := false, false
				for _, goodID := range lg.Goods {
					good := shop.GetGood(goodID)
					if good == nil {
						log.Printf("[EventLogin] Good %d not in shop; gift withheld for UID %d", goodID, p.PlayerID)
						failed = true
						continue
					}
					if TryCreateItem(ctx, pool, shop, now, good.Item.Clone(), p) {
						delivered = true
					} else {
						log.Printf("[EventLogin] Failed to grant good %d to UID %d", goodID, p.PlayerID)
						failed = true
					}
				}
				if delivered && !failed {
					ev.LastLoginDate = n0
					Update1(ctx, pool, "player_events", "last_login_date", int64(n0), "owner_id", p.PlayerID)
					loginGiftAnnounce = true
				}
			}
		}
		if v := d.RunningVisitEvent(now); v != nil && int64(ev.LastVisitDate) < v.BeginDate {
			ev.LastVisitDate = 0
			ev.LastVisitCheckDay = 0
			ev.LastVisitSeqType = 0
			ev.LastVisitRewardDay = 0
			UpdateDB(ctx, pool, "player_events", "owner_id", p.PlayerID,
				[]string{"last_visit_check_day", "last_visit_seq_type", "last_visit_date", "last_visit_reward_day"},
				[]any{ev.LastVisitCheckDay, ev.LastVisitSeqType, int64(ev.LastVisitDate), ev.LastVisitRewardDay})
		}
		if x := d.RunningXmasEvent(now); x != nil && int64(ev.LastXmasDate) < x.BeginDate {
			ev.LastXmasDate = 0
			Update1(ctx, pool, "player_events", "last_xmas_date", 0, "owner_id", p.PlayerID)
		}
		if pt := RunningPlaytimeEvent(cfg.PlaytimeEvents, now); pt != nil {
			today := YYMMDD0000(now)
			var lastDay uint32
			if ev.LastPlaytimeDate > 0 {
				lastDay = YYMMDD0000(ConvertDate(strconv.FormatUint(uint64(ev.LastPlaytimeDate), 10), loc))
			}
			isNew := int(ev.LastPlaytimeDate) < pt.Begin
			isDiff := ev.CurrentPlaytimeEventID != pt.ID && ev.CurrentPlaytimeEventID != 0
			reset := func() {
				UpdateDB(ctx, pool, "player_events", "owner_id", p.PlayerID,
					[]string{"last_playtime_date", "last_playtime_value", "last_playtime_finish", "current_playtime_event_id", "playtime_completed_levels"},
					[]any{int64(ev.LastPlaytimeDate), ev.LastPlaytimeValue, ev.LastPlaytimeFinish, ev.CurrentPlaytimeEventID, ev.PlaytimeCompletedLevels})
			}
			if isNew || isDiff {
				ev.LastPlaytimeDate = today
				ev.LastPlaytimeFinish = 0
				ev.LastPlaytimeValue = 0
				ev.CurrentPlaytimeEventID = pt.ID
				if isNew {
					ev.PlaytimeCompletedLevels = ""
				}
				reset()
			} else if lastDay > 0 && lastDay < today {
				if pt.Period {
					ev.LastPlaytimeDate = today
					ev.LastPlaytimeValue = 0
					ev.LastPlaytimeFinish = 0
					ev.PlaytimeCompletedLevels = ""
					reset()
				}
			} else if ev.LastPlaytimeDate == 0 {
				ev.LastPlaytimeDate = today
				ev.LastPlaytimeFinish = 0
				ev.LastPlaytimeValue = 0
				ev.CurrentPlaytimeEventID = pt.ID
				reset()
			}
		}
	}
	Update1(ctx, pool, "accounts", "last_login_date", int64(n0), "player_id", p.PlayerID)
	return loginGiftAnnounce
}

func ProcessBattlepass(ctx context.Context, pool *pgxpool.Pool, d *DataStore, now time.Time, p *Account) {
	s := d.ActiveSeasonAt(now)
	if p.Battlepass == nil || s == nil {
		return
	}
	sid, err := strconv.Atoi(s.SeasonID)
	if err != nil {
		return
	}
	if p.Battlepass.BattlepassID == sid {
		return
	}
	if p.Battlepass.BattlepassID != 0 {
		b := p.Battlepass
		b.BattlepassID = sid
		b.HavePremium = false
		b.BattlepassNormalLevel = 0
		b.BattlepassPremiumLevel = 0
		b.EarnedPoints = 0
		b.DailyPoints = 0
		b.LastRecord = NowNum(now, "yyyyMMdd")
		UpdateDB(ctx, pool, "player_battlepass", "owner_id", p.PlayerID,
			[]string{"battlepass_id", "battlepass_premium_levels", "battlepass_normal_levels", "battlepass_premium", "earned_points", "points", "last_record"},
			[]any{sid, 0, 0, false, 0, 0, int32(b.LastRecord)})
	} else {
		p.Battlepass.BattlepassID = sid
		UpdateDB(ctx, pool, "player_battlepass", "owner_id", p.PlayerID, []string{"battlepass_id"}, []any{sid})
	}
}

func LimitationIndex(p *Account, items []*ItemsModel) []*ItemsModel {
	num := 600 + p.InventoryPlus
	out := append([]*ItemsModel(nil), items...)
	if len(out) > num {
		index := num / 3
		if len(out) > index {
			drop := len(out) - num
			end := index + drop
			if end > len(out) {
				end = len(out)
			}
			out = append(out[:index], out[end:]...)
		}
	}
	return out
}

func PointUp(d *DataStore, p *Account) int {
	if c := d.GetPCCafe(p.CafePC); c != nil {
		return c.PointUp / 100
	}
	return 0
}

func ExpUp(d *DataStore, p *Account) int {
	if c := d.GetPCCafe(p.CafePC); c != nil {
		return c.ExpUp / 100
	}
	return 0
}

func _keepFmtUsed() { _ = fmt.Sprintf }
