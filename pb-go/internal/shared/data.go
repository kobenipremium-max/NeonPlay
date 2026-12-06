package shared

import (
	"context"
	"encoding/binary"
	"fmt"
	"log"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"

	"pb-go/internal/config"
)

var CafeEnum = map[string]int{
	"none":   0,
	"silver": 1,
	"gold":   2,
	"unk":    3,
}

var couponNames = []string{
	"Defense90", "Ketupat", "Defense20", "HollowPointPlus", "Defense10", "HP5", "JackHollowPoint", "ExtraGrenade",
	"C4SpeedKit", "HollowPoint", "FullMetalJack", "Defense5", "Invincible", "HP10", "QuickChangeReload", "QuickChangeWeapon", "FlashProtect",
	"GetDroppedWeapon", "Ammo40", "Respawn20", "Respawn30", "Respawn50", "Respawn100", "", "Ammo10", "ExtraThrowGrenade", "Unk1", "Unk2",
	"Unk3", "Unk4", "Camoflage50", "Camoflage99", "Unk7", "Unk8", "Unk9", "Unk10", "Unk11", "Unk12", "Unk13", "Unk14", "Unk15", "Unk16",
	"Unk17", "Unk18", "Unk19",
}

var CouponEffects = func() map[string]uint64 {
	m := map[string]uint64{"None": 0}
	for i, n := range couponNames {
		if n != "" {
			m[n] = uint64(1) << uint(i)
		}
	}
	return m
}()

func ParseCouponEffects(text string) (uint64, error) {
	var v uint64
	for _, raw := range strings.Split(text, ",") {
		part := strings.TrimSpace(raw)
		if part == "" {
			continue
		}
		found := false
		for k, val := range CouponEffects {
			if strings.EqualFold(k, part) {
				v |= val
				found = true
				break
			}
		}
		if found {
			continue
		}
		if n, err := strconv.ParseInt(part, 10, 64); err == nil {
			v |= uint64(n)
			continue
		}
		return 0, fmt.Errorf("CouponEffects value not found: %s", part)
	}
	return v, nil
}

type PCCafeModel struct {
	Type    int
	ExpUp   int
	PointUp int
	Rewards []*ItemsModel
}

type EventQuestModel struct {
	BeginDate int64
	EndedDate int64
}

type EventLoginModel struct {
	ID        int
	BeginDate int64
	EndedDate int64
	Name      string
	Period    bool
	Priority  bool
	Goods     []int
}

type VisitBox struct {
	Reward1      int
	Reward2      int
	IsBothReward bool
	RewardCount  int
}

type EventVisitModel struct {
	ID        int
	BeginDate int64
	EndedDate int64
	Title     string
	Checks    int
	Boxes     []VisitBox
}

type EventXmasModel struct {
	BeginDate int64
	EndedDate int64
	GoodID    int
}

type BattlePassCard struct {
	Number       int
	RequiredExp  int
	NormalCard   int
	PremiumCardA int
	PremiumCardB int
}

type BattlePassSeason struct {
	SeasonID          string
	SeasonEnabled     int
	MaxDailyPoints    int
	EnabledForFree    bool
	EnabledForPremium bool
	Name              string
	StartDate         string
	EndDate           string
	Price             string
	Cards             []BattlePassCard
}

type MissionCardAwards struct {
	ID     int
	Card   int
	Ensign int
	Medal  int
	Ribbon int
	Exp    int
	Gold   int
}

type MissionAwards struct {
	ID          int
	MasterMedal int
	Exp         int
	Gold        int
}

type RandomBoxItem struct {
	Index   int
	GoodsID int
	Percent int
	Special bool
}

type RandomBoxModel struct {
	ItemsCount int
	MinPercent int
	MaxPercent int
	Items      []RandomBoxItem
}

type MissionCardModel struct {
	MissionID      int
	CardBasicID    int
	MissionBasicID int
	ArrayIdx       int
	Flag           int
	MissionLimit   int
	MissionType    int
	MapID          int
	WeaponReq      int
	WeaponReqID    int
}

type MissionItem struct {
	MissionID int
	Item      *ItemsModel
}

