import { itemName } from "../lobby/state/itemNames.ts";
import type { Family, PbWeaponBlock, WeaponStat } from "./types.ts";

export interface WeaponArchetypeMeta {
  slot: number;
  slotName: string;
  classType: number;
  className: string;
  family: Family;
  defaultBaseId: number;
}

/** Strips shop/inventory duration suffixes such as "(720 hours)" or "(10 Qty)". */
export function cleanItemDisplayName(raw: string): string {
  return raw.replace(/\s*\([^)]*(?:hours?|days?|day|hari|jam|qty|pcs|ea|permanent|perm)\)\s*$/i, "").trim();
}

/** Derives slot, className, family, and default base ID from a PB Weapon ItemID (100000..599999). */
export function classifyWeaponItemId(id: number): WeaponArchetypeMeta | null {
  const slotPrefix = Math.trunc(id / 100000);
  if (slotPrefix < 1 || slotPrefix > 5) return null;
  const cls = Math.trunc(id / 1000) % 100;
  if (slotPrefix === 1) {
    switch (cls) {
      case 3:
        return { slot: 1, slotName: "primary", classType: 3, className: "Assault", family: "AR", defaultBaseId: 103004 };
      case 4:
        return { slot: 1, slotName: "primary", classType: 4, className: "SMG", family: "SMG", defaultBaseId: 104006 };
      case 18:
        return { slot: 1, slotName: "primary", classType: 18, className: "DualSMG", family: "SMG", defaultBaseId: 118001 };
      case 5:
        return { slot: 1, slotName: "primary", classType: 5, className: "Sniper", family: "SR", defaultBaseId: 105003 };
      case 6:
        return { slot: 1, slotName: "primary", classType: 6, className: "Shotgun", family: "SG", defaultBaseId: 106001 };
      case 10:
        return { slot: 1, slotName: "primary", classType: 10, className: "MG", family: "MG", defaultBaseId: 110001 };
      case 16:
        return { slot: 1, slotName: "primary", classType: 16, className: "RocketLauncher", family: "AR", defaultBaseId: 103004 };
      default:
        return { slot: 1, slotName: "primary", classType: cls || 3, className: "Assault", family: "AR", defaultBaseId: 103004 };
    }
  }
  if (slotPrefix === 2) {
    if (cls === 14) {
      return { slot: 2, slotName: "secondary", classType: 14, className: "DualHandGun", family: "HG", defaultBaseId: 214001 };
    }
    return { slot: 2, slotName: "secondary", classType: 2, className: "HandGun", family: "HG", defaultBaseId: 202001 };
  }
  if (slotPrefix === 3) {
    if (cls === 15) {
      return { slot: 3, slotName: "melee", classType: 15, className: "DualKnife", family: "KNIFE", defaultBaseId: 315005 };
    }
    if (cls === 23) {
      return { slot: 3, slotName: "melee", classType: 23, className: "Knuckle", family: "KNIFE", defaultBaseId: 323001 };
    }
    return { slot: 3, slotName: "melee", classType: 1, className: "Knife", family: "KNIFE", defaultBaseId: 301001 };
  }
  if (slotPrefix === 4) {
    return { slot: 4, slotName: "explosive", classType: 7, className: "ThrowingGrenade", family: "GRENADE", defaultBaseId: 407001 };
  }
  return {
    slot: 5,
    slotName: "special",
    classType: cls || 8,
    className: "ThrowingSpecial",
    family: "GRENADE",
    defaultBaseId: cls === 28 ? 528001 : 508001,
  };
}

/**
 * Picks the closest authentic PB archetype Weapon ID for stats, scope, laser, and 3D model fallback
 * based on weapon class digits + item display name (supports post-2017 skins & Event/Box rewards).
 */
