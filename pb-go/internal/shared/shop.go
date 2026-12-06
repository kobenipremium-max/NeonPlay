package shared

import (
	"bytes"
	"compress/zlib"
	"context"
	"encoding/binary"
	"fmt"
	"log"
	"math"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"
)

const (
	ItemTagNone   = 0
	ItemTagNew    = 1
	ItemTagHot    = 2
	ItemTagEvent  = 3
	ItemTagPcCafe = 4
	ItemTagSale   = 5
)

type GoodsItem struct {
	ID         int
	PriceGold  int
	PriceCash  int
	AuthType   int
	BuyType2   int
	BuyType3   int
	Title      int
	Visibility int
	StarGold   int
	StarCash   int
	Tag        int
	Item       *ItemsModel
}

func NewGoodsItem() *GoodsItem {
	return &GoodsItem{
		Item: NewItemsModel(0, "", ItemEquipDurable, 0),
	}
}

type ItemsRepair struct {
	ID       int
	Point    int
	Cash     int
	Quantity uint32
	Enable   bool
}

type ShopData struct {
	Buffer     []byte
	ItemsCount int
	Offset     int
}

type ItemsLimited struct {
	GoodID       int
	ItemID       int
	VariantIndex int
	StartDate    int64
	EndDate      int64
	SaleType     int
	InitialStock uint32
	Remain       uint32
	Enabled      bool
	ItemCount    int
	CashPrice    int
	GoldPrice    int
}

type ShopStore struct {
	Mu sync.RWMutex

	All     []*GoodsItem
	Buyable []*GoodsItem
	Unique  map[int]*GoodsItem
	Repairs []ItemsRepair
	Limited []*ItemsLimited
	Tags    map[int]bool
	Set4p   int

	FlashSaleGoodIDs   []int
	FlashSaleStartDate uint32
	FlashSaleEndMinute int

	Mt1          []ShopData
	Mt2          []ShopData
	Goods        []ShopData
	Items        []ShopData
	ItemRepairs  []ShopData
	TotalGoods   int
	TotalItems   int
	TotalMt1     int
	TotalMt2     int
	TotalRepairs int

	PackedGoodsIDs map[int]bool
	PackedGoods    []byte
	PackedItems    []byte
	PackedRepairs  []byte
	PackedMt1      []byte
	PackedMt2      []byte
	CatalogVersion int32

	BattleBoxes []ShopData
	TotalBoxes  int
}

func NewShopStore() *ShopStore {
	return &ShopStore{
		Unique:         make(map[int]*GoodsItem),
		Tags:           make(map[int]bool),
		PackedGoodsIDs: make(map[int]bool),
	}
}

func ZlibCompress(raw []byte) []byte {
	var buf bytes.Buffer
	w, err := zlib.NewWriterLevel(&buf, 6)
	if err != nil {
		return nil
	}
	_, _ = w.Write(raw)
	_ = w.Close()
	return buf.Bytes()
}

func csvField(v any) []string {
	s := strings.ReplaceAll(AsStr(v), ";", ",")
	parts := strings.Split(s, ",")
	for i := range parts {
		parts[i] = strings.TrimSpace(parts[i])
	}
	return parts
}

func tryIntStr(s string) (int, bool) {
	t := strings.TrimSpace(s)
	if t == "" {
		return 0, false
	}
	n, err := strconv.ParseInt(t, 10, 64)
	if err != nil || n > math.MaxInt32 || n < math.MinInt32 {
		return 0, false
	}
	return int(n), true
}

func tryUIntStr(s string) (uint32, bool) {
	t := strings.TrimSpace(s)
	if t == "" || strings.HasPrefix(t, "-") {
		return 0, false
	}
	t = strings.TrimPrefix(t, "+")
	n, err := strconv.ParseUint(t, 10, 64)
	if err != nil || n > math.MaxUint32 {
		return 0, false
	}
	return uint32(n), true
}

func pad2Signed(n int) string {
	if n < 0 {
		return fmt.Sprintf("-%02d", -n)
	}
	return fmt.Sprintf("%02d", n)
}

func shopPercentage(total, pct int) int {
	return int(int32(total) * int32(pct) / 100)
}

