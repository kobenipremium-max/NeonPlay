// Clean AAA PB NEON full-bleed battle loading screen with live progress bar.
import { MAP_LABELS, mapIndexEntry, type MapId } from "../config.ts";

export interface BattleLoadingInfo {
  map: string;
  /** room stage ordinal (STAGE_ID & 0xff) */
  mapId: number;
  /** bot room */
  ai: boolean;
  /** local slot % 2: 0 = red, 1 = blue */
  team: 0 | 1;
  /** display mode label (e.g. "Deathmatch", "Bomb Mission") */
  mode?: string;
  /** total room slots (e.g. 16 -> 8v8) */
  slots?: number;
}

const NEON_LOADING_ART: Record<string, string> = {
  nstation: "nstation",
  mstation: "nstation",
  metro: "nstation",
  weststation: "nstation",
  easternroad: "nstation",
  eastern_road: "nstation",
  rushhour: "nstation",
  pumpkinhollow: "nstation",
  burninghall: "burninghall",
  burning_hall: "burninghall",
  saintmansion: "burninghall",
  saint_mansion: "burninghall",
  housemuseum: "burninghall",
  hospital: "burninghall",
  dinolab: "burninghall",
  breedingnest: "burninghall",
  construction: "burninghall",
  construction2: "burninghall",
  luxville: "luxville",
  hotelcamouflage: "luxville",
  shoppingcenter: "luxville",
  taipeicitymall: "luxville",
  safari: "luxville",
  safari2: "luxville",
  machupichu: "luxville",
  angkorruins: "luxville",
  downtown: "downtown",
  downtown2: "downtown",
  uptown: "downtown",
  d_uptown: "downtown",
  rothenvillage: "downtown",
  giran2: "downtown",
  grandbazaar: "downtown",
  ramparttown: "downtown",
  dragonalley: "downtown",
  deadtown: "downtown",
  blowcity: "blowcity",
  blowing_city: "blowcity",
  blow_city: "blowcity",
  breakdown: "blowcity",
  d_breakdown: "blowcity",
  stormtube: "blowcity",
  watercomplex: "blowcity",
  sewerage: "blowcity",
  hardrock: "blowcity",
  under23: "blowcity",
  sandstorm: "sandstorm",
  sand_storm: "sandstorm",
  desertcamp: "sandstorm",
  desert_camp: "sandstorm",
  fallucity: "sandstorm",
  facerock: "sandstorm",
  face_rock: "sandstorm",
  crackdown: "crackdown",
  crack_down: "crackdown",
  supplybase: "crackdown",
  supply_base: "crackdown",
  sentrybase: "crackdown",
  outpost: "crackdown",
  helispot: "crackdown",
  ballistic: "crackdown",
  fatalzone: "crackdown",
  slumarea: "crackdown",
  safehouse: "crackdown",
  trainingcamp: "crackdown",
  training_camp: "crackdown",
  tutorial: "crackdown",
  dsquad: "crackdown",
  kickpoint: "crackdown",
  hindrance: "crackdown",
  ghosttown: "crackdown",
  blackmamba: "crackdown",
  blackpanther: "crackdown",
  nport: "nport",
  portakaba: "nport",
  cargoport: "nport",
  cargoship: "nport",
  battleship: "nport",
  marinewave: "nport",
  airport: "nport",
  library: "library",
  new_library: "library",
  twotowers: "default",
  two_towers: "default",
};

function loadingArtCandidates(mapId: string, _team: 0 | 1, _ai: boolean): string[] {
  const raw = mapId.toLowerCase().replace(/[^a-z0-9_]/g, "");
  const compact = raw.replace(/_/g, "");
  const key = NEON_LOADING_ART[raw] ?? NEON_LOADING_ART[compact] ?? "default";
  return [...new Set([`/assets/loading-neon/${key}.jpg`, "/assets/loading-neon/default.jpg"])];
}

