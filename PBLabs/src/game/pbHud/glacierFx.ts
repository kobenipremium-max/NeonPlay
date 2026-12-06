import type { KillMarkId } from "./killmarks.ts";
import { getSettings, isMobileDevice, sfxGain } from "../../gameplay/settings.ts";

/** Only activate Glacier Kill Message banners & frosted feed when killing with a Glacier weapon. */
export const GLACIER_XMAS_KILL_THEME = false;

export type GlacierKillTone = "headshot" | "double" | "triple" | "ultra";

const EMBLEM_W = 660;
const EMBLEM_H = 150;
const emblemCache = new Map<string, HTMLCanvasElement>();

function drawCrystalFlake(g: CanvasRenderingContext2D, cx: number, cy: number, r: number, alpha = 1, tint = "#e9faff"): void {
  g.save();
  g.translate(cx, cy);
  g.globalAlpha *= alpha;
  g.strokeStyle = tint;
  g.fillStyle = "#ffffff";
  g.lineCap = "round";
  g.lineJoin = "round";
  g.shadowColor = "rgba(56, 189, 248, 0.92)";
  g.shadowBlur = Math.max(4, r * 0.45);
  for (let i = 0; i < 6; i++) {
    g.save();
    g.rotate((i * Math.PI) / 3);
    g.lineWidth = Math.max(1.2, r * 0.11);
    g.beginPath();
    g.moveTo(0, 0);
    g.lineTo(0, -r);
    g.stroke();
    // Outer herringbone crystal branches
    g.lineWidth = Math.max(1.0, r * 0.085);
    g.beginPath();
    g.moveTo(-r * 0.24, -r * 0.66);
    g.lineTo(0, -r * 0.48);
    g.lineTo(r * 0.24, -r * 0.66);
    g.moveTo(-r * 0.16, -r * 0.86);
    g.lineTo(0, -r * 0.72);
    g.lineTo(r * 0.16, -r * 0.86);
    g.stroke();
    // Tip diamond facet
    g.beginPath();
    g.moveTo(0, -r * 1.08);
    g.lineTo(r * 0.08, -r * 0.92);
    g.lineTo(0, -r * 0.82);
    g.lineTo(-r * 0.08, -r * 0.92);
    g.closePath();
    g.fill();
    g.restore();
  }
  // Inner hexagonal ice core
  g.beginPath();
  for (let i = 0; i < 6; i++) {
    const a = (i * Math.PI) / 3;
    const x = Math.cos(a) * r * 0.24;
    const y = Math.sin(a) * r * 0.24;
    if (i === 0) g.moveTo(x, y);
    else g.lineTo(x, y);
  }
  g.closePath();
  g.fillStyle = "rgba(186, 230, 253, 0.65)";
  g.fill();
  g.lineWidth = Math.max(1, r * 0.07);
  g.stroke();
  g.restore();
}

function drawFacetedSpire(g: CanvasRenderingContext2D, cx: number, cy: number, ang: number, len: number, halfW: number, bright: string, dark: string): void {
  g.save();
  g.translate(cx, cy);
  g.rotate(ang);
  // Left lit facet
  g.beginPath();
  g.moveTo(0, 0);
  g.lineTo(-halfW, -len * 0.34);
  g.lineTo(0, -len);
  g.closePath();
  g.fillStyle = bright;
  g.fill();
  // Right shaded facet
  g.beginPath();
  g.moveTo(0, 0);
  g.lineTo(halfW, -len * 0.34);
  g.lineTo(0, -len);
  g.closePath();
  g.fillStyle = dark;
  g.fill();
  // Specular ridge highlight
  g.strokeStyle = "rgba(255, 255, 255, 0.78)";
  g.lineWidth = 1.05;
  g.beginPath();
  g.moveTo(0, -len * 0.14);
  g.lineTo(0, -len);
  g.stroke();
  g.restore();
}

function drawGlint(g: CanvasRenderingContext2D, x: number, y: number, rx: number, ry: number, color = "#ffffff"): void {
  g.save();
  g.translate(x, y);
  g.fillStyle = color;
  g.beginPath();
  g.moveTo(0, -ry);
  g.quadraticCurveTo(0, 0, rx, 0);
  g.quadraticCurveTo(0, 0, 0, ry);
  g.quadraticCurveTo(0, 0, -rx, 0);
  g.quadraticCurveTo(0, 0, 0, -ry);
  g.closePath();
  g.fill();
  g.restore();
}

