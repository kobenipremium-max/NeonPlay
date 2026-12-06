// Skala UI HUD berbasis window px. Desktop (720-900p) = 1, 1080p ~ 1.2, 1440p ~ 1.45; HP landscape (H ~ 360-420) ~ 0.45-0.5.
export function hudScale(W: number, H: number): number {
  const coarse = typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;
  if (!coarse && H > 900) {
    return Math.min(1.45, Math.round((H / 900) * 100) / 100);
  }
  if (coarse) {
    // Compact mobile HUD scale (~0.45-0.55) so Score/HP/Ammo stay crisp without overlapping touch buttons.
    const u = Math.min(1, H / 720) * 0.85;
    return Math.max(0.4, Math.round(u * 100) / 100);
  }
  const u = Math.min(1, H / 720);
  return Math.max(0.4, Math.round(u * 100) / 100);
}

/** layer berukuran virtual (W/u x H/u) lalu di-scale u dari pojok kiri-atas */
export function applyScale(el: HTMLElement, W: number, H: number, u: number): void {
  el.style.inset = "0 auto auto 0";
  el.style.width = `${W / u}px`;
  el.style.height = `${H / u}px`;
  el.style.transformOrigin = "0 0";
  el.style.transform = u === 1 ? "" : `scale(${u})`;
}