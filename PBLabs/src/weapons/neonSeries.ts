import type { Family } from "./types.ts";

export interface NeonWeaponDef {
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
  /** Base weapon ID in models/index.json for geometry/animations */
  baseModelId: number;
  /** Dedicated model id in weapons/models/index.json */
  modelId: string;
  /** Base weapon ID in cross/icons/index.json fallback */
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
  vipDays: number;
  vipCash: number;
  /** Optional dual-weapon pairing (compatible with GlacierWeaponDef union) */
  dualId?: number;
  dualOf?: number;
  /** True when the weapon already exists in weapons.json (P90 Neon 104078) */
  inWeaponsJson?: boolean;
}

export const P90_NEON_ID = 104078;
export const AUG_A3_NEON_ID = 103699;
export const CHEYTAC_M200_NEON_ID = 105995;
export const KARAMBIT_NEON_ID = 301995;

export const NEON_WEAPONS: readonly NeonWeaponDef[] = [
  {
    id: P90_NEON_ID,
    name: "P90 Neon (Limited)",
    hudName: "P90 Neon",
    desc: "Edisi Terbatas PB Neon! SMG 50+ peluru dengan bodi obsidian carbon & sirkuit Cyber Cyan-Magenta bercahaya, Kill Message Neon, & efek switch cyber.",
    category: "⚡ Neon Series · SMG",
    baseStatId: 104011,
    baseModelId: 104078,
    modelId: "p90_neon",
    iconAliasId: 104078,
    family: "SMG",
    classType: 4,
    className: "SMG",
    slot: 1,
    slotName: "primary",
    loadedBullet: 50,
    totalBullet: 200,
    damage: 22,
    fireDelay: 0.066,
    vipDays: 7,
    vipCash: 6000,
    inWeaponsJson: true,
  },
  {
    id: AUG_A3_NEON_ID,
    name: "AUG A3 Neon (Limited)",
    hudName: "AUG A3 Neon",
    desc: "Edisi Terbatas Neon Series! Rifle bullpup AUG A3 berbalut serat karbon obsidian & garis sirkuit Cyan-Magenta menyala, tracer neon, & Kill Message Neon.",
    category: "⚡ Neon Series · AR",
    baseStatId: 103063,
    baseModelId: 103036,
    modelId: "aug_a3_neon",
    iconAliasId: 103063,
    family: "AR",
    classType: 3,
    className: "Assault",
    slot: 1,
    slotName: "primary",
    loadedBullet: 30,
    totalBullet: 150,
    damage: 30,
    fireDelay: 0.07,
    vipDays: 7,
    vipCash: 6000,
  },
  {
    id: CHEYTAC_M200_NEON_ID,
    name: "Cheytac M200 Neon (Limited)",
    hudName: "Cheytac M200 Neon",
    desc: "Edisi Terbatas Neon Series! Sniper bolt-action Cheytac M200 bertenaga plasma Cyan-Magenta dengan peluru energi menyala, efek switch orbital, & Kill Message Neon.",
    category: "⚡ Neon Series · Sniper",
    baseStatId: 105030,
    baseModelId: 105030,
    modelId: "cheytac_m200_neon",
    iconAliasId: 105030,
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
    id: KARAMBIT_NEON_ID,
    name: "Karambit Neon (Limited)",
    hudName: "Karambit Neon",
    desc: "Edisi Terbatas Neon Series! Pisau lengkung Karambit berbilah plasma Cyan-Magenta & gagang karbon serat menyala lengkap dengan efek slash switch cyber.",
    category: "⚡ Neon Series · Melee",
    baseStatId: 301147,
    baseModelId: 301147,
    modelId: "karambit_neon",
    iconAliasId: 301147,
    family: "KNIFE",
    classType: 1,
    className: "Knife",
    slot: 3,
    slotName: "melee",
    loadedBullet: 0,
    totalBullet: 0,
    damage: 88,
    fireDelay: 0.45,
    vipDays: 7,
    vipCash: 5000,
  },
];

const BY_ID = new Map<number, NeonWeaponDef>(NEON_WEAPONS.map((w) => [w.id, w]));

export const NEON_SHOP_IDS: readonly number[] = NEON_WEAPONS.map((w) => w.id);
export const NEON_ALL_IDS = new Set<number>(NEON_WEAPONS.map((w) => w.id));

export function getNeonWeapon(id: number | null | undefined): NeonWeaponDef | undefined {
  return id != null ? BY_ID.get(id) : undefined;
}

export function isNeonWeaponId(id: number | null | undefined): boolean {
  return id != null && BY_ID.has(id);
}

export function isNeonWeaponName(name: string | null | undefined): boolean {
  if (!name) return false;
  return /\b(p90|aug\s*a3|cheytac(\s*m200)?|karambit)\s*neon\b/i.test(name);
}

export function neonModelAlias(id: number): number {
  return BY_ID.get(id)?.baseModelId ?? id;
}

export function neonIconAlias(id: number): number {
  return BY_ID.get(id)?.iconAliasId ?? id;
}

export function neonStatAlias(key: string | number): string | number {
  if (typeof key === "number") return BY_ID.get(key)?.baseStatId ?? key;
  if (/^\d+$/.test(key)) return BY_ID.get(Number(key))?.baseStatId ?? key;
  const lo = key.trim().toLowerCase();
  const hit = NEON_WEAPONS.find((w) => w.hudName.toLowerCase() === lo || w.name.toLowerCase() === lo);
  return hit ? hit.baseStatId : key;
}
