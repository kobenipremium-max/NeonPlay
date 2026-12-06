export interface HudOffset {
  x: number;
  y: number;
}

export type GyroMode = "off" | "scope" | "always";
export type HudStyle = "gold" | "neon";
export type JoystickMode = "fixed" | "floating";
export type HudPreset = "tactical2" | "claw4" | "keymapper";

export const HUD_ITEM_SCALE_MIN = 0.55;
export const HUD_ITEM_SCALE_MAX = 1.8;
export const HUD_UPDATED_EVENT = "pb-mobile-hud-updated";
export const DEFAULT_HIDDEN_HUD_IDS: readonly string[] = [];

export interface MobileHudConfig {
  scale: number;
  scales: Record<string, number>;
  opacity: number;
  opacities?: Record<string, number>;
  offsets: Record<string, HudOffset>;
  showFireLeft: boolean;
  hudStyle?: HudStyle;
  hudPreset?: HudPreset;
  keymapperClean?: boolean;
  aimAssist?: boolean;
  quickScopeBtn?: boolean;
  soundRadar?: boolean;
  hiddenIds?: string[];
  joystickMode?: JoystickMode;
  autoSprint?: boolean;
  walkThreshold?: number;
  standOnMove?: boolean;
  touchSensitivity?: number;
  gyroMode: GyroMode;
  gyroSensitivity: number;
  gyroInvertX: boolean;
  gyroInvertY: boolean;
  gyroSwapAxes: boolean;
  updatedAt?: number;
}

export const HUD_STORAGE_KEY = "pb.vkm.hud.v1";
const HUD_COOKIE_KEY = "pb_hud_v1";
const ACCOUNT_API_PORT = 8090;

const clamp = (v: number, min: number, max: number) => Math.max(min, Math.min(max, v));

export const DEFAULT_MOBILE_HUD_CONFIG: MobileHudConfig = {
  scale: 1,
  scales: {},
  opacity: 0.88,
  opacities: {},
  offsets: {},
  showFireLeft: false,
  hudStyle: "gold",
  hudPreset: "tactical2",
  keymapperClean: false,
  aimAssist: true,
  quickScopeBtn: false,
  soundRadar: true,
  hiddenIds: [...DEFAULT_HIDDEN_HUD_IDS],
  joystickMode: "fixed",
  autoSprint: false,
  walkThreshold: 0.6,
  standOnMove: true,
  touchSensitivity: 1.0,
  gyroMode: "off",
  gyroSensitivity: 1.2,
  gyroInvertX: false,
  gyroInvertY: false,
  gyroSwapAxes: false,
  updatedAt: 0,
};

export function isItemHidden(cfg: Pick<MobileHudConfig, "hiddenIds">, id: string): boolean {
  if (id === "menu" || id === "joy") return false;
  const list = Array.isArray(cfg.hiddenIds) ? cfg.hiddenIds : DEFAULT_HIDDEN_HUD_IDS;
  return list.includes(id);
}

export function cloneHiddenIds(src: string[] | undefined): string[] {
  if (!Array.isArray(src)) return [...DEFAULT_HIDDEN_HUD_IDS];
  const seen = new Set<string>();
  for (const id of src) {
    if (typeof id === "string" && id && id !== "menu" && id !== "joy" && id !== "radio") {
      seen.add(id === "dual" ? "laser" : id);
    }
  }
  return [...seen];
}

let lastSavedConfig: MobileHudConfig | null = null;
let hudSyncTokenBase64 = "";

export function cloneOffsets(src: Record<string, HudOffset> | undefined): Record<string, HudOffset> {
  const out: Record<string, HudOffset> = {};
  if (!src || typeof src !== "object") return out;
  for (const [k, v] of Object.entries(src)) {
    if (v && Number.isFinite(v.x) && Number.isFinite(v.y)) {
      out[k] = { x: Math.round(v.x), y: Math.round(v.y) };
    }
  }
  return out;
}

export function cloneScales(src: Record<string, number> | undefined): Record<string, number> {
  const out: Record<string, number> = {};
  if (!src || typeof src !== "object") return out;
  for (const [k, v] of Object.entries(src)) {
    if (typeof v === "number" && Number.isFinite(v)) {
      out[k] = Number(clamp(v, HUD_ITEM_SCALE_MIN, HUD_ITEM_SCALE_MAX).toFixed(2));
    }
  }
  return out;
}