type BattleRewardGroup struct {
	Type       string
	Percentage int
	Rewards    []int
}

type DataStore struct {
	Mu                sync.RWMutex
	Basics            []*ItemsModel
	Awards            []*ItemsModel
	Cafes             []PCCafeModel
	Coupons           map[int]uint64
	QuestEvents       []EventQuestModel
	LoginEvents       []EventLoginModel
	VisitEvents       []EventVisitModel
	XmasEvents        []EventXmasModel
	Seasons           []*BattlePassSeason
	ActiveSeason      *BattlePassSeason
	BPCards           []BattlePassCard
	MissionCards      []MissionCardModel
	MissionCardAwards []MissionCardAwards
	MissionItems      []MissionItem
	MissionAwards     []MissionAwards
	RandomBoxes       map[int]*RandomBoxModel
	RandomBoxRaw      []byte
	BattleRewards     []BattleRewardGroup
}

func NewDataStore() *DataStore {
	return &DataStore{
		Coupons:     make(map[int]uint64),
		RandomBoxes: make(map[int]*RandomBoxModel),
	}
}

func (d *DataStore) LoadStaticData(ctx context.Context, pool *pgxpool.Pool, cfg *config.Config) error {
	basics, err := loadTemplateItems(ctx, pool, "basic", ItemEquipPermanent, true)
	if err != nil {
		return err
	}
	awards, err := loadTemplateItems(ctx, pool, "award", ItemEquipDurable, false)
	if err != nil {
		return err
	}
	if len(basics) == 0 {
		log.Printf("[data] WARNING system_template_items(basic) empty")
	}
	cafes, err := loadCafes(ctx, pool)
	if err != nil {
		return err
	}

	brRows, err := queryMaps(ctx, pool, `SELECT reward_type, slot_count, percentage FROM system_battle_rewards ORDER BY reward_type ASC`)
	if err != nil {
		return err
	}
	var battleRewards []BattleRewardGroup
	brByType := make(map[string]*BattleRewardGroup)
	for _, x := range brRows {
		rt := AsStr(x["reward_type"])
		sc := AsInt(x["slot_count"])
		if sc < 0 {
			sc = 0
		}
		battleRewards = append(battleRewards, BattleRewardGroup{
			Type:       rt,
			Percentage: AsInt(x["percentage"]),
			Rewards:    make([]int, sc),
		})
	}
	for i := range battleRewards {
		brByType[battleRewards[i].Type] = &battleRewards[i]
	}
	brGoodsRows, err := queryMaps(ctx, pool, `SELECT reward_type, slot_index, good_id FROM system_battle_reward_goods ORDER BY reward_type ASC, slot_index ASC`)
	if err != nil {
		return err
	}
	for _, x := range brGoodsRows {
		if rw, ok := brByType[AsStr(x["reward_type"])]; ok {
			idx := AsInt(x["slot_index"])
			if idx >= 0 && idx < len(rw.Rewards) {
				rw.Rewards[idx] = AsInt(x["good_id"])
			}
		}
	}
	if len(battleRewards) == 0 {
		log.Printf("[data] WARNING system_battle_rewards empty")
	}

	couponRows, err := queryMaps(ctx, pool, `SELECT item_id, effect_flag FROM system_coupon_effects`)
	if err != nil {
		return err
	}
	coupons := make(map[int]uint64, len(couponRows))
	for _, x := range couponRows {
		flag, err := ParseCouponEffects(AsStr(x["effect_flag"]))
		if err != nil {
			return err
		}
		coupons[AsInt(x["item_id"])] = flag
	}

	qRows, err := queryMaps(ctx, pool, `SELECT begin_date, ended_date FROM system_event_quest ORDER BY id ASC`)
	if err != nil {
		return err
	}
	questEvents := make([]EventQuestModel, 0, len(qRows))
	for _, x := range qRows {
		questEvents = append(questEvents, EventQuestModel{
			BeginDate: AsInt64(x["begin_date"]),
			EndedDate: AsInt64(x["ended_date"]),
		})
	}

	lRows, err := queryMaps(ctx, pool, `SELECT id, begin_date, ended_date, name, period, priority FROM system_event_login ORDER BY id ASC`)
	if err != nil {
		return err
	}
	loginEvents := make([]EventLoginModel, 0, len(lRows))
	loginIdx := make(map[int]int, len(lRows))
	for _, x := range lRows {
		id := AsInt(x["id"])
		loginIdx[id] = len(loginEvents)
		loginEvents = append(loginEvents, EventLoginModel{
			ID:        id,
			BeginDate: AsInt64(x["begin_date"]),
			EndedDate: AsInt64(x["ended_date"]),
			Name:      AsStr(x["name"]),
			Period:    AsBool(x["period"]),
			Priority:  AsBool(x["priority"]),
		})
	}
	lrRows, err := queryMaps(ctx, pool, `SELECT event_id, good_id FROM system_event_login_rewards ORDER BY event_id ASC, ordinal ASC`)
	if err != nil {
		return err
	}
	for _, x := range lrRows {
		if idx, ok := loginIdx[AsInt(x["event_id"])]; ok {
			loginEvents[idx].Goods = append(loginEvents[idx].Goods, AsInt(x["good_id"]))
		}
	}

	vRows, err := queryMaps(ctx, pool, `SELECT id, begin_date, ended_date, title, check_days FROM system_event_visit ORDER BY id ASC`)
	if err != nil {
		return err
	}
	visitEvents := make([]EventVisitModel, 0, len(vRows))
	visitIdx := make(map[int]int, len(vRows))
	for _, x := range vRows {
		id := AsInt(x["id"])
		visitIdx[id] = len(visitEvents)
		visitEvents = append(visitEvents, EventVisitModel{
			ID:        id,
			BeginDate: AsInt64(x["begin_date"]),
			EndedDate: AsInt64(x["ended_date"]),
			Title:     AsStr(x["title"]),
			Checks:    AsInt(x["check_days"]),
			Boxes:     make([]VisitBox, 31),
		})
	}
	vbRows, err := queryMaps(ctx, pool, `SELECT event_id, day, good_id_1, good_id_2, is_both FROM system_event_visit_boxes ORDER BY event_id ASC, day ASC`)
	if err != nil {
		return err
	}
	for _, x := range vbRows {
		idx, ok := visitIdx[AsInt(x["event_id"])]
		if !ok {
			continue
		}
		day := AsInt(x["day"]) - 1
		if day < 0 || day >= len(visitEvents[idx].Boxes) {
			continue
		}
		visitEvents[idx].Boxes[day].Reward1 = AsInt(x["good_id_1"])
		visitEvents[idx].Boxes[day].Reward2 = AsInt(x["good_id_2"])
		visitEvents[idx].Boxes[day].IsBothReward = AsBool(x["is_both"])
	}
	for i := range visitEvents {
		for j := range visitEvents[i].Boxes {
			b := &visitEvents[i].Boxes[j]
			cnt := 0
			if b.Reward1 > 0 {
				cnt++
			}
			if b.Reward2 > 0 {
				cnt++
			}
			b.RewardCount = cnt
		}
	}

	xRows, err := queryMaps(ctx, pool, `SELECT begin_date, ended_date, good_id FROM system_event_xmas ORDER BY id ASC`)
	if err != nil {
		return err
	}
	xmasEvents := make([]EventXmasModel, 0, len(xRows))
	for _, x := range xRows {
		xmasEvents = append(xmasEvents, EventXmasModel{
			BeginDate: AsInt64(x["begin_date"]),
			EndedDate: AsInt64(x["ended_date"]),
			GoodID:    AsInt(x["good_id"]),
		})
	}

	maRows, err := queryMaps(ctx, pool, `SELECT id, master_medal, exp, gold FROM system_mission_awards ORDER BY id ASC`)
	if err != nil {
		return err
	}
	missionAwards := make([]MissionAwards, 0, len(maRows))
	for _, x := range maRows {
		missionAwards = append(missionAwards, MissionAwards{
			ID:          AsInt(x["id"]),
			MasterMedal: AsInt(x["master_medal"]),
			Exp:         AsInt(x["exp"]),
			Gold:        AsInt(x["gold"]),
		})
	}

	cards, cardAwards, missionItems := LoadMissionCards(cfg.DataDir)

	d.Mu.Lock()
	d.Basics = basics
	d.Awards = awards
	d.Cafes = cafes
	d.BattleRewards = battleRewards
	d.Coupons = coupons
	d.QuestEvents = questEvents
	d.LoginEvents = loginEvents
	d.VisitEvents = visitEvents
	d.XmasEvents = xmasEvents
	d.MissionCards = cards
	d.MissionCardAwards = cardAwards
	d.MissionItems = missionItems
	d.MissionAwards = missionAwards
	d.Mu.Unlock()

	if err := d.LoadBattlePass(ctx, pool, cfg.Now()); err != nil {
		return err
	}
	if err := d.LoadRandomBoxes(ctx, pool); err != nil {
		return err
	}

	d.Mu.RLock()
	activeID := "-"
	if d.ActiveSeason != nil {
		activeID = d.ActiveSeason.SeasonID
	}
	log.Printf("[data] %d basics, %d awards, %d cafes, %d coupons, %d visit events, %d seasons (active %s), %d mission cards",
		len(d.Basics), len(d.Awards), len(d.Cafes), len(d.Coupons), len(d.VisitEvents), len(d.Seasons), activeID, len(d.MissionCards))
	d.Mu.RUnlock()
	return nil
}