function getGlacierEmblemCanvas(theme: BannerTheme): HTMLCanvasElement | null {
  if (typeof document === "undefined") return null;
  const dpr = Math.min(2, typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1);
  const key = `${theme.label}|${theme.tier}|${dpr}`;
  const cached = emblemCache.get(key);
  if (cached) return cached;

  const cv = document.createElement("canvas");
  cv.width = Math.round(EMBLEM_W * dpr);
  cv.height = Math.round(EMBLEM_H * dpr);
  cv.className = "glx-emblem-cv";
  const g = cv.getContext("2d");
  if (!g) return null;

  g.scale(dpr, dpr);
  const cx = EMBLEM_W / 2;
  const cy = EMBLEM_H / 2;

  // 1. Subtle translucent crystalline ice starburst crest behind typography (zero opaque box/ribbon)
  g.save();
  g.globalAlpha = 0.42;
  const coreScale = 0.58 + theme.tier * 0.04;
  const majorSpikes: [number, number, number][] = [
    [0, 58 * coreScale, 11 * coreScale],
    [Math.PI, 58 * coreScale, 11 * coreScale],
    [Math.PI / 6, 40 * coreScale, 6.5 * coreScale],
    [-Math.PI / 6, 40 * coreScale, 6.5 * coreScale],
    [(5 * Math.PI) / 6, 40 * coreScale, 6.5 * coreScale],
    [(-5 * Math.PI) / 6, 40 * coreScale, 6.5 * coreScale],
    [Math.PI / 3, 48 * coreScale, 7 * coreScale],
    [-Math.PI / 3, 48 * coreScale, 7 * coreScale],
    [(2 * Math.PI) / 3, 48 * coreScale, 7 * coreScale],
    [(-2 * Math.PI) / 3, 48 * coreScale, 7 * coreScale],
  ];
  for (const [ang, len, hw] of majorSpikes) {
    drawFacetedSpire(g, cx, cy, ang, len, hw, "#e0f7ff", theme.tier >= 4 ? "#0284c7" : "#0ea5e9");
  }
  if (theme.tier >= 3) {
    for (const [ang, len, hw] of [[0.42, 52, 4.5], [-0.42, 52, 4.5], [Math.PI - 0.42, 52, 4.5], [Math.PI + 0.42, 52, 4.5]] as const) {
      drawFacetedSpire(g, cx, cy, ang, len, hw, "#ffffff", "#38bdf8");
    }
  }
  drawCrystalFlake(g, cx, cy, 34 * coreScale, 0.9, "#f0fbff");
  g.restore();

  // Thin translucent horizontal frost gleam line
  const flareW = 200 + theme.tier * 12;
  const flare = g.createLinearGradient(cx - flareW, cy, cx + flareW, cy);
  flare.addColorStop(0, "rgba(125, 211, 252, 0)");
  flare.addColorStop(0.32, "rgba(186, 230, 253, 0.24)");
  flare.addColorStop(0.5, "rgba(255, 255, 255, 0.34)");
  flare.addColorStop(0.68, "rgba(186, 230, 253, 0.24)");
  flare.addColorStop(1, "rgba(125, 211, 252, 0)");
  g.fillStyle = flare;
  g.fillRect(cx - flareW, cy - 1, flareW * 2, 2);

  // 2. Subtle symmetric flanking dendritic crystal snowflakes (scaling by kill tier 1..4)
  g.save();
  g.globalAlpha = 0.72;
  const pairs: [number, number, number, number][] = [
    [cx - 178, cy - 2, 23, 0.95],
    [cx + 178, cy - 2, 23, 0.95],
    [cx - 134, cy - 24, 12, 0.86],
    [cx + 134, cy + 24, 12, 0.86],
  ];
  if (theme.tier >= 2) {
    pairs.push([cx - 218, cy + 8, 17, 0.9], [cx + 218, cy + 8, 17, 0.9]);
  }
  if (theme.tier >= 3) {
    pairs.push([cx - 252, cy - 12, 13, 0.82], [cx + 252, cy - 12, 13, 0.82]);
  }
  if (theme.tier >= 4) {
    pairs.push([cx - 286, cy + 4, 10, 0.72], [cx + 286, cy + 4, 10, 0.72]);
  }
  for (const [fx, fy, fr, fa] of pairs) {
    drawCrystalFlake(g, fx, fy, fr * 0.8, fa);
  }

  // Sparkle glints & frost crystals
  for (const [gx, gy, gr] of [
    [cx - 160, cy - 22, 7], [cx + 160, cy - 22, 7],
    [cx - 202, cy + 22, 6], [cx + 202, cy + 22, 6],
    [cx, cy - 52, 7], [cx, cy + 52, 7],
  ] as const) {
    drawGlint(g, gx, gy, gr, gr * 1.35);
  }
  g.restore();

  // 5. Authentic Point Blank 3D Extruded Beveled Metallic Combat Typography
  g.save();
  g.translate(cx, cy + 2);
  g.transform(1, 0, -0.14, 1, 0, 0); // subtle authentic PB combat italic slant
  g.font = `900 35px "Arial Black", "Impact", "Segoe UI", sans-serif`;
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.lineJoin = "round";

  // 3D deep dark-armor extrusion stack
  for (let d = 4.5; d >= 1; d -= 0.9) {
    g.strokeStyle = theme.stroke;
    g.lineWidth = 6.5;
    g.strokeText(theme.label, d * 0.5, d);
    g.fillStyle = theme.stroke;
    g.fillText(theme.label, d * 0.5, d);
  }

  // Bright icy outer edge halo around armor stroke
  g.save();
  g.shadowColor = theme.textGlow;
  g.shadowBlur = 16;
  g.strokeStyle = "#f0fbff";
  g.lineWidth = 2.6;
  g.strokeText(theme.label, 0, 0);
  g.restore();

  // Inner dark armor bevel
  g.strokeStyle = theme.stroke;
  g.lineWidth = 4.2;
  g.strokeText(theme.label, 0, 0);

  // 5-stop metallic combat gradient fill
  const txtGrad = g.createLinearGradient(0, -18, 0, 18);
  txtGrad.addColorStop(0, "#ffffff");
  txtGrad.addColorStop(0.24, theme.textTop);
  txtGrad.addColorStop(0.52, theme.textMid);
  txtGrad.addColorStop(0.84, theme.textBot);
  txtGrad.addColorStop(1, theme.stroke);
  g.fillStyle = txtGrad;
  g.fillText(theme.label, 0, 0);

  // Crisp upper metallic specular gleam
  g.save();
  g.beginPath();
  g.rect(-EMBLEM_W / 2, -22, EMBLEM_W, 20);
  g.clip();
  const gleam = g.createLinearGradient(0, -18, 0, 2);
  gleam.addColorStop(0, "rgba(255, 255, 255, 0.72)");
  gleam.addColorStop(1, "rgba(255, 255, 255, 0)");
  g.fillStyle = gleam;
  g.fillText(theme.label, 0, 0);
  g.restore();
  g.restore();

  emblemCache.set(key, cv);
  return cv;
}

