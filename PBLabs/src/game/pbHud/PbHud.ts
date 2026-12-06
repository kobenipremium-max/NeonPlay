// Browser runtime of the original PB in-game HUD (Cross exe panels: charaPanel.ts, crossScore.ts, crossFinal.ts), code-drawn
// parts from layout.ts (the Node composer dev/cross-hud.node.ts draws the same panels to PNG). Layout:
//   #pbhud (window px)
//   ├─ .pbhud-box  design box 768 px high, (W/s) px wide, scale s = H/768: kill feed, kill banners, result window
//   ├─ .pbhud-ks   window px: kill stars + crest (CChainKills, absolute screen px in the exe)
//   └─ canvas      window px (DPR): crosshair, hit marker, damage arcs (Crosshair_Cross draws in render-target px)
import { FONTS, UI_BASE, keepImage } from "../../lobby/ui/assets.ts";
import { emPx, textCss } from "./hudText.ts";
import type { GNode } from "../../lobby/ui/i3Gui.ts";
import { newAudio } from "../../audioUrl.ts";
import { loadStrings } from "../../lobby/ui/i18n.ts";
import { isServerThrowable, localFlash, pack2017Id } from "../../weapons/throwables.ts";
import { missionPanelState, type HudData, type MissionPanelState, type Team } from "./model.ts";
import {
  CROSSHAIR, CROSSHAIR_COLORS, DAMAGE_ARC, crosshairLen, crosshairRadius, damageArcFade, ellipsis, GRENADE_WARN, HITMARK, KILLFEED, MINIMAP, MISSION_PANEL, SCREEN_BLOOD, crosshairShape, damageArcRect, killFeedRow, killIcon,
  minimapTransform, missionPanelBox, type CrosshairType, type KillIcons, type MinimapInfo, type RGBA, type Rect,
} from "./layout.ts";
import { ChainBanners, killSheetFile, markSprite, type KillMarkDef } from "./killmarks.ts";
import { GLACIER_XMAS_KILL_THEME, GlacierFx, bindGlacierWindowApi, type GlacierKillTone } from "./glacierFx.ts";
import { NEON_KF_BOLT_SVG, NeonFx, bindNeonWindowApi, type NeonKillTone } from "./neonFx.ts";
import { GLACIER_WEAPONS } from "../../weapons/glacierSeries.ts";
import { NEON_WEAPONS, isNeonWeaponId } from "../../weapons/neonSeries.ts";
import { canonicalIconId, weaponIconFilter } from "../../lobby/screens/icons.ts";
import { KillStars, MAX_STARS, starCell } from "./killStars.ts";
import { getSettings, isMobileDevice, onSettings, sfxGain, type GameSettings } from "../../gameplay/settings.ts";
import { soundInfo } from "../../gameplay/soundMix.ts";
import { bustAssetJson, jsonOnce } from "../../jsonOnce.ts";
import { CROSS_HUD_ATLASES, CROSS_RESULT_JSON, CrossFinal, crossResultTree } from "./crossFinal.ts";
import { NeonFinal } from "./neonFinal.ts";
import { CROSS_HUD } from "./crossAssets.ts";
import { applyScale, hudScale } from "./hudScale.ts";
import { BombPanel, DashPanel, RoundBanner, TabBoard, TargetHpPanel, stageY0 } from "./crossScore.ts";
import { CharaPanel, placeBox } from "./charaPanel.ts";
import { RevengeBook, RevengePanel, type RevengeFoe } from "./revengePanel.ts";
import { mountTelemetryPill, type TelemetryPillHandle } from "../../net/pingMonitor.ts";
const CROSS = `${UI_BASE}/cross`;

const CSS = `
#pbhud{position:absolute;inset:0;pointer-events:none;user-select:none;overflow:hidden;z-index:20;contain:layout style}
#pbhud .pbhud-flash{position:absolute;inset:0;background:#fff;opacity:0;display:none}
#pbhud .pbhud-box{position:absolute;left:0;top:0;height:768px;transform-origin:0 0}
#pbhud .pbhud-box>.pbui-scene{pointer-events:none}
#pbhud canvas.pbhud-fx{position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);display:none}
#pbhud .pbhud-xh{position:absolute;inset:0;pointer-events:none;display:none;z-index:22}
#pbhud .pbhud-xh>i{position:absolute;pointer-events:none;display:block}
#pbhud .pbhud-blood{position:absolute;inset:0;display:none;pointer-events:none;will-change:opacity}
#pbhud .pbhud-blood>i{position:absolute;top:0;width:50%;height:100%;background-repeat:no-repeat;background-size:100.1957% 133.5072%}
#pbhud .pbhud-blood>i.l{left:0}
#pbhud .pbhud-blood>i.r{right:0;transform:scale(-1,-1)}
#pbhud .pbhud-bar{position:absolute;inset:0;overflow:hidden}
#pbhud .pbhud-icon{position:absolute;inset:0;background:center/contain no-repeat}
#pbhud .pbhud-txt{position:absolute;white-space:nowrap;overflow:hidden;font-family:${FONTS.hudText};font-weight:400;line-height:1;display:flex;align-items:center;text-shadow:1px 1px 0 rgba(32,32,32,.78);-webkit-font-smoothing:antialiased;text-rendering:geometricPrecision}
#pbhud .pbhud-feed{position:absolute;inset:0}
#pbhud .pbhud-feed .spr{position:absolute;background-repeat:no-repeat}
#pbhud .pbhud-banner{position:absolute;left:calc(50% - 300px);top:130px;width:600px;height:36px;display:flex;align-items:center;justify-content:center;white-space:nowrap;overflow:hidden;font:bold ${emPx("Arial", 16).toFixed(2)}px ${FONTS.hudText};color:rgb(240,210,110);text-shadow:1px 1px 0 rgba(32,32,32,.8)}
#pbhud .pbhud-killbanner{position:absolute;left:50%;top:120px;min-width:260px;padding:7px 28px;transform:translateX(-50%) scale(.88);text-align:center;font-family:"Arial Black",Impact,${FONTS.hudText};font-style:italic;font-weight:900;color:#ffe066;font-size:28px;letter-spacing:2px;text-transform:uppercase;background:none;text-shadow:0 2px 4px rgba(0,0,0,.92),0 0 10px rgba(255,180,0,.55);opacity:0;transition:opacity .12s ease-out,transform .14s cubic-bezier(.16,.84,.32,1)}
#pbhud .pbhud-killbanner.on{opacity:1;transform:translateX(-50%) scale(1)}
#pbhud .pbhud-chainbanner{position:absolute;background-repeat:no-repeat;pointer-events:none;display:none;filter:drop-shadow(0 6px 18px rgba(0,0,0,.82)) drop-shadow(0 0 12px rgba(56,189,248,.24))}
#pbhud .pbhud-cd{position:absolute;inset:0;pointer-events:none;display:none}
#pbhud .pbhud-cd>i{position:absolute;background-repeat:no-repeat;display:none}
#pbhud .pbhud-ks{position:absolute;inset:0;pointer-events:none}
#pbhud .pbhud-ks>div{position:absolute;display:none}
#pbhud .pbhud-kcrest{background-size:100% 100%;background-repeat:no-repeat}
#pbhud .pbhud-kstar{background-repeat:no-repeat}
#pbhud .pbhud-ktxt{width:52px;height:60px;align-items:flex-end;justify-content:center;font:${emPx("Gunplay", 25).toFixed(2)}px ${FONTS.hudNumber};color:rgb(200,200,200)}
#pbhud .pbhud-mission{position:absolute;left:0;top:0;display:none}
#pbhud .pbhud-mission>*{position:absolute;display:block;background-repeat:no-repeat}
#pbhud .pbhud-mission>.tx{white-space:pre;color:#fff}
#pbhud .pbhud-dbg{position:absolute;right:6px;bottom:120px;font:11px monospace;color:#9f9;white-space:pre;opacity:.7;text-align:right}
#pbhud .pbhud-deathcard{position:absolute;left:50%;bottom:84px;transform:translateX(-50%);z-index:24;display:none;pointer-events:none;background:rgba(10,16,24,.9);border:1px solid rgba(248,113,113,.55);border-radius:10px;padding:8px 14px;color:#f8fafc;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;box-shadow:0 8px 24px rgba(0,0,0,.62);min-width:220px;max-width:90vw;text-align:center}
`;

/** The 2017 HUD text nodes (kill list, system lines) use the font set GameInterface::OnInitInstance 0x6a8af0 builds from 0x4ac520 = "Arial" (regular, weight 0x190, 10 pt = 13 px by i3Gfx::FontPointToPixel); the BR UI font "Arial Negrito" is only the i3UI controls' (CGameFramework::OnCreate SetFontName _Font). */
/** the exe default font (0x4ada40), FONTS.hudText */
const HUD_FONT = FONTS.hudText;

interface RadarRec { status: string; png?: string; w: number; h: number; minfo?: { realMapScale: number | null; realBakedSize: number | null; centerX: number | null; centerY: number | null } }
/** cross-hud/index.json: textures, kill pages, Tab minimaps and the radar (minfo_ + mini_ of <Map>_SubData, CBattleHUD_MiniMap 0x6fdc90) */
/** radar record of a map: the index keys are the Cross names, CurrentMap is the lowercase id */
const radarOf = (index: HudIndex | null | undefined, map: string): RadarRec | undefined => {
  const r = index?.radar;
  if (!r) return undefined;
  const lo = map.toLowerCase();
  return r[map] ?? r[Object.keys(r).find((k) => k.toLowerCase() === lo) ?? ""];
};
interface HudIndex { minimaps: Record<string, (MinimapInfo & { status: string; png?: string; content?: Rect }) | undefined>; radar?: Record<string, RadarRec | undefined>; killIcons?: KillIcons; textures?: Record<string, { content?: Rect }> }
/** cross/icons/index.json: item id -> cell of its Cross atlas (sheet = atlas PNG path under ui/, x/y/w/h = cell) */
interface IconRec { sheet: string; atlas?: string; x: number; y: number; w: number; h: number; status: string }
interface IconIndex { icons: Record<string, IconRec>; atlases: Record<string, { sheet: string; w: number; h: number }> }
interface V12IconEntry { p: string; w: number; h: number }
interface V12IconMap { icons: Record<string, V12IconEntry>; goods: Record<string, V12IconEntry> }
interface FeedItem { el: HTMLElement; t: number; hs: HTMLElement | null }
/** a damage arc: bearing at the hit, the view yaw then, integer alpha (Cross update 0x747bf0) */
interface Arc { rel: number; yaw: number; alpha: number }
interface SoundCue { rel: number; yaw: number; alpha: number; kind: "step" | "shot" }
export interface Blip { x: number; z: number; team: Team; alive: boolean; self?: boolean }

function img(url: string): Promise<HTMLImageElement> {
  return new Promise((ok, bad) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => bad(new Error(url)); i.src = url; });
}
async function json<T>(url: string, fallback: T): Promise<T> {
  try { return await jsonOnce<T>(url); } catch { return fallback; } // one parse per url: icons/index.json is 3.7 MB, also read by the T menu
}

