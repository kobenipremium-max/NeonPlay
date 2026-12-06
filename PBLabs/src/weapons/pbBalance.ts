import type { PbWeaponBlock, WeaponStat } from "./types.ts";

function patchPb<T extends WeaponStat>(
  w: T,
  patch: {
    damage?: number;
    fireDelay?: number;
    range?: number;
    helmetPenetrate?: number;
    dpdRate?: number;
    deviationCap?: number;
  },
): T {
  const dmg = patch.damage ?? w.pb?.damage ?? w.damage;
  const delay = patch.fireDelay ?? w.pb?.fireDelay ?? w.fireDelay;
  const rng = patch.range ?? w.pb?.range ?? w.range;
  const hpen = patch.helmetPenetrate ?? w.pb?.helmetPenetrate ?? w.helmetPenetrate;
  const pb: PbWeaponBlock | undefined = w.pb
    ? {
        ...w.pb,
        ...(patch.damage !== undefined ? { damage: dmg } : {}),
        ...(patch.fireDelay !== undefined ? { fireDelay: delay } : {}),
        ...(patch.range !== undefined ? { range: rng } : {}),
        ...(patch.helmetPenetrate !== undefined ? { helmetPenetrate: hpen } : {}),
        ...(patch.dpdRate !== undefined ? { dpdRate: patch.dpdRate } : {}),
        ...(patch.deviationCap !== undefined && (w.pb.deviation ?? 0) > patch.deviationCap
          ? { deviation: patch.deviationCap }
          : {}),
      }
    : undefined;
  return {
    ...w,
    ...(patch.damage !== undefined ? { damage: dmg } : {}),
    ...(patch.fireDelay !== undefined
      ? { fireDelay: delay, rpm: delay > 0 ? Math.round(60 / delay) : w.rpm }
      : {}),
    ...(patch.range !== undefined ? { range: rng } : {}),
    ...(patch.helmetPenetrate !== undefined ? { helmetPenetrate: hpen } : {}),
    ...(pb ? { pb } : {}),
  };
}

/**
 * Normalizes Point Blank weapon stats across all variants (XML + Weapon.pef + Glacier Series)
 * so battle TTK, falloff, and Shop/Inventory gauges match authentic Point Blank gameplay.
 * Must stay synchronized with pb-go/internal/match/core/data.go applyAuthenticPbMatchBalance().
 */