const SNOWFLAKE_SVG = `<svg viewBox="0 0 64 64" width="100%" height="100%" fill="none" aria-hidden="true">
  <g stroke="currentColor" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round">
    <line x1="32" y1="4" x2="32" y2="60"/>
    <line x1="7.8" y1="18" x2="56.2" y2="46"/>
    <line x1="56.2" y1="18" x2="7.8" y2="46"/>
    <polyline points="23.5,12.5 32,20.5 40.5,12.5"/>
    <polyline points="23.5,51.5 32,43.5 40.5,51.5"/>
    <polyline points="11,26.8 21.5,25.8 19.5,15.5"/>
    <polyline points="53,37.2 42.5,38.2 44.5,48.5"/>
    <polyline points="44.5,15.5 42.5,25.8 53,26.8"/>
    <polyline points="19.5,48.5 21.5,38.2 11,37.2"/>
  </g>
  <polygon points="32,23 39.8,27.5 39.8,36.5 32,41 24.2,36.5 24.2,27.5" fill="currentColor" fill-opacity="0.38" stroke="currentColor" stroke-width="2"/>
  <circle cx="32" cy="32" r="2.6" fill="#ffffff"/>
</svg>`;

interface BannerTheme {
  label: string;
  tier: 1 | 2 | 3 | 4;
  wingA: string;
  wingB: string;
  aura: string;
  glow: string;
  textTop: string;
  textMid: string;
  textBot: string;
  stroke: string;
  textGlow: string;
  flakes: number;
}