export function cloneOpacities(src: Record<string, number> | undefined): Record<string, number> {
  const out: Record<string, number> = {};
  if (!src || typeof src !== "object") return out;
  for (const [k, v] of Object.entries(src)) {
    if (typeof v === "number" && Number.isFinite(v)) {
      out[k] = Number(clamp(v, 0.25, 1).toFixed(2));
    }
  }
  return out;
}

export function getItemOpacity(cfg: Pick<MobileHudConfig, "opacity" | "opacities">, id: string): number {
  const v = cfg.opacities?.[id];
  if (typeof v === "number" && Number.isFinite(v)) {
    return clamp(v, 0.25, 1);
  }
  return clamp(cfg.opacity ?? 0.8, 0.25, 1);
}

export function getItemScale(cfg: Pick<MobileHudConfig, "scale" | "scales">, id: string): number {
  const v = cfg.scales?.[id];
  if (typeof v === "number" && Number.isFinite(v)) {
    return clamp(v, HUD_ITEM_SCALE_MIN, HUD_ITEM_SCALE_MAX);
  }
  return clamp(cfg.scale ?? 1, HUD_ITEM_SCALE_MIN, HUD_ITEM_SCALE_MAX);
}

function sanitizeConfig(parsed: Partial<MobileHudConfig> | null | undefined): MobileHudConfig {
  const cfg: MobileHudConfig = {
    ...DEFAULT_MOBILE_HUD_CONFIG,
    scales: {},
    opacities: {},
    offsets: {},
    hiddenIds: [...DEFAULT_HIDDEN_HUD_IDS],
  };
  if (!parsed || typeof parsed !== "object") return cfg;

  if (typeof parsed.scale === "number" && Number.isFinite(parsed.scale)) {
    cfg.scale = Number(clamp(parsed.scale, 0.7, 1.5).toFixed(2));
  }
  if (parsed.scales && typeof parsed.scales === "object") {
    cfg.scales = cloneScales(parsed.scales);
  }
  if (typeof parsed.opacity === "number" && Number.isFinite(parsed.opacity)) {
    cfg.opacity = Number(clamp(parsed.opacity, 0.25, 1).toFixed(2));
  }
  if (parsed.opacities && typeof parsed.opacities === "object") {
    cfg.opacities = cloneOpacities(parsed.opacities);
  }
  if (parsed.offsets && typeof parsed.offsets === "object") {
    cfg.offsets = cloneOffsets(parsed.offsets);
  }
  // Migrate legacy standalone "dual" button customization into unified "laser" ("Dual / Laser")
  if (cfg.offsets.dual && !cfg.offsets.laser) cfg.offsets.laser = cfg.offsets.dual;
  if (cfg.scales.dual !== undefined && cfg.scales.laser === undefined) cfg.scales.laser = cfg.scales.dual;
  if (cfg.opacities && cfg.opacities.dual !== undefined && cfg.opacities.laser === undefined) {
    cfg.opacities.laser = cfg.opacities.dual;
  }
  delete cfg.offsets.dual;
  delete cfg.scales.dual;
  if (cfg.opacities) delete cfg.opacities.dual;
  // Prune removed Radio HUD entry
  delete cfg.offsets.radio;
  delete cfg.scales.radio;
  if (cfg.opacities) delete cfg.opacities.radio;

  if (typeof parsed.showFireLeft === "boolean") {
    cfg.showFireLeft = parsed.showFireLeft;
  }
  if (parsed.hudStyle === "gold" || parsed.hudStyle === "neon") {
    cfg.hudStyle = parsed.hudStyle;
  }
  if (parsed.hudPreset === "tactical2" || parsed.hudPreset === "claw4" || parsed.hudPreset === "keymapper") {
    cfg.hudPreset = parsed.hudPreset;
  }
  if (typeof parsed.keymapperClean === "boolean") {
    cfg.keymapperClean = parsed.keymapperClean;
  }
  if (typeof parsed.aimAssist === "boolean") {
    cfg.aimAssist = parsed.aimAssist;
  }
  if (typeof parsed.quickScopeBtn === "boolean") {
    cfg.quickScopeBtn = parsed.quickScopeBtn;
  }
  if (typeof parsed.soundRadar === "boolean") {
    cfg.soundRadar = parsed.soundRadar;
  }
  if (Array.isArray(parsed.hiddenIds)) {
    cfg.hiddenIds = cloneHiddenIds(parsed.hiddenIds);
  }
  if (parsed.joystickMode === "fixed" || parsed.joystickMode === "floating") {
    cfg.joystickMode = parsed.joystickMode;
  }
  if (typeof parsed.autoSprint === "boolean") {
    cfg.autoSprint = parsed.autoSprint;
  }
  if (typeof parsed.walkThreshold === "number" && Number.isFinite(parsed.walkThreshold)) {
    cfg.walkThreshold = Number(clamp(parsed.walkThreshold, 0, 0.85).toFixed(2));
  }
  if (typeof parsed.standOnMove === "boolean") {
    cfg.standOnMove = parsed.standOnMove;
  }
  if (typeof parsed.touchSensitivity === "number" && Number.isFinite(parsed.touchSensitivity)) {
    cfg.touchSensitivity = Number(clamp(parsed.touchSensitivity, 0.3, 2.5).toFixed(2));
  }
  if (parsed.gyroMode === "off" || parsed.gyroMode === "scope" || parsed.gyroMode === "always") {
    cfg.gyroMode = parsed.gyroMode;
  }
  if (typeof parsed.gyroSensitivity === "number" && Number.isFinite(parsed.gyroSensitivity)) {
    cfg.gyroSensitivity = Number(clamp(parsed.gyroSensitivity, 0.3, 3.0).toFixed(2));
  }
  if (typeof parsed.gyroInvertX === "boolean") {
    cfg.gyroInvertX = parsed.gyroInvertX;
  }
  if (typeof parsed.gyroInvertY === "boolean") {
    cfg.gyroInvertY = parsed.gyroInvertY;
  }
  if (typeof parsed.gyroSwapAxes === "boolean") {
    cfg.gyroSwapAxes = parsed.gyroSwapAxes;
  }
  if (typeof parsed.updatedAt === "number" && Number.isFinite(parsed.updatedAt) && parsed.updatedAt > 0) {
    cfg.updatedAt = Math.trunc(parsed.updatedAt);
  }
  return cfg;
}