export function applyAuthenticPbBalance<T extends WeaponStat>(w: T): T {
  const n = w.name ?? "";
  const fam = w.family;
  const delay = w.pb?.fireDelay ?? w.fireDelay;
  const baseDmg = w.pb?.damage ?? w.damage;
  const rng = w.pb?.range ?? w.range;
  const hpen = w.pb?.helmetPenetrate ?? w.helmetPenetrate;
  const dpd = w.pb?.dpdRate ?? 0.25;
  const pellets = w.pb?.fireBulletCount ?? 1;

  // 1. Assault Rifles (AR)
  if (fam === "AR") {
    // Fix Pindad SS3 Silence outlier (was 51 @ 0.08s = broken 2-tap) -> authentic 34 @ 0.088s
    if (/Pindad\s*SS3/i.test(n) || w.id === 103913 || (w.id >= 103951 && w.id <= 103953)) {
      return patchPb(w, { damage: 34, fireDelay: 0.088, range: Math.max(rng, 115), dpdRate: 0.22, helmetPenetrate: 85 });
    }
    if (/^AUG\s*A3/i.test(n)) {
      const topTier = /Glacier|Neon|Inferno|PBNC|PBIC|ESports|BR-Camo|Gold|Alien|Sakura/i.test(n);
      return patchPb(w, {
        damage: topTier ? 30 : 29,
        range: Math.max(rng, 110),
        dpdRate: 0.25,
        helmetPenetrate: Math.max(hpen, 85),
      });
    }
    if (/^SC-?2010/i.test(n)) {
      return patchPb(w, { damage: Math.max(baseDmg, 31), range: Math.max(rng, 115), dpdRate: 0.24, helmetPenetrate: Math.max(hpen, 85) });
    }
    if (/^(AK-?47|AK\s*SOPMOD)/i.test(n)) {
      return patchPb(w, { damage: Math.max(baseDmg, 35), range: Math.max(rng, 140), dpdRate: 0.22, helmetPenetrate: Math.max(hpen, 85) });
    }
    if (/^(M4A1|Pindad\s*SS2|F2000|G36C|SG\s*550|TAR-21)/i.test(n)) {
      return patchPb(w, { damage: Math.max(baseDmg, 28), range: Math.max(rng, 105), dpdRate: Math.min(dpd, 0.26) });
    }
    if (/^FAMAS/i.test(n)) {
      return patchPb(w, { damage: Math.max(baseDmg, 26), range: Math.max(rng, 100), dpdRate: Math.min(dpd, 0.28) });
    }
    return w;
  }

  // 2. Submachine Guns (Single & Dual SMG)
  if (fam === "SMG") {
    // DualSMG fires BOTH guns simultaneously (WeaponSystem.ts shoots 2 bullets per cycle)
    if (w.classType === 18) {
      if (/Kriss/i.test(n)) {
        return patchPb(w, { damage: 19, range: Math.max(rng, 58), dpdRate: 0.55, helmetPenetrate: Math.max(hpen, 80) });
      }
      if (/OA-?93|T77/i.test(n)) {
        return patchPb(w, { damage: 20, range: Math.max(rng, 58), dpdRate: 0.55, helmetPenetrate: Math.max(hpen, 80) });
      }
      return patchPb(w, { damage: Math.max(18, Math.min(baseDmg, 22)), dpdRate: Math.min(dpd, 0.58) });
    }
    // Single SMGs (including P90, T77 Single, OA-93 Single, Kriss Single, MP7, K-1, UMP45)
    if (/^P90/i.test(n)) {
      const prem = /Silence|Glacier|Neon|GSL|PBNC|PBIC|Gold/i.test(n);
      return patchPb(w, { damage: prem ? 26 : 25, range: Math.max(rng, 75), dpdRate: 0.35, helmetPenetrate: Math.max(hpen, 85) });
    }
    if (/Kriss|OA-?93|T77/i.test(n)) {
      return patchPb(w, { damage: Math.max(baseDmg, 25), range: Math.max(rng, 68), dpdRate: 0.38, helmetPenetrate: Math.max(hpen, 82) });
    }
    if (/MP7|K-1|UMP45|PP19|Spectre|AKS74U/i.test(n)) {
      return patchPb(w, { damage: Math.max(baseDmg, 24), range: Math.max(rng, 65), dpdRate: Math.min(dpd, 0.42) });
    }
    return patchPb(w, { damage: Math.max(baseDmg, 22), range: Math.max(rng, 60), dpdRate: Math.min(dpd, 0.45) });
  }

  // 3. Sniper Rifles (SR) — bolt-action 1-shot chest kill on 100-120 HP; leave semi-auto DMRs & Barrett M82A1 untouched
  if (fam === "SR") {
    if (baseDmg >= 180) return w; // Barrett M82A1
    if (delay >= 0.25 && baseDmg >= 75) {
      if (/Cheytac|Tactilite|Kar98k|Hecate|AS-?50|M200|DSR/i.test(n) || baseDmg >= 92) {
        return patchPb(w, { damage: 102, range: Math.max(rng, 200), dpdRate: 0.06, helmetPenetrate: 100 });
      }
      // L115A1, Rangemaster, SSG-69, Dragunov etc.: reliable 1-shot chest on 100/110 HP
      return patchPb(w, { damage: 94, range: Math.max(rng, 200), dpdRate: 0.08, helmetPenetrate: 100 });
    }
    return w;
  }

  // 4. Shotguns (SG) — crisp CQC lethality without sniper-range cheese
  if (fam === "SG") {
    if (/M1887/i.test(n) && pellets >= 6) {
      const dmg = w.id === 106991 || /Glacier|GRS|Gold|SE|PBNC|PBIC/i.test(n) ? 26 : 25;
      return patchPb(w, { damage: dmg, range: Math.min(Math.max(rng, 50), 60), dpdRate: 0.72, deviationCap: 5.5 });
    }
    if (/Zombie\s*Slayer/i.test(n) && pellets >= 10) {
      return patchPb(w, { damage: 21, range: Math.min(Math.max(rng, 52), 62), dpdRate: 0.72, deviationCap: 6.0 });
    }
    if (pellets >= 6) {
      return patchPb(w, { damage: Math.max(baseDmg, 22), range: Math.min(Math.max(rng, 50), 65), dpdRate: Math.min(dpd, 0.75) });
    }
    return w;
  }

  // 5. Handguns (HG)
  if (fam === "HG") {
    if (/Taurus\s*454/i.test(n)) {
      return patchPb(w, { damage: 54, fireDelay: Math.max(delay, 0.28), range: Math.max(rng, 55), dpdRate: 0.45 });
    }
    if (/Eagle|Python|454/i.test(n)) {
      const dualHg = /Dual/i.test(n) || w.classType === 17;
      return patchPb(w, { damage: dualHg ? 38 : 44, range: Math.max(rng, 55), dpdRate: 0.45 });
    }
    if (/Colt45|Glock|P99|MK\.?23|C\.?\s*Python|USP/i.test(n)) {
      return patchPb(w, { damage: Math.max(baseDmg, 26), range: Math.max(rng, 50), dpdRate: Math.min(dpd, 0.52) });
    }
    return w;
  }

  return w;
}