const CSS = `
.pbload-root{position:fixed;inset:0;z-index:100000;background:#070a0f;color:#f8fafc;display:flex;flex-direction:column;justify-content:space-between;padding:clamp(16px,3vw,36px) clamp(18px,4vw,44px) clamp(18px,3.5vw,38px);overflow:hidden;user-select:none;cursor:default;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;-webkit-font-smoothing:antialiased;}
.pbload-bg{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;object-position:center;pointer-events:none;transition:opacity 0.25s ease;}
.pbload-vignette{position:absolute;inset:0;background:linear-gradient(180deg,rgba(6,10,16,0.28) 0%,rgba(6,10,16,0.08) 38%,rgba(6,10,16,0.72) 74%,rgba(6,10,16,0.96) 100%);pointer-events:none;}
.pbload-top{position:relative;z-index:2;display:flex;align-items:center;justify-content:space-between;gap:12px;}
.pbload-logo{display:inline-flex;align-items:center;font-size:clamp(22px,2.8vw,32px);font-weight:900;font-style:italic;letter-spacing:0.03em;color:#ffffff;text-shadow:0 2px 12px rgba(0,0,0,0.75);}
.pbload-logo img{height:clamp(30px,4vw,44px);width:auto;object-fit:contain;filter:drop-shadow(0 4px 14px rgba(0,0,0,0.85));}
.pbload-logo em{font-style:italic;color:#22E5F5;}
.pbload-cancel{display:none;min-height:38px;padding:0 14px;border-radius:6px;border:1px solid rgba(239,68,68,0.65);background:rgba(15,20,28,0.92);color:#fca5a5;font-size:13px;font-weight:800;cursor:pointer;}
.pbload-cancel.show{display:inline-flex;align-items:center;gap:6px;}
.pbload-cancel:hover{background:rgba(239,68,68,0.28);color:#fff;}
.pbload-bottom{position:relative;z-index:2;width:100%;display:flex;flex-direction:column;gap:8px;}
.pbload-map{margin:0;font-size:clamp(30px,4.8vw,54px);font-weight:900;letter-spacing:0.02em;text-transform:uppercase;color:#ffffff;line-height:1.05;text-shadow:0 3px 16px rgba(0,0,0,0.8);}
.pbload-sub{margin:0 0 10px 0;font-size:clamp(14px,1.7vw,18px);font-weight:600;color:#cbd5e1;line-height:1.3;text-shadow:0 1px 8px rgba(0,0,0,0.85);}
.pbload-prog-wrap{display:flex;flex-direction:column;gap:8px;width:100%;}
.pbload-prog-row{display:flex;align-items:center;justify-content:space-between;font-size:clamp(13px,1.4vw,16px);font-weight:700;}
.pbload-status{color:#f8fafc;text-shadow:0 1px 6px rgba(0,0,0,0.85);}
.pbload-pct{color:#ffffff;font-variant-numeric:tabular-nums;font-weight:800;text-shadow:0 1px 6px rgba(0,0,0,0.85);}
.pbload-track{height:8px;width:100%;border-radius:999px;background:rgba(255,255,255,0.20);overflow:hidden;}
.pbload-fill{height:100%;width:0%;border-radius:999px;background:#22E5F5;box-shadow:0 0 16px rgba(34,229,245,0.65);transition:width 0.22s ease-out;}
`;

let root: HTMLDivElement | null = null;
let fillEl: HTMLDivElement | null = null;
let pctEl: HTMLSpanElement | null = null;
let statusEl: HTMLSpanElement | null = null;
let subEl: HTMLParagraphElement | null = null;
let cancelEl: HTMLButtonElement | null = null;
let cancelTimer: ReturnType<typeof setTimeout> | null = null;
let cancelCb: (() => void) | null = null;
let currentPct = 0;

export function setBattleLoadingCancel(cb: (() => void) | null): void {
  cancelCb = cb;
}

function formatMapName(mapId: string): string {
  const entry = mapIndexEntry(mapId);
  const label = entry?.nameEn || entry?.name || MAP_LABELS[mapId as MapId];
  if (label) return label;
  return mapId.replace(/[_-]+/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());
}

function statusTextFor(p: number): string {
  if (p < 0.25) return "Memuat arena";
  if (p < 0.72) return "Memuat map";
  if (p < 0.9) return "Memuat senjata & karakter";
  return "Menyiapkan pertandingan";
}

function subtitleFor(info: BattleLoadingInfo, caption?: string): string {
  const perSide = info.slots && info.slots >= 2 ? Math.floor(info.slots / 2) : 0;
  const parts = [info.mode?.trim(), perSide > 0 ? `${perSide}v${perSide}` : ""].filter(Boolean);
  if (parts.length > 0) return parts.join(" · ");
  if (caption?.trim()) return caption.trim();
  return info.ai ? "Mode Latihan · AI Bot" : "Match Online";
}