export function resolveArchetypeBaseId(id: number, nameHint?: string, mode: "stat" | "fx" = "stat"): number {
  const meta = classifyWeaponItemId(id);
  if (!meta) return id;
  const rawName = nameHint || itemName(id).name;
  const n = cleanItemDisplayName(rawName).toLowerCase();
  const cls = Math.trunc(id / 1000) % 100;

  if (cls === 5) {
    if (/kar\s*98|kar98/i.test(n)) return mode === "fx" ? 105030 : 105991;
    if (/tactilite|taclite/i.test(n)) return mode === "fx" ? 105030 : 105123;
    if (/chey\s*tac|m200|pgm|hecate|as-?50|bora/i.test(n)) return 105030;
    if (/l115/i.test(n)) return 105005;
    if (/barrett|m82/i.test(n)) return 105082;
    if (/dragunov|psg|vsk|walther/i.test(n)) return 105004;
    return meta.defaultBaseId;
  }
  if (cls === 3) {
    if (/sc-?2010/i.test(n)) return 103153;
    if (/pindad|ss2|ss3/i.test(n)) return mode === "fx" ? 103153 : 103859;
    if (/famas/i.test(n)) return 103050;
    if (/aug/i.test(n)) return 103063;
    if (/m4a1|sr-?16|m4-sr/i.test(n)) return 103003;
    if (/ak-?47|ak\s*sopmod|sopmod/i.test(n)) return 103015;
    if (/scar/i.test(n)) return 103088;
    if (/g36/i.test(n)) return 103013;
    if (/sg-?550|sg\s*550/i.test(n)) return 103001;
    if (/f2000/i.test(n)) return 103005;
    if (/groza/i.test(n)) return 103150;
    return meta.defaultBaseId;
  }
  if (cls === 4 || cls === 18) {
    if (/p90/i.test(n)) return 104011;
    if (/t77/i.test(n)) return 104744;
    if (/oa-?93/i.test(n)) return 104134;
    if (/kriss/i.test(n)) return cls === 18 ? 118001 : 104013;
    if (/mp7/i.test(n)) return 104006;
    if (/mp5/i.test(n)) return 104002;
    if (/ump/i.test(n)) return 104007;
    if (/spectre/i.test(n)) return 104009;
    return meta.defaultBaseId;
  }
  if (cls === 6) {
    if (/zombie/i.test(n)) return mode === "fx" ? 106005 : 106293;
    if (/m1887/i.test(n)) return 106005;
    if (/spas/i.test(n)) return 106002;
    if (/870mcs/i.test(n)) return 106001;
    if (/kel-?tec|ksg/i.test(n)) return 106042;
    return meta.defaultBaseId;
  }
  if (cls === 2 || cls === 14) {
    if (/glock/i.test(n)) return 202071;
    if (/hk45|dual/i.test(n)) return 202025;
    if (/deagle|desert|python|raging|r\.b|taurus/i.test(n)) return 202003;
    return meta.defaultBaseId;
  }
  if (meta.slot === 3) {
    if (/bone/i.test(n) || cls === 15) return 315005;
    if (/fang|karambit/i.test(n)) return 301017;
    if (/kukri|amok/i.test(n)) return 301004;
    if (/butterfly/i.test(n)) return 301991;
    if (/machete|combat/i.test(n)) return 301009;
    return meta.defaultBaseId;
  }
  if (meta.slot === 5) {
    if (/med/i.test(n) || cls === 28) return 528001;
    if (/flash/i.test(n)) return 508002;
    return 508001;
  }
  return meta.defaultBaseId;
}

/** Synthesizes a playable WeaponStat for any owned weapon ID missing from legacy weapons.json. */
export function synthesizeFallbackWeaponStat(
  id: number,
  lookup: (baseId: number) => WeaponStat | undefined,
): WeaponStat | undefined {
  const meta = classifyWeaponItemId(id);
  if (!meta) return undefined;
  const info = itemName(id);
  const cleaned = info.source !== "none" ? cleanItemDisplayName(info.name) : "";
  const baseId = resolveArchetypeBaseId(id, cleaned, "stat");
  const base = lookup(baseId) ?? lookup(meta.defaultBaseId);
  if (!base) return undefined;

  let pb: PbWeaponBlock | undefined;
  if (base.pb) {
    const { dualId: _d1, dualOf: _d2, ...rest } = base.pb;
    pb = rest;
  }

  return {
    ...base,
    id,
    name: cleaned || `${base.name} #${id}`,
    slot: meta.slot,
    slotName: meta.slotName,
    classType: meta.classType,
    className: meta.className,
    family: meta.family,
    ...(pb ? { pb } : {}),
  };
}