func loadTemplateItems(ctx context.Context, pool *pgxpool.Pool, kind string, equip int, stockID bool) ([]*ItemsModel, error) {
	rows, err := queryMaps(ctx, pool, `SELECT item_id, name, item_count FROM system_template_items WHERE kind = $1 ORDER BY seq ASC`, kind)
	if err != nil {
		return nil, err
	}
	out := make([]*ItemsModel, 0, len(rows))
	for _, x := range rows {
		it := NewItemsModel(AsInt(x["item_id"]), AsStr(x["name"]), equip, AsU32(x["item_count"]))
		if stockID {
			it.ObjectID = int64(ValidateStockID(it.ID))
		}
		out = append(out, it)
	}
	return out, nil
}

func loadCafes(ctx context.Context, pool *pgxpool.Pool) ([]PCCafeModel, error) {
	rows, err := queryMaps(ctx, pool, `SELECT cafe_type, exp_up, point_up FROM system_pc_cafes ORDER BY cafe_type ASC`)
	if err != nil {
		return nil, err
	}
	byType := make(map[string]int)
	var out []PCCafeModel
	for _, x := range rows {
		t := AsStr(x["cafe_type"])
		if _, exists := byType[t]; exists {
			continue
		}
		typ, ok := CafeEnum[strings.ToLower(t)]
		if !ok {
			typ = AsInt(t)
		}
		byType[t] = len(out)
		out = append(out, PCCafeModel{
			Type:    typ,
			ExpUp:   AsInt(x["exp_up"]),
			PointUp: AsInt(x["point_up"]),
		})
	}
	if len(byType) > 0 {
		rwRows, err := queryMaps(ctx, pool, `SELECT cafe_type, item_id, name FROM system_pc_cafe_rewards ORDER BY cafe_type ASC, seq ASC`)
		if err != nil {
			return nil, err
		}
		for _, x := range rwRows {
			idx, ok := byType[AsStr(x["cafe_type"])]
			if !ok {
				continue
			}
			it := NewItemsModel(AsInt(x["item_id"]), AsStr(x["name"]), ItemEquipCafePC, 1)
			it.ObjectID = int64(ValidateStockID(it.ID))
			out[idx].Rewards = append(out[idx].Rewards, it)
		}
	}
	return out, nil
}

