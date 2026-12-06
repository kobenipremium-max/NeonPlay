import type { KillMarkId } from "./killmarks.ts";
import type { GlacierKillTone } from "./glacierFx.ts";
import { getSettings, isMobileDevice, sfxGain } from "../../gameplay/settings.ts";

export type NeonKillTone = GlacierKillTone;

const EMBLEM_W = 660;
const EMBLEM_H = 150;
const emblemCache = new Map<string, HTMLCanvasElement>();

interface NeonBannerTheme {
  label: string;
  tier: 1 | 2 | 3 | 4;
  accentA: string;
  accentB: string;
  glow: string;
  textTop: string;
  textMid: string;
  textBot: string;
  stroke: string;
  textGlow: string;
  sparks: number;
}

const NEON_THEMES: Partial<Record<KillMarkId, NeonBannerTheme>> = {
  headshot: {
    label: "HEADSHOT",
    tier: 1,
    accentA: "#00f5ff",
    accentB: "#ff2bd6",
    glow: "rgba(0, 245, 255, 0.92)",
    textTop: "#ffffff",
    textMid: "#67e8f9",
    textBot: "#0891b2",
    stroke: "#090d1a",
    textGlow: "rgba(0, 245, 255, 0.85)",
    sparks: 10,
  },
  doubleKill: {
    label: "DOUBLE KILL",
    tier: 2,
    accentA: "#00f5ff",
    accentB: "#38bdf8",
    glow: "rgba(34, 211, 238, 0.95)",
    textTop: "#f0fdff",
    textMid: "#22d3ee",
    textBot: "#2563eb",
    stroke: "#090c1c",
    textGlow: "rgba(0, 245, 255, 0.85)",
    sparks: 12,
  },
  tripleKill: {
    label: "TRIPLE KILL",
    tier: 3,
    accentA: "#ff2bd6",
    accentB: "#00f5ff",
    glow: "rgba(255, 43, 214, 0.96)",
    textTop: "#fff0fc",
    textMid: "#ff5ce1",
    textBot: "#a21caf",
    stroke: "#1c0519",
    textGlow: "rgba(255, 43, 214, 0.88)",
    sparks: 14,
  },
  chainKiller: {
    label: "ULTRA KILL",
    tier: 4,
    accentA: "#00f5ff",
    accentB: "#ff2bd6",
    glow: "rgba(255, 43, 214, 1)",
    textTop: "#ffffff",
    textMid: "#ff44cc",
    textBot: "#7c3aed",
    stroke: "#17041c",
    textGlow: "rgba(255, 43, 214, 0.95)",
    sparks: 18,
  },
  chainHeadshot: {
    label: "CHAIN HEADSHOT",
    tier: 3,
    accentA: "#facc15",
    accentB: "#ff2bd6",
    glow: "rgba(255, 43, 214, 0.92)",
    textTop: "#fffef2",
    textMid: "#fde047",
    textBot: "#db2777",
    stroke: "#180814",
    textGlow: "rgba(250, 204, 21, 0.82)",
    sparks: 16,
  },
  piercing: {
    label: "PIERCING KILL",
    tier: 2,
    accentA: "#00f5ff",
    accentB: "#a855f7",
    glow: "rgba(0, 245, 255, 0.92)",
    textTop: "#ffffff",
    textMid: "#38bdf8",
    textBot: "#7e22ce",
    stroke: "#0b081c",
    textGlow: "rgba(56, 189, 248, 0.84)",
    sparks: 12,
  },
  massKill: {
    label: "MASS KILL",
    tier: 3,
    accentA: "#ff2bd6",
    accentB: "#f97316",
    glow: "rgba(255, 43, 214, 0.92)",
    textTop: "#fff5fb",
    textMid: "#f43f5e",
    textBot: "#9333ea",
    stroke: "#1d0414",
    textGlow: "rgba(244, 63, 94, 0.85)",
    sparks: 16,
  },
  chainSlugger: {
    label: "CHAIN SLUGGER",
    tier: 2,
    accentA: "#ff2bd6",
    accentB: "#00f5ff",
    glow: "rgba(255, 43, 214, 0.92)",
    textTop: "#fdf4ff",
    textMid: "#e879f9",
    textBot: "#06b6d4",
    stroke: "#13071d",
    textGlow: "rgba(232, 121, 249, 0.85)",
    sparks: 14,
  },
  chainStopper: {
    label: "CHAIN STOPPER",
    tier: 2,
    accentA: "#00f5ff",
    accentB: "#ff2bd6",
    glow: "rgba(0, 245, 255, 0.92)",
    textTop: "#ffffff",
    textMid: "#67e8f9",
    textBot: "#db2777",
    stroke: "#090c1c",
    textGlow: "rgba(0, 245, 255, 0.82)",
    sparks: 12,
  },
};

