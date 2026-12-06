// Item icons from the PBCross index (public/assets/ui/cross/icons/index.json,, pb-extract-tools export-cross-icons.mjs,
// format in). The index is keyed by server item id (407004 = K-413, 407002 = C5), so no 2017 pack
// numbering is needed. A record is a cell of a shared atlas (the CEquipShapeManager grids: weapon 204x57, character 134x78,
// head / beret / mask 135x78, cash item 90x65 with Count = item_cash_A and Perido = item_cash_B, 1 px gutter 0x7a5290), so it
// is painted as a sprite. Ids the index has no cell for get a neutral card with the item class name (.pbui-noicon) [RECRIADO],
// never another item's picture.
import { UI_BASE, keepImage } from "../ui/assets.ts";
import { setIconNames } from "../state/itemNames.ts";
import { bustAssetJson } from "../../jsonOnce.ts";
import { assetUrl } from "../../assetMap.ts";
import { isNativeAppCache } from "../../cache/register.ts";
import { glacierIconAlias, isGlacierWeaponId } from "../../weapons/glacierSeries.ts";
import { isNeonWeaponId, neonIconAlias } from "../../weapons/neonSeries.ts";

export interface CrossRect { sheet: string; x: number; y: number; w: number; h: number; status: string; atlas: string; family: string; name?: string; list?: string; match?: string }
export interface V12IconEntry { p: string; w: number; h: number }
export interface V12IconMap {
  icons: Record<string, V12IconEntry>;
  goods: Record<string, V12IconEntry>;
}

/** public/assets/ui/cross/icons/index.json: the atlases, icons (server id), goods (3.123 goodsId), maps, cards and byName tables */
export interface CrossIconIndex {
  atlases: Record<string, { sheet: string; w: number; h: number }>;
  /** server item id -> rect: weapon, character, head, beret, mask, cash item */
  icons: Record<string, CrossRect>;
  /** 3.123 goodsId -> rect (packages) */
  goods: Record<string, CrossRect>;
  /** STAGE_ID & 0xff (Cross ordinal) or "random" -> rect; byName.map is keyed by the Stage.pef name */
  maps: Record<string, CrossRect>;
  /** "<set>:<card>" -> card 34x55; cardSets: set -> deck 56x59 */
  cards: Record<string, CrossRect>;
  cardSets: Record<string, CrossRect>;
  byName: Record<string, Record<string, CrossRect>>;
}

let cross: CrossIconIndex | null = null;
let v12Map: V12IconMap = { icons: {}, goods: {} };
let crossLoad: Promise<CrossIconIndex> | null = null;

/** loads the Cross index + V12 fallback map once; resolves safely if V12 map is absent */
export function loadCrossIcons(): Promise<CrossIconIndex> {
  return (crossLoad ??= Promise.all([
    fetch(bustAssetJson(`${UI_BASE}/cross/icons/index.json`))
      .then((r) => (r.ok ? (r.json() as Promise<CrossIconIndex>) : Promise.reject(new Error(`HTTP ${r.status}`))))
      .catch((e) => { console.warn("[icons] cross", e); return { atlases: {}, icons: {}, goods: {}, maps: {}, cards: {}, cardSets: {}, byName: {} }; }),
    fetch(bustAssetJson(`${UI_BASE}/icons/v12-map.json`))
      .then((r) => (r.ok ? (r.json() as Promise<V12IconMap>) : { icons: {}, goods: {} }))
      .catch(() => ({ icons: {}, goods: {} })),
  ]).then(([j, v12]) => {
    v12Map = { icons: v12?.icons ?? {}, goods: v12?.goods ?? {} };
    if (Object.keys(v12Map.icons).length === 0) crossLoad = null;
    console.info(`[icons] cross:${Object.keys(j.icons).length} goods:${Object.keys(j.goods).length} v12:${Object.keys(v12Map.icons).length}`);
    return (cross = j);
  }));
}

/** the Cross index once loaded (null before) */
export const crossIcons = (): CrossIconIndex | null => cross;

/** Loads the Cross index once and names the items by its pef keys (itemNames level 4). */
export function loadIconIndex(): Promise<void> {
  return loadCrossIcons().then((ix) => {
    const names: Record<string, string> = {};
    for (const [id, v] of Object.entries(ix.icons)) if (v.name) names[id] = v.name;
    setIconNames(names);
  });
}

