import { mountServerMonitor } from "./server-monitor.js";

const RANK_NAMES = [
  "Trainee", "Senior Trainee", "Private", "Corporal", "Sergeant",
  "Staff Sgt. Grade 1", "Staff Sgt. Grade 2", "Staff Sgt. Grade 3",
  "Sgt. 1st Class G1", "Sgt. 1st Class G2", "Sgt. 1st Class G3", "Sgt. 1st Class G4",
  "Master Sgt. G1", "Master Sgt. G2", "Master Sgt. G3", "Master Sgt. G4", "Master Sgt. G5",
  "2nd Lt. Grade 1", "2nd Lt. Grade 2", "2nd Lt. Grade 3", "2nd Lt. Grade 4",
  "1st Lt. Grade 1", "1st Lt. Grade 2", "1st Lt. Grade 3", "1st Lt. Grade 4", "1st Lt. Grade 5",
  "Captain Grade 1", "Captain Grade 2", "Captain Grade 3", "Captain Grade 4", "Captain Grade 5",
  "Major Grade 1", "Major Grade 2", "Major Grade 3", "Major Grade 4", "Major Grade 5",
  "Lt. Colonel G1", "Lt. Colonel G2", "Lt. Colonel G3", "Lt. Colonel G4", "Lt. Colonel G5",
  "Colonel Grade 1", "Colonel Grade 2", "Colonel Grade 3", "Colonel Grade 4", "Colonel Grade 5",
  "Brigadier", "Major General", "Lt. General", "General", "Commander",
  "Hero", "Legend", "Game Master (53)", "Game Master (54)", "Admin (55)",
  "Rank 56", "Rank 57", "GM Special (58)", "Moderator (59)",
];

const SHOP_TAGS = {
  0: "Normal",
  1: "Baru",
  2: "Populer (Hot)",
  3: "Event",
  4: "VIP / Cafe",
  5: "Diskon / Sale",
};

const STORAGE_KEY = "pb.gm.token";
const SHOP_VIEW_KEY = "pb.gm.shopView";
const assetBase = "";
const uiUrl = (rel) => `${assetBase}/assets/ui/${String(rel || "").replace(/^\/+/, "")}`;
const assetUrl = (rel) => `${assetBase}/assets/${String(rel || "").replace(/^\/+/, "")}`;

const LEGACY_ITEM_ICON_ALIAS = {
  104055: 104054,
  301040: 315005,
};

const GLACIER_ICON_ALIAS = {
  105991: 105991,
  103913: 103951,
  104744: 104744,
  118974: 104744,
  103914: 103063,
  104120: 104182,
  105992: 105536,
  301991: 301122,
  106991: 106005,
};

const LIMITED_ITEM_IDS = new Set([
  104078, 106271, 103623, 106332, 301498, 106293, 301450,
  105991, 103913, 104744, 118974, 103914, 104120, 105992, 301991, 106991,
]);

const FAST_RELOAD_BERETS = new Set([2700046]);

const ALWAYS_SHOWN_WEAPONS = new Set([
  104078, 105991, 103913, 104744, 103914, 104120, 105992, 301991, 106991,
  106271, 103623, 103543, 103544, 103787, 103274, 103336, 202115, 202175, 301453,
  103809, 103811, 103791, 106256, 105536, 105548, 106293, 106332, 301397, 301450, 301498,
  103859, 103951, 103051, 103088, 103099, 104079, 104080, 104054, 104055,
  105052, 105123, 106026, 110005, 202025, 202038, 202071, 315005, 301040, 301022,
  103063, 103130, 104005, 104134, 104011, 105030, 105120, 105005, 301017, 301004,
  601002, 602009, 601528, 602526, 601854, 602853,
]);

const UNPORTED_FALLBACK_WEAPONS = new Set([
  103187, 103234, 103235, 106050, 106006, 106009, 106016, 106024, 106008, 106014,
  105124, 202056, 301078, 103145, 103029, 103031, 103034, 105009, 105042, 104183,
  118051, 110002, 104014, 104041, 104067, 104022, 104037, 213002, 213004, 104020,
  104042, 104074, 105010, 105040, 105077, 103860, 103894, 103952, 103953, 103237,
  103239, 104221, 118067, 106054, 106057, 202069, 110009, 407025,
]);

const CURATED_ITEM_NAMES = {
  104078: "P90 Neon (Limited)",
  105991: "Kar98k TSR Glacier",
  103913: "Pindad SS3 Silence Glacier",
  104744: "T77 Glacier (Dual Mode)",
  118974: "T77 Glacier Single",
  103914: "AUG A3 Glacier",
  104120: "P90 Silence Glacier",
  105992: "Tactilite T2 Glacier",
  301991: "Butterfly Knife Glacier",
  106991: "M1887 Glacier",
  106271: "M1887 PBIC2024 Neon",
  103623: "AUG A3 Cyberpunk Deluxe",
  103859: "Pindad SS3",
  103951: "Pindad SS3 Silence",
};

const SHOP_CATEGORIES = [
  { id: "all", label: "Semua" },
  { id: "primary", label: "Senjata Utama" },
  { id: "secondary", label: "Pistol" },
  { id: "melee", label: "Pisau / Melee" },
  { id: "throw", label: "Granat & Spesial" },
  { id: "chara", label: "Karakter & Gear" },
  { id: "item", label: "Item & Kupon" },
];

const SHOP_SUBCATEGORIES = {
  all: [],
  primary: [
    ["all", "Semua Utama"],
    ["ar", "Assault Rifle"],
    ["smg", "SMG"],
    ["sniper", "Sniper"],
    ["shotgun", "Shotgun"],
    ["mg", "Machine Gun & Lain"],
  ],
  secondary: [
    ["all", "Semua Pistol"],
    ["handgun", "Handgun"],
    ["dualhg", "Dual Handgun"],
    ["other_sec", "Bow & Shorty"],
  ],
  melee: [
    ["all", "Semua Melee"],
    ["knife", "Pisau"],
    ["dualknife", "Dual Knife"],
    ["knuckle", "Knuckle / Bare"],
  ],
  throw: [
    ["all", "Semua Lempar"],
    ["grenade", "Granat / Bom"],
    ["special", "Smoke & Medkit"],
  ],
  chara: [
    ["all", "Semua Karakter"],
    ["chara_red", "Tim Merah"],
    ["chara_blue", "Tim Biru"],
    ["head", "Kepala / Helm"],
    ["mask", "Topeng / Mask"],
    ["beret", "Baret"],
    ["parts", "Bagian / Skin"],
  ],
  item: [
    ["all", "Semua Item"],
    ["effect", "Kupon Efek / Buff"],
    ["func", "Fungsi & Fitur"],
    ["coupon", "Kupon Nama / Clan"],
    ["point", "Poin / Gold"],
    ["box", "Box, Misi & Lainnya"],
  ],
};

const BERET_ICON_FALLBACK = {
  2700005: "BeretCheguevaraCross",
  2700007: "BeretCheguevaraRed",
  2700011: "BeretCheguevaraYellow",
  2700014: "BeretAssault",
  2700015: "BeretHandgun",
  2700016: "BeretRifle",
  2700017: "BeretSMG",
  2700018: "BeretShotgun",
  2700044: "BeretBlack",
  2700045: "BeretCheguevaraRed",
  2700046: "BeretSGeneral",
};

const ITEM_CLASS_LABELS = {
  1: "Senjata Utama",
  2: "Pistol",
  3: "Pisau / Melee",
  4: "Granat",
  5: "Spesial",
  6: "Karakter",
  7: "Kepala / Helm",
  8: "Topeng / Mask",
  9: "Seragam",
  10: "Celana",
  11: "Sarung Tangan",
  12: "Sabuk",
  13: "Holster",
  14: "Skin",
  15: "Dino",
  16: "Maintenance",
  17: "Sekali Pakai",
  18: "Kupon",
  20: "Poin",
  22: "Kartu Misi",
  26: "Kartu Misi",
  27: "Baret",
  28: "Box / Peti",
  30: "Aksesori",
  32: "Emblem",
  33: "Emblem",
  34: "Name Card",
  35: "Name Card",
  36: "Battle Pass",
};

const iconIndexState = { data: null, v12: { icons: {}, goods: {} }, promise: null, failed: false };
const assetSupportState = { weapons: null, chars: null, items: null, names: {}, loaded: false };

const state = {
  token: localStorage.getItem(STORAGE_KEY) || "",
  actor: null,
  page: "dashboard",
  navOpen: false,
  toast: null,
  overview: null,
  players: { q: "", role: "all", status: "all", sort: "name-asc", page: 1, total: 0, list: [], loading: false },
  playerModal: null,
  createPlayerOpen: false,
  shop: {
    all: [],
    loaded: false,
    loading: false,
    q: "",
    cat: "all",
    sub: "all",
    status: "all",
    currency: "all",
    tag: "all",
    scope: "supported",
    sort: "name-asc",
    page: 1,
    pageSize: 36,
    view: localStorage.getItem(SHOP_VIEW_KEY) || "grid",
    selectedKeys: new Set(),
    togglingKeys: new Set(),
    bulkBusy: false,
  },
  shopModal: null,
  vip: { effective: [], customRows: [], dbCount: 0, q: "", sort: "name-asc", modal: null, itemSearch: "", itemResults: [] },
  redeem: { custom: [], builtin: [], q: "", sort: "code-asc", modal: null },
  clans: { q: "", sort: "name-asc", list: [], modal: null },
  reports: { status: "open", list: [] },
  anticheat: { detections: [], deviceBans: [] },
  audit: { logs: [] },
};

function esc(s) {
  return String(s ?? "").replace(/[&<>"']/g, (c) => ({
    "&": "&amp;",
    "<": "&lt;",
    ">": "&gt;",
    '"': "&quot;",
    "'": "&#39;",
  }[c]));
}

function fmt(n) {
  return Math.trunc(Number(n) || 0).toLocaleString("id-ID");
}