function drawCyberWing(
  g: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  dir: -1 | 1,
  scale: number,
  colorA: string,
  colorB: string,
): void {
  g.save();
  g.translate(cx, cy);
  g.scale(dir * scale, scale);

  // Outer angular cyber wing frame
  const grad = g.createLinearGradient(25, 0, 235, 0);
  grad.addColorStop(0, colorA);
  grad.addColorStop(0.55, colorB);
  grad.addColorStop(1, "rgba(255, 43, 214, 0)");

  g.fillStyle = "rgba(8, 12, 26, 0.72)";
  g.strokeStyle = grad;
  g.lineWidth = 2.0;

  g.beginPath();
  g.moveTo(48, -14);
  g.lineTo(175, -28);
  g.lineTo(222, -16);
  g.lineTo(196, -4);
  g.lineTo(238, 4);
  g.lineTo(182, 18);
  g.lineTo(54, 15);
  g.closePath();
  g.fill();
  g.stroke();

  // Circuit trace inlays inside wing
  g.strokeStyle = colorA;
  g.lineWidth = 1.4;
  g.beginPath();
  g.moveTo(76, -8);
  g.lineTo(138, -14);
  g.lineTo(154, -6);
  g.lineTo(184, -6);
  g.moveTo(78, 8);
  g.lineTo(130, 8);
  g.lineTo(146, 2);
  g.stroke();

  g.fillStyle = "#ffffff";
  g.beginPath();
  g.arc(154, -6, 2.2, 0, Math.PI * 2);
  g.arc(146, 2, 2.0, 0, Math.PI * 2);
  g.fill();
  g.restore();
}

function drawCyberEagleCrest(g: CanvasRenderingContext2D, cx: number, cy: number, scale: number, tier: number): void {
  g.save();
  g.translate(cx, cy);
  g.scale(scale, scale);

  // Hexagonal obsidian core plate with cyan->magenta neon edge
  const ringGrad = g.createLinearGradient(-44, -44, 44, 44);
  ringGrad.addColorStop(0, "#00f5ff");
  ringGrad.addColorStop(1, "#ff2bd6");

  g.fillStyle = "rgba(10, 14, 28, 0.85)";
  g.strokeStyle = ringGrad;
  g.lineWidth = 2.6;
  g.beginPath();
  for (let i = 0; i < 6; i++) {
    const a = (i * Math.PI) / 3 - Math.PI / 2;
    const r = 46;
    const x = Math.cos(a) * r;
    const y = Math.sin(a) * r;
    if (i === 0) g.moveTo(x, y);
    else g.lineTo(x, y);
  }
  g.closePath();
  g.fill();
  g.stroke();

  // Glowing neon cyber-eagle / phoenix silhouette matching P90 Neon emblem
  g.shadowColor = tier >= 3 ? "#ff2bd6" : "#00f5ff";
  g.shadowBlur = 14;
  const eagleGrad = g.createLinearGradient(0, -32, 0, 32);
  eagleGrad.addColorStop(0, "#67e8f9");
  eagleGrad.addColorStop(0.48, "#ffffff");
  eagleGrad.addColorStop(1, "#ff2bd6");
  g.fillStyle = eagleGrad;
  g.beginPath();
  g.moveTo(0, -34);
  g.lineTo(9, -18);
  g.lineTo(32, -26);
  g.lineTo(22, -4);
  g.lineTo(30, 8);
  g.lineTo(10, 10);
  g.lineTo(6, 34);
  g.lineTo(0, 22);
  g.lineTo(-6, 34);
  g.lineTo(-10, 10);
  g.lineTo(-30, 8);
  g.lineTo(-22, -4);
  g.lineTo(-32, -26);
  g.lineTo(-9, -18);
  g.closePath();
  g.fill();
  g.restore();
}

