// Full cache wipe + automatic major-version cache migration (web CacheStorage, Service Worker, and Android PbNative disk cache).

export const CACHE_EPOCH = "2.14.0";
const EPOCH_KEY = "pb.cacheEpoch";

interface PbNativeCacheApi {
  getVersion?: () => string;
  getCacheInfo?: () => string;
  clearCache?: () => boolean;
}

function getPbNative(): PbNativeCacheApi | undefined {
  if (typeof window === "undefined") return undefined;
  return (window as unknown as { PbNative?: PbNativeCacheApi }).PbNative;
}

export function formatCacheBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 MB";
  if (bytes >= 1e9) return `${(bytes / 1e9).toLocaleString("id-ID", { maximumFractionDigits: 2 })} GB`;
  if (bytes >= 1e6) return `${(bytes / 1e6).toLocaleString("id-ID", { maximumFractionDigits: 1 })} MB`;
  return `${Math.max(1, Math.round(bytes / 1e3)).toLocaleString("id-ID")} KB`;
}

export async function getCacheUsageSummary(): Promise<{ bytes: number; label: string; nativeFiles?: number }> {
  let bytes = 0;
  let nativeFiles: number | undefined;
  try {
    const raw = getPbNative()?.getCacheInfo?.();
    if (raw) {
      const info = JSON.parse(raw) as { files?: unknown; bytes?: unknown };
      if (typeof info.bytes === "number" && Number.isFinite(info.bytes)) bytes += Math.max(0, info.bytes);
      if (typeof info.files === "number" && Number.isFinite(info.files)) nativeFiles = info.files;
    }
  } catch {
    // ignore native bridge read error
  }
  try {
    const est = await navigator.storage?.estimate?.();
    if (typeof est?.usage === "number" && Number.isFinite(est.usage)) {
      bytes = Math.max(bytes, est.usage);
    }
  } catch {
    // ignore storage estimate error
  }
  return {
    bytes,
    label: formatCacheBytes(bytes),
    nativeFiles,
  };
}

/** Delete all Web CacheStorage buckets, unregister all Service Workers, clear Android disk cache, and hard-reload.
 *  User account login & HUD configs (`pb.hud.config*`, `pb.settings*`) are preserved in localStorage / server DB. */
export async function clearAllCachesAndReload(): Promise<void> {
  if (typeof caches !== "undefined") {
    try {
      const keys = await caches.keys();
      await Promise.all(keys.map((k) => caches.delete(k).catch(() => false)));
    } catch {
      // ignore CacheStorage error
    }
  }

  if (typeof navigator !== "undefined" && "serviceWorker" in navigator) {
    try {
      const regs = await navigator.serviceWorker.getRegistrations();
      await Promise.all(regs.map((r) => r.unregister().catch(() => false)));
    } catch {
      // ignore ServiceWorker unregister error
    }
  }

  try {
    getPbNative()?.clearCache?.();
  } catch {
    // ignore native bridge clear error
  }

  try {
    sessionStorage.removeItem("pb.autoReloadBuild");
    sessionStorage.removeItem("pb.autoReloadAt");
    sessionStorage.removeItem("pb-cache-warned");
  } catch {
    // ignore sessionStorage error
  }

  try {
    localStorage.setItem(EPOCH_KEY, CACHE_EPOCH);
  } catch {
    // ignore localStorage error
  }

  if (typeof location !== "undefined") {
    try {
      const u = new URL(location.href);
      u.searchParams.delete("_v");
      u.searchParams.set("_clear", String(Date.now()));
      location.replace(u.toString());
    } catch {
      location.reload();
    }
  }
}

/** One-time automatic cleanup of obsolete legacy v1.x caches without wiping active APK/pack assets. */
export async function runMajorCacheEpochCleanup(): Promise<void> {
  if (typeof localStorage === "undefined") return;
  try {
    if (localStorage.getItem(EPOCH_KEY) === CACHE_EPOCH) return;
  } catch {
    return;
  }

  if (typeof caches !== "undefined") {
    try {
      const keys = await caches.keys();
      await Promise.all(
        keys
          .filter(
            (k) =>
              k === "pb-full-assets-v1" ||
              k === "pb-map-packs-v1" ||
              (k.startsWith("pb-runtime-assets-") && k !== "pb-runtime-assets-v9") ||
              (k.startsWith("pb-assets-") && k !== "pb-assets-v3"),
          )
          .map((k) => caches.delete(k).catch(() => false)),
      );
    } catch {
      // ignore cache migration error
    }
  }

  try {
    localStorage.setItem(EPOCH_KEY, CACHE_EPOCH);
  } catch {
    // ignore localStorage error
  }
}