const BERET_ICON_FALLBACK: Readonly<Record<number, string>> = {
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

export const LEGACY_ITEM_ICON_ALIAS: Readonly<Record<number, number>> = {
  104055: 104054, // Kriss Vector SV (legacy VIP ID -> canonical DualSMG icon ID)
  301040: 315005, // BoneKnife GRS (legacy single ID -> canonical DualKnife icon ID)
};

/** Resolves legacy/Glacier aliases to the canonical icon ItemID. */
export function canonicalIconId(itemId: number): number {
  const mapped = LEGACY_ITEM_ICON_ALIAS[itemId] ?? glacierIconAlias(itemId);
  if (mapped !== itemId) return mapped;
  if (isNeonWeaponId(itemId) && cross && !cross.icons[itemId] && !cross.goods[itemId]) {
    return neonIconAlias(itemId);
  }
  return itemId;
}

/** the item's cell (icons, then goods; coupon 17 DD GGG -> its function item 16 00 GGG; V12 fallback); null before the index loads */
export function iconOf(itemId: number): CrossRect | null {
  if (!cross || !itemId) return null;
  const resolvedId = canonicalIconId(itemId);
  const r = cross.icons[resolvedId] ?? cross.goods[resolvedId];
  if (r) return r;
  // coupon 17 DD GGG (DD days; shop offers use DD = 00) activates the function item 16 00 GGG: same icon
  if (Math.floor(resolvedId / 100000) === 17) return iconOf(1600000 + (resolvedId % 1000));
  const v = v12Map.icons[resolvedId] ?? v12Map.goods[resolvedId];
  if (v) {
    return { sheet: v.p, x: 0, y: 0, w: v.w, h: v.h, status: "v12", atlas: "", family: "v12" };
  }
  if (Math.floor(resolvedId / 100000) === 27) {
    const berets = cross.byName?.beret;
    if (berets) {
      const key = BERET_ICON_FALLBACK[resolvedId];
      if (key && berets[key]) return berets[key];
    }
    return null;
  }
  return null;
}

/** Item class name for the no-icon card (server ItemClass, Plugin.Core/Enums/ItemClass.cs) [RECRIADO]. */
export function noIconLabel(itemId: number): string {
  const c = Math.floor(itemId / 100000);
  if (c >= 9 && c <= 14) return ["Seragam", "Celana", "Sarung Tangan", "Sabuk", "Holster", "Skin"][c - 9];
  return ({ 6: "Karakter", 7: "Helm", 8: "Topeng", 15: "Dino", 16: "Maintenance", 17: "Sekali Pakai", 18: "Kupon", 20: "Poin", 22: "Kartu Misi", 26: "Kartu Misi", 27: "Baret", 28: "Box",
    30: "Aksesori", 32: "Emblem", 33: "Emblem", 34: "Name Card", 35: "Name Card", 36: "Battle Pass" } as Record<number, string>)[c] ?? "Item";
}

interface HdSheetEntry {
  img: HTMLImageElement;
  ok: boolean;
  hdCanvas?: HTMLCanvasElement;
  waiters: Set<() => void>;
}
const hdSheets = new Map<string, HdSheetEntry>();

const PACK_ASSETS_CACHE = "pb-asset-packs-v2";
const packBlobUrls = new Map<string, string>();
const packBlobWaiters = new Map<string, Set<() => void>>();

if (typeof window !== "undefined") {
  window.addEventListener("pb-pack-cache-updated", () => {
    for (const u of packBlobUrls.values()) {
      try { URL.revokeObjectURL(u); } catch { /* ignore */ }
    }
    packBlobUrls.clear();
    packBlobWaiters.clear();
  });
}

function isTouchViewport(): boolean {
  if (typeof window === "undefined") return false;
  return (window.matchMedia?.("(pointer: coarse)").matches ?? false)
    || (/Android|iPhone|iPad|iPod/i.test(navigator.userAgent) && navigator.maxTouchPoints > 0);
}

function resolvePackSheetUrl(logicalUrl: string, onReady: () => void): string | null {
  if (!isNativeAppCache() || typeof caches === "undefined") return null;
  const cached = packBlobUrls.get(logicalUrl);
  if (cached) return cached;
  let waiters = packBlobWaiters.get(logicalUrl);
  if (waiters) {
    waiters.add(onReady);
    return null;
  }
  waiters = new Set([onReady]);
  packBlobWaiters.set(logicalUrl, waiters);
  void (async () => {
    try {
      const exists = await caches.has(PACK_ASSETS_CACHE);
      if (!exists) return;
      const cache = await caches.open(PACK_ASSETS_CACHE);
      const hit = (await cache.match(assetUrl(logicalUrl))) ?? (await cache.match(logicalUrl));
      if (!hit) return;
      const blobUrl = URL.createObjectURL(await hit.blob());
      packBlobUrls.set(logicalUrl, blobUrl);
      const list = [...(packBlobWaiters.get(logicalUrl) ?? [])];
      for (const fn of list) fn();
    } catch {
      // ignore missing/corrupt entry and leave network fallback intact
    } finally {
      packBlobWaiters.delete(logicalUrl);
    }
  })();
  return null;
}

/** Builds a cached 2x GPU-smoothed canvas from a loaded icon atlas sheet (skipped on touch/mobile to save memory & CPU). */
function buildHdSheet(img: HTMLImageElement): HTMLCanvasElement | undefined {
  if (typeof document === "undefined" || isTouchViewport() || !img.naturalWidth || !img.naturalHeight) return undefined;
  const sw = img.naturalWidth, sh = img.naturalHeight;
  const dw = sw * 2, dh = sh * 2;
  const cv = document.createElement("canvas");
  cv.width = dw;
  cv.height = dh;
  const ctx = cv.getContext("2d");
  if (!ctx) return undefined;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, 0, 0, dw, dh);
  return cv;
}