const BANNER_THEMES: Partial<Record<KillMarkId, BannerTheme>> = {
  headshot: {
    label: "HEADSHOT",
    tier: 1,
    wingA: "#07285e",
    wingB: "#2596ff",
    aura: "rgba(56, 189, 248, 0.72)",
    glow: "rgba(56, 189, 248, 0.95)",
    textTop: "#fffef2",
    textMid: "#ffd83b",
    textBot: "#d97706",
    stroke: "#1c1204",
    textGlow: "rgba(250, 204, 21, 0.65)",
    flakes: 10,
  },
  doubleKill: {
    label: "DOUBLE KILL",
    tier: 2,
    wingA: "#092c68",
    wingB: "#2da0ff",
    aura: "rgba(56, 189, 248, 0.78)",
    glow: "rgba(56, 189, 248, 0.95)",
    textTop: "#fff0d6",
    textMid: "#ff5729",
    textBot: "#a81000",
    stroke: "#260602",
    textGlow: "rgba(255, 75, 35, 0.72)",
    flakes: 12,
  },
  tripleKill: {
    label: "TRIPLE KILL",
    tier: 3,
    wingA: "#0a3275",
    wingB: "#38b6ff",
    aura: "rgba(56, 205, 255, 0.85)",
    glow: "rgba(56, 205, 255, 1)",
    textTop: "#ffe6c7",
    textMid: "#ff3b1f",
    textBot: "#8c0700",
    stroke: "#240402",
    textGlow: "rgba(255, 50, 25, 0.78)",
    flakes: 14,
  },
  chainKiller: {
    label: "ULTRA KILL",
    tier: 4,
    wingA: "#16246e",
    wingB: "#38bdf8",
    aura: "rgba(139, 92, 246, 0.78)",
    glow: "rgba(99, 179, 255, 1)",
    textTop: "#ffe0ea",
    textMid: "#ff2442",
    textBot: "#7d0016",
    stroke: "#220210",
    textGlow: "rgba(255, 36, 66, 0.85)",
    flakes: 18,
  },
  chainHeadshot: {
    label: "CHAIN HEADSHOT",
    tier: 3,
    wingA: "#0c356a",
    wingB: "#38bdf8",
    aura: "rgba(250, 204, 21, 0.55)",
    glow: "rgba(56, 205, 255, 0.98)",
    textTop: "#fffef5",
    textMid: "#ffe047",
    textBot: "#d97706",
    stroke: "#1c1204",
    textGlow: "rgba(250, 204, 21, 0.78)",
    flakes: 16,
  },
  piercing: {
    label: "PIERCING KILL",
    tier: 2,
    wingA: "#0b2e64",
    wingB: "#06b6d4",
    aura: "rgba(34, 211, 238, 0.75)",
    glow: "rgba(34, 211, 238, 0.92)",
    textTop: "#ffffff",
    textMid: "#fde047",
    textBot: "#ca8a04",
    stroke: "#1c1204",
    textGlow: "rgba(56, 189, 248, 0.72)",
    flakes: 12,
  },
  massKill: {
    label: "MASS KILL",
    tier: 3,
    wingA: "#112866",
    wingB: "#38bdf8",
    aura: "rgba(249, 115, 22, 0.55)",
    glow: "rgba(56, 189, 248, 0.95)",
    textTop: "#ffe8cc",
    textMid: "#ff4824",
    textBot: "#9a0800",
    stroke: "#240402",
    textGlow: "rgba(255, 72, 36, 0.76)",
    flakes: 16,
  },
  chainSlugger: {
    label: "CHAIN SLUGGER",
    tier: 2,
    wingA: "#092c68",
    wingB: "#2da0ff",
    aura: "rgba(56, 189, 248, 0.78)",
    glow: "rgba(56, 189, 248, 0.95)",
    textTop: "#fff0d6",
    textMid: "#ff5729",
    textBot: "#a81000",
    stroke: "#260602",
    textGlow: "rgba(255, 75, 35, 0.72)",
    flakes: 14,
  },
  chainStopper: {
    label: "CHAIN STOPPER",
    tier: 2,
    wingA: "#07285e",
    wingB: "#2596ff",
    aura: "rgba(56, 189, 248, 0.75)",
    glow: "rgba(56, 189, 248, 0.95)",
    textTop: "#fffef2",
    textMid: "#ffd83b",
    textBot: "#d97706",
    stroke: "#1c1204",
    textGlow: "rgba(250, 204, 21, 0.65)",
    flakes: 12,
  },
};

const CREST_BACKPLATE_SVG = `<svg class="glx-crest-svg" viewBox="0 0 560 150" width="100%" height="100%" fill="none" aria-hidden="true">
  <defs>
    <linearGradient id="glx-wing-grad" x1="0%" y1="50%" x2="100%" y2="50%">
      <stop offset="0%" stop-color="#07285e" stop-opacity="0"/>
      <stop offset="18%" stop-color="#1570ef" stop-opacity="0.72"/>
      <stop offset="50%" stop-color="#7dd3fc" stop-opacity="0.96"/>
      <stop offset="82%" stop-color="#1570ef" stop-opacity="0.72"/>
      <stop offset="100%" stop-color="#07285e" stop-opacity="0"/>
    </linearGradient>
    <linearGradient id="glx-core-vert" x1="50%" y1="0%" x2="50%" y2="100%">
      <stop offset="0%" stop-color="#f0fbff"/>
      <stop offset="50%" stop-color="#5ce1ff"/>
      <stop offset="100%" stop-color="#0ea5e9"/>
    </linearGradient>
  </defs>
  <!-- Horizontal crystalline wings behind title -->
  <polygon points="18,75 110,56 280,48 450,56 542,75 450,94 280,102 110,94" fill="url(#glx-wing-grad)"/>
  <polygon points="55,75 145,62 280,57 415,62 505,75 415,88 280,93 145,88" fill="#061d47" fill-opacity="0.74" stroke="#7dd3fc" stroke-opacity="0.6" stroke-width="1"/>
  <polygon points="88,75 170,66 280,63 390,66 472,75 390,84 280,87 170,84" fill="#38bdf8" fill-opacity="0.22"/>
  <!-- Giant central 6-pointed ice crystal starburst -->
  <polygon points="280,5 289,44 312,24 295,55 344,44 303,75 344,106 295,95 312,126 289,106 280,145 271,106 248,126 265,95 216,106 257,75 216,44 265,55 248,24 271,44" fill="url(#glx-core-vert)" fill-opacity="0.88" stroke="#f0fbff" stroke-width="1.4" stroke-linejoin="round"/>
  <polygon points="280,22 285,54 299,39 290,63 320,57 293,75 320,93 290,87 299,111 285,96 280,128 275,96 261,111 270,87 240,93 267,75 240,57 270,63 261,39 275,54" fill="#e9faff" fill-opacity="0.58"/>
  <!-- Ultra outer rays (shown via .glx-tier-4) -->
  <g class="glx-ultra-rays" stroke="#c4b5fd" stroke-width="2" stroke-linecap="round" opacity="0">
    <line x1="176" y1="22" x2="218" y2="54"/>
    <line x1="384" y1="22" x2="342" y2="54"/>
    <line x1="176" y1="128" x2="218" y2="96"/>
    <line x1="384" y1="128" x2="342" y2="96"/>
  </g>
  <!-- Sparkle diamond glints -->
  <polygon points="154,48 157,54 163,57 157,60 154,66 151,60 145,57 151,54" fill="#e9faff"/>
  <polygon points="406,48 409,54 415,57 409,60 406,66 403,60 397,57 403,54" fill="#e9faff"/>
  <polygon points="122,88 124,93 129,95 124,97 122,102 120,97 115,95 120,93" fill="#bae6fd"/>
  <polygon points="438,88 440,93 445,95 440,97 438,102 436,97 431,95 436,93" fill="#bae6fd"/>
</svg>`;