func (d *DataStore) LoadBattlePass(ctx context.Context, pool *pgxpool.Pool, now time.Time) error {
	sRows, err := queryMaps(ctx, pool, `SELECT season_id, name, description, enabled, enabled_for_free, enabled_for_premium, price, start_date, end_date, max_daily_points FROM system_battlepass_seasons ORDER BY season_id ASC`)
	if err != nil {
		return err
	}
	seasons := make([]*BattlePassSeason, 0, len(sRows))
	byID := make(map[int]*BattlePassSeason, len(sRows))
	for _, x := range sRows {
		s := &BattlePassSeason{
			SeasonID:          AsStr(x["season_id"]),
			Name:              AsStr(x["name"]),
			SeasonEnabled:     AsInt(x["enabled"]),
			EnabledForFree:    AsBool(x["enabled_for_free"]),
			EnabledForPremium: AsBool(x["enabled_for_premium"]),
			StartDate:         AsStr(x["start_date"]),
			EndDate:           AsStr(x["end_date"]),
			MaxDailyPoints:    AsInt(x["max_daily_points"]),
			Price:             AsStr(x["price"]),
		}
		byID[AsInt(x["season_id"])] = s
		seasons = append(seasons, s)
	}
	cRows, err := queryMaps(ctx, pool, `SELECT season_id, card_number, required_exp, normal_card, premium_card_a, premium_card_b FROM system_battlepass_cards ORDER BY season_id ASC, card_number ASC`)
	if err != nil {
		return err
	}
	for _, x := range cRows {
		if s, ok := byID[AsInt(x["season_id"])]; ok {
			s.Cards = append(s.Cards, BattlePassCard{
				Number:       AsInt(x["card_number"]),
				RequiredExp:  AsInt(x["required_exp"]),
				NormalCard:   AsInt(x["normal_card"]),
				PremiumCardA: AsInt(x["premium_card_a"]),
				PremiumCardB: AsInt(x["premium_card_b"]),
			})
		}
	}
	d.Mu.Lock()
	d.Seasons = seasons
	act := activeSeasonFromList(seasons, now)
	if act == nil && len(seasons) > 0 {
		act = seasons[0]
	}
	d.ActiveSeason = act
	if act != nil {
		d.BPCards = act.Cards
	} else {
		d.BPCards = nil
	}
	d.Mu.Unlock()
	return nil
}

