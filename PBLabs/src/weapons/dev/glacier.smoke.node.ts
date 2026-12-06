import assert from "node:assert/strict";
import { WeaponDb, applyPremiumAmmoBoost } from "../data.ts";
import type { WeaponStat } from "../types.ts";
import {
  GLACIER_SHOP_IDS,
  GLACIER_T77_DUAL_ID,
  GLACIER_T77_SINGLE_ID,
  GLACIER_WEAPONS,
  glacierIconAlias,
  glacierModelAlias,
} from "../glacierSeries.ts";
import { dualFire } from "../worldModel.ts";
import { GLACIER_XMAS_KILL_THEME, glacierKillTag } from "../../game/pbHud/glacierFx.ts";
import { canonicalIconId, paintRect, weaponIconFilter } from "../../lobby/screens/icons.ts";
import { isItemShown } from "../../lobby/state/weaponSupport.ts";
import { assetResolver, cssUrls } from "../../assetMap.ts";
import { setWeaponFx, sightInfo, weaponFxInfo } from "../sights.ts";

// 1. Verify all 8 shop Glacier weapons + T77 Dual partner synthesize valid WeaponDefs with +50% ammo boost
const db = new WeaponDb();
assert.equal(GLACIER_SHOP_IDS.length, 8, "expected 8 shop-facing Glacier weapons");
const expectedGlacierAmmo: Record<number, [number, number]> = {
  105991: [8, 45],
  103913: [38, 188],
  [GLACIER_T77_SINGLE_ID]: [60, 210],
  [GLACIER_T77_DUAL_ID]: [53, 315],
  103914: [60, 338],
  104120: [60, 375],
  105992: [8, 45],
  301991: [0, 0],
  106991: [12, 48],
};
for (const w of GLACIER_WEAPONS) {
  const def = db.def(w.id);
  assert.ok(def, `WeaponDb.def(${w.id}) must exist`);
  assert.equal(def.name, w.hudName);
  assert.equal(def.family, w.family);
  assert.equal(def.damage, w.damage);
  assert.deepEqual([def.loadedBullet, def.totalBullet], expectedGlacierAmmo[w.id], `ammo mismatch for ${w.id}`);
  assert.ok(glacierModelAlias(w.id) > 0);
  assert.ok(glacierIconAlias(w.id) > 0);
}

// 2. Verify T77 Glacier Dual (default) <-> Single linkage & dualFire
const t77DefaultDual = db.def(GLACIER_T77_SINGLE_ID)!;
const t77SingleAlt = db.def(GLACIER_T77_DUAL_ID)!;
assert.equal(t77DefaultDual.pb?.dualId, GLACIER_T77_DUAL_ID);
assert.equal(t77SingleAlt.pb?.dualOf, GLACIER_T77_SINGLE_ID);
assert.equal(t77DefaultDual.loadedBullet, 60);
assert.equal(t77DefaultDual.totalBullet, 210);
assert.equal(t77SingleAlt.loadedBullet, 53);
assert.equal(t77SingleAlt.totalBullet, 315);
assert.equal(dualFire(t77DefaultDual), "both");
assert.equal(dualFire(t77SingleAlt), null);

// 2b. Verify +50% ammo boost helper on representative expensive firearms & non-boosted starter gun
const mkSample = (id: number, name: string, family: WeaponStat["family"], loadedBullet: number, totalBullet: number): WeaponStat => ({
  id, name, slot: 1, slotName: "primary", classType: 3, className: "Assault", family,
  loadedBullet, totalBullet, damage: 30, fireDelay: 0.09, rpm: 667, helmetPenetrate: 85, range: 120, sfx: "test",
  pb: { src: "", loadBullet: loadedBullet, maxBullet: totalBullet },
});
const scBoosted = applyPremiumAmmoBoost(mkSample(103791, "SC-2010 PBNC2022", "AR", 30, 150));
assert.equal(scBoosted.loadedBullet, 45);
assert.equal(scBoosted.totalBullet, 225);
assert.equal(scBoosted.pb?.loadBullet, 45);
assert.equal(scBoosted.pb?.maxBullet, 225);