export function glacierKillTag(
  headshot: boolean,
  streakKills?: number,
): { label: string; tone: GlacierKillTone } | null {
  if (streakKills !== undefined) {
    if (streakKills >= 4) return { label: "Ultra Kill!", tone: "ultra" };
    if (streakKills === 3) return { label: "Triple Kill!", tone: "triple" };
    if (streakKills === 2) return { label: "Double Kill!", tone: "double" };
  }
  if (headshot) return { label: "HeadShot!", tone: "headshot" };
  return null;
}

const CSS = `
.glx-layer{position:absolute;inset:0;pointer-events:none;overflow:hidden;z-index:26}
.glx-rim{position:absolute;inset:0;opacity:0;background:radial-gradient(ellipse at center,transparent 56%,rgba(56,189,248,0.28) 88%,rgba(186,230,253,0.48) 100%)}
.glx-rim.play{animation:glx-rim-pulse .72s ease-out both}
@keyframes glx-rim-pulse{0%{opacity:0}25%{opacity:1}100%{opacity:0}}
.glx-swirl{position:absolute;left:58%;top:62%;width:420px;height:240px;transform:translate(-50%,-50%);opacity:0;filter:drop-shadow(0 0 18px rgba(56,189,248,.95))}
.glx-swirl.play{animation:glx-swirl-in .86s cubic-bezier(.16,.84,.32,1) both}
.glx-swirl-ring{position:absolute;inset:0;display:flex;align-items:center;justify-content:center}
.glx-swirl.play .glx-swirl-ring{animation:glx-spin .86s ease-out both}
.glx-sweep{position:absolute;left:58%;top:58%;width:min(58vw,560px);height:7px;border-radius:999px;opacity:0;transform:translate(-50%,-50%) rotate(-18deg) scaleX(.06);background:linear-gradient(90deg,transparent,#ffffff,#78d8ff,#ffffff,transparent);box-shadow:0 0 16px #78d8ff,0 0 38px #0ea5e9}
.glx-sweep.play{animation:glx-sweep-in .62s ease-out both}
@keyframes glx-swirl-in{0%{opacity:0;transform:translate(-50%,-50%) scale(.58)}28%{opacity:1;transform:translate(-50%,-50%) scale(1)}100%{opacity:0;transform:translate(-50%,-50%) scale(1.18)}}
@keyframes glx-spin{0%{transform:rotate(-58deg) scale(.82)}100%{transform:rotate(68deg) scale(1.12)}}
@keyframes glx-sweep-in{0%{opacity:0;transform:translate(-50%,-50%) rotate(-18deg) scaleX(.06)}30%{opacity:1;transform:translate(-50%,-50%) rotate(-18deg) scaleX(1)}100%{opacity:0;transform:translate(-50%,-50%) rotate(-18deg) scaleX(1.24)}}
.glx-flake{position:absolute;color:#e9faff;will-change:transform,opacity;animation:glx-flake-drift .82s cubic-bezier(.18,.78,.32,1) forwards}
@keyframes glx-flake-drift{0%{opacity:0;transform:translate3d(0,0,0) scale(.55) rotate(0deg)}18%{opacity:.95}100%{opacity:0;transform:translate3d(var(--tx,0px),var(--ty,44px),0) scale(.95) rotate(95deg)}}
.glx-banner{position:absolute;left:50%;top:6%;transform:translate(-50%,0);width:min(72vw,440px);aspect-ratio:660/150;height:auto;display:none;align-items:center;justify-content:center;pointer-events:none}
@media (max-width:960px),(max-height:500px){.glx-banner{top:5%;width:min(58vw,320px)}}
.glx-banner.on{display:flex;animation:glx-banner-in 1.45s cubic-bezier(.16,.84,.32,1) both}
@keyframes glx-banner-in{0%{opacity:0;transform:translate(-50%,-14px) scale(1.52)}9%{opacity:1;transform:translate(-50%,0) scale(.97)}15%{opacity:1;transform:translate(-50%,0) scale(1.01)}22%{opacity:1;transform:translate(-50%,0) scale(1)}80%{opacity:1;transform:translate(-50%,0) scale(1)}100%{opacity:0;transform:translate(-50%,-10px) scale(1.04)}}
.glx-emblem-cv{width:100%;height:100%;display:block;filter:drop-shadow(0 2px 6px rgba(0,0,0,.65)) drop-shadow(0 0 10px var(--glx-glow,rgba(56,189,248,.45)))}
.pbhud-feed-glacier{border-radius:4px;background:linear-gradient(90deg,rgba(4,20,48,0) 0%,rgba(8,52,118,.82) 18%,rgba(16,96,178,.88) 72%,rgba(24,126,216,.94) 100%);box-shadow:inset 0 1px 0 rgba(148,232,255,.38),inset 0 -1px 0 rgba(56,189,248,.28),0 0 12px rgba(14,165,233,.28)}
.pbhud-feed-glacier .glx-kf-flake{position:absolute;color:#dff8ff;filter:drop-shadow(0 0 6px #38bdf8)}
.pbhud-feed-glacier .glx-kf-flake-end{position:absolute;color:#f0fbff;filter:drop-shadow(0 0 8px #7dd3fc) drop-shadow(0 0 4px #ffffff)}
.pbhud-feed-glacier .glx-kf-tag{position:absolute;font-family:"Arial Black",Impact,system-ui,sans-serif;font-style:italic;font-weight:900;font-size:12px;letter-spacing:.3px;white-space:nowrap;line-height:1;background:none;border:0;padding:0}
.pbhud-feed-glacier .glx-kf-tag[data-tone="headshot"]{color:#ffd836;text-shadow:0 1px 3px rgba(0,0,0,.96),0 0 8px rgba(250,204,21,.75)}
.pbhud-feed-glacier .glx-kf-tag[data-tone="double"]{color:#ff542e;text-shadow:0 1px 3px rgba(0,0,0,.96),0 0 8px rgba(255,84,46,.75)}
.pbhud-feed-glacier .glx-kf-tag[data-tone="triple"]{color:#ff7b24;text-shadow:0 1px 3px rgba(0,0,0,.96),0 0 8px rgba(255,123,36,.78)}
.pbhud-feed-glacier .glx-kf-tag[data-tone="ultra"]{color:#ff2942;text-shadow:0 1px 3px rgba(0,0,0,.96),0 0 10px rgba(255,41,66,.88)}
`;