/** Cached 2x sharpened HD kill-message sheet canvases so center banners render crisp instead of blurry 2008 bilinear upscales. */
const hdKillSheets = new Map<string, HTMLCanvasElement | null>();
function getHdKillSheet(url: string): HTMLCanvasElement | null {
  const hit = hdKillSheets.get(url);
  if (hit !== undefined) return hit;
  const src = hudArt.get(url);
  if (!src) {
    hdKillSheets.set(url, null);
    void img(url).then((loaded) => {
      cacheHudArt(url, loaded);
      hdKillSheets.delete(url);
    }, () => {});
    return null;
  }
  if (!src.naturalWidth || !src.naturalHeight || typeof document === "undefined") {
    hdKillSheets.set(url, null);
    return null;
  }
  const dw = src.naturalWidth * 2;
  const dh = src.naturalHeight * 2;
  const cv = document.createElement("canvas");
  cv.width = dw;
  cv.height = dh;
  const ctx = cv.getContext("2d");
  if (!ctx) {
    hdKillSheets.set(url, null);
    return null;
  }
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(src, 0, 0, dw, dh);
  try {
    const id = ctx.getImageData(0, 0, dw, dh);
    const d = id.data;
    const out = new Uint8ClampedArray(d);
    const stride = dw * 4;
    const amt = 0.28;
    for (let y = 1; y < dh - 1; y++) {
      const row = y * stride;
      for (let x = 1; x < dw - 1; x++) {
        const i = row + x * 4;
        if (d[i + 3] < 8) continue;
        for (let c = 0; c < 3; c++) {
          const p = i + c;
          const lap = d[p] * 4 - d[p - 4] - d[p + 4] - d[p - stride] - d[p + stride];
          out[p] = d[p] + lap * amt;
        }
      }
    }
    ctx.putImageData(new ImageData(out, dw, dh), 0, 0);
  } catch {
    // Keep clean bicubic 2x upscale if canvas readback is blocked.
  }
  hdKillSheets.set(url, cv);
  return cv;
}

const HUD_ART_CAP = 80;
/** decoded HUD art of the match preload, deduplicated & capped so CSS backgrounds paint from memory without leaking. */
const hudArt = new Map<string, HTMLImageElement>();
function cacheHudArt(url: string, el: HTMLImageElement): void {
  if (hudArt.has(url)) return;
  if (hudArt.size >= HUD_ART_CAP) {
    const oldest = hudArt.keys().next().value;
    if (oldest !== undefined) hudArt.delete(oldest);
  }
  hudArt.set(url, el);
}
/**
 * Match preload (game/matchPreload.ts): the HUD sheets PbHud.load reads, the art that is only a CSS background until its
 * first use (kill crest, kill_message banners, observer frame) and the kill list pages of the match's
 * weapons, plus the announcer clips into the HTTP cache. Each of these was fetched on its first use (first kill).
 */
export async function preloadHudArt(weaponIds: number[], map: string): Promise<void> {
  const [index] = await Promise.all([
    jsonOnce<HudIndex>(`${CROSS_HUD}/index.json`).catch(() => null),
  ]);
  const pages = new Set<string>();
  for (const id of weaponIds) {
    const k = killIcon(index?.killIcons, isServerThrowable(id) ? pack2017Id(id) || id : id);
    if (k) pages.add(k.png);
  }
  const minimap = radarOf(index, map)?.png; // PbHud.loadMinimap
  const mmUrl = minimap ? `${CROSS_HUD}/${minimap}` : null;
  if (mmUrl && !hudArt.has(mmUrl)) void img(mmUrl).then((i) => cacheHudArt(mmUrl, i), () => {});
  const files = ["Hud.png", "Hud2.png", MISSION_PANEL.sheet, "blood.png", "kill_mark_HistoryBG.png", "kill_message.png", "kill_message1.png", ...pages];
  await Promise.all([
    // PbHud.load: the Cross icon index, V12 fallback map, and the patente cells
    jsonOnce<IconIndex>(bustAssetJson(`${CROSS}/icons/index.json`)).catch(() => null),
    jsonOnce<V12IconMap>(bustAssetJson(`${UI_BASE}/icons/v12-map.json`)).catch(() => null),
    keepImage(`${CROSS}/atlas/interface_level_icon.png`, true),
    ...files.map((f) => {
      const u = `${CROSS_HUD}/hud/${f}`;
      return hudArt.has(u) ? Promise.resolve() : img(u).then((i) => cacheHudArt(u, i), () => {});
    }),
  ]);
}

/** kill banner art: the Cross sheet with the Cross lobby, else Interface > "Novos banners de kill" picks the TH or the 2017 sheets */

/** the mission panel's Hud.i3i cell `src` stretched to w x h (i3Sprite2D SetTextureCoord + SetRect) as the element's background */
function missionSprite(el: HTMLElement, src: Rect, w: number, h: number): void {
  const kx = w / src.w, ky = h / src.h;
  el.style.width = `${w}px`;
  el.style.height = `${h}px`;
  el.style.backgroundImage = `url(${CROSS_HUD}/hud/${MISSION_PANEL.sheet})`;
  el.style.backgroundSize = `${1024 * kx}px ${512 * ky}px`;
  el.style.backgroundPosition = `${-src.x * kx}px ${-src.y * ky}px`;
}

export class PbHud {
  readonly root: HTMLDivElement;
  private box: HTMLDivElement;
  /** HP / ammo / weapon panel: CHUD_CharaState of the Cross exe, window px (charaPanel.ts) */
  private chara: CharaPanel;
  /** score bar (CHUD_Dashboard) and Tab board (CHUD_Score) of the Cross exe, window px (crossScore.ts) */
  private dash: DashPanel;
  private tab: TabBoard;
  private bombHud: BombPanel;
  private targetHud: TargetHpPanel;
  /** revenge record (CHud::RecordRevenge, bar_A / bar_B at hud2 centre bottom): records of the local player, window px (revengePanel.ts) */
  private revenge = new RevengeBook();
  private revengePanel: RevengePanel;
  private roundBanner: RoundBanner;
  private help: HTMLDivElement;
  private mmPanel: HTMLDivElement;
  /** [BLOQUEADO] layers whose geometry is not from the Cross exe yet (2017 / RECRIADO): kept alive but never shown, see
   * ?. Only the caption fallback (killBanner) is left here: every Cross banner is in the CChainKills queue. */
  private undecoded: HTMLDivElement;
  private fx: HTMLCanvasElement;
  private g: CanvasRenderingContext2D;
  /** end-of-match screen: NeonFinal or CrossFinal */
  private crossFinal: { readonly root: HTMLElement; show(on: boolean): void; render(f: import("./model.ts").FinalData, rows: import("./model.ts").HudRow[]): void } | null = null;
  private hudTex: HTMLImageElement | null = null;
  private hudIndex: HudIndex = { minimaps: {} };
  private icons: IconIndex = { icons: {}, atlases: {} };
  private v12Icons: V12IconMap = { icons: {}, goods: {} };
  private weaponIds = new Map<string, number>();
  private weaponNames = new Map<number, string>();
  /** every weapons.json id of a name, for a kill icon when the exact item has none */
  private weaponIdsByName = new Map<string, number[]>();
  private mmImg: HTMLImageElement | null = null;
  private mmInfo: (MinimapInfo & { content?: Rect }) | null = null;
  private mmMap = "";
  private mmZoom = MINIMAP.zoom;
  private mmCanvas: HTMLCanvasElement | null = null;
  private mmDrawnBlips: Blip[] | null = null;
  private mmDrawnDpr = 0;
  private mmLastAt = 0;
  private mmLastX = NaN;
  private mmLastZ = NaN;
  private mmLastYaw = NaN;
  private mmLastAllyCount = -1;
  private feedLayer: HTMLDivElement;
  private feed: FeedItem[] = [];
  private arcs: Arc[] = [];
  private soundCues: SoundCue[] = [];
  private deathCard: HTMLDivElement;
  private lastDeathCardKey = "";
  /** view yaw of the last frame (render fx.yaw = player yaw), for the damage arcs */
  private yaw = 0;
  /** weapons.json id -> pef crosshair Expand (gun line length, layout.ts crosshairLen) */
  private xhExpand = new Map<number, number>();
  private xhLen: number = CROSSHAIR.len;
  private hitT = -1;
  private fxW = 0;
  private fxH = 0;
  private fxPaintedKey = "";
  private fxHasContent = false;
  private fxVisible = false;
  private xhEl: HTMLDivElement;
  private xhBars: HTMLElement[];
  private xhPaintedKey = "";
  /** screen blood (layout.ts SCREEN_BLOOD): DOM halves mirrored via CSS so damage fade composites at GPU opacity cost only. */
  private bloodEl: HTMLDivElement;
  private bloodHalves: [HTMLElement, HTMLElement];
  private bloodTex: HTMLImageElement | null = null;
  private blood = -1;
  private lastBloodOn = false;
  private lastBloodOp = "";
  /** the mission notice node (+0x2a0): the notice() text while its time runs, else the ready countdown line */
  private banner: HTMLDivElement;
  private countdown = "";
  private noticeText = "";
  private noticeLeft = 0;
  private bannerY0 = -1;
  private killBanner: HTMLDivElement;
  private killBannerT = -1;
  private killBannerLife = 0;
  /** kill_message.i3i / kill_message1.i3i cells (kill banners, HELMET PROTECTION, Task Completed, mission banners): CChainKills queue and animation (killmarks.ts ChainBanners) */
  private chainBanner: HTMLDivElement;
  private chainBannerCv: HTMLCanvasElement;
  private chainCellKey = "";
  private chainBanners = new ChainBanners();
  private glacierFx: GlacierFx;
  private neonFx: NeonFx;
  /** mission panel (layout.ts MISSION_PANEL / missionPanelBox): the 3 frame pieces, the state icons and the wrapped text lines,
   * all placed in design px; rebuilt when the rows change */
  private mission: HTMLDivElement;
  private missionKey = "";
  /** text measure of the wrap (canvas in the panel font) */
  private missionFont: CanvasRenderingContext2D | null = null;
  /** kill stars + crest of CChainKills (killStars.ts): the layer, the crest, 9 star cells and their numbers */
  private kstars = new KillStars();
  private kLayer: HTMLDivElement;
  /** wrapper of every window-px panel, scaled by hudScale (mobile = small) */
  private ui: HTMLDivElement;
  private u = 1;
  private lastW = 0;
  private lastH = 0;
  private kcrest: HTMLDivElement;
  private kspr: HTMLDivElement[] = [];
  private ktxt: HTMLDivElement[] = [];
  private announceFiles: Record<string, string> | null = null;
  private announceAudio = new Map<string, HTMLAudioElement>();
  private unsubAnnounceVolume: (() => void) | null = null;
  private dbg: HTMLDivElement;
  private readonly showDevDbg = typeof location !== "undefined" && new URLSearchParams(location.search).get("debug") === "1";
  /** flashbang white screen (CGameCharaHUDContext sprite +0x130, white, alpha = throwables.ts localFlash) */
  private flash: HTMLDivElement;
  private scale = 1;
  private dw = 1024;
  private winW = 0;
  private winH = 0;
  private sizeDirty = true;
  private kstarsActive = false;
  private lastFlashOn = false;
  private lastFlashOp = "";
  private lastMissionShow = false;
  private lastFinalActive = false;
  private readonly onResize = () => { this.sizeDirty = true; };
  private telemetry: TelemetryPillHandle;
  private disposed = false;
  private killTimers: number[] = [];
  ready = false;
  crosshairColor: RGBA = CROSSHAIR.color;
  crosshairType: CrosshairType = "Crosshair_Cross";

