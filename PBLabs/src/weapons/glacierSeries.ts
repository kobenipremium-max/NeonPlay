import type { Family } from "./types.ts";

export interface GlacierWeaponDef {
  /** Unique server/client ItemID */
  id: number;
  /** Shop & Inventory display name */
  name: string;
  /** In-game HUD & killfeed name */
  hudName: string;
  /** Indonesian description for Shop & Inventory */
  desc: string;
  /** Category label for VIP Shop */
  category: string;
  /** Base weapon ID in weapons.json to clone handling/pef stats from */
  baseStatId: number;
  /** Base weapon ID in models/index.json to clone 3D geometry/animations from */
  baseModelId: number;
  /** Base weapon ID in cross/icons/index.json for shop/inventory/killfeed icon */
  iconAliasId: number;
  family: Family;
  classType: number;
  className: string;
  slot: number;
  slotName: string;
  loadedBullet: number;
  totalBullet: number;
  damage: number;
  fireDelay: number;
  dualId?: number;
  dualOf?: number;
  hiddenFromShop?: boolean;
  vipDays: number;
  vipCash: number;
}

export const GLACIER_T77_SINGLE_ID = 104744;
export const GLACIER_T77_DUAL_ID = 118974;

export const GLACIER_WEAPONS: readonly GlacierWeaponDef[] = [
  {
    id: 105991,
    name: "Kar98k TSR Glacier",
    hudName: "Kar98k TSR Glacier",
    desc: "Edisi Spesial Xmas Glacier! Sniper bolt-action klasik berbalut kristal es bercahaya dengan efek switch swirl biru & Kill Message Glacier.",
    category: "❄️ Xmas Glacier · Sniper",
    baseStatId: 105030,
    baseModelId: 105991,
    iconAliasId: 105991,
    family: "SR",
    classType: 5,
    className: "Sniper",
    slot: 1,
    slotName: "primary",
    loadedBullet: 5,
    totalBullet: 30,
    damage: 102,
    fireDelay: 0.35,
    vipDays: 7,
    vipCash: 6500,
  },
  {
    id: 103913,
    name: "Pindad SS3 Silence Glacier",
    hudName: "Pindad SS3 Glacier",
    desc: "Edisi Spesial Xmas Glacier! Senapan serbu Pindad SS3 berperedam dengan bodi kristal es bercahaya, damage tinggi, & efek switch salju.",
    category: "❄️ Xmas Glacier · AR",
    baseStatId: 103951,
    baseModelId: 103951,
    iconAliasId: 103951,
    family: "AR",
    classType: 3,
    className: "Assault",
    slot: 1,
    slotName: "primary",
    loadedBullet: 25,
    totalBullet: 125,
    damage: 34,
    fireDelay: 0.088,
    vipDays: 7,
    vipCash: 6500,
  },
  {
    id: GLACIER_T77_SINGLE_ID,
    name: "T77 Glacier (Dual Mode)",
    hudName: "T77 Glacier",
    desc: "Edisi Spesial Xmas Glacier! SMG Dual Wield cepat (kiri-kanan langsung aktif; tekan B / Extension untuk Mode Single) + efek switch es.",
    category: "❄️ Xmas Glacier · SMG Dual",
    baseStatId: 118001,
    baseModelId: 104744,
    iconAliasId: 104744,
    family: "SMG",
    classType: 18,
    className: "DualSMG",
    slot: 1,
    slotName: "primary",
    loadedBullet: 70,
    totalBullet: 140,
    damage: 20,
    fireDelay: 0.064,
    dualId: GLACIER_T77_DUAL_ID,
    vipDays: 7,
    vipCash: 6800,
  },
  {
    id: GLACIER_T77_DUAL_ID,
    name: "T77 Glacier Single",
    hudName: "T77 Glacier Single",
    desc: "Mode Single dari T77 Glacier — menembak satu SMG es dengan kontrol recoil ekstra stabil.",
    category: "❄️ Xmas Glacier · SMG Dual",
    baseStatId: 104013,
    baseModelId: 104744,
    iconAliasId: 104744,
    family: "SMG",
    classType: 4,
    className: "SMG",
    slot: 1,
    slotName: "primary",
    loadedBullet: 35,
    totalBullet: 210,
    damage: 25,
    fireDelay: 0.064,
    dualOf: GLACIER_T77_SINGLE_ID,
    hiddenFromShop: true,
    vipDays: 7,
    vipCash: 6800,
  },
  {
    id: 103914,
    name: "AUG A3 Glacier",
    hudName: "AUG A3 Glacier",
    desc: "Edisi Spesial Xmas Glacier! AUG A3 motif keping salju bercahaya dengan kontrol recoil stabil dan akurasi tinggi.",
    category: "❄️ Xmas Glacier · AR",
    baseStatId: 103063,
    baseModelId: 103036,
    iconAliasId: 103063,
    family: "AR",
    classType: 3,
    className: "Assault",
    slot: 1,
    slotName: "primary",
    loadedBullet: 45,
    totalBullet: 225,
    damage: 30,
    fireDelay: 0.07,
    vipDays: 7,
    vipCash: 6000,
  },
  {
    id: 104120,
    name: "P90 Silence Glacier",
    hudName: "P90 Silence Glacier",
    desc: "Edisi Spesial Xmas Glacier! SMG berperedam dengan magasin 75 peluru, kristal es menyala, & efek tembakan senyap stabil.",
    category: "❄️ Xmas Glacier · SMG",
    baseStatId: 104182,
    baseModelId: 104182,
    iconAliasId: 104182,
    family: "SMG",
    classType: 4,
    className: "SMG",
    slot: 1,
    slotName: "primary",
    loadedBullet: 50,
    totalBullet: 250,
    damage: 26,
    fireDelay: 0.066,
    vipDays: 7,
    vipCash: 6000,
  },
  {
    id: 105992,
    name: "Tactilite T2 Glacier",
    hudName: "Tactilite T2 Glacier",
    desc: "Edisi Spesial Xmas Glacier! Sniper modern Tactilite T2 berbalut lapisan es bercahaya dengan quick-scope presisi.",
    category: "❄️ Xmas Glacier · Sniper",
    baseStatId: 105536,
    baseModelId: 105536,
    iconAliasId: 105536,
    family: "SR",
    classType: 5,
    className: "Sniper",
    slot: 1,
    slotName: "primary",
    loadedBullet: 5,
    totalBullet: 30,
    damage: 102,
    fireDelay: 0.33,
    vipDays: 7,
    vipCash: 6500,
  },
  {
    id: 301991,
    name: "Butterfly Knife Glacier",
    hudName: "Butterfly Glacier",
    desc: "Edisi Spesial Xmas Glacier! Pisau lipat ikonik dengan bilah kristal es menyala biru & efek tebasan salju.",
    category: "❄️ Xmas Glacier · Melee",
    baseStatId: 301122,
    baseModelId: 301122,
    iconAliasId: 301122,
    family: "KNIFE",
    classType: 1,
    className: "Knife",
    slot: 3,
    slotName: "melee",
    loadedBullet: 0,
    totalBullet: 0,
    damage: 86,
    fireDelay: 0.48,
    vipDays: 7,
    vipCash: 5000,
  },
  {
    id: 106991,
    name: "M1887 Glacier",
    hudName: "M1887 Glacier",
    desc: "Edisi Spesial Xmas Glacier! Shotgun lever-action klasik berlapis kristal es biru bercahaya dengan burst jarak dekat mematikan.",
    category: "❄️ Xmas Glacier · Shotgun",
    baseStatId: 106005,
    baseModelId: 106005,
    iconAliasId: 106005,
    family: "SG",
    classType: 6,
    className: "Shotgun",
    slot: 1,
    slotName: "primary",
    loadedBullet: 8,
    totalBullet: 32,
    damage: 26,
    fireDelay: 1.05,
    vipDays: 7,
    vipCash: 5800,
  },
];

