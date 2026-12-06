// Item names. Protocol 1039 carries no names, so names come from data:
//   1. a provider set with setItemNameProvider()  <- hook to swap/override the source
//   2. the client's PT-BR names: public/assets/ui/strings/items.pt-BR.json (PBCross .pef + String.i3Pack Brazil
//      table, tools ui-export/ui-strings.mjs; weapons and sets). Only `name` is used.
//   2b. names set by the 2017 item audit (public/assets/ui/complete-items-2017.json `names`, charaSupport.ts): coupon
//      days ("EXP Up 110% 7 dias" from system_shop_effects) and the 2017 client's own part names (String.i3Pack) for
//      items whose server name is a raw key (A_H_Skull)
//   3. server snapshot data/itemNames.json (system_shop.item_name, system_shop_effects.coupon_name,
//      ItemStatistics.xml; regenerate with `node src/lobby/state/data/export-item-names.mjs`)
//   4. the Cross icon index name (public/assets/ui/cross/icons/index.json, .pef key), when loadIconIndex() ran
//   5. "#<itemId>"  (no name known: shown as is, never invented)
// Hangul names are skipped at every level.
import { AMMO_COUPONS } from "../../game/loadout.ts";
import { GLACIER_WEAPONS } from "../../weapons/glacierSeries.ts";
import { NEON_WEAPONS } from "../../weapons/neonSeries.ts";

export type NameSource = "provider" | "client-pt-BR" | "audit-2017" | "system_shop" | "system_shop_effects" | "ItemStatistics.xml" | "icon-pef" | "none";
export interface ItemName { name: string; source: NameSource }

export type ItemNameProvider = (itemId: number) => string | null | undefined;

const HANGUL = /[ᄀ-ᇿ㄰-㆏가-힯]/;