  constructor(host: HTMLElement) {
    if (!document.getElementById("pbhud-css")) {
      const st = document.createElement("style");
      st.id = "pbhud-css";
      st.textContent = CSS;
      document.head.appendChild(st);
    }
    this.root = document.createElement("div");
    this.root.id = "pbhud";
    this.box = document.createElement("div");
    this.box.className = "pbhud-box";
    this.fx = document.createElement("canvas");
    this.fx.className = "pbhud-fx";
    this.g = this.fx.getContext("2d")!;
    this.xhEl = document.createElement("div");
    this.xhEl.className = "pbhud-xh";
    this.xhBars = Array.from({ length: 5 }, () => {
      const b = document.createElement("i");
      this.xhEl.appendChild(b);
      return b;
    });
    this.bloodEl = document.createElement("div");
    this.bloodEl.className = "pbhud-blood";
    const bloodL = document.createElement("i");
    bloodL.className = "l";
    const bloodR = document.createElement("i");
    bloodR.className = "r";
    this.bloodHalves = [bloodL, bloodR];
    this.bloodEl.append(bloodL, bloodR);
    this.feedLayer = document.createElement("div");
    this.banner = document.createElement("div");
    this.banner.className = "pbhud-banner";
    this.killBanner = document.createElement("div");
    this.killBanner.className = "pbhud-killbanner";
    this.chainBanner = document.createElement("div");
    this.chainBanner.className = "pbhud-chainbanner";
    this.chainBannerCv = document.createElement("canvas");
    this.chainBannerCv.width = 1024;
    this.chainBannerCv.height = 204;
    this.chainBannerCv.style.cssText = "width:100%;height:100%;display:none;pointer-events:none;";
    this.chainBanner.appendChild(this.chainBannerCv);
    this.mission = document.createElement("div");
    this.mission.className = "pbhud-mission";
    this.kLayer = document.createElement("div");
    this.kLayer.className = "pbhud-ks";
    this.kcrest = document.createElement("div");
    this.kcrest.className = "pbhud-kcrest";
    this.kcrest.style.backgroundImage = `url(${CROSS_HUD}/hud/kill_mark_HistoryBG.png)`;
    this.kLayer.appendChild(this.kcrest);
    for (let i = 0; i < MAX_STARS; i++) {
      const el = document.createElement("div");
      el.className = "pbhud-kstar";
      this.kspr.push(el);
      this.kLayer.appendChild(el);
    }
    for (let i = 0; i < MAX_STARS; i++) {
      const t = document.createElement("div");
      t.className = "pbhud-ktxt";
      this.ktxt.push(t);
      this.kLayer.appendChild(t);
    }
    this.dbg = document.createElement("div");
    this.dbg.className = "pbhud-dbg";
    if (!this.showDevDbg) this.dbg.style.display = "none";
    this.flash = document.createElement("div");
    this.flash.className = "pbhud-flash";
    this.ui = document.createElement("div");
    this.ui.style.cssText = "position:absolute;pointer-events:none";
    this.root.appendChild(this.ui);
    this.chara = new CharaPanel(this.ui);
    this.chara.setIconResolver((id, w, h) => this.iconCss(id, w, h));
    this.dash = new DashPanel(this.ui);
    // radar: CBattleHUD_MiniMap draws the map in its own viewport, SetViewportRect(9, 9, 153, 153) in radar mode (0x701aee): the
    // canvas is that window (clipped there, player at its centre), over the frame sprite (0x6fe500: SetRect(5, 5, 164, 181), Hud.i3i
    // UV (340.7,6)-(504,187), not scaled) [INFERIDO: draw order; the frame's inside is a 61 % dark glass, a background].
    this.mmPanel = document.createElement("div");
    this.mmPanel.style.cssText = "position:absolute;left:5px;top:5px;width:164px;height:181px;display:none;pointer-events:none;transform:scale(0.75);transform-origin:0 0";
    this.mmCanvas = document.createElement("canvas");
    this.mmCanvas.style.cssText = `position:absolute;left:${MINIMAP.view.x - 5}px;top:${MINIMAP.view.y - 5}px;width:${MINIMAP.view.w}px;height:${MINIMAP.view.h}px`;
    const ring = document.createElement("div");
    ring.style.cssText = `position:absolute;inset:0;background:url("${CROSS_HUD}/hud/Hud.png") -340.7px -6px no-repeat`;
    this.mmPanel.append(ring, this.mmCanvas);
    this.ui.appendChild(this.mmPanel);
    this.tab = new TabBoard(this.ui);
    this.bombHud = new BombPanel(this.ui);
    this.targetHud = new TargetHpPanel(this.ui);
    this.revengePanel = new RevengePanel(this.ui);
    this.roundBanner = new RoundBanner(this.ui);
    this.help = document.createElement("div");
    this.help.style.display = "none";
    this.root.appendChild(this.help);
    this.undecoded = document.createElement("div");
    this.undecoded.style.display = "none";
    this.deathCard = document.createElement("div");
    this.deathCard.className = "pbhud-deathcard";
    this.root.append(this.bloodEl, this.box, this.fx, this.xhEl, this.deathCard, this.dbg, this.flash);
    this.glacierFx = new GlacierFx(this.root);
    bindGlacierWindowApi(this.glacierFx);
    this.neonFx = new NeonFx(this.root);
    bindNeonWindowApi(this.neonFx);
    this.telemetry = mountTelemetryPill(this.root, { fixed: false, zIndex: 25, showFps: true, compact: true });
    host.appendChild(this.root);
    window.addEventListener("resize", this.onResize);
    window.addEventListener("orientationchange", this.onResize);
    document.addEventListener("fullscreenchange", this.onResize);
    window.visualViewport?.addEventListener("resize", this.onResize);
    this.fit();
    void this.load();
  }

  private async load(): Promise<void> {
    const W = UI_BASE.replace(/\/ui$/, "");
    for (const u of CROSS_HUD_ATLASES) keepImage(u, true);
    const [hudTex, hudIndex, icons, v12Icons, weapons, , bloodTex, crossHud] = await Promise.all([
      img(`${CROSS_HUD}/hud/Hud.png`).catch(() => null),
      json<HudIndex>(`${CROSS_HUD}/index.json`, { minimaps: {} }),
      json<IconIndex>(bustAssetJson(`${CROSS}/icons/index.json`), { icons: {}, atlases: {} }),
      json<V12IconMap>(bustAssetJson(`${UI_BASE}/icons/v12-map.json`), { icons: {}, goods: {} }),
      jsonOnce<{ weapons: { id: number; name: string; pb?: { crosshair?: { expand?: number } } }[] }>(`${W}/cross/weapons/weapons.json`).catch(() => ({ weapons: [] })),
      loadStrings().catch(() => ({})),
      img(`${CROSS_HUD}/hud/blood.png`).catch(() => null),
      jsonOnce<{ root: GNode }>(CROSS_RESULT_JSON).catch(() => null),
    ]);
    void this.loadAnnounce(W);
    if (this.disposed) return;
    this.hudTex = hudTex;
    this.hudIndex = hudIndex;
    this.bloodTex = bloodTex;
    if (bloodTex) {
      const bg = `url("${CROSS_HUD}/hud/blood.png")`;
      this.bloodHalves[0].style.backgroundImage = bg;
      this.bloodHalves[1].style.backgroundImage = bg;
    }
    this.icons = icons;
    this.v12Icons = { icons: v12Icons?.icons ?? {}, goods: v12Icons?.goods ?? {} };
    // a name is not unique ("M-7" is 301001 but also 12 dino claws 119xxx, dual pistols share their single's name): the
    // kill feed / kill icon gets a name, so prefer a normal weapon over a dino (ClassType 19/20) or dual one, then the lowest id
    const rank = (id: number) => { const ct = Math.trunc((id % 100000) / 1000); return (ct === 19 || ct === 20 ? 1e7 : 0) + ([14, 15, 18, 35].includes(ct) ? 1e6 : 0) + id; };
    for (const w of weapons.weapons ?? []) {
      if (w.pb?.crosshair?.expand !== undefined) this.xhExpand.set(w.id, w.pb.crosshair.expand);
      if (!this.weaponNames.has(w.id)) this.weaponNames.set(w.id, w.name);
      const k = w.name.toLowerCase(), cur = this.weaponIds.get(k);
      if (cur === undefined || rank(w.id) < rank(cur)) this.weaponIds.set(k, w.id);
      const l = this.weaponIdsByName.get(k);
      if (l) l.push(w.id); else this.weaponIdsByName.set(k, [w.id]);
    }
    for (const g of GLACIER_WEAPONS) {
      this.weaponNames.set(g.id, g.hudName);
      for (const label of [g.hudName.toLowerCase(), g.name.toLowerCase()]) {
        this.weaponIds.set(label, g.id);
        this.weaponIdsByName.set(label, [g.id]);
      }
    }
    for (const nw of NEON_WEAPONS) {
      this.weaponNames.set(nw.id, nw.hudName);
      for (const label of [nw.hudName.toLowerCase(), nw.name.toLowerCase()]) {
        this.weaponIds.set(label, nw.id);
        this.weaponIdsByName.set(label, [nw.id]);
      }
    }
    this.box.style.visibility = "hidden";
    // the CChainKills kill-message banner (Cross exe) is shown; the caption fallback has no Cross geometry: hidden holder
    this.undecoded.append(this.killBanner);
    // CChallengeBoard (layout.ts MISSION_PANEL) and the mission notice (+0x2a0) are absolute window px: on the root, not the design box
    this.fx.before(this.mission, this.banner);
    // CChainKills sizes and slots are absolute screen px too (52 x 56 at W - (52n + 183), H - 65; only the birth uses sx/sy)
    this.fx.before(this.kLayer);
    this.box.append(this.undecoded, this.feedLayer, this.chainBanner);
    // end screen: Cross Result_BG; its confirm button is the only click target (the HUD ignores the mouse)
    const lobbyParam = typeof location !== "undefined" ? new URLSearchParams(location.search).get("lobby") : null;
    const useClassicFinal = lobbyParam === "classic" || lobbyParam === "cross" || (lobbyParam !== "neon" && getSettings().lobbyUi === "cross");
    const resultTree = useClassicFinal && crossHud ? crossResultTree(crossHud.root) : undefined;
    if (resultTree) this.crossFinal = new CrossFinal(this.box, resultTree, () => this.onFinal.ok?.());
    else this.crossFinal = new NeonFinal(this.root, () => this.onFinal.ok?.());
    this.ready = true;
    this.layout();
  }

