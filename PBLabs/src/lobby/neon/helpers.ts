import { mapFromRoomMapId } from "../../config.ts";
import { CLAN_MARK_DEFAULT, drawClanMark } from "../clanMark.ts";
import type { Chrome } from "../core/model.ts";
import { rankName, titleDef, titleName } from "../core/titleLogic.ts";
import { markAtlas } from "../screensCross/clanMarkView.ts";
import { RANK_EXP } from "../screensCross/crossMap.ts";
import type { WeaponStats } from "../screensCross/pages/common.ts";
import { crossIcons, loadCrossIcons, noIconLabel, paintIcon } from "../screens/icons.ts";
import { GLACIER_SHOP_IDS } from "../../weapons/glacierSeries.ts";
import { NEON_SHOP_IDS } from "../../weapons/neonSeries.ts";

export const BRAND_LOGO_URL = "/assets/ui/cross/brand/logo.png?v=20261201b";
export const BRAND_ICON_URL = "/assets/ui/cross/brand/icon.png?v=20261201b";
export const RANK_ATLAS_URL = "/assets/ui/cross/atlas/interface_level_icon.png";
export const TITLE_ATLAS_URL = "/assets/ui/cross/atlas/interface_name_icon.png";
export const BADGE_ATLAS_URL = "/assets/ui/cross/atlas/main_ui_source02.png";
export const GLACIER_ITEM_IDS = new Set<number>(GLACIER_SHOP_IDS);
export const NEON_ITEM_IDS = new Set<number>(NEON_SHOP_IDS);
export const LIMITED_ITEM_IDS = new Set<number>([106271, 103623]);
export const SPECIAL_ITEM_IDS = new Set<number>([
  103543, 103544, 103787, 103274, 103336, 202115, 202175, 301453,
  103221, 103252, 105148,
  103051, 103088, 103099, 104054, 104079, 105052, 106026, 110005, 202025, 202038, 202071, 301022, 315005,
  103063, 103130, 104005, 104134, 105120, 301017, 301004,
]);

const PB_RANK_NAMES: readonly string[] = [
  "Trainee",
  "Senior Trainee",
  "Private",
  "Corporal",
  "Sergeant",
  "Staff Sgt. Grade 1",
  "Staff Sgt. Grade 2",
  "Staff Sgt. Grade 3",
  "Sgt. 1st Class Grade 1",
  "Sgt. 1st Class Grade 2",
  "Sgt. 1st Class Grade 3",
  "Sgt. 1st Class Grade 4",
  "Master Sgt. Grade 1",
  "Master Sgt. Grade 2",
  "Master Sgt. Grade 3",
  "Master Sgt. Grade 4",
  "Master Sgt. Grade 5",
  "2nd Lt. Grade 1",
  "2nd Lt. Grade 2",
  "2nd Lt. Grade 3",
  "2nd Lt. Grade 4",
  "1st Lt. Grade 1",
  "1st Lt. Grade 2",
  "1st Lt. Grade 3",
  "1st Lt. Grade 4",
  "1st Lt. Grade 5",
  "Captain Grade 1",
  "Captain Grade 2",
  "Captain Grade 3",
  "Captain Grade 4",
  "Captain Grade 5",
  "Major Grade 1",
  "Major Grade 2",
  "Major Grade 3",
  "Major Grade 4",
  "Major Grade 5",
  "Lt. Col. Grade 1",
  "Lt. Col. Grade 2",
  "Lt. Col. Grade 3",
  "Lt. Col. Grade 4",
  "Lt. Col. Grade 5",
  "Colonel Grade 1",
  "Colonel Grade 2",
  "Colonel Grade 3",
  "Colonel Grade 4",
  "Colonel Grade 5",
  "Brigadier",
  "Major General",
  "Lt. General",
  "General",
  "Commander",
  "Hero",
  "Rank 52",
  "Game Master",
  "Moderator",
  "VIP",
];

export function esc(s: string): string {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" }[c] ?? c));
}

