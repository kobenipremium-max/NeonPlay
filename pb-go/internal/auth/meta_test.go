package auth

import (
	"bytes"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"pb-go/internal/shared"
)

type metaVectorDoc struct {
	DB struct {
		Account struct {
			PlayerID   int64  `json:"player_id,string"`
			Username   string `json:"username"`
			Nickname   string `json:"nickname"`
			Gold       int    `json:"gold,string"`
			Cash       int    `json:"cash,string"`
			Tags       int    `json:"tags,string"`
			Rank       int    `json:"rank,string"`
			Experience int    `json:"experience,string"`
		} `json:"account"`
		Equipments struct {
			WeaponPrimary   int `json:"weapon_primary,string"`
			WeaponSecondary int `json:"weapon_secondary,string"`
			WeaponMelee     int `json:"weapon_melee,string"`
			WeaponExplosive int `json:"weapon_explosive,string"`
			WeaponSpecial   int `json:"weapon_special,string"`
			CharaRedSide    int `json:"chara_red_side,string"`
			CharaBlueSide   int `json:"chara_blue_side,string"`
			DinoItemChara   int `json:"dino_item_chara,string"`
		} `json:"equipments"`
		Characters []struct {
			ObjectID int64 `json:"object_id,string"`
			ID       int   `json:"id,string"`
			Slot     int   `json:"slot,string"`
		} `json:"characters"`
		Items []struct {
			ObjectID int64  `json:"object_id,string"`
			ID       int    `json:"id,string"`
			Count    uint32 `json:"count,string"`
			Equip    int    `json:"equip,string"`
		} `json:"items"`
		Wallet0 struct {
			Cash int `json:"cash"`
			Gold int `json:"gold"`
			Tags int `json:"tags"`
		} `json:"wallet0"`
	} `json:"db"`
	Vectors []struct {
		Conn string `json:"conn"`
		Op   int    `json:"op"`
		Hex  string `json:"hex"`
		Step string `json:"step"`
	} `json:"vectors"`
}

