// Persistent browser device identifier for device-ban enforcement.
// Stored in both localStorage and a 1-year cookie + deterministic browser traits hash.

const STORAGE_KEY = "pb.deviceId";
const COOKIE_KEY = "pb_did";
let cachedDeviceId = "";

function fnv1aHex(input: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return (h >>> 0).toString(16).padStart(8, "0");
}

function browserTraitHash(): string {
  try {
    const nav = typeof navigator !== "undefined" ? navigator : null;
    const scr = typeof screen !== "undefined" ? screen : null;
    const tz = typeof Intl !== "undefined" ? Intl.DateTimeFormat().resolvedOptions().timeZone || "" : "";
    const raw = [
      nav?.userAgent ?? "",
      nav?.platform ?? "",
      String(nav?.hardwareConcurrency ?? 0),
      `${scr?.width ?? 0}x${scr?.height ?? 0}x${scr?.colorDepth ?? 0}`,
      tz,
    ].join("|");
    return fnv1aHex(raw);
  } catch {
    return "00000000";
  }
}

function randomHex(bytes = 8): string {
  try {
    const buf = new Uint8Array(bytes);
    crypto.getRandomValues(buf);
    return Array.from(buf, (b) => b.toString(16).padStart(2, "0")).join("");
  } catch {
    return Math.random().toString(16).slice(2, 18).padEnd(16, "0");
  }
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

function writeCookie(name: string, val: string): void {
  try {
    if (typeof document === "undefined") return;
    document.cookie = `${name}=${encodeURIComponent(val)}; max-age=31536000; path=/; SameSite=Lax`;
  } catch {
    // ignore cookie errors
  }
}

export function getDeviceId(): string {
  if (cachedDeviceId) return cachedDeviceId;
  let id = "";
  try {
    if (typeof localStorage !== "undefined") {
      id = (localStorage.getItem(STORAGE_KEY) ?? "").trim();
    }
  } catch {
    // ignore storage errors
  }
  if (!id) {
    id = readCookie(COOKIE_KEY).trim();
  }
  if (!/^web-[a-f0-9]{12,24}-[a-f0-9]{8}$/i.test(id)) {
    id = `web-${randomHex(8)}-${browserTraitHash()}`;
  }
  try {
    if (typeof localStorage !== "undefined") localStorage.setItem(STORAGE_KEY, id);
  } catch {
    // ignore
  }
  writeCookie(COOKIE_KEY, id);
  cachedDeviceId = id;
  return id;
}