const CUSTOM_ITEM_OVERRIDES: Record<number, { name: string; desc: string }> = {
  ...Object.fromEntries(GLACIER_WEAPONS.map((w) => [w.id, { name: w.name, desc: w.desc }])),
  ...Object.fromEntries(NEON_WEAPONS.map((w) => [w.id, { name: w.name, desc: w.desc }])),
  106271: {
    name: "M1887 PBIC2024 Neon",
    desc: "Shotgun klasik edisi terbatas PBIC 2024 Neon dengan balutan motif neon menyala dan daya hancur jarak dekat mematikan.",
  },
  103623: {
    name: "AUG A3 Cyberpunk Deluxe",
    desc: "Senapan serbu AUG A3 edisi terbatas Cyberpunk Deluxe dengan aksen futuristik neon dan kendali tembakan stabil.",
  },
  103543: {
    name: "AUG A3 EvosGalaxy",
    desc: "Senapan serbu AUG A3 edisi spesial EvosGalaxy dengan corak galaksi kosmik dan akurasi presisi tinggi.",
  },
  103544: {
    name: "SC-2010 EvosGalaxy",
    desc: "Senapan serbu SC-2010 edisi spesial EvosGalaxy dengan desain kosmik premium dan daya tembus seimbang.",
  },
  103787: {
    name: "AUG A3 Element of Fire",
    desc: "Senapan serbu AUG A3 edisi spesial Element of Fire dengan motif api membara untuk pertempuran agresif.",
  },
  103274: {
    name: "AUG A3 Demonic",
    desc: "Senapan serbu AUG A3 edisi spesial Demonic dengan sentuhan merah gelap dan kontrol recoil konsisten.",
  },
  103336: {
    name: "AUG A3 Samurai",
    desc: "Senapan serbu AUG A3 edisi spesial Samurai bergaya prajurit Jepang dengan keseimbangan akurasi dan kecepatan.",
  },
  202115: {
    name: "Glock 18 Samurai",
    desc: "Pistol semi-otomatis cepat edisi spesial Samurai, andal sebagai senjata cadangan jarak dekat.",
  },
  202175: {
    name: "Glock 18 Shark",
    desc: "Pistol cepat edisi spesial Shark dengan motif hiu agresif untuk duel jarak dekat.",
  },
  301453: {
    name: "FangBlade Mecha",
    desc: "Senjata jarak dekat FangBlade edisi spesial Mecha bergaya robotik dengan ayunan cepat dan jangkauan tajam.",
  },
  103809: {
    name: "AUG A3 PBIC2023",
    desc: "Senapan serbu AUG A3 edisi turnamen internasional PBIC 2023 dengan desain kompetitif elegan.",
  },
  103811: {
    name: "FAMAS G2 Commando PBIC2023",
    desc: "Senapan serbu FAMAS G2 Commando edisi turnamen PBIC 2023 dengan fire rate tinggi untuk rush cepat.",
  },
  103791: {
    name: "SC-2010 PBNC2022",
    desc: "Senapan serbu SC-2010 edisi turnamen nasional PBNC 2022 dengan stabilitas tembakan kelas turnamen.",
  },
  106256: {
    name: "M1887 PBIC2023",
    desc: "Shotgun lever-action M1887 edisi turnamen PBIC 2023 dengan damage jarak dekat tinggi.",
  },
  105536: {
    name: "Tactilite T2 PBNC2022",
    desc: "Senapan sniper Tactilite T2 edisi turnamen PBNC 2022 dengan presisi tembakan jarak jauh tinggi.",
  },
  105548: {
    name: "Tactilite T2 PBIC2023",
    desc: "Senapan sniper Tactilite T2 edisi turnamen internasional PBIC 2023 dengan desain eksklusif dan akurasi tajam.",
  },
  106293: {
    name: "Zombie Slayer PBNC2025 XV",
    desc: "Shotgun Zombie Slayer edisi terbatas PBNC 2025 XV dengan desain turnamen generasi baru dan hentakan kuat.",
  },
  106332: {
    name: "Zombie Slayer PBNC2026 XVI",
    desc: "Shotgun Zombie Slayer edisi terbatas PBNC 2026 XVI terbaru dengan tampilan turnamen ikonik dan daya rusak besar.",
  },
  301397: {
    name: "FangBlade PBIC2023",
    desc: "Senjata jarak dekat FangBlade edisi turnamen PBIC 2023 dengan bilah tajam dan gerakan lincah.",
  },
  301450: {
    name: "FangBlade PBNC2025 XV",
    desc: "Senjata jarak dekat FangBlade edisi terbatas PBNC 2025 XV dengan corak turnamen eksklusif.",
  },
  301498: {
    name: "FangBlade PBNC2026 XVI",
    desc: "Senjata jarak dekat FangBlade edisi terbatas PBNC 2026 XVI terbaru dengan kilau bilah turnamen.",
  },
  103951: {
    name: "Pindad SS3 Silence",
    desc: "Senapan serbu Pindad SS3 buatan Indonesia dilengkapi peredam suara (silencer), akurasi tinggi, dan damage besar.",
  },
  103952: {
    name: "Pindad SS3 Silence Silver",
    desc: "Pindad SS3 Silence edisi Silver dengan kapasitas peluru lebih besar (26/130) dan peredam suara senyap.",
  },
  103953: {
    name: "Pindad SS3 Silence Gold",
    desc: "Pindad SS3 Silence edisi Gold eksklusif dengan kapasitas 30/150 peluru, damage besar, dan peredam suara senyap.",
  },
  103860: {
    name: "Pindad SS3 Silver",
    desc: "Senapan serbu Pindad SS3 edisi Silver dengan kapasitas 26/130 peluru dan daya rusak tinggi.",
  },
};

let provider: ItemNameProvider | null = null;
let client: Record<string, string> = {};
let clientDescs: Record<string, string> = {};
/** items.pt-BR.json `key` (the .pef path, e.g. "Weapon\\Gun\\K-2"): ties an item to its STBL_IDX_WD_* description */
let clientKeys: Record<string, string> = {};
let table: Record<string, [string, string]> = {};
let iconNames: Record<string, string> = {};
let auditNames: Record<string, string> = {};
const nameCache = new Map<number, ItemName>();
let namesVer = 0;
function clearNameCache(): void {
  nameCache.clear();
  namesVer++;
}
export function itemNamesVersion(): number { return namesVer; }

/**
 * Server itemId -> the id items.pt-BR.json uses. That file follows the 2017 pack numbering, which differs from the
 * server's for throwables (server 407004 K-413 = pack 407008, while pack 407004 is the C-5; weapons/throwables.ts
 * pack2017Id): looked up as is, the K-413 family showed C-5 / C-5 PBWC names. 0 = no client entry for that item.
 */
let clientId: (itemId: number) => number = (id) => id;
export function setClientIdMap(fn: ((itemId: number) => number) | null): void { clientId = fn ?? ((id) => id); clearNameCache(); }

