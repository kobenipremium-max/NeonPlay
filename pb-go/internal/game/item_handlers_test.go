package game

import (
	"testing"
	"time"

	"pb-go/internal/config"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

func newTestShop() *shared.ShopStore {
	shop := shared.NewShopStore()
	ak := shared.NewGoodsItem()
	ak.ID = 10300401
	ak.PriceGold = 2500
	ak.PriceCash = 500
	ak.Item = shared.NewItemsModel(103004, "AK-47 Ext. (3 days)", shared.ItemEquipDurable, 259200)

	cashOnly := shared.NewGoodsItem()
	cashOnly.ID = 10512001
	cashOnly.PriceGold = 1 // not-for-sale sentinel
	cashOnly.PriceCash = 5500
	cashOnly.Item = shared.NewItemsModel(105120, "Cheytac M200 PBIC 2015 (3 days)", shared.ItemEquipDurable, 259200)

	shop.Buyable = []*shared.GoodsItem{ak, cashOnly}
	shop.All = []*shared.GoodsItem{ak, cashOnly}
	return shop
}

func buildBuyGoodsPacket(goodID uint32, buyType uint8) []byte {
	return pb.NewWriter(16).
		WriteC(1).
		WriteC(0).
		WriteD(goodID).
		WriteC(buyType).
		WriteC(0).
		WriteQ(0).
		Bytes()
}

func TestResolveCartGoodsBuyType(t *testing.T) {
	shop := newTestShop()

	goods, gold, cash, ok := resolveCartGoods(shop, []cartItem{{goodID: 10300401, buyType: 1}})
	if !ok || len(goods) != 1 || gold != 0 || cash != 500 {
		t.Fatalf("buyType=1 cash mismatch: ok=%v len=%d gold=%d cash=%d", ok, len(goods), gold, cash)
	}

	goods, gold, cash, ok = resolveCartGoods(shop, []cartItem{{goodID: 10300401, buyType: 2}})
	if !ok || len(goods) != 1 || gold != 2500 || cash != 0 {
		t.Fatalf("buyType=2 gold mismatch: ok=%v len=%d gold=%d cash=%d", ok, len(goods), gold, cash)
	}

	// Sentinel price 1 must not allow gold purchase; falls back to cash > 1 if available, or fails if neither > 1.
	goods, gold, cash, ok = resolveCartGoods(shop, []cartItem{{goodID: 10512001, buyType: 2}})
	if !ok || len(goods) != 1 || gold != 0 || cash != 5500 {
		t.Fatalf("sentinel gold fallback mismatch: ok=%v gold=%d cash=%d", ok, gold, cash)
	}

	unsellable := shared.NewGoodsItem()
	unsellable.ID = 99999901
	unsellable.PriceGold = 1
	unsellable.PriceCash = 0
	shop.Buyable = append(shop.Buyable, unsellable)
	shop.All = append(shop.All, unsellable)
	if _, _, _, ok := resolveCartGoods(shop, []cartItem{{goodID: 99999901, buyType: 2}}); ok {
		t.Fatalf("expected price <= 1 unsellable item to be rejected")
	}

	hidden := shared.NewGoodsItem()
	hidden.ID = 10300501
	hidden.PriceGold = 2500
	hidden.PriceCash = 500
	hidden.Visibility = 4
	hidden.Item = shared.NewItemsModel(103005, "F2000 Ext. (3 days)", shared.ItemEquipDurable, 259200)
	shop.All = append(shop.All, hidden)
	if _, _, _, ok := resolveCartGoods(shop, []cartItem{{goodID: 10300501, buyType: 1}}); ok {
		t.Fatalf("expected Visibility == 4 hidden item to be rejected")
	}
}

func TestHandleBuyGoodsSends3334Before1047AndRespectsBuyType(t *testing.T) {
	now := time.Date(2026, 11, 29, 16, 0, 0, 0, time.UTC)
	p := shared.NewAccount(now)
	p.PlayerID = 77
	p.Gold = 10000
	p.Cash = 6000

	var sent [][]byte
	cl := &GameClient{
		Mgr:      &Manager{Cfg: &config.Config{}, Shop: newTestShop()},
		Player:   p,
		sendHook: func(b []byte) { sent = append(sent, b) },
	}

	// 1. Buy with Cash (buyType = 1)
	cl.handleBuyGoods(pb.NewReader(buildBuyGoodsPacket(10300401, 1)))
	if p.Cash != 5500 || p.Gold != 10000 {
		t.Fatalf("expected cash=5500 gold=10000 after cash buy, got cash=%d gold=%d", p.Cash, p.Gold)
	}
	if len(p.Inventory.Items) != 1 || p.Inventory.Items[0].ID != 103004 {
		t.Fatalf("expected item 103004 in inventory, got %+v", p.Inventory.Items)
	}
	if len(sent) != 2 {
		t.Fatalf("expected 2 packets (3334 then 1047), got %d", len(sent))
	}
	op0 := int(sent[0][0]) | (int(sent[0][1]) << 8)
	op1 := int(sent[1][0]) | (int(sent[1][1]) << 8)
	if op0 != 3334 || op1 != 1047 {
		t.Fatalf("expected packet order [3334, 1047], got [%d, %d]", op0, op1)
	}

	// Verify 3334 delta payload
	r3334 := pb.NewReader(sent[0][2:])
	_, _ = r3334.ReadH()
	invTotal, _ := r3334.ReadH()
	nItems, _ := r3334.ReadH()
	objID, _ := r3334.ReadD()
	itemID, _ := r3334.ReadD()
	equip, _ := r3334.ReadC()
	cnt, _ := r3334.ReadD()
	if invTotal != 1 || nItems != 1 || objID == 0 || itemID != 103004 || equip != 1 || cnt != 259200 {
		t.Fatalf("3334 mismatch: total=%d n=%d oid=%d id=%d eq=%d cnt=%d", invTotal, nItems, objID, itemID, equip, cnt)
	}

	// Verify 1047 success payload
	r1047 := pb.NewReader(sent[1][2:])
	_, _ = r1047.ReadH()
	nGoods, _ := r1047.ReadC()
	_, _ = r1047.ReadD()
	gid, _ := r1047.ReadD()
	_, _ = r1047.ReadC()
	_, _ = r1047.ReadD()
	gOut, _ := r1047.ReadD()
	cOut, _ := r1047.ReadD()
	if nGoods != 1 || gid != 10300401 || gOut != 10000 || cOut != 5500 {
		t.Fatalf("1047 success mismatch: n=%d gid=%d gold=%d cash=%d", nGoods, gid, gOut, cOut)
	}

	// 2. Buy with Gold (buyType = 2)
	sent = nil
	cl.handleBuyGoods(pb.NewReader(buildBuyGoodsPacket(10300401, 2)))
	if p.Gold != 7500 || p.Cash != 5500 {
		t.Fatalf("expected gold=7500 cash=5500 after gold buy, got gold=%d cash=%d", p.Gold, p.Cash)
	}
	if len(sent) != 2 || (int(sent[0][0])|(int(sent[0][1])<<8)) != 3334 {
		t.Fatalf("expected 3334 delta on stacking durable buy")
	}

	// 3. Insufficient funds -> 1047 failure branch (code=0, goodId=0, errCode=0x80001018)
	sent = nil
	p.Cash = 100
	cl.handleBuyGoods(pb.NewReader(buildBuyGoodsPacket(10512001, 1)))
	if len(sent) != 1 {
		t.Fatalf("expected 1 failure packet, got %d", len(sent))
	}
	if op := int(sent[0][0]) | (int(sent[0][1]) << 8); op != 1047 {
		t.Fatalf("expected op 1047 on fail, got %d", op)
	}
	rf := pb.NewReader(sent[0][2:])
	_, _ = rf.ReadH()
	nFail, _ := rf.ReadC()
	_, _ = rf.ReadD()
	gidFail, _ := rf.ReadD()
	_, _ = rf.ReadC()
	_, _ = rf.ReadD()
	_, _ = rf.ReadD()
	_, _ = rf.ReadD()
	errCode, _ := rf.ReadD()
	if nFail != 1 || gidFail != 0 || errCode != 0x80001018 {
		t.Fatalf("1047 fail mismatch: n=%d gid=%d err=%#x", nFail, gidFail, errCode)
	}
}

func TestCreateCharaAckMatchesFrontendLayout(t *testing.T) {
	now := time.Date(2026, 11, 29, 16, 0, 0, 0, time.UTC)
	p := shared.NewAccount(now)
	p.Gold = 5000
	p.Cash = 3000
	it := shared.NewItemsModel(602009, "Hide", shared.ItemEquipDurable, 259200)
	it.ObjectID = 42
	p.Inventory.Items = append(p.Inventory.Items, it)
	ch := &shared.CharacterModel{ID: 602009, Slot: 2, ObjectID: 42}

	pkt := CreateCharaAck(0, 1, ch, p)
	r := pb.NewReader(pkt[2:])
	_, _ = r.ReadH()
	errCode, _ := r.ReadD()
	_, _ = r.ReadC()
	var charaPairID, charaPairOID uint32
	for i := 0; i < 18; i++ {
		id, _ := r.ReadD()
		oid, _ := r.ReadD()
		if i == 8 {
			charaPairID, charaPairOID = id, oid
		}
	}
	cash, _ := r.ReadD()
	gold, _ := r.ReadD()
	kind, _ := r.ReadC()
	marker, _ := r.ReadC()
	slot, _ := r.ReadC()
	if errCode != 0 || charaPairID != 602009 || charaPairOID != 42 || cash != 3000 || gold != 5000 || kind != 1 || marker != 20 || slot != 2 {
		t.Fatalf("6146 mismatch: err=%d pair=(%d,%d) cash=%d gold=%d kind=%d marker=%d slot=%d",
			errCode, charaPairID, charaPairOID, cash, gold, kind, marker, slot)
	}
}

func TestGrantItemLivePushes3334(t *testing.T) {
	now := time.Date(2026, 11, 29, 16, 0, 0, 0, time.UTC)
	p := shared.NewAccount(now)
	p.PlayerID = 99
	var sent [][]byte
	cl := &GameClient{
		Player:   p,
		sendHook: func(b []byte) { sent = append(sent, b) },
	}
	mgr := &Manager{
		Cfg:      &config.Config{},
		Shop:     newTestShop(),
		clients:  map[int64]*GameClient{99: cl},
		accounts: map[int64]*shared.Account{99: p},
	}

	handled, ok := mgr.GrantItemLive(99, 105120, "Cheytac M200 PBIC 2015", 3*86400)
	if !handled || !ok {
		t.Fatalf("expected handled=true ok=true, got handled=%v ok=%v", handled, ok)
	}
	if len(p.Inventory.Items) != 1 || p.Inventory.Items[0].ID != 105120 {
		t.Fatalf("expected 105120 in live inventory, got %+v", p.Inventory.Items)
	}
	if len(sent) != 1 || (int(sent[0][0])|(int(sent[0][1])<<8)) != 3334 {
		t.Fatalf("expected 3334 packet pushed to live session, got %d packets", len(sent))
	}

	// Offline player returns handled=false
	handledOff, _ := mgr.GrantItemLive(12345, 105120, "Cheytac M200 PBIC 2015", 3*86400)
	if handledOff {
		t.Fatalf("expected handled=false for offline player")
	}
}

func TestRunItemAuthActivatesDirectBuffCouponAndBoostsMatch(t *testing.T) {
	now := time.Date(2026, 12, 2, 12, 0, 0, 0, time.UTC)
	p := shared.NewAccount(now)
	p.PlayerID = 108
	p.Nickname = "Booster"
	item := &shared.ItemsModel{
		ObjectID: 555,
		ID:       1600037,
		Name:     "EXP Up 200%",
		Category: shared.ItemCatCoupon,
		Equip:    shared.ItemEquipDurable,
		Count:    86400,
	}
	p.Inventory.Items = append(p.Inventory.Items, item)

	var sent [][]byte
	cl := &GameClient{
		Mgr:      &Manager{Cfg: &config.Config{}, Data: shared.NewDataStore()},
		Player:   p,
		sendHook: func(b []byte) { sent = append(sent, b) },
	}
	cl.runItemAuth(555)

	if item.Equip != shared.ItemEquipTemporary {
		t.Fatalf("expected item Equip=ItemEquipTemporary (2), got %d", item.Equip)
	}
	if (p.Bonus.Bonuses & 8) != 8 {
		t.Fatalf("expected Bonus.Bonuses bit 8 set, got %d", p.Bonus.Bonuses)
	}
	if expPct, gpPct := shared.ComputeMatchBoostPct(p, now); expPct != 100 || gpPct != 0 {
		t.Fatalf("expected expPct=100 gpPct=0, got %d, %d", expPct, gpPct)
	}
	if p.Inventory.GetItemByObject(555) == nil || len(sent) < 2 {
		t.Fatalf("expected item to stay in inventory and ack packets sent (%d)", len(sent))
	}
	lastPkt := sent[len(sent)-1]
	if (int(lastPkt[0]) | (int(lastPkt[1]) << 8)) != 1051 {
		t.Fatalf("expected last packet op 1051")
	}
	r := pb.NewReader(lastPkt[2:])
	code, _ := r.ReadD()
	_, _ = r.ReadD()
	_, _ = r.ReadD()
	ackID, _ := r.ReadD()
	ackEq, _ := r.ReadC()
	if code != 1 || ackID != 1600037 || ackEq != shared.ItemEquipTemporary {
		t.Fatalf("1051 ack mismatch: code=%d id=%d eq=%d", code, ackID, ackEq)
	}
}

func TestRunItemAuthBattleMaintenanceItems(t *testing.T) {
	now := time.Date(2026, 12, 4, 12, 0, 0, 0, time.UTC)
	ids := []int{1600026, 1600034, 1600028, 1600032}
	for i, id := range ids {
		p := shared.NewAccount(now)
		p.PlayerID = 200 + int64(i)
		p.Nickname = "Tester"
		item := &shared.ItemsModel{
			ObjectID: int64(700 + i),
			ID:       id,
			Name:     "Battle Maintenance",
			Category: shared.ItemCatCoupon,
			Equip:    shared.ItemEquipDurable,
			Count:    86400,
		}
		p.Inventory.Items = append(p.Inventory.Items, item)
		var sent [][]byte
		cl := &GameClient{
			Mgr:      &Manager{Cfg: &config.Config{}, Data: shared.NewDataStore()},
			Player:   p,
			sendHook: func(b []byte) { sent = append(sent, b) },
		}
		cl.runItemAuth(item.ObjectID)
		if item.Equip != shared.ItemEquipTemporary {
			t.Fatalf("item %d: expected Temporary (2), got %d", id, item.Equip)
		}
		if len(sent) < 2 {
			t.Fatalf("item %d: expected ack packets, got %d", id, len(sent))
		}
		lastPkt := sent[len(sent)-1]
		if (int(lastPkt[0]) | (int(lastPkt[1]) << 8)) != 1051 {
			t.Fatalf("item %d: expected last packet op 1051", id)
		}
		r := pb.NewReader(lastPkt[2:])
		code, _ := r.ReadD()
		_, _ = r.ReadD()
		_, _ = r.ReadD()
		ackID, _ := r.ReadD()
		ackEq, _ := r.ReadC()
		if code != 1 || ackID != uint32(id) || ackEq != shared.ItemEquipTemporary {
			t.Fatalf("item %d: 1051 ack mismatch code=%d id=%d eq=%d", id, code, ackID, ackEq)
		}
	}
}