func (s *ShopStore) isRepairableItemLocked(id int) bool {
	for _, r := range s.Repairs {
		if r.ID == id {
			return true
		}
	}
	return false
}

func (s *ShopStore) addGoodLocked(g *GoodsItem, capped, junk bool, emitted *int) {
	s.All = append(s.All, g)
	if g.Visibility != 2 && g.Visibility != 4 {
		if !capped {
			s.Buyable = append(s.Buyable, g)
		} else if !junk && *emitted < 4 {
			s.Buyable = append(s.Buyable, g)
			*emitted++
		}
	}
	if _, exists := s.Unique[g.Item.ID]; !exists && g.AuthType > 0 {
		s.Unique[g.Item.ID] = g
		if g.Visibility == 4 {
			s.Set4p++
		}
	}
}

func (s *ShopStore) loadRepairableItemsLocked(ctx context.Context, pool *pgxpool.Pool, typ int) {
	rows, err := queryMaps(ctx, pool, `SELECT * FROM system_shop_repair`)
	if err != nil {
		log.Printf("[shop] LoadRepairableItems: %v", err)
		return
	}
	for _, x := range rows {
		r := ItemsRepair{
			ID:       AsInt(x["item_id"]),
			Point:    AsInt(x["price_gold"]),
			Cash:     AsInt(x["price_cash"]),
			Quantity: AsU32(x["quantity"]),
			Enable:   AsBool(x["repairable"]),
		}
		if typ == 1 && r.Enable && r.Quantity <= 100 {
			s.Repairs = append(s.Repairs, r)
		}
	}
}

func (s *ShopStore) loadShopItemsLocked(ctx context.Context, pool *pgxpool.Pool, typ int) {
	rows, err := queryMaps(ctx, pool, `SELECT * FROM system_shop`)
	if err != nil {
		log.Printf("[shop] LoadShopItems: %v", err)
		return
	}
	for _, x := range rows {
		itemID := AsInt(x["item_id"])
		counts := csvField(Col(x, "item_count_list"))
		cash := csvField(x["price_cash_list"])
		gold := csvField(x["price_gold_list"])
		codes := csvField(x["variant_code_list"])
		n := len(counts)
		for len(cash) < n {
			cash = append(cash, "0")
		}
		for len(gold) < n {
			gold = append(gold, "0")
		}
		hasPriced := false
		for p := 0; p < n; p++ {
			pc, _ := tryIntStr(cash[p])
			pg, _ := tryIntStr(gold[p])
			if pc > 0 || pg > 0 {
				hasPriced = true
			}
		}
		emitted := 0
		for vi, countStr := range counts {
			idx := vi + 1
			cnt, ok := tryUIntStr(countStr)
			if !ok {
				continue
			}
			pc, ok1 := tryIntStr(cash[vi])
			pg, ok2 := tryIntStr(gold[vi])
			if !ok1 || !ok2 {
				continue
			}
			cat := itemID / 100000
			special := cat == 22 || cat == 26 || cat == 36 || cat == 37 || cat == 40
			suffix := pad2Signed(idx)
			if special {
				suffix = "00"
			}
			if len(codes) >= idx {
				if vc, ok := tryIntStr(codes[vi]); ok {
					suffix = pad2Signed(vc)
				}
			}
			gid, ok := tryIntStr(fmt.Sprintf("%d%s", itemID, suffix))
			if !ok {
				continue
			}
			g := NewGoodsItem()
			g.ID = gid
			g.PriceGold = ItemPrice(pg)
			g.PriceCash = ItemPrice(pc)
			if AsBool(x["item_visible"]) {
				g.Visibility = 0
			} else {
				g.Visibility = 4
			}
			disc := AsInt(x["discount_percent"])
			if g.Visibility == 4 {
				disc = 0
			}
			if disc > 0 && g.PriceCash > 1 {
				g.StarCash = int(int32(g.PriceCash) * 255)
				g.PriceCash = shopPercentage(g.PriceCash, disc)
			}
			if disc > 0 && g.PriceGold > 1 {
				g.StarGold = int(int32(g.PriceGold) * 255)
				g.PriceGold = shopPercentage(g.PriceGold, disc)
			}
			tag := AsInt(x["shop_tag"])
			g.Tag = tag & 0xff
			if tag >= 1 && tag <= 255 {
				s.Tags[tag] = true
			}
			g.Title = AsInt(x["title_requi"])
			g.AuthType = AsInt(x["item_consume"])
			if g.AuthType == 2 {
				g.BuyType2 = 1
			} else if s.isRepairableItemLocked(itemID) {
				g.BuyType2 = 2
			} else {
				g.BuyType2 = 1
			}
			if g.AuthType == 1 {
				g.BuyType3 = 2
			} else {
				g.BuyType3 = 1
			}
			g.Item.SetItemID(itemID)
			name := AsStr(x["item_name"])
			switch g.AuthType {
			case 1:
				g.Item.Name = fmt.Sprintf("%s (%d qty)", name, cnt)
			case 2:
				g.Item.Name = fmt.Sprintf("%s (%d hours)", name, cnt/3600)
			default:
				g.Item.Name = name
			}
			g.Item.Count = cnt
			junk := g.PriceCash == 0 && g.PriceGold == 0 && hasPriced
			if typ == 1 {
				s.addGoodLocked(g, true, junk, &emitted)
			} else if typ == 2 && (cat == 16 || g.Visibility == 4) {
				s.addGoodLocked(g, true, junk, &emitted)
			}
		}
	}
}

