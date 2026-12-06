import { fxUrl, scopeLayout, sightInfo, type SightInfo } from "./sights";

/**
 * Scope / dot-sight HUD overlay (CHUD_Scope, 0x740b40 / 0x740f80) drawn with the Gui/Hud/<ScopeType> texture (Cross: enum -> HUD slot in CreateScopeHUD 0x736067, slot -> Gui/Hud file in InitHudTexture 0x763aa0; CROSS_SCOPE_TEX in export-weaponfx.mjs)
 * texture (public/assets/weapons/fx/scope/*.png) on a full-screen canvas; layout in sights.ts scopeLayout().
 * Scope levels (CGameCharaCameraContext::SetScopeLevel 0x816b30): each zoom press goes to level + 1 and past
 * MaxScopeLevel back to 0 (Cmd_ToggleZoom 0x78bdb0); leaving the scope resets the level (0x816fe0).
 * Self-contained DOM, no src/ui deps. Without weaponfx.json it keeps the old procedural lens ([RECRIADO]).
 */
export class ScopeOverlay {
  private el: HTMLCanvasElement | null = null;
  private visible = false;
  private sight: SightInfo | null = null;
  private weaponId = 0;
  private img: HTMLImageElement | null = null;
  private imgUrl = "";
  private drawnKey = "";
  private kick = 0;
  private lastTransform = "";
  private readonly events = new AbortController();
  /** current scope level (0 = off, 1 = FovOnScope, 2 = FovOnScope2) */
  level = 0;

  constructor() {
    if (typeof document === "undefined") return;
    const el = document.createElement("canvas");
    el.dataset.weaponScope = "";
    el.style.cssText = "position:fixed;inset:0;width:100%;height:100%;pointer-events:none;display:none;z-index:40;transform-origin:50% 50%;";
    document.body.appendChild(el);
    this.el = el;
    if (typeof addEventListener === "function") addEventListener("resize", () => this.visible && this.draw(), { signal: this.events.signal });
  }

  /** the weapon in hand (resets the level on change) */
  setWeapon(id: number): void {
    if (id === this.weaponId) return;
    this.weaponId = id;
    this.sight = sightInfo(id);
    this.level = 0;
    if (this.sight?.hud) this.preloadHud(fxUrl(this.sight.hud));
    if (this.visible) this.draw(); // swapped while the overlay is up: show the new weapon's sight now
  }

  private preloadHud(url: string): void {
    if (typeof Image === "undefined" || this.imgUrl === url) return;
    this.imgUrl = url;
    const im = new Image();
    im.onload = () => { if (this.visible && this.imgUrl === url) this.draw(); };
    im.src = url;
    this.img = im;
    this.drawnKey = "";
  }

  get info(): SightInfo | null {
    return this.sight ?? (this.sight = sightInfo(this.weaponId));
  }

  /** zoom key press: 0 -> 1 -> ... -> MaxScopeLevel -> 0 */
  press(): number {
    const n = Math.max(1, this.info?.levels.length ?? 1);
    this.level = this.level >= n ? 0 : this.level + 1;
    return this.level;
  }

  /** FOV for the scope while scoped (level >= 1, defaults to level 1 while the hold-to-aim input is down) */
  fov(fallback: number): number {
    const l = this.info?.levels;
    if (!l?.length) return fallback;
    return l[Math.min(l.length, Math.max(1, this.level)) - 1];
  }

  setVisible(v: boolean): void {
    if (!v) this.level = 0;
    else if (this.level === 0) this.level = 1;
    if (v === this.visible) return;
    this.visible = v;
    if (!v) this.kick = 0;
    if (this.el) {
      this.el.style.display = v ? "block" : "none";
      if (!v && this.lastTransform) {
        this.lastTransform = "";
        this.el.style.transform = "";
      }
    }
    if (v) this.draw();
  }

  /** Centered optical recoil pulse on shot (never shifts reticle x/y off aim ray). */
  pulse(amount = 0.016): void {
    this.kick = Math.min(0.035, Math.max(this.kick, amount));
  }

  /** Decays optical recoil pulse each frame while scoped. */
  update(dt: number): void {
    if (!this.el) return;
    if (!this.visible) {
      this.kick = 0;
      if (this.lastTransform) {
        this.lastTransform = "";
        this.el.style.transform = "";
      }
      return;
    }
    this.kick = Math.max(0, this.kick - dt * 0.18);
    const next = this.kick > 1e-4 ? `scale(${(1 + this.kick).toFixed(4)})` : "";
    if (next !== this.lastTransform) {
      this.lastTransform = next;
      this.el.style.transform = next;
    }
  }

