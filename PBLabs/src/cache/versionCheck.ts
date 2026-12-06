// Non-intrusive update check: compares /version.json against __PB_BUILD_ID__ and shows a dismissible
// reload pill in the lobby instead of forcing disruptive reloads mid-session or on tab switch.
import { runMajorCacheEpochCleanup } from "./clearCache.ts";

const RELOAD_BUILD_KEY = "pb.autoReloadBuild";
const RELOAD_AT_KEY = "pb.autoReloadAt";
const CHECK_INTERVAL_MS = 10 * 60_000;
const VISIBILITY_THROTTLE_MS = 2 * 60_000;
const LOOP_GUARD_MS = 30_000;
const BANNER_ID = "pb-version-update-banner";

let installed = false;
let pendingBuildId: string | null = null;
let dismissedBuildId: string | null = null;
let lastCheckAt = 0;
let checking = false;
let inBattleFn: () => boolean = () => false;

// Clean any cache-busting ?_v=... or ?_clear=... query param from the visible address bar after reload.
if (typeof location !== "undefined" && typeof history !== "undefined") {
  try {
    const u = new URL(location.href);
    if (u.searchParams.has("_v") || u.searchParams.has("_clear")) {
      u.searchParams.delete("_v");
      u.searchParams.delete("_clear");
      history.replaceState(history.state, "", u.toString());
    }
  } catch {
    // ignore URL/history errors
  }
}

function removeUpdateBanner(): void {
  if (typeof document === "undefined") return;
  document.getElementById(BANNER_ID)?.remove();
}

function showUpdateBanner(nextBuildId: string): void {
  if (typeof document === "undefined" || inBattleFn() || dismissedBuildId === nextBuildId) return;
  const host = document.body ?? document.documentElement;
  if (!host) return;

  const existing = document.getElementById(BANNER_ID);
  if (existing) {
    if (existing.dataset.buildId === nextBuildId) return;
    existing.remove();
  }

  const bar = document.createElement("div");
  bar.id = BANNER_ID;
  bar.dataset.buildId = nextBuildId;
  bar.style.cssText =
    "position:fixed;left:50%;bottom:14px;transform:translateX(-50%);z-index:2147483000;" +
    "display:flex;align-items:center;gap:10px;padding:7px 12px;border-radius:999px;" +
    "background:rgba(11,18,26,0.94);border:1px solid rgba(34,229,245,0.45);" +
    "box-shadow:0 8px 24px rgba(0,0,0,0.55);color:#f1f5f9;" +
    'font:600 12.5px/1.2 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;pointer-events:auto;';

  const label = document.createElement("span");
  label.textContent = "Pembaruan tersedia";

  const reloadBtn = document.createElement("button");
  reloadBtn.type = "button";
  reloadBtn.textContent = "Muat Ulang";
  reloadBtn.style.cssText =
    "min-height:28px;padding:0 10px;border-radius:999px;border:1px solid #06b6d4;" +
    "background:#0891b2;color:#fff;font:700 12px/1 system-ui,sans-serif;cursor:pointer;white-space:nowrap;";
  reloadBtn.onclick = () => {
    removeUpdateBanner();
    void performReload(nextBuildId);
  };

  const dismissBtn = document.createElement("button");
  dismissBtn.type = "button";
  dismissBtn.textContent = "×";
  dismissBtn.setAttribute("aria-label", "Tutup pemberitahuan pembaruan");
  dismissBtn.style.cssText =
    "min-width:26px;height:26px;padding:0;border-radius:999px;border:1px solid rgba(148,163,184,0.3);" +
    "background:transparent;color:#cbd5e1;font:700 15px/1 system-ui,sans-serif;cursor:pointer;";
  dismissBtn.onclick = () => {
    dismissedBuildId = nextBuildId;
    removeUpdateBanner();
  };

  bar.append(label, reloadBtn, dismissBtn);
  host.appendChild(bar);
}

async function performReload(nextBuildId: string): Promise<void> {
  try {
    const prevBuild = sessionStorage.getItem(RELOAD_BUILD_KEY);
    const prevAt = Number(sessionStorage.getItem(RELOAD_AT_KEY) || "0");
    if (prevBuild === nextBuildId && Date.now() - prevAt < LOOP_GUARD_MS) {
      return;
    }
    sessionStorage.setItem(RELOAD_BUILD_KEY, nextBuildId);
    sessionStorage.setItem(RELOAD_AT_KEY, String(Date.now()));
  } catch {
    // ignore sessionStorage errors
  }

  // Ask SW to check for updates (never clearing downloaded map/asset caches).
  if (typeof navigator !== "undefined" && "serviceWorker" in navigator) {
    try {
      const updateAll = navigator.serviceWorker
        .getRegistrations()
        .then((regs) => Promise.all(regs.map((r) => r.update().catch(() => {}))));
      await Promise.race([updateAll, new Promise((r) => setTimeout(r, 1000))]);
    } catch {
      // ignore SW update errors
    }
  }

  try {
    const u = new URL(location.href);
    u.searchParams.set("_v", nextBuildId);
    location.replace(u.toString());
  } catch {
    location.reload();
  }
}

async function checkNow(): Promise<void> {
  if (checking) return;
  const currentBuild = typeof __PB_BUILD_ID__ === "string" ? __PB_BUILD_ID__ : "";
  if (!currentBuild) return;

  lastCheckAt = Date.now();
  checking = true;
  try {
    const res = await fetch(`/version.json?_=${Date.now()}`, {
      cache: "no-store",
      headers: { "Cache-Control": "no-cache" },
    });
    if (!res.ok) return;
    const data = (await res.json()) as { buildId?: unknown };
    const nextBuild = typeof data?.buildId === "string" ? data.buildId.trim() : "";
    if (!nextBuild || nextBuild === currentBuild) return;

    pendingBuildId = nextBuild;
    if (inBattleFn()) {
      removeUpdateBanner();
      return;
    }
    if (dismissedBuildId !== nextBuild) {
      showUpdateBanner(nextBuild);
    }
  } catch {
    // network error / offline: skip silently
  } finally {
    checking = false;
  }
}

export function installVersionAutoReload(isInBattle: () => boolean): void {
  inBattleFn = isInBattle;
  if (installed) return;
  if (!import.meta.env.PROD || typeof __PB_BUILD_ID__ !== "string" || !__PB_BUILD_ID__) return;
  installed = true;

  void runMajorCacheEpochCleanup();
  void checkNow();
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") {
      if (inBattleFn()) {
        removeUpdateBanner();
        return;
      }
      if (Date.now() - lastCheckAt >= VISIBILITY_THROTTLE_MS) {
        void checkNow();
      }
    }
  });
  window.addEventListener("pageshow", (e) => {
    if (e.persisted && Date.now() - lastCheckAt >= VISIBILITY_THROTTLE_MS) {
      void checkNow();
    }
  });
  window.setInterval(() => void checkNow(), CHECK_INTERVAL_MS);
}

export function flushPendingVersionReload(): void {
  if (!import.meta.env.PROD || typeof __PB_BUILD_ID__ !== "string" || !__PB_BUILD_ID__) return;
  if (pendingBuildId && !inBattleFn() && dismissedBuildId !== pendingBuildId) {
    showUpdateBanner(pendingBuildId);
  }
}