func (s *ShopStore) loadShopEffectsLocked(ctx context.Context, pool *pgxpool.Pool, typ int) {
	rows, err := queryMaps(ctx, pool, `SELECT * FROM system_shop_effects`)
	if err != nil {
		log.Printf("[shop] LoadShopEffects: %v", err)
		return
	}
	for _, x := range rows {
		couponID := AsInt(x["coupon_id"])
		if couponID == 1700017 {
			continue // Dropped weapons are available to all players.
		}
		days := csvField(x["coupon_count_day_list"])
		cash := csvField(x["price_cash_list"])
		gold := csvField(x["price_gold_list"])
		if len(days) != len(cash) || len(days) != len(gold) {
			continue
		}
		cs := strconv.Itoa(couponID)
		if len(cs) < 7 {
			continue
		}
		for vi, dStr := range days {
			idx := vi + 1
			dayCount, ok := tryIntStr(dStr)
			pc, ok1 := tryIntStr(cash[vi])
			pg, ok2 := tryIntStr(gold[vi])
			if !ok || !ok1 || !ok2 {
				continue
			}
			if dayCount >= 100 {
				dayCount = 100
			}
			itemID, ok := tryIntStr(cs[0:2] + pad2Signed(dayCount) + cs[4:7])
			gid, okG := tryIntStr(fmt.Sprintf("%d%s", couponID, pad2Signed(idx)))
			if !ok || !okG {
				continue
			}
			g := NewGoodsItem()
			g.ID = gid
			g.PriceGold = ItemPrice(pg)
			g.PriceCash = ItemPrice(pc)
			disc := AsInt(x["discount_percent"])
			if disc > 0 && g.PriceCash > 1 {
				g.StarCash = int(int32(g.PriceCash) * 255)
				g.PriceCash = shopPercentage(g.PriceCash, disc)
			}
			if disc > 0 && g.PriceGold > 1 {
				// C# quirk preserved verbatim from shop.ts:158
				g.PriceGold = int(int32(g.PriceGold) * 255)
				g.PriceGold = shopPercentage(g.PriceGold, disc)
			}
			tag := AsInt(x["shop_tag"])
			if couponID == 1700034 && tag == ItemTagPcCafe {
				tag = 0 // C4 Speed Kit is offered in the regular shop.
			}
			g.Tag = tag & 0xff
			if tag >= 1 && tag <= 255 {
				s.Tags[tag] = true
			}
			g.AuthType = 1
			g.BuyType2 = 1
			g.BuyType3 = 2
			if AsBool(x["coupon_visible"]) {
				g.Visibility = 0
			} else {
				g.Visibility = 4
			}
			g.Item.SetItemID(itemID)
			g.Item.Name = fmt.Sprintf("%s (%d days)", AsStr(x["coupon_name"]), dayCount)
			g.Item.Count = 1
			dummy := 0
			if typ == 1 {
				s.addGoodLocked(g, false, false, &dummy)
			} else if typ == 2 && itemID/100000 == 16 {
				s.addGoodLocked(g, false, false, &dummy)
			}
		}
	}
}