function fmtDate(iso) {
  if (!iso) return "-";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime()) || d.getFullYear() < 1980) return "-";
  return d.toLocaleString("id-ID", {
    day: "2-digit",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function cmpText(a, b) {
  return String(a || "").localeCompare(String(b || ""), "id", { sensitivity: "base" });
}

function rankName(r) {
  return RANK_NAMES[r] || `Rank ${r}`;
}

function rankSprite(rank, size = 20) {
  const r = Math.max(0, Math.min(55, Math.trunc(Number(rank) || 0)));
  const col = r % 10;
  const row = Math.floor(r / 10);
  const scale = size / 24;
  const bg = (256 * scale).toFixed(2);
  const x = (col * 24 * scale).toFixed(2);
  const y = (row * 24 * scale).toFixed(2);
  return `<span class="gm-rank-ico" title="${esc(rankName(rank))}" style="width:${size}px;height:${size}px;background-image:url('${esc(uiUrl("cross/atlas/interface_level_icon.png"))}');background-size:${bg}px ${bg}px;background-position:-${x}px -${y}px;"></span>`;
}

function itemClassLabel(itemId) {
  const id = Math.trunc(Number(itemId) || 0);
  if (!id) return "Tanpa Item";
  return ITEM_CLASS_LABELS[Math.floor(id / 100000)] || "Item";
}

function canonicalIconId(itemId) {
  const id = Math.trunc(Number(itemId) || 0);
  return LEGACY_ITEM_ICON_ALIAS[id] ?? GLACIER_ICON_ALIAS[id] ?? id;
}

function resolveItemIcon(itemId) {
  const id = canonicalIconId(itemId);
  const ix = iconIndexState.data;
  if (!id || !ix) return null;
  const r = ix.icons?.[id] ?? ix.goods?.[id];
  if (r) return r;
  if (Math.floor(id / 100000) === 17) return resolveItemIcon(1600000 + (id % 1000));
  const v = iconIndexState.v12?.icons?.[id] ?? iconIndexState.v12?.goods?.[id];
  if (v) {
    return { sheet: v.p, x: 0, y: 0, w: v.w, h: v.h, atlas: "", status: "v12" };
  }
  if (Math.floor(id / 100000) === 27) {
    const berets = ix.byName?.beret;
    if (berets) {
      const key = BERET_ICON_FALLBACK[id];
      if (key && berets[key]) return berets[key];
    }
    return null;
  }
  return null;
}

function itemSpriteInnerHtml(itemId, bw, bh) {
  const id = Math.trunc(Number(itemId) || 0);
  if (!id) return `<span class="gm-item-fallback">Belum dipilih</span>`;
  if (!iconIndexState.data && !iconIndexState.failed) {
    return `<span class="gm-item-fallback loading">Memuat...</span>`;
  }
  const r = resolveItemIcon(id);
  if (r) {
    const a = r.atlas ? (iconIndexState.data.atlases?.[r.atlas] ?? { w: 512, h: 512 }) : null;
    const padW = Math.max(20, bw - 10);
    const padH = Math.max(16, bh - 8);
    const s = Math.min(padW / r.w, padH / r.h);
    const url = uiUrl(r.sheet);
    const fx = id === 104078 ? " neon-fx" : "";
    const bgSize = a
      ? `${(a.w * s).toFixed(2)}px ${(a.h * s).toFixed(2)}px`
      : `${(r.w * s).toFixed(2)}px ${(r.h * s).toFixed(2)}px`;
    const bgPos = a ? `${(-r.x * s).toFixed(2)}px ${(-r.y * s).toFixed(2)}px` : "0px 0px";
    return `<span class="gm-item-sprite${fx}" style="width:${(r.w * s).toFixed(2)}px;height:${(r.h * s).toFixed(2)}px;background-image:url('${esc(url)}');background-size:${bgSize};background-position:${bgPos};"></span>`;
  }
  return `<span class="gm-item-fallback">${esc(itemClassLabel(id))}</span>`;
}

function itemThumbHtml(itemId, w = 118, h = 46, opts = {}) {
  const id = Math.trunc(Number(itemId) || 0);
  const isLim = LIMITED_ITEM_IDS.has(id);
  const cls = `gm-item-thumb${isLim ? " limited" : ""}${opts.extraClass ? ` ${opts.extraClass}` : ""}`;
  const title = id ? `${itemClassLabel(id)} • ID ${id}` : "Tanpa Item";
  const attrs = [
    `class="${cls}"`,
    `data-item-id="${id}"`,
    `data-w="${w}"`,
    `data-h="${h}"`,
    opts.id ? `id="${esc(opts.id)}"` : "",
    opts.attrs || "",
    `style="width:${w}px;height:${h}px;"`,
    `title="${esc(title)}"`,
  ].filter(Boolean).join(" ");
  return `<div ${attrs}>${isLim ? `<span class="gm-limited-pill">LIMITED</span>` : ""}${itemSpriteInnerHtml(id, w, h)}</div>`;
}

function itemStatusBadgeHtml(itemId) {
  const id = Math.trunc(Number(itemId) || 0);
  if (!id) return `<span class="gm-badge">Tanpa Item</span>`;
  if (!iconIndexState.data && !iconIndexState.failed) return `<span class="gm-badge">Memuat Ikon...</span>`;
  const r = resolveItemIcon(id);
  if (!r) return `<span class="gm-badge">Tanpa Ikon Atlas</span>`;
  return r.status === "v12"
    ? `<span class="gm-badge green">Ikon V12</span>`
    : `<span class="gm-badge green">Ikon Atlas</span>`;
}

function hydrateItemIcons(root = document) {
  if (!root || typeof root.querySelectorAll !== "function") return;
  root.querySelectorAll(".gm-item-thumb[data-item-id]").forEach((el) => {
    const id = Math.trunc(Number(el.dataset.itemId) || 0);
    const w = Number(el.dataset.w) || 118;
    const h = Number(el.dataset.h) || 46;
    const isLim = LIMITED_ITEM_IDS.has(id);
    el.classList.toggle("limited", isLim);
    el.title = id ? `${itemClassLabel(id)} • ID ${id}` : "Tanpa Item";
    el.innerHTML = `${isLim ? `<span class="gm-limited-pill">LIMITED</span>` : ""}${itemSpriteInnerHtml(id, w, h)}`;
  });
  root.querySelectorAll("[data-item-status-for]").forEach((el) => {
    const id = Math.trunc(Number(el.dataset.itemStatusFor) || 0);
    el.innerHTML = itemStatusBadgeHtml(id);
  });
}

async function fetchJsonSafe(url) {
  try {
    const r = await fetch(url);
    return r.ok ? await r.json() : null;
  } catch {
    return null;
  }
}

function loadCrossIcons() {
  if (iconIndexState.promise) return iconIndexState.promise;
  iconIndexState.promise = (async () => {
    const [j, v12, wSup, cSup, iSup] = await Promise.all([
      fetchJsonSafe(uiUrl("cross/icons/index.json")),
      fetchJsonSafe(uiUrl("icons/v12-map.json")),
      fetchJsonSafe(assetUrl("weapons/complete-cross.json")),
      fetchJsonSafe(assetUrl("chars/complete-cross.json")),
      fetchJsonSafe(assetUrl("ui/complete-items-cross.json")),
    ]);
    iconIndexState.v12 = { icons: v12?.icons || {}, goods: v12?.goods || {} };
    if (j) {
      iconIndexState.data = j;
      iconIndexState.failed = false;
    } else {
      iconIndexState.data = { atlases: {}, icons: {}, goods: {}, byName: {} };
      iconIndexState.failed = true;
    }
    assetSupportState.weapons = Array.isArray(wSup?.complete) ? new Set(wSup.complete) : null;
    assetSupportState.chars = Array.isArray(cSup?.complete) ? new Set(cSup.complete) : null;
    assetSupportState.items = Array.isArray(iSup?.complete) ? new Set(iSup.complete) : null;
    assetSupportState.names = iSup?.names || {};
    assetSupportState.loaded = true;
    document.querySelectorAll("[data-brand-logo]").forEach((img) => {
      img.src = uiUrl("cross/brand/logo.png");
      img.style.display = "";
    });
    hydrateItemIcons(document);
    if (state.page === "shop" && state.shop.loaded) render();
    return iconIndexState.data;
  })();
  return iconIndexState.promise;
}

function shopKey(it) {
  return `${it.source || "shop"}:${it.itemId}`;
}

function classifyShopItem(item) {
  const id = Math.trunc(Number(item?.itemId) || 0);
  const src = item?.source === "effect" ? "effect" : "shop";
  const prefix = Math.floor(id / 1000);
  const cls = Math.floor(id / 100000);

  if (src === "effect" || cls === 17) {
    return { cat: "item", catLabel: "Item & Kupon", sub: "effect", subLabel: "Kupon Efek / Buff" };
  }
  if (cls === 1) {
    if (prefix === 103 || prefix === 139) return { cat: "primary", catLabel: "Senjata Utama", sub: "ar", subLabel: "Assault Rifle" };
    if (prefix === 104 || prefix === 118 || prefix === 135) return { cat: "primary", catLabel: "Senjata Utama", sub: "smg", subLabel: "SMG" };
    if (prefix === 105) return { cat: "primary", catLabel: "Senjata Utama", sub: "sniper", subLabel: "Sniper" };
    if (prefix === 106) return { cat: "primary", catLabel: "Senjata Utama", sub: "shotgun", subLabel: "Shotgun" };
    return { cat: "primary", catLabel: "Senjata Utama", sub: "mg", subLabel: "Machine Gun & Lain" };
  }
  if (cls === 2) {
    if (prefix === 202) return { cat: "secondary", catLabel: "Pistol", sub: "handgun", subLabel: "Handgun" };
    if (prefix === 213 || prefix === 214) return { cat: "secondary", catLabel: "Pistol", sub: "dualhg", subLabel: "Dual Handgun" };
    return { cat: "secondary", catLabel: "Pistol", sub: "other_sec", subLabel: "Bow & Shorty" };
  }
  if (cls === 3) {
    if (prefix === 315) return { cat: "melee", catLabel: "Pisau / Melee", sub: "dualknife", subLabel: "Dual Knife" };
    if (prefix === 323) return { cat: "melee", catLabel: "Pisau / Melee", sub: "knuckle", subLabel: "Knuckle / Bare" };
    return { cat: "melee", catLabel: "Pisau / Melee", sub: "knife", subLabel: "Pisau" };
  }
  if (cls === 4) return { cat: "throw", catLabel: "Granat & Spesial", sub: "grenade", subLabel: "Granat / Bom" };
  if (cls === 5) return { cat: "throw", catLabel: "Granat & Spesial", sub: "special", subLabel: "Smoke & Medkit" };
  if (cls === 6) {
    const side = Math.floor((id % 100000) / 1000);
    if (side === 1 || prefix === 632) return { cat: "chara", catLabel: "Karakter & Gear", sub: "chara_red", subLabel: "Karakter Merah" };
    if (side === 2 || prefix === 664) return { cat: "chara", catLabel: "Karakter & Gear", sub: "chara_blue", subLabel: "Karakter Biru" };
    return { cat: "chara", catLabel: "Karakter & Gear", sub: "chara_red", subLabel: "Karakter" };
  }
  if (cls === 7) return { cat: "chara", catLabel: "Karakter & Gear", sub: "head", subLabel: "Kepala / Helm" };
  if (cls === 8) return { cat: "chara", catLabel: "Karakter & Gear", sub: "mask", subLabel: "Topeng / Mask" };
  if (cls === 27) return { cat: "chara", catLabel: "Karakter & Gear", sub: "beret", subLabel: "Baret" };
  if (cls >= 9 && cls <= 15) return { cat: "chara", catLabel: "Karakter & Gear", sub: "parts", subLabel: "Bagian / Skin" };

  if (cls === 16) return { cat: "item", catLabel: "Item & Kupon", sub: "func", subLabel: "Fungsi & Fitur" };
  if (cls === 18) return { cat: "item", catLabel: "Item & Kupon", sub: "coupon", subLabel: "Kupon Nama / Clan" };
  if (cls === 20) return { cat: "item", catLabel: "Item & Kupon", sub: "point", subLabel: "Poin / Gold" };
  return { cat: "item", catLabel: "Item & Kupon", sub: "box", subLabel: itemClassLabel(id) };
}

function splitShopList(str) {
  const s = String(str ?? "").trim();
  if (!s) return [];
  return s.replaceAll(";", ",").split(",").map((x) => x.trim());
}

function formatDurationLabel(cnt, itemConsume, source) {
  const v = Math.trunc(Number(cnt) || 0);
  if (source === "effect") return `${v || 1} Hari`;
  if (Number(itemConsume) === 1) return v === 0 ? "Permanen" : `${fmt(v)} Unit`;
  if (v === 0) return "Permanen";
  if (v % 86400 === 0) return `${v / 86400} Hari`;
  if (v >= 86400) return `${(v / 86400).toFixed(1).replace(/\.0$/, "")} Hari`;
  if (v >= 3600) return `${Math.round(v / 3600)} Jam`;
  if (v >= 60) return `${Math.round(v / 60)} Menit`;
  return `${v} Detik`;
}

function parseShopVariants(item) {
  const counts = splitShopList(item?.itemCountList);
  const golds = splitShopList(item?.priceGoldList);
  const cashes = splitShopList(item?.priceCashList);
  const variants = [];
  let hasGold = false;
  let hasCash = false;
  let hasSellable = false;
  let minGold = Number.MAX_SAFE_INTEGER;
  let minCash = Number.MAX_SAFE_INTEGER;
  const maxLen = Math.max(counts.length, golds.length, cashes.length, 0);
  for (let i = 0; i < maxLen; i++) {
    const cnt = Math.max(0, Math.trunc(Number(counts[i] ?? 0) || 0));
    const gold = Math.max(0, Math.trunc(Number(golds[i] ?? 0) || 0));
    const cash = Math.max(0, Math.trunc(Number(cashes[i] ?? 0) || 0));
    const sellable = gold > 1 || cash > 1;
    if (gold > 1) {
      hasGold = true;
      if (gold < minGold) minGold = gold;
    }
    if (cash > 1) {
      hasCash = true;
      if (cash < minCash) minCash = cash;
    }
    if (sellable) hasSellable = true;
    variants.push({
      count: cnt,
      gold,
      cash,
      sellable,
      label: formatDurationLabel(cnt, item?.itemConsume, item?.source),
    });
  }
  const minPriceSort = hasCash ? minCash * 10 : hasGold ? minGold : Number.MAX_SAFE_INTEGER;
  return { variants, hasGold, hasCash, hasSellable, minGold, minCash, minPriceSort };
}

function isItemInGameSupported(item) {
  const id = Math.trunc(Number(item?.itemId) || 0);
  if (!id) return false;
  if (UNPORTED_FALLBACK_WEAPONS.has(id)) return false;
  if (ALWAYS_SHOWN_WEAPONS.has(id) || FAST_RELOAD_BERETS.has(id)) return true;
  if (item?.source === "effect") {
    if (!assetSupportState.items) return true;
    return assetSupportState.items.has(id) || assetSupportState.items.has(1600000 + (id % 1000));
  }
  const cls = Math.floor(id / 100000);
  if (cls >= 1 && cls <= 5) {
    return !assetSupportState.weapons || assetSupportState.weapons.has(id);
  }
  if ((cls >= 6 && cls <= 14) || cls === 27) {
    if ((cls === 7 || cls === 8 || cls === 27) && assetSupportState.items) {
      return assetSupportState.items.has(id) || !!assetSupportState.chars?.has(id);
    }
    return !assetSupportState.chars || assetSupportState.chars.has(id);
  }
  if (!assetSupportState.items) return true;
  if (assetSupportState.items.has(id)) return true;
  if (cls === 17 && id % 100000 >= 1000) return assetSupportState.items.has(1600000 + (id % 1000));
  return false;
}

function resolveDisplayName(item) {
  const id = Math.trunc(Number(item?.itemId) || 0);
  const dbName = String(item?.itemName || "").trim();
  if (CURATED_ITEM_NAMES[id]) return CURATED_ITEM_NAMES[id];
  if (dbName && !/^#?\d+$/.test(dbName) && !/^unk\b/i.test(dbName)) return dbName;
  const auditName = assetSupportState.names?.[id];
  if (auditName) return auditName;
  const iconName = iconIndexState.data?.icons?.[canonicalIconId(id)]?.name;
  if (iconName) return iconName;
  return dbName || `${itemClassLabel(id)} #${id}`;
}

function itemLiveStatus(item, parsed, supported) {
  if (!item.itemVisible) {
    return { key: "off", label: "Nonaktif (OFF)", badgeClass: "red", cardClass: "is-off" };
  }
  if (!parsed.hasSellable) {
    return { key: "no_price", label: "ON · Harga Kosong", badgeClass: "amber", cardClass: "is-warn" };
  }
  if (!supported) {
    return { key: "unported", label: "ON · Belum Support Aset", badgeClass: "amber", cardClass: "is-warn" };
  }
  return { key: "active", label: "Aktif di Game", badgeClass: "green", cardClass: "is-on" };
}

function updateLiveItemPreview(container, prefix, itemId, itemName, emptyLabel = "Belum ada item dipilih") {
  const id = Math.trunc(Number(itemId) || 0);
  const thumb = container.querySelector(`#${prefix}-thumb`);
  if (thumb) thumb.dataset.itemId = String(id);
  const nmEl = container.querySelector(`#${prefix}-prev-name`);
  if (nmEl) nmEl.textContent = (itemName || "").trim() || (id ? `Item #${id}` : emptyLabel);
  const idEl = container.querySelector(`#${prefix}-prev-id`);
  if (idEl) idEl.textContent = id ? String(id) : "-";
  const clsEl = container.querySelector(`#${prefix}-prev-cls`);
  if (clsEl) clsEl.textContent = itemClassLabel(id);
  const icoEl = container.querySelector(`#${prefix}-prev-ico`);
  if (icoEl) {
    icoEl.dataset.itemStatusFor = String(id);
    icoEl.innerHTML = itemStatusBadgeHtml(id);
  }
  hydrateItemIcons(container);
}

function roleBadge(level) {
  if (level >= 100) return `<span class="gm-badge red">Admin / GM (${level})</span>`;
  if (level >= 50) return `<span class="gm-badge amber">Moderator (${level})</span>`;
  return `<span class="gm-badge">Normal</span>`;
}

let toastTimer = 0;
function notify(msg, err = false) {
  state.toast = { msg, err };
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    state.toast = null;
    renderToastOnly();
  }, 4200);
  renderToastOnly();
}

function renderToastOnly() {
  const prev = document.getElementById("gm-toast-el");
  if (prev) prev.remove();
  if (!state.toast) return;
  const el = document.createElement("div");
  el.id = "gm-toast-el";
  el.className = `gm-toast ${state.toast.err ? "err" : ""}`;
  el.textContent = state.toast.msg;
  document.body.appendChild(el);
}

async function api(path, opts = {}) {
  const headers = { ...(opts.headers || {}) };
  if (state.token) headers["Authorization"] = `Bearer ${state.token}`;
  if (opts.body && typeof opts.body !== "string") {
    headers["Content-Type"] = "application/json";
    opts.body = JSON.stringify(opts.body);
  }
  const res = await fetch(path, { ...opts, headers });
  const data = await res.json().catch(() => ({}));
  if (res.status === 401 && path !== "/api/gm/login") {
    state.token = "";
    state.actor = null;
    localStorage.removeItem(STORAGE_KEY);
    render();
    throw new Error(data.error || "Sesi berakhir, silakan login ulang.");
  }
  if (!res.ok) {
    throw new Error(data.error || `HTTP ${res.status}`);
  }
  return data;
}

const isAdmin = () => (state.actor?.accessLevel || 0) >= 100;

async function fetchPlayersList() {
  const p = state.players;
  const qs = new URLSearchParams({
    q: p.q,
    role: p.role,
    status: p.status,
    sort: p.sort,
    page: String(p.page),
    limit: "25",
  });
  const res = await api(`/api/gm/players?${qs}`);
  p.list = res.players || [];
  p.total = res.total || 0;
}

async function fetchClansList() {
  const qs = new URLSearchParams({ q: state.clans.q });
  const res = await api(`/api/gm/clans?${qs}`);
  state.clans.list = res.clans || [];
}

async function boot() {
  void loadCrossIcons();
  if (state.token) {
    try {
      const me = await api("/api/gm/me");
      state.actor = me.actor;
      await loadPageData("dashboard");
    } catch {
      state.token = "";
      state.actor = null;
      localStorage.removeItem(STORAGE_KEY);
    }
  }
  render();
}

async function loadPageData(page) {
  state.page = page;
  state.navOpen = false;
  try {
    if (page === "dashboard") {
      state.overview = await api("/api/gm/overview");
    } else if (page === "players") {
      await fetchPlayersList();
    } else if (page === "shop") {
      const s = state.shop;
      s.loading = true;
      const res = await api("/api/gm/shop/catalog");
      s.all = res.items || [];
      s.loaded = true;
      s.loading = false;
      const validKeys = new Set(s.all.map(shopKey));
      s.selectedKeys = new Set([...s.selectedKeys].filter((k) => validKeys.has(k)));
    } else if (page === "vip") {
      const [v, r] = await Promise.all([api("/api/gm/vip-catalog"), api("/api/gm/redeem")]);
      state.vip.effective = v.effective || [];
      state.vip.customRows = v.customRows || [];
      state.vip.dbCount = v.dbCount || 0;
      state.redeem.custom = r.custom || [];
      state.redeem.builtin = r.builtin || [];
    } else if (page === "clans") {
      await fetchClansList();
    } else if (page === "reports") {
      const qs = new URLSearchParams({ status: state.reports.status });
      const res = await api(`/api/gm/reports?${qs}`);
      state.reports.list = res.reports || [];
    } else if (page === "anticheat") {
      const res = await api("/api/gm/anticheat");
      state.anticheat.detections = res.detections || [];
      state.anticheat.deviceBans = res.deviceBans || [];
    } else if (page === "audit") {
      const res = await api("/api/gm/audit?limit=100");
      state.audit.logs = res.logs || [];
    }
  } catch (e) {
    notify(e.message, true);
  }
  render();
}

async function openPlayerModal(pid, keepTab = "profile") {
  try {
    const res = await api(`/api/gm/players/${pid}`);
    state.playerModal = {
      tab: keepTab,
      player: res.player,
      items: res.items || [],
      devices: res.devices || [],
      itemSearch: "",
      itemResults: [],
      grant: { itemId: "", name: "", equip: "1", days: "7" },
      ban: { days: "7", reason: "" },
      mute: { minutes: "30", reason: "" },
      newPassword: "",
      unlockAllTitles: false,
      busy: false,
    };
    render();
  } catch (e) {
    notify(e.message, true);
  }
}

let disposeServerMonitor;

function render() {
  disposeServerMonitor?.();
  disposeServerMonitor = undefined;
  const root = document.getElementById("app");
  root.innerHTML = "";
  if (!state.actor) {
    renderLogin(root);
    renderToastOnly();
    return;
  }

  const shell = document.createElement("div");
  shell.className = "gm-shell";

  const topbar = document.createElement("header");
  topbar.className = "gm-topbar";
  topbar.innerHTML = `
    <div class="gm-topbar-left">
      <button type="button" class="gm-menu-btn" id="gm-burger" aria-label="Buka menu navigasi">&#9776;</button>
      <img data-brand-logo src="${esc(uiUrl("cross/brand/logo.png"))}" alt="PB Server" style="height:30px;" onerror="this.style.display='none'" />
      <span class="gm-topbar-title">PANEL KENDALI GM &amp; ADMIN</span>
    </div>
    <div class="gm-topbar-account">
      ${roleBadge(state.actor.accessLevel)}
      <strong>${esc(state.actor.nickname)}</strong>
      <button type="button" class="gm-btn gm-btn-sm" id="gm-logout">Keluar</button>
    </div>`;
  topbar.querySelector("#gm-burger").onclick = () => {
    state.navOpen = !state.navOpen;
    render();
  };
  topbar.querySelector("#gm-logout").onclick = () => {
    state.token = "";
    state.actor = null;
    localStorage.removeItem(STORAGE_KEY);
    render();
  };

  const side = document.createElement("aside");
  side.className = `gm-sidebar ${state.navOpen ? "open" : ""}`;
  const navItems = [
    ["dashboard", "Ringkasan & Live Ops"],
    ["monitor", "Monitor Server"],
    ["players", "Pemain & Akun"],
    ["shop", "Katalog Shop"],
    ["vip", "VIP Shop & Redeem"],
    ["clans", "Kelola Klan"],
    ["reports", "Laporan Pemain"],
    ["anticheat", "Anti-Cheat & Device Ban"],
    ["audit", "Log Audit GM"],
  ];
  side.innerHTML = `
    <nav class="gm-nav" aria-label="Menu utama panel GM">
      ${navItems.map(([k, lbl]) => `
        <button type="button" class="gm-nav-btn ${state.page === k ? "active" : ""}" data-nav="${k}" ${state.page === k ? 'aria-current="page"' : ""}>${lbl}</button>
      `).join("")}
    </nav>
    <div class="gm-sidebar-info">
      <div style="font-weight:800;color:#fff;">Hak Akses Anda</div>
      <div>${isAdmin()
        ? "Akses Admin penuh: kelola akun, role, item, rank, shop, VIP, kode redeem, dan klan."
        : "Akses Moderator: lihat data, kick, mute, ban/unban, broadcast, dan tindak laporan."}</div>
      <a href="/">&larr; Kembali ke Klien Web</a>
    </div>`;
  side.querySelectorAll("[data-nav]").forEach((b) => {
    b.onclick = () => void loadPageData(b.dataset.nav);
  });

  const main = document.createElement("main");
  main.className = "gm-main";
  if (state.page === "dashboard") renderDashboard(main);
  else if (state.page === "players") renderPlayers(main);
  else if (state.page === "shop") renderShop(main);
  else if (state.page === "vip") renderVipAndRedeem(main);
  else if (state.page === "clans") renderClans(main);
  else if (state.page === "reports") renderReports(main);
  else if (state.page === "anticheat") renderAnticheat(main);
  else if (state.page === "audit") renderAudit(main);

  shell.append(topbar, side, main);
  root.appendChild(shell);
  if (state.page === "monitor") disposeServerMonitor = mountServerMonitor(main, api);

  if (state.playerModal) renderPlayerModal(root);
  if (state.createPlayerOpen) renderCreatePlayerModal(root);
  if (state.shopModal) renderShopModal(root);
  if (state.vip.modal) renderVipModal(root);
  if (state.redeem.modal) renderRedeemModal(root);
  if (state.clans.modal) renderClanModal(root);

  renderToastOnly();
}

function renderLogin(root) {
  const wrap = document.createElement("div");
  wrap.className = "gm-login-wrap";
  wrap.innerHTML = `
    <form class="gm-login-card" id="gm-login-form">
      <div class="gm-brand-head">
        <img data-brand-logo src="${esc(uiUrl("cross/brand/logo.png"))}" alt="PB Server" onerror="this.style.display='none'" />
        <div>
          <div style="font-size:20px;font-weight:800;color:#fff;">Panel Kendali GM &amp; Admin</div>
          <div style="font-size:13px;color:var(--muted);">Khusus akun Moderator (50) &amp; GameMaster / Admin (100)</div>
        </div>
      </div>
      <div id="gm-login-err" class="gm-error-box" style="display:none;"></div>
      <div class="gm-field">
        <label class="gm-label" for="gm-u">Username Akun GM / Admin</label>
        <input class="gm-input" id="gm-u" autocomplete="username" placeholder="Masukkan username..." required />
      </div>
      <div class="gm-field">
        <label class="gm-label" for="gm-p">Kata Sandi</label>
        <input class="gm-input" id="gm-p" type="password" autocomplete="current-password" placeholder="Masukkan kata sandi..." required />
      </div>
      <button type="submit" class="gm-btn gm-btn-primary" id="gm-login-btn">Masuk ke Panel GM</button>
    </form>`;
  const form = wrap.querySelector("#gm-login-form");
  const errBox = wrap.querySelector("#gm-login-err");
  const btn = wrap.querySelector("#gm-login-btn");
  form.onsubmit = async (e) => {
    e.preventDefault();
    errBox.style.display = "none";
    btn.disabled = true;
    btn.textContent = "Memverifikasi...";
    try {
      const res = await api("/api/gm/login", {
        method: "POST",
        body: {
          username: wrap.querySelector("#gm-u").value.trim(),
          password: wrap.querySelector("#gm-p").value,
        },
      });
      state.token = res.token;
      state.actor = res.actor;
      localStorage.setItem(STORAGE_KEY, res.token);
      notify(`Selamat datang, ${res.actor.nickname}!`);
      await loadPageData("dashboard");
    } catch (err) {
      errBox.textContent = err.message;
      errBox.style.display = "block";
      btn.disabled = false;
      btn.textContent = "Masuk ke Panel GM";
    }
  };
  root.appendChild(wrap);
}

function renderDashboard(main) {
  const ov = state.overview || { stats: {}, matches: [], audit: [] };
  const s = ov.stats || {};
  main.innerHTML = `
    <div class="gm-section-head">
      <div>
        <h1 class="gm-section-title">Ringkasan Server &amp; Live Ops</h1>
        <div class="gm-section-sub">Pantau statistik real-time dan kirim pengumuman ke seluruh pemain yang sedang login</div>
      </div>
      <button type="button" class="gm-btn" id="dash-ref">&#8635; Muat Ulang</button>
    </div>

    <div class="gm-kpi-grid">
      <button type="button" class="gm-kpi" data-jump="players|all|all">
        <span class="gm-kpi-lbl">Total Akun</span>
        <span class="gm-kpi-val">${fmt(s.totalAccounts)}</span>
      </button>
      <button type="button" class="gm-kpi" data-jump="players|all|online">
        <span class="gm-kpi-lbl">Pemain Online</span>
        <span class="gm-kpi-val" style="color:var(--green);">${fmt(s.onlinePlayers)}</span>
      </button>
      <button type="button" class="gm-kpi" data-jump="dashboard">
        <span class="gm-kpi-lbl">Room Aktif</span>
        <span class="gm-kpi-val" style="color:var(--accent);">${fmt(s.activeRooms)}</span>
      </button>
      <button type="button" class="gm-kpi" data-jump="clans">
        <span class="gm-kpi-lbl">Total Klan</span>
        <span class="gm-kpi-val">${fmt(s.totalClans)}</span>
      </button>
      <button type="button" class="gm-kpi" data-jump="players|all|banned">
        <span class="gm-kpi-lbl">Ban Aktif</span>
        <span class="gm-kpi-val" style="color:var(--red);">${fmt(s.activeBans)}</span>
      </button>
      <button type="button" class="gm-kpi" data-jump="reports">
        <span class="gm-kpi-lbl">Laporan Terbuka</span>
        <span class="gm-kpi-val" style="color:var(--gold);">${fmt(s.openReports)}</span>
      </button>
    </div>

    <div class="gm-card">
      <h2 class="gm-card-title">Broadcast Pengumuman Live In-Game</h2>
      <form id="gm-bc-form" style="display:flex;gap:12px;align-items:flex-end;flex-wrap:wrap;">
        <div class="gm-field" style="flex:1;min-width:240px;">
          <label class="gm-label" for="gm-bc-inp">Pesan Pengumuman (dikirim ke semua pemain yang sedang login)</label>
          <input class="gm-input" id="gm-bc-inp" maxlength="200" placeholder="Contoh: Maintenance 10 menit lagi, atau Event Double EXP aktif!" />
        </div>
        <button type="submit" class="gm-btn gm-btn-primary">Kirim Broadcast</button>
      </form>
    </div>

    <div class="gm-two-col">
      <div class="gm-card">
        <h2 class="gm-card-title">Room Pertandingan Live (${ov.matches?.length || 0})</h2>
        <div class="gm-table-wrap">
          <table class="gm-table">
            <thead>
              <tr>
                <th class="gm-sticky">Room</th>
                <th>Map &amp; Mode</th>
                <th class="num">Pemain</th>
                <th>Status</th>
              </tr>
            </thead>
            <tbody>
              ${(ov.matches || []).length ? ov.matches.map((m) => `
                <tr>
                  <td class="gm-sticky"><strong>#${m.roomId} ${esc(m.name)}</strong></td>
                  <td>${esc(m.mapName)} &middot; ${esc(m.mode)}</td>
                  <td class="num">${m.players}/${m.maxPlayers}</td>
                  <td><span class="gm-badge ${m.state === "Playing" ? "green" : "cyan"}">${esc(m.state || "Menunggu")}</span></td>
                </tr>`).join("") : `<tr><td colspan="4" style="text-align:center;padding:24px;color:var(--muted);">Belum ada room aktif saat ini.</td></tr>`}
            </tbody>
          </table>
        </div>
      </div>

      <div class="gm-card">
        <h2 class="gm-card-title">Aktivitas GM Terbaru</h2>
        <div class="gm-table-wrap">
          <table class="gm-table">
            <thead>
              <tr>
                <th class="gm-sticky">Staf</th>
                <th>Aksi</th>
                <th>Target</th>
                <th>Waktu</th>
              </tr>
            </thead>
            <tbody>
              ${(ov.audit || []).length ? ov.audit.map((a) => `
                <tr>
                  <td class="gm-sticky"><strong>${esc(a.actorNick)}</strong></td>
                  <td><code>${esc(a.action)}</code></td>
                  <td style="color:var(--muted);">${esc(a.target)}</td>
                  <td style="font-size:13px;color:var(--muted);">${fmtDate(a.createdAt)}</td>
                </tr>`).join("") : `<tr><td colspan="4" style="text-align:center;padding:24px;color:var(--muted);">Belum ada log aktivitas.</td></tr>`}
            </tbody>
          </table>
        </div>
      </div>
    </div>`;

  main.querySelector("#dash-ref").onclick = () => void loadPageData("dashboard");
  main.querySelectorAll("[data-jump]").forEach((el) => {
    el.onclick = () => {
      const [pg, role, status] = el.dataset.jump.split("|");
      if (pg === "players") {
        state.players.role = role || "all";
        state.players.status = status || "all";
        state.players.page = 1;
      }
      void loadPageData(pg);
    };
  });
  main.querySelector("#gm-bc-form").onsubmit = async (e) => {
    e.preventDefault();
    const inp = main.querySelector("#gm-bc-inp");
    const message = inp.value.trim();
    if (!message) return;
    try {
      const r = await api("/api/gm/broadcast", { method: "POST", body: { message } });
      inp.value = "";
      notify(r.message);
      await loadPageData("dashboard");
    } catch (err) {
      notify(err.message, true);
    }
  };
}

function renderPlayers(main) {
  const p = state.players;
  main.innerHTML = `
    <div class="gm-section-head">
      <div>
        <h1 class="gm-section-title">Manajemen Pemain, Role &amp; Item</h1>
        <div class="gm-section-sub">Cari langsung, urutkan akun, kelola pangkat/EXP, Gold/Cash, role staf, tas item, dan moderasi</div>
      </div>
      ${isAdmin() ? `<button type="button" class="gm-btn gm-btn-primary" id="pl-new">+ Buat Akun Baru</button>` : ""}
    </div>

    <div class="gm-card">
      <div class="gm-toolbar">
        <form class="gm-filter-group" id="pl-filter-form">
          <div class="gm-field" style="min-width:220px;flex:1.4;">
            <label class="gm-label" for="pl-q">Cari ID / Username / Nickname</label>
            <input class="gm-input" id="pl-q" value="${esc(p.q)}" placeholder="Ketik ID, username, atau nickname..." />
          </div>
          <div class="gm-field" style="min-width:155px;">
            <label class="gm-label" for="pl-role">Filter Role</label>
            <select class="gm-select" id="pl-role">
              <option value="all" ${p.role === "all" ? "selected" : ""}>Semua Role</option>
              <option value="staff" ${p.role === "staff" ? "selected" : ""}>Semua Staf (Mod+Admin)</option>
              <option value="gm" ${p.role === "gm" ? "selected" : ""}>Admin / GM (100)</option>
              <option value="mod" ${p.role === "mod" ? "selected" : ""}>Moderator (50)</option>
              <option value="normal" ${p.role === "normal" ? "selected" : ""}>Pemain Normal</option>
            </select>
          </div>
          <div class="gm-field" style="min-width:150px;">
            <label class="gm-label" for="pl-status">Filter Status</label>
            <select class="gm-select" id="pl-status">
              <option value="all" ${p.status === "all" ? "selected" : ""}>Semua Status</option>
              <option value="online" ${p.status === "online" ? "selected" : ""}>Online Saja</option>
              <option value="banned" ${p.status === "banned" ? "selected" : ""}>Sedang Di-Ban</option>
            </select>
          </div>
          <div class="gm-field" style="min-width:165px;">
            <label class="gm-label" for="pl-sort">Urutkan</label>
            <select class="gm-select" id="pl-sort">
              <option value="name-asc" ${p.sort === "name-asc" ? "selected" : ""}>Nama A–Z</option>
              <option value="name-desc" ${p.sort === "name-desc" ? "selected" : ""}>Nama Z–A</option>
              <option value="id-asc" ${p.sort === "id-asc" ? "selected" : ""}>Player ID Terkecil</option>
              <option value="role" ${p.sort === "role" ? "selected" : ""}>Role Tertinggi</option>
            </select>
          </div>
          <button type="submit" class="gm-btn gm-btn-primary">Cari</button>
          <button type="button" class="gm-btn" id="pl-reset">Reset</button>
        </form>
      </div>

      <div id="pl-dynamic"></div>
    </div>`;

  const dyn = main.querySelector("#pl-dynamic");
  const qInp = main.querySelector("#pl-q");
  const roleSel = main.querySelector("#pl-role");
  const statusSel = main.querySelector("#pl-status");
  const sortSel = main.querySelector("#pl-sort");
  const resetBtn = main.querySelector("#pl-reset");

  const paintPlayersDynamic = () => {
    const hasFilter = Boolean(p.q || p.role !== "all" || p.status !== "all" || p.sort !== "name-asc");
    resetBtn.style.display = hasFilter ? "" : "none";

    const rows = [...p.list].sort((a, b) => {
      if (p.sort === "name-desc") {
        const cmp = cmpText(b.nickname, a.nickname);
        return cmp !== 0 ? cmp : a.playerId - b.playerId;
      }
      if (p.sort === "id-asc") return a.playerId - b.playerId;
      if (p.sort === "role") {
        if (a.accessLevel !== b.accessLevel) return b.accessLevel - a.accessLevel;
      }
      const cmp = cmpText(a.nickname, b.nickname);
      return cmp !== 0 ? cmp : a.playerId - b.playerId;
    });

    const totalPages = Math.max(1, Math.ceil(p.total / 25));

    dyn.innerHTML = `
      <div class="gm-table-wrap">
        <table class="gm-table">
          <thead>
            <tr>
              <th class="gm-sticky">Pemain</th>
              <th>Username</th>
              <th>Role</th>
              <th>Pangkat</th>
              <th class="num">EXP</th>
              <th class="num">Gold</th>
              <th class="num">Cash</th>
              <th>Status</th>
              <th class="num">Aksi</th>
            </tr>
          </thead>
          <tbody>
            ${p.loading
              ? `<tr><td colspan="9" style="text-align:center;padding:28px;color:var(--muted);">Memuat daftar pemain...</td></tr>`
              : rows.length
                ? rows.map((u) => `
                  <tr>
                    <td class="gm-sticky">
                      <div style="font-weight:800;color:#fff;">${esc(u.nickname)}</div>
                      <div style="font-size:13px;color:var(--muted);" class="tabular">ID: ${u.playerId}${u.clanName ? ` &middot; [${esc(u.clanName)}]` : ""}</div>
                    </td>
                    <td><code>${esc(u.username)}</code></td>
                    <td>${roleBadge(u.accessLevel)}</td>
                    <td><span style="display:inline-flex;align-items:center;gap:6px;">${rankSprite(u.rank, 20)}<span>${esc(rankName(u.rank))}</span></span></td>
                    <td class="num">${fmt(u.experience)}</td>
                    <td class="num" style="color:var(--gold);">${fmt(u.gold)}</td>
                    <td class="num" style="color:var(--accent-hover);">${fmt(u.cash)}</td>
                    <td>
                      ${u.banned ? `<span class="gm-badge red">Banned</span>` : u.online ? `<span class="gm-badge green">Online</span>` : `<span class="gm-badge">Offline</span>`}
                    </td>
                    <td class="num">
                      <button type="button" class="gm-btn gm-btn-sm" data-open="${u.playerId}">Kelola</button>
                    </td>
                  </tr>`).join("")
                : `<tr><td colspan="9" style="text-align:center;padding:28px;color:var(--muted);">Tidak ada pemain yang cocok dengan pencarian atau filter ini.</td></tr>`}
          </tbody>
        </table>
      </div>

      <div class="gm-pagination" style="margin-top:14px;">
        <span>Menampilkan <strong>${fmt(rows.length)}</strong> dari total <strong>${fmt(p.total)}</strong> akun &middot; Halaman ${p.page} dari ${totalPages}</span>
        <div style="display:flex;gap:8px;">
          <button type="button" class="gm-btn gm-btn-sm" id="pl-prev" ${p.page <= 1 ? "disabled" : ""}>&lsaquo; Sebelumnya</button>
          <button type="button" class="gm-btn gm-btn-sm" id="pl-next" ${p.page >= totalPages ? "disabled" : ""}>Berikutnya &rsaquo;</button>
        </div>
      </div>`;

    dyn.querySelector("#pl-prev").onclick = () => {
      if (p.page > 1) {
        p.page--;
        void reloadPlayers();
      }
    };
    dyn.querySelector("#pl-next").onclick = () => {
      if (p.page < totalPages) {
        p.page++;
        void reloadPlayers();
      }
    };
    dyn.querySelectorAll("[data-open]").forEach((b) => {
      b.onclick = () => void openPlayerModal(b.dataset.open);
    });
  };

  let searchReqSeq = 0;
  const reloadPlayers = async () => {
    const seq = ++searchReqSeq;
    p.loading = true;
    paintPlayersDynamic();
    try {
      await fetchPlayersList();
    } catch (err) {
      notify(err.message, true);
    } finally {
      if (seq === searchReqSeq) {
        p.loading = false;
        paintPlayersDynamic();
      }
    }
  };

  let debounceTimer = 0;
  main.querySelector("#pl-new")?.addEventListener("click", () => {
    state.createPlayerOpen = true;
    render();
  });
  qInp.oninput = () => {
    p.q = qInp.value.trim();
    p.page = 1;
    clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => void reloadPlayers(), 220);
  };
  roleSel.onchange = () => { p.role = roleSel.value; p.page = 1; void reloadPlayers(); };
  statusSel.onchange = () => { p.status = statusSel.value; p.page = 1; void reloadPlayers(); };
  sortSel.onchange = () => { p.sort = sortSel.value; p.page = 1; void reloadPlayers(); };
  main.querySelector("#pl-filter-form").onsubmit = (e) => {
    e.preventDefault();
    clearTimeout(debounceTimer);
    p.q = qInp.value.trim();
    p.role = roleSel.value;
    p.status = statusSel.value;
    p.sort = sortSel.value;
    p.page = 1;
    void reloadPlayers();
  };
  resetBtn.onclick = () => {
    clearTimeout(debounceTimer);
    p.q = "";
    p.role = "all";
    p.status = "all";
    p.sort = "name-asc";
    p.page = 1;
    qInp.value = "";
    roleSel.value = "all";
    statusSel.value = "all";
    sortSel.value = "name-asc";
    void reloadPlayers();
  };

  paintPlayersDynamic();
}

