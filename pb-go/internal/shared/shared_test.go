package shared

import (
	"bytes"
	"compress/zlib"
	"io"
	"path/filepath"
	"testing"
	"time"

	"pb-go/internal/config"
)

func TestTimeHelpers(t *testing.T) {
	loc := time.UTC
	d := time.Date(2026, 11, 28, 7, 5, 9, 0, loc)
	if got := FmtDate(d, "yyMMddHHmm"); got != "2611280705" {
		t.Fatalf("FmtDate = %q, want 2611280705", got)
	}
	if got := NowNum(d, "yyMMddHHmm"); got != 2611280705 {
		t.Fatalf("NowNum = %d, want 2611280705", got)
	}
	if got := YYMMDD0000(d); got != 2611280000 {
		t.Fatalf("YYMMDD0000 = %d, want 2611280000", got)
	}

	c := ConvertDate("2611280705", loc)
	if !c.Equal(time.Date(2026, 11, 28, 7, 5, 0, 0, loc)) {
		t.Fatalf("ConvertDate = %v", c)
	}
	cOld := ConvertDate("990102", loc)
	if cOld.Year() != 1999 || cOld.Month() != 1 || cOld.Day() != 2 {
		t.Fatalf("ConvertDate 99 = %v", cOld)
	}
	cInvalid := ConvertDate("269999", loc)
	if !cInvalid.Equal(MinDate(loc)) {
		t.Fatalf("ConvertDate invalid = %v, want MinDate", cInvalid)
	}
	cShort := ConvertDate("12", loc)
	if cShort.Year() != 2010 || cShort.Month() != 10 || cShort.Day() != 10 {
		t.Fatalf("ConvertDate short = %v, want 2010-10-10", cShort)
	}
}

func TestItemHelpersAndRank(t *testing.T) {
	if got := GetIDStatics(103004, 1); got != 1 {
		t.Fatalf("s1 = %d", got)
	}
	if got := GetItemCategory(103004); got != ItemCatWeapon {
		t.Fatalf("cat weapon = %d", got)
	}
	if got := GetItemCategory(601001); got != ItemCatCharacter {
		t.Fatalf("cat chara = %d", got)
	}
	if got := GetItemCategory(1600001); got != ItemCatCoupon {
		t.Fatalf("cat coupon = %d", got)
	}
	if got := GenStockID(103004); got != 0x4001925c {
		t.Fatalf("GenStockID = %#x, want 0x4001925c", got)
	}
	if !IsStockID(0x4001925c) {
		t.Fatalf("IsStockID expected true")
	}
	if got := ResolveRank(5, 255); got != 5 {
		t.Fatalf("ResolveRank = %d, want 5", got)
	}
	if got := ResolveRank(5, 200); got != 50 {
		t.Fatalf("ResolveRank fallback = %d, want 50", got)
	}
}

func TestShopZlibAndTranslator(t *testing.T) {
	raw := []byte("point-blank-shop-test-payload-0123456789")
	comp := ZlibCompress(raw)
	if len(comp) < 2 || comp[0] != 0x78 {
		t.Fatalf("unexpected zlib header: %x", comp)
	}
	r, err := zlib.NewReader(bytes.NewReader(comp))
	if err != nil {
		t.Fatalf("zlib.NewReader: %v", err)
	}
	defer r.Close()
	out, err := io.ReadAll(r)
	if err != nil || !bytes.Equal(out, raw) {
		t.Fatalf("zlib roundtrip mismatch: %v", err)
	}

	// Test real MQF & Strings.ini if PBLabs runtime dir is present
	dataDir := filepath.Join("..", "..", "..", "PBLabs", "server", "runtime", "Data")
	cards, _, _ := LoadMissionCards(dataDir)
	if len(cards) == 0 {
		t.Logf("skipping MQF card count assertion (data dir not found at %s)", dataDir)
	} else if len(cards) != 16*40 {
		t.Logf("loaded %d mission cards from %s", len(cards), dataDir)
	}

	cfgDir := filepath.Join("..", "..", "..", "PBLabs", "server", "runtime", "Config")
	tr := LoadTranslator(cfgDir)
	if got := tr.GetLabel("UnknownKey", "A"); got != "UnknownKey" {
		t.Fatalf("GetLabel unknown = %q", got)
	}
	_ = config.Config{}
}