func activeSeasonFromList(seasons []*BattlePassSeason, now time.Time) *BattlePassSeason {
	nowSec := now.Unix()
	loc := now.Location()
	if loc == nil {
		loc = time.UTC
	}
	isFmt := func(d string) bool {
		if len(d) != 10 {
			return false
		}
		for i := 0; i < 10; i++ {
			if d[i] < '0' || d[i] > '9' {
				return false
			}
		}
		mm, _ := strconv.Atoi(d[2:4])
		dd, _ := strconv.Atoi(d[4:6])
		hh, _ := strconv.Atoi(d[6:8])
		ss, _ := strconv.Atoi(d[8:10])
		return mm >= 1 && mm <= 12 && dd >= 1 && dd <= 31 && hh <= 23 && ss <= 59
	}
	toUnix := func(d string) int64 {
		yy, _ := strconv.Atoi(d[0:2])
		mm, _ := strconv.Atoi(d[2:4])
		dd, _ := strconv.Atoi(d[4:6])
		hh, _ := strconv.Atoi(d[6:8])
		ss, _ := strconv.Atoi(d[8:10])
		return time.Date(2000+yy, time.Month(mm), dd, hh, ss, 0, 0, loc).Unix()
	}
	for _, s := range seasons {
		if s.StartDate == "" || s.EndDate == "" {
			continue
		}
		var start, end int64
		if isFmt(s.StartDate) {
			start = toUnix(s.StartDate)
		} else if n, err := strconv.ParseInt(s.StartDate, 10, 64); err == nil {
			start = n
		} else {
			continue
		}
		if isFmt(s.EndDate) {
			end = toUnix(s.EndDate)
		} else if n, err := strconv.ParseInt(s.EndDate, 10, 64); err == nil {
			end = n
		} else {
			continue
		}
		if nowSec >= start && nowSec <= end && s.SeasonEnabled == 1 {
			return s
		}
	}
	return nil
}

func (d *DataStore) ActiveSeasonAt(now time.Time) *BattlePassSeason {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	return activeSeasonFromList(d.Seasons, now)
}