/** Hook: replaces (or with null, removes) the first name source. */
export function setItemNameProvider(p: ItemNameProvider | null): void { provider = p; clearNameCache(); }

/** Server snapshot (tests/Node pass the parsed JSON; the browser uses loadItemNames()). */
export function setItemNameTable(json: { names: Record<string, [string, string]> }): void { table = json.names ?? {}; clearNameCache(); }

/** items.pt-BR.json: `{ "<itemId>": { name, desc, key } }`. */
export function setClientItemNames(json: Record<string, { name?: string; desc?: string; key?: string }>): void {
  client = {};
  clientDescs = {};
  clientKeys = {};
  for (const [id, v] of Object.entries(json)) {
    if (v && typeof v.name === "string" && v.name.trim()) client[id] = v.name.trim();
    if (v && typeof v.desc === "string" && v.desc.trim() && !HANGUL.test(v.desc)) {
      clientDescs[id] = v.desc.replace(/\{\/?col[^}]*\}/g, "").trim();
    }
    if (v && typeof v.key === "string") clientKeys[id] = v.key;
  }
  clearNameCache();
}

/** complete-items-2017.json `names` (charaSupport.ts). */
export function setAuditItemNames(names: Record<string, string>): void { auditNames = names; clearNameCache(); }

/** Names from icon index (`icons[id].name`). */
export function setIconNames(names: Record<string, string>): void { iconNames = names; clearNameCache(); }

let loading: Promise<void> | null = null;
/** Browser: client names (fetch) + server snapshot (lazy chunk, ~400 KB) when a meta screen opens. */
export function loadItemNames(uiBase = "/assets/ui"): Promise<void> {
  return (loading ??= Promise.all([
    fetch(`${uiBase}/strings/items.pt-BR.json`).then((r) => (r.ok ? r.json() : {})).then(setClientItemNames).catch(() => {}),
    import("./data/itemNames.json").then((m) => setItemNameTable(((m as { default?: unknown }).default ?? m) as { names: Record<string, [string, string]> })),
    import("../../weapons/throwables.ts").then((t) => setClientIdMap((id) => (t.isServerThrowable(id) ? t.pack2017Id(id) : id))),
  ]).then(() => {}).catch((e) => { loading = null; console.warn("[lobby] item names not loaded", e); }));
}

const ok = (s: string | null | undefined): s is string => !!s && !HANGUL.test(s);

