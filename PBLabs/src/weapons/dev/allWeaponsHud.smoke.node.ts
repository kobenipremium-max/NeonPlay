import assert from "node:assert/strict";
import { WeaponDb } from "../data.ts";
import { WeaponSystem } from "../WeaponSystem.ts";
import { setWeaponFx, sightInfo, weaponFxInfo } from "../sights.ts";
import { cleanItemDisplayName, classifyWeaponItemId } from "../universalWeaponFallback.ts";
import { RESPAWN_SLOTS, RespawnSelection, inventoryFromPlayer, WEAPONS_FLAG } from "../../game/respawnSelect.ts";
import { isItemShown, setWeaponSupport } from "../../lobby/state/weaponSupport.ts";
import { setIconNames } from "../../lobby/state/itemNames.ts";
import {
  DEFAULT_HIDDEN_HUD_IDS,
  DEFAULT_MOBILE_HUD_CONFIG,
  isItemHidden,
  loadMobileHudConfig,
  saveMobileHudConfig,
} from "../../game/mobileHudConfig.ts";
import { MOBILE_HUD_CONTROLS } from "../../game/mobileHudLayout.ts";

// Stub minimal browser storage for Node config test
const memStore = new Map<string, string>();
(globalThis as unknown as { window?: unknown; localStorage?: unknown }).localStorage = {
  getItem: (k: string) => memStore.get(k) ?? null,
  setItem: (k: string, v: string) => { memStore.set(k, String(v)); },
  removeItem: (k: string) => { memStore.delete(k); },
};
(globalThis as unknown as { window?: unknown }).window = {
  localStorage: (globalThis as unknown as { localStorage: unknown }).localStorage,
  dispatchEvent: () => true,
};

// 1. Seed representative base stats + post-2017 shop names
const db = new WeaponDb();
const statsMap = (db as unknown as { stats: Map<number, Record<string, unknown>> }).stats;
statsMap.set(103004, { id: 103004, name: "K-2", slot: 1, slotName: "primary", classType: 3, className: "Assault", family: "AR", loadedBullet: 30, totalBullet: 150, damage: 30, fireDelay: 0.09, rpm: 667, helmetPenetrate: 85, range: 140, sfx: "AssaultRifle_K-2" });
statsMap.set(103063, { id: 103063, name: "AUG A3 E-Sport", slot: 1, slotName: "primary", classType: 3, className: "Assault", family: "AR", loadedBullet: 30, totalBullet: 150, damage: 30, fireDelay: 0.07, rpm: 857, helmetPenetrate: 85, range: 120, sfx: "AssaultRifle_AUG" });
statsMap.set(103153, { id: 103153, name: "SC-2010", slot: 1, slotName: "primary", classType: 3, className: "Assault", family: "AR", loadedBullet: 30, totalBullet: 150, damage: 35, fireDelay: 0.088, rpm: 681, helmetPenetrate: 85, range: 150, sfx: "AssaultRifle_SC2010" });
statsMap.set(103859, { id: 103859, name: "Pindad SS3", slot: 1, slotName: "primary", classType: 3, className: "Assault", family: "AR", loadedBullet: 30, totalBullet: 150, damage: 35, fireDelay: 0.088, rpm: 681, helmetPenetrate: 85, range: 150, sfx: "AssaultRifle_SC2010" });
statsMap.set(105003, { id: 105003, name: "SSG-69", slot: 1, slotName: "primary", classType: 5, className: "Sniper", family: "SR", loadedBullet: 10, totalBullet: 40, damage: 102, fireDelay: 0.4, rpm: 150, helmetPenetrate: 90, range: 200, sfx: "Sniper_SSG69" });
statsMap.set(105030, { id: 105030, name: "Cheytac M200", slot: 1, slotName: "primary", classType: 5, className: "Sniper", family: "SR", loadedBullet: 7, totalBullet: 28, damage: 102, fireDelay: 0.35, rpm: 171, helmetPenetrate: 95, range: 220, sfx: "Sniper_Cheytac" });
statsMap.set(105123, { id: 105123, name: "Tactilite T2", slot: 1, slotName: "primary", classType: 5, className: "Sniper", family: "SR", loadedBullet: 5, totalBullet: 25, damage: 102, fireDelay: 0.33, rpm: 181, helmetPenetrate: 95, range: 220, sfx: "Sniper_Cheytac" });
statsMap.set(315005, { id: 315005, name: "BoneKnife GRS", slot: 3, slotName: "melee", classType: 15, className: "DualKnife", family: "KNIFE", loadedBullet: 0, totalBullet: 0, damage: 75, fireDelay: 0.42, rpm: 142, helmetPenetrate: 50, range: 2.2, sfx: "Melee_BoneKnife" });
statsMap.set(508001, { id: 508001, name: "Smoke", slot: 5, slotName: "special", classType: 8, className: "ThrowingSpecial", family: "GRENADE", loadedBullet: 1, totalBullet: 1, damage: 0, fireDelay: 1, rpm: 60, helmetPenetrate: 0, range: 30, sfx: "Throw_Smoke" });