export const fmtInt = (n: number): string => Math.trunc(n).toLocaleString("id-ID");

export function brandLogoHtml(heightPx = 30, extraClass = ""): string {
  const fallbackFont = Math.max(15, Math.round(heightPx * 0.62));
  return `<img src="${BRAND_LOGO_URL}" class="neon-brand-logo ${extraClass}" style="height:${heightPx}px;" alt="NEON PLAY" onerror="var d=document.createElement('span');d.className='neon-logo';d.style.fontSize='${fallbackFont}px';d.innerHTML='NEON <em>PLAY</em>';this.replaceWith(d);">`;
}

export function rankIconHtml(rank: number, size = 20): string {
  const r = Number.isFinite(rank) ? Math.max(0, Math.min(55, Math.trunc(rank))) : 0;
  const col = r % 10;
  const row = Math.floor(r / 10);
  const scale = size / 24;
  const bg = (256 * scale).toFixed(2);
  const x = (col * 24 * scale).toFixed(2);
  const y = (row * 24 * scale).toFixed(2);
  return `<span class="neon-rank-ico" title="${esc(rankDisplay(r))}" style="width:${size}px;height:${size}px;background-image:url('${RANK_ATLAS_URL}');background-size:${bg}px ${bg}px;background-position:-${x}px -${y}px;"></span>`;
}

export function titleIconHtml(titleId: number, size = 32): string {
  const def = titleDef(titleId);
  const idx = Math.max(0, Math.min(43, (def?.set ?? 1) - 1));
  const col = idx % 9;
  const row = Math.floor(idx / 9);
  const u = col * 55;
  const v = 132 + row * 51;
  const w = size;
  const h = Math.round(size * (50 / 54));
  const scale = w / 54;
  const bg = (512 * scale).toFixed(2);
  const x = (u * scale).toFixed(2);
  const y = (v * scale).toFixed(2);
  const label = def ? titleName(def) : "Gelar";
  return `<span class="neon-title-sprite" title="${esc(label)}" style="width:${w}px;height:${h}px;background-image:url('${TITLE_ATLAS_URL}');background-size:${bg}px ${bg}px;background-position:-${x}px -${y}px;"></span>`;
}

const BADGE_UVS: readonly [number, number, number, number][] = [
  [166, 460, 46, 15], // 0: Ribbon
  [214, 447, 52, 47], // 1: Ensign
  [258, 447, 52, 47], // 2: Medal
  [306, 447, 52, 47], // 3: Master Medal
];

export function badgeIconHtml(kind: 0 | 1 | 2 | 3, size = 18): string {
  const [u, v, rw, rh] = BADGE_UVS[kind] ?? BADGE_UVS[0];
  const scale = size / Math.max(rw, rh);
  const w = Math.max(10, Math.round(rw * scale));
  const h = Math.max(8, Math.round(rh * scale));
  const bg = (512 * scale).toFixed(2);
  const x = (u * scale).toFixed(2);
  const y = (v * scale).toFixed(2);
  return `<span class="neon-badge-sprite" style="width:${w}px;height:${h}px;background-image:url('${BADGE_ATLAS_URL}');background-size:${bg}px ${bg}px;background-position:-${x}px -${y}px;"></span>`;
}