function getHdAtlas(url: string, onReady: () => void): HTMLCanvasElement | HTMLImageElement | null {
  if (typeof Image === "undefined" || typeof document === "undefined") return null;
  let ent = hdSheets.get(url);
  if (!ent) {
    const img = new Image();
    img.crossOrigin = "anonymous";
    ent = { img, ok: false, waiters: new Set([onReady]) };
    hdSheets.set(url, ent);
    img.onload = () => {
      ent!.ok = true;
      ent!.hdCanvas = buildHdSheet(img);
      const ws = [...ent!.waiters];
      ent!.waiters.clear();
      for (const fn of ws) fn();
    };
    img.onerror = () => {
      ent!.waiters.clear();
    };
    img.src = url;
    return null;
  }
  if (!ent.ok) {
    ent.waiters.add(onReady);
    return null;
  }
  return ent.hdCanvas ?? ent.img;
}

function stagePixelScale(el: HTMLElement): number {
  const design = el.closest?.(".pbui-design") as HTMLElement | null;
  const raw = design ? Number(design.style.getPropertyValue("--pb-stage-scale")) : 1;
  const st = Number.isFinite(raw) && raw > 1 ? raw : 1;
  const dpr = typeof window !== "undefined" ? (window.devicePixelRatio || 1) : 1;
  return Math.min(3.5, Math.max(1.5, st * dpr));
}

function paintHdCanvas(el: HTMLElement, r: CrossRect, url: string, dw: number, dh: number): void {
  if (typeof document === "undefined" || typeof el.querySelector !== "function") return;
  const paintKey = `${url}|${r.x},${r.y},${r.w},${r.h}|${Math.round(dw)}x${Math.round(dh)}`;
  el.dataset.hdIconKey = paintKey;
  const draw = () => {
    if (el.dataset.hdIconKey !== paintKey) return;
    const src = getHdAtlas(url, draw);
    if (!src) return;
    let cv = el.querySelector<HTMLCanvasElement>(":scope > canvas.cx-hd-canvas");
    if (!cv) {
      cv = document.createElement("canvas");
      cv.className = "cx-hd-canvas";
      cv.style.cssText = "position:absolute;inset:0;width:100%;height:100%;pointer-events:none;display:block;";
      el.appendChild(cv);
    }
    const k = stagePixelScale(el);
    const cw = Math.max(1, Math.round(dw * k));
    const ch = Math.max(1, Math.round(dh * k));
    if (cv.width !== cw || cv.height !== ch) {
      cv.width = cw;
      cv.height = ch;
    }
    const g = cv.getContext("2d");
    if (!g) return;
    g.clearRect(0, 0, cw, ch);
    g.imageSmoothingEnabled = true;
    g.imageSmoothingQuality = "high";
    const scaleFactor = src instanceof HTMLCanvasElement ? 2 : 1;
    g.drawImage(src, r.x * scaleFactor, r.y * scaleFactor, r.w * scaleFactor, r.h * scaleFactor, 0, 0, cw, ch);
    // Keep CSS background empty once crisp HD canvas is painted so subpixel double-edges never show.
    el.style.backgroundImage = "none";
  };
  draw();
}