func (s *ShopStore) loadShopSetsLocked(ctx context.Context, pool *pgxpool.Pool) {
	rows, err := queryMaps(ctx, pool, `SELECT count(*) AS n FROM system_shop_sets WHERE visible = 'True'`)
	if err != nil {
		log.Printf("[shop] LoadShopSets: %v", err)
		return
	}
	if len(rows) > 0 && AsInt(rows[0]["n"]) > 0 {
		log.Printf("[shop] WARNING %d visible system_shop_sets (set goods not ported)", AsInt(rows[0]["n"]))
	}
}

func (s *ShopStore) loadLimitedItemsLocked(ctx context.Context, pool *pgxpool.Pool) {
	s.Limited = nil
	rows, err := queryMaps(ctx, pool, `SELECT * FROM system_shop WHERE count_limited IS NOT NULL AND count_limited > 0`)
	if err != nil {
		log.Printf("[shop] LoadLimitedItems: %v", err)
		return
	}
	for _, x := range rows {
		itemID := AsInt(x["item_id"])
		cat := itemID / 100000
		special := cat == 22 || cat == 26 || cat == 36 || cat == 37 || cat == 40
		suf := "01"
		if special {
			suf = "00"
		}
		gid, ok := tryIntStr(fmt.Sprintf("%d%s", itemID, suf))
		if !ok {
			continue
		}
		stock := AsU32(x["count_limited"])
		saleType := 2
		if x["sale_type"] != nil {
			saleType = AsInt(x["sale_type"])
		}
		cnt, _ := tryIntStr(csvField(Col(x, "item_count_list"))[0])
		cash, _ := tryIntStr(csvField(x["price_cash_list"])[0])
		gold, _ := tryIntStr(csvField(x["price_gold_list"])[0])
		s.Limited = append(s.Limited, &ItemsLimited{
			GoodID:       gid,
			ItemID:       itemID,
			VariantIndex: 1,
			StartDate:    AsInt64(x["start_date"]),
			EndDate:      AsInt64(x["end_date"]),
			SaleType:     saleType,
			InitialStock: stock,
			Remain:       stock,
			Enabled:      true,
			ItemCount:    cnt,
			CashPrice:    ItemPrice(cash),
			GoldPrice:    ItemPrice(gold),
		})
	}
}

func (s *ShopStore) loadFlashSaleLocked(ctx context.Context, pool *pgxpool.Pool, nowT time.Time) {
	s.FlashSaleGoodIDs = nil
	s.FlashSaleStartDate = 0
	s.FlashSaleEndMinute = 0
	now := int64(NowNum(nowT, "yyMMddHHmm"))
	rows, err := queryMaps(ctx, pool,
		`SELECT l.item_id, l.variant_index, l.start_date, l.end_date, s.variant_code_list FROM system_shop_limited l
		 JOIN system_shop s ON s.item_id = l.item_id WHERE l.enabled = TRUE AND s.item_visible = TRUE
		 AND l.start_date <= $1 AND l.end_date >= $1 ORDER BY l.id LIMIT 3`, now)
	if err != nil {
		log.Printf("[shop] LoadFlashSale: %v", err)
		return
	}
	var ids []int
	var start, end int64
	for _, x := range rows {
		codes := strings.Split(AsStr(x["variant_code_list"]), ",")
		vi := AsInt(x["variant_index"])
		if vi < 1 || vi > len(codes) {
			vi = 1
		}
		code, ok := tryIntStr(codes[vi-1])
		if !ok {
			continue
		}
		ids = append(ids, AsInt(x["item_id"])*100+code)
		sd := AsInt64(x["start_date"])
		ed := AsInt64(x["end_date"])
		if start == 0 || sd < start {
			start = sd
		}
		if end == 0 || ed < end {
			end = ed
		}
	}
	if len(ids) == 0 {
		return
	}
	s.FlashSaleGoodIDs = ids
	s.FlashSaleStartDate = uint32(start)
	if end/10000 > now/10000 {
		s.FlashSaleEndMinute = 1439
	} else {
		s.FlashSaleEndMinute = int((end%10000)/100)*60 + int(end%100)
	}
}

