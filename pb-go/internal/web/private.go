package web

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math"
	"net/http"
	"strconv"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"pb-go/internal/db"
	"pb-go/internal/shared"
)

type VipCatalogItem struct {
	ItemID   int    `json:"itemId"`
	Name     string `json:"name"`
	Category string `json:"category"`
	Days     int    `json:"days"`
	Cash     int    `json:"cash"`
	MinVIP   int    `json:"minVip"`
	Note     string `json:"note"`
}

var VIPCatalog = []VipCatalogItem{
	{ItemID: 105991, Name: "Kar98k TSR Glacier", Category: "❄️ Xmas Glacier · Sniper", Days: 7, Cash: 6500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Spesial Xmas Glacier! Sniper kristal es bercahaya + efek switch swirl biru & Kill Message Glacier (7 Hari)"},
	{ItemID: 103913, Name: "Pindad SS3 Silence Glacier", Category: "❄️ Xmas Glacier · AR", Days: 7, Cash: 6500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Spesial Xmas Glacier! Pindad SS3 peredam kristal es bercahaya + efek switch salju (7 Hari)"},
	{ItemID: 104744, Name: "T77 Glacier (Dual Mode)", Category: "❄️ Xmas Glacier · SMG Dual", Days: 7, Cash: 6800 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Spesial Xmas Glacier! SMG cepat dengan fitur Single ↔ Dual Mode + efek switch es (7 Hari)"},
	{ItemID: 103914, Name: "AUG A3 Glacier", Category: "❄️ Xmas Glacier · AR", Days: 7, Cash: 6000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Spesial Xmas Glacier! AUG A3 motif keping salju bercahaya + efek switch es (7 Hari)"},
	{ItemID: 104120, Name: "P90 Silence Glacier", Category: "❄️ Xmas Glacier · SMG", Days: 7, Cash: 6000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Spesial Xmas Glacier! SMG berperedam 75 peluru dengan motif kristal es bercahaya (7 Hari)"},
	{ItemID: 105992, Name: "Tactilite T2 Glacier", Category: "❄️ Xmas Glacier · Sniper", Days: 7, Cash: 6500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Spesial Xmas Glacier! Sniper modern Tactilite T2 berlapis es bercahaya + efek switch es (7 Hari)"},
	{ItemID: 301991, Name: "Butterfly Knife Glacier", Category: "❄️ Xmas Glacier · Melee", Days: 7, Cash: 5000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Spesial Xmas Glacier! Pisau lipat dengan bilah kristal es menyala & efek tebasan salju (7 Hari)"},
	{ItemID: 106991, Name: "M1887 Glacier", Category: "❄️ Xmas Glacier · Shotgun", Days: 7, Cash: 5800 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Spesial Xmas Glacier! Shotgun klasik lever-action berlapis kristal es bercahaya (7 Hari)"},
	{ItemID: 104078, Name: "P90 Neon (Limited)", Category: "⚡ Neon Series · SMG", Days: 7, Cash: 6000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Terbatas PB Neon! Cyber Cyan-Magenta bercahaya + 75 peluru (7 Hari)"},
	{ItemID: 103699, Name: "AUG A3 Neon (Limited)", Category: "⚡ Neon Series · AR", Days: 7, Cash: 6000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Terbatas Neon Series! Rifle bullpup AUG A3 serat karbon & sirkuit Cyan-Magenta bercahaya (7 Hari)"},
	{ItemID: 105995, Name: "Cheytac M200 Neon (Limited)", Category: "⚡ Neon Series · Sniper", Days: 7, Cash: 6500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Terbatas Neon Series! Sniper bolt-action plasma Cyan-Magenta dengan efek switch orbital (7 Hari)"},
	{ItemID: 301995, Name: "Karambit Neon (Limited)", Category: "⚡ Neon Series · Melee", Days: 7, Cash: 5000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Edisi Terbatas Neon Series! Pisau lengkung berbilah plasma Cyan-Magenta & slash switch cyber (7 Hari)"},
	{ItemID: 103099, Name: "AK-47 SOPMOD GRS", Category: "Senjata Utama · AR", Days: 3, Cash: 4200 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Rifle klasik GRS Edition dengan dot sight presisi (3 Hari)"},
	{ItemID: 103051, Name: "FAMAS G2 Scope", Category: "Senjata Utama · AR", Days: 3, Cash: 3600 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Bullpup fire-rate tinggi dilengkapi scope presisi (3 Hari)"},
	{ItemID: 104079, Name: "Kriss S.V PBTN", Category: "Senjata Utama · SMG", Days: 3, Cash: 4600 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Dual-SMG turnamen PBTN dengan kecepatan tembak tinggi (3 Hari)"},
	{ItemID: 104054, Name: "Kriss Vector SV", Category: "Senjata Utama · SMG", Days: 3, Cash: 4400 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Dual-SMG recoil rendah super stabil untuk rusher — tekan B untuk Single/Dual (3 Hari)"},
	{ItemID: 105052, Name: "Cheytac GRS", Category: "Senjata Utama · Sniper", Days: 3, Cash: 5200 * shared.ItemPriceMultiplier, MinVIP: 1, Note: "Sniper GRS Edition eksklusif VIP Silver+ (3 Hari)"},
	{ItemID: 106026, Name: "M1887 GRS", Category: "Senjata Utama · Shotgun", Days: 3, Cash: 3800 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Shotgun lever-action GRS jarak dekat mematikan (3 Hari)"},
	{ItemID: 110005, Name: "MK46 SteadyAim", Category: "Senjata Utama · MG", Days: 3, Cash: 4200 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Light Machine Gun peluru jumbo dengan kontrol steady aim (3 Hari)"},
	{ItemID: 202071, Name: "Glock18 Gold", Category: "Pistol · Secondary", Days: 3, Cash: 3000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Pistol full-auto Gold Edition untuk backup cepat (3 Hari)"},
	{ItemID: 315005, Name: "BoneKnife GRS", Category: "Melee · Dual Pisau", Days: 3, Cash: 3500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Dual-pisau tulang GRS ringan & cepat (3 Hari)"},
	{ItemID: 301022, Name: "Compound Bow Blue Arrow", Category: "Melee · Spesial", Days: 3, Cash: 4800 * shared.ItemPriceMultiplier, MinVIP: 1, Note: "Busur panah spesial Blue Arrow eksklusif VIP Silver+ (3 Hari)"},
	{ItemID: 103063, Name: "AUG A3 E-Sport", Category: "Senjata Utama · AR", Days: 3, Cash: 3500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Akurasi tinggi & stabil untuk turnamen (3 Hari)"},
	{ItemID: 103130, Name: "AUG A3 Gold Bloody", Category: "Senjata Utama · AR", Days: 3, Cash: 5500 * shared.ItemPriceMultiplier, MinVIP: 1, Note: "Edisi VIP Silver+ dengan skin Gold Bloody (3 Hari)"},
	{ItemID: 104005, Name: "Kriss S.V Cupid", Category: "Senjata Utama · SMG", Days: 3, Cash: 4000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Dual-SMG fire rate cepat jarak dekat (3 Hari)"},
	{ItemID: 104134, Name: "OA-93", Category: "Senjata Utama · SMG", Days: 3, Cash: 5000 * shared.ItemPriceMultiplier, MinVIP: 1, Note: "Dual-SMG ringan eksklusif VIP Silver+ (3 Hari)"},
	{ItemID: 104011, Name: "P90 Ext.", Category: "Senjata Utama · SMG", Days: 3, Cash: 3000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Magasin besar 75 peluru & laser dot (3 Hari)"},
	{ItemID: 105030, Name: "Cheytac M200", Category: "Senjata Utama · Sniper", Days: 3, Cash: 4500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Bolt-action damage tinggi untuk quick-scope (3 Hari)"},
	{ItemID: 105120, Name: "Cheytac M200 PBIC 2015", Category: "Senjata Utama · Sniper", Days: 3, Cash: 5500 * shared.ItemPriceMultiplier, MinVIP: 1, Note: "Sniper edisi PBIC eksklusif VIP Silver+ (3 Hari)"},
	{ItemID: 105005, Name: "L115A1", Category: "Senjata Utama · Sniper", Days: 3, Cash: 3200 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Sniper klasik favorit map jarak jauh (3 Hari)"},
	{ItemID: 301017, Name: "Fang Blade", Category: "Melee", Days: 3, Cash: 4500 * shared.ItemPriceMultiplier, MinVIP: 1, Note: "Pisau dual-slash eksklusif VIP Silver+ (3 Hari)"},
	{ItemID: 301004, Name: "Amok Kukri", Category: "Melee", Days: 3, Cash: 2800 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Jangkauan tebasan lebar & cepat (3 Hari)"},
	{ItemID: 602009, Name: "Hide", Category: "Karakter · CT-Force", Days: 3, Cash: 4000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Karakter wanita CT-Force hitbox ramping & lincah (3 Hari)"},
	{ItemID: 601002, Name: "Viper Red", Category: "Karakter · Free Rebels", Days: 3, Cash: 4000 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Karakter wanita Free Rebels lincah & ikonik (3 Hari)"},
	{ItemID: 601528, Name: "Wraith (Free Rebels)", Category: "Karakter · Free Rebels", Days: 3, Cash: 4500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Karakter Grim Reaper spesial tim Free Rebels lengkap dengan animasi 1PV (3 Hari)"},
	{ItemID: 602526, Name: "Wraith (CT-Force)", Category: "Karakter · CT-Force", Days: 3, Cash: 4500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Karakter Grim Reaper spesial tim CT-Force lengkap dengan animasi 1PV (3 Hari)"},
	{ItemID: 601854, Name: "Hwarang (Free Rebels)", Category: "Karakter · Free Rebels", Days: 3, Cash: 4500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Karakter ksatria Hwarang tim Free Rebels lengkap dengan animasi 1PV (3 Hari)"},
	{ItemID: 602853, Name: "Hwarang (CT-Force)", Category: "Karakter · CT-Force", Days: 3, Cash: 4500 * shared.ItemPriceMultiplier, MinVIP: 0, Note: "Karakter ksatria Hwarang tim CT-Force lengkap dengan animasi 1PV (3 Hari)"},
}

type RedeemDef struct {
	Label    string
	Gold     int
	Cash     int
	VipTier  int
	ItemID   int
	ItemName string
	ItemDays int
}

var RedeemCodes = map[string]RedeemDef{
	"PBNEON2026":  {Label: "Hadiah AUG A3 E-Sport (3 Hari) + 1.000 Gold", Gold: 1000, ItemID: 103063, ItemName: "AUG A3 E-Sport", ItemDays: 3},
	"NEONPLAY2026": {Label: "Hadiah AUG A3 E-Sport (3 Hari) + 1.000 Gold", Gold: 1000, ItemID: 103063, ItemName: "AUG A3 E-Sport", ItemDays: 3},
	"STARTERPACK": {Label: "Paket Pemula Kriss S.V Cupid (3 Hari) + 1.000 Gold", Gold: 1000, ItemID: 104005, ItemName: "Kriss S.V Cupid", ItemDays: 3},
	"SNIPER3HARI": {Label: "Hadiah Cheytac M200 (3 Hari) + 500 Gold", Gold: 500, ItemID: 105030, ItemName: "Cheytac M200", ItemDays: 3},
	"FREEVIP":     {Label: "VIP Silver + P90 Ext. (3 Hari)", VipTier: 1, ItemID: 104011, ItemName: "P90 Ext.", ItemDays: 3},
	"P90NEON":      {Label: "Edisi Terbatas P90 Neon (3 Hari) + 1.000 Gold", Gold: 1000, ItemID: 104078, ItemName: "P90 Neon (Limited)", ItemDays: 3},
	"AUGNEON":      {Label: "Edisi Terbatas AUG A3 Neon (3 Hari) + 1.000 Gold", Gold: 1000, ItemID: 103699, ItemName: "AUG A3 Neon (Limited)", ItemDays: 3},
	"CHEYTACNEON":  {Label: "Edisi Terbatas Cheytac M200 Neon (3 Hari) + 1.000 Gold", Gold: 1000, ItemID: 105995, ItemName: "Cheytac M200 Neon (Limited)", ItemDays: 3},
	"KARAMBITNEON": {Label: "Edisi Terbatas Karambit Neon (3 Hari) + 1.000 Gold", Gold: 1000, ItemID: 301995, ItemName: "Karambit Neon (Limited)", ItemDays: 3},
	"GLACIERXMAS": {Label: "Xmas Special AUG A3 Glacier (3 Hari) + 1.000 Gold", Gold: 1000, ItemID: 103914, ItemName: "AUG A3 Glacier", ItemDays: 3},
	"XMAS2026":    {Label: "Xmas Special T77 Glacier Dual (3 Hari) + 1.000 Gold", Gold: 1000, ItemID: 104744, ItemName: "T77 Glacier (Dual Mode)", ItemDays: 3},
}

const (
	freeCoinGold        = 500
	freeCoinCash        = 0
	freeCoinCooldownSec = 24 * 60 * 60
	dailyGold           = 1000
	dailyCash           = 500
)

var vipPrices = map[int]int{1: 5000, 2: 12000}

type MedalPackItem struct {
	ID              string `json:"id"`
	Name            string `json:"name"`
	Category        string `json:"category"`
	Cash            int    `json:"cash"`
	Ribbon          int    `json:"ribbon"`
	Ensign          int    `json:"ensign"`
	Medal           int    `json:"medal"`
	Master          int    `json:"master"`
	UnlockAllTitles bool   `json:"unlockAllTitles"`
	Note            string `json:"note"`
}

var MedalCatalog = []MedalPackItem{
	{ID: "pack-ribbon", Name: "Paket Bros (+25 Ribbon)", Category: "Medal Title", Cash: 1500 * shared.ItemPriceMultiplier, Ribbon: 25, Note: "Untuk membuka Title dasar (Baris 1–4)"},
	{ID: "pack-ensign", Name: "Paket Insignia (+25 Ensign)", Category: "Medal Title", Cash: 2000 * shared.ItemPriceMultiplier, Ensign: 25, Note: "Untuk membuka Title cabang Assault / SMG / Sniper / SG"},
	{ID: "pack-medal", Name: "Paket Medal (+25 Medal)", Category: "Medal Title", Cash: 2500 * shared.ItemPriceMultiplier, Medal: 25, Note: "Untuk membuka Title tingkat menengah & tinggi"},
	{ID: "pack-master", Name: "Paket Blue Order (+20 Master Medal)", Category: "Medal Title", Cash: 3000 * shared.ItemPriceMultiplier, Master: 20, Note: "Order Biru untuk Title elite & baret"},
	{ID: "pack-all-medals", Name: "Paket Komplit Medal (+30 Semua)", Category: "Paket Hemat", Cash: 6500 * shared.ItemPriceMultiplier, Ribbon: 30, Ensign: 30, Medal: 30, Master: 30, Note: "Dapat +30 semua 4 jenis medal sekaligus"},
	{ID: "unlock-all-titles", Name: "Buka Semua 44 Title + 3 Slot (Instan)", Category: "Unlock Instan", Cash: 15000 * shared.ItemPriceMultiplier, UnlockAllTitles: true, Note: "Langsung buka seluruh 44 Title & 3 slot pasang Title"},
}

type authedPrivateRow struct {
	PlayerID int64
	Nickname string
	Gold     int
	Cash     int
	Tags     int
	VipTier  int
	Ribbon   int
	Ensign   int
	Medal    int
	Master   int
}

func cafeBenefitName(tier int) string {
	switch tier {
	case 0:
		return "None"
	case 1:
		return "Silver"
	case 2:
		return "Gold"
	default:
		return strconv.Itoa(tier)
	}
}

func jakartaDateKey() string {
	loc, err := time.LoadLocation("Asia/Jakarta")
	if err != nil {
		loc = time.FixedZone("WIB", 7*3600)
	}
	return time.Now().In(loc).Format("2006-01-02")
}

func formatIDInt(n int) string {
	s := fmt.Sprintf("%d", n)
	if len(s) <= 3 {
		return s
	}
	var b strings.Builder
	rem := len(s) % 3
	if rem > 0 {
		b.WriteString(s[:rem])
		if len(s) > rem {
			b.WriteByte('.')
		}
	}
	for i := rem; i < len(s); i += 3 {
		if i > rem {
			b.WriteByte('.')
		}
		b.WriteString(s[i : i+3])
	}
	return b.String()
}

func (g *Gateway) authPrivateAccount(ctx context.Context, r *http.Request) (*authedPrivateRow, error) {
	hdr := r.Header.Get("Authorization")
	if !strings.HasPrefix(hdr, "Bearer ") {
		return nil, &db.APIError{Status: 401, Message: "Sesi tidak ditemukan, silakan login ulang."}
	}
	tok := strings.TrimSpace(strings.TrimPrefix(hdr, "Bearer "))
	if tok == "" {
		return nil, &db.APIError{Status: 401, Message: "Sesi tidak ditemukan, silakan login ulang."}
	}
	var a authedPrivateRow
	err := g.db.Pool.QueryRow(ctx, `
		SELECT player_id, COALESCE(nickname,''), COALESCE(gold,0), COALESCE(cash,0), COALESCE(tags,0), COALESCE(pc_cafe,0),
		       COALESCE(ribbon,0), COALESCE(ensign,0), COALESCE(medal,0), COALESCE(master_medal,0)
		  FROM accounts WHERE token = $1 OR token = $2 LIMIT 1`, db.StoredToken(tok), tok).
		Scan(&a.PlayerID, &a.Nickname, &a.Gold, &a.Cash, &a.Tags, &a.VipTier, &a.Ribbon, &a.Ensign, &a.Medal, &a.Master)
	if err != nil {
		return nil, &db.APIError{Status: 401, Message: "Sesi tidak valid, silakan login ulang."}
	}
	return &a, nil
}

func (g *Gateway) addMoneyDB(ctx context.Context, pid int64, goldDelta, cashDelta int) (newGold, newCash int, ok bool, err error) {
	if cashDelta < 0 || goldDelta < 0 {
		err = g.db.Pool.QueryRow(ctx, `
			UPDATE accounts
			   SET gold = gold + $2, cash = cash + $3
			 WHERE player_id = $1 AND gold + $2 >= 0 AND cash + $3 >= 0
			 RETURNING gold, cash`, pid, goldDelta, cashDelta).Scan(&newGold, &newCash)
		if err != nil {
			if strings.Contains(err.Error(), "no rows") {
				return 0, 0, false, nil
			}
			return 0, 0, false, err
		}
		return newGold, newCash, true, nil
	}
	err = g.db.Pool.QueryRow(ctx, `
		UPDATE accounts SET gold = gold + $2, cash = cash + $3 WHERE player_id = $1 RETURNING gold, cash`,
		pid, goldDelta, cashDelta).Scan(&newGold, &newCash)
	return newGold, newCash, err == nil, err
}

func (g *Gateway) claimReward(ctx context.Context, pid int64, key string, cooldown, gold, cash int) (claimedAt int64, newGold, newCash int, err error) {
	tx, err := g.db.Pool.Begin(ctx)
	if err != nil {
		return 0, 0, 0, err
	}
	defer tx.Rollback(ctx)
	err = tx.QueryRow(ctx, `
		INSERT INTO pb_private_claims (player_id, claim_key, claimed_at)
		VALUES ($1, $2, now())
		ON CONFLICT (player_id, claim_key) DO UPDATE SET claimed_at = now()
		WHERE $3::integer > 0 AND pb_private_claims.claimed_at <= now() - ($3 * interval '1 second')
		RETURNING EXTRACT(EPOCH FROM claimed_at)::bigint`, pid, key, cooldown).Scan(&claimedAt)
	if err != nil {
		return 0, 0, 0, err
	}
	err = tx.QueryRow(ctx, `UPDATE accounts SET gold = gold + $2, cash = cash + $3
		WHERE player_id = $1 RETURNING gold, cash`, pid, gold, cash).Scan(&newGold, &newCash)
	if err != nil {
		return 0, 0, 0, fmt.Errorf("apply reward to account: %v", err)
	}
	return claimedAt, newGold, newCash, tx.Commit(ctx)
}

func countUnlockedTitles(flags int64) int {
	cnt := 0
	uf := uint64(flags)
	for id := 1; id <= 44; id++ {
		if (uf & (uint64(1) << uint(id))) != 0 {
			cnt++
		}
	}
	return cnt
}

func (g *Gateway) effectiveVIPCatalog(ctx context.Context) []VipCatalogItem {
	rows, err := g.db.Pool.Query(ctx, `
		SELECT item_id, name, category, days, cash, min_vip, note, active
		  FROM pb_gm_vip_items
		 ORDER BY sort_order ASC, item_id ASC`)
	if err != nil {
		return VIPCatalog
	}
	defer rows.Close()
	overrides := make(map[int]VipCatalogItem)
	disabled := make(map[int]bool)
	extra := []VipCatalogItem{}
	baseSet := make(map[int]bool, len(VIPCatalog))
	for _, b := range VIPCatalog {
		baseSet[b.ItemID] = true
	}
	for rows.Next() {
		var it VipCatalogItem
		var active bool
		if scanErr := rows.Scan(&it.ItemID, &it.Name, &it.Category, &it.Days, &it.Cash, &it.MinVIP, &it.Note, &active); scanErr == nil {
			if !active {
				disabled[it.ItemID] = true
			} else if baseSet[it.ItemID] {
				overrides[it.ItemID] = it
			} else {
				extra = append(extra, it)
			}
		}
	}
	out := make([]VipCatalogItem, 0, len(VIPCatalog)+len(extra))
	for _, b := range VIPCatalog {
		if disabled[b.ItemID] {
			continue
		}
		if ov, ok := overrides[b.ItemID]; ok {
			out = append(out, ov)
		} else {
			out = append(out, b)
		}
	}
	out = append(out, extra...)
	return out
}

func (g *Gateway) effectiveRedeemCodes(ctx context.Context) map[string]RedeemDef {
	out := make(map[string]RedeemDef, len(RedeemCodes))
	for k, v := range RedeemCodes {
		out[k] = v
	}
	rows, err := g.db.Pool.Query(ctx, `
		SELECT code, label, gold, cash, vip_tier, item_id, item_name, item_days, active
		  FROM pb_gm_redeem_codes`)
	if err != nil {
		return out
	}
	defer rows.Close()
	for rows.Next() {
		var code string
		var def RedeemDef
		var active bool
		if scanErr := rows.Scan(&code, &def.Label, &def.Gold, &def.Cash, &def.VipTier, &def.ItemID, &def.ItemName, &def.ItemDays, &active); scanErr == nil {
			code = strings.ToUpper(strings.TrimSpace(code))
			if code == "" {
				continue
			}
			if !active {
				delete(out, code)
			} else {
				out[code] = def
			}
		}
	}
	return out
}

func (g *Gateway) buildPrivateStatus(ctx context.Context, a *authedPrivateRow) (map[string]any, error) {
	dailyKey := "daily:" + jakartaDateKey()
	rows, err := g.db.Pool.Query(ctx, `
		SELECT claim_key, EXTRACT(EPOCH FROM claimed_at)::bigint AS ts
		  FROM pb_private_claims
		 WHERE (player_id = $1 AND claim_key IN ('free_coin', $2)) OR (player_id = $1 AND claim_key LIKE 'code:%')`,
		a.PlayerID, dailyKey)
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	var freeCoinNextAt int64
	dailyClaimed := false
	redeemedSet := make(map[string]bool)
	redeemedCodes := []string{}
	nowSec := time.Now().Unix()

	for rows.Next() {
		var k string
		var ts int64
		if err := rows.Scan(&k, &ts); err != nil {
			return nil, err
		}
		if k == "free_coin" {
			if next := ts + freeCoinCooldownSec; next > nowSec {
				freeCoinNextAt = next * 1000
			}
		} else if k == dailyKey {
			dailyClaimed = true
		} else if strings.HasPrefix(k, "code:") {
			c := k[5:]
			redeemedSet[c] = true
			redeemedCodes = append(redeemedCodes, c)
		}
	}
	mult := 1
	if a.VipTier >= 1 {
		mult = 2
	}
	codesMap := g.effectiveRedeemCodes(ctx)
	avail := make([]map[string]any, 0, len(codesMap))
	for code, def := range codesMap {
		avail = append(avail, map[string]any{
			"code": code, "label": def.Label, "claimed": redeemedSet[code],
		})
	}
	vipCat := g.effectiveVIPCatalog(ctx)
	var titleFlags int64
	titleSlots := 1
	_ = g.db.Pool.QueryRow(ctx, `SELECT COALESCE(flags,0), COALESCE(slots,1) FROM player_titles WHERE owner_id = $1`, a.PlayerID).Scan(&titleFlags, &titleSlots)
	if titleSlots < 1 {
		titleSlots = 1
	}

	return map[string]any{
		"ok":       true,
		"nickname": a.Nickname,
		"gold":     a.Gold,
		"cash":     a.Cash,
		"vipTier":  a.VipTier,
		"freeCoin": map[string]any{
			"gold": freeCoinGold, "cash": freeCoinCash,
			"cooldownSec": freeCoinCooldownSec, "nextClaimAt": freeCoinNextAt,
		},
		"dailyBonus": map[string]any{
			"gold": dailyGold * mult, "cash": dailyCash,
			"claimedToday": dailyClaimed, "vipMultiplier": mult,
		},
		"vipPrices": vipPrices,
		"catalog":   vipCat,
		"medals": map[string]any{
			"ribbon":         a.Ribbon,
			"ensign":         a.Ensign,
			"medal":          a.Medal,
			"master":         a.Master,
			"titleSlots":     titleSlots,
			"unlockedTitles": countUnlockedTitles(titleFlags),
		},
		"medalCatalog":   MedalCatalog,
		"redeemedCodes":  redeemedCodes,
		"availableCodes": avail,
	}, nil
}

func (g *Gateway) grantPrivateItem(ctx context.Context, pid int64, itemID int, name string, days int) error {
	durSec := uint32(days * 86400)
	if g.onItemGrant != nil {
		handled, ok := g.onItemGrant(pid, itemID, name, durSec)
		if handled {
			if !ok {
				return fmt.Errorf("grant live item failed")
			}
			return nil
		}
	}
	var objID int64
	var equip int
	var count int64
	err := g.db.Pool.QueryRow(ctx, `SELECT object_id, equip, count FROM player_items WHERE owner_id = $1 AND id = $2 LIMIT 1`, pid, itemID).Scan(&objID, &equip, &count)
	if err != nil {
		_, err = g.db.Pool.Exec(ctx, `INSERT INTO player_items(owner_id, id, name, count, equip) VALUES($1, $2, $3, $4, 1)`, pid, itemID, name, int64(durSec))
		return err
	}
	switch equip {
	case shared.ItemEquipDurable:
		_, err = g.db.Pool.Exec(ctx, `UPDATE player_items SET count = count + $1 WHERE object_id = $2`, int64(durSec), objID)
		return err
	case shared.ItemEquipTemporary:
		now := g.cfg.Now()
		loc := now.Location()
		exact := shared.ConvertDate(strconv.FormatInt(count, 10), loc)
		if exact.Before(now) {
			exact = now
		}
		next := shared.NowNum(exact.Add(time.Duration(durSec)*time.Second), "yyMMddHHmm")
		_, err = g.db.Pool.Exec(ctx, `UPDATE player_items SET count = $1 WHERE object_id = $2`, int64(next), objID)
		return err
	default:
		return nil
	}
}

func (g *Gateway) handlePrivateAPI(w http.ResponseWriter, r *http.Request, pathname string) error {
	ctx := r.Context()
	acc, err := g.authPrivateAccount(ctx, r)
	if err != nil {
		return err
	}

	switch {
	case r.Method == http.MethodGet && pathname == "/api/private/status":
		w.Header().Set("Cache-Control", "no-store")
		st, err := g.buildPrivateStatus(ctx, acc)
		if err != nil {
			return err
		}
		writeJSON(w, 200, st)
		return nil

	case r.Method == http.MethodGet && pathname == "/api/private/hud-config":
		w.Header().Set("Cache-Control", "no-store")
		cfgJSON, updatedAt, err := g.db.GetPlayerHudConfig(ctx, acc.PlayerID)
		if err != nil {
			return err
		}
		if cfgJSON == "" {
			writeJSON(w, 200, map[string]any{"ok": true, "config": nil, "updatedAt": int64(0)})
			return nil
		}
		writeJSON(w, 200, map[string]any{"ok": true, "config": json.RawMessage(cfgJSON), "updatedAt": updatedAt})
		return nil

	case r.Method == http.MethodPost && pathname == "/api/private/hud-config":
		rawBody, err := io.ReadAll(io.LimitReader(r.Body, 16384))
		if err != nil {
			return &db.APIError{Status: 400, Message: "invalid body"}
		}
		var body struct {
			Config    json.RawMessage `json:"config"`
			UpdatedAt int64           `json:"updatedAt"`
		}
		if err := json.Unmarshal(rawBody, &body); err != nil {
			return &db.APIError{Status: 400, Message: "invalid JSON body"}
		}
		trimmed := bytes.TrimSpace(body.Config)
		if len(trimmed) == 0 || !bytes.HasPrefix(trimmed, []byte("{")) || !json.Valid(trimmed) {
			return &db.APIError{Status: 400, Message: "config must be a JSON object"}
		}
		updatedAt := body.UpdatedAt
		if updatedAt <= 0 {
			updatedAt = time.Now().UnixMilli()
		}
		if err := g.db.SavePlayerHudConfig(ctx, acc.PlayerID, string(trimmed), updatedAt); err != nil {
			return err
		}
		writeJSON(w, 200, map[string]any{"ok": true, "updatedAt": updatedAt})
		return nil

	case r.Method == http.MethodPost && pathname == "/api/private/free-coin":
		ts, ng, nc, err := g.claimReward(ctx, acc.PlayerID, "free_coin", freeCoinCooldownSec, freeCoinGold, freeCoinCash)
		if errors.Is(err, pgx.ErrNoRows) {
			st, statusErr := g.buildPrivateStatus(ctx, acc)
			if statusErr != nil {
				return statusErr
			}
			nextAt, _ := st["freeCoin"].(map[string]any)["nextClaimAt"].(int64)
			waitSec := int(math.Max(1, math.Ceil(float64(nextAt-time.Now().UnixMilli())/1000.0)))
			return &db.APIError{Status: 429, Message: fmt.Sprintf("Free Coin masih cooldown. Coba lagi dalam %d detik.", waitSec)}
		}
		if err != nil {
			return err
		}
		if g.onWalletSync != nil {
			g.onWalletSync(acc.PlayerID, ng, nc, nil)
		}
		writeJSON(w, 200, map[string]any{
			"ok":          true,
			"message":     fmt.Sprintf("Berhasil klaim +%s Gold!", formatIDInt(freeCoinGold)),
			"gold":        ng,
			"cash":        nc,
			"nextClaimAt": (ts + freeCoinCooldownSec) * 1000,
		})
		return nil

	case r.Method == http.MethodPost && pathname == "/api/private/daily-bonus":
		dailyKey := "daily:" + jakartaDateKey()
		mult := 1
		if acc.VipTier >= 1 {
			mult = 2
		}
		gAdd, cAdd := dailyGold*mult, dailyCash
		_, ng, nc, err := g.claimReward(ctx, acc.PlayerID, dailyKey, 0, gAdd, cAdd)
		if errors.Is(err, pgx.ErrNoRows) {
			return &db.APIError{Status: 409, Message: "Bonus Harian hari ini sudah diklaim."}
		}
		if err != nil {
			return err
		}
		if g.onWalletSync != nil {
			g.onWalletSync(acc.PlayerID, ng, nc, nil)
		}
		vipNote := ""
		if mult > 1 {
			vipNote = " (Gold 2× VIP)"
		}
		writeJSON(w, 200, map[string]any{
			"ok":      true,
			"message": fmt.Sprintf("Bonus Harian%s: +%s Gold & +%s Cash!", vipNote, formatIDInt(gAdd), formatIDInt(cAdd)),
			"gold":    ng,
			"cash":    nc,
		})
		return nil

	case r.Method == http.MethodPost && pathname == "/api/private/vip-upgrade":
		var body struct {
			Tier int `json:"tier"`
		}
		if err := readJSON(r, &body); err != nil {
			return err
		}
		if body.Tier != 1 && body.Tier != 2 {
			return &db.APIError{Status: 400, Message: "Tier VIP tidak valid."}
		}
		if acc.VipTier >= body.Tier {
			return &db.APIError{Status: 400, Message: "Akun kamu sudah memiliki tier VIP ini atau lebih tinggi."}
		}
		cost := vipPrices[body.Tier]
		ng, nc, ok, err := g.addMoneyDB(ctx, acc.PlayerID, 0, -cost)
		if err != nil {
			return err
		}
		if !ok {
			return &db.APIError{Status: 400, Message: fmt.Sprintf("Cash tidak cukup (butuh %s Cash).", formatIDInt(cost))}
		}
		if _, err := g.db.Pool.Exec(ctx, `UPDATE accounts SET pc_cafe = $1 WHERE player_id = $2`, body.Tier, acc.PlayerID); err != nil {
			return err
		}
		shared.UpsertPlayerVIP(ctx, g.db.Pool, acc.PlayerID, cafeBenefitName(body.Tier), shared.PermanentVIPExpirate)
		if g.onWalletSync != nil {
			t := body.Tier
			g.onWalletSync(acc.PlayerID, ng, nc, &t)
		}
		label := "VIP Silver"
		if body.Tier == 2 {
			label = "VIP Gold"
		}
		writeJSON(w, 200, map[string]any{
			"ok":      true,
			"vipTier": body.Tier,
			"gold":    ng,
			"cash":    nc,
			"message": fmt.Sprintf("Selamat! Status akun naik menjadi %s.", label),
		})
		return nil

	case r.Method == http.MethodPost && pathname == "/api/private/vip-buy":
		var body struct {
			ItemID int `json:"itemId"`
		}
		if err := readJSON(r, &body); err != nil {
			return err
		}
		vipCat := g.effectiveVIPCatalog(ctx)
		var item *VipCatalogItem
		for i := range vipCat {
			if vipCat[i].ItemID == body.ItemID {
				item = &vipCat[i]
				break
			}
		}
		if item == nil {
			return &db.APIError{Status: 404, Message: "Item VIP tidak ditemukan."}
		}
		if acc.VipTier < item.MinVIP {
			reqTier := "VIP Silver+"
			if item.MinVIP == 2 {
				reqTier = "VIP Gold"
			}
			return &db.APIError{Status: 403, Message: fmt.Sprintf("Item ini khusus %s. Silakan upgrade VIP dulu.", reqTier)}
		}
		ng, nc, ok, err := g.addMoneyDB(ctx, acc.PlayerID, 0, -item.Cash)
		if err != nil {
			return err
		}
		if !ok {
			return &db.APIError{Status: 400, Message: fmt.Sprintf("Cash tidak cukup untuk membeli %s (%s Cash).", item.Name, formatIDInt(item.Cash))}
		}
		if err := g.grantPrivateItem(ctx, acc.PlayerID, item.ItemID, item.Name, item.Days); err != nil {
			_, _, _, _ = g.addMoneyDB(ctx, acc.PlayerID, 0, item.Cash)
			return &db.APIError{Status: 500, Message: "Gagal menambahkan item ke Inventori."}
		}
		if g.onWalletSync != nil {
			g.onWalletSync(acc.PlayerID, ng, nc, nil)
		}
		_ = json.Marshal // ensure json import used if needed
		writeJSON(w, 200, map[string]any{
			"ok":      true,
			"item":    item,
			"gold":    ng,
			"cash":    nc,
			"message": fmt.Sprintf("%s (%d hari) berhasil dibeli dan langsung masuk ke Inventori!", item.Name, item.Days),
		})
		return nil

	case r.Method == http.MethodPost && pathname == "/api/private/redeem":
		var body struct {
			Code string `json:"code"`
		}
		if err := readJSON(r, &body); err != nil {
			return err
		}
		code := strings.ToUpper(strings.TrimSpace(body.Code))
		codesMap := g.effectiveRedeemCodes(ctx)
		def, ok := codesMap[code]
		if !ok {
			return &db.APIError{Status: 404, Message: "Kode redeem tidak ditemukan atau sudah kedaluwarsa."}
		}
		tag, err := g.db.Pool.Exec(ctx, `INSERT INTO pb_private_claims (player_id, claim_key) VALUES ($1, $2) ON CONFLICT DO NOTHING`, acc.PlayerID, "code:"+code)
		if err != nil {
			return err
		}
		if tag.RowsAffected() == 0 {
			return &db.APIError{Status: 409, Message: fmt.Sprintf("Kode %s sudah pernah digunakan di akun ini.", code)}
		}
		ng, nc := acc.Gold, acc.Cash
		if def.Gold != 0 || def.Cash != 0 {
			ng, nc, _, err = g.addMoneyDB(ctx, acc.PlayerID, def.Gold, def.Cash)
			if err != nil {
				return err
			}
		}
		nextVip := acc.VipTier
		if def.VipTier > acc.VipTier {
			nextVip = def.VipTier
			_, _ = g.db.Pool.Exec(ctx, `UPDATE accounts SET pc_cafe = $1 WHERE player_id = $2`, nextVip, acc.PlayerID)
			shared.UpsertPlayerVIP(ctx, g.db.Pool, acc.PlayerID, cafeBenefitName(nextVip), shared.PermanentVIPExpirate)
		}
		if def.ItemID > 0 && def.ItemDays > 0 {
			if itemErr := g.grantPrivateItem(ctx, acc.PlayerID, def.ItemID, def.ItemName, def.ItemDays); itemErr != nil {
				return &db.APIError{Status: 500, Message: "Gagal menambahkan hadiah senjata ke Inventori."}
			}
		}
		if g.onWalletSync != nil {
			var vt *int
			if nextVip != acc.VipTier {
				vt = &nextVip
			}
			g.onWalletSync(acc.PlayerID, ng, nc, vt)
		}
		msg := fmt.Sprintf("Kode %s berhasil ditukar (%s)!", code, def.Label)
		if def.ItemID > 0 {
			msg += " Senjata langsung masuk ke Inventori!"
		}
		writeJSON(w, 200, map[string]any{
			"ok":      true,
			"code":    code,
			"gold":    ng,
			"cash":    nc,
			"vipTier": nextVip,
			"message": msg,
		})
		return nil

	case r.Method == http.MethodPost && pathname == "/api/private/buy-medals":
		var body struct {
			PackID string `json:"packId"`
		}
		if err := readJSON(r, &body); err != nil {
			return err
		}
		var pack *MedalPackItem
		for i := range MedalCatalog {
			if MedalCatalog[i].ID == body.PackID {
				pack = &MedalCatalog[i]
				break
			}
		}
		if pack == nil {
			return &db.APIError{Status: 404, Message: "Paket Medal/Title tidak ditemukan."}
		}
		ng, nc, ok, err := g.addMoneyDB(ctx, acc.PlayerID, 0, -pack.Cash)
		if err != nil {
			return err
		}
		if !ok {
			return &db.APIError{Status: 400, Message: fmt.Sprintf("Cash tidak cukup untuk %s (%s Cash).", pack.Name, formatIDInt(pack.Cash))}
		}
		nRib, nEns, nMed, nMas := acc.Ribbon, acc.Ensign, acc.Medal, acc.Master
		var titleFlagsPtr *uint64
		var titleSlotsPtr *int
		unlockedTitles := 0
		titleSlots := 1
		if pack.UnlockAllTitles {
			allFlags := (uint64(1) << 45) - 2
			slots := 3
			_, err = g.db.Pool.Exec(ctx, `
				INSERT INTO player_titles (owner_id, flags, slots)
				VALUES ($1, $2, 3)
				ON CONFLICT (owner_id) DO UPDATE SET flags = (player_titles.flags | $2), slots = GREATEST(player_titles.slots, 3)`,
				acc.PlayerID, int64(allFlags))
			if err != nil {
				_, _, _, _ = g.addMoneyDB(ctx, acc.PlayerID, 0, pack.Cash)
				return &db.APIError{Status: 500, Message: "Gagal membuka semua Title di database."}
			}
			_, _ = g.db.Pool.Exec(ctx, `
				INSERT INTO player_items (owner_id, id, name, count, equip)
				SELECT $1, v.id, v.name, 1, 3
				FROM (VALUES
					(2700014, 'Beret Title Assault'),
					(2700015, 'Beret Title Handgun'),
					(2700016, 'Beret Title Sniper'),
					(2700017, 'Beret Title Submachine'),
					(2700018, 'Beret Title Shotgun')
				) AS v(id, name)
				WHERE NOT EXISTS (
					SELECT 1 FROM player_items pi WHERE pi.owner_id = $1 AND pi.id = v.id
				)`, acc.PlayerID)
			titleFlagsPtr = &allFlags
			titleSlotsPtr = &slots
			unlockedTitles = 44
			titleSlots = 3
		} else {
			err = g.db.Pool.QueryRow(ctx, `
				UPDATE accounts
				   SET ribbon = COALESCE(ribbon,0) + $2,
				       ensign = COALESCE(ensign,0) + $3,
				       medal = COALESCE(medal,0) + $4,
				       master_medal = COALESCE(master_medal,0) + $5
				 WHERE player_id = $1
				 RETURNING ribbon, ensign, medal, master_medal`,
				acc.PlayerID, pack.Ribbon, pack.Ensign, pack.Medal, pack.Master).Scan(&nRib, &nEns, &nMed, &nMas)
			if err != nil {
				_, _, _, _ = g.addMoneyDB(ctx, acc.PlayerID, 0, pack.Cash)
				return &db.APIError{Status: 500, Message: "Gagal menambahkan medal ke akun."}
			}
			var tf int64
			_ = g.db.Pool.QueryRow(ctx, `SELECT COALESCE(flags,0), COALESCE(slots,1) FROM player_titles WHERE owner_id = $1`, acc.PlayerID).Scan(&tf, &titleSlots)
			unlockedTitles = countUnlockedTitles(tf)
		}
		if g.onProfileSync != nil {
			g.onProfileSync(acc.PlayerID, ng, nc, nRib, nEns, nMed, nMas, titleFlagsPtr, titleSlotsPtr)
		} else if g.onWalletSync != nil {
			g.onWalletSync(acc.PlayerID, ng, nc, nil)
		}
		writeJSON(w, 200, map[string]any{
			"ok":             true,
			"gold":           ng,
			"cash":           nc,
			"ribbon":         nRib,
			"ensign":         nEns,
			"medal":          nMed,
			"master":         nMas,
			"titleSlots":     titleSlots,
			"unlockedTitles": unlockedTitles,
			"message":        fmt.Sprintf("%s berhasil dibeli dan langsung aktif di akunmu!", pack.Name),
		})
		return nil

	default:
		return &db.APIError{Status: 404, Message: "Endpoint private tidak ditemukan."}
	}
}