  private draw(): void {
    const el = this.el;
    if (!el) return;
    const W = innerWidth, H = innerHeight, s = this.info;
    // the dot sub-rect is part of the key: weapons share one HUD texture with different dots (Cross enum 7 Scope_P90: the dot only when the weapon is neither
    // WeaponP90Ext nor WeaponDotLaser, SetSniperScope 0x7369b7), and an equal key skipped the redraw: the old dot stayed painted on the canvas
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const width = Math.round(W * dpr), height = Math.round(H * dpr);
    const key = `${W}x${H}@${dpr}:L${this.level}:${s?.hud}:${s?.dot?.join(",") ?? ""}`;
    if (el.width !== width || el.height !== height) { el.width = width; el.height = height; }
    const g = el.getContext("2d");
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    if (!s?.hud) return this.drawFallback(g, W, H);
    const url = fxUrl(s.hud);
    if (this.imgUrl !== url) this.preloadHud(url);
    const img = this.img;
    if (!img?.complete || !img.naturalWidth) return this.drawFallback(g, W, H);
    if (this.drawnKey === key) return;
    this.drawnKey = key;
    g.clearRect(0, 0, W, H);
    g.imageSmoothingEnabled = true;
    const dotScale = Math.max(1, H / 768);
    for (const d of scopeLayout(W, H, s)) {
      const isDot = !!s.dot && d.sx === s.dot[0] && d.sy === s.dot[1] && d.sw === s.dot[2] && d.sh === s.dot[3];
      const dw = isDot ? Math.round(d.dw * dotScale) : d.dw;
      const dh = isDot ? Math.round(d.dh * dotScale) : d.dh;
      const dx = isDot ? Math.round(W / 2 - dw / 2) : d.dx;
      const dy = isDot ? Math.round(H / 2 - dh / 2) : d.dy;
      // the side bars stretch the texture's first column: no filtering, or the sample bleeds into column 1+
      g.imageSmoothingEnabled = d.sw > 1;
      if (!d.mirror) g.drawImage(img, d.sx, d.sy, d.sw, d.sh, dx, dy, dw, dh);
      else {
        g.save();
        g.translate(dx + dw, dy);
        g.scale(-1, 1);
        g.drawImage(img, d.sx, d.sy, d.sw, d.sh, 0, 0, dw, dh);
        g.restore();
      }
    }
    if ((s.levels?.length ?? 0) > 1 && this.level > 0) {
      const bx = Math.round(W / 2 + Math.min(W, H) * 0.24);
      const by = Math.round(H / 2 + Math.min(W, H) * 0.24);
      g.save();
      g.font = `700 ${Math.max(12, Math.round(13 * Math.max(1, H / 900)))}px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace`;
      g.textAlign = "left";
      g.textBaseline = "middle";
      g.fillStyle = "rgba(0, 0, 0, 0.78)";
      g.fillText(`${this.level}X`, bx + 1, by + 1);
      g.fillStyle = "rgba(255, 224, 120, 0.92)";
      g.fillText(`${this.level}X`, bx, by);
      g.restore();
    }
  }

  private drawFallback(g: CanvasRenderingContext2D, W: number, H: number): void {
    this.drawnKey = "";
    g.clearRect(0, 0, W, H);
    const cx = W / 2, cy = H / 2, r = Math.min(W, H) * 0.42;
    g.save();
    g.fillStyle = "rgba(0, 0, 0, 0.96)";
    g.beginPath();
    g.rect(0, 0, W, H);
    g.arc(cx, cy, r, 0, Math.PI * 2, true);
    g.fill();
    g.strokeStyle = "rgba(18, 22, 24, 0.95)";
    g.lineWidth = Math.max(3, r * 0.025);
    g.beginPath();
    g.arc(cx, cy, r, 0, Math.PI * 2);
    g.stroke();
    g.strokeStyle = "rgba(0, 0, 0, 0.85)";
    g.lineWidth = 1;
    g.beginPath();
    g.moveTo(cx - r, cy); g.lineTo(cx + r, cy);
    g.moveTo(cx, cy - r); g.lineTo(cx, cy + r);
    const step = r * 0.16;
    for (let i = 1; i <= 4; i++) {
      const t = i === 1 ? 5 : 4;
      g.moveTo(cx - i * step, cy - t); g.lineTo(cx - i * step, cy + t);
      g.moveTo(cx + i * step, cy - t); g.lineTo(cx + i * step, cy + t);
      g.moveTo(cx - t, cy - i * step); g.lineTo(cx + t, cy - i * step);
      g.moveTo(cx - t, cy + i * step); g.lineTo(cx + t, cy + i * step);
    }
    g.stroke();
    g.fillStyle = "#ff3b30";
    g.beginPath();
    g.arc(cx, cy, 2, 0, Math.PI * 2);
    g.fill();
    g.restore();
  }

  dispose(): void {
    this.events.abort();
    this.el?.remove();
  }
}