function getNeonEmblemCanvas(theme: NeonBannerTheme): HTMLCanvasElement | null {
  if (typeof document === "undefined") return null;
  const dpr = Math.min(2, typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1);
  const key = `${theme.label}|${theme.tier}|${dpr}`;
  const cached = emblemCache.get(key);
  if (cached) return cached;

  const cv = document.createElement("canvas");
  cv.width = Math.round(EMBLEM_W * dpr);
  cv.height = Math.round(EMBLEM_H * dpr);
  cv.className = "neon-emblem-cv";
  const g = cv.getContext("2d");
  if (!g) return null;

  g.scale(dpr, dpr);
  const cx = EMBLEM_W / 2;
  const cy = EMBLEM_H / 2;

  // 1. Flanking cyber wings + central cyber-eagle hexagon crest
  g.save();
  g.globalAlpha = 0.88;
  const wingScale = 0.82 + theme.tier * 0.07;
  drawCyberWing(g, cx, cy, -1, wingScale, theme.accentA, theme.accentB);
  drawCyberWing(g, cx, cy, 1, wingScale, theme.accentA, theme.accentB);
  drawCyberEagleCrest(g, cx, cy, 0.86 + theme.tier * 0.05, theme.tier);
  g.restore();

  // 2. Horizontal dual-tone plasma beam behind text
  const beamW = 240 + theme.tier * 18;
  const beam = g.createLinearGradient(cx - beamW, cy, cx + beamW, cy);
  beam.addColorStop(0, "rgba(0, 245, 255, 0)");
  beam.addColorStop(0.25, "rgba(0, 245, 255, 0.52)");
  beam.addColorStop(0.5, "rgba(255, 255, 255, 0.72)");
  beam.addColorStop(0.75, "rgba(255, 43, 214, 0.52)");
  beam.addColorStop(1, "rgba(255, 43, 214, 0)");
  g.fillStyle = beam;
  g.fillRect(cx - beamW, cy - 1.5, beamW * 2, 3);

  // 3. 3D Extruded Beveled Cyber Combat Typography
  g.save();
  g.translate(cx, cy + 2);
  g.transform(1, 0, -0.14, 1, 0, 0);
  g.font = `900 35px "Arial Black", "Impact", "Segoe UI", sans-serif`;
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.lineJoin = "round";

  for (let d = 4.5; d >= 1; d -= 0.9) {
    g.strokeStyle = theme.stroke;
    g.lineWidth = 6.8;
    g.strokeText(theme.label, d * 0.5, d);
    g.fillStyle = theme.stroke;
    g.fillText(theme.label, d * 0.5, d);
  }

  g.save();
  g.shadowColor = theme.textGlow;
  g.shadowBlur = 18;
  g.strokeStyle = "#ecfeff";
  g.lineWidth = 2.6;
  g.strokeText(theme.label, 0, 0);
  g.restore();

  g.strokeStyle = theme.stroke;
  g.lineWidth = 4.2;
  g.strokeText(theme.label, 0, 0);

  const txtGrad = g.createLinearGradient(0, -18, 0, 18);
  txtGrad.addColorStop(0, "#ffffff");
  txtGrad.addColorStop(0.25, theme.textTop);
  txtGrad.addColorStop(0.54, theme.textMid);
  txtGrad.addColorStop(0.86, theme.textBot);
  txtGrad.addColorStop(1, theme.stroke);
  g.fillStyle = txtGrad;
  g.fillText(theme.label, 0, 0);
  g.restore();

  emblemCache.set(key, cv);
  return cv;
}

export function neonKillTag(
  headshot: boolean,
  streakKills?: number,
): { label: string; tone: NeonKillTone } | null {
  if (streakKills !== undefined) {
    if (streakKills >= 4) return { label: "Ultra Kill!", tone: "ultra" };
    if (streakKills === 3) return { label: "Triple Kill!", tone: "triple" };
    if (streakKills === 2) return { label: "Double Kill!", tone: "double" };
  }
  if (headshot) return { label: "HeadShot!", tone: "headshot" };
  return null;
}