const ID_TERMS: [RegExp, string][] = [
  [/^A_E_Beret_/i, "Baret "],
  [/^NameCard_/i, "Kartu Nama "],
  [/^O_[FUB]_/i, ""],
  [/_Ori\b/gi, " (Asli)"],
  [/_PER\b/gi, " (Permanen)"],
  [/_EV\b/gi, " Event"],
  [/_Dual\b/gi, " Dual"],
  [/\(Period\)/gi, "(Durasi)"],
  [/\bQuick Change Weapon\b/gi, "Ganti Senjata Cepat"],
  [/\bTroca R[aá]pida\b/gi, "Ganti Senjata Cepat"],
  [/\bQuick Reload Weapon\b/gi, "Reload Cepat"],
  [/\bQuick Reload\b/gi, "Reload Cepat"],
  [/\bRecarga R[aá]pida\b/gi, "Reload Cepat"],
  [/\bQuick Respawn\b/gi, "Respawn Cepat"],
  [/\bRedu[cç][aã]o de respawn\b/gi, "Respawn Cepat"],
  [/\bIncrease Grenade Slot\b/gi, "Tambah Slot Granat"],
  [/\bIncrease Invincible Time\b/gi, "Kebal Spawn Lebih Lama"],
  [/\bHollow Point Ammo\b/gi, "Peluru Hollow Point"],
  [/\bBala de Ferro\b/gi, "Peluru Hollow Point"],
  [/\bBullet Proof Vest\b/gi, "Rompi Anti Peluru"],
  [/\bEXP Up\b/gi, "Bonus EXP"],
  [/\bPoints? Up\b/gi, "Bonus Point"],
  [/\bAmmo Up\b/gi, "Tambah Peluru"],
  [/\bChange Nick Color\b/gi, "Ubah Warna Nickname"],
  [/\bChange Name\b/gi, "Ganti Nickname"],
  [/\bReset History\b/gi, "Reset Riwayat"],
  [/\bReset Score\b/gi, "Reset Skor"],
  [/\bReset Escape\b/gi, "Reset Kabur"],
  [/\bChange Clan Name\b/gi, "Ganti Nama Clan"],
  [/\bChange Clan Mark\b/gi, "Ganti Lambang Clan"],
  [/\bSeason Challenge Pass\b/gi, "Tiket Tantangan Musim"],
  [/\bMission Card\b/gi, "Kartu Misi"],
  [/\bTutorial\b/gi, "Latihan"],
  [/\b(?:Faca de Osso|Bone ?Knife)\b/gi, "Pisau Tulang"],
  [/\bDual Knife\b/gi, "Pisau Ganda"],
  [/\bMini ?Axe\b/gi, "Kapak Mini"],
  [/\b(?:Faca|Knife)\b/gi, "Pisau"],
  [/\bBare Fists\b/gi, "Tangan Kosong"],
  [/\b(?:Soco Ingl[eê]s|Brass Knuckles?)\b/gi, "Knuckle Kuningan"],
  [/\bBlack Knuckles?\b/gi, "Knuckle Hitam"],
  [/\bSilver Knuckles?\b/gi, "Knuckle Perak"],
  [/\bSpiked Knuckles?\b/gi, "Knuckle Berduri"],
  [/\bPumpkin Knuckles?\b/gi, "Knuckle Labu"],
  [/\bGas Mask\b/gi, "Topeng Gas"],
  [/\b(?:M[aá]scara|Mask)\b/gi, "Topeng"],
  [/\b(?:Boina|Beret)\b/gi, "Baret"],
  [/\bReinforced Headgear\b/gi, "Pelindung Kepala Kuat"],
  [/\bHeadgear\b/gi, "Pelindung Kepala"],
  [/\b(?:Capacete|Helmet)\b/gi, "Helm"],
  [/\bHat\b/gi, "Topi"],
  [/\bSunglasses\b/gi, "Kacamata Hitam"],
  [/\b(?:Colete|Vest)\b/gi, "Rompi"],
  [/\bSmoke Grenade\b/gi, "Granat Asap"],
  [/\bFlash ?Bang\b/gi, "Granat Kilat"],
  [/\b(?:Granada|Grenade)\b/gi, "Granat"],
  [/\bMedical Kit\b/gi, "Kotak P3K"],
  [/\bFlag of Indonesia\b/gi, "Bendera Indonesia"],
  [/\bFlag of\b/gi, "Bendera"],
  [/\bNameCard\b/gi, "Kartu Nama"],
  [/\bBattleBox\b/gi, "Kotak Hadiah"],
  [/(\d+)\s*(?:days?|dias?)\b/gi, "$1 Hari"],
  [/(\d+)\s*(?:hours?|horas?)\b/gi, "$1 Jam"],
];

function cleanItemLabel(raw: string): string {
  let s = raw.trim();
  for (const [re, rep] of ID_TERMS) s = s.replace(re, rep);
  return s.replace(/_/g, " ").replace(/\s{2,}/g, " ").trim();
}

/** Sources 2..4 of one id (English server snapshot first, then audit / client fallback): [name, source] or null. */
function lookup(id: number): [string, NameSource] | null {
  const key = String(id);
  const cid = String(clientId(id));
  const t = table[key];
  if (t && ok(t[0])) return [cleanItemLabel(t[0]), t[1] as NameSource];
  if (ok(auditNames[key])) return [cleanItemLabel(auditNames[key]), "audit-2017"];
  if (ok(client[cid])) return [cleanItemLabel(client[cid]), "client-pt-BR"];
  if (ok(iconNames[key])) return [cleanItemLabel(iconNames[key]), "icon-pef"];
  return null;
}

/**
 * Coupon 17 DD GGG (DD = days): ShopManager writes every system_shop_effects coupon as `17 DD GGG`, while the
 * coupon_name lives under the base id 17 00 GGG in the DB (1700027 "Quick Reload Weapon" -> 1701027 / 1703027 / ...).
 */
function couponName(itemId: number): [string, NameSource] | null {
  if (Math.floor(itemId / 100000) !== 17) return null;
  const days = Math.floor((itemId % 100000) / 1000);
  if (days < 1) return null;
  const base = lookup(itemId - days * 1000);
  return base ? [`${base[0]} ${days} Hari`, "system_shop_effects"] : null;
}