  /** StartAnnounceMessage 0x699790: 2D (0x699c50 listener flag 1) at the clip's listener volume (Voice.RSC MV_Ann_*: 100)
   *  x the effects gauge; HTMLAudio volume stops at 1 like an FMOD channel */
  private announceLevel(id: string, st: GameSettings = getSettings()): number {
    return Math.min(0.85, (soundInfo(this.announceFiles?.[id]).lvol / 100) * sfxGain(st) * 0.85);
  }

  /** announce.json (pb-extract-tools export-announce2017.mjs, Cross Sound_voice_Announce.i3Pack): every voice line buffered up front
   *  (an Audio made on its first play waited for the network: the first kill voice came late). */
  private async loadAnnounce(assetsBase: string): Promise<void> {
    const idx = await json<{ files: Record<string, string> } | null>(`${assetsBase}/sfx/announce/announce.json`, null);
    if (this.disposed) return;
    this.announceFiles = idx?.files ?? null;
    for (const [id, rel] of Object.entries(this.announceFiles ?? {})) {
      if (this.announceAudio.has(id)) continue;
      const a = newAudio(`${assetsBase}/sfx/announce/${rel}`);
      a.preload = "auto";
      this.announceAudio.set(id, a);
    }
    // a gauge change applies to a line already playing too (the battle's ESC Configuração is live)
    this.unsubAnnounceVolume ??= onSettings((st) => { for (const [id, a] of this.announceAudio) a.volume = this.announceLevel(id, st); });
  }

  /** MV_Ann_*.wav / UI_HUD_Revenge_Effect.wav (pb-extract-tools export-announce2017.mjs), 2D one-shot, no positional audio. */
  private playAnnounce(id: string): void {
    const rel = this.announceFiles?.[id];
    if (!rel) return;
    let a = this.announceAudio.get(id);
    if (!a) { a = newAudio(`${UI_BASE.replace(/\/ui$/, "")}/sfx/announce/${rel}`); this.announceAudio.set(id, a); }
    else a.currentTime = 0;
    a.volume = this.announceLevel(id);
    void a.play().catch(() => {});
  }

  /**
   * Own kill: every mark in `marks` (src/game/pbHud/killmarks.ts, already in announcement order: this kill's shot
   * descriptor(s), then the multi-kill combo tier, then the no-death chain tier) gets its own kill_message.i3i
   * sprite (or caption fallback, e.g. revenge's flavoured STR_INGAME_HUD_REVENGE_* text) and voice line, shown one
   * after another 0.6s apart — CChainKills::_PushKillMessage pushes one banner per event, not a single winner.
   */
  playGlacierSwitch(weaponName?: string, mode?: "single" | "dual"): void {
    this.glacierFx.playSwitch(weaponName, mode);
  }

  stopGlacierSwitch(): void {
    this.glacierFx.stopSwitch();
  }

  playNeonSwitch(weaponName?: string, isMelee = false): void {
    this.neonFx.playSwitch(weaponName, isMelee);
  }

  stopNeonSwitch(): void {
    this.neonFx.stopSwitch();
  }

  killMark(marks: KillMarkDef[], opts?: { glacier?: boolean; neon?: boolean }): void {
    if (this.disposed) return;
    let delay = 0;
    const useGlacier = GLACIER_XMAS_KILL_THEME || !!opts?.glacier;
    const useNeon = !useGlacier && !!opts?.neon;
    for (const m of marks) {
      const tid = window.setTimeout(() => {
        if (this.disposed) return;
        if (useGlacier && this.glacierFx.showKillBanner(m.id)) {
          this.playAnnounce(m.sound);
          return;
        }
        if (useNeon && this.neonFx.showKillBanner(m.id)) {
          this.playAnnounce(m.sound);
          return;
        }
        if (markSprite(m)) this.spriteMark(m, false);
        else if (m.caption && getSettings().textEffect) { // Option > Game: Efeito de texto
          this.killBanner.textContent = m.caption;
          this.killBanner.classList.add("on");
          this.killBannerT = 0;
          this.killBannerLife = m.duration;
        }
        this.playAnnounce(m.sound);
      }, delay * 1000);
      this.killTimers.push(tid);
      delay += 0.6;
    }
  }

  /**
   * A mark drawn from kill_message.i3i / kill_message1.i3i (def.sprite) with its announce voice, e.g. the victim's HELMET PROTECTION or the
   * MISSION START banner. Every cell goes through the CChainKills queue and animation (ChainBanners): kill_message1 is the same node
   * (CChainKills 0x7b17b1 sets +0x5d4 = kill_message1 on the banner that 0x7afb7d sets for kill_message).
   * `voice` false: the caller plays the clip itself.
   */
  spriteMark(def: KillMarkDef, voice = true): void {
    const s = markSprite(def);
    if (s) this.chainBanners.push(s);
    if (voice) this.playAnnounce(def.sound);
  }

  private tickKillBanner(dt: number): void {
    const f = this.chainBanners.update(dt, this.dw, 768), cb = this.chainBanner;
    if (!f) {
      if (cb.style.display !== "none") cb.style.display = "none";
    } else {
      const sheetUrl = `${CROSS_HUD}/hud/${killSheetFile(f.sheet)}`;
      const hd = getHdKillSheet(sheetUrl);
      if (hd) {
        const key = `${sheetUrl}|${f.cellX},${f.cellY}`;
        if (this.chainCellKey !== key) {
          this.chainCellKey = key;
          const cg = this.chainBannerCv.getContext("2d");
          if (cg) {
            cg.clearRect(0, 0, 1024, 204);
            cg.imageSmoothingEnabled = true;
            cg.imageSmoothingQuality = "high";
            cg.drawImage(hd, f.cellX * 2, f.cellY * 2, 1024, 204, 0, 0, 1024, 204);
          }
        }
        if (this.chainBannerCv.style.display !== "block") this.chainBannerCv.style.display = "block";
        cb.style.cssText = `display:block;left:${f.x}px;top:${f.y}px;width:${f.w}px;height:${f.h}px;opacity:${f.alpha / 255};background-image:none`;
      } else {
        if (this.chainBannerCv.style.display !== "none") this.chainBannerCv.style.display = "none";
        const k = f.w / 512;
        cb.style.cssText = `display:block;left:${f.x}px;top:${f.y}px;width:${f.w}px;height:${f.h}px;opacity:${f.alpha / 255};background-image:url(${sheetUrl});background-size:${1024 * k}px ${1024 * k}px;background-position:${-f.cellX * k}px ${-f.cellY * k}px`;
      }
    }
    if (this.killBannerT < 0) return;
    this.killBannerT += dt;
    if (this.killBannerT >= this.killBannerLife) { this.killBannerT = -1; this.killBanner.classList.remove("on"); }
  }

  /** a kill star (killStars.ts): `kind` = Hud.i3i cell from killmarks.ts starVariant */
  addKillStar(kind: number): void {
    this.kstars.add(kind);
  }

  /** another victim of the shot behind the newest star: its number goes up; false when there is no star */
  bumpKillStar(): boolean {
    return this.kstars.bumpLast();
  }

  /** own death / new round: the stars and the crest go away (CChainKills::_ResetStars 0x7bb150) */
  resetKillStars(): void {
    this.kstars.reset();
  }

  /** ItemClass (1 primary .. 4 explosive) and ClassType (6 shotgun) of a weapon by name; 0 when unknown */
  weaponClassOf(name: string): { itemClass: number; classType: number } {
    const id = this.weaponIds.get(name.toLowerCase());
    return id === undefined ? { itemClass: 0, classType: 0 } : { itemClass: Math.trunc(id / 100000), classType: Math.trunc((id % 100000) / 1000) };
  }

  /** CChainKills::_UpdateStars: the crest + stars of killStars.ts drawn with the real Hud.i3i / kill_mark_HistoryBG.i3i cells */
  private tickKillStars(dt: number): void {
    const f = this.kstars.update(dt, (this.dw * this.scale) / this.u, (768 * this.scale) / this.u);
    const hasAny = !!f.crest || f.stars.some(Boolean);
    if (!hasAny) {
      if (!this.kstarsActive) return;
      this.kstarsActive = false;
      this.kcrest.style.display = "none";
      for (let i = 0; i < MAX_STARS; i++) {
        this.kspr[i].style.display = "none";
        this.ktxt[i].style.display = "none";
      }
      return;
    }
    this.kstarsActive = true;
    const hud = `url(${CROSS_HUD}/hud/Hud.png)`;
    const cr = this.kcrest;
    if (f.crest) cr.style.cssText = `display:block;left:${f.crest.x}px;top:${f.crest.y}px;width:${f.crest.w}px;height:${f.crest.h}px;opacity:${f.crest.alpha / 255}`;
    else if (cr.style.display !== "none") cr.style.display = "none";
    for (let i = 0; i < MAX_STARS; i++) {
      const el = this.kspr[i], tx = this.ktxt[i], v = f.stars[i];
      if (!v) {
        if (el.style.display !== "none") el.style.display = "none";
        if (tx.style.display !== "none") tx.style.display = "none";
        continue;
      }
      const c = starCell(v.kind), kx = v.w / c.w, ky = v.h / c.h;
      el.style.cssText = `display:block;left:${v.x}px;top:${v.y}px;width:${v.w}px;height:${v.h}px;opacity:${v.alpha / 255};background-image:${hud};background-size:${1024 * kx}px ${512 * ky}px;background-position:${-c.x * kx}px ${-c.y * ky}px`;
      if (v.count > 1) { tx.textContent = String(v.count); tx.style.cssText = `display:flex;left:${v.x}px;top:${v.y}px`; } else if (tx.style.display !== "none") tx.style.display = "none";
    }
  }

  /** item icon (cross/icons/index.json with v12-map.json fallback) as CSS: scaled into a w x h box (contain), centred. null = none. */
  iconCss(id: number, w: number, h: number): string | null {
    const resolvedId = canonicalIconId(id);
    const flt = weaponIconFilter(id) || (resolvedId !== id ? weaponIconFilter(resolvedId) : "");
    const fltCss = flt ? `;filter:${flt}` : "";
    const r = this.icons.icons[String(resolvedId)] ?? (isServerThrowable(resolvedId) && pack2017Id(resolvedId) ? this.icons.icons[String(pack2017Id(resolvedId))] : undefined);
    const a = r?.atlas ? (this.icons.atlases[r.atlas] ?? { sheet: r.sheet, w: 512, h: 512 }) : undefined;
    if (r && r.status !== "missing" && a) {
      const k = Math.min(w / r.w, h / r.h);
      const dw = r.w * k, dh = r.h * k, ox = (w - dw) / 2, oy = (h - dh) / 2;
      return `position:absolute;left:${ox}px;top:${oy}px;width:${dw}px;height:${dh}px;background:url("${UI_BASE}/${a.sheet}") -${r.x * k}px -${r.y * k}px / ${a.w * k}px ${a.h * k}px no-repeat${fltCss}`;
    }
    const v = this.v12Icons.icons[String(resolvedId)] ?? this.v12Icons.goods[String(resolvedId)];
    if (!v || !(v.w > 0 && v.h > 0)) return null;
    const k = Math.min(w / v.w, h / v.h);
    const dw = v.w * k, dh = v.h * k, ox = (w - dw) / 2, oy = (h - dh) / 2;
    return `position:absolute;left:${ox}px;top:${oy}px;width:${dw}px;height:${dh}px;background:url("${UI_BASE}/${v.p}") 0px 0px / ${dw}px ${dh}px no-repeat${fltCss}`;
  }