export const NEON_KF_BOLT_SVG = `<svg viewBox="0 0 24 24" width="100%" height="100%" fill="none" aria-hidden="true">
  <defs>
    <linearGradient id="neon-kf-g" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#00f5ff"/>
      <stop offset="100%" stop-color="#ff2bd6"/>
    </linearGradient>
  </defs>
  <polygon points="13,2 4,13 11,13 9,22 20,10 13,10" fill="url(#neon-kf-g)" stroke="#ffffff" stroke-width="1.1" stroke-linejoin="round"/>
</svg>`;

const SPARK_SVG = `<svg viewBox="0 0 24 24" width="100%" height="100%" fill="none" aria-hidden="true">
  <polygon points="12,1 14.5,9.5 23,12 14.5,14.5 12,23 9.5,14.5 1,12 9.5,9.5" fill="currentColor"/>
</svg>`;

const NEON_SWIRL_SVG = `<svg viewBox="0 0 420 240" width="420" height="240" fill="none" aria-hidden="true">
  <defs>
    <linearGradient id="neon-arc-c" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#00f5ff" stop-opacity="0"/>
      <stop offset="32%" stop-color="#00f5ff" stop-opacity="0.98"/>
      <stop offset="68%" stop-color="#ffffff" stop-opacity="1"/>
      <stop offset="100%" stop-color="#ff2bd6" stop-opacity="0"/>
    </linearGradient>
    <linearGradient id="neon-arc-m" x1="100%" y1="0%" x2="0%" y2="100%">
      <stop offset="0%" stop-color="#ff2bd6" stop-opacity="0"/>
      <stop offset="40%" stop-color="#ff2bd6" stop-opacity="0.96"/>
      <stop offset="75%" stop-color="#67e8f9" stop-opacity="0.98"/>
      <stop offset="100%" stop-color="#00f5ff" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <ellipse cx="210" cy="122" rx="180" ry="74" stroke="url(#neon-arc-c)" stroke-width="6" stroke-dasharray="210 68 42 36" transform="rotate(-13 210 122)"/>
  <ellipse cx="210" cy="122" rx="146" ry="56" stroke="url(#neon-arc-m)" stroke-width="4.2" stroke-dasharray="170 72 28 34" transform="rotate(15 210 122)"/>
  <ellipse cx="210" cy="122" rx="108" ry="38" stroke="#67e8f9" stroke-width="2.2" stroke-opacity="0.82" stroke-dasharray="90 48" transform="rotate(-21 210 122)"/>
  <!-- Cyber HUD nodes -->
  <polygon points="54,110 62,118 54,126 46,118" fill="#00f5ff"/>
  <polygon points="366,118 374,126 366,134 358,126" fill="#ff2bd6"/>
  <circle cx="116" cy="64" r="3" fill="#ffffff"/>
  <circle cx="314" cy="180" r="3" fill="#ff2bd6"/>
</svg>`;

