import assert from "node:assert/strict";
import { WeaponDb } from "../data.ts";
import {
  AUG_A3_NEON_ID,
  CHEYTAC_M200_NEON_ID,
  KARAMBIT_NEON_ID,
  NEON_ALL_IDS,
  NEON_SHOP_IDS,
  NEON_WEAPONS,
  P90_NEON_ID,
  isNeonWeaponId,
  isNeonWeaponName,
  neonIconAlias,
  neonModelAlias,
  neonStatAlias,
} from "../neonSeries.ts";
import { neonKillTag } from "../../game/pbHud/neonFx.ts";
import { canonicalIconId, weaponIconFilter } from "../../lobby/screens/icons.ts";
import { isItemShown } from "../../lobby/state/weaponSupport.ts";
import { setWeaponFx, weaponFxInfo } from "../sights.ts";

// 1. Verify all 4 Neon Series weapons exist in WeaponDb with expected specs
const db = new WeaponDb();
assert.deepEqual(NEON_SHOP_IDS, [P90_NEON_ID, AUG_A3_NEON_ID, CHEYTAC_M200_NEON_ID, KARAMBIT_NEON_ID]);
assert.equal(NEON_ALL_IDS.size, 4);

const expectedAmmo: Record<number, [number, number]> = {
  [P90_NEON_ID]: [60, 300],
  [AUG_A3_NEON_ID]: [45, 225],
  [CHEYTAC_M200_NEON_ID]: [8, 45],
  [KARAMBIT_NEON_ID]: [0, 0],
};

for (const w of NEON_WEAPONS) {
  const def = db.def(w.id);
  assert.ok(def, `WeaponDb.def(${w.id}) must exist`);
  assert.equal(def.family, w.family);
  assert.deepEqual([def.loadedBullet, def.totalBullet], expectedAmmo[w.id], `ammo mismatch for ${w.id}`);
  assert.equal(isNeonWeaponId(w.id), true);
  assert.equal(isNeonWeaponName(w.name), true);
  assert.equal(isNeonWeaponName(w.hudName), true);
  assert.ok(neonModelAlias(w.id), `model alias missing for ${w.id}`);
  assert.ok(neonIconAlias(w.id), `icon alias missing for ${w.id}`);
  assert.ok(neonStatAlias(w.id), `stat alias missing for ${w.id}`);
  assert.equal(isItemShown(w.id), true, `Neon weapon ${w.id} must be shown in lobby/inventory`);
  assert.equal(canonicalIconId(w.id), w.id, `Neon weapon ${w.id} canonical icon should stay dedicated`);
  assert.ok(weaponIconFilter(w.id).includes("drop-shadow"), `Neon icon glow filter expected for ${w.id}`);
  assert.ok(!weaponIconFilter(w.id).includes("hue-rotate"), `No hue-rotate expected on Neon weapon ${w.id}`);
}

// 2. Verify dedicated FX sight/scope inheritance (AUG A3 dot sight, Cheytac scope & P90 laser)
setWeaponFx({
  weapons: {
    "103063": {
      fire: "Fir_Ar_F2000",
      ext: "DotSight",
      zoomType: 3,
      fovZoom: 30,
      fovScope: 38,
      scopeTex: "scope_dotsight_sg550.i3i",
      scopePng: "scope/scope_dotsight_sg550.png",
    },
    "104078": {
      fire: "Fir_Smg_MP5K",
      ext: "DotSight",
      zoomType: 3,
      fovZoom: 30,
      fovScope: 38,
      scopeTex: "Scope_P90.i3i",
      scopePng: "scope/scope_p90.png",
      laserDummy: true,
    },
    "105030": {
      fire: "Fir_Sn_Cheytac_M200",
      ext: "Scope",
      zoomType: 3,
      fovZoom: 20,
      fovScope: 15,
      fovScope2: 8,
      maxScopeLevel: 2,
      scopeTex: "Scope_Sniper.i3i",
      scopePng: "scope/scope_sniper.png",
    },
  },
  globals: { tex: {} },
  subScope: [
    { idx: 6, dot: null, offDotLaser: true, scopeSound: false },
    { idx: 7, dot: null, offDotLaser: true, scopeSound: false },
  ],
  effects: {},
  fxList: {},
}, "assets/weapons/weaponfx");
assert.equal(weaponFxInfo(AUG_A3_NEON_ID)?.ext, "DotSight", "AUG A3 Neon should inherit AUG A3 DotSight");
assert.ok(weaponFxInfo(CHEYTAC_M200_NEON_ID)?.scopePng, "Cheytac M200 Neon should inherit sniper scope overlay");
assert.ok(weaponFxInfo(P90_NEON_ID)?.laserDummy, "P90 Neon should retain laser sight dummy");

// 3. Verify Neon Kill Message / Kill Feed helpers
const hsTag = neonKillTag(true, 1);
assert.ok(hsTag && hsTag.label === "HeadShot!" && hsTag.tone === "headshot");
assert.deepEqual(neonKillTag(false, 2), { label: "Double Kill!", tone: "double" });
assert.deepEqual(neonKillTag(false, 3), { label: "Triple Kill!", tone: "triple" });
const chainTag = neonKillTag(false, 4);
assert.ok(chainTag && chainTag.label === "Ultra Kill!" && chainTag.tone === "ultra");

console.log(`neon.smoke.node.ts: all ${NEON_WEAPONS.length} Neon Series weapons + HUD FX checks passed.`);