function cloneConfig(cfg: MobileHudConfig): MobileHudConfig {
  return {
    ...cfg,
    scales: cloneScales(cfg.scales),
    opacities: cloneOpacities(cfg.opacities),
    offsets: cloneOffsets(cfg.offsets),
    hiddenIds: cloneHiddenIds(cfg.hiddenIds),
  };
}

function readCookie(name: string): string {
  try {
    if (typeof document === "undefined" || !document.cookie) return "";
    const parts = document.cookie.split(";");
    for (const part of parts) {
      const idx = part.indexOf("=");
      if (idx < 0) continue;
      if (part.slice(0, idx).trim() === name) {
        return decodeURIComponent(part.slice(idx + 1).trim());
      }
    }
  } catch {
    // ignore cookie errors
  }
  return "";
}

function writeCookie(name: string, val: string): boolean {
  try {
    if (typeof document === "undefined") return false;
    const encoded = encodeURIComponent(val);
    if (encoded.length > 3600) return false;
    document.cookie = `${name}=${encoded}; max-age=31536000; path=/; SameSite=Lax`;
    return true;
  } catch {
    return false;
  }
}

function parseStoredJson(raw: string | null): MobileHudConfig | null {
  if (!raw) return null;
  try {
    const parsed = JSON.parse(raw) as Partial<MobileHudConfig>;
    if (!parsed || typeof parsed !== "object") return null;
    return sanitizeConfig(parsed);
  } catch {
    return null;
  }
}

function hudApiUrl(path: string): string {
  const envUrl = (import.meta as { env?: Record<string, string | undefined> }).env?.VITE_API_URL;
  if (envUrl) return `${envUrl.replace(/\/+$/, "")}${path}`;
  if (typeof location === "undefined") return `http://127.0.0.1:${ACCOUNT_API_PORT}${path}`;
  if (location.protocol === "https:") return path;
  return `http://${location.hostname}:${ACCOUNT_API_PORT}${path}`;
}

function tokenToBase64(token: Uint8Array | string | null | undefined): string {
  if (!token) return "";
  if (typeof token === "string") return token.trim();
  let s = "";
  for (let i = 0; i < token.length; i++) s += String.fromCharCode(token[i]);
  return btoa(s);
}