const CSS = `
.neon-fx-layer{position:absolute;inset:0;pointer-events:none;overflow:hidden;z-index:26}
.neon-fx-rim{position:absolute;inset:0;opacity:0;background:radial-gradient(ellipse at center,transparent 56%,rgba(0,245,255,0.22) 86%,rgba(255,43,214,0.36) 100%)}
.neon-fx-rim.play{animation:neon-rim-pulse .68s ease-out both}
@keyframes neon-rim-pulse{0%{opacity:0}24%{opacity:1}100%{opacity:0}}
.neon-fx-swirl{position:absolute;left:58%;top:62%;width:420px;height:240px;transform:translate(-50%,-50%);opacity:0;filter:drop-shadow(0 0 16px rgba(0,245,255,.92)) drop-shadow(0 0 24px rgba(255,43,214,.65))}
.neon-fx-swirl.play{animation:neon-swirl-in .82s cubic-bezier(.16,.84,.32,1) both}
.neon-fx-swirl-ring{position:absolute;inset:0;display:flex;align-items:center;justify-content:center}
.neon-fx-swirl.play .neon-fx-swirl-ring{animation:neon-spin .82s ease-out both}
.neon-fx-sweep{position:absolute;left:58%;top:58%;width:min(58vw,560px);height:6px;border-radius:999px;opacity:0;transform:translate(-50%,-50%) rotate(-18deg) scaleX(.06);background:linear-gradient(90deg,transparent,#00f5ff,#ffffff,#ff2bd6,transparent);box-shadow:0 0 16px #00f5ff,0 0 34px #ff2bd6}
.neon-fx-sweep.melee{transform:translate(-50%,-50%) rotate(-32deg) scaleX(.06);height:8px}
.neon-fx-sweep.play{animation:neon-sweep-in .58s ease-out both}
@keyframes neon-swirl-in{0%{opacity:0;transform:translate(-50%,-50%) scale(.58)}28%{opacity:1;transform:translate(-50%,-50%) scale(1)}100%{opacity:0;transform:translate(-50%,-50%) scale(1.18)}}
@keyframes neon-spin{0%{transform:rotate(-56deg) scale(.84)}100%{transform:rotate(66deg) scale(1.12)}}
@keyframes neon-sweep-in{0%{opacity:0;transform:translate(-50%,-50%) rotate(-18deg) scaleX(.06)}30%{opacity:1;transform:translate(-50%,-50%) rotate(-18deg) scaleX(1)}100%{opacity:0;transform:translate(-50%,-50%) rotate(-18deg) scaleX(1.24)}}
.neon-fx-spark{position:absolute;will-change:transform,opacity;animation:neon-spark-drift .78s cubic-bezier(.18,.78,.32,1) forwards}
@keyframes neon-spark-drift{0%{opacity:0;transform:translate3d(0,0,0) scale(.5) rotate(0deg)}18%{opacity:1}100%{opacity:0;transform:translate3d(var(--tx,0px),var(--ty,-38px),0) scale(.9) rotate(110deg)}}
.neon-fx-banner{position:absolute;left:50%;top:6%;transform:translate(-50%,0);width:min(72vw,440px);aspect-ratio:660/150;height:auto;display:none;align-items:center;justify-content:center;pointer-events:none}
@media (max-width:960px),(max-height:500px){.neon-fx-banner{top:5%;width:min(58vw,320px)}}
.neon-fx-banner.on{display:flex;animation:neon-banner-in 1.45s cubic-bezier(.16,.84,.32,1) both}
@keyframes neon-banner-in{0%{opacity:0;transform:translate(-50%,-14px) scale(1.52)}9%{opacity:1;transform:translate(-50%,0) scale(.97)}15%{opacity:1;transform:translate(-50%,0) scale(1.01)}22%{opacity:1;transform:translate(-50%,0) scale(1)}80%{opacity:1;transform:translate(-50%,0) scale(1)}100%{opacity:0;transform:translate(-50%,-10px) scale(1.04)}}
.neon-emblem-cv{width:100%;height:100%;display:block;filter:drop-shadow(0 2px 6px rgba(0,0,0,.72)) drop-shadow(0 0 12px var(--neon-glow,rgba(0,245,255,.55)))}
.pbhud-feed-neon{border-radius:4px;background:linear-gradient(90deg,rgba(8,10,24,0) 0%,rgba(14,22,48,.88) 18%,rgba(28,16,58,.92) 72%,rgba(44,12,68,.95) 100%);box-shadow:inset 0 1px 0 rgba(0,245,255,.48),inset 0 -1px 0 rgba(255,43,214,.42),0 0 14px rgba(0,245,255,.26)}
.pbhud-feed-neon .neon-kf-bolt-end{position:absolute;filter:drop-shadow(0 0 8px #00f5ff) drop-shadow(0 0 6px #ff2bd6)}
.pbhud-feed-neon .neon-kf-tag{position:absolute;font-family:"Arial Black",Impact,system-ui,sans-serif;font-style:italic;font-weight:900;font-size:12px;letter-spacing:.3px;white-space:nowrap;line-height:1;background:none;border:0;padding:0}
.pbhud-feed-neon .neon-kf-tag[data-tone="headshot"]{color:#67e8f9;text-shadow:0 1px 3px rgba(0,0,0,.96),0 0 8px rgba(0,245,255,.85)}
.pbhud-feed-neon .neon-kf-tag[data-tone="double"]{color:#38bdf8;text-shadow:0 1px 3px rgba(0,0,0,.96),0 0 8px rgba(56,189,248,.82)}
.pbhud-feed-neon .neon-kf-tag[data-tone="triple"]{color:#f472b6;text-shadow:0 1px 3px rgba(0,0,0,.96),0 0 8px rgba(255,43,214,.85)}
.pbhud-feed-neon .neon-kf-tag[data-tone="ultra"]{color:#ff2bd6;text-shadow:0 1px 3px rgba(0,0,0,.96),0 0 10px rgba(255,43,214,.92)}
`;