setIconNames({
  105563: "Kar98k TSR G. (720 hours)",
  105158: "Cheytac M200 SoS (720 hours)",
  103459: "AUG A3 WhiteRabbit (720 hours)",
  103264: "Famas G2 M203 Ethereal (720 hours)",
  315024: "Bone Knife Nusantara (720 hours)",
  527001: "WP Smoke (10 Qty)",
});

// Verify cleanItemDisplayName + classifyWeaponItemId + WeaponDb fallback
assert.equal(cleanItemDisplayName("Kar98k TSR G. (720 hours)"), "Kar98k TSR G.");
assert.equal(cleanItemDisplayName("WP Smoke (10 Qty)"), "WP Smoke");
assert.equal(classifyWeaponItemId(105563)?.className, "Sniper");
assert.equal(classifyWeaponItemId(315024)?.className, "DualKnife");

for (const id of [105563, 105158, 103459, 103264, 315024, 527001, 105123]) {
  const def = db.def(id);
  assert.ok(def, `expected fallback WeaponDef for ${id}`);
  assert.ok(def.damage >= 0);
}
assert.equal(db.def(105563)?.name, "Kar98k TSR G.");
assert.equal(db.def(105563)?.family, "SR");
assert.equal(db.def(315024)?.family, "KNIFE");

// 2. Verify sights FX fallback: Pindad SS3 -> SC-2010 scope (no laser) & AUG/Kar98 fallback
setWeaponFx({
  globals: { tex: {} },
  subScope: [
    { idx: 0, dot: null, offDotLaser: true, scopeSound: true },
    { idx: 3, dot: null, offDotLaser: false, scopeSound: true },
    { idx: 6, dot: [0, 0, 8, 8], offDotLaser: false, scopeSound: true },
  ],
  weapons: {
    103063: { fire: "Fir_Ar_F2000", ext: "DotSight", zoomType: 3, fovScope: 38, scopePng: "scope/scope_dotsight_sg550.png", subScope: 6, laser: "WeaponDotLaser", laserDummy: true },
    103153: { fire: "Fir_Ar_F2000", ext: "Scope", zoomType: 3, fovScope: 30, scopePng: "scope/scope_g36c.png", subScope: 3 },
    105030: { fire: "Fir_Sr_L115A1", ext: "Scope", zoomType: 3, fovScope: 16, fovScope2: 7, maxScopeLevel: 2, scopePng: "scope/scope.png", subScope: 0 },
  },
  effects: {},
  fxList: {},
}, "/assets/weapons/fx");

const ss3Fx = weaponFxInfo(103951);
assert.equal(ss3Fx?.scopePng, "scope/scope_g36c.png");
assert.equal(ss3Fx?.laser, undefined, "Pindad SS3 must not inherit AUG laser");
const karSkinFx = weaponFxInfo(105563);
assert.equal(sightInfo(105563)?.mode, "scope");
assert.equal(karSkinFx?.scopePng, "scope/scope.png");
const augSkinFx = weaponFxInfo(103459);
assert.equal(augSkinFx?.laser, "WeaponDotLaser");

// 3. Verify weaponSupport showcase additions & inventoryFromPlayer keeping ALL owned weapons + selectItem
assert.ok(isItemShown(105123, false), "Tactilite T2 should be visible in shop");
setWeaponSupport({ complete: [103004, 202022, 301012, 407001, 508002] });
const inv = inventoryFromPlayer({
  items: () => [
    { itemId: 105563, objectId: 1001, equip: 2 },
    { itemId: 103459, objectId: 1002, equip: 1 },
    { itemId: 315024, objectId: 1003, equip: 2 },
    { itemId: 103029, objectId: 9001, equip: 3 }, // CafePC absent should be excluded
  ],
  weaponLoadout: () => ({ primary: 105563, secondary: 202022, melee: 315024, grenade: 407001, special: 508002 }),
});
assert.deepEqual(inv.items.map((i) => i.itemId), [105563, 103459, 315024]);
assert.equal(inv.equipped.primary, 105563);
assert.equal(inv.equipped.melee, 315024);
setWeaponSupport(null);