const SWIRL_SVG = `<svg viewBox="0 0 420 240" width="420" height="240" fill="none" aria-hidden="true">
  <defs>
    <linearGradient id="glx-arc1" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#0ea5e9" stop-opacity="0"/>
      <stop offset="32%" stop-color="#38bdf8" stop-opacity="0.95"/>
      <stop offset="68%" stop-color="#ffffff" stop-opacity="1"/>
      <stop offset="100%" stop-color="#0ea5e9" stop-opacity="0"/>
    </linearGradient>
    <linearGradient id="glx-arc2" x1="100%" y1="0%" x2="0%" y2="100%">
      <stop offset="0%" stop-color="#38bdf8" stop-opacity="0"/>
      <stop offset="45%" stop-color="#7dd3fc" stop-opacity="0.92"/>
      <stop offset="75%" stop-color="#ffffff" stop-opacity="0.98"/>
      <stop offset="100%" stop-color="#0284c7" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <ellipse cx="210" cy="122" rx="176" ry="74" stroke="url(#glx-arc1)" stroke-width="6.5" stroke-dasharray="230 75" transform="rotate(-12 210 122)"/>
  <ellipse cx="210" cy="122" rx="146" ry="58" stroke="url(#glx-arc2)" stroke-width="4.5" stroke-dasharray="190 80" transform="rotate(14 210 122)"/>
  <ellipse cx="210" cy="122" rx="108" ry="38" stroke="#e9faff" stroke-width="2.4" stroke-opacity="0.78" stroke-dasharray="95 55" transform="rotate(-22 210 122)"/>
  <!-- Orbiting glowing crystal snowflakes + ice sparkles -->
  <g transform="translate(54 114) scale(0.55)" stroke="#ffffff" stroke-width="3.4" stroke-linecap="round">
    <line x1="32" y1="6" x2="32" y2="58"/><line x1="9" y1="19" x2="55" y2="45"/><line x1="55" y1="19" x2="9" y2="45"/>
    <polyline points="24,14 32,21 40,14"/><polyline points="24,50 32,43 40,50"/>
  </g>
  <g transform="translate(332 76) scale(0.46)" stroke="#e0f7ff" stroke-width="3.6" stroke-linecap="round">
    <line x1="32" y1="6" x2="32" y2="58"/><line x1="9" y1="19" x2="55" y2="45"/><line x1="55" y1="19" x2="9" y2="45"/>
    <polyline points="24,14 32,21 40,14"/><polyline points="24,50 32,43 40,50"/>
  </g>
  <circle cx="96" cy="70" r="3" fill="#ffffff"/>
  <circle cx="348" cy="166" r="2.6" fill="#bae6fd"/>
  <circle cx="148" cy="186" r="2.2" fill="#7dd3fc"/>
  <circle cx="294" cy="52" r="2.5" fill="#ffffff"/>
</svg>`;