  /** Window size -> design box + anchors. Skips DOM layout reads unless resize happened. */
  private fit(): boolean {
    if (!this.sizeDirty && this.winW > 0 && this.winH > 0) return false;
    const W = this.root.clientWidth || window.innerWidth, H = this.root.clientHeight || window.innerHeight;
    if (W <= 0 || H <= 0) {
      this.sizeDirty = true;
      return false;
    }
    this.winW = W;
    this.winH = H;
    this.sizeDirty = false;
    const dpr = Math.min(isMobileDevice() ? 1.25 : 2, window.devicePixelRatio || 1);
    const fxBox = Math.max(560, Math.round(H * 0.52));
    const fxW = Math.min(W, fxBox), fxH = Math.min(H, fxBox);
    const rw = Math.round(fxW * dpr), rh = Math.round(fxH * dpr);
    if (this.fxW !== fxW || this.fxH !== fxH || this.fx.width !== rw || this.fx.height !== rh) {
      this.fxW = fxW;
      this.fxH = fxH;
      this.fx.width = rw;
      this.fx.height = rh;
      this.fx.style.width = `${fxW}px`;
      this.fx.style.height = `${fxH}px`;
      this.fxPaintedKey = "";
    }
    const u = hudScale(W, H);
    if (u !== this.u || W !== this.lastW || H !== this.lastH || this.ui.style.width === "") {
      this.u = u;
      this.lastW = W;
      this.lastH = H;
      applyScale(this.ui, W, H, u);
      applyScale(this.kLayer, W, H, u); // kill stars: window px too
    }
    const s = H / 768, dw = W / s;
    if (s === this.scale && dw === this.dw) return false;
    this.scale = s;
    this.dw = dw;
    this.box.style.width = `${dw}px`;
    this.box.style.transform = `scale(${s})`;
    this.layout();
    return true;
  }

  private isTouchHud(): boolean {
    return typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;
  }

  private layout(): void {
    if (!this.ready) return;
    if (this.isTouchHud()) {
      this.feedLayer.style.cssText = "position:absolute;top:8px;left:184px;width:360px;height:140px;pointer-events:none";
    } else {
      this.feedLayer.style.cssText = `position:absolute;top:26px;left:${this.dw - 1024}px;width:1024px;height:768px;pointer-events:none`;
    }
    const cx = (this.dw - 1024) / 2;
    if (this.crossFinal instanceof CrossFinal) this.crossFinal.root.style.left = `${cx}px`;
  }

  /** end-of-match screen callbacks: leave button / tab picked (0 Score, 1 Reward) */
  readonly onFinal: { ok?: () => void; tab?: (i: 0 | 1) => void } = {};

  setVisible(on: boolean): void {
    this.root.style.display = on ? "" : "none";
    if (on) this.sizeDirty = true;
    this.telemetry.setVisible(on && !this.lastFinalActive);
  }
  private dbgAt = 0;
  isDebugVisible(): boolean { return this.showDevDbg; }
  /** debug overlay: hidden in normal play, opt-in via ?debug=1 */
  debug(text: string): void {
    if (!this.showDevDbg) return;
    const now = performance.now();
    if (now - this.dbgAt < 250) return;
    this.dbgAt = now;
    if (this.dbg.textContent !== text) this.dbg.textContent = text;
  }
  /** the ready countdown line (game.ts, every frame of the countdown); a notice() on top of it wins until its time is up */
  setBanner(text: string, sub: string): void {
    this.countdown = [text, sub].filter(Boolean).join(" ");
  }

  /**
   * Mission notice, CHud::SetMissionNoticeString 0x73f7a0: text node +0x2a0, 600x36 at
   * (W/2 - 300 + dx, 130 + Yn + dy), 16 bold, colour (240,210,110), centred, hard cut at its lifetime (no fade). One node: a new
   * notice replaces the last one. sec 0 clears it. Yn = stageY0 (18 for the stage types 4 / 13 / 45); the 0x707d90 case (+30) has no web equivalent.
   */
  notice(text: string, sec: number): void {
    this.noticeText = sec > 0 ? text : "";
    this.noticeLeft = sec;
  }

  // ---- per frame

  render(d: HudData, dt: number, fx: { crosshair: boolean; spreadDeg: number; feet: [number, number, number] | null; yaw: number; blips: Blip[]; map: string }): void {
    this.fit();
    if (this.noticeLeft > 0 && (this.noticeLeft -= dt) <= 0) this.noticeText = "";
    const line = this.noticeText || this.countdown;
    if (this.banner.textContent !== line) this.banner.textContent = line;
    const y0 = stageY0(d.stageType ?? 0);
    if (this.bannerY0 !== y0) { this.bannerY0 = y0; this.banner.style.top = `${130 + y0}px`; }
    if (this.ready) {
      const W = (this.winW || window.innerWidth) / this.u, H = (this.winH || window.innerHeight) / this.u;
      const finalActive = !!d.final;
      const live = !finalActive && d.phase !== "ended";
      if (finalActive !== this.lastFinalActive) {
        this.lastFinalActive = finalActive;
        this.ui.style.display = finalActive ? "none" : "";
        this.feedLayer.style.display = finalActive ? "none" : "";
        this.chainBanner.style.display = finalActive ? "none" : "";
        this.kLayer.style.display = finalActive ? "none" : "";
        this.mission.style.display = finalActive ? "none" : (this.lastMissionShow ? "block" : "none");
        this.banner.style.display = finalActive ? "none" : "";
        this.fx.style.display = finalActive ? "none" : (this.fxVisible ? "block" : "none");
        this.xhEl.style.display = finalActive ? "none" : (this.xhPaintedKey ? "block" : "none");
        this.bloodEl.style.display = finalActive ? "none" : (this.lastBloodOn ? "block" : "none");
        this.flash.style.display = finalActive ? "none" : (this.lastFlashOn ? "block" : "none");
        if (finalActive) this.help.style.display = "none";
        this.telemetry.setVisible(!finalActive && this.root.style.display !== "none");
      }
      // Cross exe panels (window px). Kill cam, round result and minimap have no decoded Cross position yet: not drawn.
      this.chara.render(d, W, H, live && !d.dead && !d.showBoard && !d.observing);
      this.dash.render(d, W, H, live);
      this.tab.render(d, W, H, live && d.showBoard);
      this.bombHud.render(d, W, H, live);
      this.targetHud.render(d, W, H, live);
      this.revengePanel.render(this.revenge.current, W, H, live && !d.showBoard && this.revenge.visible);
      this.roundBanner.render(d, W, H);
      if (!finalActive) this.drawMission(missionPanelState(d));
      this.xhLen = crosshairLen(d.weapon.id === undefined ? undefined : this.xhExpand.get(d.weapon.id));
      this.yaw = fx.yaw;
      const radar = live && !d.dead && !d.showBoard && d.observing !== "fly";
      this.loadMinimap(fx.map);
      const minimapDisplay = radar && this.mmInfo ? "" : "none";
      if (this.mmPanel.style.display !== minimapDisplay) this.mmPanel.style.display = minimapDisplay;
      const mmDpr = isMobileDevice() ? 1 : Math.min(2, window.devicePixelRatio || 1);
      if (radar && this.mmInfo) {
        const now = performance.now();
        const elapsed = now - this.mmLastAt;
        const forceMm = this.mmDrawnBlips === null || this.mmDrawnDpr !== mmDpr;
        const fxX = fx.feet?.[0] ?? NaN;
        const fxZ = fx.feet?.[2] ?? NaN;
        const allyCount = fx.blips.reduce((n, b) => n + (b.team === d.myTeam ? 1 : 0), 0);
        const moved = Math.hypot(fxX - this.mmLastX, fxZ - this.mmLastZ) > 0.25 || Math.abs(fx.yaw - this.mmLastYaw) > 0.06 || allyCount !== this.mmLastAllyCount;
        if (forceMm || (elapsed >= 50 && (moved || elapsed >= 150))) {
          this.mmDrawnBlips = fx.blips;
          this.mmDrawnDpr = mmDpr;
          this.mmLastAt = now;
          this.mmLastX = fxX;
          this.mmLastZ = fxZ;
          this.mmLastYaw = fx.yaw;
          this.mmLastAllyCount = allyCount;
          this.drawMinimap(fx.feet, fx.yaw, fx.blips, d.myTeam);
        }
      }
      this.crossFinal?.show(finalActive);
      if (finalActive && d.final) this.crossFinal?.render(d.final, d.rows);
      const finalBackground = finalActive ? "rgba(3, 6, 14, 0.78)" : "";
      if (this.root.style.background !== finalBackground) this.root.style.background = finalBackground;
      if (this.box.style.visibility) this.box.style.visibility = "";
    }
    this.tickFeed(dt);
    this.tickKillBanner(dt);
    this.tickKillStars(dt);
    this.revenge.tick(dt);
    if (!this.lastFinalActive) {
      this.drawFx(dt, fx.crosshair ? fx.spreadDeg : null);
      this.drawBlood(dt);
      this.drawFlash();
    }
  }

  /** CHud+0x600 Update 0x706ad0: one row per task (state icon + wrapped text), the middle piece as tall as the rows' total advance */
  private drawMission(m: MissionPanelState): void {
    if (m.show !== this.lastMissionShow) {
      this.lastMissionShow = m.show;
      this.mission.style.display = m.show ? "block" : "none";
    }
    if (!m.show) return;
    const key = JSON.stringify(m.rows);
    if (key === this.missionKey) return;
    this.missionKey = key;
    const P = MISSION_PANEL, T = P.text;
    const g = (this.missionFont ??= document.createElement("canvas").getContext("2d")!);
    g.font = `normal ${T.font}px ${HUD_FONT}`;
    const box = missionPanelBox(m.rows, P.top.y, (s) => g.measureText(s).width);
    const sprite = (r: Rect, src: Rect): HTMLElement => {
      const el = document.createElement("i");
      missionSprite(el, src, r.w, r.h);
      el.style.left = `${r.x}px`;
      el.style.top = `${r.y}px`;
      return el;
    };
    const els = [sprite(box.top, P.top.src), sprite(box.mid, P.mid.src), sprite(box.bottom, P.bottom.src)];
    for (const r of box.rows) {
      els.push(sprite(r.icon, r.src));
      for (const l of r.lines) {
        const tx = document.createElement("div");
        tx.className = "tx";
        tx.style.cssText = `left:${l.x}px;top:${l.y}px;width:${T.w}px;height:${T.line}px;font:normal ${T.font}px/${T.line}px ${HUD_FONT}`;
        tx.textContent = l.text;
        els.push(tx);
      }
    }
    this.mission.replaceChildren(...els);
  }