const p90Boosted = applyPremiumAmmoBoost(mkSample(104078, "P90 Neon", "SMG", 50, 200));
assert.equal(p90Boosted.loadedBullet, 60);
assert.equal(p90Boosted.pb?.loadBullet, 60);
assert.equal(p90Boosted.totalBullet, 300);

const tactBoosted = applyPremiumAmmoBoost(mkSample(105536, "Tactilite T2 PBNC2022", "SR", 5, 30));
assert.equal(tactBoosted.loadedBullet, 8);
assert.equal(tactBoosted.totalBullet, 45);

const m1887Boosted = applyPremiumAmmoBoost(mkSample(106271, "M1887 PBIC2024 Neon", "SG", 8, 32));
assert.equal(m1887Boosted.loadedBullet, 12);
assert.equal(m1887Boosted.totalBullet, 48);

const karDef = db.def(105991)!;
assert.equal(karDef.params.reloadPerShell, true);
assert.equal(karDef.params.loadBulletTime, 1.1);

const starterAk = db.def(103015)!;
assert.equal(starterAk.loadedBullet, 30);
assert.equal(starterAk.totalBullet, 150);

// 3. Verify Glacier Kill Feed badge mapping & Glacier-exclusive toggle
assert.equal(GLACIER_XMAS_KILL_THEME, false, "Glacier kill banners must trigger only on Glacier weapon kills");
assert.deepEqual(glacierKillTag(true, 1), { label: "HeadShot!", tone: "headshot" });
assert.deepEqual(glacierKillTag(false, 2), { label: "Double Kill!", tone: "double" });
assert.deepEqual(glacierKillTag(false, 3), { label: "Triple Kill!", tone: "triple" });
assert.deepEqual(glacierKillTag(false, 4), { label: "Ultra Kill!", tone: "ultra" });
assert.deepEqual(glacierKillTag(true, undefined), { label: "HeadShot!", tone: "headshot" });

// 4. Verify Wraith (item_cha_27) & Hwarang (item_cha_42) missing-atlas fallback in paintRect
const makeFakeEl = () => {
  const classes = new Set<string>();
  return {
    style: {} as Record<string, string>,
    dataset: {} as Record<string, string>,
    title: "",
    parentElement: { classList: { remove() {} } },
    classList: {
      add(c: string) { classes.add(c); },
      remove(...cs: string[]) { for (const c of cs) classes.delete(c); },
    },
  } as unknown as HTMLElement;
};

const wraithEl = makeFakeEl();
paintRect(wraithEl, {
  sheet: "cross/icons/item_cha_27.png",
  atlas: "item_cha_27",
  x: 136,
  y: 159,
  w: 134,
  h: 78,
  status: "original",
  family: "chara",
}, 134, 78);
assert.equal(wraithEl.style.backgroundSize, "512px 512px");
assert.equal(wraithEl.style.backgroundPosition, "-136px -159px");

const hwarangEl = makeFakeEl();
paintRect(hwarangEl, {
  sheet: "cross/icons/item_cha_42.png",
  atlas: "item_cha_42",
  x: 136,
  y: 317,
  w: 134,
  h: 78,
  status: "original",
  family: "chara",
}, 134, 78);
assert.equal(hwarangEl.style.backgroundSize, "512px 512px");
assert.equal(hwarangEl.style.backgroundPosition, "-136px -317px");

// 5. Verify cssUrls preserves single quotes inside HTML style="..." attributes (title/rank/badge atlas sprites)
const resolve = assetResolver("https://assets.example.com", { v: 1, dirs: {} }, "https://example.com/");
const titleHtml = `<span class="neon-title-sprite" style="width:32px;background-image:url('/assets/ui/cross/atlas/interface_name_icon.png');background-size:300px"></span>`;
const rewrittenHtml = cssUrls(titleHtml, resolve);
assert.equal(
  rewrittenHtml,
  `<span class="neon-title-sprite" style="width:32px;background-image:url('https://assets.example.com/assets/ui/cross/atlas/interface_name_icon.png');background-size:300px"></span>`,
);
assert.equal((rewrittenHtml.match(/"/g) ?? []).length, (titleHtml.match(/"/g) ?? []).length);

// 6. Verify weaponIconFilter applies uniformly for Glacier & P90 Neon and stays empty for basic guns
assert.ok(weaponIconFilter(103913).includes("hue-rotate"));
assert.ok(weaponIconFilter(104078).includes("drop-shadow"));
assert.ok(!weaponIconFilter(104078).includes("hue-rotate"));
assert.equal(weaponIconFilter(103015), "");