/** Updates the progress bar smoothly (0..1). */
export function setBattleProgress(p: number): void {
  const clamped = Math.max(currentPct, Math.min(1, Number.isFinite(p) ? p : 0));
  currentPct = clamped;
  const pct = Math.round(clamped * 100);
  if (fillEl) fillEl.style.width = `${pct}%`;
  if (pctEl) pctEl.textContent = `${pct}%`;
  if (statusEl) statusEl.textContent = statusTextFor(clamped);
}

/** Shows the PB NEON full-bleed loading screen. */
export function showBattleLoading(info: BattleLoadingInfo, caption?: string): void {
  if (root) {
    if (subEl) subEl.textContent = subtitleFor(info, caption);
    return;
  }
  if (!document.getElementById("pbload-css")) {
    const st = document.createElement("style");
    st.id = "pbload-css";
    st.textContent = CSS;
    document.head.appendChild(st);
  }

  currentPct = 0.04;
  const el = document.createElement("div");
  el.className = "pbload-root";
  root = el;

  const bg = document.createElement("img");
  bg.className = "pbload-bg";
  bg.alt = "";
  const candidates = loadingArtCandidates(info.map, info.team, info.ai);
  let artIdx = 0;
  bg.onerror = () => {
    artIdx++;
    if (artIdx < candidates.length) bg.src = candidates[artIdx];
    else bg.style.display = "none";
  };
  bg.src = candidates[0];

  const vignette = document.createElement("div");
  vignette.className = "pbload-vignette";

  const top = document.createElement("div");
  top.className = "pbload-top";
  const logo = document.createElement("div");
  logo.className = "pbload-logo";
  logo.innerHTML = `<img src="/assets/ui/cross/brand/logo.png?v=20261201b" alt="NEON PLAY" onerror="this.parentElement.innerHTML='NEON <em>PLAY</em>'">`;

  const cancelBtn = document.createElement("button");
  cancelBtn.type = "button";
  cancelBtn.className = "pbload-cancel";
  cancelBtn.textContent = "↩ Batalkan & Kembali ke Room";
  cancelBtn.onclick = () => {
    const cb = cancelCb;
    hideBattleLoading();
    cb?.();
  };
  cancelEl = cancelBtn;
  if (cancelTimer) clearTimeout(cancelTimer);
  cancelTimer = setTimeout(() => { cancelEl?.classList.add("show"); }, 8000);
  top.append(logo, cancelBtn);

  const bottom = document.createElement("div");
  bottom.className = "pbload-bottom";

  const mapTitle = document.createElement("h1");
  mapTitle.className = "pbload-map";
  mapTitle.textContent = formatMapName(info.map);

  const sub = document.createElement("p");
  sub.className = "pbload-sub";
  sub.textContent = subtitleFor(info, caption);
  subEl = sub;

  const progWrap = document.createElement("div");
  progWrap.className = "pbload-prog-wrap";
  const progRow = document.createElement("div");
  progRow.className = "pbload-prog-row";
  statusEl = document.createElement("span");
  statusEl.className = "pbload-status";
  statusEl.textContent = statusTextFor(currentPct);
  pctEl = document.createElement("span");
  pctEl.className = "pbload-pct";
  pctEl.textContent = `${Math.round(currentPct * 100)}%`;
  progRow.append(statusEl, pctEl);

  const track = document.createElement("div");
  track.className = "pbload-track";
  fillEl = document.createElement("div");
  fillEl.className = "pbload-fill";
  fillEl.style.width = `${Math.round(currentPct * 100)}%`;
  track.appendChild(fillEl);
  progWrap.append(progRow, track);

  bottom.append(mapTitle, sub, progWrap);
  el.append(bg, vignette, top, bottom);
  document.body.append(el);
}

export function hideBattleLoading(): void {
  if (cancelTimer) { clearTimeout(cancelTimer); cancelTimer = null; }
  cancelCb = null;
  root?.remove();
  root = null;
  fillEl = null;
  pctEl = null;
  statusEl = null;
  subEl = null;
  cancelEl = null;
  currentPct = 0;
}