let styleInjected = false;

export class GlacierFx {
  private layer: HTMLDivElement;
  private rim: HTMLDivElement;
  private swirl: HTMLDivElement;
  private sweep: HTMLDivElement;
  private banner: HTMLDivElement;
  private bannerQueue: BannerTheme[] = [];
  private bannerTimer: ReturnType<typeof setTimeout> | null = null;
  private bannerActive = false;
  private switchFlakes: { el: HTMLElement; tid: ReturnType<typeof setTimeout> }[] = [];
  private flakePool: HTMLElement[] = [];
  private lastSwitchAt = 0;
  private lastSwitchWeapon = "";
  private audioCtx: AudioContext | null = null;

  constructor(host: HTMLElement) {
    if (!styleInjected && typeof document !== "undefined") {
      styleInjected = true;
      const st = document.createElement("style");
      st.id = "glacier-fx-styles";
      st.textContent = CSS;
      document.head.appendChild(st);
    }
    this.layer = document.createElement("div");
    this.layer.className = "glx-layer";

    this.rim = document.createElement("div");
    this.rim.className = "glx-rim";

    this.swirl = document.createElement("div");
    this.swirl.className = "glx-swirl";
    const ring = document.createElement("div");
    ring.className = "glx-swirl-ring";
    ring.innerHTML = SWIRL_SVG;
    this.swirl.appendChild(ring);

    this.sweep = document.createElement("div");
    this.sweep.className = "glx-sweep";

    this.banner = document.createElement("div");
    this.banner.className = "glx-banner";

    this.layer.append(this.rim, this.swirl, this.sweep, this.banner);
    host.appendChild(this.layer);
  }

  private replay(el: HTMLElement, cls = "play"): void {
    el.classList.remove(cls);
    void el.offsetWidth;
    el.classList.add(cls);
  }

  private allocFlake(): HTMLElement {
    const pooled = this.flakePool.pop();
    if (pooled) return pooled;
    const f = document.createElement("span");
    f.className = "glx-flake";
    f.innerHTML = SNOWFLAKE_SVG;
    return f;
  }

  private spawnFlakes(count: number, cxPct: number, cyPct: number, spreadX: number, spreadY: number, switchOnly = false): void {
    for (let i = 0; i < count; i++) {
      const f = this.allocFlake();
      const sz = switchOnly ? 8 + Math.random() * 6 : 12 + Math.random() * 14;
      const ox = (Math.random() - 0.5) * spreadX;
      const oy = (Math.random() - 0.5) * spreadY;
      const tx = (Math.random() - 0.5) * (switchOnly ? 68 : 120);
      const ty = (switchOnly ? 18 : 28) + Math.random() * (switchOnly ? 44 : 70);
      f.style.cssText = `left:calc(${cxPct}% + ${ox.toFixed(1)}px);top:calc(${cyPct}% + ${oy.toFixed(1)}px);width:${sz.toFixed(0)}px;height:${sz.toFixed(0)}px;--tx:${tx.toFixed(0)}px;--ty:${ty.toFixed(0)}px`;
      this.layer.appendChild(f);
      const tid = setTimeout(() => {
        f.remove();
        if (this.flakePool.length < 24) this.flakePool.push(f);
        if (switchOnly) this.switchFlakes = this.switchFlakes.filter((x) => x.tid !== tid);
      }, 860);
      if (switchOnly) this.switchFlakes.push({ el: f, tid });
    }
  }

