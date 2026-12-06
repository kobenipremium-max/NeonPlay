import { getItemScale, type MobileHudConfig } from "./mobileHudConfig";

export const HUD_REFERENCE_WIDTH = 844;
export const HUD_REFERENCE_HEIGHT = 390;

export const MOBILE_HUD_CONTROLS = [
  { id: "menu", label: "Setting", kind: "circle", x: 82, y: 2, w: 36, h: 36 },
  { id: "chat", label: "Chat", kind: "circle", x: 122, y: 2, w: 36, h: 36 },
  { id: "score", label: "Skor", kind: "circle", x: 162, y: 2, w: 36, h: 36 },
  { id: "weap-menu", label: "Senjata T", kind: "circle", x: 2, y: 88, w: 42, h: 42 },
  { id: "weap-5", label: "Khusus 5", kind: "circle", x: 2, y: 136, w: 42, h: 42 },
  { id: "joy", label: "Analog", kind: "joy", x: 26, y: 14, w: 122, h: 122, bottom: true },
  { id: "fire-left", label: "Tembak Kiri", kind: "fire", x: 56, y: 120, w: 56, h: 56 },
  { id: "ptt", label: "Mic (PTT)", kind: "pill", x: 0, y: 6, w: 174, h: 42, center: true, bottom: true },
  { id: "swap", label: "Ganti", kind: "circle", x: 188, y: 26, w: 34, h: 34, right: true },
  { id: "weap-1", label: "1 Utama", kind: "pill", x: 126, y: 26, w: 58, h: 32, right: true },
  { id: "weap-2", label: "2 Pistol", kind: "pill", x: 64, y: 26, w: 58, h: 32, right: true },
  { id: "weap-3", label: "3 Pisau", kind: "pill", x: 2, y: 26, w: 58, h: 32, right: true },
  { id: "weap-4", label: "4 Granat", kind: "pill", x: 126, y: 62, w: 58, h: 24, right: true },
  { id: "laser", label: "Dual / Laser", kind: "pill", x: 64, y: 62, w: 58, h: 24, right: true },
  { id: "weap-6", label: "6 C4", kind: "pill", x: 2, y: 62, w: 58, h: 24, right: true },
  { id: "reload", label: "Reload", kind: "circle", x: 2, y: 92, w: 44, h: 44, right: true },
  { id: "jump", label: "Lompat", kind: "circle", x: 2, y: 142, w: 44, h: 44, right: true },
  { id: "walk", label: "Jalan", kind: "circle", x: 2, y: 192, w: 44, h: 44, right: true },
  { id: "crouch", label: "Jongkok", kind: "circle", x: 2, y: 242, w: 44, h: 44, right: true },
  { id: "aim", label: "Bidik", kind: "circle", x: 54, y: 92, w: 46, h: 46, right: true },
  { id: "quick-scope", label: "Quick Scope", kind: "circle", x: 108, y: 158, w: 46, h: 46, right: true },
  { id: "fire", label: "Tembak", kind: "fire", x: 54, y: 150, w: 74, h: 74, right: true },
  { id: "drop", label: "Buang G", kind: "circle", x: 54, y: 236, w: 44, h: 44, right: true },
  { id: "action", label: "Ambil", kind: "circle", x: 136, y: 164, w: 44, h: 44, right: true },
  { id: "turn180", label: "Putar 180°", kind: "circle", x: 106, y: 236, w: 44, h: 44, right: true },
] satisfies Array<{ id: string; label: string; kind: string; x: number; y: number; w: number; h: number; right?: boolean; bottom?: boolean; center?: boolean }>;

const controls = new Map(MOBILE_HUD_CONTROLS.map(item => [item.id, item]));

export function readMobileHudViewport(_parent: HTMLElement, width: number, height: number) {
  const top = 4, right = 4, bottom = 4, left = 4;
  return {
    width, height, top, right, bottom, left,
    rx: Math.max(0.5, width / HUD_REFERENCE_WIDTH),
    ry: Math.max(0.5, height / HUD_REFERENCE_HEIGHT),
    compact: Math.min(1, height / HUD_REFERENCE_HEIGHT),
  };
}

type HudViewport = ReturnType<typeof readMobileHudViewport>;
type LayoutConfig = Pick<MobileHudConfig, "scale" | "scales" | "offsets">;

export function mobileHudRect(id: string, cfg: LayoutConfig, view: HudViewport, joystick = 135) {
  const item = controls.get(id);
  if (!item) return null;
  const scale = getItemScale(cfg, id);
  const w = (id === "joy" ? joystick : item.w) * scale * view.compact;
  const h = (id === "joy" ? joystick : item.h) * scale * view.compact;
  const spacing = cfg.scale * view.compact;
  const off = cfg.offsets[id];
  const x = (item.center ? (view.width - w) / 2 : item.right ? view.width - view.right - item.x * spacing - w : view.left + item.x * spacing)
    + Math.round((off?.x ?? 0) * view.rx);
  const y = (item.bottom ? view.height - view.bottom - item.y * spacing - h : view.top + item.y * spacing)
    + Math.round((off?.y ?? 0) * view.ry);
  return { x: Math.max(2, Math.min(view.width - w - 2, x)), y: Math.max(2, Math.min(view.height - h - 2, y)), w, h, unclampedX: x, unclampedY: y };
}

export function mobileHudRects(cfg: LayoutConfig & { showFireLeft: boolean }, view: HudViewport, joystick = 135) {
  const result = new Map(MOBILE_HUD_CONTROLS.map(({ id }) => [id, mobileHudRect(id, cfg, view, joystick)!]));
  for (const id of ["walk", "crouch"]) {
    const box = result.get(id)!;
    const covered = (x: number, y: number) => {
      const cx = x + box.w / 2, cy = y + box.h / 2;
      for (const [otherId, other] of result) {
        if (otherId === id || otherId === "weap-6" || (otherId === "fire-left" && !cfg.showFireLeft)) continue;
        if (cx >= other.x && cx <= other.x + other.w && cy >= other.y && cy <= other.y + other.h) return true;
      }
      return false;
    };
    if (!covered(box.x, box.y)) continue;
    const fallback = mobileHudRect(id, { ...cfg, offsets: {} }, view, joystick)!;
    for (let column = 0; column < 4; column++) {
      const x = Math.max(4, fallback.x - column * (box.w + 6));
      if (!covered(x, fallback.y)) {
        box.x = x;
        box.y = fallback.y;
        break;
      }
    }
  }
  return result;
}