func (d *DataStore) BPLevelInfo(playerExp int) (currentLevel, completedLevel int) {
	d.Mu.RLock()
	var src []BattlePassCard
	if len(d.Seasons) > 0 {
		src = d.Seasons[0].Cards
	}
	cards := append([]BattlePassCard(nil), src...)
	d.Mu.RUnlock()

	if len(cards) == 0 {
		return 1, 0
	}
	sort.Slice(cards, func(i, j int) bool { return cards[i].Number < cards[j].Number })
	completed := 0
	if playerExp > 0 {
		for _, c := range cards {
			if playerExp >= c.RequiredExp {
				completed = c.Number
			} else {
				break
			}
		}
	}
	current := 1
	if playerExp > 0 {
		last := cards[len(cards)-1]
		if playerExp >= last.RequiredExp {
			current = last.Number
		} else {
			found := false
			for _, c := range cards {
				if playerExp < c.RequiredExp {
					current = c.Number
					found = true
					break
				}
			}
			if !found {
				current = 1
			}
		}
	}
	last := cards[len(cards)-1]
	inCards := false
	for _, c := range cards {
		if c.Number == current {
			inCards = true
			break
		}
	}
	if !(current == last.Number && playerExp >= last.RequiredExp) && !inCards {
		return 1, 0
	}
	return current, completed
}

var missionFiles = []struct {
	name      string
	missionID int
}{
	{"TutorialCard_Russia", 1}, {"Dino_Tutorial", 2}, {"Human_Tutorial", 3}, {"AssaultCard", 5},
	{"BackUpCard", 6}, {"InfiltrationCard", 7}, {"SpecialCard", 8}, {"DefconCard", 9},
	{"Commissioned_o", 10}, {"Company_o", 11}, {"Field_o", 12}, {"EventCard", 13},
	{"Dino_Basic", 14}, {"Human_Basic", 15}, {"Dino_Intensify", 16}, {"Human_Intensify", 17},
}

func LoadMissionCards(dataDir string) ([]MissionCardModel, []MissionCardAwards, []MissionItem) {
	var out []MissionCardModel
	var cardAwards []MissionCardAwards
	var items []MissionItem

	for _, mf := range missionFiles {
		file := filepath.Join(dataDir, "Missions", mf.name+".mqf")
		b, err := os.ReadFile(file)
		if err != nil || len(b) < 24 {
			continue
		}
		o := 4
		questType := int(int32(binary.LittleEndian.Uint32(b[o : o+4])))
		o += 4 + 16
		v1, v2 := 0, 0
		for i := 0; i < 40; i++ {
			if o+8 > len(b) {
				break
			}
			missionBID := v2
			v2++
			cardBID := v1
			if v2 == 4 {
				v2 = 0
				v1++
			}
			o += 2 // ReqType
			typ := int(b[o])
			mapID := int(b[o+1])
			limit := int(b[o+2])
			weaponClass := int(b[o+3])
			o += 4
			weaponID := int(binary.LittleEndian.Uint16(b[o : o+2]))
			o += 2
			out = append(out, MissionCardModel{
				MissionID:      mf.missionID,
				CardBasicID:    cardBID,
				MissionBasicID: missionBID,
				ArrayIdx:       cardBID*4 + missionBID,
				Flag:           15 << uint(4*missionBID),
				MissionLimit:   limit,
				MissionType:    typ,
				MapID:          mapID,
				WeaponReq:      weaponClass,
				WeaponReqID:    weaponID,
			})
			if questType == 1 {
				o += 24
			}
		}
		per := 1
		if questType == 2 {
			per = 5
		}
		short := false
		for card := 0; card < 10; card++ {
			if o+12 > len(b) {
				short = true
				break
			}
			gold := int(int32(binary.LittleEndian.Uint32(b[o : o+4])))
			exp := int(int32(binary.LittleEndian.Uint32(b[o+4 : o+8])))
			medals := int(int32(binary.LittleEndian.Uint32(b[o+8 : o+12])))
			o += 12 + per*16
			finalExp := exp
			if questType == 1 {
				finalExp = exp * 10
			}
			a := MissionCardAwards{
				ID:   mf.missionID,
				Card: card,
				Exp:  finalExp,
				Gold: gold,
			}
			if medals >= 1 && medals <= 50 {
				a.Ribbon++
			} else if medals >= 51 && medals <= 100 {
				a.Ensign++
			} else if medals >= 101 && medals <= 116 {
				a.Medal++
			}
			if !(a.Ensign == 0 && a.Medal == 0 && a.Ribbon == 0 && a.Exp == 0 && a.Gold == 0) {
				cardAwards = append(cardAwards, a)
			}
		}
		if !short && questType == 2 {
			o += 12
			for i := 0; i < 5; i++ {
				if o+16 > len(b) {
					break
				}
				unk := int(int32(binary.LittleEndian.Uint32(b[o : o+4])))
				itemID := int(int32(binary.LittleEndian.Uint32(b[o+8 : o+12])))
				count := binary.LittleEndian.Uint32(b[o+12 : o+16])
				o += 16
				if unk > 0 {
					items = append(items, MissionItem{
						MissionID: mf.missionID,
						Item:      NewItemsModel(itemID, "Mission Item", ItemEquipDurable, count),
					})
				}
			}
		}
	}
	return out, cardAwards, items
}