const CLAN_FALLBACK_SVG = `<svg viewBox="0 0 64 64" width="100%" height="100%" fill="none" aria-hidden="true">
  <defs>
    <linearGradient id="cg-bg" x1="8" y1="6" x2="56" y2="58" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#38BDF8" stop-opacity="0.28"/>
      <stop offset="100%" stop-color="#E11D48" stop-opacity="0.22"/>
    </linearGradient>
    <linearGradient id="cg-rim" x1="8" y1="6" x2="56" y2="58" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#38BDF8"/>
      <stop offset="55%" stop-color="#FACC15"/>
      <stop offset="100%" stop-color="#FB7185"/>
    </linearGradient>
  </defs>
  <path d="M32 5L54 14V31C54 44.5 44.3 54.4 32 59C19.7 54.4 10 44.5 10 31V14L32 5Z" fill="url(#cg-bg)" stroke="url(#cg-rim)" stroke-width="2.5"/>
  <path d="M32 12L47 18.5V30.5C47 40.2 40.4 47.4 32 51C23.6 47.4 17 40.2 17 30.5V18.5L32 12Z" fill="#0F172A" fill-opacity="0.72" stroke="rgba(255,255,255,0.18)" stroke-width="1.2"/>
  <path d="M32 19L35.2 26.8L43.5 27.6L37.2 33.1L39.1 41.2L32 36.9L24.9 41.2L26.8 33.1L20.5 27.6L28.8 26.8L32 19Z" fill="#FACC15" stroke="#F59E0B" stroke-width="1"/>
</svg>`;

export function paintClanMarkEl(box: HTMLElement, logo: number | null | undefined, size = 64, onReady?: () => void): void {
  box.innerHTML = "";
  box.style.width = `${size}px`;
  box.style.height = `${size}px`;
  box.style.display = "inline-flex";
  box.style.alignItems = "center";
  box.style.justifyContent = "center";
  box.style.position = "relative";
  box.style.flexShrink = "0";

  const valid = logo != null && logo !== 0 && logo !== CLAN_MARK_DEFAULT;
  const atlas = valid ? markAtlas(onReady) : null;
  if (!valid || !atlas) {
    box.innerHTML = CLAN_FALLBACK_SVG;
    return;
  }

  const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
  const px = Math.round(size * dpr);
  const cv = document.createElement("canvas");
  cv.width = px;
  cv.height = px;
  cv.style.width = `${size}px`;
  cv.style.height = `${size}px`;
  cv.style.display = "block";
  const g = cv.getContext("2d");
  if (!g || !drawClanMark(g, logo, 0, 0, px, atlas)) {
    box.innerHTML = CLAN_FALLBACK_SVG;
    return;
  }
  box.appendChild(cv);
}

const MAP_SLUG_FALLBACK: Record<number, string> = {
  4: "nstation",
  36: "metro",
  12: "burninghall",
  13: "downtown",
  14: "luxville",
};

export function mapThumbUrl(mapId: number): string {
  const id = mapFromRoomMapId(mapId) || MAP_SLUG_FALLBACK[mapId] || "nstation";
  const slug = id === "construction" ? "redrock" : id;
  return `/assets/ui/cross/loading/${slug}_red.png`;
}

export const MAP_FALLBACK_IMG = "/assets/ui/cross/loading/loading.png";

export function rankDisplay(rank: number): string {
  const r = Number.isFinite(rank) ? Math.max(0, Math.min(55, Math.trunc(rank))) : 0;
  const localized = rankName(r).trim();
  if (localized && !/^\d+$/.test(localized)) return localized;
  return PB_RANK_NAMES[r] ?? `Rank ${r}`;
}

export interface ExpProgressInfo {
  exp: number;
  pct: number;
  text: string;
  pctLabel: string;
  totalText: string;
}

export function expProgressInfo(expRaw: number | string, rank: number): ExpProgressInfo {
  const exp = Math.max(0, Math.trunc(Number(expRaw) || 0));
  const r = Number.isFinite(rank) ? Math.max(0, Math.min(55, Math.trunc(rank))) : 0;
  const totalText = fmtInt(exp);
  if (r >= 51) {
    return { exp, pct: 100, text: `Total EXP ${totalText}`, pctLabel: "MAX", totalText };
  }
  if (r >= 45) {
    return { exp, pct: 100, text: `Total EXP ${totalText}`, pctLabel: "100%", totalText };
  }
  const base = RANK_EXP[r] ?? 0;
  const next = RANK_EXP[r + 1] ?? base;
  const need = Math.max(1, next - base);
  const cur = Math.max(0, exp - base);
  const pct = Math.max(0, Math.min(100, Math.floor((cur * 100) / need)));
  return {
    exp,
    pct,
    text: `${fmtInt(cur)} / ${fmtInt(need)}`,
    pctLabel: `${pct}%`,
    totalText,
  };
}