/**
 * Paints cell `r` into `el` (absolute, inside a bw x bh box). The exe sets the cell as the control's texture coords, so a
 * box of the cell's size shows it 1:1; a box of another size (weImageDummy 512x280, shopWeaponDummy 203x55) gets the cell
 * fitted and centred, aspect kept [INFERIDO]. `el` is resized to the cell so the atlas neighbours never show.
 */
export function paintRect(el: HTMLElement, r: CrossRect, bw: number, bh: number): void {
  // item_cha_27 (Wraith) and item_cha_42 (Hwarang) are missing from cross.atlases; all PB Cross sheets are 512x512.
  const a = r.atlas ? (cross?.atlases[r.atlas] ?? { sheet: r.sheet, w: 512, h: 512 }) : undefined;
  const s = Math.min(bw / r.w, bh / r.h);
  const dw = r.w * s, dh = r.h * s;
  const url = `${UI_BASE}/${r.sheet}`;
  el.dataset.sheetLogical = url;
  const applyBg = (sheetUrl: string) => {
    el.style.backgroundImage = `url("${sheetUrl}")`;
  };
  const packUrl = resolvePackSheetUrl(url, () => {
    const resolved = packBlobUrls.get(url);
    if (resolved && el.isConnected && el.dataset.sheetLogical === url && !el.dataset.hdIconKey) {
      applyBg(resolved);
    }
  });
  const activeUrl = packUrl ?? url;
  if (!packUrl) keepImage(url);
  el.classList.remove("pbui-missing", "pbui-noicon");
  el.parentElement?.classList.remove("pbui-missing");
  delete el.dataset.noicon;
  delete el.dataset.status;
  el.title = "";
  Object.assign(el.style, {
    left: `${(bw - dw) / 2}px`, top: `${(bh - dh) / 2}px`, width: `${dw}px`, height: `${dh}px`,
    backgroundRepeat: "no-repeat",
    backgroundSize: a ? `${a.w * s}px ${a.h * s}px` : `${dw}px ${dh}px`,
    backgroundPosition: a ? `${-r.x * s}px ${-r.y * s}px` : "0px 0px",
  });
  applyBg(activeUrl);
  const skipHdCanvas = isTouchViewport() || Boolean(el.closest?.(".neon-root, .nm-root, .neon-shop-card, .neon-item-iconbox, .neon-inv-slot-ico"));
  if (skipHdCanvas) {
    delete el.dataset.hdIconKey;
    if (typeof el.querySelector === "function") el.querySelector(":scope > canvas.cx-hd-canvas")?.remove();
  } else {
    paintHdCanvas(el, r, activeUrl, dw, dh);
  }
}

export function weaponIconFilter(itemId: number): string {
  if (isGlacierWeaponId(itemId)) {
    return "drop-shadow(0 0 8px rgba(82,200,255,0.95)) drop-shadow(0 0 2px rgba(255,255,255,0.65)) saturate(1.55) hue-rotate(176deg) brightness(1.12) contrast(1.06)";
  }
  if (isNeonWeaponId(itemId)) {
    return "drop-shadow(0 0 8px rgba(0,229,255,0.85)) saturate(1.12) contrast(1.04)";
  }
  return "";
}

/**
 * The item's icon in `el` (a bw x bh box, default the element's own box). No cell in the Cross index: the neutral card with
 * the item class name [RECRIADO]. The exe hides the control instead (SetCharacterShape 0x7a6ef4 / 0x7a7237, SetWeaponSelectMark
 * 0x7a6d61: vf 0x110 (0)) [INFERIDO for the card].
 */
export function paintIcon(el: HTMLElement, itemId: number, bw = el.clientWidth, bh = el.clientHeight): void {
  const r = iconOf(itemId);
  if (r) {
    paintRect(el, r, bw || r.w, bh || r.h);
    el.style.filter = weaponIconFilter(itemId);
    return;
  }
  delete el.dataset.hdIconKey;
  if (typeof el.querySelector === "function") el.querySelector(":scope > canvas.cx-hd-canvas")?.remove();
  Object.assign(el.style, { left: "0", top: "0", width: "", height: "", backgroundImage: "", backgroundPosition: "", backgroundSize: "", filter: "" });
  el.classList.remove("pbui-missing");
  el.parentElement?.classList.remove("pbui-missing");
  el.classList.add("pbui-noicon");
  el.dataset.noicon = noIconLabel(itemId);
  el.title = `[RECREATED] no icon for ${itemId}`;
}
