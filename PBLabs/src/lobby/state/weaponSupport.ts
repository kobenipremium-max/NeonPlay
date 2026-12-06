// Which weapons the web client exposes: only those COMPLETE in the PBCross export (public/assets/weapons/complete-cross.json,
// pb-extract-tools audit-weapons-cross.mjs: Cross pef block + textured Cross model + own 1PV/3PV AI + weapon clips + sounds + icon).
// Display filter only: incomplete weapons are hidden from the shop, the inventory and ?play=all; the DB, the server and
// the player's loadout are untouched. Re-enable a weapon by exporting what it lacks and re-running the audit.
//
// Show-all switch (2026-11-19): default = assets only (the gate above decides what the shop and the inventory list).
// localStorage.setItem("pb.showAll", "1") + reload lists EVERYTHING, complete in Cross or not (name = system_shop /
// items.pt-BR, "#<id>" when no source has it, icon = the neutral class card, no 3D preview); "0" or removing the key
// restores the assets-only default. Buying/equipping is unchanged either way (the server never saw this filter).
import { tabOf } from "./itemInfo.ts";
import { isCharaComplete, isItemComplete } from "./charaSupport.ts";
import { bustAssetJson } from "../../jsonOnce.ts";
import { GLACIER_SHOP_IDS } from "../../weapons/glacierSeries.ts";
import { NEON_SHOP_IDS } from "../../weapons/neonSeries.ts";

let complete: Set<number> | null = null;
let loading: Promise<void> | null = null;

const SHOW_ALL_KEY = "pb.showAll";

/** true = the Cross completeness gate is off (shop + inventory list everything). Default off = assets only. */
function readShowAll(): boolean {
  if (typeof localStorage === "undefined") return false;
  try { return localStorage.getItem(SHOW_ALL_KEY) === "1"; } catch { return false; }
}
let showAll = readShowAll();
let supportVer = 0;

/** Turns the gate on (false = assets only) or off (true = show everything). */
export function setShowAll(v: boolean): void { showAll = v; supportVer++; }
export const isShowAll = (): boolean => showAll;
export const weaponSupportVersion = (): number => supportVer;

/** Tests/Node: the parsed complete-cross.json (null = no filter). */
export function setWeaponSupport(json: { complete: number[] } | null): void {
  complete = json ? new Set(json.complete) : null;
  supportVer++;
}

/** Browser: fetch once; a failed fetch leaves the filter off (every weapon shown) rather than hiding them all. */
export function loadWeaponSupport(base = "/assets/weapons"): Promise<void> {
  return (loading ??= fetch(bustAssetJson(`${base}/complete-cross.json`))
    .then((r) => (r.ok ? r.json() : null))
    .then((j: { complete?: number[] } | null) => { if (Array.isArray(j?.complete)) setWeaponSupport({ complete: j.complete }); })
    .catch(() => {}));
}

export const ALWAYS_SHOWN_WEAPONS = new Set<number>([
  ...NEON_SHOP_IDS,
  ...GLACIER_SHOP_IDS,
  // Exclusive Modern Skins
  106271, // M1887 PBIC2024 Neon
  103623, // AUG A3 Cyberpunk Deluxe
  103543, // AUG A3 EvosGalaxy
  103544, // SC-2010 EvosGalaxy
  103787, // AUG A3 Element of Fire
  103274, // AUG A3 Demonic
  103336, // AUG A3 Samurai
  202115, // Glock 18 Samurai
  202175, // Glock 18 Shark
  301453, // FangBlade Mecha
  // PBNC 2022-2026 & PBIC 2023 Pack
  103809, // AUG A3 PBIC2023
  103811, // FAMAS G2 Commando PBIC2023
  103791, // SC-2010 PBNC2022
  106256, // M1887 PBIC2023
  105536, // Tactilite T2 PBNC2022
  105548, // Tactilite T2 PBIC2023
  106293, // Zombie Slayer PBNC2025 XV
  106332, // Zombie Slayer PBNC2026 XVI
  301397, // FangBlade PBIC2023
  301450, // FangBlade PBNC2025 XV
  301498, // FangBlade PBNC2026 XVI
  // Pindad SS3 Series
  103859, // Pindad SS3
  103951, // Pindad SS3 Silence
  // Core & VIP Showcase
  103051, // FAMAS G2 Scope
  103088, // SCAR-H LB Sniper
  103099, // AK-47 SOPMOD GRS
  104079, // Kriss S.V PBTN
  104080, // Kriss S.V PBTN (alt)
  104054, // Kriss Vector SV (Dual Mode + complete icon)
  104055, // Kriss Vector SV (legacy alias)
  105052, // Cheytac GRS
  105123, // Tactilite T2 (Pro Loadout)
  106026, // M1887 GRS
  110005, // MK46 SteadyAim
  202025, // HK45 Dual
  202038, // HK45 Dual Halloween
  202071, // Glock18 Gold
  315005, // BoneKnife GRS (DualKnife + complete icon)
  301040, // BoneKnife GRS (legacy alias)
  301022, // Compound Bow Blue Arrow
  103063, // AUG A3 E-Sport
  103130, // AUG A3 Gold Bloody
  104005, // Kriss S.V Cupid
  104134, // OA-93
  104011, // P90 Ext.
  105030, // Cheytac M200
  105120, // Cheytac M200 PBIC 2015
  105005, // L115A1
  301017, // Fang Blade
  301004, // Amok Kukri
  // Showcase Complete Characters
  601002, // Viper Red
  602009, // Hide
  601528, // Wraith (Red)
  602526, // Wraith (Blue)
  601854, // Hwarang (Red)
  602853, // Hwarang (Blue)
]);

/**
 * Weapons in system_shop/complete-cross whose 3D model is NOT genuinely ported yet (byte-identical basic diffuse
 * texture or pointing to a basic/different weapon's model). Hidden from Shop & non-owned inventory until ported.
 */
export const UNPORTED_FALLBACK_WEAPONS = new Set<number>([
  // Fake/duplicate-texture skins (GLB texture SHA-256 matches basic/base model)
  103187, 103234, 103235,
  106050, 106006, 106009, 106016, 106024,
  106008, 106014,
  202056,
  301078,
  103145,
  103029, 103031, 103034,
  105009, 105042,
  104183, 118051,
  110002,
  104014, 104041, 104067,
  104022, 104037,
  213002, 213004,
  104020, 104042, 104074,
  105010, 105040,
  105077,
  // Unported skin aliases sharing a basic/different weapon model
  103860, 103952, 103953,
  103237,
  104221, 118067,
  106057,
  202069,
  110009,
  407025,
]);

/**
 * false = a weapon, chara/part or Item-tab good that is not complete in 2017 (hidden). Everything before the lists load,
 * and `keep` items (equipped or a server stock/basic, model.ts inventoryItems) are always shown.
 */
export function isItemShown(itemId: number, keep = false): boolean {
  if (keep || showAll) return true;
  if (UNPORTED_FALLBACK_WEAPONS.has(itemId)) return false;
  if (ALWAYS_SHOWN_WEAPONS.has(itemId)) return true;
  const tab = tabOf(itemId);
  if (tab === "weapon") return !complete || complete.has(itemId);
  if (tab === "chara") return isCharaComplete(itemId);
  return isItemComplete(itemId);
}