function formatRecordId(rec: string): string {
  if (!rec) return "0M / 0K";
  const m = rec.match(/^(\d+)\s*[Vv]\s+(\d+)\s*[Dd]$/);
  return m ? `${m[1]}M / ${m[2]}K` : rec;
}

export function renderPlayerStatusCardHtml(chr: Chrome, opts?: { compact?: boolean; subNote?: string }): string {
  const expInfo = expProgressInfo(chr.expText, chr.rank);
  const rName = rankDisplay(chr.rank);
  const recStr = formatRecordId(chr.record);
  const kdStr = chr.kd || "0/0";
  const hsStr = chr.headshot || "0%";

  if (opts?.compact) {
    return `
      <div class="nm-ps-ident">
        ${rankIconHtml(chr.rank, 22)}
        <div class="nm-ps-namewrap">
          <div class="nm-ps-namerow">
            <span class="nm-ps-nick">${esc(chr.nickname || "Prajurit")}</span>
            ${chr.clan ? `<span class="neon-badge-ready" style="font-size:10px;padding:1px 5px;">[${esc(chr.clan)}]</span>` : ""}
          </div>
          <div class="nm-ps-rank">${esc(rName)}</div>
        </div>
      </div>
      <div class="nm-exp-wrap" title="EXP Total: ${esc(expInfo.totalText)}">
        <div class="nm-exp-top">
          <span class="nm-exp-lbl">EXP</span>
          <span class="nm-exp-val neon-num">${esc(expInfo.text)} · <strong>${esc(expInfo.pctLabel)}</strong></span>
        </div>
        <div class="nm-exp-bar"><div class="nm-exp-fill" style="width:${expInfo.pct}%;"></div></div>
      </div>
      <div class="nm-ps-stats neon-num">
        <span class="nm-ps-pill" title="Menang / Kalah">M/K <strong>${esc(recStr)}</strong></span>
        <span class="nm-ps-pill" title="Kill / Death">K/D <strong>${esc(kdStr)}</strong></span>
        <span class="nm-ps-pill" title="Headshot">HS <strong>${esc(hsStr)}</strong></span>
      </div>`;
  }

  return `
    <div class="neon-player-chip neon-player-status">
      <div class="neon-ps-head">
        ${rankIconHtml(chr.rank, 28)}
        <div class="neon-ps-head-text">
          <div class="neon-ps-title-row">
            <span class="neon-ps-nick">${esc(chr.nickname || "Prajurit")}</span>
            ${chr.clan ? `<span class="neon-badge-ready">[${esc(chr.clan)}]</span>` : ""}
          </div>
          <div class="neon-ps-rank">${esc(rName)}</div>
        </div>
      </div>
      <div class="neon-ps-exp-block" title="Total EXP: ${esc(expInfo.totalText)}">
        <div class="neon-ps-exp-row">
          <span class="neon-ps-exp-lbl">EXP</span>
          <span class="neon-ps-exp-val neon-num">${esc(expInfo.text)} · <strong>${esc(expInfo.pctLabel)}</strong></span>
        </div>
        <div class="neon-exp-bar"><div class="neon-exp-fill" style="width:${expInfo.pct}%;"></div></div>
      </div>
      <div class="neon-stat-row neon-num">
        <span class="neon-stat-pill"><span>M/K</span><strong>${esc(recStr)}</strong></span>
        <span class="neon-stat-pill"><span>K/D</span><strong>${esc(kdStr)}</strong></span>
        <span class="neon-stat-pill"><span>HS</span><strong>${esc(hsStr)}</strong></span>
      </div>
      ${opts?.subNote ? `<div class="neon-ps-subnote">${esc(opts.subNote)}</div>` : ""}
    </div>`;
}