let styleInjected = false;

export class NeonFx {
  private layer: HTMLDivElement;
  private rim: HTMLDivElement;
  private swirl: HTMLDivElement;
  private sweep: HTMLDivElement;
  private banner: HTMLDivElement;
  private bannerQueue: NeonBannerTheme[] = [];
  private bannerTimer: ReturnType<typeof setTimeout> | null = null;
  private bannerActive = false;
  private switchSparks: { el: HTMLElement; tid: ReturnType<typeof setTimeout> }[] = [];
  private sparkPool: HTMLElement[] = [];
  private lastSwitchAt = 0;
  private lastSwitchWeapon = "";
  private audioCtx: AudioContext | null = null;

  constructor(host: HTMLElement) {
    if (!styleInjected && typeof document !== "undefined") {
      styleInjected = true;
      const st = document.createElement("style");
      st.id = "neon-fx-styles";
      st.textContent = CSS;
      document.head.appendChild(st);
    }
    this.layer = document.createElement("div");
    this.layer.className = "neon-fx-layer";

    this.rim = document.createElement("div");
    this.rim.className = "neon-fx-rim";

    this.swirl = document.createElement("div");
    this.swirl.className = "neon-fx-swirl";
    const ring = document.createElement("div");
    ring.className = "neon-fx-swirl-ring";
    ring.innerHTML = NEON_SWIRL_SVG;
    this.swirl.appendChild(ring);

    this.sweep = document.createElement("div");
    this.sweep.className = "neon-fx-sweep";

    this.banner = document.createElement("div");
    this.banner.className = "neon-fx-banner";

    this.layer.append(this.rim, this.swirl, this.sweep, this.banner);
    host.appendChild(this.layer);
  }

  private replay(el: HTMLElement, cls = "play"): void {
    el.classList.remove(cls);
    void el.offsetWidth;
    el.classList.add(cls);
  }

  private allocSpark(): HTMLElement {
    const pooled = this.sparkPool.pop();
    if (pooled) return pooled;
    const f = document.createElement("span");
    f.className = "neon-fx-spark";
    f.innerHTML = SPARK_SVG;
    return f;
  }

  private spawnSparks(count: number, cxPct: number, cyPct: number, spreadX: number, spreadY: number, switchOnly = false): void {
    for (let i = 0; i < count; i++) {
      const f = this.allocSpark();
      const sz = switchOnly ? 8 + Math.random() * 6 : 10 + Math.random() * 12;
      const ox = (Math.random() - 0.5) * spreadX;
      const oy = (Math.random() - 0.5) * spreadY;
      const tx = (Math.random() - 0.5) * (switchOnly ? 86 : 140);
      const ty = (Math.random() - 0.65) * (switchOnly ? 54 : 84);
      const col = i % 2 === 0 ? "#00f5ff" : "#ff2bd6";
      f.style.cssText = `left:calc(${cxPct}% + ${ox.toFixed(1)}px);top:calc(${cyPct}% + ${oy.toFixed(1)}px);width:${sz.toFixed(0)}px;height:${sz.toFixed(0)}px;color:${col};filter:drop-shadow(0 0 6px ${col});--tx:${tx.toFixed(0)}px;--ty:${ty.toFixed(0)}px`;
      this.layer.appendChild(f);
      const tid = setTimeout(() => {
        f.remove();
        if (this.sparkPool.length < 24) this.sparkPool.push(f);
        if (switchOnly) this.switchSparks = this.switchSparks.filter((x) => x.tid !== tid);
      }, 820);
      if (switchOnly) this.switchSparks.push({ el: f, tid });
    }
  }