function renderPlayerModal(root) {
  const pm = state.playerModal;
  const u = pm.player;
  const back = document.createElement("div");
  back.className = "gm-backdrop";
  back.onclick = (e) => { if (e.target === back) { state.playerModal = null; render(); } };

  const modal = document.createElement("div");
  modal.className = "gm-modal";
  modal.innerHTML = `
    <div class="gm-modal-head">
      <div style="display:flex;align-items:center;gap:10px;flex-wrap:wrap;">
        ${rankSprite(u.rank, 28)}
        <div>
          <div style="font-size:17px;font-weight:800;color:#fff;">${esc(u.nickname)} <span style="font-size:13px;color:var(--muted);">(ID ${u.playerId} &middot; @${esc(u.username)})</span></div>
          <div style="display:flex;gap:6px;margin-top:4px;flex-wrap:wrap;">
            ${roleBadge(u.accessLevel)}
            ${u.online ? `<span class="gm-badge green">Online</span>` : `<span class="gm-badge">Offline</span>`}
            ${u.banned ? `<span class="gm-badge red">Banned s/d ${fmtDate(u.banUntil)}</span>` : ""}
            ${u.muted ? `<span class="gm-badge amber">Muted s/d ${fmtDate(u.muteUntil)}</span>` : ""}
          </div>
        </div>
      </div>
      <button type="button" class="gm-btn gm-btn-sm" id="pm-close">&times; Tutup</button>
    </div>
    <div class="gm-modal-body">
      <div class="gm-tabs">
        <button type="button" class="gm-tab-btn ${pm.tab === "profile" ? "active" : ""}" data-tab="profile">Profil, Role &amp; Rank</button>
        <button type="button" class="gm-tab-btn ${pm.tab === "items" ? "active" : ""}" data-tab="items">Inventori &amp; Kirim Item (${pm.items.length})</button>
        <button type="button" class="gm-tab-btn ${pm.tab === "mod" ? "active" : ""}" data-tab="mod">Moderasi &amp; Keamanan</button>
      </div>
      <div id="pm-tab-body"></div>
    </div>`;

  modal.querySelector("#pm-close").onclick = () => { state.playerModal = null; render(); };
  modal.querySelectorAll("[data-tab]").forEach((b) => {
    b.onclick = () => { pm.tab = b.dataset.tab; render(); };
  });

  const tb = modal.querySelector("#pm-tab-body");
  if (pm.tab === "profile") {
    const rankOpts = Array.from({ length: 60 }, (_, i) => `<option value="${i}" ${u.rank === i ? "selected" : ""}>${i} - ${esc(rankName(i))}</option>`).join("");
    tb.innerHTML = `
      <form id="pm-prof-form" style="display:flex;flex-direction:column;gap:14px;">
        <div class="gm-form-grid">
          <div class="gm-field">
            <label class="gm-label" for="pm-nick">Nickname</label>
            <input class="gm-input" id="pm-nick" value="${esc(u.nickname)}" ${!isAdmin() ? "disabled" : ""} />
          </div>
          <div class="gm-field">
            <label class="gm-label" for="pm-role">Role / Hak Akses</label>
            <select class="gm-select" id="pm-role" ${!isAdmin() ? "disabled" : ""}>
              <option value="0" ${u.accessLevel === 0 ? "selected" : ""}>0 - Normal Player</option>
              <option value="50" ${u.accessLevel === 50 ? "selected" : ""}>50 - Moderator</option>
              <option value="100" ${u.accessLevel >= 100 ? "selected" : ""}>100 - Admin / GameMaster</option>
            </select>
          </div>
          <div class="gm-field">
            <label class="gm-label" for="pm-rank">Pangkat (Rank 0–59)</label>
            <select class="gm-select" id="pm-rank" ${!isAdmin() ? "disabled" : ""}>${rankOpts}</select>
          </div>
          <div class="gm-field">
            <label class="gm-label" for="pm-exp">Experience (EXP)</label>
            <input class="gm-input" type="number" id="pm-exp" value="${u.experience}" ${!isAdmin() ? "disabled" : ""} />
          </div>
          <div class="gm-field">
            <label class="gm-label" for="pm-gold">Gold (Point)</label>
            <input class="gm-input" type="number" id="pm-gold" value="${u.gold}" ${!isAdmin() ? "disabled" : ""} />
          </div>
          <div class="gm-field">
            <label class="gm-label" for="pm-cash">Cash</label>
            <input class="gm-input" type="number" id="pm-cash" value="${u.cash}" ${!isAdmin() ? "disabled" : ""} />
          </div>
          <div class="gm-field">
            <label class="gm-label" for="pm-vip">VIP Tier</label>
            <select class="gm-select" id="pm-vip" ${!isAdmin() ? "disabled" : ""}>
              <option value="0" ${u.vipTier === 0 ? "selected" : ""}>0 - Reguler</option>
              <option value="1" ${u.vipTier === 1 ? "selected" : ""}>1 - VIP Silver</option>
              <option value="2" ${u.vipTier >= 2 ? "selected" : ""}>2 - VIP Gold</option>
            </select>
          </div>
          <div class="gm-field">
            <label class="gm-label" for="pm-pw">Reset Kata Sandi (opsional)</label>
            <input class="gm-input" type="password" id="pm-pw" placeholder="Kosongkan jika tidak ganti..." ${!isAdmin() ? "disabled" : ""} />
          </div>
        </div>

        <div class="gm-form-grid">
          <div class="gm-field"><label class="gm-label" for="pm-rib">Ribbon (Bros)</label><input class="gm-input" type="number" id="pm-rib" value="${u.ribbon}" ${!isAdmin() ? "disabled" : ""} /></div>
          <div class="gm-field"><label class="gm-label" for="pm-ens">Ensign (Insignia)</label><input class="gm-input" type="number" id="pm-ens" value="${u.ensign}" ${!isAdmin() ? "disabled" : ""} /></div>
          <div class="gm-field"><label class="gm-label" for="pm-med">Medal</label><input class="gm-input" type="number" id="pm-med" value="${u.medal}" ${!isAdmin() ? "disabled" : ""} /></div>
          <div class="gm-field"><label class="gm-label" for="pm-mas">Master Medal</label><input class="gm-input" type="number" id="pm-mas" value="${u.master}" ${!isAdmin() ? "disabled" : ""} /></div>
        </div>

        ${isAdmin() ? `
          <label class="gm-checkbox-card">
            <input type="checkbox" id="pm-alltitles" />
            <span><strong>Buka Semua 44 Gelar + 3 Slot Gelar</strong> <span style="color:var(--muted);">(Saat ini terbuka: ${u.unlockedTitles}/44 Gelar, ${u.titleSlots} Slot)</span></span>
          </label>
          <div style="display:flex;justify-content:flex-end;gap:10px;">
            <button type="submit" class="gm-btn gm-btn-primary">Simpan Perubahan Akun</button>
          </div>` : `<div style="color:var(--muted);">Mode Moderator: perubahan data akun dan role hanya tersedia untuk Admin (level 100).</div>`}
      </form>`;

    tb.querySelector("#pm-prof-form").onsubmit = async (e) => {
      e.preventDefault();
      if (!isAdmin()) return;
      try {
        const res = await api(`/api/gm/players/${u.playerId}`, {
          method: "PUT",
          body: {
            nickname: tb.querySelector("#pm-nick").value.trim(),
            accessLevel: Number(tb.querySelector("#pm-role").value),
            rank: Number(tb.querySelector("#pm-rank").value),
            experience: Number(tb.querySelector("#pm-exp").value),
            gold: Number(tb.querySelector("#pm-gold").value),
            cash: Number(tb.querySelector("#pm-cash").value),
            vipTier: Number(tb.querySelector("#pm-vip").value),
            ribbon: Number(tb.querySelector("#pm-rib").value),
            ensign: Number(tb.querySelector("#pm-ens").value),
            medal: Number(tb.querySelector("#pm-med").value),
            master: Number(tb.querySelector("#pm-mas").value),
            unlockAllTitles: tb.querySelector("#pm-alltitles").checked,
            newPassword: tb.querySelector("#pm-pw").value || null,
          },
        });
        notify(res.message);
        await openPlayerModal(u.playerId, "profile");
        void loadPageData("players");
      } catch (err) {
        notify(err.message, true);
      }
    };
  } else if (pm.tab === "items") {
    const gId = Math.trunc(Number(pm.grant.itemId) || 0);
    const invItems = [...pm.items].sort((a, b) => {
      const cmp = cmpText(a.name, b.name);
      return cmp !== 0 ? cmp : a.objectId - b.objectId;
    });
    tb.innerHTML = `
      ${isAdmin() ? `
        <div class="gm-card" style="background:var(--card-alt);">
          <h3 class="gm-card-title">Kirim / Tambah Item ke Tas Pemain</h3>
          <div class="gm-field">
            <label class="gm-label" for="pm-item-q">Cari dari Katalog Shop (opsional, untuk isi otomatis Item ID)</label>
            <input class="gm-input" id="pm-item-q" value="${esc(pm.itemSearch)}" placeholder="Ketik nama senjata / item, misal P90, AUG, Kriss, Hide..." />
          </div>
          <div id="pm-item-suggest"></div>
          <div class="gm-item-preview-banner" id="pm-grant-preview">
            ${itemThumbHtml(gId, 148, 56, { id: "pm-grant-thumb" })}
            <div class="gm-item-meta">
              <div style="font-weight:800;font-size:15px;color:#fff;" id="pm-grant-prev-name">${esc(pm.grant.name || (gId ? `Item #${gId}` : "Belum ada item dipilih"))}</div>
              <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;font-size:13px;color:var(--muted);">
                <span>ID: <code id="pm-grant-prev-id">${gId || "-"}</code></span>
                <span class="gm-badge cyan" id="pm-grant-prev-cls">${esc(itemClassLabel(gId))}</span>
                <span id="pm-grant-prev-ico" data-item-status-for="${gId}">${itemStatusBadgeHtml(gId)}</span>
              </div>
            </div>
          </div>
          <form id="pm-grant-form" class="gm-form-grid" style="align-items:flex-end;">
            <div class="gm-field">
              <label class="gm-label" for="pm-g-id">Item ID</label>
              <input class="gm-input" type="number" id="pm-g-id" value="${esc(pm.grant.itemId)}" placeholder="Misal: 104078" required />
            </div>
            <div class="gm-field">
              <label class="gm-label" for="pm-g-name">Nama Item</label>
              <input class="gm-input" id="pm-g-name" value="${esc(pm.grant.name)}" placeholder="Otomatis dari Shop jika kosong" />
            </div>
            <div class="gm-field">
              <label class="gm-label" for="pm-g-eq">Tipe Kepemilikan</label>
              <select class="gm-select" id="pm-g-eq">
                <option value="1" ${pm.grant.equip === "1" ? "selected" : ""}>Durasi (Hari)</option>
                <option value="3" ${pm.grant.equip === "3" ? "selected" : ""}>Permanen</option>
              </select>
            </div>
            <div class="gm-field">
              <label class="gm-label" for="pm-g-days">Durasi (Hari)</label>
              <input class="gm-input" type="number" min="1" id="pm-g-days" value="${esc(pm.grant.days)}" ${pm.grant.equip === "3" ? "disabled" : ""} />
            </div>
            <button type="submit" class="gm-btn gm-btn-primary">+ Kirim ke Tas</button>
          </form>
        </div>` : ""}

      <div class="gm-table-wrap">
        <table class="gm-table">
          <thead>
            <tr>
              <th>Gambar</th>
              <th class="gm-sticky">Nama Item</th>
              <th class="num">Object ID</th>
              <th class="num">Item ID</th>
              <th>Status Kepemilikan</th>
              <th class="num">Count / Nilai</th>
              ${isAdmin() ? `<th class="num">Aksi</th>` : ""}
            </tr>
          </thead>
          <tbody>
            ${invItems.length ? invItems.map((it) => `
              <tr>
                <td>${itemThumbHtml(it.itemId, 104, 40)}</td>
                <td class="gm-sticky"><strong>${esc(it.name)}</strong></td>
                <td class="num">${it.objectId}</td>
                <td class="num"><code>${it.itemId}</code></td>
                <td>${it.equip === 3 ? `<span class="gm-badge green">Permanen</span>` : it.equip === 2 ? `<span class="gm-badge cyan">Aktif (Durasi)</span>` : `<span class="gm-badge amber">Belum Dipakai / Qty</span>`}</td>
                <td class="num">${fmt(it.count)}</td>
                ${isAdmin() ? `<td class="num"><button type="button" class="gm-btn gm-btn-danger gm-btn-sm" data-del-item="${it.objectId}">Hapus</button></td>` : ""}
              </tr>`).join("") : `<tr><td colspan="${isAdmin() ? 7 : 6}" style="text-align:center;padding:24px;color:var(--muted);">Belum ada item di inventori pemain.</td></tr>`}
          </tbody>
        </table>
      </div>`;

    if (isAdmin()) {
      const qInp = tb.querySelector("#pm-item-q");
      const sugBox = tb.querySelector("#pm-item-suggest");
      const gIdInp = tb.querySelector("#pm-g-id");
      const gNameInp = tb.querySelector("#pm-g-name");
      const refreshGrantPreview = () => {
        pm.grant.itemId = gIdInp.value;
        pm.grant.name = gNameInp.value;
        updateLiveItemPreview(tb, "pm-grant", gIdInp.value, gNameInp.value, "Belum ada item dipilih");
      };
      gIdInp.oninput = refreshGrantPreview;
      gNameInp.oninput = refreshGrantPreview;

      const paintSuggest = () => {
        if (!pm.itemResults.length) { sugBox.innerHTML = ""; return; }
        sugBox.innerHTML = `<div class="gm-suggest">${pm.itemResults.map((x) => `
          <button type="button" class="gm-suggest-row" data-pick-id="${x.itemId}" data-pick-name="${esc(x.itemName)}">
            <span class="gm-suggest-left">
              ${itemThumbHtml(x.itemId, 92, 36)}
              <span>
                <strong style="display:block;">${esc(x.itemName)}</strong>
                <span style="font-size:12px;color:var(--muted);">${esc(itemClassLabel(x.itemId))}</span>
              </span>
            </span>
            <code style="color:var(--accent-hover);">${x.itemId}</code>
          </button>`).join("")}</div>`;
        sugBox.querySelectorAll("[data-pick-id]").forEach((row) => {
          row.onclick = () => {
            pm.grant.itemId = row.dataset.pickId;
            pm.grant.name = row.dataset.pickName;
            gIdInp.value = pm.grant.itemId;
            gNameInp.value = pm.grant.name;
            pm.itemResults = [];
            paintSuggest();
            refreshGrantPreview();
          };
        });
      };
      paintSuggest();

      let searchTimer = 0;
      qInp.oninput = () => {
        pm.itemSearch = qInp.value;
        clearTimeout(searchTimer);
        if (!pm.itemSearch.trim()) { pm.itemResults = []; paintSuggest(); return; }
        searchTimer = setTimeout(async () => {
          try {
            const res = await api(`/api/gm/shop?q=${encodeURIComponent(pm.itemSearch.trim())}&limit=10`);
            pm.itemResults = res.items || [];
            paintSuggest();
          } catch {}
        }, 200);
      };

      const eqSel = tb.querySelector("#pm-g-eq");
      const daysInp = tb.querySelector("#pm-g-days");
      eqSel.onchange = () => { pm.grant.equip = eqSel.value; daysInp.disabled = eqSel.value === "3"; };

      tb.querySelector("#pm-grant-form").onsubmit = async (e) => {
        e.preventDefault();
        try {
          const r = await api(`/api/gm/players/${u.playerId}/items`, {
            method: "POST",
            body: {
              itemId: Number(tb.querySelector("#pm-g-id").value),
              name: tb.querySelector("#pm-g-name").value.trim(),
              equip: Number(eqSel.value),
              days: Number(daysInp.value) || 7,
            },
          });
          notify(r.message);
          await openPlayerModal(u.playerId, "items");
        } catch (err) {
          notify(err.message, true);
        }
      };

      tb.querySelectorAll("[data-del-item]").forEach((b) => {
        b.onclick = async () => {
          if (!confirm("Hapus item ini dari inventori pemain?")) return;
          try {
            const r = await api(`/api/gm/players/${u.playerId}/items/${b.dataset.delItem}`, { method: "DELETE" });
            notify(r.message);
            await openPlayerModal(u.playerId, "items");
          } catch (err) {
            notify(err.message, true);
          }
        };
      });
    }
  } else {
    tb.innerHTML = `
      <div class="gm-two-col">
        <div class="gm-card" style="background:var(--card-alt);">
          <h3 class="gm-card-title">Kick &amp; Chat Mute</h3>
          <div style="display:flex;gap:10px;flex-wrap:wrap;">
            <button type="button" class="gm-btn gm-btn-warn" id="pm-kick">Kick dari Server</button>
            <button type="button" class="gm-btn" id="pm-unmute">Cabut Mute</button>
          </div>
          <form id="pm-mute-form" style="display:flex;gap:10px;align-items:flex-end;flex-wrap:wrap;">
            <div class="gm-field" style="width:130px;">
              <label class="gm-label" for="pm-mute-min">Durasi Mute (Menit)</label>
              <input class="gm-input" type="number" min="1" id="pm-mute-min" value="30" />
            </div>
            <div class="gm-field" style="flex:1;min-width:150px;">
              <label class="gm-label" for="pm-mute-rsn">Alasan Mute</label>
              <input class="gm-input" id="pm-mute-rsn" placeholder="Misal: Spam / Toxic" />
            </div>
            <button type="submit" class="gm-btn gm-btn-warn">Mute Chat</button>
          </form>
        </div>

        <div class="gm-card" style="background:var(--card-alt);">
          <h3 class="gm-card-title">Ban / Unban Akun</h3>
          <form id="pm-ban-form" style="display:flex;flex-direction:column;gap:12px;">
            <div class="gm-form-grid">
              <div class="gm-field">
                <label class="gm-label" for="pm-ban-days">Durasi Ban (Hari, 0 = Permanen)</label>
                <input class="gm-input" type="number" min="0" id="pm-ban-days" value="7" />
              </div>
              <div class="gm-field">
                <label class="gm-label" for="pm-ban-rsn">Alasan Ban</label>
                <input class="gm-input" id="pm-ban-rsn" placeholder="Misal: Cheat / Abuse" />
              </div>
            </div>
            <label class="gm-checkbox-card" style="font-size:14px;">
              <input type="checkbox" id="pm-ban-device" checked />
              <span><strong>Sekaligus Ban Device</strong> (blokir pembuatan akun baru dari perangkat ini)</span>
            </label>
            <div style="display:flex;gap:10px;flex-wrap:wrap;">
              <button type="button" class="gm-btn" id="pm-unban">Cabut Ban</button>
              <button type="submit" class="gm-btn gm-btn-danger">Eksekusi Ban</button>
            </div>
          </form>
        </div>
      </div>

      <div class="gm-card" style="background:var(--card-alt);">
        <h3 class="gm-card-title">Perangkat Terdaftar (Device ID &amp; IP)</h3>
        <div class="gm-table-wrap">
          <table class="gm-table">
            <thead><tr><th class="gm-sticky">Device ID</th><th>Alamat IP</th><th>Terakhir Login</th></tr></thead>
            <tbody>
              ${(pm.devices || []).length ? pm.devices.map((d) => `
                <tr>
                  <td class="gm-sticky"><code>${esc(d.deviceId)}</code></td>
                  <td class="tabular">${esc(d.ipAddress || "-")}</td>
                  <td style="font-size:13px;color:var(--muted);">${fmtDate(d.lastSeen)}</td>
                </tr>`).join("") : `<tr><td colspan="3" style="text-align:center;padding:24px;color:var(--muted);">Belum ada riwayat perangkat tercatat.</td></tr>`}
            </tbody>
          </table>
        </div>
      </div>

      ${isAdmin() ? `
        <div class="gm-card" style="border-color:rgba(239,68,68,0.45);">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap;">
            <div>
              <strong style="color:#FCA5A5;">Zona Berbahaya — Hapus Akun Permanen</strong>
              <div style="font-size:13px;color:var(--muted);">Menghapus akun beserta seluruh item dan karakter dari database.</div>
            </div>
            <button type="button" class="gm-btn gm-btn-danger" id="pm-del-acc">Hapus Akun Ini</button>
          </div>
        </div>` : ""}`;

    tb.querySelector("#pm-kick").onclick = async () => {
      try { notify((await api(`/api/gm/players/${u.playerId}/kick`, { method: "POST" })).message); }
      catch (err) { notify(err.message, true); }
    };
    tb.querySelector("#pm-unmute").onclick = async () => {
      try {
        notify((await api(`/api/gm/players/${u.playerId}/mute`, { method: "POST", body: { minutes: 0 } })).message);
        await openPlayerModal(u.playerId, "mod");
      } catch (err) { notify(err.message, true); }
    };
    tb.querySelector("#pm-mute-form").onsubmit = async (e) => {
      e.preventDefault();
      try {
        const r = await api(`/api/gm/players/${u.playerId}/mute`, {
          method: "POST",
          body: {
            minutes: Number(tb.querySelector("#pm-mute-min").value) || 30,
            reason: tb.querySelector("#pm-mute-rsn").value,
          },
        });
        notify(r.message);
        await openPlayerModal(u.playerId, "mod");
      } catch (err) { notify(err.message, true); }
    };
    tb.querySelector("#pm-ban-form").onsubmit = async (e) => {
      e.preventDefault();
      if (!confirm(`Yakin ingin mem-ban akun ${u.nickname}?`)) return;
      try {
        const r = await api(`/api/gm/players/${u.playerId}/ban`, {
          method: "POST",
          body: {
            days: Number(tb.querySelector("#pm-ban-days").value),
            reason: tb.querySelector("#pm-ban-rsn").value,
            banDevice: !!tb.querySelector("#pm-ban-device")?.checked,
          },
        });
        notify(r.message);
        await openPlayerModal(u.playerId, "mod");
        void loadPageData("players");
      } catch (err) { notify(err.message, true); }
    };
    tb.querySelector("#pm-unban").onclick = async () => {
      try {
        notify((await api(`/api/gm/players/${u.playerId}/unban`, { method: "POST" })).message);
        await openPlayerModal(u.playerId, "mod");
        void loadPageData("players");
      } catch (err) { notify(err.message, true); }
    };
    tb.querySelector("#pm-del-acc")?.addEventListener("click", async () => {
      if (!confirm(`PERINGATAN: Hapus akun ${u.nickname} (ID ${u.playerId}) secara permanen?`)) return;
      try {
        notify((await api(`/api/gm/players/${u.playerId}`, { method: "DELETE" })).message);
        state.playerModal = null;
        await loadPageData("players");
      } catch (err) { notify(err.message, true); }
    });
  }

  back.appendChild(modal);
  root.appendChild(back);
}