export function renderSignalHtml(pingMs: number | null): string {
  const ms = pingMs ?? 0;
  const cls = ms <= 0 ? "good" : ms < 55 ? "good" : ms < 110 ? "mid" : "bad";
  const bars = ms <= 0 ? 4 : ms < 45 ? 4 : ms < 80 ? 3 : ms < 130 ? 2 : 1;
  const spans = [1, 2, 3, 4].map((i) => `<span class="${i <= bars ? "on" : ""}"></span>`).join("");
  const label = ms > 0 ? `${Math.round(ms)} ms` : "Stabil";
  return `<span class="neon-sig ${cls}">${spans}</span><span class="neon-num">${label}</span>`;
}

export function paintItemBox(box: HTMLElement, itemId: number, w = 160, h = 68): void {
  box.innerHTML = "";
  if (!itemId) return;
  const isGlacier = GLACIER_ITEM_IDS.has(itemId);
  const isNeonSeries = !isGlacier && NEON_ITEM_IDS.has(itemId);
  const isLimited = !isGlacier && !isNeonSeries && LIMITED_ITEM_IDS.has(itemId);
  const isSpecial = !isGlacier && !isNeonSeries && !isLimited && SPECIAL_ITEM_IDS.has(itemId);
  if (isGlacier) {
    box.style.borderColor = "rgba(120,216,255,0.78)";
    box.style.boxShadow = "inset 0 0 18px rgba(56,189,248,0.22), 0 0 12px rgba(120,216,255,0.24)";
    const tag = document.createElement("span");
    tag.className = "neon-glacier-tag";
    tag.textContent = "❄ GLACIER";
    box.appendChild(tag);
  } else if (isNeonSeries) {
    box.style.borderColor = "rgba(0,245,255,0.78)";
    box.style.boxShadow = "inset 0 0 18px rgba(0,245,255,0.22), 0 0 12px rgba(255,43,214,0.28)";
    const tag = document.createElement("span");
    tag.className = "neon-series-tag";
    tag.textContent = "⚡ NEON";
    box.appendChild(tag);
  } else if (isLimited) {
    box.style.borderColor = "rgba(34,229,245,0.65)";
    box.style.boxShadow = "inset 0 0 18px rgba(34,229,245,0.18), 0 0 10px rgba(236,72,153,0.16)";
    const tag = document.createElement("span");
    tag.className = "neon-limited-tag";
    tag.textContent = "LIMITED";
    box.appendChild(tag);
  } else if (isSpecial) {
    box.style.borderColor = "rgba(250,204,21,0.45)";
    box.style.boxShadow = "inset 0 0 14px rgba(250,204,21,0.12)";
    const tag = document.createElement("span");
    tag.className = "neon-special-tag";
    tag.textContent = "SPESIAL";
    box.appendChild(tag);
  }
  const holder = document.createElement("div");
  holder.style.cssText = `position:relative;width:${w}px;height:${h}px;flex-shrink:0;pointer-events:none;`;
  box.appendChild(holder);
  const draw = () => {
    paintIcon(holder, itemId, w, h);
    if (holder.classList.contains("pbui-noicon")) {
      holder.style.cssText = "display:flex;align-items:center;justify-content:center;width:100%;height:100%;font-size:12px;font-weight:800;color:#94A3B8;text-align:center;";
      holder.textContent = noIconLabel(itemId);
    } else {
      // Parent container (.neon-item-iconbox / .neon-inv-slot-ico) centers holder via flexbox; clear paintRect left/top offset so icons stay centered.
      holder.style.left = "0px";
      holder.style.top = "0px";
    }
  };
  if (crossIcons()) draw();
  else void loadCrossIcons().then(draw);
}

let latestPingMs: number | null = null;
export function setCurrentPingMs(ms: number | null): void {
  latestPingMs = ms;
}
export function currentPingMs(): number | null {
  return latestPingMs;
}

export interface ShowroomViewOpts {
  onRotateChara?: (deltaRad: number) => void;
  onResetChara?: () => void;
  statsCollapsed?: boolean;
  onToggleStats?: () => void;
  liteMode?: boolean;
  onEnable3d?: () => void;
  onPreviewChange?: () => void;
}