  private playChime(): void {
    try {
      const gainLevel = Math.min(0.18, 0.12 * sfxGain(getSettings()));
      if (gainLevel <= 0.002) return;
      const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!Ctx) return;
      this.audioCtx ??= new Ctx();
      if (this.audioCtx.state === "suspended") void this.audioCtx.resume().catch(() => {});
      const now = this.audioCtx.currentTime;
      for (const [freq, delay] of [[1318.5, 0], [1760, 0.045], [2093, 0.09]] as const) {
        const osc = this.audioCtx.createOscillator();
        const gain = this.audioCtx.createGain();
        osc.type = "triangle";
        osc.frequency.setValueAtTime(freq, now + delay);
        gain.gain.setValueAtTime(0.0001, now + delay);
        gain.gain.exponentialRampToValueAtTime(gainLevel, now + delay + 0.015);
        gain.gain.exponentialRampToValueAtTime(0.0001, now + delay + 0.28);
        osc.connect(gain);
        gain.connect(this.audioCtx.destination);
        osc.start(now + delay);
        osc.stop(now + delay + 0.3);
      }
    } catch {
      /* ignore WebAudio autoplay restrictions */
    }
  }

  stopSwitch(): void {
    this.rim.classList.remove("play");
    this.swirl.classList.remove("play");
    this.sweep.classList.remove("play");
    for (const item of this.switchFlakes) {
      clearTimeout(item.tid);
      item.el.remove();
      if (this.flakePool.length < 24) this.flakePool.push(item.el);
    }
    this.switchFlakes.length = 0;
  }

  playSwitch(weaponName = "", mode?: "single" | "dual"): void {
    const now = performance.now();
    if (now - this.lastSwitchAt < 180 && weaponName === this.lastSwitchWeapon) return;
    this.lastSwitchAt = now;
    this.lastSwitchWeapon = weaponName;
    this.stopSwitch();
    this.replay(this.rim);
    this.replay(this.swirl);
    this.replay(this.sweep);
    const mobile = isMobileDevice();
    this.spawnFlakes(mobile ? (mode === "dual" ? 6 : 5) : (mode === "dual" ? 10 : 8), 58, 62, 190, 88, true);
    this.playChime();
  }

  showKillBanner(markId: KillMarkId): boolean {
    const theme = BANNER_THEMES[markId];
    if (!theme) return false;
    if (this.bannerQueue.length >= 5) this.bannerQueue.shift();
    this.bannerQueue.push(theme);
    if (!this.bannerActive) this.pumpBanner();
    return true;
  }

  private pumpBanner(): void {
    const next = this.bannerQueue.shift();
    if (!next) {
      this.bannerActive = false;
      this.banner.classList.remove("on");
      return;
    }
    this.bannerActive = true;
    this.banner.style.setProperty("--glx-glow", next.glow);
    this.banner.replaceChildren();
    const cv = getGlacierEmblemCanvas(next);
    if (cv) this.banner.appendChild(cv);
    this.replay(this.banner, "on");
    this.spawnFlakes(next.flakes, 50, 17, 360, 66);
    if (this.bannerTimer) clearTimeout(this.bannerTimer);
    this.bannerTimer = setTimeout(() => this.pumpBanner(), 1440);
  }

  dispose(): void {
    this.stopSwitch();
    this.flakePool.length = 0;
    if (this.bannerTimer) clearTimeout(this.bannerTimer);
    this.bannerQueue.length = 0;
    this.layer.remove();
    if (this.audioCtx) {
      void this.audioCtx.close().catch(() => {});
      this.audioCtx = null;
    }
  }
}

let activeFx: GlacierFx | null = null;
let t77Mode: "single" | "dual" = "single";

export function bindGlacierWindowApi(fx: GlacierFx | null): void {
  activeFx = fx;
  if (typeof window === "undefined") return;
  const w = window as unknown as Record<string, unknown>;
  if (w.__glacierWired) return;
  w.__glacierWired = true;
  window.addEventListener("pb:weapon-switch", (ev) => {
    const d = (ev as CustomEvent<{ weaponName?: string; mode?: "single" | "dual" }>).detail;
    activeFx?.playSwitch(d?.weaponName, d?.mode);
  });
  window.addEventListener("pb:kill", (ev) => {
    const d = (ev as CustomEvent<{ type?: string }>).detail;
    const key = String(d?.type || "headshot").toLowerCase().replace(/[\s_-]+/g, "");
    const map: Record<string, KillMarkId> = {
      headshot: "headshot",
      double: "doubleKill",
      doublekill: "doubleKill",
      triple: "tripleKill",
      triplekill: "tripleKill",
      ultra: "chainKiller",
      ultrakill: "chainKiller",
      chainkiller: "chainKiller",
      piercing: "piercing",
      mass: "massKill",
    };
    activeFx?.showKillBanner(map[key] ?? "headshot");
  });
  w.GlacierSeries = {
    weaponSwitch(weaponName = "") {
      window.dispatchEvent(new CustomEvent("pb:weapon-switch", { detail: { weaponName } }));
    },
    kill(type = "headshot", player = "Player") {
      window.dispatchEvent(new CustomEvent("pb:kill", { detail: { type, player } }));
    },
    setT77Mode(mode: "single" | "dual") {
      t77Mode = mode === "dual" ? "dual" : "single";
      window.dispatchEvent(new CustomEvent("glacier:t77-mode-changed", { detail: { weapon: "T77", mode: t77Mode } }));
      return t77Mode;
    },
    toggleT77Mode() {
      window.dispatchEvent(new CustomEvent("pb:t77-toggle"));
      t77Mode = t77Mode === "single" ? "dual" : "single";
      window.dispatchEvent(new CustomEvent("glacier:t77-mode-changed", { detail: { weapon: "T77", mode: t77Mode } }));
      return t77Mode;
    },
    getT77Mode() {
      return t77Mode;
    },
  };
}

export function setGlacierT77ModeState(mode: "single" | "dual"): void {
  t77Mode = mode;
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent("glacier:t77-mode-changed", { detail: { weapon: "T77", mode } }));
  }
}
