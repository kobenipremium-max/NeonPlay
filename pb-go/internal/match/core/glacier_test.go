package core

import "testing"

func TestInjectGlacierMatchStats(t *testing.T) {
	d := &MatchData{}
	injectGlacierMatchStats(d)
	applyAuthenticPbMatchBalance(d)

	c := &Core{data: d}
	glacierIDs := []int{105991, 103913, 104744, 118974, 103914, 104120, 105992, 301991, 106991}
	for _, id := range glacierIDs {
		if _, ok := c.statsOf(id); !ok {
			t.Fatalf("missing ItemStat for glacier weapon %d", id)
		}
	}

	lo := make(map[int]struct{})
	c.addToLoadout(lo, 104744)
	if _, ok := lo[104744]; !ok {
		t.Fatalf("expected T77 Glacier dual 104744 in loadout")
	}
	if _, ok := lo[118974]; !ok {
		t.Fatalf("expected T77 Glacier single 118974 auto-added to loadout via Alt")
	}
	if st, ok := c.statsOf(104744); !ok || st.Hits != 2 {
		t.Fatalf("expected T77 Glacier 104744 Hits=2, got %+v", st)
	}
	if st, ok := c.statsOf(118974); !ok || st.Hits != 1 {
		t.Fatalf("expected T77 Glacier 118974 Hits=1, got %+v", st)
	}
}

func TestBalancedWeaponsPassAntiCheat(t *testing.T) {
	d := loadTestData(t)
	c := &Core{data: d}

	// Verify body damage (+10% HP ammo + 1.2 body rate) & headshots pass cleanly for every balanced family.
	cases := []struct {
		name     string
		weaponID int
		bodyDmg  int
		headDmg  int
		part     uint32
		single   bool
	}{
		{"AUG A3 ESports", 103063, 38, 200, hitPartALL, false},
		{"AUG A3 Inferno", 103147, 40, 200, hitPartALL, false},
		{"AUG A3 Glacier", 103914, 40, 200, hitPartALL, false},
		{"Pindad SS3 Glacier", 103913, 45, 200, hitPartALL, false},
		{"Pindad SS3 Silence", 103951, 45, 200, hitPartALL, false},
		{"AK-47 DualMag", 103002, 46, 200, hitPartALL, false},
		{"Kriss Dual", 118001, 25, 200, hitPartALL, false},
		{"P90 Silence Glacier", 104120, 34, 200, hitPartALL, false},
		{"T77 Glacier Dual", 104744, 26, 200, hitPartALL, false},
		{"Cheytac M200", 105030, 135, 200, hitPartALL, false},
		{"Tactilite T2 Glacier", 105992, 135, 200, hitPartALL, false},
		{"Kar98k TSR Glacier", 105991, 135, 200, hitPartALL, false},
		{"L115A1", 105005, 135, 200, hitPartALL, false},
		{"M1887 Bot Coalesced", 106005, 88, 200, hitPartALL, true},
		{"M1887 Glacier Single Pellet", 106991, 34, 200, hitPartALL, false},
		{"Zombie Slayer Single Pellet", 106042, 34, 200, hitPartALL, false},
		{"OA-93 Cobra", 118065, 25, 200, hitPartALL, false},
		{"P90MC", 104010, 34, 200, hitPartALL, false},
		{"P90 Ext Basketball", 104227, 34, 200, hitPartALL, false},
		{"Colt45", 202022, 34, 200, hitPartALL, false},
	}

	for _, tc := range cases {
		st, ok := c.statsOf(tc.weaponID)
		if !ok {
			t.Fatalf("%s (%d): missing ItemStat", tc.name, tc.weaponID)
		}
		hb := hitDataInfo{hitIndex: uint32(tc.bodyDmg)<<21 | hitTypeWebFinalDamage<<17 | tc.part<<11 | objTypeUserObject}
		if _, ok := c.validateHitDataOpts(tc.bodyDmg, hb, st, tc.weaponID, 0, tc.single); !ok {
			t.Fatalf("%s (%d): body hit damage=%d rejected against %+v", tc.name, tc.weaponID, tc.bodyDmg, st)
		}
		hh := hitDataInfo{hitIndex: uint32(tc.headDmg)<<21 | hitTypeWebFinalDamage<<17 | (hitPartHEAD|32)<<11 | objTypeUserObject}
		if _, ok := c.validateHitDataOpts(tc.headDmg, hh, st, tc.weaponID, 0, tc.single); !ok {
			t.Fatalf("%s (%d): head hit damage=%d rejected against %+v", tc.name, tc.weaponID, tc.headDmg, st)
		}
	}
}

func TestPost2017OwnedWeaponsFallbackAntiCheat(t *testing.T) {
	d := loadTestData(t)
	c := &Core{data: d}

	post2017 := []struct {
		name string
		id   int
		dmg  int
	}{
		{"Kar98k TSR G.", 105563, 135},
		{"AUG A3 WhiteRabbit", 103459, 40},
		{"Bone Knife Nusantara", 315024, 90},
		{"WP Smoke", 527001, 20},
	}
	for _, tc := range post2017 {
		st, ok := c.statsOf(tc.id)
		if !ok {
			t.Fatalf("%s (%d): expected fallback ItemStat", tc.name, tc.id)
		}
		hb := hitDataInfo{hitIndex: uint32(tc.dmg)<<21 | hitTypeWebFinalDamage<<17 | hitPartALL<<11 | objTypeUserObject}
		if _, ok := c.validateHitDataOpts(tc.dmg, hb, st, tc.id, 0, false); !ok {
			t.Fatalf("%s (%d): valid body damage %d rejected against fallback %+v", tc.name, tc.id, tc.dmg, st)
		}
	}

	// Absurd cheated damage on AR still gets rejected
	stAR, _ := c.statsOf(103459)
	cheatHit := hitDataInfo{hitIndex: uint32(999)<<21 | hitTypeWebFinalDamage<<17 | hitPartALL<<11 | objTypeUserObject}
	if _, ok := c.validateHitDataOpts(999, cheatHit, stAR, 103459, 0, false); ok {
		t.Fatalf("expected torso damage 999 with AR fallback to be rejected")
	}
}