export interface ItemStatsCardOpts {
  name: string;
  subline?: string;
  badgeHtml?: string;
  desc?: string;
  stats: WeaponStats | null;
  collapsed?: boolean;
}

function statGaugeCell(label: string, pct: number, valText: string): string {
  const fill = pct >= 0 ? Math.max(0, Math.min(100, pct)) : 0;
  return `
    <div class="neon-istat-cell">
      ${fill > 0 ? `<span class="neon-istat-fill" style="width:${fill}%;"></span>` : ""}
      <span class="neon-istat-lbl">${esc(label)}</span>
      <span class="neon-istat-val neon-num">${esc(valText)}</span>
    </div>`;
}

function statTextCell(label: string, valText: string): string {
  return `
    <div class="neon-istat-cell">
      <span class="neon-istat-lbl">${esc(label)}</span>
      <span class="neon-istat-val neon-num">${esc(valText)}</span>
    </div>`;
}

export function renderItemStatsCardHtml(opts: ItemStatsCardOpts): string {
  const { name, subline, badgeHtml, desc, stats, collapsed } = opts;
  const rowsHtml = stats && !collapsed ? `
    <div class="neon-istats-grid">
      ${statGaugeCell("Damage", stats.gauge.damage, stats.text.damage)}
      ${statGaugeCell("Kec. Tembak", stats.gauge.rate, stats.text.rate)}
      ${statGaugeCell("Kontrol", stats.gauge.hit, stats.text.hit)}
      ${statTextCell("Amunisi", stats.text.ammo)}
      ${statGaugeCell("Recoil V", stats.gauge.vRecoil, stats.text.vRecoil)}
      ${statGaugeCell("Recoil H", stats.gauge.hRecoil, stats.text.hRecoil)}
      ${statGaugeCell("Mobilitas", stats.gauge.speed, stats.text.speed)}
      ${statTextCell("Jangkauan", stats.text.range)}
    </div>` : "";

  return `
    <div class="neon-istats-card">
      <div class="neon-istats-head">
        <div style="min-width:0;flex:1;">
          <div class="neon-istats-title-row">
            <strong class="neon-istats-title">${esc(name)}</strong>
            ${badgeHtml ?? ""}
          </div>
          ${subline ? `<div class="neon-istats-sub">${subline}</div>` : ""}
        </div>
        ${stats ? `<button type="button" class="neon-istats-toggle" data-istats-toggle title="${collapsed ? "Tampilkan statistik" : "Sembunyikan statistik"}">${collapsed ? "▴" : "▾"}</button>` : ""}
      </div>
      ${desc && !collapsed ? `<div class="neon-istats-desc">${esc(desc)}</div>` : ""}
      ${rowsHtml}
    </div>`;
}

export function bindCharaDragZone(
  el: HTMLElement,
  onRotate?: (deltaRad: number) => void,
  onReset?: () => void,
): void {
  if (!onRotate) return;
  let dragX: number | null = null;
  const move = (e: PointerEvent) => {
    if (dragX === null) return;
    const dx = (e.clientX - dragX) * 0.012;
    dragX = e.clientX;
    if (dx !== 0) onRotate(dx);
  };
  const release = () => {
    if (dragX === null) return;
    dragX = null;
    el.style.cursor = "grab";
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", release);
    window.removeEventListener("pointercancel", release);
  };
  el.style.cursor = "grab";
  el.addEventListener("pointerdown", (e) => {
    if (e.target instanceof HTMLElement && e.target.closest("button, a, input, select")) return;
    e.preventDefault();
    dragX = e.clientX;
    el.style.cursor = "grabbing";
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", release);
    window.addEventListener("pointercancel", release);
  });
  if (onReset) {
    el.addEventListener("dblclick", (e) => {
      if (e.target instanceof HTMLElement && e.target.closest("button, a, input, select")) return;
      onReset();
    });
  }
}