  /** the white screen over the scene and the HUD while the local player is flashed */
  drawFlash(): void {
    const a = localFlash.active ? localFlash.alpha / 255 : 0;
    const on = a > 0;
    if (on !== this.lastFlashOn) {
      this.lastFlashOn = on;
      this.flash.style.display = on ? "block" : "none";
    }
    if (on) {
      const op = a.toFixed(3);
      if (op !== this.lastFlashOp) {
        this.lastFlashOp = op;
        this.flash.style.opacity = op;
      }
    }
  }

  // ---- crosshair / hit marker / damage arcs (window px)

  hit(): void { this.hitT = 0; }
  /** round end banner (Cross CHud 0x73ffb0): winner 0 red / 1 blue / null draw */
  roundEnd(winner: Team | null): void { this.roundBanner.show(winner); }
  /** F1 held (CHud 0x73f1a0): help.i3i (CHud+0x3f8, texture 13) at (W/2-326, H/2-256) 652x512, uv 0,0,652,512. The GM observer's
   *  help_observer.i3i is drawn by ObserverHud. */
  helpImage(on: boolean): void {
    if (on) placeBox(this.help, (window.innerWidth >> 1) - 326, (window.innerHeight >> 1) - 256, 652, 512, `url("${CROSS_HUD}/hud/help.png") 0 0`);
    this.help.style.display = on ? "" : "none";
  }
  private grenades: { rel: number; dist: number; indicatorType?: string }[] = [];
  /** thrown objects to warn about: bearing (rel, +right) and distance in m (CHud 0x7443c0) */
  grenadeAlerts(list: { rel: number; dist: number; indicatorType?: string }[]): void { this.grenades = list; }
  damage(rel: number): void { this.arcs.push({ rel, yaw: this.yaw, alpha: 255 }); if (this.arcs.length > DAMAGE_ARC.max) this.arcs.shift(); }

  addSoundCue(rel: number, kind: "step" | "shot"): void {
    for (const c of this.soundCues) {
      if (c.kind === kind && Math.abs(Math.atan2(Math.sin(c.rel - rel), Math.cos(c.rel - rel))) < 0.35) {
        c.rel = rel;
        c.yaw = this.yaw;
        c.alpha = 1;
        return;
      }
    }
    this.soundCues.push({ rel, yaw: this.yaw, alpha: 1, kind });
    if (this.soundCues.length > 6) this.soundCues.shift();
  }

  setDeathRecap(recap: { killer: string; weapon: string; headshot: boolean; damage: number; hits: number; respawnIn: number } | null): void {
    if (!recap) {
      if (this.lastDeathCardKey !== "") {
        this.lastDeathCardKey = "";
        this.deathCard.style.display = "none";
      }
      return;
    }
    const sec = Math.max(0, Math.ceil(recap.respawnIn));
    const key = `${recap.killer}|${recap.weapon}|${recap.headshot ? 1 : 0}|${Math.round(recap.damage)}|${recap.hits}|${sec}`;
    if (key === this.lastDeathCardKey) return;
    this.lastDeathCardKey = key;
    this.deathCard.textContent = "";
    const top = document.createElement("div");
    top.style.cssText = "font-size:12.5px;font-weight:800;color:#fca5a5;";
    top.textContent = `Tumbang oleh ${recap.killer}${recap.headshot ? " · HEADSHOT" : ""}`;
    const sub = document.createElement("div");
    sub.style.cssText = "font-size:11.5px;color:#e2e8f0;margin-top:2px;";
    const dmgPart = recap.hits > 0 ? ` · ${Math.round(recap.damage)} dmg (${recap.hits} hit)` : "";
    const respPart = sec > 0 ? ` · Respawn ${sec}s` : "";
    sub.textContent = `${recap.weapon || "Senjata"}${dmgPart}${respPart}`;
    this.deathCard.append(top, sub);
    this.deathCard.style.display = "block";
  }

  /**
   * The red frame the client paints over the screen when the local player is hit (layout.ts SCREEN_BLOOD). Drawn
   * twice, the second copy mirrored, because blood.i3i only has bands on the top / bottom / left edges. Fades out
   * linearly over SCREEN_BLOOD.life; a second hit before it is gone just restarts it at full.
   */
  private drawBlood(dt: number): void {
    if (this.blood < 0) {
      if (this.lastBloodOn) {
        this.lastBloodOn = false;
        this.bloodEl.style.display = "none";
      }
      return;
    }
    this.blood += dt; // seconds since the trigger (Cross 0x746c80: alpha = cos(t / 2) for pi s)
    if (!this.bloodTex || this.blood >= SCREEN_BLOOD.life) {
      this.blood = -1;
      if (this.lastBloodOn) {
        this.lastBloodOn = false;
        this.bloodEl.style.display = "none";
      }
      return;
    }
    if (!this.lastBloodOn) {
      this.lastBloodOn = true;
      this.bloodEl.style.display = "block";
    }
    // Cross CHud::CreateHUD 0x739bd0 sprites +0x61c / +0x64c mirrored via CSS halves
    const op = Math.max(0, Math.min(1, Math.cos(this.blood / 2))).toFixed(3);
    if (op !== this.lastBloodOp) {
      this.lastBloodOp = op;
      this.bloodEl.style.opacity = op;
    }
  }

