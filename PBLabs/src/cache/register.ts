// Production caches downloaded map packs and can also cache assets from a configured asset store.
import { startCacheGuard } from "./cacheProbe.ts";

const WARNED = "pb-cache-warned";

export function isNativeAppCache(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof (window as unknown as { PbNative?: { getVersion?: () => string } }).PbNative?.getVersion === "function"
  );
}

export function swScriptUrl(): string {
  const base = (import.meta as { env?: Record<string, string | undefined> }).env?.VITE_ASSET_BASE;
  const url = new URL("/sw.js?packs=3&v=8", location.href);
  if (base) url.searchParams.set("base", new URL(base, location.href).origin);
  return url.toString();
}

export async function ensureAssetPackServiceWorker(timeoutMs = 4500): Promise<ServiceWorkerRegistration | null> {
  if (isNativeAppCache() || typeof navigator === "undefined" || !("serviceWorker" in navigator)) return null;
  try {
    let reg = await navigator.serviceWorker.getRegistration();
    const hasPacks = (sw: ServiceWorker | null | undefined) => {
      if (!sw?.scriptURL) return false;
      try { return new URL(sw.scriptURL).searchParams.get("packs") === "3"; } catch { return false; }
    };
    if (!reg || (!hasPacks(reg.active) && !hasPacks(reg.waiting) && !hasPacks(reg.installing))) {
      reg = await navigator.serviceWorker.register(swScriptUrl(), { updateViaCache: "none" });
    } else if (!hasPacks(reg.active)) {
      await reg.update().catch(() => {});
    }
    if (reg.active && hasPacks(reg.active)) return reg;

    const pending = reg.installing ?? reg.waiting;
    if (pending) {
      await Promise.race([
        new Promise<void>((resolve) => {
          const onState = () => {
            if (pending.state === "activated" || pending.state === "redundant") {
              pending.removeEventListener("statechange", onState);
              resolve();
            }
          };
          pending.addEventListener("statechange", onState);
          if (pending.state === "activated" || pending.state === "redundant") onState();
        }),
        navigator.serviceWorker.ready.then(() => undefined),
        new Promise<void>((resolve) => setTimeout(resolve, timeoutMs)),
      ]);
    } else {
      await Promise.race([
        navigator.serviceWorker.ready.then(() => undefined),
        new Promise<void>((resolve) => setTimeout(resolve, timeoutMs)),
      ]);
    }

    const fresh = await navigator.serviceWorker.getRegistration();
    if (fresh?.active && hasPacks(fresh.active)) return fresh;
    return reg.active && hasPacks(reg.active) ? reg : null;
  } catch {
    return null;
  }
}

export function installAssetCache(): void {
  if (!import.meta.env.PROD || !("serviceWorker" in navigator)) return;
  if (isNativeAppCache()) {
    // Inside Android APK, AssetDiskCache.kt is the single native cache; remove any legacy SW to avoid double disk I/O & IPC hops.
    void navigator.serviceWorker.getRegistrations().then((regs) => {
      for (const r of regs) void r.unregister();
    }).catch(() => {});
    return;
  }
  navigator.serviceWorker.register(swScriptUrl(), { updateViaCache: "none" }).catch((e) => console.warn("[cache] service worker failed:", e));
  // persist(): Chrome decides alone; Firefox asks the player, so wait for the first click
  addEventListener("pointerdown", () => { void navigator.storage?.persist?.().catch(() => false); }, { once: true });
  const base = import.meta.env.VITE_ASSET_BASE;
  if (!base) return;
  let warned = false;
  try { warned = sessionStorage.getItem(WARNED) === "1"; } catch { /* storage blocked */ }
  if (warned) return;
  startCacheGuard((reasons) => {
    console.warn("[cache] browser does not keep the assets:", reasons.join(", "));
    try { sessionStorage.setItem(WARNED, "1"); } catch { /* storage blocked */ }
    void import("../game/cacheNotice.ts").then((m) => m.showCacheNotice(document.getElementById("app") ?? document.body));
  });
}