function hasCustomHudData(cfg: MobileHudConfig): boolean {
  const hidden = cfg.hiddenIds ?? DEFAULT_HIDDEN_HUD_IDS;
  const hiddenChanged = hidden.length !== DEFAULT_HIDDEN_HUD_IDS.length || DEFAULT_HIDDEN_HUD_IDS.some((id) => !hidden.includes(id));
  return (
    (cfg.updatedAt ?? 0) > 0 ||
    Object.keys(cfg.scales).length > 0 ||
    Object.keys(cfg.opacities ?? {}).length > 0 ||
    Object.keys(cfg.offsets).length > 0 ||
    !cfg.showFireLeft ||
    (cfg.hudStyle ?? "gold") !== "gold" ||
    (cfg.hudPreset ?? "tactical2") !== "tactical2" ||
    !!cfg.keymapperClean ||
    cfg.aimAssist === false ||
    !!cfg.quickScopeBtn ||
    cfg.soundRadar === false ||
    hiddenChanged ||
    (cfg.joystickMode ?? "fixed") !== "fixed" ||
    !!cfg.autoSprint ||
    (cfg.walkThreshold ?? 0.6) !== 0.6 ||
    cfg.standOnMove === false ||
    (cfg.touchSensitivity ?? 1.0) !== 1.0 ||
    cfg.gyroMode !== "off" ||
    cfg.gyroSensitivity !== 1.2 ||
    cfg.gyroInvertX ||
    cfg.gyroInvertY ||
    cfg.gyroSwapAxes
  );
}