func TestMetaVectorsParity(t *testing.T) {
	vecPath := filepath.Join("..", "..", "..", "PBLabs", "src", "net", "test", "meta-vectors.json")
	raw, err := os.ReadFile(vecPath)
	if err != nil {
		t.Fatalf("read meta-vectors.json: %v", err)
	}
	var doc metaVectorDoc
	if err := json.Unmarshal(raw, &doc); err != nil {
		t.Fatalf("parse meta-vectors.json: %v", err)
	}

	findVec := func(conn, step string, op int) []byte {
		for _, v := range doc.Vectors {
			if v.Conn == conn && v.Step == step && v.Op == op {
				b, err := hex.DecodeString(strings.TrimSpace(v.Hex))
				if err != nil {
					t.Fatalf("decode hex op %d: %v", op, err)
				}
				// Strip trailing 2 framing zeros appended in S->C vector capture
				if len(b) >= 2 && b[len(b)-1] == 0 && b[len(b)-2] == 0 {
					b = b[:len(b)-2]
				}
				return b
			}
		}
		t.Fatalf("vector %s/%s/%d not found", conn, step, op)
		return nil
	}

	// 1. PointCashAck (1061)
	want1061 := findVec("auth-A", "login", 1061)
	got1061 := PointCashAck(0, doc.DB.Wallet0.Cash, doc.DB.Wallet0.Gold, doc.DB.Wallet0.Tags)
	if !bytes.Equal(got1061, want1061) {
		t.Fatalf("1061 mismatch:\n got %x\nwant %x", got1061, want1061)
	}

	// 2. GetInvenInfoAck (2319) - reconstruct exact inventory slice in 2319 vector
	want2319 := findVec("auth-A", "login", 2319)
	nItems := int(binary.LittleEndian.Uint16(want2319[8:10]))
	var invItems []*shared.ItemsModel
	off := 10
	for i := 0; i < nItems; i++ {
		oid := int64(binary.LittleEndian.Uint32(want2319[off : off+4]))
		id := int(binary.LittleEndian.Uint32(want2319[off+4 : off+8]))
		eq := int(want2319[off+8])
		cnt := binary.LittleEndian.Uint32(want2319[off+9 : off+13])
		it := shared.NewItemsModel(id, "", eq, cnt)
		it.ObjectID = oid
		invItems = append(invItems, it)
		off += 13
	}
	templateCount := int(binary.LittleEndian.Uint16(want2319[off : off+2]))
	got2319 := GetInvenInfoAck(invItems, templateCount)
	if !bytes.Equal(got2319, want2319) {
		t.Fatalf("2319 mismatch:\n got %x\nwant %x", got2319, want2319)
	}

	// Build Account for auth-A at login step
	now := time.Date(2026, 9, 27, 12, 2, 0, 0, time.UTC)
	acc := shared.NewAccount(now)
	acc.PlayerID = doc.DB.Account.PlayerID
	acc.Username = doc.DB.Account.Username
	acc.Nickname = doc.DB.Account.Nickname
	acc.Gold = doc.DB.Wallet0.Gold
	acc.Cash = doc.DB.Wallet0.Cash
	acc.Tags = doc.DB.Wallet0.Tags
	acc.Rank = doc.DB.Account.Rank
	acc.Exp = doc.DB.Account.Experience
	acc.Inventory.Items = invItems
	// Exact auth-A initial login characters & equipped loadout before buy/delete/relog mutations
	acc.Character.Characters = []*shared.CharacterModel{
		{Slot: 0, ID: 601005, ObjectID: 151},
		{Slot: 1, ID: 601666, ObjectID: 0x40092e42},
		{Slot: 2, ID: 602002, ObjectID: 0x40092f92},
		{Slot: 3, ID: 602011, ObjectID: 154},
	}
	acc.Equipment.WeaponPrimary = 103004
	acc.Equipment.WeaponSecondary = 202022
	acc.Equipment.WeaponMelee = 301012
	acc.Equipment.WeaponExplosive = 407056
	acc.Equipment.WeaponSpecial = 508002
	acc.Equipment.CharaRedID = 601666
	acc.Equipment.CharaBlueID = 602002
	acc.Bonus.CrosshairColor = 0
	acc.Age = 21

	// 3. GetCharaInfoAck (2453)
	want2453 := findVec("auth-A", "login", 2453)
	got2453 := GetCharaInfoAck(acc)
	if !bytes.Equal(got2453, want2453) {
		t.Fatalf("2453 mismatch (len %d vs %d):\n got %x\nwant %x", len(got2453), len(want2453), got2453, want2453)
	}

	// 4. GetUserInfoAck (2317) - reconstruct eventVisit & clock from vector
	want2317 := findVec("auth-A", "login", 2317)
	// Byte 920 is QuestingInfo cardSetID[0] (13 = event quest card);
	// Offset 155 is now.Hour()*60 + now.Minute().
	minuteOfDay := int(binary.LittleEndian.Uint32(want2317[155:159]))
	nowFor2317 := time.Date(2026, 9, 27, minuteOfDay/60, minuteOfDay%60, 0, 0, time.UTC)
	if want2317[920] != 0 {
		acc.Mission.At(0).CardSetID = int(want2317[920])
	}
	// Exact attendance block offset: 949 -> flag 2, 950..1418 zeros (468), 1418..1886 attendanceData (468)
	attData := want2317[1418 : 1418+468]
	ev := &shared.EventVisitModel{
		ID:        int(binary.LittleEndian.Uint32(attData[72:76])),
		BeginDate: int64(binary.LittleEndian.Uint32(attData[76:80])),
		EndedDate: int64(binary.LittleEndian.Uint32(attData[80:84])),
		Title:     "ATTENDANCE TEST 31 DAYS",
		Checks:    int(attData[71]),
		Boxes:     make([]shared.VisitBox, 31),
	}
	if ev.EndedDate <= shared.NowNum64(nowFor2317, "yyMMddHHmm") {
		ev.EndedDate += 1 << 32
	}
	// checkEventVisit starts at 1886 + 1(flag 2) + 9(zeros) = 1896
	evCheck := want2317[1896 : 1896+9]
	acc.Event.LastVisitCheckDay = int(evCheck[4])
	acc.Event.LastVisitSeqType = int(evCheck[7])
	if evCheck[6] == 2 {
		acc.Event.LastVisitDate = 2609270000
	}
	shop := shared.NewShopStore()
	for i := 0; i < 31; i++ {
		bo := 96 + i*12
		r1 := int(binary.LittleEndian.Uint32(attData[bo+4 : bo+8]))
		r2 := int(binary.LittleEndian.Uint32(attData[bo+8 : bo+12]))
		ev.Boxes[i] = shared.VisitBox{Reward1: r1, Reward2: r2, IsBothReward: attData[bo] == 1}
		if r1 != 0 {
			shop.PackedGoodsIDs[r1] = true
		}
		if r2 != 0 {
			shop.PackedGoodsIDs[r2] = true
		}
	}
	ds := shared.NewDataStore()
	ds.VisitEvents = []shared.EventVisitModel{
		*ev,
		{
			ID:        ev.ID + 1,
			BeginDate: int64(binary.LittleEndian.Uint32(attData[84:88])),
			EndedDate: int64(binary.LittleEndian.Uint32(attData[88:92])),
		},
	}
	got2317, err := GetUserInfoAck(acc, shared.DefaultClanModel(), ds, shop, ev, true, nowFor2317)
	if err != nil {
		t.Fatalf("GetUserInfoAck: %v", err)
	}
	if !bytes.Equal(got2317, want2317) {
		for i := 0; i < len(got2317) && i < len(want2317); i++ {
			if got2317[i] != want2317[i] {
				t.Fatalf("2317 first diff at byte %d (len %d vs %d):\n got[%d:] = %x\nwant[%d:] = %x",
					i, len(got2317), len(want2317), i, got2317[i:min(len(got2317), i+32)], i, want2317[i:min(len(want2317), i+32)])
			}
		}
		t.Fatalf("2317 length mismatch: got %d want %d", len(got2317), len(want2317))
	}
}