func makePages[T any](list []T, per, size int, write func(buf []byte, off int, item T)) []ShopData {
	var out []ShopData
	for p := 0; p*per < len(list); p++ {
		end := (p + 1) * per
		if end > len(list) {
			end = len(list)
		}
		part := list[p*per : end]
		buf := make([]byte, len(part)*size)
		for i, x := range part {
			write(buf, i*size, x)
		}
		out = append(out, ShopData{Buffer: buf, ItemsCount: len(part), Offset: p * per})
	}
	return out
}

func writeMatchingRecord(buf []byte, o int, g *GoodsItem) {
	binary.LittleEndian.PutUint32(buf[o:], uint32(g.ID))
	binary.LittleEndian.PutUint32(buf[o+4:], uint32(g.Item.ID))
	binary.LittleEndian.PutUint32(buf[o+8:], g.Item.Count)
	binary.LittleEndian.PutUint32(buf[o+12:], 0)
}

func (s *ShopStore) buildMatchingLocked() {
	priced := make(map[int]bool)
	for _, g := range s.All {
		if g.PriceCash > 0 || g.PriceGold > 0 {
			priced[g.Item.ID] = true
		}
	}
	eligible := func(g *GoodsItem) bool {
		return g.Visibility != 4 && (g.PriceCash > 0 || g.PriceGold > 0 || !priced[g.Item.ID])
	}
	match := func(g *GoodsItem, f int) bool {
		return eligible(g) && (g.Tag != ItemTagPcCafe || f != 0) && ((g.Tag == ItemTagPcCafe && f > 0) || g.Visibility != 2)
	}
	var mt1, goods, mt2 []*GoodsItem
	for _, g := range s.All {
		if g.Item.Count == 0 {
			continue
		}
		if match(g, 0) {
			mt1 = append(mt1, g)
		}
		if g.Visibility < 2 || g.Visibility == 4 {
			goods = append(goods, g)
		}
		if match(g, 1) {
			mt2 = append(mt2, g)
		}
	}
	s.TotalMt1 = len(mt1)
	s.TotalGoods = len(goods)
	s.TotalMt2 = len(mt2)
	s.Mt1 = makePages(mt1, 500, 16, writeMatchingRecord)
	s.Mt2 = makePages(mt2, 500, 16, writeMatchingRecord)
	s.Goods = makePages(goods, 50, 128, func(buf []byte, o int, g *GoodsItem) {
		binary.LittleEndian.PutUint32(buf[o:], uint32(g.ID))
		buf[o+4] = 1
		if g.Visibility == 4 {
			buf[o+5] = 4
		} else {
			buf[o+5] = 1
		}
		binary.LittleEndian.PutUint32(buf[o+6:], uint32(g.PriceGold))
		binary.LittleEndian.PutUint32(buf[o+10:], uint32(g.PriceCash))
		buf[o+18] = byte(g.Tag)
		star := 0
		if g.StarCash > 0 {
			star = g.StarCash
		} else if g.StarGold > 0 {
			star = g.StarGold
		}
		binary.LittleEndian.PutUint32(buf[o+22:], uint32(star))
	})
}

