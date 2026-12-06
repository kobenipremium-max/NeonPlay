package core

import "testing"

func TestInjectNeonSeriesMatchStats(t *testing.T) {
	d := &MatchData{}
	injectNeonSeriesMatchStats(d)
	applyAuthenticPbMatchBalance(d)

	c := &Core{data: d}
	want := map[int]struct {
		damage    float64
		damageMax float64
		hits      int
	}{
		103699: {damage: 30, damageMax: 34, hits: 1},
		105995: {damage: 102, damageMax: 115, hits: 1},
		301995: {damage: 88, damageMax: 100, hits: 2},
	}

	for id, exp := range want {
		st, ok := c.statsOf(id)
		if !ok {
			t.Fatalf("missing ItemStat for neon weapon %d", id)
		}
		if st.Damage != exp.damage || st.DamageMax != exp.damageMax || st.Hits != exp.hits {
			t.Fatalf("neon weapon %d stats altered: got %+v, want damage=%v damageMax=%v hits=%d", id, st, exp.damage, exp.damageMax, exp.hits)
		}
	}
}

func TestNeonSeriesPassAntiCheat(t *testing.T) {
	d := loadTestData(t)
	c := &Core{data: d}

	cases := []struct {
		name     string
		weaponID int
		bodyDmg  int
		headDmg  int
	}{
		{"P90 Neon", 104078, 34, 200},
		{"AUG A3 Neon", 103699, 40, 200},
		{"Cheytac M200 Neon", 105995, 135, 200},
		{"Karambit Neon", 301995, 100, 200},
	}

	for _, tc := range cases {
		st, ok := c.statsOf(tc.weaponID)
		if !ok {
			t.Fatalf("%s (%d): missing ItemStat", tc.name, tc.weaponID)
		}
		hb := hitDataInfo{hitIndex: uint32(tc.bodyDmg)<<21 | hitTypeWebFinalDamage<<17 | hitPartALL<<11 | objTypeUserObject}
		if _, ok := c.validateHitDataOpts(tc.bodyDmg, hb, st, tc.weaponID, 0, false); !ok {
			t.Fatalf("%s (%d): body hit damage=%d rejected against %+v", tc.name, tc.weaponID, tc.bodyDmg, st)
		}
		hh := hitDataInfo{hitIndex: uint32(tc.headDmg)<<21 | hitTypeWebFinalDamage<<17 | (hitPartHEAD|32)<<11 | objTypeUserObject}
		if _, ok := c.validateHitDataOpts(tc.headDmg, hh, st, tc.weaponID, 0, false); !ok {
			t.Fatalf("%s (%d): head hit damage=%d rejected against %+v", tc.name, tc.weaponID, tc.headDmg, st)
		}
	}
}