  private drawFx(dt: number, spreadDeg: number | null): void {
    const W = this.lastW || this.winW || window.innerWidth;
    const H = this.lastH || this.winH || window.innerHeight;
    const rw = Math.round(W), rh = Math.round(H);
    const useDomXh =
      this.crosshairType === "Crosshair_Cross" ||
      this.crosshairType === "Crosshair_CrossDot" ||
      this.crosshairType === "Crosshair_Dot";
    const colStr = `rgba(${this.crosshairColor[0]},${this.crosshairColor[1]},${this.crosshairColor[2]},${this.crosshairColor[3] / 255})`;

    if (spreadDeg !== null && useDomXh) {
      if (this.xhEl.style.display !== "block") this.xhEl.style.display = "block";
      if (this.crosshairType === "Crosshair_Dot") {
        const xhKey = `dot|${colStr}`;
        if (xhKey !== this.xhPaintedKey) {
          this.xhPaintedKey = xhKey;
          this.xhBars[0].style.cssText =
            `display:block;left:50%;top:50%;width:5px;height:5px;transform:translate(-50%,-50%) rotate(45deg);background:${colStr};box-shadow:0 0 0 1px rgba(0,0,0,.78);`;
          for (let i = 1; i < 5; i++) this.xhBars[i].style.display = "none";
        }
      } else {
        const shape = crosshairShape(this.crosshairType, rw, rh, spreadDeg, this.xhLen);
        const rects = shape.rects;
        const xhKey = `${rw}|${rh}|${this.crosshairType}|${this.xhLen}|${colStr}|` +
          rects.map((l) => `${Math.round(l.x)},${Math.round(l.y)},${l.w},${l.h}`).join(";");
        if (xhKey !== this.xhPaintedKey) {
          this.xhPaintedKey = xhKey;
          for (let i = 0; i < 5; i++) {
            const el = this.xhBars[i], l = rects[i];
            if (!l) { el.style.display = "none"; continue; }
            if (i === 4 && this.crosshairType === "Crosshair_CrossDot") {
              el.style.cssText =
                `display:block;transform:none;left:${Math.round(l.x - 0.5)}px;top:${Math.round(l.y - 0.5)}px;width:2px;height:2px;background:${colStr};box-shadow:0 0 0 1px rgba(0,0,0,.65);`;
            } else {
              el.style.cssText = `display:block;transform:none;left:${Math.round(l.x)}px;top:${Math.round(l.y)}px;width:${l.w}px;height:${l.h}px;background:${colStr}`;
            }
          }
        }
      }
    } else if (this.xhPaintedKey || this.xhEl.style.display !== "none") {
      this.xhPaintedKey = "";
      this.xhEl.style.display = "none";
    }

    const effects = this.hitT >= 0 || this.arcs.length > 0 || this.soundCues.length > 0 || this.grenades.length > 0;
    const canvasCrosshair = spreadDeg !== null && !useDomXh;
    const needCanvas = effects || canvasCrosshair;
    const g = this.g;

    if (!needCanvas) {
      if (this.fxHasContent) {
        g.setTransform(1, 0, 0, 1, 0, 0);
        g.clearRect(0, 0, this.fx.width, this.fx.height);
        this.fxHasContent = false;
        this.fxPaintedKey = "";
      }
      if (this.fxVisible) {
        this.fxVisible = false;
        this.fx.style.display = "none";
      }
      return;
    }

    if (this.fx.width <= 0 || this.fx.height <= 0 || this.fxW <= 0 || this.fxH <= 0) {
      this.sizeDirty = true;
      this.fit();
    }

    if (!this.fxVisible || this.fx.style.display !== "block") {
      this.fxVisible = true;
      this.fx.style.display = "block";
    }

    const ringKey = !canvasCrosshair
      ? "none"
      : `ring:${Math.round(crosshairRadius(rh, spreadDeg!) * 2)}`;
    const fxKey = effects ? "" : `${rw}|${rh}|${this.xhLen}|${colStr}|${ringKey}`;
    if (!effects && fxKey === this.fxPaintedKey) return;
    this.fxPaintedKey = fxKey;

    const dpr = this.fx.width / Math.max(1, this.fxW || W);
    const ox = ((this.fxW || W) - W) / 2, oy = ((this.fxH || H) - H) / 2;
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.clearRect(0, 0, this.fx.width, this.fx.height);
    g.setTransform(dpr, 0, 0, dpr, ox * dpr, oy * dpr);
    this.fxHasContent = true;

    // damage arcs: Cross CHud add 0x744030 / update 0x747bf0, identical to the 2017 one (layout.ts DAMAGE_ARC)
    const tex = this.hudTex;
    for (let i = this.arcs.length - 1; i >= 0; i--) {
      const a = this.arcs[i];
      a.alpha -= damageArcFade(dt);
      if (a.alpha <= 0) { this.arcs.splice(i, 1); continue; }
      if (!tex) continue;
      const r = damageArcRect(), s = DAMAGE_ARC.src;
      g.save();
      g.globalAlpha = a.alpha / 255;
      g.translate(W / 2, H / 2);
      g.rotate(a.rel + this.yaw - a.yaw); // the camera turn since the hit is added to the angle every frame (0xd87b24)
      g.drawImage(tex, s.x, s.y, s.w, s.h, r.x, r.y, r.w, r.h);
      g.restore();
    }
    // grenade warning (layout.ts GRENADE_WARN, Cross CHud 0x7443c0): rel = -a, so (W/2 - R sin a, H/2 - R cos a) = centre + R (sin rel, -cos rel)
    if (tex) for (const { rel, dist, indicatorType } of this.grenades) {
      const G = GRENADE_WARN, c5 = indicatorType === "C5", B = c5 ? G.c5.badge : G.badge, T = c5 ? G.c5.text : G.text, A = G.arrow;
      const bx = W / 2 + G.rBadge * Math.sin(rel), by = H / 2 - G.rBadge * Math.cos(rel);
      g.drawImage(tex, B.x, B.y, B.w, B.h, bx - B.dw / 2, by - B.dh / 2, B.dw, B.dh);
      g.save();
      g.translate(W / 2, H / 2);
      g.rotate(rel);
      g.translate(0, -G.rArrow);
      g.drawImage(tex, A.x, A.y, A.w, A.h, -A.w / 2, -A.h / 2, A.w, A.h);
      g.restore();
      g.font = `${T.font}px ${HUD_FONT}`;
      g.fillStyle = "#fff";
      g.textBaseline = "top";
      g.fillText(`${dist.toFixed(1)}M`, bx + B.dw / 2 - T.dx, by + B.dh / 2 - T.dy);
    }
    for (let i = this.soundCues.length - 1; i >= 0; i--) {
      const c = this.soundCues[i];
      c.alpha -= dt / (c.kind === "shot" ? 0.85 : 0.65);
      if (c.alpha <= 0) { this.soundCues.splice(i, 1); continue; }
      const r = c.kind === "shot" ? 78 : 64;
      g.save();
      g.globalAlpha = Math.max(0, Math.min(1, c.alpha)) * 0.9;
      g.translate(W / 2, H / 2);
      g.rotate(c.rel + this.yaw - c.yaw);
      g.strokeStyle = c.kind === "shot" ? "#fb923c" : "#7dd3fc";
      g.lineWidth = c.kind === "shot" ? 2.5 : 2;
      g.lineCap = "round";
      g.lineJoin = "round";
      g.beginPath();
      g.moveTo(-8, -r + 5);
      g.lineTo(0, -r - 3);
      g.lineTo(8, -r + 5);
      g.stroke();
      g.restore();
    }
    if (canvasCrosshair) {
      const shape = crosshairShape(this.crosshairType, rw, rh, spreadDeg!, this.xhLen);
      g.globalAlpha = 1;
      g.globalCompositeOperation = "source-over";
      g.fillStyle = colStr;
      if (shape.poly) { g.beginPath(); shape.poly.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y))); g.closePath(); g.fill(); }
      if (shape.loop) { g.strokeStyle = colStr; g.lineWidth = 1; g.beginPath(); shape.loop.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y))); g.closePath(); g.stroke(); }
    }
    // hit marker: frame-based like OnUpdate 0x74eee0 (hitT = frames since SetHit)
    if (this.hitT >= 0) {
      const M = HITMARK, a = M.alpha0 - M.alphaStep * this.hitT, hud = this.hudTex;
      if (a <= 0 || !hud) this.hitT = -1;
      else {
        const sz = Math.min(M.sizeMax, M.size0 + this.hitT), s = M.src;
        g.save();
        g.globalAlpha = a / 255;
        g.globalCompositeOperation = "lighter"; // SrcBlend 5 / DestBlend 2 (additive)
        g.drawImage(hud, s.x, s.y, s.w, s.h, W / 2 + M.dx, H / 2 + M.dy, sz, sz);
        g.restore();
        this.hitT++;
      }
    }
  }

  // ---- kill feed (layout.ts KILLFEED: Cross CHud::SetKillText 0x741210), rows in a 1024-wide layer right-anchored

  /** CHud::RecordRevenge (called from the kill feed only for kills where the local player is killer or victim) */
  recordRevenge(foe: RevengeFoe, me: string, delta: number): void { this.revenge.record(foe, me, delta); }

  addKill(
    killer: { name: string; team: Team } | null,
    victim: { name: string; team: Team },
    weapon: string,
    headshot: boolean,
    mine: boolean,
    opts?: { glacier?: boolean; neon?: boolean; killLabel?: string; killTone?: GlacierKillTone | NeonKillTone },
  ): void {
    const K = KILLFEED;
    const touch = this.isTouchHud();
    const maxRows = touch ? 4 : K.max;
    const ctx = this.g;
    ctx.font = `${emPx("Arial", K.font)}px ${HUD_FONT}`;
    const el = document.createElement("div");
    el.className = "pbhud-feed";
    const put = (cls: string, r: Rect, extra = "") => {
      const d = document.createElement("div");
      d.className = cls;
      d.style.cssText = `left:${r.x}px;top:${r.y}px;width:${r.w}px;height:${r.h}px;${extra}`;
      el.appendChild(d);
      return d;
    };
    const tex = `${CROSS_HUD}/hud/Hud.png`;
    const spr = (src: Rect, r: Rect, texW: number, texH: number, url: string) =>
      `background-image:url("${url}");background-size:${(texW * r.w) / src.w}px ${(texH * r.h) / src.h}px;background-position:${(-src.x * r.w) / src.w}px ${(-src.y * r.h) / src.h}px`;
    const txt = (text: string, r: Rect, t: Team, verticalCenter = false) => {
      const [cr, cg, cb] = t === 0 ? K.red : K.blue;
      put(
        "pbhud-txt",
        r,
        textCss({ text, ...r, face: "Arial", size: K.font, color: [cr, cg, cb], ax: 0, ay: 0 }, HUD_FONT) +
          `;text-shadow:1px 1px 0 rgba(0,0,0,.9)` +
          (verticalCenter ? ";display:flex;align-items:center" : ""),
      ).textContent = text;
    };
    const numId = /^\d+$/.test(weapon) ? Number(weapon) : undefined;
    const resolvedId = numId ?? this.weaponIds.get(weapon.toLowerCase());
    const weaponName = numId !== undefined ? (this.weaponNames.get(numId) ?? weapon) : weapon;
    const ki = this.killIconOf(resolvedId, weaponName);
    const putIcon = (iconRect: Rect) => {
      if (ki) {
        put("spr", iconRect, spr(ki.src, iconRect, 1024, 512, `${CROSS_HUD}/${ki.png}`));
      } else {
        const css = resolvedId !== undefined ? this.iconCss(resolvedId, iconRect.w, iconRect.h) : null;
        if (css) {
          // Wrap iconCss inside iconRect so iconCss's left/top centering offsets stay relative to the slot
          const wrap = put("spr", iconRect);
          const inner = document.createElement("div");
          inner.style.cssText = css;
          wrap.appendChild(inner);
        } else {
          put("pbhud-txt", iconRect, "font-size:9px;color:#ccc;justify-content:center").textContent = weaponName;
        }
      }
    };

    const isNeonFeed = !!opts?.neon;
    const isGlacierFeed = !isNeonFeed && !!opts?.glacier;
    let hs: HTMLElement | null = null;
    if (touch) {
      const measure = (s: string) => Math.trunc(ctx.measureText(s).width);
      let kw = killer?.name ? measure(killer.name) : 0;
      let vw = measure(victim.name);
      while (kw + vw > 168) {
        if (vw > kw) vw -= 2;
        else kw -= 2;
      }
      const killerTxt = killer?.name ? ellipsis(killer.name, Math.max(24, kw), measure) : "";
      const victimTxt = ellipsis(victim.name, Math.max(24, vw), measure);
      const padX = 8, gap = 6, iconW = 72, iconH = 26, rowH = 26;
      const badgeLead = isNeonFeed ? 20 : 0;
      const killerX = padX + badgeLead;
      const ktw = killerTxt ? Math.ceil(ctx.measureText(killerTxt).width) : 0;
      const iconX = killerTxt ? killerX + ktw + gap : padX + badgeLead;
      const victimX = iconX + iconW + gap;
      const vtw = Math.ceil(ctx.measureText(victimTxt).width);
      const totalW = victimX + vtw + padX;
      const bgStyle = isNeonFeed
        ? (mine ? "box-shadow:inset 2px 0 0 #00f5ff,inset 0 1px 0 rgba(0,245,255,.55),inset 0 -1px 0 rgba(255,43,214,.48),0 0 14px rgba(0,245,255,.32)" : "")
        : mine
          ? "border-radius:4px;background:rgba(28,22,8,.62);box-shadow:inset 0 0 0 1px rgba(250,204,21,.55)"
          : "border-radius:4px;background:rgba(8,12,20,.48)";
      put(isNeonFeed ? "spr pbhud-feed-neon" : isGlacierFeed ? "spr pbhud-feed-glacier" : "spr", { x: 0, y: 0, w: totalW, h: rowH }, bgStyle);
      if (isNeonFeed) {
        const bolt = put("neon-kf-bolt-end", { x: 5, y: 5, w: 16, h: 16 });
        bolt.innerHTML = NEON_KF_BOLT_SVG;
      }
      if (killer && killerTxt) txt(killerTxt, { x: killerX, y: 0, w: ktw + 2, h: rowH }, killer.team, true);
      putIcon({ x: iconX, y: 0, w: iconW, h: iconH });
      if (headshot) {
        const hsR = { x: iconX + iconW - 22, y: 1, w: 36, h: 24 };
        hs = put("spr", hsR, spr(K.hsSrc, hsR, 1024, 512, tex) + `;opacity:${K.hsAlpha};transform-origin:0 0;transform:scale(${K.hsScale(0)})`);
      }
      txt(victimTxt, { x: victimX, y: 0, w: vtw + 2, h: rowH }, victim.team, true);
    } else {
      const L = killFeedRow({ killer: killer?.name ?? "", victim: victim.name }, 0, 1024, (t) => ctx.measureText(t).width);
      if (isNeonFeed) {
        put("spr pbhud-feed-neon", L.me, mine ? "box-shadow:inset 2px 0 0 #00f5ff,inset 0 1px 0 rgba(0,245,255,.55),inset 0 -1px 0 rgba(255,43,214,.48),0 0 14px rgba(0,245,255,.32)" : "");
        const bolt = put("neon-kf-bolt-end", { x: L.me.x + 8, y: L.me.y + 4, w: 16, h: 16 });
        bolt.innerHTML = NEON_KF_BOLT_SVG;
        if (opts?.killLabel) {
          const tag = put("neon-kf-tag", { x: L.me.x + 28, y: L.me.y + 6, w: 96, h: 14 });
          tag.dataset.tone = opts.killTone ?? "headshot";
          tag.textContent = opts.killLabel;
        }
      } else if (isGlacierFeed) {
        put("spr pbhud-feed-glacier", L.me);
      } else if (mine) {
        put("spr", L.me, spr(K.meSrc, L.me, 1024, 512, tex));
      }
      if (killer) txt(L.killer, L.killerR, killer.team);
      putIcon(L.icon);
      if (headshot) hs = put("spr", L.hs, spr(K.hsSrc, L.hs, 1024, 512, tex) + `;opacity:${K.hsAlpha};transform-origin:0 0;transform:scale(${K.hsScale(0)})`);
      txt(L.victim, L.victimR, victim.team);
    }
    this.feedLayer.appendChild(el);
    this.feed.push({ el, t: 0, hs });
    while (this.feed.length > maxRows) this.feed.shift()!.el.remove();
    this.restackFeed();
  }
  /**
   * Kill list icon (Weapon_Kill*.i3i cell by the Cross Weapon.pef _UIShapeIndex, cross-hud index.killIcons.ord, layout.ts killIcon).
   * Server throwables may be numbered differently in the pef (throwables.ts ROWS), so they also try pack2017Id. An item the pef lacks
   * or flags without an icon takes the cell of another item of the same name.
   */
  private killIconOf(id: number | undefined, name: string): ReturnType<typeof killIcon> {
    if (id !== undefined && isNeonWeaponId(id)) return null; // Neon Series uses its own custom PNG icon via iconCss
    const icons = this.hudIndex.killIcons;
    const cand: number[] = [];
    if (id !== undefined) cand.push(canonicalIconId(id));
    if (!/^\d+$/.test(name)) cand.push(...(this.weaponIdsByName.get(name.toLowerCase()) ?? []).map(canonicalIconId).filter((x) => x !== id && ![19, 20].includes(Math.trunc((x % 100000) / 1000))).sort((a, b) => a - b));
    for (const c of cand) {
      const k = killIcon(icons, isServerThrowable(c) ? pack2017Id(c) || c : c);
      if (k) return k;
    }
    return null;
  }
  /**
   * System line of the kill list (CHud 0x74dd80: same 20 lines, 5 s, 30 px pitch, right aligned 13 px from the edge, white 13 px):
   * "<nick> Entrou no combate." (CStageBattle::_ProcessEvent_StartBattle 0x7766a3, STBL_IDX_GAME_INTRODUCE_PLAYER), " Deixou o combate."
   * (STBL_IDX_GAME_BYE_PLAYER, ProcessGameContext 0x768fa5). The nick is cut to 160 px with "..." (0x753c90).
   */
  addNotice(nick: string, suffix: string): void {
    const K = KILLFEED;
    const touch = this.isTouchHud();
    const maxRows = touch ? 4 : K.max;
    const ctx = this.g;
    ctx.font = `13px ${HUD_FONT}`;
    let n = nick;
    while (n.length > 1 && ctx.measureText(n).width > 160) n = n.slice(0, -1);
    if (n !== nick) n += "...";
    const text = n + suffix;
    const w = Math.ceil(ctx.measureText(text).width) + 2;
    const el = document.createElement("div");
    el.className = "pbhud-feed";
    const d = document.createElement("div");
    d.className = "pbhud-txt";
    d.style.cssText = touch
      ? `left:0;top:1px;width:${w + 14}px;height:24px;padding:0 7px;border-radius:4px;background:rgba(8,12,20,.42);font:normal 12px/1 ${HUD_FONT};text-shadow:1px 1px 0 rgba(0,0,0,.85);color:#fff`
      : `left:${1024 - w - 13}px;top:${K.pitch - 8}px;width:${w}px;height:${K.meH}px;font:normal 13px/1 ${HUD_FONT};text-shadow:1px 1px 0 rgba(0,0,0,.85);color:#fff`;
    d.textContent = text;
    el.appendChild(d);
    this.feedLayer.appendChild(el);
    this.feed.push({ el, t: 0, hs: null });
    while (this.feed.length > maxRows) this.feed.shift()!.el.remove();
    this.restackFeed();
  }
  clearFeed(): void { this.feed.forEach((f) => f.el.remove()); this.feed = []; }
  /** row n at y = (n+1)*30: the row layout was built for n = 0, so shift by n*30 (29px on compact mobile) */
  private restackFeed(): void {
    const pitch = this.isTouchHud() ? 29 : KILLFEED.pitch;
    this.feed.forEach((f, i) => (f.el.style.transform = `translateY(${i * pitch}px)`));
  }
  private tickFeed(dt: number): void {
    let changed = false;
    for (let i = this.feed.length - 1; i >= 0; i--) {
      const f = this.feed[i];
      f.t += dt;
      if (f.hs && f.t < 0.3) f.hs.style.transform = `scale(${KILLFEED.hsScale(f.t)})`;
      if (f.t >= KILLFEED.life) { f.el.remove(); this.feed.splice(i, 1); changed = true; } // no fade (0x74e3b2)
    }
    if (changed) this.restackFeed();
  }

  // ---- minimap (2017 mini_<Map>.i3i, hud-2017.mjs)

  /** Radar of the map: mini_<Map>.i3i + minfo_<Map>.txt of <Map>_SubData (CBattleHUD_MiniMap::Create 0x6fdc90). A minfo without
   *  RealMapScale needs _CalcMapScale 0x6fe3b0 (max X / Z extent of the world bound box) [INFERIDO: not ported, no radar there]. */
  private loadMinimap(map: string): void {
    if (map === this.mmMap) return;
    this.mmMap = map;
    this.mmDrawnBlips = null;
    this.mmImg = null;
    this.mmInfo = null;
    const r = radarOf(this.hudIndex, map), m = r?.status === "original" ? r.minfo : undefined;
    if (!r?.png || !m || m.realMapScale == null || m.realBakedSize == null || m.centerX == null || m.centerY == null) return;
    this.mmInfo = { w: r.w, h: r.h, realMapScale: m.realMapScale, realBakedSize: m.realBakedSize, centerX: m.centerX, centerY: m.centerY };
    img(`${CROSS_HUD}/${r.png}`).then((i) => {
      if (this.mmMap !== map) return;
      this.mmImg = i;
      this.mmDrawnBlips = null;
    }).catch(() => {});
  }

  /** Minimap zoom keys (STBL_IDX_GAMEKEY_MINIMAP_ENLARGE / _REDUCTION): +/-0.1, clamped 0.5..1.1 (0x709960). */
  zoomMinimap(dir: 1 | -1): void {
    this.mmZoom = Math.round(Math.max(MINIMAP.zoomMin, Math.min(MINIMAP.zoomMax, this.mmZoom + dir * MINIMAP.zoomStep)) * 10) / 10;
    this.mmDrawnBlips = null;
  }

  private drawMinimap(feet: [number, number, number] | null, yaw: number, blips: Blip[], myTeam: Team): void {
    const c = this.mmCanvas;
    if (!c) return;
    // window px (not scaled): backing store = the 153 x 153 viewport x dpr (1x on mobile)
    const dpr = isMobileDevice() ? 1 : Math.min(2, window.devicePixelRatio || 1), V = MINIMAP.view;
    if (c.width !== Math.round(V.w * dpr)) { c.width = Math.round(V.w * dpr); c.height = Math.round(V.h * dpr); }
    const g = c.getContext("2d")!, W = c.width, H = c.height, k = dpr;
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.clearRect(0, 0, W, H);
    if (!this.mmImg || !this.mmInfo || !feet) return;
    const T = minimapTransform(this.mmInfo), [u0, v0] = T.toImage(feet[0], feet[2]), z = this.mmZoom * k, ang = T.screenAngle(yaw);
    g.translate(W / 2, H / 2);
    g.rotate(ang);
    g.scale(z, z);
    g.globalAlpha = MINIMAP.mapAlpha;
    g.drawImage(this.mmImg, -u0, -v0);
    g.globalAlpha = 1;
    const tex = this.hudTex;
    for (const b of blips) {
      if (b.team !== myTeam || !tex) continue; // enemies are never drawn (0x70e785)
      const [u, v] = T.toImage(b.x, b.z), ic = b.alive ? MINIMAP.ally : MINIMAP.dead;
      g.save();
      g.translate(u - u0, v - v0);
      g.rotate(-ang); // icon upright on screen (the ally yaw is not in the blip data) [INFERIDO]
      g.scale(1 / this.mmZoom, 1 / this.mmZoom);
      g.drawImage(tex, ic.x, ic.y, ic.w, ic.h, -ic.dw / 2, -ic.dh / 2, ic.dw, ic.dh);
      g.restore();
    }
    g.setTransform(1, 0, 0, 1, 0, 0);
    if (tex) { const me = MINIMAP.self; g.drawImage(tex, me.x, me.y, me.w, me.h, W / 2 - (me.dw * k) / 2, H / 2 - (me.dh * k) / 2, me.dw * k, me.dh * k); }
  }

  /** Cash item: index into the exe table (0xb2fe2c), null = default green. */
  setCrosshairColor(index: number | null): void {
    this.crosshairColor = index === null ? CROSSHAIR.color : CROSSHAIR_COLORS[index] ?? CROSSHAIR.color;
  }

  setCrosshairType(type: CrosshairType): void {
    if (this.crosshairType === type) return;
    this.crosshairType = type;
    this.xhPaintedKey = "";
    this.fxPaintedKey = "";
  }

  /**
   * Visible elements covering the screen centre (±12% W/H) — HUD scene controls, other UI stages (respawn panel,
   * scope overlay) and leftovers of the old HUD (#hud / #crosshair). Used after a weapon switch to catch overlays.
   */
  centerOverlays(): string[] {
    const W = window.innerWidth, H = window.innerHeight;
    const cx0 = W * 0.38, cx1 = W * 0.62, cy0 = H * 0.38, cy1 = H * 0.62;
    const out: string[] = [];
    const cands = [
      ...this.box.querySelectorAll<HTMLElement>(".pbui-ctl"),
      ...document.querySelectorAll<HTMLElement>("#hud, #crosshair, [data-weapon-scope], .pbui-stage > .pbui-design > .pbui-scene"),
    ];
    for (const el of cands) {
      if (el.closest("[hidden]") || el.offsetParent === null && getComputedStyle(el).position !== "fixed") continue;
      const cs = getComputedStyle(el);
      if (cs.display === "none" || cs.visibility === "hidden" || Number(cs.opacity) === 0) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 2 || r.height < 2 || r.width >= W * 0.95 || r.right < cx0 || r.left > cx1 || r.bottom < cy0 || r.top > cy1) continue;
      if (el.classList.contains("pbui-ctl") && !el.querySelector(".pbui-piece:not([hidden]),.pbui-caption,.pbhud-icon")) continue;
      out.push(`${el.dataset.name ?? el.dataset.scene ?? el.id ?? el.tagName} @${Math.round(r.left)},${Math.round(r.top)} ${Math.round(r.width)}x${Math.round(r.height)}`);
    }
    return out;
  }

  dispose(): void {
    this.disposed = true;
    for (const id of this.killTimers) clearTimeout(id);
    this.killTimers.length = 0;
    window.removeEventListener("resize", this.onResize);
    window.removeEventListener("orientationchange", this.onResize);
    document.removeEventListener("fullscreenchange", this.onResize);
    window.visualViewport?.removeEventListener("resize", this.onResize);
    this.glacierFx.dispose();
    bindGlacierWindowApi(null);
    this.neonFx.dispose();
    bindNeonWindowApi(null);
    this.telemetry.dispose();
    this.root.remove();
    this.unsubAnnounceVolume?.();
  }
}