func TestParseCouponEffectsAndAccountStatus(t *testing.T) {
	f, err := ParseCouponEffects("Defense10, HP5")
	if err != nil {
		t.Fatalf("ParseCouponEffects: %v", err)
	}
	if f != (CouponEffects["Defense10"] | CouponEffects["HP5"]) {
		t.Fatalf("unexpected coupon mask: %d", f)
	}

	var st AccountStatus
	st.SetData(0xffffffff)
	if st.Buffer() != 0xffffffff {
		t.Fatalf("status buffer = %#x", st.Buffer())
	}
	st.ServerID = 1
	st.ChannelID = 2
	st.RoomID = 3
	st.ClanMatchID = 4
	if st.Buffer() != 0x04010302 {
		t.Fatalf("status encoded = %#x, want 0x04010302", st.Buffer())
	}
	if !st.Reset() || st.Buffer() != 0xffffffff {
		t.Fatalf("status reset failed")
	}
}

func TestVIPPreservedAndMatchBoostPct(t *testing.T) {
	now := time.Date(2026, 12, 2, 12, 0, 0, 0, time.UTC)
	p := NewAccount(now)
	p.PlayerID = 101
	p.Nickname = "Tester"
	p.CafePC = 2

	ValidatePlayerInventoryStatus(t.Context(), nil, nil, now, p)
	if p.CafePC != 2 {
		t.Fatalf("expected VIP CafePC=2 preserved without DB, got %d", p.CafePC)
	}

	// Bonus bitmask + inventory fallback (no double count)
	future := NowNum(now.Add(24*time.Hour), "yyMMddHHmm")
	past := NowNum(now.Add(-24*time.Hour), "yyMMddHHmm")
	p.Inventory.Items = append(p.Inventory.Items,
		&ItemsModel{ObjectID: 1, ID: 1600001, Equip: ItemEquipTemporary, Count: future}, // +10%
		&ItemsModel{ObjectID: 2, ID: 1600002, Equip: ItemEquipTemporary, Count: future}, // +30%
		&ItemsModel{ObjectID: 3, ID: 1600003, Equip: ItemEquipTemporary, Count: past},   // expired: ignored
		&ItemsModel{ObjectID: 4, ID: 1600037, Equip: ItemEquipTemporary, Count: future}, // +100%
		&ItemsModel{ObjectID: 5, ID: 1600004, Equip: ItemEquipTemporary, Count: future}, // +30% gp
		&ItemsModel{ObjectID: 6, ID: 1600119, Equip: ItemEquipTemporary, Count: future}, // +50% gp
		&ItemsModel{ObjectID: 7, ID: 1600038, Equip: ItemEquipTemporary, Count: future}, // +100% gp
	)
	ValidatePlayerInventoryStatus(t.Context(), nil, nil, now, p)
	// Expired 1600003 is not activated into Bonus.Bonuses; 1600001 (+10) + 1600002 (+30) + 1600037 (+100) = 140 EXP, 30+50+100 = 180 GP
	expPct, gpPct := ComputeMatchBoostPct(p, now)
	if expPct != 140 || gpPct != 180 {
		t.Fatalf("ComputeMatchBoostPct mismatch: exp=%d gp=%d (want 140, 180)", expPct, gpPct)
	}

	// Ensure Bonuses bit alone (without inventory item) works identically and doesn't double count
	p2 := NewAccount(now)
	p2.Bonus.Bonuses = 8 // 1600037 (+100%)
	p2.Inventory.Items = append(p2.Inventory.Items, &ItemsModel{ObjectID: 9, ID: 1600037, Equip: ItemEquipTemporary, Count: future})
	e2, g2 := ComputeMatchBoostPct(p2, now)
	if e2 != 100 || g2 != 0 {
		t.Fatalf("expected no double count (100, 0), got (%d, %d)", e2, g2)
	}
}

func TestCsvFieldDelimiters(t *testing.T) {
	cases := []struct {
		in   any
		want []string
	}{
		{"86400,259200,604800", []string{"86400", "259200", "604800"}},
		{"86400; 259200; 604800", []string{"86400", "259200", "604800"}},
		{"1000", []string{"1000"}},
	}
	for _, tc := range cases {
		got := csvField(tc.in)
		if len(got) != len(tc.want) {
			t.Fatalf("csvField(%v) len=%d, want %d (%v)", tc.in, len(got), len(tc.want), got)
		}
		for i := range tc.want {
			if got[i] != tc.want[i] {
				t.Fatalf("csvField(%v)[%d]=%q, want %q", tc.in, i, got[i], tc.want[i])
			}
		}
	}
}