const BY_ID = new Map<number, GlacierWeaponDef>(GLACIER_WEAPONS.map((w) => [w.id, w]));

export const GLACIER_SHOP_IDS: readonly number[] = GLACIER_WEAPONS.filter((w) => !w.hiddenFromShop).map((w) => w.id);
export const GLACIER_ALL_IDS = new Set<number>(GLACIER_WEAPONS.map((w) => w.id));

export function getGlacierWeapon(id: number | null | undefined): GlacierWeaponDef | undefined {
  return id != null ? BY_ID.get(id) : undefined;
}

export function isGlacierWeaponId(id: number | null | undefined): boolean {
  return id != null && BY_ID.has(id);
}

export function isGlacierWeaponName(name: string | null | undefined): boolean {
  return !!name && /\bglacier\b/i.test(name);
}

export function glacierModelAlias(id: number): number {
  return BY_ID.get(id)?.baseModelId ?? id;
}

export function glacierIconAlias(id: number): number {
  return BY_ID.get(id)?.iconAliasId ?? id;
}

export function glacierStatAlias(key: string | number): string | number {
  if (typeof key === "number") return BY_ID.get(key)?.baseStatId ?? key;
  if (/^\d+$/.test(key)) return BY_ID.get(Number(key))?.baseStatId ?? key;
  const lo = key.trim().toLowerCase();
  const hit = GLACIER_WEAPONS.find((w) => w.hudName.toLowerCase() === lo || w.name.toLowerCase() === lo);
  return hit ? hit.baseStatId : key;
}