func (d *DataStore) MissionCardFlags(missionID int, progress []byte) [20]byte {
	var out [20]byte
	if missionID == 0 {
		return out
	}
	cards := d.GetMissionCards(missionID, -1)
	if len(cards) == 0 {
		return out
	}
	for cb := 0; cb < 10; cb++ {
		num := 0
		for _, c := range cards {
			if c.CardBasicID == cb && c.ArrayIdx >= 0 && c.ArrayIdx < len(progress) && int(progress[c.ArrayIdx]) >= c.MissionLimit {
				num |= c.Flag
			}
		}
		out[cb*2] = byte(num & 0xff)
		out[cb*2+1] = byte((num >> 8) & 0xff)
	}
	return out
}

func (d *DataStore) LoadRandomBoxes(ctx context.Context, pool *pgxpool.Pool) error {
	rows, err := queryMaps(ctx, pool, `SELECT box_id, items_count FROM system_random_boxes ORDER BY box_id ASC`)
	if err != nil {
		return err
	}
	boxes := make(map[int]*RandomBoxModel)
	for _, x := range rows {
		id := AsInt(x["box_id"])
		if _, ok := boxes[id]; !ok {
			boxes[id] = &RandomBoxModel{ItemsCount: AsInt(x["items_count"])}
		}
	}
	if len(boxes) > 0 {
		rwRows, err := queryMaps(ctx, pool, `SELECT box_id, idx, good_id, percent, is_special FROM system_random_box_rewards ORDER BY box_id ASC, seq ASC`)
		if err != nil {
			return err
		}
		for _, x := range rwRows {
			if b, ok := boxes[AsInt(x["box_id"])]; ok {
				b.Items = append(b.Items, RandomBoxItem{
					Index:   AsInt(x["idx"]),
					GoodsID: AsInt(x["good_id"]),
					Percent: AsInt(x["percent"]),
					Special: AsBool(x["is_special"]),
				})
			}
		}
	} else {
		log.Printf("[data] system_random_boxes empty")
	}

	type pair struct {
		id  int
		box *RandomBoxModel
	}
	list := make([]pair, 0, len(boxes))
	for id, b := range boxes {
		lo, hi := 100, 0
		for _, it := range b.Items {
			if it.Percent < lo {
				lo = it.Percent
			}
			if it.Percent > hi {
				hi = it.Percent
			}
		}
		b.MinPercent = lo
		b.MaxPercent = hi
		list = append(list, pair{id: id, box: b})
	}
	sort.Slice(list, func(i, j int) bool { return list[i].id < list[j].id })
	if len(list) > 500 {
		list = list[:500]
	}

	var raw []byte
	if len(list) > 0 {
		raw = make([]byte, len(list)*24928)
		for i, entry := range list {
			off := i * 24928
			raw[off] = 3
			binary.LittleEndian.PutUint32(raw[off+4:off+8], uint32(int32(entry.id)))
			n := len(entry.box.Items)
			if n > 100 {
				n = 100
			}
			raw[off+524] = byte(n)
			for k := 0; k < n; k++ {
				ro := off + k*244
				raw[ro+529] = 1
				binary.LittleEndian.PutUint32(raw[ro+532:ro+536], uint32(int32(entry.box.Items[k].GoodsID)))
			}
		}
	}

	d.Mu.Lock()
	d.RandomBoxes = boxes
	d.RandomBoxRaw = raw
	d.Mu.Unlock()
	return nil
}