async function pushHudConfigToServer(payload: MobileHudConfig): Promise<boolean> {
  if (!hudSyncTokenBase64 || typeof fetch !== "function") return false;
  try {
    const res = await fetch(hudApiUrl("/api/private/hud-config"), {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${hudSyncTokenBase64}`,
      },
      body: JSON.stringify({
        config: payload,
        updatedAt: payload.updatedAt ?? Date.now(),
      }),
    });
    return res.ok;
  } catch {
    return false;
  }
}

export function buildHudPresetConfig(preset: HudPreset, base: MobileHudConfig): MobileHudConfig {
  const preserved = {
    gyroMode: base.gyroMode,
    gyroSensitivity: base.gyroSensitivity,
    gyroInvertX: base.gyroInvertX,
    gyroInvertY: base.gyroInvertY,
    gyroSwapAxes: base.gyroSwapAxes,
    joystickMode: base.joystickMode ?? "fixed",
    autoSprint: !!base.autoSprint,
    walkThreshold: base.walkThreshold ?? 0.6,
    standOnMove: base.standOnMove !== false,
    touchSensitivity: base.touchSensitivity ?? 1.0,
    aimAssist: base.aimAssist !== false,
    quickScopeBtn: !!base.quickScopeBtn,
    soundRadar: base.soundRadar !== false,
  };
  if (preset === "claw4") {
    return sanitizeConfig({
      ...DEFAULT_MOBILE_HUD_CONFIG,
      ...preserved,
      hudStyle: "gold",
      hudPreset: "claw4",
      scale: 1,
      opacity: 0.85,
      showFireLeft: true,
      keymapperClean: false,
      scales: { "fire-left": 1.25, aim: 1.15, crouch: 1.1 },
      offsets: {
        "fire-left": { x: 24, y: -42 },
        aim: { x: -46, y: -40 },
        crouch: { x: -102, y: -188 },
      },
      hiddenIds: [],
    });
  }
  if (preset === "keymapper") {
    return sanitizeConfig({
      ...DEFAULT_MOBILE_HUD_CONFIG,
      ...preserved,
      hudStyle: "gold",
      hudPreset: "keymapper",
      scale: 1,
      opacity: 0.32,
      showFireLeft: false,
      keymapperClean: true,
      scales: {},
      opacities: {},
      offsets: {},
      hiddenIds: [],
    });
  }
  return sanitizeConfig({
    ...DEFAULT_MOBILE_HUD_CONFIG,
    ...preserved,
    hudStyle: "gold",
    hudPreset: "tactical2",
    scale: 1,
    opacity: 0.88,
    showFireLeft: false,
    keymapperClean: false,
    scales: {},
    opacities: {},
    offsets: {},
    hiddenIds: [],
  });
}

export function setHudSyncToken(token: Uint8Array | string | null): void {
  hudSyncTokenBase64 = tokenToBase64(token);
}

export async function syncMobileHudFromServer(token?: Uint8Array | string): Promise<void> {
  if (token) setHudSyncToken(token);
  if (!hudSyncTokenBase64 || typeof fetch !== "function") return;
  try {
    const res = await fetch(hudApiUrl("/api/private/hud-config"), {
      method: "GET",
      cache: "no-store",
      headers: {
        Authorization: `Bearer ${hudSyncTokenBase64}`,
      },
    });
    if (!res.ok) return;
    const data = (await res.json()) as { ok?: boolean; config?: Partial<MobileHudConfig> | null; updatedAt?: number };
    const local = loadMobileHudConfig();
    const localTs = local.updatedAt ?? 0;
    const serverTs = typeof data.updatedAt === "number" && Number.isFinite(data.updatedAt) ? data.updatedAt : 0;

    if (data.config && typeof data.config === "object" && serverTs > localTs) {
      const merged = sanitizeConfig({ ...data.config, updatedAt: serverTs });
      saveMobileHudConfig(merged, { skipServer: true, preserveTimestamp: true });
      return;
    }
    if (hasCustomHudData(local) && localTs > serverTs) {
      const payload = sanitizeConfig({ ...local, updatedAt: localTs || Date.now() });
      await pushHudConfigToServer(payload);
    }
  } catch {
    // offline or transient failure: keep local copy
  }
}

export function loadMobileHudConfig(): MobileHudConfig {
  let local: MobileHudConfig | null = null;
  try {
    if (typeof window !== "undefined" && window.localStorage) {
      local = parseStoredJson(window.localStorage.getItem(HUD_STORAGE_KEY));
    }
  } catch {
    // ignore storage errors
  }
  if (local) {
    lastSavedConfig = cloneConfig(local);
    return local;
  }

  const fromCookie = parseStoredJson(readCookie(HUD_COOKIE_KEY));
  if (fromCookie) {
    lastSavedConfig = cloneConfig(fromCookie);
    try {
      if (typeof window !== "undefined" && window.localStorage) {
        window.localStorage.setItem(HUD_STORAGE_KEY, JSON.stringify(fromCookie));
      }
    } catch {
      // ignore storage re-hydration errors
    }
    return fromCookie;
  }

  if (lastSavedConfig) {
    return cloneConfig(lastSavedConfig);
  }

  return cloneConfig(DEFAULT_MOBILE_HUD_CONFIG);
}

export interface SaveMobileHudResult {
  ok: boolean;
  savedLocally: boolean;
  error?: string;
}

export function saveMobileHudConfig(
  cfg: MobileHudConfig,
  opts?: { skipServer?: boolean; preserveTimestamp?: boolean },
): SaveMobileHudResult {
  const payload = sanitizeConfig(cfg);
  payload.updatedAt =
    opts?.preserveTimestamp && typeof cfg.updatedAt === "number" && cfg.updatedAt > 0
      ? Math.trunc(cfg.updatedAt)
      : Date.now();

  lastSavedConfig = cloneConfig(payload);
  const serialized = JSON.stringify(payload);
  let savedLocalStorage = false;
  let storageErr = "";

  try {
    if (typeof window !== "undefined" && window.localStorage) {
      window.localStorage.setItem(HUD_STORAGE_KEY, serialized);
      savedLocalStorage = window.localStorage.getItem(HUD_STORAGE_KEY) !== null;
    }
  } catch (err) {
    storageErr = err instanceof Error ? err.message : "localStorage diblokir browser";
  }

  const savedCookie = writeCookie(HUD_COOKIE_KEY, serialized);
  const savedLocally = savedLocalStorage || savedCookie;

  try {
    if (typeof window !== "undefined") {
      window.dispatchEvent(new CustomEvent(HUD_UPDATED_EVENT));
    }
  } catch {
    // ignore event errors
  }

  if (!opts?.skipServer && hudSyncTokenBase64) {
    void pushHudConfigToServer(payload);
  }

  return {
    ok: savedLocally || !!hudSyncTokenBase64,
    savedLocally,
    error: savedLocally || hudSyncTokenBase64 ? undefined : storageErr || "Penyimpanan lokal browser tidak tersedia",
  };
}