  private playSynthChime(isMelee = false): void {
    try {
      const gainLevel = Math.min(0.16, 0.11 * sfxGain(getSettings()));
      if (gainLevel <= 0.002) return;
      const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!Ctx) return;
      this.audioCtx ??= new Ctx();
      if (this.audioCtx.state === "suspended") void this.audioCtx.resume().catch(() => {});
      const now = this.audioCtx.currentTime;
      const seq: readonly [number, number][] = isMelee
        ? [[784, 0], [1174.66, 0.035], [1567.98, 0.07]]
        : [[659.25, 0], [987.77, 0.04], [1318.51, 0.08]];
      for (const [freq, delay] of seq) {
        const osc = this.audioCtx.createOscillator();
        const gain = this.audioCtx.createGain();
        osc.type = "sawtooth";
        osc.frequency.setValueAtTime(freq, now + delay);
        osc.frequency.exponentialRampToValueAtTime(freq * 1.06, now + delay + 0.16);
        gain.gain.setValueAtTime(0.0001, now + delay);
        gain.gain.exponentialRampToValueAtTime(gainLevel * 0.65, now + delay + 0.012);
        gain.gain.exponentialRampToValueAtTime(0.0001, now + delay + 0.22);
        osc.connect(gain);
        gain.connect(this.audioCtx.destination);
        osc.start(now + delay);
        osc.stop(now + delay + 0.24);
      }
    } catch {
      /* ignore WebAudio autoplay restrictions */
    }
  }

  stopSwitch(): void {
    this.rim.classList.remove("play");
    this.swirl.classList.remove("play");
    this.sweep.classList.remove("play");
    for (const item of this.switchSparks) {
      clearTimeout(item.tid);
      item.el.remove();
      if (this.sparkPool.length < 24) this.sparkPool.push(item.el);
    }
    this.switchSparks.length = 0;
  }

  playSwitch(weaponName = "", isMelee = false): void {
    const now = performance.now();
    if (now - this.lastSwitchAt < 180 && weaponName === this.lastSwitchWeapon) return;
    this.lastSwitchAt = now;
    this.lastSwitchWeapon = weaponName;
    this.stopSwitch();
    this.sweep.classList.toggle("melee", isMelee);
    this.replay(this.rim);
    this.replay(this.swirl);
    this.replay(this.sweep);
    const mobile = isMobileDevice();
    this.spawnSparks(mobile ? 5 : 9, 58, 62, 190, 88, true);
    this.playSynthChime(isMelee);
  }

  showKillBanner(markId: KillMarkId): boolean {
    const theme = NEON_THEMES[markId];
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
    this.banner.style.setProperty("--neon-glow", next.glow);
    this.banner.replaceChildren();
    const cv = getNeonEmblemCanvas(next);
    if (cv) this.banner.appendChild(cv);
    this.replay(this.banner, "on");
    this.spawnSparks(next.sparks, 50, 17, 360, 66);
    if (this.bannerTimer) clearTimeout(this.bannerTimer);
    this.bannerTimer = setTimeout(() => this.pumpBanner(), 1440);
  }

  dispose(): void {
    this.stopSwitch();
    this.sparkPool.length = 0;
    if (this.bannerTimer) clearTimeout(this.bannerTimer);
    this.bannerQueue.length = 0;
    this.layer.remove();
    if (this.audioCtx) {
      void this.audioCtx.close().catch(() => {});
      this.audioCtx = null;
    }
  }
}

let activeNeonFx: NeonFx | null = null;

export function bindNeonWindowApi(fx: NeonFx | null): void {
  activeNeonFx = fx;
  if (typeof window === "undefined") return;
  const w = window as unknown as Record<string, unknown>;
  if (w.__neonWired) return;
  w.__neonWired = true;
  window.addEventListener("pb:neon-switch", (ev) => {
    const d = (ev as CustomEvent<{ weaponName?: string; melee?: boolean }>).detail;
    activeNeonFx?.playSwitch(d?.weaponName, !!d?.melee);
  });
  window.addEventListener("pb:neon-kill", (ev) => {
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
      chainslugger: "chainSlugger",
      piercing: "piercing",
      mass: "massKill",
    };
    activeNeonFx?.showKillBanner(map[key] ?? "headshot");
  });
  w.NeonSeries = {
    weaponSwitch(weaponName = "", melee = false) {
      window.dispatchEvent(new CustomEvent("pb:neon-switch", { detail: { weaponName, melee } }));
    },
    kill(type = "headshot", player = "Player") {
      window.dispatchEvent(new CustomEvent("pb:neon-kill", { detail: { type, player } }));
    },
  };
}