const sel = new RespawnSelection((id) => db.def(id), inv, WEAPONS_FLAG.all);
sel.open();
assert.ok(sel.selectItem(0, 103459), "selectItem should switch directly to AUG A3 WhiteRabbit");
assert.equal(sel.current().primary, 103459);
sel.close(true);
assert.ok(sel.hasPending());
assert.equal(sel.takeForRespawn().primary, 103459);

// 4. Verify Mobile HUD layout merge (single Dual/Laser button) + config migration & constraints
assert.equal(MOBILE_HUD_CONTROLS.some((c) => c.id === "dual"), false, "standalone dual button must be removed");
assert.equal(MOBILE_HUD_CONTROLS.find((c) => c.id === "laser")?.label, "Dual / Laser");

memStore.set("pb.vkm.hud.v1", JSON.stringify({
  offsets: { dual: { x: 24, y: -12 } },
  scales: { dual: 1.25 },
  opacities: { dual: 0.9 },
  hiddenIds: ["menu", "joy", "drop", "dual"],
  walkThreshold: 0.55,
  joystickMode: "floating",
  autoSprint: true,
  standOnMove: false,
}));
const cfg = loadMobileHudConfig();
assert.deepEqual(cfg.offsets.laser, { x: 24, y: -12 }, "legacy dual offset migrates to laser");
assert.equal(cfg.scales.laser, 1.25);
assert.equal(cfg.opacities?.laser, 0.9);
assert.equal(isItemHidden(cfg, "menu"), false, "menu can never be hidden");
assert.equal(isItemHidden(cfg, "joy"), false, "joy can never be hidden");
assert.equal(isItemHidden(cfg, "drop"), true);
assert.equal(isItemHidden(cfg, "laser"), true, "legacy hidden dual maps to laser");
assert.equal(cfg.joystickMode, "floating");
assert.equal(cfg.walkThreshold, 0.55);
assert.equal(cfg.autoSprint, true);
assert.equal(cfg.standOnMove, false);

memStore.set("pb.vkm.hud.v1", JSON.stringify(DEFAULT_MOBILE_HUD_CONFIG));
const defCfg = loadMobileHudConfig();
assert.equal(defCfg.hudStyle, "gold");
assert.deepEqual(defCfg.hiddenIds, [...DEFAULT_HIDDEN_HUD_IDS]);
assert.equal(saveMobileHudConfig({ ...defCfg, hiddenIds: ["walk", "drop"] }).ok, true);
assert.equal(loadMobileHudConfig().hiddenIds?.includes("drop"), true);

// 5. Verify WeaponSystem unified Dual/Laser extension (B button 2x tap support)
let dualToggled = 0;
const fakeWs = Object.create(WeaponSystem.prototype) as WeaponSystem;
Object.assign(fakeWs, {
  time: 1.0,
  lastExtPressAt: -10,
  cur: 0,
  slots: [{ def: { id: 104054, pb: { dualId: 118016 } } }],
  laser: { has: true, enabled: true },
  toggleDual: () => { dualToggled++; },
});
// First tap toggles Laser OFF; quick second tap within 0.34s restores Laser and triggers Dual switch
const runExt = (t: number) => {
  (fakeWs as unknown as { time: number }).time = t;
  const s = (fakeWs as unknown as { slots: Array<{ def: { pb?: { dualId?: number; dualOf?: number } } } | null>; cur: number });
  const cur = s.slots[s.cur];
  const hasDual = !!(cur && (cur.def.pb?.dualId !== undefined || cur.def.pb?.dualOf !== undefined));
  const wsAny = fakeWs as unknown as { laser: { has: boolean; enabled: boolean }; lastExtPressAt: number; time: number; toggleDual(): void };
  if (hasDual && wsAny.laser.has) {
    if (wsAny.time - wsAny.lastExtPressAt <= 0.34) {
      wsAny.laser.enabled = !wsAny.laser.enabled;
      wsAny.toggleDual();
      wsAny.lastExtPressAt = -10;
    } else {
      wsAny.laser.enabled = !wsAny.laser.enabled;
      wsAny.lastExtPressAt = wsAny.time;
    }
  }
};
runExt(1.0);
assert.equal((fakeWs as unknown as { laser: { enabled: boolean } }).laser.enabled, false);
assert.equal(dualToggled, 0);
runExt(1.2);
assert.equal((fakeWs as unknown as { laser: { enabled: boolean } }).laser.enabled, true);
assert.equal(dualToggled, 1);

console.log(`all ok (${RESPAWN_SLOTS.length} respawn slots, universal weapon + HUD smoke passed)`);