func (d *DataStore) GetMissionCards(missionID, cardBasicID int) []MissionCardModel {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	var out []MissionCardModel
	for _, c := range d.MissionCards {
		if c.MissionID == missionID && (cardBasicID == -1 || (cardBasicID >= 0 && c.CardBasicID == cardBasicID)) {
			out = append(out, c)
		}
	}
	return out
}

func (d *DataStore) GetMissionCardAward(missionID, card int) *MissionCardAwards {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	for i := range d.MissionCardAwards {
		if d.MissionCardAwards[i].ID == missionID && d.MissionCardAwards[i].Card == card {
			cp := d.MissionCardAwards[i]
			return &cp
		}
	}
	return nil
}

func (d *DataStore) GetMissionAward(id int) *MissionAwards {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	for i := range d.MissionAwards {
		if d.MissionAwards[i].ID == id {
			cp := d.MissionAwards[i]
			return &cp
		}
	}
	return nil
}

func (d *DataStore) GetMissionItems(id int) []*ItemsModel {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	var out []*ItemsModel
	for _, m := range d.MissionItems {
		if m.MissionID == id {
			out = append(out, m.Item)
		}
	}
	return out
}

func (d *DataStore) RunningQuestEvent(now time.Time) *EventQuestModel {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	n := NowNum64(now, "yyMMddHHmm")
	for i := range d.QuestEvents {
		if d.QuestEvents[i].BeginDate <= n && n < d.QuestEvents[i].EndedDate {
			cp := d.QuestEvents[i]
			return &cp
		}
	}
	return nil
}

func (d *DataStore) RunningLoginEvent(now time.Time) *EventLoginModel {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	n := NowNum64(now, "yyMMddHHmm")
	for i := range d.LoginEvents {
		if d.LoginEvents[i].BeginDate <= n && n < d.LoginEvents[i].EndedDate {
			cp := d.LoginEvents[i]
			return &cp
		}
	}
	return nil
}

func (d *DataStore) RunningVisitEvent(now time.Time) *EventVisitModel {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	n := NowNum64(now, "yyMMddHHmm")
	for i := range d.VisitEvents {
		if d.VisitEvents[i].BeginDate <= n && n < d.VisitEvents[i].EndedDate {
			cp := d.VisitEvents[i]
			return &cp
		}
	}
	return nil
}

func (d *DataStore) RunningXmasEvent(now time.Time) *EventXmasModel {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	n := NowNum64(now, "yyMMddHHmm")
	for i := range d.XmasEvents {
		if d.XmasEvents[i].BeginDate <= n && n < d.XmasEvents[i].EndedDate {
			cp := d.XmasEvents[i]
			return &cp
		}
	}
	return nil
}

func (d *DataStore) VisitEventByID(id int) *EventVisitModel {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	for i := range d.VisitEvents {
		if d.VisitEvents[i].ID == id {
			cp := d.VisitEvents[i]
			return &cp
		}
	}
	return nil
}

func VisitEventEnabled(e *EventVisitModel, now time.Time) bool {
	if e == nil {
		return false
	}
	n := NowNum64(now, "yyMMddHHmm")
	return e.BeginDate <= n && n < e.EndedDate
}

func (d *DataStore) GetPCCafe(typ int) *PCCafeModel {
	d.Mu.RLock()
	defer d.Mu.RUnlock()
	for i := range d.Cafes {
		if d.Cafes[i].Type == typ {
			cp := d.Cafes[i]
			return &cp
		}
	}
	return nil
}

func (d *DataStore) GetPCCafeRewards(typ int) []*ItemsModel {
	c := d.GetPCCafe(typ)
	if c == nil {
		return nil
	}
	return c.Rewards
}
