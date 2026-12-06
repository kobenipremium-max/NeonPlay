package game

import (
	"time"
	"unicode/utf16"

	"pb-go/internal/auth"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

func UserEnterAck(errCode uint32) []byte {
	return pb.NewWriter(8).WriteH(2331).WriteD(errCode).Bytes()
}

func MyInfoBasicAck(a *shared.Account, clan shared.ClanModel) []byte {
	w := pb.NewWriter(200).WriteH(2371)
	_ = auth.WriteUserInfoBasic(w, a, clan, true)
	return w.Bytes()
}

func InvItemDataAck(a *shared.Account) []byte {
	b := a.Bonus
	w := pb.NewWriter(90).WriteH(2395).WriteC(0).WriteC(uint8(a.NickColor)).WriteD(uint32(b.FakeRank)).WriteD(uint32(b.FakeRank))
	_ = auth.CSWriteU(w, b.FakeNick, 66)
	return w.WriteH(uint16(b.CrosshairColor)).WriteH(uint16(b.MuzzleColor)).WriteC(uint8(b.NickBorderColor)).Bytes()
}

var recordFields = []string{
	"matches", "matchWins", "matchLoses", "matchDraws", "killsCount", "headshotsCount",
	"deathsCount", "totalMatchesCount", "totalKillsCount", "escapesCount", "assistsCount", "mvpCount",
}

func MyInfoRecordAck(a *shared.Account) []byte {
	w := pb.NewWriter(100).WriteH(2369)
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
	return w.Bytes()
}

func ChangeInventoryAck(a *shared.Account) []byte {
	e := a.Equipment
	inv := a.Inventory
	w := pb.NewWriter(260).WriteH(3082).WriteH(0).WriteC(6)
	for i := 0; i < 6; i++ {
		w.WriteB(auth.EquipmentDataChara(inv, e.Emoticons[i]))
	}
	var handles []int
	if red := a.Character.GetCharacter(e.CharaRedID); red != nil {
		handles = append(handles, red.Slot)
	}
	if blue := a.Character.GetCharacter(e.CharaBlueID); blue != nil {
		handles = append(handles, blue.Slot)
	}
	w.WriteC(uint8(len(handles)))
	for _, h := range handles {
		w.WriteD(uint32(h))
	}
	w.WriteC(0).WriteB(auth.EquipmentDataChara(inv, e.AccessoryID)).WriteC(0).WriteH(0).WriteH(0)
	for _, b := range auth.CharaBlock(a, e.CharaRedID) {
		w.WriteB(b)
	}
	return w.WriteC(3).
		WriteB(auth.EquipmentDataChara(inv, e.DinoItem)).
		WriteB(auth.EquipmentDataChara(inv, e.SprayID)).
		WriteB(auth.EquipmentDataChara(inv, e.NameCardID)).
		Bytes()
}

func SelectChannelAck(errCode uint32, serverID, channelID int) []byte {
	w := pb.NewWriter(16).WriteH(2335).WriteH(0).WriteD(errCode)
	if errCode == 0 {
		w.WriteD(uint32(serverID)).WriteH(uint16(channelID))
	}
	return w.Bytes()
}

func LobbyEnterAck(errCode uint32) []byte {
	return pb.NewWriter(24).WriteH(2584).WriteD(errCode).WriteC(0).WriteC(0).WriteD(0).Zeros(9).Bytes()
}

func LobbyLeaveAck(errCode uint32) []byte {
	return pb.NewWriter(8).WriteH(2562).WriteD(errCode).Bytes()
}

func SaillistAck(flag bool, now time.Time) []byte {
	c := uint8(0)
	if flag {
		c = 1
	}
	return pb.NewWriter(8).WriteH(1030).WriteC(c).WriteD(shared.NowNum(now, "yyMMddHHmm")).Bytes()
}

func UserLeaveAck() []byte {
	return pb.NewWriter(8).WriteH(2329).WriteD(0).WriteH(0).Bytes()
}

func LogoutAck() []byte {
	return pb.NewWriter(4).WriteH(2308).WriteH(0).Bytes()
}

func InventoryEnterAck(now time.Time) []byte {
	return pb.NewWriter(12).WriteH(3330).WriteD(0).WriteD(shared.NowNum(now, "yyMMddHHmm")).Bytes()
}

func InventoryLeaveAck() []byte {
	return pb.NewWriter(8).WriteH(3332).WriteH(0).WriteD(0).Bytes()
}

func ChangeEquipAck() []byte {
	return pb.NewWriter(8).WriteH(6150).WriteD(0).WriteH(0).Bytes()
}

func RoomInfoEnterAck() []byte {
	return pb.NewWriter(8).WriteH(3673).WriteD(0).WriteC(68).Bytes()
}

func RoomInfoLeaveAck() []byte {
	return pb.NewWriter(8).WriteH(3675).WriteD(0).Bytes()
}

func RoomListAck(roomCount, waitCount, roomPage, playerPage, nR, nP int, rooms, players []byte) []byte {
	return pb.NewWriter(64+len(rooms)+len(players)).
		WriteH(2588).
		WriteD(uint32(roomCount)).WriteD(uint32(roomPage)).WriteD(uint32(nR)).WriteB(rooms).
		WriteD(uint32(waitCount)).WriteD(uint32(playerPage)).WriteD(uint32(nP)).WriteB(players).
		Bytes()
}

// SyncU writes UTF-16LE into at most count-2 bytes, zero-padded to count.
func SyncU(w *pb.Writer, text string, count int) {
	out := make([]byte, count)
	u := utf16.Encode([]rune(text))
	for i := 0; i < len(u) && i*2+1 < count-2; i++ {
		out[i*2] = byte(u[i])
		out[i*2+1] = byte(u[i] >> 8)
	}
	w.WriteB(out)
}

func ShopEnterAck(now time.Time) []byte {
	return pb.NewWriter(12).WriteH(1026).WriteD(0).WriteC(0).WriteD(shared.NowNum(now, "yyMMddHHmm")).Bytes()
}

func ShopLeaveAck() []byte {
	return pb.NewWriter(8).WriteH(1028).WriteH(0).WriteD(0).Bytes()
}

func chunkedCatalog(op uint16, buf []byte) [][]byte {
	var out [][]byte
	for off := 0; off < len(buf); off += 8000 {
		end := off + 8000
		if end > len(buf) {
			end = len(buf)
		}
		c := buf[off:end]
		out = append(out, pb.NewWriter(16+len(c)).WriteH(op).WriteD(uint32(len(buf))).WriteD(uint32(off)).WriteD(uint32(len(c))).WriteB(c).Bytes())
	}
	return out
}

func FullCatalog(shop *shared.ShopStore, a *shared.Account, includePackedGoods bool) [][]byte {
	if shop == nil {
		return nil
	}
	shop.Mu.RLock()
	defer shop.Mu.RUnlock()

	var out [][]byte
	out = append(out, chunkedCatalog(1039, shop.PackedItems)...)
	if includePackedGoods {
		out = append(out, chunkedCatalog(1037, shop.PackedGoods)...)
	}
	out = append(out, chunkedCatalog(1075, shop.PackedRepairs)...)
	for _, p := range shop.BattleBoxes {
		out = append(out, pb.NewWriter(32+len(p.Buffer)).WriteH(7426).
			WriteD(uint32(shop.TotalBoxes)).WriteD(uint32(p.ItemsCount)).WriteD(uint32(p.Offset)).WriteB(p.Buffer).WriteD(585).Bytes())
	}
	out = append(out, flashSaleListLocked(shop))
	if a.CafePC == 0 {
		out = append(out, chunkedCatalog(1042, shop.PackedMt1)...)
	} else {
		out = append(out, chunkedCatalog(1042, shop.PackedMt2)...)
	}
	out = append(out, pb.NewWriter(8).WriteH(1041).WriteD(uint32(shop.CatalogVersion)).Bytes())
	return out
}

func flashSaleListLocked(shop *shared.ShopStore) []byte {
	w := pb.NewWriter(128).WriteH(1120)
	ids := shop.FlashSaleGoodIDs
	if len(ids) == 0 || shop.FlashSaleStartDate == 0 || shop.FlashSaleEndMinute <= 0 {
		return w.WriteD(0).Bytes()
	}
	var e [121]byte
	e[0] = 0x0d
	e[4] = byte(shop.FlashSaleStartDate)
	e[5] = byte(shop.FlashSaleStartDate >> 8)
	e[6] = byte(shop.FlashSaleStartDate >> 16)
	e[7] = byte(shop.FlashSaleStartDate >> 24)
	e[18] = 1
	e[20] = 1
	em := uint32(shop.FlashSaleEndMinute)
	e[22] = byte(em)
	e[23] = byte(em >> 8)
	e[24] = byte(em >> 16)
	e[25] = byte(em >> 24)
	n := len(ids)
	if n > 3 {
		n = 3
	}
	e[26] = byte(n)
	for i := 0; i < n; i++ {
		id := uint32(ids[i])
		e[27+4*i] = byte(id)
		e[28+4*i] = byte(id >> 8)
		e[29+4*i] = byte(id >> 16)
		e[30+4*i] = byte(id >> 24)
	}
	e[120] = 0x38
	return w.WriteD(1).WriteB(e[:]).Bytes()
}

func FlashSaleListAck(shop *shared.ShopStore) []byte {
	if shop == nil {
		return pb.NewWriter(8).WriteH(1120).WriteD(0).Bytes()
	}
	shop.Mu.RLock()
	defer shop.Mu.RUnlock()
	return flashSaleListLocked(shop)
}

func ShopTagInfoAck() []byte {
	w := pb.NewWriter(96).WriteH(1106).WriteH(0).WriteC(7).WriteC(5).WriteH(0).WriteC(0).WriteD(0).WriteH(0)
	tags := []uint8{3, 4, 2, 6, 1}
	for i, t := range tags {
		w.WriteC(t).WriteQ(0)
		if i < len(tags)-1 {
			w.WriteC(0)
		}
	}
	return w.WriteD(0).WriteC(0).WriteC(0xff).WriteC(0xff).WriteC(0xff).WriteC(0).WriteC(0xff).WriteC(1).WriteC(7).WriteC(2).Bytes()
}

func InventoryGetInfoAck(typ int, a *shared.Account, items []*shared.ItemsModel) []byte {
	w := pb.NewWriter(32 + len(items)*13).WriteH(3334).WriteH(0).WriteH(uint16(len(a.Inventory.Items))).WriteH(uint16(len(items)))
	for _, it := range items {
		w.WriteD(uint32(it.ObjectID)).WriteD(uint32(it.ID)).WriteC(uint8(it.Equip)).WriteD(it.Count)
	}
	return w.WriteC(uint8(typ)).Bytes()
}

func GoodsBuyAck(code int, goods []*shared.GoodsItem, a *shared.Account, errCode uint32, now time.Time) []byte {
	w := pb.NewWriter(64).WriteH(1047).WriteH(0)
	if code == 1 {
		w.WriteC(uint8(len(goods)))
		for _, g := range goods {
			w.WriteD(0).WriteD(uint32(g.ID)).WriteC(0)
		}
		return w.WriteD(0).WriteD(uint32(a.Gold)).WriteD(uint32(a.Cash)).WriteD(shared.NowNum(now, "yyMMddHHmm")).Bytes()
	}
	gold, cash := uint32(0), uint32(0)
	if a != nil {
		gold = uint32(a.Gold)
		cash = uint32(a.Cash)
	}
	return w.WriteC(1).WriteD(0).WriteD(0).WriteC(0).WriteD(0).WriteD(gold).WriteD(cash).WriteD(errCode).Bytes()
}

func GoodsGiftAck(goods []*shared.GoodsItem, a *shared.Account, now time.Time) []byte {
	w := pb.NewWriter(64).WriteH(1049).WriteH(0).WriteC(uint8(len(goods)))
	for _, g := range goods {
		w.WriteD(0).WriteD(uint32(g.ID)).WriteC(0)
	}
	return w.WriteD(uint32(a.Cash)).WriteD(uint32(a.Gold)).WriteD(shared.NowNum(now, "yyMMddHHmm")).Bytes()
}

func GiftAuthAck(code uint32, items []*shared.ItemsModel) []byte {
	w := pb.NewWriter(16 + len(items)*16).WriteH(1057).WriteD(code)
	if code != 1 {
		return w.Bytes()
	}
	w.WriteH(0).WriteH(uint16(len(items)))
	for _, it := range items {
		w.WriteD(uint32(it.ObjectID)).WriteD(uint32(it.ID)).WriteC(uint8(it.Equip)).WriteD(it.Count)
	}
	return w.Bytes()
}

func CreateCharaAck(errCode uint32, field5 uint8, ch *shared.CharacterModel, a *shared.Account) []byte {
	w := pb.NewWriter(200).WriteH(6146).WriteH(0).WriteD(errCode)
	if errCode != 0 || ch == nil || a == nil {
		return w.Bytes()
	}
	w.WriteC(0)
	for _, b := range auth.CharaBlock(a, ch.ID) {
		w.WriteB(b)
	}
	return w.WriteD(uint32(a.Cash)).WriteD(uint32(a.Gold)).WriteC(field5).WriteC(20).WriteC(uint8(ch.Slot)).WriteC(1).Bytes()
}

func TitleInfoAck(a *shared.Account) []byte {
	if a == nil || a.Title == nil {
		return nil
	}
	return pb.NewWriter(24).
		WriteH(2383).
		WriteD(uint32(a.PlayerID)).
		WriteQ(a.Title.Flags).
		WriteC(uint8(a.Title.Equiped1)).
		WriteC(uint8(a.Title.Equiped2)).
		WriteC(uint8(a.Title.Equiped3)).
		WriteD(uint32(a.Title.Slots)).
		Bytes()
}

func MedalInfoAck(a *shared.Account) []byte {
	if a == nil {
		return nil
	}
	return pb.NewWriter(28).
		WriteH(2363).
		WriteQ(uint64(a.PlayerID)).
		WriteD(uint32(a.Ribbon)).
		WriteD(uint32(a.Ensign)).
		WriteD(uint32(a.Medal)).
		WriteD(uint32(a.MasterMedal)).
		Bytes()
}

func QuestGetInfoAck(d *shared.DataStore, m *shared.PlayerMissions) []byte {
	if m == nil {
		return nil
	}
	return pb.NewWriter(96).
		WriteH(2355).
		WriteC(uint8(m.ActualMission)).
		WriteB(auth.QuestingInfo(d, m)).
		Bytes()
}
