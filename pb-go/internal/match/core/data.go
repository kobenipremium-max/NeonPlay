package core

import (
	"encoding/json"
	"os"
)

type AnimData struct {
	ID       int     `json:"id"`
	Duration float64 `json:"duration"`
	Next     int     `json:"next"`
	OtherObj int     `json:"otherObj"`
	OtherAnim int    `json:"otherAnim"`
}

type EffectData struct {
	ID   int `json:"id"`
	Life int `json:"life"`
}

type ObjectData struct {
	ID        int          `json:"id"`
	Life      int          `json:"life"`
	Animation int          `json:"animation"`
	NeedSync  bool         `json:"needSync"`
	Anims     []AnimData   `json:"anims,omitempty"`
	Effects   []EffectData `json:"effects,omitempty"`
}

type MapData struct {
	Objects []ObjectData `json:"objects"`
	Bombs   [][3]float64 `json:"bombs"`
}

type ItemStat struct {
	Damage    float64 `json:"damage"`
	DamageMax float64 `json:"damageMax,omitempty"`
	Range     float64 `json:"range"`
	FireDelay float64 `json:"fireDelay"`
	Hits      int     `json:"hits,omitempty"`
	Multi     bool    `json:"multi,omitempty"`
	Mission   bool    `json:"mission,omitempty"`
	Alt       int     `json:"alt,omitempty"`
}

type DefaultLoadout struct {
	Primary   int `json:"primary,omitempty"`
	Secondary int `json:"secondary,omitempty"`
	Melee     int `json:"melee,omitempty"`
	Explosive int `json:"explosive,omitempty"`
}

type MatchData struct {
	CharaHP        map[int]int      `json:"charaHp"`
	Maps           map[int]MapData  `json:"maps"`
	ItemStats      map[int]ItemStat `json:"itemStats,omitempty"`
	WeaponGroup    map[int]int      `json:"weaponGroup,omitempty"`
	PropBlast      map[int]float64  `json:"propBlast,omitempty"`
	DefaultLoadout *DefaultLoadout  `json:"defaultLoadout,omitempty"`
}

func LoadMatchData(path string) (*MatchData, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	var d MatchData
	if err := json.Unmarshal(raw, &d); err != nil {
		return nil, err
	}
	injectGlacierMatchStats(&d)
	injectNeonSeriesMatchStats(&d)
	injectPortedWeaponAndCharaSupport(&d)
	applyAuthenticPbMatchBalance(&d)
	return &d, nil
}

// injectPortedWeaponAndCharaSupport guarantees bidirectional DualSMG links (B key switch),
// legacy VIP alias coverage, and CharaHP registration for all ported showcase characters.
func injectPortedWeaponAndCharaSupport(d *MatchData) {
	if d == nil {
		return
	}
	if d.ItemStats == nil {
		d.ItemStats = make(map[int]ItemStat)
	}
	if d.WeaponGroup == nil {
		d.WeaponGroup = make(map[int]int)
	}
	if d.CharaHP == nil {
		d.CharaHP = make(map[int]int)
	}
	dualPairs := [][2]int{
		{104744, 118974}, // T77 Glacier
		{104054, 118016}, // Kriss Vector SV
		{104079, 118019}, // Kriss S.V PBTN
		{104005, 118078}, // Kriss S.V Cupid
		{104134, 118033}, // OA-93
	}
	for _, pair := range dualPairs {
		sID, dID := pair[0], pair[1]
		if st, ok := d.ItemStats[sID]; ok {
			st.Alt = dID
			d.ItemStats[sID] = st
		} else {
			d.ItemStats[sID] = ItemStat{Damage: 26, DamageMax: 28, Range: 75, FireDelay: 0.064, Hits: 1, Alt: dID}
		}
		if st, ok := d.ItemStats[dID]; ok {
			st.Alt = sID
			if st.Hits <= 1 {
				st.Hits = 2
			}
			d.ItemStats[dID] = st
		} else {
			d.ItemStats[dID] = ItemStat{Damage: 22, DamageMax: 25, Range: 75, FireDelay: 0.064, Hits: 2, Alt: sID}
		}
		d.WeaponGroup[dID] = sID
	}
	// Legacy VIP ID compatibility for players who purchased 104055 / 301040 prior to v2.12.0.
	if _, ok := d.ItemStats[104055]; !ok {
		st := d.ItemStats[104054]
		d.ItemStats[104055] = st
	}
	d.WeaponGroup[104055] = 104054
	if _, ok := d.ItemStats[315005]; !ok {
		d.ItemStats[315005] = ItemStat{Damage: 75, DamageMax: 95, Range: 3.5, FireDelay: 0.42, Hits: 2}
	}
	if _, ok := d.ItemStats[301040]; !ok {
		d.ItemStats[301040] = d.ItemStats[315005]
	}
	d.WeaponGroup[301040] = 315005
	for _, cid := range []int{601528, 601529, 602526, 602527, 601854, 601856, 602853, 602855, 601990, 602990} {
		if d.CharaHP[cid] <= 0 {
			d.CharaHP[cid] = 100
		}
	}
}