function renderCreatePlayerModal(root) {
  const back = document.createElement("div");
  back.className = "gm-backdrop";
  back.onclick = (e) => { if (e.target === back) { state.createPlayerOpen = false; render(); } };
  const modal = document.createElement("div");
  modal.className = "gm-modal gm-modal-sm";
  modal.innerHTML = `
    <div class="gm-modal-head"><h3 class="gm-card-title">Buat Akun Pemain / Staf Baru</h3><button type="button" class="gm-btn gm-btn-sm" id="cp-x">&times; Tutup</button></div>
    <form id="cp-form">
      <div class="gm-modal-body">
        <div class="gm-form-grid">
          <div class="gm-field"><label class="gm-label" for="cp-u">Username (3–16)</label><input class="gm-input" id="cp-u" required /></div>
          <div class="gm-field"><label class="gm-label" for="cp-p">Kata Sandi (min 6)</label><input class="gm-input" type="password" id="cp-p" required /></div>
          <div class="gm-field"><label class="gm-label" for="cp-n">Nickname</label><input class="gm-input" id="cp-n" placeholder="Opsional" /></div>
          <div class="gm-field">
            <label class="gm-label" for="cp-role">Role Awal</label>
            <select class="gm-select" id="cp-role">
              <option value="0">0 - Normal</option>
              <option value="50">50 - Moderator</option>
              <option value="100">100 - Admin / GM</option>
            </select>
          </div>
          <div class="gm-field"><label class="gm-label" for="cp-rank">Rank Awal (0–59)</label><input class="gm-input" type="number" min="0" max="59" id="cp-rank" value="0" /></div>
          <div class="gm-field"><label class="gm-label" for="cp-vip">VIP Tier (0–2)</label><input class="gm-input" type="number" min="0" max="2" id="cp-vip" value="0" /></div>
          <div class="gm-field"><label class="gm-label" for="cp-gold">Gold</label><input class="gm-input" type="number" id="cp-gold" value="25000" /></div>
          <div class="gm-field"><label class="gm-label" for="cp-cash">Cash</label><input class="gm-input" type="number" id="cp-cash" value="5000" /></div>
        </div>
      </div>
      <div class="gm-modal-foot">
        <button type="button" class="gm-btn" id="cp-cancel">Batal</button>
        <button type="submit" class="gm-btn gm-btn-primary">Buat Akun</button>
      </div>
    </form>`;
  modal.querySelector("#cp-x").onclick = () => { state.createPlayerOpen = false; render(); };
  modal.querySelector("#cp-cancel").onclick = () => { state.createPlayerOpen = false; render(); };
  modal.querySelector("#cp-form").onsubmit = async (e) => {
    e.preventDefault();
    try {
      const r = await api("/api/gm/players", {
        method: "POST",
        body: {
          username: modal.querySelector("#cp-u").value.trim(),
          password: modal.querySelector("#cp-p").value,
          nickname: modal.querySelector("#cp-n").value.trim(),
          accessLevel: Number(modal.querySelector("#cp-role").value),
          rank: Number(modal.querySelector("#cp-rank").value) || 0,
          vipTier: Number(modal.querySelector("#cp-vip").value) || 0,
          gold: Number(modal.querySelector("#cp-gold").value) || 0,
          cash: Number(modal.querySelector("#cp-cash").value) || 0,
        },
      });
      state.createPlayerOpen = false;
      notify(r.message);
      await loadPageData("players");
    } catch (err) { notify(err.message, true); }
  };
  back.appendChild(modal);
  root.appendChild(back);
}