// 7. Verify sightInfo resolves Glacier & unlisted V3.123 AUG/P90 skins via weaponfx aliases
setWeaponFx({
  weapons: {
    "103050": { fire: "Fir_Ar_M4A1", ext: "DotSight", zoomType: 2, fovZoom: 40 },
    "103063": {
      fire: "Fir_Ar_F2000",
      ext: "DotSight",
      zoomType: 3,
      fovZoom: 30,
      fovScope: 38,
      fovScope2: 0,
      maxScopeLevel: 1,
      scopeTex: "scope_dotsight_sg550.i3i",
      scopePng: "scope/scope_dotsight_sg550.png",
      subScope: 6,
      laser: "WeaponDotLaser",
      laserDummy: true,
    },
    "103153": { fire: "Fir_Ar_F2000", ext: "DotSight", zoomType: 2, fovZoom: 40 },
    "104011": { fire: "Fir_Smg_MP5K", ext: "DotSight", zoomType: 2, fovZoom: 40 },
    "104013": { fire: "Fir_Smg_MP5K" },
    "104054": { fire: "Fir_Smg_MP5K" },
    "104182": {
      fire: "Fir_Smg_MP5K_Silence",
      ext: "DotSight",
      zoomType: 3,
      fovZoom: 30,
      fovScope: 38,
      fovScope2: 0,
      maxScopeLevel: 1,
      scopeTex: "Scope_P90.i3i",
      scopePng: "scope/scope_p90.png",
      subScope: 7,
      noScopeDot: true,
      laserDummy: true,
    },
    "105030": { fire: "Fir_Sr_L115A1", ext: "Scope", zoomType: 3, fovScope: 35, fovScope2: 14, maxScopeLevel: 2, scopePng: "scope/scope.png" },
    "106005": { fire: "Fir_Sg_M1887" },
    "106042": { fire: "Fir_Sg_M1887" },
    "118001": { fire: "Fir_Smg_MP5K" },
    "202071": { fire: "Fir_Hg_DesertEagle" },
    "103004": { fire: "Fir_Ar_M4A1" },
  },
  globals: { tex: {} },
  subScope: [
    { idx: 6, dot: null, offDotLaser: true, scopeSound: false },
    { idx: 7, dot: null, offDotLaser: true, scopeSound: false },
  ],
  effects: {},
  fxList: {},
}, "/assets/weapons/fx");
const augGlacierSight = sightInfo(103914);
assert.equal(augGlacierSight?.mode, "scope");
assert.equal(augGlacierSight?.hud, "scope/scope_dotsight_sg550.png");
const p90GlacierSight = sightInfo(104120);
assert.equal(p90GlacierSight?.mode, "scope");
assert.equal(p90GlacierSight?.hud, "scope/scope_p90.png");
const augCyberpunkSight = sightInfo(103623);
assert.equal(augCyberpunkSight?.mode, "scope");
assert.equal(augCyberpunkSight?.hud, "scope/scope_dotsight_sg550.png");

// 8. Verify weaponFxInfo, visibility & legacy VIP icon aliases for ported/custom weapons
for (const fxId of [
  105991, 103913, 104744, 118974, 103914, 104120, 105992, 106991,
  104078, 103544, 103791, 103811, 106271, 106256, 106293, 106332, 202115, 202175, 104054, 104055,
]) {
  assert.ok(weaponFxInfo(fxId), `weaponFxInfo(${fxId}) must resolve muzzle/FX data`);
}
assert.equal(canonicalIconId(104055), 104054);
assert.equal(canonicalIconId(301040), 315005);
assert.equal(isItemShown(103051), true, "FAMAS G2 Scope must stay visible in Shop/Inventory");
assert.equal(isItemShown(104054), true, "Kriss Vector SV canonical ID must stay visible");
assert.equal(isItemShown(315005), true, "BoneKnife GRS DualKnife ID must stay visible");

console.log("ok  glacier.smoke.node.ts (all 9 Glacier weapons, FX aliases, legacy VIP aliases, Wraith/Hwarang, weaponIconFilter)");