func (s *ShopStore) buildUniqueAndRepairsLocked() {
	uniq := make([]*GoodsItem, 0, len(s.Unique))
	for _, g := range s.Unique {
		uniq = append(uniq, g)
	}
	sort.Slice(uniq, func(i, j int) bool { return uniq[i].Item.ID < uniq[j].Item.ID })
	filtered := make([]*GoodsItem, 0, len(uniq))
	for _, g := range uniq {
		if g.Visibility != 1 && g.Visibility != 3 {
			filtered = append(filtered, g)
		}
	}
	s.TotalItems = len(filtered)
	s.Items = makePages(filtered, 800, 11, func(buf []byte, o int, g *GoodsItem) {
		binary.LittleEndian.PutUint32(buf[o:], uint32(g.Item.ID))
		buf[o+4] = byte(g.AuthType)
		buf[o+5] = byte(g.BuyType2)
		buf[o+6] = byte(g.BuyType3)
		buf[o+7] = byte(g.Title)
		if g.Title != 0 {
			buf[o+8] = 2
		}
	})
	div := func(a, b int) uint32 {
		if b == 0 {
			return uint32(0x80000000) // int32 MinValue matching JS -2147483648
		}
		return uint32(int32(a / b))
	}
	s.TotalRepairs = len(s.Repairs)
	s.ItemRepairs = makePages(s.Repairs, 100, 16, func(buf []byte, o int, r ItemsRepair) {
		binary.LittleEndian.PutUint32(buf[o:], uint32(r.ID))
		binary.LittleEndian.PutUint32(buf[o+4:], div(r.Point, int(r.Quantity)))
		binary.LittleEndian.PutUint32(buf[o+8:], div(r.Cash, int(r.Quantity)))
		binary.LittleEndian.PutUint32(buf[o+12:], r.Quantity)
	})
}

func (s *ShopStore) buildPackedLocked() {
	limit := len(s.Buyable)
	if limit > 20000 {
		limit = 20000
	}
	list := s.Buyable[:limit]
	raw := make([]byte, len(list)*210)
	opt := func(o, k, gold, cash int, code byte) {
		b := o + 6 + k*17
		binary.LittleEndian.PutUint32(raw[b:], uint32(gold))
		binary.LittleEndian.PutUint32(raw[b+4:], uint32(cash))
		raw[b+16] = code
	}
	s.PackedGoodsIDs = make(map[int]bool, len(list))
	flashSet := make(map[int]bool, len(s.FlashSaleGoodIDs))
	for _, id := range s.FlashSaleGoodIDs {
		flashSet[id] = true
	}
	for i, g := range list {
		s.PackedGoodsIDs[g.ID] = true
		o := i * 210
		binary.LittleEndian.PutUint32(raw[o:], uint32(g.ID))
		raw[o+4] = 1
		if g.Visibility == 4 {
			raw[o+5] = 4
		} else {
			raw[o+5] = 1
		}
		opt(o, 0, g.PriceGold, g.PriceCash, 0)
		raw[o+22] = byte(g.Tag)
		if flashSet[g.ID] {
			fullGold := g.PriceGold
			if g.StarGold > 0 {
				fullGold = g.StarGold / 255
			}
			fullCash := g.PriceCash
			if g.StarCash > 0 {
				fullCash = g.StarCash / 255
			}
			promo := g.PriceCash
			if g.PriceGold > 0 {
				promo = g.PriceGold
			}
			full := fullCash
			if fullGold > 0 {
				full = fullGold
			}
			opt(o, 6, promo, g.PriceCash, 0)
			opt(o, 7, full, fullCash, 0)
			raw[o+22] = byte(g.Tag)
		}
	}
	s.PackedGoods = ZlibCompress(raw)

	rowsBuf := func(chunks []ShopData, count, maxCount, size int) []byte {
		if count > maxCount {
			count = maxCount
		}
		out := make([]byte, count*size)
		for _, c := range chunks {
			dst := c.Offset * size
			if dst >= len(out) {
				continue
			}
			copy(out[dst:], c.Buffer)
		}
		return out
	}
	s.PackedItems = ZlibCompress(rowsBuf(s.Items, s.TotalItems, 16000, 11))
	s.PackedRepairs = ZlibCompress(rowsBuf(s.ItemRepairs, s.TotalRepairs, 16000, 16))
	s.PackedMt1 = ZlibCompress(rowsBuf(s.Mt1, s.TotalMt1, 30000, 16))
	s.PackedMt2 = ZlibCompress(rowsBuf(s.Mt2, s.TotalMt2, 30000, 16))

	var h uint32 = 2166136261
	for _, buf := range [][]byte{s.PackedItems, s.PackedGoods, s.PackedMt1} {
		for _, b := range buf {
			h = (h ^ uint32(b)) * 16777619
		}
	}
	v := int32(h)
	if v == 0 {
		v = 1
	}
	s.CatalogVersion = v
}