function renderShop(main) {
  const s = state.shop;

  main.innerHTML = `
    <div class="gm-section-head">
      <div>
        <h1 class="gm-section-title">Kontrol Katalog Shop</h1>
        <div class="gm-section-sub">Cari langsung, urutkan A–Z, nyalakan/matikan item 1-klik, dan sinkronkan langsung ke server game</div>
      </div>
      <div style="display:flex;gap:10px;flex-wrap:wrap;">
        <button type="button" class="gm-btn" id="sh-refresh">&#8635; Muat Ulang Data</button>
        ${isAdmin() ? `
          <button type="button" class="gm-btn" id="sh-reload">&#9889; Reload Live ke Game</button>
          <button type="button" class="gm-btn gm-btn-primary" id="sh-new">+ Tambah Item Shop</button>
        ` : ""}
      </div>
    </div>

    <div class="gm-card">
      <div class="gm-shop-scope-row">
        <div class="gm-view-toggle" role="group" aria-label="Cakupan item">
          <button type="button" class="gm-view-btn ${s.scope === "supported" ? "active" : ""}" data-sh-scope="supported">Siap In-Game (Ada Aset)</button>
          <button type="button" class="gm-view-btn ${s.scope === "all" ? "active" : ""}" data-sh-scope="all">Semua DB (Termasuk Belum Porting)</button>
        </div>
        <div class="gm-view-toggle" role="group" aria-label="Tampilan katalog">
          <button type="button" class="gm-view-btn ${s.view === "grid" ? "active" : ""}" data-sh-view="grid">Tampilan Kartu</button>
          <button type="button" class="gm-view-btn ${s.view === "table" ? "active" : ""}" data-sh-view="table">Tampilan Tabel</button>
        </div>
      </div>

      <div class="gm-toolbar">
        <div class="gm-filter-group">
          <div class="gm-field" style="flex:1.4;min-width:210px;">
            <label class="gm-label" for="sh-q">Cari Item (Nama / ID)</label>
            <input class="gm-input" id="sh-q" value="${esc(s.q)}" placeholder="Ketik nama senjata, kupon, atau ID (misal: AUG, Glacier, 104078)..." />
          </div>
          <div class="gm-field" style="min-width:165px;">
            <label class="gm-label" for="sh-status">Status Item</label>
            <select class="gm-select" id="sh-status">
              <option value="all" ${s.status === "all" ? "selected" : ""}>Semua Status</option>
              <option value="active" ${s.status === "active" ? "selected" : ""}>Aktif di Game (ON &amp; Valid)</option>
              <option value="on" ${s.status === "on" ? "selected" : ""}>Semua ON</option>
              <option value="off" ${s.status === "off" ? "selected" : ""}>Nonaktif (OFF)</option>
              <option value="no_price" ${s.status === "no_price" ? "selected" : ""}>ON &middot; Harga Kosong</option>
              <option value="unported" ${s.status === "unported" ? "selected" : ""}>ON &middot; Belum Support Aset</option>
            </select>
          </div>
          <div class="gm-field" style="min-width:140px;">
            <label class="gm-label" for="sh-curr">Mata Uang</label>
            <select class="gm-select" id="sh-curr">
              <option value="all" ${s.currency === "all" ? "selected" : ""}>Semua</option>
              <option value="gold" ${s.currency === "gold" ? "selected" : ""}>Ada Gold</option>
              <option value="cash" ${s.currency === "cash" ? "selected" : ""}>Ada Cash</option>
            </select>
          </div>
          <div class="gm-field" style="min-width:140px;">
            <label class="gm-label" for="sh-tag">Tag Toko</label>
            <select class="gm-select" id="sh-tag">
              <option value="all" ${s.tag === "all" ? "selected" : ""}>Semua Tag</option>
              ${Object.entries(SHOP_TAGS).map(([k, v]) => `<option value="${k}" ${String(s.tag) === k ? "selected" : ""}>${esc(v)}</option>`).join("")}
            </select>
          </div>
          <div class="gm-field" style="min-width:160px;">
            <label class="gm-label" for="sh-sort">Urutkan</label>
            <select class="gm-select" id="sh-sort">
              <option value="name-asc" ${s.sort === "name-asc" ? "selected" : ""}>Nama A–Z</option>
              <option value="name-desc" ${s.sort === "name-desc" ? "selected" : ""}>Nama Z–A</option>
              <option value="on-first" ${s.sort === "on-first" ? "selected" : ""}>Aktif (ON) Dulu</option>
              <option value="off-first" ${s.sort === "off-first" ? "selected" : ""}>Nonaktif (OFF) Dulu</option>
              <option value="id-asc" ${s.sort === "id-asc" ? "selected" : ""}>Item ID Terkecil</option>
              <option value="price-asc" ${s.sort === "price-asc" ? "selected" : ""}>Harga Termurah</option>
              <option value="price-desc" ${s.sort === "price-desc" ? "selected" : ""}>Harga Termahal</option>
            </select>
          </div>
          <button type="button" class="gm-btn" id="sh-reset">Reset</button>
        </div>
      </div>

      <div id="sh-dynamic"></div>
    </div>`;

  const dyn = main.querySelector("#sh-dynamic");
  const qInp = main.querySelector("#sh-q");
  const statusSel = main.querySelector("#sh-status");
  const currSel = main.querySelector("#sh-curr");
  const tagSel = main.querySelector("#sh-tag");
  const sortSel = main.querySelector("#sh-sort");
  const resetBtn = main.querySelector("#sh-reset");

  const enrichItems = () => s.all.map((it) => {
    const cls = classifyShopItem(it);
    const parsed = parseShopVariants(it);
    const supported = isItemInGameSupported(it);
    const displayName = resolveDisplayName(it);
    const live = itemLiveStatus(it, parsed, supported);
    return { raw: it, key: shopKey(it), cls, parsed, supported, displayName, live };
  });

  const renderVariantLinesHtml = (parsed) => {
    if (!parsed.variants.length) {
      return `<div class="gm-variant-row"><span class="gm-variant-dur">Belum ada varian harga</span></div>`;
    }
    return parsed.variants.map((v) => {
      const prices = [];
      if (v.gold > 1) prices.push(`<span style="color:var(--gold);font-weight:700;">${fmt(v.gold)} Gold</span>`);
      if (v.cash > 1) prices.push(`<span style="color:var(--accent-hover);font-weight:700;">${fmt(v.cash)} Cash</span>`);
      if (!prices.length) prices.push(`<span style="color:var(--dim);">Harga 0 (Tidak Dijual)</span>`);
      return `
        <div class="gm-variant-row">
          <span class="gm-variant-dur">${esc(v.label)}</span>
          <span class="gm-variant-prices">${prices.join("")}</span>
        </div>`;
    }).join("");
  };

  const renderSwitchHtml = (entry) => {
    const it = entry.raw;
    const busy = s.togglingKeys.has(entry.key) || s.bulkBusy;
    return `
      <button type="button"
              class="gm-switch ${it.itemVisible ? "on" : ""}"
              data-sh-toggle="${esc(entry.key)}"
              role="switch"
              aria-checked="${it.itemVisible ? "true" : "false"}"
              title="${it.itemVisible ? "Klik untuk matikan (OFF) dari game" : "Klik untuk nyalakan (ON) di game"}"
              ${(!isAdmin() || busy) ? "disabled" : ""}>
        <span class="gm-switch-track"><span class="gm-switch-knob"></span></span>
        <span>${busy ? "..." : (it.itemVisible ? "ON" : "OFF")}</span>
      </button>`;
  };

  const toggleSingleItem = async (entry) => {
    if (!isAdmin() || s.togglingKeys.has(entry.key)) return;
    const it = entry.raw;
    const nextVis = !it.itemVisible;
    s.togglingKeys.add(entry.key);
    paintShopDynamic();
    try {
      const r = await api(`/api/gm/shop/${it.itemId}/visibility`, {
        method: "PATCH",
        body: { itemVisible: nextVis, source: it.source || "shop" },
      });
      it.itemVisible = nextVis;
      if (nextVis && !entry.parsed.hasSellable) {
        notify(`${r.message} Perhatian: harga masih 0/1, klik Edit untuk isi harga agar tampil di game.`);
      } else {
        notify(r.message);
      }
    } catch (err) {
      notify(err.message, true);
    } finally {
      s.togglingKeys.delete(entry.key);
      paintShopDynamic();
    }
  };

  const bulkToggle = async (targetVisible, rows) => {
    if (!isAdmin() || s.bulkBusy) return;
    const picked = rows.filter((e) => s.selectedKeys.has(e.key));
    if (!picked.length) return;
    if (picked.length > 200) {
      notify("Maksimal 200 item per aksi massal.", true);
      return;
    }
    s.bulkBusy = true;
    paintShopDynamic();
    try {
      const r = await api("/api/gm/shop/bulk-visibility", {
        method: "POST",
        body: {
          itemVisible: targetVisible,
          items: picked.map((e) => ({ itemId: e.raw.itemId, source: e.raw.source || "shop" })),
        },
      });
      for (const e of picked) e.raw.itemVisible = targetVisible;
      s.selectedKeys.clear();
      notify(r.message);
    } catch (err) {
      notify(err.message, true);
    } finally {
      s.bulkBusy = false;
      paintShopDynamic();
    }
  };

  const paintShopDynamic = () => {
    main.querySelectorAll("[data-sh-scope]").forEach((b) => b.classList.toggle("active", b.dataset.shScope === s.scope));
    main.querySelectorAll("[data-sh-view]").forEach((b) => b.classList.toggle("active", b.dataset.shView === s.view));
    const hasFilter = Boolean(s.q || s.cat !== "all" || s.sub !== "all" || s.status !== "all" || s.currency !== "all" || s.tag !== "all" || s.scope !== "supported" || s.sort !== "name-asc");
    resetBtn.style.display = hasFilter ? "" : "none";

    if (!s.loaded && s.loading) {
      dyn.innerHTML = `<div style="padding:36px;text-align:center;color:var(--muted);">Memuat katalog shop...</div>`;
      return;
    }

    const enriched = enrichItems();
    const scoped = s.scope === "supported" ? enriched.filter((e) => e.supported) : enriched;

    const catCounts = {};
    for (const c of SHOP_CATEGORIES) catCounts[c.id] = { total: 0, on: 0 };
    for (const e of scoped) {
      catCounts.all.total++;
      if (e.raw.itemVisible) catCounts.all.on++;
      if (catCounts[e.cls.cat]) {
        catCounts[e.cls.cat].total++;
        if (e.raw.itemVisible) catCounts[e.cls.cat].on++;
      }
    }

    const inCategory = s.cat === "all" ? scoped : scoped.filter((e) => e.cls.cat === s.cat);
    const subList = SHOP_SUBCATEGORIES[s.cat] || [];
    const subCounts = { all: inCategory.length };
    for (const e of inCategory) subCounts[e.cls.sub] = (subCounts[e.cls.sub] || 0) + 1;

    const inSub = s.sub === "all" ? inCategory : inCategory.filter((e) => e.cls.sub === s.sub);

    const kpiTotal = inSub.length;
    const kpiActive = inSub.filter((e) => e.live.key === "active").length;
    const kpiOff = inSub.filter((e) => e.live.key === "off").length;
    const kpiWarn = inSub.filter((e) => e.live.key === "no_price" || e.live.key === "unported").length;

    const q = s.q.trim().toLowerCase();
    const filtered = inSub.filter((e) => {
      const it = e.raw;
      if (q) {
        const hay = `${e.displayName} ${it.itemName} ${it.itemId} ${e.cls.subLabel} ${e.cls.catLabel}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      if (s.status === "active" && e.live.key !== "active") return false;
      if (s.status === "on" && !it.itemVisible) return false;
      if (s.status === "off" && it.itemVisible) return false;
      if (s.status === "no_price" && e.live.key !== "no_price") return false;
      if (s.status === "unported" && e.live.key !== "unported") return false;
      if (s.currency === "gold" && !e.parsed.hasGold) return false;
      if (s.currency === "cash" && !e.parsed.hasCash) return false;
      if (s.tag !== "all" && String(it.shopTag) !== String(s.tag)) return false;
      return true;
    });

    filtered.sort((a, b) => {
      if (s.sort === "name-desc") {
        const cmp = cmpText(b.displayName, a.displayName);
        return cmp !== 0 ? cmp : a.raw.itemId - b.raw.itemId;
      }
      if (s.sort === "on-first") {
        if (a.raw.itemVisible !== b.raw.itemVisible) return a.raw.itemVisible ? -1 : 1;
      } else if (s.sort === "off-first") {
        if (a.raw.itemVisible !== b.raw.itemVisible) return a.raw.itemVisible ? 1 : -1;
      } else if (s.sort === "id-asc") {
        return a.raw.itemId - b.raw.itemId;
      } else if (s.sort === "price-asc") {
        if (a.parsed.minPriceSort !== b.parsed.minPriceSort) return a.parsed.minPriceSort - b.parsed.minPriceSort;
      } else if (s.sort === "price-desc") {
        const pa = a.parsed.minPriceSort === Number.MAX_SAFE_INTEGER ? -1 : a.parsed.minPriceSort;
        const pb = b.parsed.minPriceSort === Number.MAX_SAFE_INTEGER ? -1 : b.parsed.minPriceSort;
        if (pa !== pb) return pb - pa;
      }
      const nCmp = cmpText(a.displayName, b.displayName);
      return nCmp !== 0 ? nCmp : a.raw.itemId - b.raw.itemId;
    });

    const totalPages = Math.max(1, Math.ceil(filtered.length / s.pageSize));
    if (s.page > totalPages) s.page = totalPages;
    if (s.page < 1) s.page = 1;
    const startIdx = (s.page - 1) * s.pageSize;
    const pageRows = filtered.slice(startIdx, startIdx + s.pageSize);
    const isGrid = s.view === "grid";
    const selectedOnPage = pageRows.filter((e) => s.selectedKeys.has(e.key)).length;
    const selectedTotal = s.selectedKeys.size;

    dyn.innerHTML = `
      <div class="gm-shop-cat-tabs" role="tablist" aria-label="Kategori Shop">
        ${SHOP_CATEGORIES.map((c) => {
          const cnt = catCounts[c.id] || { total: 0, on: 0 };
          return `
            <button type="button" class="gm-shop-cat-btn ${s.cat === c.id ? "active" : ""}" data-sh-cat="${c.id}">
              <span>${esc(c.label)}</span>
              <span class="gm-shop-cat-count">${fmt(cnt.on)}/${fmt(cnt.total)}</span>
            </button>`;
        }).join("")}
      </div>

      ${subList.length ? `
        <div class="gm-shop-subchips" role="group" aria-label="Sub-kategori">
          ${subList.map(([id, lbl]) => `
            <button type="button" class="gm-shop-chip ${s.sub === id ? "active" : ""}" data-sh-sub="${id}">
              ${esc(lbl)} (${fmt(subCounts[id] || 0)})
            </button>`).join("")}
        </div>` : ""}

      <div class="gm-shop-kpi-strip">
        <button type="button" class="gm-shop-kpi ${s.status === "all" ? "active" : ""}" data-sh-kpi="all">
          <span>Total Kategori Ini</span>
          <strong>${fmt(kpiTotal)}</strong>
        </button>
        <button type="button" class="gm-shop-kpi ${s.status === "active" ? "active" : ""}" data-sh-kpi="active">
          <span>Aktif di Game</span>
          <strong style="color:#4ADE80;">${fmt(kpiActive)}</strong>
        </button>
        <button type="button" class="gm-shop-kpi ${s.status === "off" ? "active" : ""}" data-sh-kpi="off">
          <span>Nonaktif (OFF)</span>
          <strong style="color:#FCA5A5;">${fmt(kpiOff)}</strong>
        </button>
        <button type="button" class="gm-shop-kpi ${s.status === "no_price" ? "active" : ""}" data-sh-kpi="no_price">
          <span>ON &middot; Harga 0 / Belum Aset</span>
          <strong style="color:#FCD34D;">${fmt(kpiWarn)}</strong>
        </button>
      </div>

      ${isAdmin() && selectedTotal > 0 ? `
        <div class="gm-shop-bulk-bar">
          <div style="font-weight:800;color:#fff;">
            ${fmt(selectedTotal)} item dipilih
            ${pageRows.length > 0 && selectedOnPage < pageRows.length ? ` &middot; <button type="button" class="gm-btn gm-btn-sm" id="sh-sel-page" style="margin-left:6px;">Pilih Semua di Halaman (${pageRows.length})</button>` : ""}
          </div>
          <div style="display:flex;gap:8px;flex-wrap:wrap;">
            <button type="button" class="gm-btn gm-btn-sm" id="sh-bulk-clear" ${s.bulkBusy ? "disabled" : ""}>Batal Pilih</button>
            <button type="button" class="gm-btn gm-btn-sm gm-btn-danger" id="sh-bulk-off" ${s.bulkBusy ? "disabled" : ""}>Matikan Terpilih (OFF)</button>
            <button type="button" class="gm-btn gm-btn-sm gm-btn-primary" id="sh-bulk-on" ${s.bulkBusy ? "disabled" : ""}>Nyalakan Terpilih (ON)</button>
          </div>
        </div>` : (isAdmin() && pageRows.length ? `
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;font-size:13px;color:var(--muted);">
          <span>Menampilkan <strong>${fmt(pageRows.length)}</strong> dari <strong>${fmt(filtered.length)}</strong> item yang cocok</span>
          <button type="button" class="gm-btn gm-btn-sm" id="sh-sel-page">Pilih Semua di Halaman (${pageRows.length})</button>
        </div>` : "")}

      ${isGrid ? `
        <div class="gm-shop-grid">
          ${pageRows.length ? pageRows.map((e) => {
            const it = e.raw;
            const checked = s.selectedKeys.has(e.key);
            return `
              <div class="gm-shop-card ${e.live.cardClass} ${checked ? "selected" : ""}">
                <div class="gm-shop-card-top">
                  ${isAdmin() ? `<input type="checkbox" class="gm-shop-check" data-sh-check="${esc(e.key)}" ${checked ? "checked" : ""} aria-label="Pilih ${esc(e.displayName)}" />` : `<span></span>`}
                  ${renderSwitchHtml(e)}
                </div>
                <div class="gm-shop-card-thumb">
                  ${itemThumbHtml(it.itemId, 196, 70, { extraClass: isAdmin() ? "clickable" : "", attrs: isAdmin() ? `data-sh-edit="${esc(e.key)}"` : "" })}
                </div>
                <div class="gm-shop-card-meta">
                  <div style="font-weight:800;font-size:15px;color:#fff;word-break:break-word;">${esc(e.displayName)}</div>
                  <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap;font-size:13px;color:var(--muted);">
                    <code>${it.itemId}</code>
                    <span>&middot;</span>
                    <span>${esc(e.cls.subLabel)}</span>
                    ${it.source === "effect" ? `<span class="gm-badge cyan">Kupon Efek</span>` : ""}
                  </div>
                  <div style="display:flex;gap:6px;flex-wrap:wrap;">
                    <span class="gm-badge ${e.live.badgeClass}">${esc(e.live.label)}</span>
                    <span class="gm-badge">${esc(SHOP_TAGS[it.shopTag] || `Tag ${it.shopTag}`)}</span>
                    ${it.discountPercent > 0 ? `<span class="gm-badge amber">-${it.discountPercent}%</span>` : ""}
                  </div>
                  <div class="gm-variant-list">${renderVariantLinesHtml(e.parsed)}</div>
                </div>
                ${isAdmin() ? `<button type="button" class="gm-btn gm-btn-sm" data-sh-edit="${esc(e.key)}">Edit Harga &amp; Detail</button>` : ""}
              </div>`;
          }).join("") : `<div style="grid-column:1/-1;text-align:center;padding:28px;color:var(--muted);">Tidak ada item shop yang cocok dengan filter ini.</div>`}
        </div>
      ` : `
        <div class="gm-table-wrap">
          <table class="gm-table">
            <thead>
              <tr>
                ${isAdmin() ? `<th style="width:44px;"><input type="checkbox" class="gm-shop-check" id="sh-check-all-tbl" ${pageRows.length && selectedOnPage === pageRows.length ? "checked" : ""} aria-label="Pilih semua di halaman" /></th>` : ""}
                <th>Gambar</th>
                <th class="gm-sticky">Item &amp; Kategori</th>
                <th>Varian &amp; Harga</th>
                <th>Tag</th>
                <th>Status Game</th>
                <th>ON / OFF</th>
                ${isAdmin() ? `<th class="num">Aksi</th>` : ""}
              </tr>
            </thead>
            <tbody>
              ${pageRows.length ? pageRows.map((e) => {
                const it = e.raw;
                const checked = s.selectedKeys.has(e.key);
                return `
                  <tr>
                    ${isAdmin() ? `<td><input type="checkbox" class="gm-shop-check" data-sh-check="${esc(e.key)}" ${checked ? "checked" : ""} aria-label="Pilih ${esc(e.displayName)}" /></td>` : ""}
                    <td>${itemThumbHtml(it.itemId, 118, 46, { extraClass: isAdmin() ? "clickable" : "", attrs: isAdmin() ? `data-sh-edit="${esc(e.key)}"` : "" })}</td>
                    <td class="gm-sticky">
                      <div style="font-weight:800;color:#fff;">${esc(e.displayName)}</div>
                      <div style="font-size:13px;color:var(--muted);display:flex;gap:6px;align-items:center;flex-wrap:wrap;margin-top:2px;">
                        <code>${it.itemId}</code>
                        <span>&middot;</span>
                        <span>${esc(e.cls.catLabel)} &rsaquo; ${esc(e.cls.subLabel)}</span>
                        ${it.source === "effect" ? `<span class="gm-badge cyan">Kupon Efek</span>` : ""}
                      </div>
                    </td>
                    <td style="min-width:210px;"><div class="gm-variant-list">${renderVariantLinesHtml(e.parsed)}</div></td>
                    <td>
                      <span class="gm-badge">${esc(SHOP_TAGS[it.shopTag] || `Tag ${it.shopTag}`)}</span>
                      ${it.discountPercent > 0 ? `<span class="gm-badge amber">-${it.discountPercent}%</span>` : ""}
                    </td>
                    <td><span class="gm-badge ${e.live.badgeClass}">${esc(e.live.label)}</span></td>
                    <td>${renderSwitchHtml(e)}</td>
                    ${isAdmin() ? `<td class="num"><button type="button" class="gm-btn gm-btn-sm" data-sh-edit="${esc(e.key)}">Edit</button></td>` : ""}
                  </tr>`;
              }).join("") : `<tr><td colspan="${isAdmin() ? 8 : 6}" style="text-align:center;padding:28px;color:var(--muted);">Tidak ada item shop yang cocok dengan filter ini.</td></tr>`}
            </tbody>
          </table>
        </div>
      `}

      <div class="gm-pagination" style="margin-top:14px;">
        <span>Menampilkan <strong>${fmt(pageRows.length)}</strong> dari <strong>${fmt(filtered.length)}</strong> item &middot; Halaman ${s.page} dari ${totalPages}</span>
        <div style="display:flex;gap:8px;">
          <button type="button" class="gm-btn gm-btn-sm" id="sh-prev" ${s.page <= 1 ? "disabled" : ""}>&lsaquo; Sebelumnya</button>
          <button type="button" class="gm-btn gm-btn-sm" id="sh-next" ${s.page >= totalPages ? "disabled" : ""}>Berikutnya &rsaquo;</button>
        </div>
      </div>`;

    const byKey = new Map(pageRows.map((e) => [e.key, e]));

    dyn.querySelectorAll("[data-sh-cat]").forEach((b) => {
      b.onclick = () => {
        s.cat = b.dataset.shCat;
        s.sub = "all";
        s.page = 1;
        paintShopDynamic();
      };
    });
    dyn.querySelectorAll("[data-sh-sub]").forEach((b) => {
      b.onclick = () => {
        s.sub = b.dataset.shSub;
        s.page = 1;
        paintShopDynamic();
      };
    });
    dyn.querySelectorAll("[data-sh-kpi]").forEach((b) => {
      b.onclick = () => {
        s.status = b.dataset.shKpi;
        statusSel.value = s.status;
        s.page = 1;
        paintShopDynamic();
      };
    });
    dyn.querySelectorAll("[data-sh-toggle]").forEach((b) => {
      b.onclick = () => {
        const e = byKey.get(b.dataset.shToggle);
        if (e) void toggleSingleItem(e);
      };
    });
    dyn.querySelectorAll("[data-sh-check]").forEach((cb) => {
      cb.onchange = () => {
        if (cb.checked) s.selectedKeys.add(cb.dataset.shCheck);
        else s.selectedKeys.delete(cb.dataset.shCheck);
        paintShopDynamic();
      };
    });
    dyn.querySelector("#sh-check-all-tbl")?.addEventListener("change", (ev) => {
      const checked = ev.target.checked;
      for (const e of pageRows) {
        if (checked) s.selectedKeys.add(e.key);
        else s.selectedKeys.delete(e.key);
      }
      paintShopDynamic();
    });
    dyn.querySelector("#sh-sel-page")?.addEventListener("click", () => {
      for (const e of pageRows) s.selectedKeys.add(e.key);
      paintShopDynamic();
    });
    dyn.querySelector("#sh-bulk-on")?.addEventListener("click", () => void bulkToggle(true, enriched));
    dyn.querySelector("#sh-bulk-off")?.addEventListener("click", () => void bulkToggle(false, enriched));
    dyn.querySelector("#sh-bulk-clear")?.addEventListener("click", () => {
      s.selectedKeys.clear();
      paintShopDynamic();
    });
    dyn.querySelectorAll("[data-sh-edit]").forEach((b) => {
      b.onclick = () => {
        const e = byKey.get(b.dataset.shEdit);
        if (e) {
          state.shopModal = { ...e.raw, source: e.raw.source || "shop", isNew: false };
          render();
        }
      };
    });
    dyn.querySelector("#sh-prev").onclick = () => { if (s.page > 1) { s.page--; paintShopDynamic(); } };
    dyn.querySelector("#sh-next").onclick = () => { if (s.page < totalPages) { s.page++; paintShopDynamic(); } };
    hydrateItemIcons(dyn);
  };

  main.querySelector("#sh-refresh").onclick = () => void loadPageData("shop");
  main.querySelector("#sh-reload")?.addEventListener("click", async () => {
    try { notify((await api("/api/gm/shop/reload", { method: "POST" })).message); }
    catch (err) { notify(err.message, true); }
  });
  main.querySelector("#sh-new")?.addEventListener("click", () => {
    state.shopModal = {
      isNew: true,
      source: "shop",
      itemId: "",
      itemName: "",
      itemConsume: 2,
      itemCountList: "86400,259200,604800",
      priceGoldList: "0,0,0",
      priceCashList: "1000,2500,5000",
      titleRequi: 0,
      shopTag: 2,
      itemVisible: true,
      discountPercent: 0,
      saleType: 2,
    };
    render();
  });

  main.querySelectorAll("[data-sh-scope]").forEach((b) => {
    b.onclick = () => {
      s.scope = b.dataset.shScope;
      s.page = 1;
      paintShopDynamic();
    };
  });
  main.querySelectorAll("[data-sh-view]").forEach((b) => {
    b.onclick = () => {
      s.view = b.dataset.shView;
      localStorage.setItem(SHOP_VIEW_KEY, s.view);
      paintShopDynamic();
    };
  });
  qInp.oninput = () => {
    s.q = qInp.value;
    s.page = 1;
    paintShopDynamic();
  };
  statusSel.onchange = () => { s.status = statusSel.value; s.page = 1; paintShopDynamic(); };
  currSel.onchange = () => { s.currency = currSel.value; s.page = 1; paintShopDynamic(); };
  tagSel.onchange = () => { s.tag = tagSel.value; s.page = 1; paintShopDynamic(); };
  sortSel.onchange = () => { s.sort = sortSel.value; s.page = 1; paintShopDynamic(); };
  resetBtn.onclick = () => {
    s.q = "";
    s.cat = "all";
    s.sub = "all";
    s.status = "all";
    s.currency = "all";
    s.tag = "all";
    s.scope = "supported";
    s.sort = "name-asc";
    s.page = 1;
    qInp.value = "";
    statusSel.value = "all";
    currSel.value = "all";
    tagSel.value = "all";
    sortSel.value = "name-asc";
    paintShopDynamic();
  };

  paintShopDynamic();
}

function renderShopModal(root) {
  const m = state.shopModal;
  const initId = Math.trunc(Number(m.itemId) || 0);
  const srcInit = m.source === "effect" ? "effect" : "shop";
  const parsedInit = parseShopVariants({ ...m, source: srcInit });
  const modalState = {
    source: srcInit,
    itemConsume: srcInit === "effect" ? 2 : (Number(m.itemConsume) === 1 ? 1 : 2),
    itemVisible: !!m.itemVisible,
    variants: parsedInit.variants.length
      ? parsedInit.variants.map((v) => ({ count: v.count, gold: v.gold, cash: v.cash }))
      : [{ count: srcInit === "effect" ? 1 : 86400, gold: 0, cash: 1000 }],
  };

  const presetOptionsFor = () => {
    if (modalState.source === "effect") {
      return [
        [1, "1 Hari"],
        [3, "3 Hari"],
        [7, "7 Hari"],
        [30, "30 Hari"],
      ];
    }
    if (modalState.itemConsume === 1) {
      return [
        [1, "1 Unit"],
        [10, "10 Unit"],
        [50, "50 Unit"],
        [100, "100 Unit"],
        [0, "Permanen (0)"],
      ];
    }
    return [
      [86400, "1 Hari (86400s)"],
      [259200, "3 Hari (259200s)"],
      [604800, "7 Hari (604800s)"],
      [2592000, "30 Hari (2592000s)"],
      [7776000, "90 Hari (7776000s)"],
      [0, "Permanen (0)"],
    ];
  };

  const back = document.createElement("div");
  back.className = "gm-backdrop";
  back.onclick = (e) => { if (e.target === back) { state.shopModal = null; render(); } };
  const modal = document.createElement("div");
  modal.className = "gm-modal";
  modal.style.width = "min(760px, 100%)";

  const initCls = classifyShopItem({ itemId: initId, source: srcInit });
  modal.innerHTML = `
    <div class="gm-modal-head">
      <h3 class="gm-card-title">${m.isNew ? "Tambah Item Shop" : `Edit Item Shop #${m.itemId}`}</h3>
      <button type="button" class="gm-btn gm-btn-sm" id="shm-x">&times; Tutup</button>
    </div>
    <form id="shm-form">
      <div class="gm-modal-body">
        <div class="gm-item-preview-banner">
          ${itemThumbHtml(initId, 184, 70, { id: "shm-thumb" })}
          <div class="gm-item-meta">
            <div style="font-weight:800;font-size:15px;color:#fff;" id="shm-prev-name">${esc(resolveDisplayName({ ...m, source: srcInit }) || (initId ? `Item #${initId}` : "Masukkan Item ID"))}</div>
            <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;font-size:13px;color:var(--muted);">
              <span>ID: <code id="shm-prev-id">${initId || "-"}</code></span>
              <span class="gm-badge cyan" id="shm-prev-cls">${esc(initCls.catLabel)} &rsaquo; ${esc(initCls.subLabel)}</span>
              <span id="shm-prev-ico" data-item-status-for="${initId}">${itemStatusBadgeHtml(initId)}</span>
            </div>
          </div>
          <button type="button" class="gm-switch ${modalState.itemVisible ? "on" : ""}" id="shm-vis-btn" role="switch" aria-checked="${modalState.itemVisible ? "true" : "false"}">
            <span class="gm-switch-track"><span class="gm-switch-knob"></span></span>
            <span id="shm-vis-lbl">${modalState.itemVisible ? "Aktif (ON)" : "Nonaktif (OFF)"}</span>
          </button>
        </div>

        <div class="gm-form-grid">
          <div class="gm-field">
            <label class="gm-label" for="shm-src">Tabel Sumber</label>
            <select class="gm-select" id="shm-src" ${!m.isNew ? "disabled" : ""}>
              <option value="shop" ${srcInit === "shop" ? "selected" : ""}>Item Toko Biasa (system_shop)</option>
              <option value="effect" ${srcInit === "effect" ? "selected" : ""}>Kupon Efek / Buff (system_shop_effects)</option>
            </select>
          </div>
          <div class="gm-field">
            <label class="gm-label" for="shm-id">Item ID</label>
            <input class="gm-input" type="number" id="shm-id" value="${esc(m.itemId)}" ${!m.isNew ? "disabled" : ""} required />
          </div>
          <div class="gm-field" style="grid-column:span 2;">
            <label class="gm-label" for="shm-nm">Nama Item</label>
            <input class="gm-input" id="shm-nm" value="${esc(m.itemName)}" required />
          </div>
          <div class="gm-field" id="shm-consume-wrap">
            <label class="gm-label" for="shm-consume">Tipe Satuan</label>
            <select class="gm-select" id="shm-consume">
              <option value="2" ${modalState.itemConsume === 2 ? "selected" : ""}>Durasi Waktu (Detik / Hari)</option>
              <option value="1" ${modalState.itemConsume === 1 ? "selected" : ""}>Jumlah Pakai (Unit / Qty)</option>
            </select>
          </div>
          <div class="gm-field">
            <label class="gm-label" for="shm-tag">Shop Tag</label>
            <select class="gm-select" id="shm-tag">
              ${Object.entries(SHOP_TAGS).map(([k, v]) => `<option value="${k}" ${String(m.shopTag) === k ? "selected" : ""}>${k} - ${v}</option>`).join("")}
            </select>
          </div>
          <div class="gm-field">
            <label class="gm-label" for="shm-disc">Diskon (%)</label>
            <input class="gm-input" type="number" min="0" max="90" id="shm-disc" value="${m.discountPercent || 0}" />
          </div>
          <div class="gm-field" id="shm-title-wrap">
            <label class="gm-label" for="shm-tit">Syarat Title ID</label>
            <input class="gm-input" type="number" min="0" id="shm-tit" value="${m.titleRequi || 0}" />
          </div>
        </div>

        <div class="gm-variant-builder">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
            <div>
              <div style="font-weight:800;color:#fff;">Daftar Varian Durasi &amp; Harga</div>
              <div style="font-size:13px;color:var(--muted);">Isi harga Gold atau Cash minimal &gt; 1 agar opsi tersebut dapat dibeli pemain</div>
            </div>
            <button type="button" class="gm-btn gm-btn-sm" id="shm-add-var">+ Tambah Varian</button>
          </div>
          <div id="shm-var-rows" style="display:flex;flex-direction:column;gap:10px;"></div>
          <div id="shm-warn-box" class="gm-warn-banner" style="display:none;"></div>
        </div>

        <details class="gm-raw-details">
          <summary>Lihat nilai mentah CSV database</summary>
          <div style="margin-top:8px;font-size:13px;color:var(--muted);display:flex;flex-direction:column;gap:4px;">
            <div><code>Item_count_list</code>: <code id="shm-raw-cnt"></code></div>
            <div><code>price_gold_list</code>: <code id="shm-raw-gold"></code></div>
            <div><code>price_cash_list</code>: <code id="shm-raw-cash"></code></div>
          </div>
        </details>
      </div>
      <div class="gm-modal-foot" style="justify-content:space-between;">
        <div>${!m.isNew ? `<button type="button" class="gm-btn gm-btn-danger" id="shm-del">Hapus Item</button>` : ""}</div>
        <div style="display:flex;gap:8px;">
          <button type="button" class="gm-btn" id="shm-cancel">Batal</button>
          <button type="submit" class="gm-btn gm-btn-primary">Simpan &amp; Terapkan Live</button>
        </div>
      </div>
    </form>`;

  const shmIdInp = modal.querySelector("#shm-id");
  const shmNmInp = modal.querySelector("#shm-nm");
  const srcSel = modal.querySelector("#shm-src");
  const consumeSel = modal.querySelector("#shm-consume");
  const consumeWrap = modal.querySelector("#shm-consume-wrap");
  const titleWrap = modal.querySelector("#shm-title-wrap");
  const visBtn = modal.querySelector("#shm-vis-btn");
  const visLbl = modal.querySelector("#shm-vis-lbl");
  const varHost = modal.querySelector("#shm-var-rows");
  const warnBox = modal.querySelector("#shm-warn-box");
  const rawCnt = modal.querySelector("#shm-raw-cnt");
  const rawGold = modal.querySelector("#shm-raw-gold");
  const rawCash = modal.querySelector("#shm-raw-cash");

  const syncRawAndWarn = () => {
    rawCnt.textContent = modalState.variants.map((v) => v.count).join(",");
    rawGold.textContent = modalState.variants.map((v) => v.gold).join(",");
    rawCash.textContent = modalState.variants.map((v) => v.cash).join(",");
    const hasSellable = modalState.variants.some((v) => v.gold > 1 || v.cash > 1);
    const warnings = [];
    if (modalState.itemVisible && !hasSellable) {
      warnings.push("Status ON, tetapi semua harga Gold & Cash masih 0/1 sehingga item tetap tidak muncul di toko game.");
    }
    if (modalState.source === "shop" && modalState.variants.length > 4) {
      warnings.push("Game server hanya mengirim maksimal 4 varian harga pertama untuk item system_shop.");
    }
    if (warnings.length) {
      warnBox.textContent = warnings.join(" ");
      warnBox.style.display = "";
    } else {
      warnBox.style.display = "none";
    }
  };

  const renderVariantRows = () => {
    const presets = presetOptionsFor();
    const presetSet = new Set(presets.map(([v]) => v));
    consumeWrap.style.display = modalState.source === "effect" ? "none" : "";
    titleWrap.style.display = modalState.source === "effect" ? "none" : "";

    varHost.innerHTML = modalState.variants.map((v, idx) => {
      const selVal = presetSet.has(v.count) ? String(v.count) : "custom";
      return `
        <div class="gm-variant-edit-row" data-var-idx="${idx}">
          <div class="gm-field">
            <label class="gm-label">Preset ${modalState.itemConsume === 1 && modalState.source === "shop" ? "Jumlah" : "Durasi"}</label>
            <select class="gm-select" data-var-preset="${idx}">
              ${presets.map(([pv, pl]) => `<option value="${pv}" ${selVal === String(pv) ? "selected" : ""}>${esc(pl)}</option>`).join("")}
              <option value="custom" ${selVal === "custom" ? "selected" : ""}>Custom (${esc(formatDurationLabel(v.count, modalState.itemConsume, modalState.source))})</option>
            </select>
          </div>
          <div class="gm-field">
            <label class="gm-label">${modalState.source === "effect" ? "Hari" : (modalState.itemConsume === 1 ? "Jumlah" : "Detik")}</label>
            <input class="gm-input" type="number" min="${modalState.source === "effect" ? 1 : 0}" data-var-cnt="${idx}" value="${v.count}" />
          </div>
          <div class="gm-field">
            <label class="gm-label">Gold</label>
            <input class="gm-input" type="number" min="0" data-var-gold="${idx}" value="${v.gold}" />
          </div>
          <div class="gm-field">
            <label class="gm-label">Cash</label>
            <input class="gm-input" type="number" min="0" data-var-cash="${idx}" value="${v.cash}" />
          </div>
          <button type="button" class="gm-btn gm-btn-danger gm-btn-sm" data-var-del="${idx}" ${modalState.variants.length <= 1 ? "disabled" : ""}>Hapus</button>
        </div>`;
    }).join("");

    varHost.querySelectorAll("[data-var-preset]").forEach((sel) => {
      sel.onchange = () => {
        const idx = Number(sel.dataset.varPreset);
        if (sel.value !== "custom") {
          modalState.variants[idx].count = Number(sel.value);
          renderVariantRows();
        }
      };
    });
    varHost.querySelectorAll("[data-var-cnt]").forEach((inp) => {
      inp.oninput = () => {
        const idx = Number(inp.dataset.varCnt);
        modalState.variants[idx].count = Math.max(modalState.source === "effect" ? 1 : 0, Math.trunc(Number(inp.value) || 0));
        syncRawAndWarn();
      };
    });
    varHost.querySelectorAll("[data-var-gold]").forEach((inp) => {
      inp.oninput = () => {
        const idx = Number(inp.dataset.varGold);
        modalState.variants[idx].gold = Math.max(0, Math.trunc(Number(inp.value) || 0));
        syncRawAndWarn();
      };
    });
    varHost.querySelectorAll("[data-var-cash]").forEach((inp) => {
      inp.oninput = () => {
        const idx = Number(inp.dataset.varCash);
        modalState.variants[idx].cash = Math.max(0, Math.trunc(Number(inp.value) || 0));
        syncRawAndWarn();
      };
    });
    varHost.querySelectorAll("[data-var-del]").forEach((btn) => {
      btn.onclick = () => {
        if (modalState.variants.length <= 1) return;
        modalState.variants.splice(Number(btn.dataset.varDel), 1);
        renderVariantRows();
      };
    });
    syncRawAndWarn();
  };

  const refreshShopPrev = () => {
    updateLiveItemPreview(modal, "shm", shmIdInp.value, shmNmInp.value, "Masukkan Item ID");
    const c = classifyShopItem({ itemId: Number(shmIdInp.value) || 0, source: modalState.source });
    const clsEl = modal.querySelector("#shm-prev-cls");
    if (clsEl) clsEl.textContent = `${c.catLabel} › ${c.subLabel}`;
  };

  shmIdInp.oninput = refreshShopPrev;
  shmNmInp.oninput = refreshShopPrev;
  srcSel.onchange = () => {
    modalState.source = srcSel.value === "effect" ? "effect" : "shop";
    if (modalState.source === "effect") {
      modalState.itemConsume = 2;
      modalState.variants = modalState.variants.map((v) => ({
        ...v,
        count: v.count >= 86400 ? Math.max(1, Math.round(v.count / 86400)) : Math.max(1, v.count),
      }));
    }
    refreshShopPrev();
    renderVariantRows();
  };
  consumeSel.onchange = () => {
    modalState.itemConsume = Number(consumeSel.value) === 1 ? 1 : 2;
    renderVariantRows();
  };
  visBtn.onclick = () => {
    modalState.itemVisible = !modalState.itemVisible;
    visBtn.classList.toggle("on", modalState.itemVisible);
    visBtn.setAttribute("aria-checked", modalState.itemVisible ? "true" : "false");
    visLbl.textContent = modalState.itemVisible ? "Aktif (ON)" : "Nonaktif (OFF)";
    syncRawAndWarn();
  };
  modal.querySelector("#shm-add-var").onclick = () => {
    const defCnt = modalState.source === "effect" ? 7 : (modalState.itemConsume === 1 ? 10 : 604800);
    modalState.variants.push({ count: defCnt, gold: 0, cash: 2500 });
    renderVariantRows();
  };

  modal.querySelector("#shm-x").onclick = () => { state.shopModal = null; render(); };
  modal.querySelector("#shm-cancel").onclick = () => { state.shopModal = null; render(); };
  modal.querySelector("#shm-del")?.addEventListener("click", async () => {
    const tblLabel = modalState.source === "effect" ? "system_shop_effects" : "system_shop";
    if (!confirm(`Hapus item ${m.itemId} dari ${tblLabel}?`)) return;
    try {
      const r = await api(`/api/gm/shop/${m.itemId}?source=${encodeURIComponent(modalState.source)}`, { method: "DELETE" });
      notify(r.message);
      state.shopModal = null;
      await loadPageData("shop");
    } catch (err) { notify(err.message, true); }
  });
  modal.querySelector("#shm-form").onsubmit = async (e) => {
    e.preventDefault();
    const payload = {
      source: modalState.source,
      itemId: Number(modal.querySelector("#shm-id").value),
      itemName: modal.querySelector("#shm-nm").value.trim(),
      itemConsume: modalState.source === "effect" ? 2 : modalState.itemConsume,
      itemCountList: modalState.variants.map((v) => v.count).join(","),
      priceGoldList: modalState.variants.map((v) => v.gold).join(","),
      priceCashList: modalState.variants.map((v) => v.cash).join(","),
      shopTag: Number(modal.querySelector("#shm-tag").value),
      discountPercent: Number(modal.querySelector("#shm-disc").value) || 0,
      titleRequi: modalState.source === "effect" ? 0 : (Number(modal.querySelector("#shm-tit").value) || 0),
      itemVisible: modalState.itemVisible,
      saleType: m.saleType || 2,
    };
    try {
      const r = m.isNew
        ? await api("/api/gm/shop", { method: "POST", body: payload })
        : await api(`/api/gm/shop/${m.itemId}`, { method: "PUT", body: payload });
      state.shopModal = null;
      notify(r.message);
      await loadPageData("shop");
    } catch (err) { notify(err.message, true); }
  };

  renderVariantRows();
  back.appendChild(modal);
  root.appendChild(back);
}

function renderVipAndRedeem(main) {
  const v = state.vip;
  const rd = state.redeem;
  main.innerHTML = `
    <div class="gm-section-head">
      <div>
        <h1 class="gm-section-title">VIP Shop &amp; Kode Redeem</h1>
        <div class="gm-section-sub">Semua perubahan VIP Shop dan Kode Redeem langsung aktif secara real-time untuk seluruh pemain</div>
      </div>
    </div>

    <div class="gm-card">
      <div class="gm-section-head">
        <h2 class="gm-card-title">Katalog VIP Shop (${fmt(v.effective.length)} aktif)</h2>
        ${isAdmin() ? `
          <div style="display:flex;gap:10px;flex-wrap:wrap;">
            <button type="button" class="gm-btn gm-btn-sm" id="vip-seed">Sinkronkan Default ke DB</button>
            <button type="button" class="gm-btn gm-btn-primary gm-btn-sm" id="vip-add">+ Tambah / Edit VIP Item</button>
          </div>` : ""}
      </div>
      <div class="gm-toolbar">
        <div class="gm-filter-group">
          <div class="gm-field" style="flex:1.4;min-width:210px;">
            <label class="gm-label" for="vip-q">Cari Item VIP (Nama / ID / Kategori)</label>
            <input class="gm-input" id="vip-q" value="${esc(v.q)}" placeholder="Ketik nama item, kategori, atau Item ID..." />
          </div>
          <div class="gm-field" style="min-width:170px;">
            <label class="gm-label" for="vip-sort">Urutkan</label>
            <select class="gm-select" id="vip-sort">
              <option value="name-asc" ${v.sort === "name-asc" ? "selected" : ""}>Nama A–Z</option>
              <option value="name-desc" ${v.sort === "name-desc" ? "selected" : ""}>Nama Z–A</option>
              <option value="cash-asc" ${v.sort === "cash-asc" ? "selected" : ""}>Harga Cash Termurah</option>
              <option value="cash-desc" ${v.sort === "cash-desc" ? "selected" : ""}>Harga Cash Termahal</option>
              <option value="id-asc" ${v.sort === "id-asc" ? "selected" : ""}>Item ID Terkecil</option>
            </select>
          </div>
          <button type="button" class="gm-btn" id="vip-reset">Reset</button>
        </div>
      </div>
      <div id="vip-dynamic"></div>
    </div>

    <div class="gm-card">
      <div class="gm-section-head">
        <h2 class="gm-card-title">Kode Redeem Custom &amp; Bawaan</h2>
        ${isAdmin() ? `<button type="button" class="gm-btn gm-btn-primary gm-btn-sm" id="rd-add">+ Buat Kode Redeem</button>` : ""}
      </div>
      <div class="gm-toolbar">
        <div class="gm-filter-group">
          <div class="gm-field" style="flex:1.4;min-width:210px;">
            <label class="gm-label" for="rd-q">Cari Kode / Label Hadiah</label>
            <input class="gm-input" id="rd-q" value="${esc(rd.q)}" placeholder="Ketik kode redeem atau nama hadiah..." />
          </div>
          <div class="gm-field" style="min-width:165px;">
            <label class="gm-label" for="rd-sort">Urutkan</label>
            <select class="gm-select" id="rd-sort">
              <option value="code-asc" ${rd.sort === "code-asc" ? "selected" : ""}>Kode A–Z</option>
              <option value="code-desc" ${rd.sort === "code-desc" ? "selected" : ""}>Kode Z–A</option>
              <option value="label-asc" ${rd.sort === "label-asc" ? "selected" : ""}>Label Hadiah A–Z</option>
            </select>
          </div>
          <button type="button" class="gm-btn" id="rd-reset">Reset</button>
        </div>
      </div>
      <div id="rd-dynamic"></div>
    </div>`;

  const vipDyn = main.querySelector("#vip-dynamic");
  const vipQ = main.querySelector("#vip-q");
  const vipSort = main.querySelector("#vip-sort");
  const vipReset = main.querySelector("#vip-reset");

  const paintVipDynamic = () => {
    vipReset.style.display = (v.q || v.sort !== "name-asc") ? "" : "none";
    const q = v.q.trim().toLowerCase();
    const list = v.effective.filter((it) => {
      if (!q) return true;
      return `${it.name} ${it.itemId} ${it.category}`.toLowerCase().includes(q);
    });
    list.sort((a, b) => {
      if (v.sort === "name-desc") return cmpText(b.name, a.name) || a.itemId - b.itemId;
      if (v.sort === "cash-asc") return (a.cash - b.cash) || cmpText(a.name, b.name);
      if (v.sort === "cash-desc") return (b.cash - a.cash) || cmpText(a.name, b.name);
      if (v.sort === "id-asc") return a.itemId - b.itemId;
      return cmpText(a.name, b.name) || a.itemId - b.itemId;
    });

    vipDyn.innerHTML = `
      <div class="gm-table-wrap">
        <table class="gm-table">
          <thead>
            <tr>
              <th>Gambar</th>
              <th class="gm-sticky">Nama Item</th>
              <th class="num">Item ID</th>
              <th>Kategori</th>
              <th class="num">Durasi</th>
              <th class="num">Harga Cash</th>
              <th>Syarat VIP</th>
              ${isAdmin() ? `<th class="num">Aksi</th>` : ""}
            </tr>
          </thead>
          <tbody>
            ${list.length ? list.map((it) => `
              <tr>
                <td>${itemThumbHtml(it.itemId, 108, 42)}</td>
                <td class="gm-sticky"><strong>${esc(it.name)}</strong></td>
                <td class="num"><code>${it.itemId}</code></td>
                <td style="color:var(--muted);">${esc(it.category)}</td>
                <td class="num">${it.days} Hari</td>
                <td class="num" style="color:var(--accent-hover);">${fmt(it.cash)}</td>
                <td>${it.minVip >= 2 ? `<span class="gm-badge gold">VIP Gold</span>` : it.minVip === 1 ? `<span class="gm-badge cyan">VIP Silver+</span>` : `<span class="gm-badge">Semua Pemain</span>`}</td>
                ${isAdmin() ? `<td class="num"><button type="button" class="gm-btn gm-btn-sm" data-vip-edit="${it.itemId}">Edit</button></td>` : ""}
              </tr>`).join("") : `<tr><td colspan="${isAdmin() ? 8 : 7}" style="text-align:center;padding:24px;color:var(--muted);">Tidak ada item VIP yang cocok.</td></tr>`}
          </tbody>
        </table>
      </div>`;
    vipDyn.querySelectorAll("[data-vip-edit]").forEach((b) => {
      b.onclick = () => {
        const it = v.effective.find((x) => String(x.itemId) === b.dataset.vipEdit);
        if (it) {
          v.itemSearch = "";
          v.itemResults = [];
          v.modal = { ...it, active: true, sortOrder: 50 };
          render();
        }
      };
    });
    hydrateItemIcons(vipDyn);
  };

  const rdDyn = main.querySelector("#rd-dynamic");
  const rdQ = main.querySelector("#rd-q");
  const rdSort = main.querySelector("#rd-sort");
  const rdReset = main.querySelector("#rd-reset");

  const paintRedeemDynamic = () => {
    rdReset.style.display = (rd.q || rd.sort !== "code-asc") ? "" : "none";
    const q = rd.q.trim().toLowerCase();
    const combined = [
      ...rd.custom.map((c) => ({ ...c, isBuiltin: false })),
      ...rd.builtin.map((c) => ({ ...c, isBuiltin: true })),
    ].filter((c) => {
      if (!q) return true;
      return `${c.code} ${c.label} ${c.itemName || ""} ${c.itemId || ""}`.toLowerCase().includes(q);
    });
    combined.sort((a, b) => {
      if (rd.sort === "code-desc") return cmpText(b.code, a.code);
      if (rd.sort === "label-asc") return cmpText(a.label, b.label) || cmpText(a.code, b.code);
      return cmpText(a.code, b.code);
    });

    rdDyn.innerHTML = `
      <div class="gm-table-wrap">
        <table class="gm-table">
          <thead>
            <tr>
              <th class="gm-sticky">Kode</th>
              <th>Label Hadiah</th>
              <th class="num">Gold</th>
              <th class="num">Cash</th>
              <th>Item Hadiah</th>
              <th>Status</th>
              ${isAdmin() ? `<th class="num">Aksi</th>` : ""}
            </tr>
          </thead>
          <tbody>
            ${combined.length ? combined.map((c) => `
              <tr>
                <td class="gm-sticky"><code style="color:var(--accent-hover);font-weight:800;">${esc(c.code)}</code></td>
                <td>${esc(c.label)} ${c.isBuiltin ? `<span class="gm-badge">Bawaan</span>` : ""}</td>
                <td class="num">${fmt(c.gold)}</td>
                <td class="num">${fmt(c.cash)}</td>
                <td>${c.itemId ? `<div class="gm-redeem-item">${itemThumbHtml(c.itemId, 76, 32)}<span>${esc(c.itemName || c.itemId)} (${c.itemDays}h)</span></div>` : "-"}</td>
                <td>${c.isBuiltin ? `<span class="gm-badge cyan">Built-in Aktif</span>` : c.active ? `<span class="gm-badge green">Aktif</span>` : `<span class="gm-badge red">Nonaktif</span>`}</td>
                ${isAdmin() ? `<td class="num">
                  ${c.isBuiltin
                    ? `<button type="button" class="gm-btn gm-btn-sm" data-rd-over="${esc(c.code)}">Override</button>`
                    : `<button type="button" class="gm-btn gm-btn-sm" data-rd-edit="${esc(c.code)}">Edit</button>`}
                </td>` : ""}
              </tr>`).join("") : `<tr><td colspan="${isAdmin() ? 7 : 6}" style="text-align:center;padding:24px;color:var(--muted);">Tidak ada kode redeem yang cocok.</td></tr>`}
          </tbody>
        </table>
      </div>`;

    rdDyn.querySelectorAll("[data-rd-edit]").forEach((b) => {
      b.onclick = () => {
        const c = rd.custom.find((x) => x.code === b.dataset.rdEdit);
        if (c) { rd.modal = { ...c, isNew: false }; render(); }
      };
    });
    rdDyn.querySelectorAll("[data-rd-over]").forEach((b) => {
      b.onclick = () => {
        const c = rd.builtin.find((x) => x.code === b.dataset.rdOver);
        if (c) { rd.modal = { ...c, active: true, isNew: false }; render(); }
      };
    });
    hydrateItemIcons(rdDyn);
  };

  vipQ.oninput = () => { v.q = vipQ.value; paintVipDynamic(); };
  vipSort.onchange = () => { v.sort = vipSort.value; paintVipDynamic(); };
  vipReset.onclick = () => { v.q = ""; v.sort = "name-asc"; vipQ.value = ""; vipSort.value = "name-asc"; paintVipDynamic(); };

  rdQ.oninput = () => { rd.q = rdQ.value; paintRedeemDynamic(); };
  rdSort.onchange = () => { rd.sort = rdSort.value; paintRedeemDynamic(); };
  rdReset.onclick = () => { rd.q = ""; rd.sort = "code-asc"; rdQ.value = ""; rdSort.value = "code-asc"; paintRedeemDynamic(); };

  main.querySelector("#vip-seed")?.addEventListener("click", async () => {
    try { notify((await api("/api/gm/vip-catalog/seed", { method: "POST" })).message); await loadPageData("vip"); }
    catch (err) { notify(err.message, true); }
  });
  main.querySelector("#vip-add")?.addEventListener("click", () => {
    v.itemSearch = "";
    v.itemResults = [];
    v.modal = { itemId: "", name: "", category: "Senjata Utama", days: 3, cash: 4000, minVip: 0, note: "", active: true, sortOrder: 50 };
    render();
  });
  main.querySelector("#rd-add")?.addEventListener("click", () => {
    rd.modal = { isNew: true, code: "", label: "", gold: 1000, cash: 500, vipTier: 0, itemId: 0, itemName: "", itemDays: 3, active: true };
    render();
  });

  paintVipDynamic();
  paintRedeemDynamic();
}

function renderVipModal(root) {
  const m = state.vip.modal;
  const initId = Math.trunc(Number(m.itemId) || 0);
  const back = document.createElement("div");
  back.className = "gm-backdrop";
  back.onclick = (e) => { if (e.target === back) { state.vip.modal = null; render(); } };
  const modal = document.createElement("div");
  modal.className = "gm-modal gm-modal-sm";
  modal.innerHTML = `
    <div class="gm-modal-head"><h3 class="gm-card-title">Simpan Item VIP Shop</h3><button type="button" class="gm-btn gm-btn-sm" id="vm-x">&times; Tutup</button></div>
    <form id="vm-form">
      <div class="gm-modal-body">
        <div class="gm-item-preview-banner">
          ${itemThumbHtml(initId, 168, 64, { id: "vm-thumb" })}
          <div class="gm-item-meta">
            <div style="font-weight:800;font-size:15px;color:#fff;" id="vm-prev-name">${esc(m.name || (initId ? `Item #${initId}` : "Belum ada item dipilih"))}</div>
            <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;font-size:13px;color:var(--muted);">
              <span>ID: <code id="vm-prev-id">${initId || "-"}</code></span>
              <span class="gm-badge cyan" id="vm-prev-cls">${esc(itemClassLabel(initId))}</span>
              <span id="vm-prev-ico" data-item-status-for="${initId}">${itemStatusBadgeHtml(initId)}</span>
            </div>
          </div>
        </div>
        <div class="gm-field">
          <label class="gm-label" for="vm-shop-q">Cari dari Katalog Shop (opsional, pilih lewat gambar)</label>
          <input class="gm-input" id="vm-shop-q" value="${esc(state.vip.itemSearch)}" placeholder="Ketik nama senjata / item, misal P90, AUG, Kriss..." />
        </div>
        <div id="vm-shop-suggest"></div>
        <div class="gm-form-grid">
          <div class="gm-field"><label class="gm-label" for="vm-id">Item ID</label><input class="gm-input" type="number" id="vm-id" value="${esc(m.itemId)}" required /></div>
          <div class="gm-field"><label class="gm-label" for="vm-nm">Nama Tampilan</label><input class="gm-input" id="vm-nm" value="${esc(m.name)}" required /></div>
          <div class="gm-field"><label class="gm-label" for="vm-cat">Kategori</label><input class="gm-input" id="vm-cat" value="${esc(m.category)}" /></div>
          <div class="gm-field"><label class="gm-label" for="vm-days">Durasi (Hari)</label><input class="gm-input" type="number" min="1" id="vm-days" value="${m.days}" /></div>
          <div class="gm-field"><label class="gm-label" for="vm-cash">Harga Cash</label><input class="gm-input" type="number" min="0" id="vm-cash" value="${m.cash}" /></div>
          <div class="gm-field"><label class="gm-label" for="vm-vip">Min VIP (0/1/2)</label><input class="gm-input" type="number" min="0" max="2" id="vm-vip" value="${m.minVip}" /></div>
        </div>
        <div class="gm-field"><label class="gm-label" for="vm-note">Catatan / Deskripsi</label><input class="gm-input" id="vm-note" value="${esc(m.note)}" /></div>
        <label class="gm-checkbox-card">
          <input type="checkbox" id="vm-act" ${m.active ? "checked" : ""} />
          <span><strong>Aktif di VIP Shop</strong> (hapus centang untuk menyembunyikan item ini)</span>
        </label>
      </div>
      <div class="gm-modal-foot">
        <button type="button" class="gm-btn" id="vm-cancel">Batal</button>
        <button type="submit" class="gm-btn gm-btn-primary">Simpan</button>
      </div>
    </form>`;
  const vmIdInp = modal.querySelector("#vm-id");
  const vmNmInp = modal.querySelector("#vm-nm");
  const refreshVipPrev = () => updateLiveItemPreview(modal, "vm", vmIdInp.value, vmNmInp.value, "Belum ada item dipilih");
  vmIdInp.oninput = refreshVipPrev;
  vmNmInp.oninput = refreshVipPrev;

  const vqInp = modal.querySelector("#vm-shop-q");
  const vsBox = modal.querySelector("#vm-shop-suggest");
  const paintVipSuggest = () => {
    if (!state.vip.itemResults.length) { vsBox.innerHTML = ""; return; }
    vsBox.innerHTML = `<div class="gm-suggest">${state.vip.itemResults.map((x) => `
      <button type="button" class="gm-suggest-row" data-vm-pick-id="${x.itemId}" data-vm-pick-name="${esc(x.itemName)}">
        <span class="gm-suggest-left">
          ${itemThumbHtml(x.itemId, 88, 34)}
          <span>
            <strong style="display:block;">${esc(x.itemName)}</strong>
            <span style="font-size:12px;color:var(--muted);">${esc(itemClassLabel(x.itemId))}</span>
          </span>
        </span>
        <code style="color:var(--accent-hover);">${x.itemId}</code>
      </button>`).join("")}</div>`;
    vsBox.querySelectorAll("[data-vm-pick-id]").forEach((row) => {
      row.onclick = () => {
        vmIdInp.value = row.dataset.vmPickId;
        if (!vmNmInp.value.trim() || vmNmInp.value === m.name) {
          vmNmInp.value = row.dataset.vmPickName;
        }
        state.vip.itemResults = [];
        paintVipSuggest();
        refreshVipPrev();
      };
    });
  };
  paintVipSuggest();

  let vipSearchTimer = 0;
  vqInp.oninput = () => {
    state.vip.itemSearch = vqInp.value;
    clearTimeout(vipSearchTimer);
    if (!state.vip.itemSearch.trim()) { state.vip.itemResults = []; paintVipSuggest(); return; }
    vipSearchTimer = setTimeout(async () => {
      try {
        const res = await api(`/api/gm/shop?q=${encodeURIComponent(state.vip.itemSearch.trim())}&limit=10`);
        state.vip.itemResults = res.items || [];
        paintVipSuggest();
      } catch {}
    }, 200);
  };

  modal.querySelector("#vm-x").onclick = () => { state.vip.modal = null; render(); };
  modal.querySelector("#vm-cancel").onclick = () => { state.vip.modal = null; render(); };
  modal.querySelector("#vm-form").onsubmit = async (e) => {
    e.preventDefault();
    try {
      const r = await api("/api/gm/vip-catalog", {
        method: "POST",
        body: {
          itemId: Number(modal.querySelector("#vm-id").value),
          name: modal.querySelector("#vm-nm").value.trim(),
          category: modal.querySelector("#vm-cat").value.trim(),
          days: Number(modal.querySelector("#vm-days").value) || 3,
          cash: Number(modal.querySelector("#vm-cash").value) || 0,
          minVip: Number(modal.querySelector("#vm-vip").value) || 0,
          note: modal.querySelector("#vm-note").value.trim(),
          active: modal.querySelector("#vm-act").checked,
          sortOrder: m.sortOrder || 50,
        },
      });
      state.vip.modal = null;
      notify(r.message);
      await loadPageData("vip");
    } catch (err) { notify(err.message, true); }
  };
  back.appendChild(modal);
  root.appendChild(back);
}

function renderRedeemModal(root) {
  const m = state.redeem.modal;
  const initId = Math.trunc(Number(m.itemId) || 0);
  const back = document.createElement("div");
  back.className = "gm-backdrop";
  back.onclick = (e) => { if (e.target === back) { state.redeem.modal = null; render(); } };
  const modal = document.createElement("div");
  modal.className = "gm-modal gm-modal-sm";
  modal.innerHTML = `
    <div class="gm-modal-head"><h3 class="gm-card-title">${m.isNew ? "Buat Kode Redeem" : `Edit Kode ${esc(m.code)}`}</h3><button type="button" class="gm-btn gm-btn-sm" id="rm-x">&times; Tutup</button></div>
    <form id="rm-form">
      <div class="gm-modal-body">
        <div class="gm-item-preview-banner">
          ${itemThumbHtml(initId, 148, 56, { id: "rm-thumb" })}
          <div class="gm-item-meta">
            <div style="font-weight:800;font-size:15px;color:#fff;" id="rm-prev-name">${esc(m.itemName || (initId ? `Item #${initId}` : "Tanpa Item Hadiah (hanya Gold/Cash/VIP)"))}</div>
            <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;font-size:13px;color:var(--muted);">
              <span>ID: <code id="rm-prev-id">${initId || "-"}</code></span>
              <span class="gm-badge cyan" id="rm-prev-cls">${esc(itemClassLabel(initId))}</span>
              <span id="rm-prev-ico" data-item-status-for="${initId}">${itemStatusBadgeHtml(initId)}</span>
            </div>
          </div>
        </div>
        <div class="gm-form-grid">
          <div class="gm-field"><label class="gm-label" for="rm-c">Kode (Huruf/Angka)</label><input class="gm-input" id="rm-c" value="${esc(m.code)}" ${!m.isNew ? "disabled" : ""} required /></div>
          <div class="gm-field"><label class="gm-label" for="rm-l">Label Hadiah</label><input class="gm-input" id="rm-l" value="${esc(m.label)}" placeholder="Misal: Event Akhir Tahun" /></div>
          <div class="gm-field"><label class="gm-label" for="rm-g">Bonus Gold</label><input class="gm-input" type="number" id="rm-g" value="${m.gold || 0}" /></div>
          <div class="gm-field"><label class="gm-label" for="rm-ca">Bonus Cash</label><input class="gm-input" type="number" id="rm-ca" value="${m.cash || 0}" /></div>
          <div class="gm-field"><label class="gm-label" for="rm-v">Set VIP Tier (0–2)</label><input class="gm-input" type="number" min="0" max="2" id="rm-v" value="${m.vipTier || 0}" /></div>
          <div class="gm-field"><label class="gm-label" for="rm-i">Item ID Hadiah (0=tidak ada)</label><input class="gm-input" type="number" id="rm-i" value="${m.itemId || 0}" /></div>
          <div class="gm-field"><label class="gm-label" for="rm-in">Nama Item Hadiah</label><input class="gm-input" id="rm-in" value="${esc(m.itemName)}" /></div>
          <div class="gm-field"><label class="gm-label" for="rm-id">Durasi Item (Hari)</label><input class="gm-input" type="number" id="rm-id" value="${m.itemDays || 3}" /></div>
        </div>
        <label class="gm-checkbox-card">
          <input type="checkbox" id="rm-act" ${m.active ? "checked" : ""} />
          <span><strong>Kode Aktif (Bisa diklaim pemain)</strong></span>
        </label>
      </div>
      <div class="gm-modal-foot" style="justify-content:space-between;">
        <div>${!m.isNew ? `<button type="button" class="gm-btn gm-btn-danger" id="rm-del">Hapus Kode</button>` : ""}</div>
        <div style="display:flex;gap:8px;">
          <button type="button" class="gm-btn" id="rm-cancel">Batal</button>
          <button type="submit" class="gm-btn gm-btn-primary">Simpan Kode</button>
        </div>
      </div>
    </form>`;
  const rmIdInp = modal.querySelector("#rm-i");
  const rmNmInp = modal.querySelector("#rm-in");
  const refreshRedeemPrev = () => updateLiveItemPreview(modal, "rm", rmIdInp.value, rmNmInp.value, "Tanpa Item Hadiah (hanya Gold/Cash/VIP)");
  rmIdInp.oninput = refreshRedeemPrev;
  rmNmInp.oninput = refreshRedeemPrev;
  modal.querySelector("#rm-x").onclick = () => { state.redeem.modal = null; render(); };
  modal.querySelector("#rm-cancel").onclick = () => { state.redeem.modal = null; render(); };
  modal.querySelector("#rm-del")?.addEventListener("click", async () => {
    try {
      notify((await api(`/api/gm/redeem/${m.code}`, { method: "DELETE" })).message);
      state.redeem.modal = null;
      await loadPageData("vip");
    } catch (err) { notify(err.message, true); }
  });
  modal.querySelector("#rm-form").onsubmit = async (e) => {
    e.preventDefault();
    try {
      const r = await api("/api/gm/redeem", {
        method: "POST",
        body: {
          code: modal.querySelector("#rm-c").value.trim().toUpperCase(),
          label: modal.querySelector("#rm-l").value.trim(),
          gold: Number(modal.querySelector("#rm-g").value) || 0,
          cash: Number(modal.querySelector("#rm-ca").value) || 0,
          vipTier: Number(modal.querySelector("#rm-v").value) || 0,
          itemId: Number(modal.querySelector("#rm-i").value) || 0,
          itemName: modal.querySelector("#rm-in").value.trim(),
          itemDays: Number(modal.querySelector("#rm-id").value) || 3,
          active: modal.querySelector("#rm-act").checked,
        },
      });
      state.redeem.modal = null;
      notify(r.message);
      await loadPageData("vip");
    } catch (err) { notify(err.message, true); }
  };
  back.appendChild(modal);
  root.appendChild(back);
}

function renderClans(main) {
  const cl = state.clans;
  main.innerHTML = `
    <div class="gm-section-head">
      <div>
        <h1 class="gm-section-title">Kelola Klan (<code>system_clan</code>)</h1>
        <div class="gm-section-sub">Cari langsung, urutkan A–Z, edit level/poin/kapasitas anggota, pengumuman klan, atau bubarkan klan</div>
      </div>
    </div>
    <div class="gm-card">
      <div class="gm-toolbar">
        <form class="gm-filter-group" id="cl-f">
          <div class="gm-field" style="flex:1.4;min-width:220px;">
            <label class="gm-label" for="cl-q">Cari Nama Klan</label>
            <input class="gm-input" id="cl-q" value="${esc(cl.q)}" placeholder="Ketik nama klan..." />
          </div>
          <div class="gm-field" style="min-width:170px;">
            <label class="gm-label" for="cl-sort">Urutkan</label>
            <select class="gm-select" id="cl-sort">
              <option value="name-asc" ${cl.sort === "name-asc" ? "selected" : ""}>Nama Klan A–Z</option>
              <option value="name-desc" ${cl.sort === "name-desc" ? "selected" : ""}>Nama Klan Z–A</option>
              <option value="points-desc" ${cl.sort === "points-desc" ? "selected" : ""}>Poin Tertinggi</option>
              <option value="members-desc" ${cl.sort === "members-desc" ? "selected" : ""}>Anggota Terbanyak</option>
              <option value="id-asc" ${cl.sort === "id-asc" ? "selected" : ""}>ID Terkecil</option>
            </select>
          </div>
          <button type="submit" class="gm-btn gm-btn-primary">Cari</button>
          <button type="button" class="gm-btn" id="cl-reset">Reset</button>
        </form>
      </div>
      <div id="cl-dynamic"></div>
    </div>`;

  const dyn = main.querySelector("#cl-dynamic");
  const qInp = main.querySelector("#cl-q");
  const sortSel = main.querySelector("#cl-sort");
  const resetBtn = main.querySelector("#cl-reset");

  const paintClansDynamic = () => {
    resetBtn.style.display = (cl.q || cl.sort !== "name-asc") ? "" : "none";
    const rows = [...cl.list].sort((a, b) => {
      if (cl.sort === "name-desc") return cmpText(b.name, a.name) || a.id - b.id;
      if (cl.sort === "points-desc") return (b.points - a.points) || cmpText(a.name, b.name);
      if (cl.sort === "members-desc") return (b.members - a.members) || cmpText(a.name, b.name);
      if (cl.sort === "id-asc") return a.id - b.id;
      return cmpText(a.name, b.name) || a.id - b.id;
    });

    dyn.innerHTML = `
      <div class="gm-table-wrap">
        <table class="gm-table">
          <thead>
            <tr>
              <th class="gm-sticky">Nama Klan</th>
              <th class="num">ID</th>
              <th>Ketua</th>
              <th class="num">Anggota</th>
              <th class="num">Level</th>
              <th class="num">Poin</th>
              ${isAdmin() ? `<th class="num">Aksi</th>` : ""}
            </tr>
          </thead>
          <tbody>
            ${rows.length ? rows.map((c) => `
              <tr>
                <td class="gm-sticky"><strong>${esc(c.name)}</strong></td>
                <td class="num">${c.id}</td>
                <td>${esc(c.ownerNick || c.ownerId)}</td>
                <td class="num">${c.members}/${c.maxPlayers}</td>
                <td class="num">Lv.${c.rank}</td>
                <td class="num" style="color:var(--accent-hover);">${fmt(c.points)}</td>
                ${isAdmin() ? `<td class="num"><button type="button" class="gm-btn gm-btn-sm" data-cl-edit="${c.id}">Kelola</button></td>` : ""}
              </tr>`).join("") : `<tr><td colspan="${isAdmin() ? 7 : 6}" style="text-align:center;padding:28px;color:var(--muted);">Belum ada klan yang cocok.</td></tr>`}
          </tbody>
        </table>
      </div>`;

    dyn.querySelectorAll("[data-cl-edit]").forEach((b) => {
      b.onclick = () => {
        const c = cl.list.find((x) => String(x.id) === b.dataset.clEdit);
        if (c) { cl.modal = { ...c }; render(); }
      };
    });
  };

  let clanSeq = 0;
  let debounceTimer = 0;
  const reloadClans = async () => {
    const seq = ++clanSeq;
    try {
      await fetchClansList();
      if (seq === clanSeq) paintClansDynamic();
    } catch (err) {
      notify(err.message, true);
    }
  };

  qInp.oninput = () => {
    cl.q = qInp.value.trim();
    clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => void reloadClans(), 200);
  };
  sortSel.onchange = () => {
    cl.sort = sortSel.value;
    paintClansDynamic();
  };
  main.querySelector("#cl-f").onsubmit = (e) => {
    e.preventDefault();
    clearTimeout(debounceTimer);
    cl.q = qInp.value.trim();
    void reloadClans();
  };
  resetBtn.onclick = () => {
    clearTimeout(debounceTimer);
    cl.q = "";
    cl.sort = "name-asc";
    qInp.value = "";
    sortSel.value = "name-asc";
    void reloadClans();
  };

  paintClansDynamic();
}

function renderClanModal(root) {
  const c = state.clans.modal;
  const back = document.createElement("div");
  back.className = "gm-backdrop";
  back.onclick = (e) => { if (e.target === back) { state.clans.modal = null; render(); } };
  const modal = document.createElement("div");
  modal.className = "gm-modal gm-modal-sm";
  modal.innerHTML = `
    <div class="gm-modal-head"><h3 class="gm-card-title">Edit Klan #${c.id} ${esc(c.name)}</h3><button type="button" class="gm-btn gm-btn-sm" id="cm-x">&times; Tutup</button></div>
    <form id="cm-form">
      <div class="gm-modal-body">
        <div class="gm-form-grid">
          <div class="gm-field"><label class="gm-label" for="cm-nm">Nama Klan</label><input class="gm-input" id="cm-nm" value="${esc(c.name)}" required /></div>
          <div class="gm-field"><label class="gm-label" for="cm-rk">Level Klan</label><input class="gm-input" type="number" id="cm-rk" value="${c.rank}" /></div>
          <div class="gm-field"><label class="gm-label" for="cm-pt">Poin Klan</label><input class="gm-input" type="number" id="cm-pt" value="${c.points}" /></div>
          <div class="gm-field"><label class="gm-label" for="cm-exp">EXP Klan</label><input class="gm-input" type="number" id="cm-exp" value="${c.exp}" /></div>
          <div class="gm-field"><label class="gm-label" for="cm-max">Max Anggota</label><input class="gm-input" type="number" id="cm-max" value="${c.maxPlayers}" /></div>
        </div>
        <div class="gm-field"><label class="gm-label" for="cm-news">Pengumuman Klan</label><textarea class="gm-textarea" id="cm-news">${esc(c.news)}</textarea></div>
        <div class="gm-field"><label class="gm-label" for="cm-info">Perkenalan Klan</label><textarea class="gm-textarea" id="cm-info">${esc(c.info)}</textarea></div>
      </div>
      <div class="gm-modal-foot" style="justify-content:space-between;">
        <button type="button" class="gm-btn gm-btn-danger" id="cm-del">Bubarkan Klan</button>
        <div style="display:flex;gap:8px;">
          <button type="button" class="gm-btn" id="cm-cancel">Batal</button>
          <button type="submit" class="gm-btn gm-btn-primary">Simpan</button>
        </div>
      </div>
    </form>`;
  modal.querySelector("#cm-x").onclick = () => { state.clans.modal = null; render(); };
  modal.querySelector("#cm-cancel").onclick = () => { state.clans.modal = null; render(); };
  modal.querySelector("#cm-del").onclick = async () => {
    if (!confirm(`Bubarkan klan ${c.name}? Semua anggota akan keluar.`)) return;
    try {
      notify((await api(`/api/gm/clans/${c.id}`, { method: "DELETE" })).message);
      state.clans.modal = null;
      await loadPageData("clans");
    } catch (err) { notify(err.message, true); }
  };
  modal.querySelector("#cm-form").onsubmit = async (e) => {
    e.preventDefault();
    try {
      const r = await api(`/api/gm/clans/${c.id}`, {
        method: "PUT",
        body: {
          name: modal.querySelector("#cm-nm").value.trim(),
          rank: Number(modal.querySelector("#cm-rk").value) || 0,
          points: Number(modal.querySelector("#cm-pt").value) || 0,
          exp: Number(modal.querySelector("#cm-exp").value) || 0,
          maxPlayers: Number(modal.querySelector("#cm-max").value) || 50,
          news: modal.querySelector("#cm-news").value,
          info: modal.querySelector("#cm-info").value,
        },
      });
      state.clans.modal = null;
      notify(r.message);
      await loadPageData("clans");
    } catch (err) { notify(err.message, true); }
  };
  back.appendChild(modal);
  root.appendChild(back);
}

function reportStatusBadge(status) {
  if (status === "open") return `<span class="gm-badge amber">Terbuka</span>`;
  if (status === "resolved") return `<span class="gm-badge green">Selesai</span>`;
  if (status === "dismissed") return `<span class="gm-badge red">Ditolak</span>`;
  return `<span class="gm-badge">${esc(status || "-")}</span>`;
}

function renderReports(main) {
  main.innerHTML = `
    <div class="gm-section-head">
      <div>
        <h1 class="gm-section-title">Laporan Pemain</h1>
        <div class="gm-section-sub">Tinjau laporan cheat, penyalahgunaan, atau bug dari pemain</div>
      </div>
      <div style="display:flex;gap:8px;flex-wrap:wrap;">
        <button type="button" class="gm-btn gm-btn-sm ${state.reports.status === "open" ? "gm-btn-primary" : ""}" data-rs="open">Terbuka</button>
        <button type="button" class="gm-btn gm-btn-sm ${state.reports.status === "resolved" ? "gm-btn-primary" : ""}" data-rs="resolved">Selesai</button>
        <button type="button" class="gm-btn gm-btn-sm ${state.reports.status === "all" ? "gm-btn-primary" : ""}" data-rs="all">Semua</button>
      </div>
    </div>
    <div class="gm-card">
      <div class="gm-table-wrap">
        <table class="gm-table">
          <thead>
            <tr>
              <th class="gm-sticky">Pelapor</th>
              <th class="num">ID</th>
              <th>Kategori</th>
              <th>Target / Map</th>
              <th>Deskripsi</th>
              <th>Status</th>
              <th class="num">Aksi</th>
            </tr>
          </thead>
          <tbody>
            ${state.reports.list.length ? state.reports.list.map((r) => `
              <tr>
                <td class="gm-sticky"><strong>${esc(r.reporterNick)}</strong></td>
                <td class="num">#${r.id}</td>
                <td><span class="gm-badge cyan">${esc(r.category)}</span></td>
                <td>${esc(r.targetNick || "-")} ${r.mapName ? `&middot; ${esc(r.mapName)}` : ""}</td>
                <td style="min-width:220px;">${esc(r.description)}</td>
                <td>${reportStatusBadge(r.status)}</td>
                <td class="num" style="white-space:nowrap;">
                  ${r.status === "open" ? `<button type="button" class="gm-btn gm-btn-sm" data-rset="${r.id}|resolved">Selesaikan</button> <button type="button" class="gm-btn gm-btn-sm" data-rset="${r.id}|dismissed">Tolak</button>` : ""}
                  ${isAdmin() ? `<button type="button" class="gm-btn gm-btn-danger gm-btn-sm" data-rdel="${r.id}">Hapus</button>` : ""}
                </td>
              </tr>`).join("") : `<tr><td colspan="7" style="text-align:center;padding:28px;color:var(--muted);">Belum ada laporan pada filter ini.</td></tr>`}
          </tbody>
        </table>
      </div>
    </div>`;
  main.querySelectorAll("[data-rs]").forEach((b) => { b.onclick = () => { state.reports.status = b.dataset.rs; void loadPageData("reports"); }; });
  main.querySelectorAll("[data-rset]").forEach((b) => {
    b.onclick = async () => {
      const [id, status] = b.dataset.rset.split("|");
      try { notify((await api(`/api/gm/reports/${id}`, { method: "PUT", body: { status } })).message); await loadPageData("reports"); }
      catch (err) { notify(err.message, true); }
    };
  });
  main.querySelectorAll("[data-rdel]").forEach((b) => {
    b.onclick = async () => {
      try { notify((await api(`/api/gm/reports/${b.dataset.rdel}`, { method: "DELETE" })).message); await loadPageData("reports"); }
      catch (err) { notify(err.message, true); }
    };
  });
}

function renderAnticheat(main) {
  const ac = state.anticheat;
  main.innerHTML = `
    <div class="gm-section-head">
      <div>
        <h1 class="gm-section-title">Anti-Cheat &amp; Device Ban</h1>
        <div class="gm-section-sub">Pantau deteksi anti-cheat in-game dan kelola pemblokiran perangkat (Device ID / HWID)</div>
      </div>
      <button type="button" class="gm-btn" id="ac-ref">&#8635; Muat Ulang</button>
    </div>

    <div class="gm-card">
      <h2 class="gm-card-title">Ban Device Manual</h2>
      <form id="ac-ban-form" class="gm-form-grid" style="align-items:flex-end;">
        <div class="gm-field">
          <label class="gm-label" for="ac-hwid">Device ID / HWID (opsional jika isi Player ID)</label>
          <input class="gm-input" id="ac-hwid" placeholder="Misal: web-xxxx-xxxx" />
        </div>
        <div class="gm-field">
          <label class="gm-label" for="ac-pid">Player ID (opsional)</label>
          <input class="gm-input" type="number" id="ac-pid" placeholder="ID pemain" />
        </div>
        <div class="gm-field">
          <label class="gm-label" for="ac-days">Durasi (Hari, 0 = Permanen)</label>
          <input class="gm-input" type="number" min="0" id="ac-days" value="0" />
        </div>
        <div class="gm-field">
          <label class="gm-label" for="ac-rsn">Alasan</label>
          <input class="gm-input" id="ac-rsn" placeholder="Misal: Cheat / Speedhack" />
        </div>
        <button type="submit" class="gm-btn gm-btn-danger">Ban Device</button>
      </form>
    </div>

    <div class="gm-card">
      <h2 class="gm-card-title">Deteksi Anti-Cheat Terbaru (${ac.detections.length})</h2>
      <div class="gm-table-wrap">
        <table class="gm-table">
          <thead>
            <tr>
              <th class="gm-sticky">Pemain</th>
              <th class="num">ID</th>
              <th>Device ID / IP</th>
              <th>Tipe &amp; Detail</th>
              <th>Aksi Diambil</th>
              <th>Waktu</th>
              <th class="num">Tindakan</th>
            </tr>
          </thead>
          <tbody>
            ${ac.detections.length ? ac.detections.map((d) => `
              <tr>
                <td class="gm-sticky"><strong>${esc(d.nickname || (d.playerId ? `ID ${d.playerId}` : "-"))}</strong><div style="font-size:12px;color:var(--muted);">PID: ${d.playerId || "-"}</div></td>
                <td class="num">#${d.id}</td>
                <td><code>${esc(d.hwid || "-")}</code><div style="font-size:12px;color:var(--muted);">${esc(d.ipAddress || "-")}</div></td>
                <td><span class="gm-badge amber">${esc(d.detectionType)}</span><div style="font-size:13px;color:var(--muted);margin-top:4px;">${esc(d.details || d.detectedItem)}</div></td>
                <td><span class="gm-badge ${d.actionTaken === "DEVICE_BAN" ? "red" : "cyan"}">${esc(d.actionTaken || "-")}</span></td>
                <td style="font-size:13px;color:var(--muted);">${fmtDate(d.detectedAt)}</td>
                <td class="num">
                  ${(d.playerId || d.hwid) ? `<button type="button" class="gm-btn gm-btn-danger gm-btn-sm" data-ac-ban="${d.playerId || 0}" data-ac-hwid="${esc(d.hwid || "")}" data-ac-rsn="${esc(d.details || d.detectionType)}">Ban Device</button>` : "-"}
                </td>
              </tr>`).join("") : `<tr><td colspan="7" style="text-align:center;padding:28px;color:var(--muted);">Belum ada deteksi anti-cheat tercatat.</td></tr>`}
          </tbody>
        </table>
      </div>
    </div>

    <div class="gm-card">
      <h2 class="gm-card-title">Daftar Device Ter-Ban (${ac.deviceBans.length})</h2>
      <div class="gm-table-wrap">
        <table class="gm-table">
          <thead>
            <tr>
              <th class="gm-sticky">Device ID / HWID</th>
              <th class="num">ID</th>
              <th>Alasan</th>
              <th>Oleh</th>
              <th>Mulai</th>
              <th>Berakhir</th>
              ${isAdmin() ? `<th class="num">Aksi</th>` : ""}
            </tr>
          </thead>
          <tbody>
            ${ac.deviceBans.length ? ac.deviceBans.map((b) => `
              <tr>
                <td class="gm-sticky"><code style="color:#FCA5A5;">${esc(b.hwid)}</code></td>
                <td class="num">#${b.id}</td>
                <td>${esc(b.reason || "-")}</td>
                <td>${esc(b.bannedBy || "-")}</td>
                <td style="font-size:13px;color:var(--muted);">${fmtDate(b.bannedAt)}</td>
                <td style="font-size:13px;">${b.expiresAt ? fmtDate(b.expiresAt) : `<span class="gm-badge red">Permanen</span>`}</td>
                ${isAdmin() ? `<td class="num"><button type="button" class="gm-btn gm-btn-sm" data-ac-unban="${b.id}">Cabut Ban</button></td>` : ""}
              </tr>`).join("") : `<tr><td colspan="${isAdmin() ? 7 : 6}" style="text-align:center;padding:28px;color:var(--muted);">Belum ada device yang di-ban.</td></tr>`}
          </tbody>
        </table>
      </div>
    </div>`;

  main.querySelector("#ac-ref").onclick = () => void loadPageData("anticheat");
  main.querySelector("#ac-ban-form").onsubmit = async (e) => {
    e.preventDefault();
    try {
      const r = await api("/api/gm/device-bans", {
        method: "POST",
        body: {
          hwid: main.querySelector("#ac-hwid").value.trim(),
          playerId: Number(main.querySelector("#ac-pid").value) || 0,
          days: Number(main.querySelector("#ac-days").value) || 0,
          reason: main.querySelector("#ac-rsn").value.trim(),
        },
      });
      notify(r.message);
      await loadPageData("anticheat");
    } catch (err) { notify(err.message, true); }
  };
  main.querySelectorAll("[data-ac-ban]").forEach((b) => {
    b.onclick = async () => {
      if (!confirm("Ban permanen device pemain ini?")) return;
      try {
        const r = await api("/api/gm/device-bans", {
          method: "POST",
          body: {
            playerId: Number(b.dataset.acBan) || 0,
            hwid: b.dataset.acHwid || "",
            days: 0,
            reason: `AC: ${b.dataset.acRsn || "Cheat"}`,
          },
        });
        notify(r.message);
        await loadPageData("anticheat");
      } catch (err) { notify(err.message, true); }
    };
  });
  main.querySelectorAll("[data-ac-unban]").forEach((b) => {
    b.onclick = async () => {
      if (!confirm("Cabut device ban ini?")) return;
      try {
        notify((await api(`/api/gm/device-bans/${b.dataset.acUnban}`, { method: "DELETE" })).message);
        await loadPageData("anticheat");
      } catch (err) { notify(err.message, true); }
    };
  });
}

function renderAudit(main) {
  main.innerHTML = `
    <div class="gm-section-head">
      <div>
        <h1 class="gm-section-title">Log Audit Tindakan GM &amp; Admin</h1>
        <div class="gm-section-sub">Rekam jejak seluruh perubahan akun, item, shop, role, dan moderasi</div>
      </div>
      <button type="button" class="gm-btn" id="au-ref">&#8635; Muat Ulang</button>
    </div>
    <div class="gm-card">
      <div class="gm-table-wrap">
        <table class="gm-table">
          <thead>
            <tr>
              <th class="gm-sticky">Aktor</th>
              <th class="num">ID</th>
              <th>Aksi</th>
              <th>Target</th>
              <th>Detail</th>
              <th>Waktu</th>
            </tr>
          </thead>
          <tbody>
            ${state.audit.logs.length ? state.audit.logs.map((a) => `
              <tr>
                <td class="gm-sticky"><strong>${esc(a.actorNick)}</strong> ${roleBadge(a.actorLevel)}</td>
                <td class="num">#${a.id}</td>
                <td><code>${esc(a.action)}</code></td>
                <td>${esc(a.target)}</td>
                <td style="color:var(--muted);">${esc(a.detail)}</td>
                <td style="font-size:13px;color:var(--muted);">${fmtDate(a.createdAt)}</td>
              </tr>`).join("") : `<tr><td colspan="6" style="text-align:center;padding:28px;color:var(--muted);">Belum ada log audit.</td></tr>`}
          </tbody>
        </table>
      </div>
    </div>`;
  main.querySelector("#au-ref").onclick = () => void loadPageData("audit");
}

void boot();