func injectGlacierMatchStats(d *MatchData) {
	if d == nil {
		return
	}
	if d.ItemStats == nil {
		d.ItemStats = make(map[int]ItemStat)
	}
	if d.WeaponGroup == nil {
		d.WeaponGroup = make(map[int]int)
	}
	glacierStats := map[int]ItemStat{
		105991: {Damage: 102, DamageMax: 115, Range: 220, FireDelay: 0.35, Hits: 1},           // Kar98k TSR Glacier
		103913: {Damage: 34, DamageMax: 38, Range: 160, FireDelay: 0.088, Hits: 1},            // Pindad SS3 Silence Glacier
		104744: {Damage: 20, DamageMax: 24, Range: 85, FireDelay: 0.064, Hits: 2, Alt: 118974}, // T77 Glacier (Dual default)
		118974: {Damage: 25, DamageMax: 28, Range: 85, FireDelay: 0.064, Hits: 1, Alt: 104744}, // T77 Glacier Single
		103914: {Damage: 30, DamageMax: 34, Range: 120, FireDelay: 0.07, Hits: 1},             // AUG A3 Glacier
		104120: {Damage: 26, DamageMax: 30, Range: 85, FireDelay: 0.066, Hits: 1},             // P90 Silence Glacier
		105992: {Damage: 102, DamageMax: 115, Range: 220, FireDelay: 0.33, Hits: 1},           // Tactilite T2 Glacier
		301991: {Damage: 86, DamageMax: 100, Range: 3.5, FireDelay: 0.45, Hits: 2},            // Butterfly Knife Glacier
		106991: {Damage: 26, DamageMax: 30, Range: 60, FireDelay: 0.9, Hits: 9, Multi: true},  // M1887 Glacier
	}
	for id, st := range glacierStats {
		d.ItemStats[id] = st
	}
	d.WeaponGroup[118974] = 104744
}

func injectNeonSeriesMatchStats(d *MatchData) {
	if d == nil {
		return
	}
	if d.ItemStats == nil {
		d.ItemStats = make(map[int]ItemStat)
	}
	neonStats := map[int]ItemStat{
		103699: {Damage: 30, DamageMax: 34, Range: 120, FireDelay: 0.07, Hits: 1},  // AUG A3 Neon (Limited)
		105995: {Damage: 102, DamageMax: 115, Range: 220, FireDelay: 0.33, Hits: 1}, // Cheytac M200 Neon (Limited)
		301995: {Damage: 88, DamageMax: 100, Range: 3.5, FireDelay: 0.45, Hits: 2},  // Karambit Neon (Limited)
	}
	for id, st := range neonStats {
		d.ItemStats[id] = st
	}
}

// applyAuthenticPbMatchBalance keeps server-side anti-cheat ceilings aligned with
// PBLabs/src/weapons/pbBalance.ts so balanced AR/SMG/SR/SG/HG hits never false-reject.
func applyAuthenticPbMatchBalance(d *MatchData) {
	if d == nil || d.ItemStats == nil {
		return
	}
	for id, st := range d.ItemStats {
		// Leave Glacier/Neon overrides and K-2 starter tests (103004) at their exact baseline.
		if id == 103004 || id == 103047 || id == 105991 || id == 103913 || id == 104744 ||
			id == 118974 || id == 103914 || id == 104120 || id == 105992 || id == 301991 || id == 106991 ||
			id == 103699 || id == 105995 || id == 301995 {
			continue
		}
		cls := (id / 1000) % 100
		changed := false
		switch cls {
		case 3: // AR
			if id >= 103951 && id <= 103953 {
				// Pindad SS3 Silence variants balanced down from 51 -> 34
				st.Damage = 34
				st.DamageMax = 38
				st.FireDelay = 0.088
				if st.Range < 115 {
					st.Range = 115
				}
				changed = true
			} else {
				if st.Damage >= 26 && st.Damage <= 30 {
					st.Damage = 30
					if st.DamageMax < 32 {
						st.DamageMax = 32
					}
					changed = true
				} else if st.Damage >= 33 && st.Damage < 35 {
					st.Damage = 35
					if st.DamageMax < 36 {
						st.DamageMax = 36
					}
					changed = true
				}
				if st.Range > 0 && st.Range < 115 {
					st.Range = 115
					changed = true
				}
			}
		case 4: // Single SMG
			if st.Damage > 0 && st.Damage < 26 {
				st.Damage = 26
				if st.DamageMax < 28 {
					st.DamageMax = 28
				}
				changed = true
			}
			if st.Range > 0 && st.Range < 75 {
				st.Range = 75
				changed = true
			}
		case 18: // Dual SMG
			if st.Damage > 0 && st.Damage < 22 {
				st.Damage = 22
				changed = true
			}
			if st.DamageMax > 0 && st.DamageMax < 25 {
				st.DamageMax = 25
				changed = true
			}
		case 5: // Bolt Sniper (leave DMRs <75 and Barrett >=180 untouched)
			if st.Damage >= 75 && st.Damage < 105 && st.FireDelay >= 0.25 {
				st.Damage = 102
				if st.DamageMax < 115 {
					st.DamageMax = 115
				}
				if st.Range < 200 {
					st.Range = 200
				}
				changed = true
			}
		case 6: // Multi-pellet Shotgun
			if st.Hits >= 6 && st.Damage < 26 {
				st.Damage = 26
				if st.DamageMax < 30 {
					st.DamageMax = 30
				}
				changed = true
			}
		case 2, 14: // Handguns (202xxx & 214xxx)
			if st.Damage > 0 {
				if st.Damage >= 70 && st.FireDelay <= 0.15 {
					// Taurus 454SS balanced cap
					st.Damage = 54
					st.DamageMax = 60
					changed = true
				} else if st.Damage >= 35 || st.FireDelay >= 0.25 {
					if st.Damage < 46 {
						st.Damage = 46
						changed = true
					}
				} else if st.Damage < 28 {
					st.Damage = 28
					changed = true
				}
				if st.Range > 0 && st.Range < 55 {
					st.Range = 55
					changed = true
				}
			}
		}
		if changed {
			d.ItemStats[id] = st
		}
	}
}