func (s *ShopStore) loadBattleBoxesLocked(ctx context.Context, pool *pgxpool.Pool) {
	rows, err := queryMaps(ctx, pool, `SELECT coupon_id, require_tags FROM system_battle_boxes ORDER BY coupon_id ASC`)
	if err != nil {
		log.Printf("[shop] loadBattleBoxes: %v", err)
		return
	}
	type box struct {
		couponID    int
		requireTags int
	}
	seen := make(map[int]bool)
	var boxes []box
	for _, x := range rows {
		id := AsInt(x["coupon_id"])
		if seen[id] {
			continue
		}
		seen[id] = true
		boxes = append(boxes, box{couponID: id, requireTags: AsInt(x["require_tags"])})
	}
	s.TotalBoxes = len(boxes)
	s.BattleBoxes = makePages(boxes, 100, 11, func(buf []byte, o int, b box) {
		binary.LittleEndian.PutUint32(buf[o:], uint32(b.couponID))
		binary.LittleEndian.PutUint16(buf[o+4:], uint16(b.requireTags))
	})
}

func (s *ShopStore) loadTypeLocked(ctx context.Context, pool *pgxpool.Pool, typ int, now time.Time) {
	s.loadRepairableItemsLocked(ctx, pool, typ)
	s.loadShopItemsLocked(ctx, pool, typ)
	s.loadShopEffectsLocked(ctx, pool, typ)
	s.loadShopSetsLocked(ctx, pool)
	s.loadLimitedItemsLocked(ctx, pool)
	s.loadFlashSaleLocked(ctx, pool, now)
	if typ != 1 {
		return
	}
	s.buildMatchingLocked()
	s.buildUniqueAndRepairsLocked()
	s.buildPackedLocked()
}

func (s *ShopStore) LoadShop(ctx context.Context, pool *pgxpool.Pool, now time.Time) {
	s.Mu.Lock()
	defer s.Mu.Unlock()
	s.All = nil
	s.Buyable = nil
	s.Unique = make(map[int]*GoodsItem)
	s.Repairs = nil
	s.Items = nil
	s.Mt1 = nil
	s.Mt2 = nil
	s.Goods = nil
	s.ItemRepairs = nil
	s.BattleBoxes = nil
	s.PackedItems = nil
	s.PackedGoods = nil
	s.PackedRepairs = nil
	s.PackedMt1 = nil
	s.PackedMt2 = nil
	s.PackedGoodsIDs = nil
	s.Tags = make(map[int]bool)
	s.Set4p = 0

	s.loadTypeLocked(ctx, pool, 1, now)
	s.loadTypeLocked(ctx, pool, 2, now)
	s.loadBattleBoxesLocked(ctx, pool)
	log.Printf("[shop] %d goods, %d buyable, %d unique, packed goods %d, items %d, mt1 %d, mt2 %d, repairs %d, catalog %d",
		len(s.All), len(s.Buyable), len(s.Unique), len(s.PackedGoodsIDs), s.TotalItems, s.TotalMt1, s.TotalMt2, s.TotalRepairs, s.CatalogVersion)
}

func (s *ShopStore) GetGood(goodID int) *GoodsItem {
	if goodID == 0 {
		return nil
	}
	s.Mu.RLock()
	defer s.Mu.RUnlock()
	for _, g := range s.All {
		if g.ID == goodID {
			return g
		}
	}
	return nil
}

func (s *ShopStore) GetGoodByItemID(itemID int) *GoodsItem {
	if itemID == 0 {
		return nil
	}
	s.Mu.RLock()
	defer s.Mu.RUnlock()
	for _, g := range s.All {
		if g.Item.ID == itemID {
			return g
		}
	}
	return nil
}

func (s *ShopStore) IsPackedGood(goodID int) bool {
	if goodID == 0 {
		return false
	}
	s.Mu.RLock()
	defer s.Mu.RUnlock()
	return s.PackedGoodsIDs[goodID]
}

func (s *ShopStore) IsRepairable(id int) bool {
	s.Mu.RLock()
	defer s.Mu.RUnlock()
	return s.isRepairableItemLocked(id)
}
