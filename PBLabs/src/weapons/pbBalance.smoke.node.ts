import assert from "node:assert/strict";
import { pbHitDamage } from "../game/damage.ts";
import { GLACIER_WEAPONS } from "./glacierSeries.ts";
import { applyAuthenticPbBalance } from "./pbBalance.ts";
import type { WeaponStat } from "./types.ts";

function makeStat(partial: Partial<WeaponStat> & { id: number; name: string; family: WeaponStat["family"]; damage: number; fireDelay: number; range: number; helmetPenetrate: number; dpdRate?: number; pellets?: number; classType?: number }): WeaponStat {
  return {
    slot: 1,
    slotName: "primary",
    classType: partial.classType ?? (partial.family === "SR" ? 5 : partial.family === "SG" ? 6 : partial.family === "SMG" ? 4 : partial.family === "HG" ? 2 : 3),
    className: partial.family,
    loadedBullet: 30,
    totalBullet: 120,
    rpm: Math.round(60 / partial.fireDelay),
    sfx: "test",
    ...partial,
    pb: {
      src: "test",
      damage: partial.damage,
      fireDelay: partial.fireDelay,
      range: partial.range,
      helmetPenetrate: partial.helmetPenetrate,
      dpdRate: partial.dpdRate ?? 0.25,
      fireBulletCount: partial.pellets ?? 1,
      deviation: partial.family === "SG" ? 8.0 : 1.3,
    },
  };
}

function bodyHitAt(w: WeaponStat, distance: number, helmetPenBonus = 1): number {
  const dmg = w.pb?.damage ?? w.damage;
  const rng = w.pb?.range ?? w.range;
  const dpd = w.pb?.dpdRate ?? 0.25;
  return pbHitDamage({
    base: dmg * helmetPenBonus,
    zone: "body",
    distance,
    range: rng,
    dpdRate: dpd,
    dpdBonus: 0,
    helmet: false,
    helmetPenetrate01: (w.pb?.helmetPenetrate ?? w.helmetPenetrate) / 100,
  }).damage;
}

// 1. Pindad SS3 Silence fixed from broken 51 (2-tap) -> authentic 34 (3-tap)
const pindad = applyAuthenticPbBalance(makeStat({ id: 103951, name: "Pindad SS3 Silence", family: "AR", damage: 51, fireDelay: 0.08, range: 110, helmetPenetrate: 85, dpdRate: 0.1 }));
assert.equal(pindad.damage, 34);
assert.equal(pindad.pb?.fireDelay, 0.088);
assert.equal(bodyHitAt(pindad, 0), 41); // 34 * 1.2 = 40.8 -> 41 (3 shots = 123 >= 120 HP)

// 2. AUG A3 ESports & Inferno unified around authentic PB 29-30 damage
const augStd = applyAuthenticPbBalance(makeStat({ id: 103063, name: "AUG A3 ESports", family: "AR", damage: 26, fireDelay: 0.07, range: 100, helmetPenetrate: 85, dpdRate: 0.35 }));
assert.equal(augStd.damage, 30);
assert.equal(bodyHitAt(augStd, 0), 36); // 30 * 1.2 = 36 (3-shot 100 HP)
assert.ok(bodyHitAt(augStd, 25) >= 33); // holds 4-shot kill through mid range

// 3. Heavy Snipers guaranteed 1-shot chest on 100/110/120 HP; Light Sniper 1-shots 100/110 HP
const cheytac = applyAuthenticPbBalance(makeStat({ id: 105030, name: "Cheytac M200", family: "SR", damage: 95, fireDelay: 0.35, range: 200, helmetPenetrate: 100, dpdRate: 0.1 }));
assert.equal(cheytac.damage, 102);
assert.equal(bodyHitAt(cheytac, 30), 121); // >= 120 HP at 30m!

const l115 = applyAuthenticPbBalance(makeStat({ id: 105005, name: "L115A1", family: "SR", damage: 85, fireDelay: 0.35, range: 200, helmetPenetrate: 100, dpdRate: 0.1 }));
assert.equal(l115.damage, 94);
assert.ok(bodyHitAt(l115, 25) >= 111); // >= 110 HP at 25m

// Semi-auto DMR M4-SPR untouched
const spr = applyAuthenticPbBalance(makeStat({ id: 105018, name: "M4-SPR-LV1", family: "SR", damage: 36, fireDelay: 0.2, range: 200, helmetPenetrate: 80, dpdRate: 0.2 }));
assert.equal(spr.damage, 36);

// 4. Dual SMG vs Single SMG balanced (2 bullets vs 1 bullet)
const krissDual = applyAuthenticPbBalance(makeStat({ id: 118001, name: "KrissSuperV", family: "SMG", classType: 18, damage: 21, fireDelay: 0.063, range: 60, helmetPenetrate: 80, dpdRate: 0.45 }));
assert.equal(krissDual.damage, 19);
const p90 = applyAuthenticPbBalance(makeStat({ id: 104010, name: "P90MC", family: "SMG", classType: 4, damage: 22, fireDelay: 0.07, range: 100, helmetPenetrate: 85, dpdRate: 0.4 }));
assert.equal(p90.damage, 25);

// 5. M1887 Shotgun tightened spread & lethal CQC pellets
const m1887 = applyAuthenticPbBalance(makeStat({ id: 106005, name: "M1887", family: "SG", damage: 23, fireDelay: 1.1, range: 65, helmetPenetrate: 30, dpdRate: 0.95, pellets: 9 }));
assert.equal(m1887.damage, 25);
assert.equal(m1887.pb?.deviation, 5.5);
assert.ok(bodyHitAt(m1887, 5) * 4 >= 112); // 4/9 pellets chest at 5m kills

// 6. Glacier Series direct definitions match balanced tiers
const byGlacierId = new Map(GLACIER_WEAPONS.map((g) => [g.id, g]));
assert.equal(byGlacierId.get(105991)?.damage, 102);
assert.equal(byGlacierId.get(105992)?.damage, 102);
assert.equal(byGlacierId.get(103913)?.damage, 34);
assert.equal(byGlacierId.get(103914)?.damage, 30);
assert.equal(byGlacierId.get(104120)?.damage, 26);
assert.equal(byGlacierId.get(106991)?.damage, 26);

console.log("[pbBalance.smoke] ALL PASSED:", {
  pindad3Tap: bodyHitAt(pindad, 0) * 3,
  augBody0m: bodyHitAt(augStd, 0),
  cheytacBody30m: bodyHitAt(cheytac, 30),
  l115Body25m: bodyHitAt(l115, 25),
  m1887HalfBurst5m: bodyHitAt(m1887, 5) * 4,
});