export function itemName(itemId: number): ItemName {
  const cached = nameCache.get(itemId);
  if (cached) return cached;
  const custom = CUSTOM_ITEM_OVERRIDES[itemId];
  if (custom) {
    const res: ItemName = { name: custom.name, source: "provider" };
    nameCache.set(itemId, res);
    return res;
  }
  const p = provider?.(itemId);
  if (ok(p)) {
    const res: ItemName = { name: cleanItemLabel(p), source: "provider" };
    nameCache.set(itemId, res);
    return res;
  }
  const own = lookup(itemId) ?? couponName(itemId);
  const res: ItemName = own ? { name: own[0], source: own[1] } : { name: `#${itemId}`, source: "none" };
  nameCache.set(itemId, res);
  return res;
}

function seriesSuffix(name: string): string {
  if (/PBNC\s*202[56]/i.test(name)) return " edisi turnamen terbaru PBNC.";
  if (/PBNC|PBIC|PBWC|PBT|PBTN/i.test(name)) return " edisi turnamen kompetitif.";
  if (/\bSakura\b/i.test(name)) return " edisi Sakura dengan corak kelopak bunga khas.";
  if (/\bGold\b/i.test(name)) return " edisi Gold mewah dengan sentuhan emas.";
  if (/\bGRS\b/i.test(name)) return " edisi spesial GRS dengan performa teruji.";
  if (/\bNeon\b|\bCyber/i.test(name)) return " edisi Neon modern bercahaya.";
  if (/\bSamurai\b|\bMecha\b|\bDemonic\b|\bEvosGalaxy\b/i.test(name)) return " edisi koleksi spesial.";
  return " siap tempur untuk loadout andalanmu.";
}

function defaultIndonesianDesc(itemId: number): string {
  const label = itemName(itemId).name;
  const cls = Math.floor(itemId / 100000);
  const sub = Math.floor((itemId % 100000) / 1000);
  if (cls === 1) {
    if (sub === 3) return `Senapan serbu utama ${label}${seriesSuffix(label)}`;
    if (sub === 4 || sub === 36) return `Senjata SMG berkecepatan tembak tinggi ${label}${seriesSuffix(label)}`;
    if (sub === 5) return `Senapan sniper presisi jarak jauh ${label}${seriesSuffix(label)}`;
    if (sub === 6) return `Shotgun jarak dekat berdaya rusak besar ${label}${seriesSuffix(label)}`;
    if (sub === 10) return `Senapan mesin berat berkapasitas peluru besar ${label}${seriesSuffix(label)}`;
    return `Senjata utama ${label}${seriesSuffix(label)}`;
  }
  if (cls === 2) return `Pistol cadangan ringan ${label}${seriesSuffix(label)}`;
  if (cls === 3) return `Senjata jarak dekat lincah ${label}${seriesSuffix(label)}`;
  if (cls === 4) return `Granat taktis ${label} untuk membuka atau menahan area.`;
  if (cls === 5) return `Perlengkapan spesial ${label} untuk taktik pertempuran.`;
  if (cls === 6) return `Karakter tempur ${label} dengan tampilan khas di medan laga.`;
  if (cls === 7) return `Pelindung kepala taktis ${label} untuk melengkapi gaya dan pertahanan.`;
  if (cls === 8) return `Topeng tempur ${label} untuk tampilan karakter lebih garang.`;
  if (cls === 27) return `Baret kehormatan ${label} sebagai penanda keahlian kelas senjata.`;
  if (cls === 16 || cls === 17) return `Item pendukung ${label} untuk meningkatkan efektivitas di dalam game.`;
  return `${label} — perlengkapan resmi PB Neon.`;
}

export function itemDesc(itemId: number): string {
  const custom = CUSTOM_ITEM_OVERRIDES[itemId];
  if (custom) return custom.desc;
  const ammoId = Math.floor(itemId / 100000) === 17 ? 1600000 + (itemId % 1000) : itemId;
  const ammo = AMMO_COUPONS[ammoId];
  if (ammo) {
    const percent = (value: number) => `${value > 0 ? "+" : ""}${Math.round(value * 100)}%`;
    const stats = [`Damage ${percent(ammo.damage)}`, `Akurasi ${percent(ammo.accuracy)}`];
    if (ammo.movement) stats.push(`Kecepatan gerak ${percent(ammo.movement)}`);
    return stats.join(" / ");
  }
  return defaultIndonesianDesc(itemId);
}
