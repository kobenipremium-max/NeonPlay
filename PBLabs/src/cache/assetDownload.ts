import { clearAllCachesAndReload, formatCacheBytes, getCacheUsageSummary } from "./clearCache.ts";
import { ensureAssetPackServiceWorker, isNativeAppCache } from "./register.ts";

interface AssetBlock {
  file: string;
  bytes: number;
  transferBytes: number;
  count: number;
}

interface AssetPack {
  id: string;
  name: string;
  description: string;
  recommended: boolean;
  version: string;
  bytes: number;
  count: number;
  chunks: AssetBlock[];
}

interface AssetIndexV2 {
  format: 2;
  version: string;
  bytes: number;
  count: number;
  packs: AssetPack[];
}

export const STANDARD_PACK_IDS = ["core", "ui-full", "maps-popular"] as const;
const STANDARD_SET = new Set<string>(STANDARD_PACK_IDS);

export interface AssetDownloadOptions {
  requiredStandard?: boolean;
  onStandardComplete?: () => void;
}

export interface StandardAssetsStatus {
  ready: boolean;
  missingBytes: number;
  totalBytes: number;
  available: boolean;
}

const CACHE = "pb-asset-packs-v2"; // Read by public/sw.js and native APK fetch bridge in src/assetMap.ts.
const ASSET_BASE = ((import.meta.env.VITE_ASSET_BASE as string | undefined) ?? "").replace(/\/+$/, "");
const ROOT = ASSET_BASE ? `${ASSET_BASE}/asset-packs/` : "/asset-packs/";
const PACK_REVISION = "x-pb-asset-pack-version";
const MIME: Record<string, string> = {
  bin: "application/octet-stream",
  dds: "application/octet-stream",
  ktx2: "image/ktx2",
  glb: "model/gltf-binary",
  png: "image/png",
  jpg: "image/jpeg",
  ico: "image/x-icon",
  json: "application/json",
  ogg: "audio/ogg",
  wav: "audio/wav",
  ttf: "font/ttf",
  webp: "image/webp",
  mp3: "audio/mpeg",
};

const STYLES = `
.pbpack-dialog:not([open]){display:none;}
.pbpack-dialog{width:min(720px,95vw);max-height:88vh;display:flex;flex-direction:column;padding:0;border:1px solid rgba(34,211,238,0.35);border-radius:12px;background:#0d141d;color:#f1f5f9;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;box-shadow:0 24px 64px rgba(0,0,0,0.78);overflow:hidden;}
.pbpack-dialog::backdrop{background:rgba(4,7,11,0.78);backdrop-filter:blur(4px);}
.pbpack-head{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:14px 18px;background:#080d14;border-bottom:1px solid rgba(255,255,255,0.08);}
.pbpack-title{font-size:18px;font-weight:800;color:#fff;}
.pbpack-body{padding:14px 18px;overflow-y:auto;flex:1;display:flex;flex-direction:column;gap:12px;}
.pbpack-summary{background:#121b27;border:1px solid rgba(255,255,255,0.08);border-radius:10px;padding:12px 14px;display:flex;flex-direction:column;gap:4px;}
.pbpack-summary-main{font-size:15px;font-weight:700;color:#f8fafc;}
.pbpack-summary-sub{font-size:14px;color:#cbd5e1;line-height:1.5;}
.pbpack-summary-native{font-size:13px;color:#67e8f9;line-height:1.4;margin-top:4px;font-weight:600;}
.pbpack-list{display:flex;flex-direction:column;gap:10px;}
.pbpack-card{background:#131c28;border:1px solid rgba(255,255,255,0.1);border-radius:10px;padding:14px;display:flex;flex-direction:column;gap:8px;}
.pbpack-card.recommended{border-color:rgba(34,211,238,0.4);}
.pbpack-card-top{display:flex;align-items:flex-start;justify-content:space-between;gap:12px;flex-wrap:wrap;}
.pbpack-card-info{min-width:0;flex:1 1 260px;}
.pbpack-name-row{display:flex;align-items:center;gap:8px;flex-wrap:wrap;}
.pbpack-name{font-size:15.5px;font-weight:800;color:#fff;}
.pbpack-badge{font-size:12px;font-weight:700;padding:2px 8px;border-radius:999px;line-height:1.4;white-space:nowrap;background:rgba(148,163,184,0.16);color:#cbd5e1;border:1px solid rgba(148,163,184,0.3);}
.pbpack-badge.rec{background:rgba(34,211,238,0.16);color:#67e8f9;border:1px solid rgba(34,211,238,0.45);}
.pbpack-badge.ok{background:rgba(34,197,94,0.16);color:#86efac;border:1px solid rgba(74,222,128,0.45);}
.pbpack-badge.part{background:rgba(245,158,11,0.18);color:#fcd34d;border:1px solid rgba(245,158,11,0.45);}
.pbpack-desc{font-size:14px;color:#cbd5e1;line-height:1.45;margin-top:4px;}
.pbpack-meta{font-size:13.5px;color:#94a3b8;margin-top:4px;font-weight:600;}
.pbpack-actions{display:flex;align-items:center;gap:8px;flex-wrap:wrap;}
.pbpack-btn{min-height:44px;padding:0 16px;border-radius:8px;border:1px solid rgba(255,255,255,0.16);background:#1b2636;color:#f1f5f9;font-size:14px;font-weight:700;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;white-space:nowrap;}
.pbpack-btn:hover:not(:disabled){background:#243347;border-color:rgba(34,211,238,0.5);}
.pbpack-btn.primary{background:#0891b2;border-color:#06b6d4;color:#fff;}
.pbpack-btn.primary:hover:not(:disabled){background:#06b6d4;}
.pbpack-btn.danger{background:rgba(239,68,68,0.14);border-color:rgba(248,113,113,0.45);color:#fca5a5;}
.pbpack-btn.danger:hover:not(:disabled){background:rgba(239,68,68,0.28);color:#fff;}
.pbpack-btn:disabled{opacity:0.5;cursor:not-allowed;}
.pbpack-progress{width:100%;height:8px;accent-color:#22d3ee;display:none;}
.pbpack-progress.show{display:block;}
.pbpack-pack-status{font-size:13.5px;color:#67e8f9;font-weight:600;min-height:1em;}
.pbpack-status{font-size:14px;color:#e2e8f0;min-height:1.2em;font-weight:600;}
.pbpack-status.err{color:#fca5a5;}
.pbpack-status.ok{color:#86efac;}
.pbpack-foot{display:flex;align-items:center;justify-content:space-between;gap:10px;padding:12px 18px;background:#080d14;border-top:1px solid rgba(255,255,255,0.08);flex-wrap:wrap;}
`;

function ensureStyles(): void {
  if (typeof document === "undefined" || document.getElementById("pbpack-css")) return;
  const st = document.createElement("style");
  st.id = "pbpack-css";
  st.textContent = STYLES;
  document.head.appendChild(st);
}

const marker = (block: AssetBlock, version: string) => `${ROOT}${block.file}?saved=${version}`;
const packFilesMetaUrl = (packId: string) => `${ROOT}pack-files/${encodeURIComponent(packId)}.json`;
const fullPath = (path: string) =>
  (ASSET_BASE ? `${ASSET_BASE}/assets/` : "/assets/") + path.split("/").map(encodeURIComponent).join("/");

function parseEntries(bytes: Uint8Array, block: AssetBlock): [string, number][] {
  const list: unknown = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes));
  if (!Array.isArray(list) || list.length !== block.count) throw new Error("Jumlah file aset tidak cocok.");
  let size = 0;
  for (const entry of list) {
    if (
      !Array.isArray(entry) ||
      entry.length !== 2 ||
      typeof entry[0] !== "string" ||
      /[\\\x00-\x1f]/.test(entry[0]) ||
      entry[0].split("/").some((s: string) => !s || s === "." || s === "..") ||
      !Number.isSafeInteger(entry[1]) ||
      entry[1] < 0 ||
      entry[1] > block.bytes
    ) {
      throw new Error("Entri paket aset tidak valid.");
    }
    size += entry[1];
  }
  if (size !== block.bytes || size + bytes.byteLength + 4 !== block.transferBytes) {
    throw new Error("Ukuran paket aset tidak sesuai.");
  }
  return list as [string, number][];
}

async function downloadBlock(
  cache: Cache,
  block: AssetBlock,
  version: string,
  signal: AbortSignal,
  onBytes: (bytes: number) => void,
): Promise<string[]> {
  const response = await fetch(ROOT + block.file, { signal });
  if (!response.ok || !response.body) throw new Error(`Gagal mengunduh blok ${block.file}`);
  const reader = response.body.getReader();
  let buffered: Uint8Array = new Uint8Array(0);
  let offset = 0;
  async function read(size: number): Promise<Uint8Array<ArrayBuffer>> {
    const out = new Uint8Array(size);
    let done = 0;
    while (done < size) {
      signal.throwIfAborted();
      if (offset === buffered.length) {
        const next = await reader.read();
        if (next.done) throw new Error("Unduhan blok aset terputus.");
        buffered = next.value;
        offset = 0;
      }
      const copy = Math.min(size - done, buffered.length - offset);
      out.set(buffered.subarray(offset, offset + copy), done);
      offset += copy;
      done += copy;
    }
    return out;
  }
  const urls: string[] = [];
  try {
    const prefix = await read(4);
    const headerSize = new DataView(prefix.buffer).getUint32(0, true);
    if (!headerSize || headerSize > 4 * 1024 * 1024) throw new Error("Header blok aset tidak valid.");
    const entries = parseEntries(await read(headerSize), block);
    let stored = 0;
    for (const [path, size] of entries) {
      const data = await read(size);
      signal.throwIfAborted();
      const url = fullPath(path);
      urls.push(url);
      const ext = path.slice(path.lastIndexOf(".") + 1).toLowerCase();
      const type = MIME[ext] ?? "application/octet-stream";
      const hit = await cache.match(url);
      if (hit?.headers.get(PACK_REVISION) !== version) {
        await cache.put(
          url,
          new Response(data, {
            headers: {
              "content-type": type,
              "content-length": String(size),
              [PACK_REVISION]: version,
            },
          }),
        );
      }
      stored += size;
      onBytes(stored);
    }
    if (offset !== buffered.length || !(await reader.read()).done) {
      throw new Error("Data blok aset berlebih.");
    }
    await cache.put(marker(block, version), new Response(JSON.stringify(urls), {
      headers: { "content-type": "application/json" },
    }));
    return urls;
  } finally {
    await reader.cancel().catch(() => {});
    reader.releaseLock();
  }
}

function isValidBlock(block: AssetBlock): boolean {
  return (
    /^[a-z0-9-]+-[a-f0-9]{24}\.pbpack$/.test(block.file) &&
    Number.isSafeInteger(block.transferBytes) &&
    Number.isSafeInteger(block.bytes) &&
    Number.isSafeInteger(block.count) &&
    block.bytes > 0 &&
    block.transferBytes > block.bytes &&
    block.count > 0
  );
}

async function downloadIndex(signal: AbortSignal): Promise<AssetIndexV2> {
  const res = await fetch(ROOT + "index.json", { cache: "no-cache", signal });
  if (!res.ok) throw new Error("Daftar paket aset gagal dimuat.");
  const raw = (await res.json()) as Partial<AssetIndexV2>;
  if (raw.format !== 2 || !/^[a-f0-9]{24}$/.test(raw.version ?? "") || !Array.isArray(raw.packs) || !raw.packs.length) {
    throw new Error("Format paket aset server sedang diperbarui. Coba lagi sebentar lagi.");
  }
  for (const pack of raw.packs) {
    if (
      typeof pack.id !== "string" ||
      !/^[a-z0-9-]+$/.test(pack.id) ||
      typeof pack.name !== "string" ||
      !/^[a-f0-9]{24}$/.test(pack.version) ||
      !Array.isArray(pack.chunks) ||
      !pack.chunks.length ||
      pack.chunks.some((b) => !isValidBlock(b)) ||
      pack.bytes !== pack.chunks.reduce((sum, b) => sum + b.bytes, 0) ||
      pack.count !== pack.chunks.reduce((sum, b) => sum + b.count, 0)
    ) {
      throw new Error("Daftar paket aset tidak valid.");
    }
  }
  const index = raw as AssetIndexV2;
  if (
    index.bytes !== index.packs.reduce((s, p) => s + p.bytes, 0) ||
    index.count !== index.packs.reduce((s, p) => s + p.count, 0)
  ) {
    throw new Error("Total ukuran paket aset tidak sesuai.");
  }
  return index;
}

export function openAssetDownload(host: HTMLElement, opts?: AssetDownloadOptions): () => void {
  ensureStyles();
  const requiredStandard = Boolean(opts?.requiredStandard);
  let canBypass = !requiredStandard;
  let standardCompleted = false;
  const lifetime = new AbortController();
  let activeAbort: AbortController | null = null;
  let busyPackId: string | null = null;

  const dialog = document.createElement("dialog");
  dialog.className = "pbpack-dialog";
  dialog.setAttribute("aria-labelledby", "pbpack-title");
  dialog.innerHTML = `
    <header class="pbpack-head">
      <strong id="pbpack-title" class="pbpack-title">${requiredStandard ? "Unduh Aset Standar Wajib" : "Manajer Aset &amp; Cache"}</strong>
      <button type="button" class="pbpack-btn" id="pbpack-close"${requiredStandard ? ' style="display:none;"' : ""}>Tutup</button>
    </header>
    <div class="pbpack-body">
      <div class="pbpack-summary">
        <div class="pbpack-summary-main" id="pbpack-summary-main">Memeriksa daftar paket aset…</div>
        <div class="pbpack-summary-sub">${
          requiredStandard
            ? "Agar Toko, preview senjata, dan arena berjalan lancar tanpa nge-frame, unduh <strong>Aset Standar Wajib (~235 MB)</strong> terlebih dahulu. Paket penuh (2,2 GB) bersifat opsional dan bisa diunduh kapan saja."
            : "Unduh <strong>Aset Standar Wajib (~235 MB)</strong> agar Toko, ikon, HUD &amp; map favorit lancar tanpa nge-frame. Paket opsional lainnya (model senjata lengkap &amp; map tambahan) bisa diunduh kapan saja."
        }</div>
        <div class="pbpack-summary-native" id="pbpack-summary-native" style="display:none;"></div>
        <label style="display:inline-flex;align-items:center;gap:8px;margin-top:8px;font-size:13.5px;font-weight:700;color:#e2e8f0;cursor:pointer;min-height:36px;">
          <input type="checkbox" id="pbpack-wifi-only" style="width:18px;height:18px;accent-color:#06b6d4;cursor:pointer;" />
          <span>Hanya Unduh via Wi-Fi (Hemat Kuota)</span>
        </label>
      </div>
      <div class="pbpack-list" id="pbpack-list"></div>
      <p class="pbpack-status" id="pbpack-status" role="status"></p>
    </div>
    <footer class="pbpack-foot">
      <button type="button" class="pbpack-btn danger" id="pbpack-clear-all">Bersihkan Cache Total</button>
      <div style="display:flex;gap:8px;flex-wrap:wrap;justify-content:flex-end;">
        <button type="button" class="pbpack-btn" id="pbpack-reload" style="display:none;">Muat Ulang Halaman</button>
        <button type="button" class="pbpack-btn" id="pbpack-bypass" style="display:none;">Lanjut Tanpa Unduh (Bisa Lag)</button>
        <button type="button" class="pbpack-btn" id="pbpack-all" disabled>Download Semua</button>
        <button type="button" class="pbpack-btn primary" id="pbpack-std" style="display:none;" disabled>Download Aset Standar</button>
      </div>
    </footer>`;

  const closeBtn = dialog.querySelector<HTMLButtonElement>("#pbpack-close")!;
  const summaryMainEl = dialog.querySelector<HTMLElement>("#pbpack-summary-main")!;
  const summaryNativeEl = dialog.querySelector<HTMLElement>("#pbpack-summary-native")!;
  const wifiOnlyChk = dialog.querySelector<HTMLInputElement>("#pbpack-wifi-only")!;
  const WIFI_ONLY_KEY = "pb.assets.wifiOnly";
  let wifiOnly = true;
  try {
    const savedWifi = localStorage.getItem(WIFI_ONLY_KEY);
    wifiOnly = savedWifi === null ? true : savedWifi !== "0";
  } catch { wifiOnly = true; }
  wifiOnlyChk.checked = wifiOnly;
  wifiOnlyChk.onchange = () => {
    wifiOnly = wifiOnlyChk.checked;
    try { localStorage.setItem(WIFI_ONLY_KEY, wifiOnly ? "1" : "0"); } catch { /* ignore */ }
  };
  const listEl = dialog.querySelector<HTMLElement>("#pbpack-list")!;
  const statusEl = dialog.querySelector<HTMLElement>("#pbpack-status")!;
  const clearAllBtn = dialog.querySelector<HTMLButtonElement>("#pbpack-clear-all")!;
  const reloadBtn = dialog.querySelector<HTMLButtonElement>("#pbpack-reload")!;
  const bypassBtn = dialog.querySelector<HTMLButtonElement>("#pbpack-bypass")!;
  const downloadAllBtn = dialog.querySelector<HTMLButtonElement>("#pbpack-all")!;
  const downloadStdBtn = dialog.querySelector<HTMLButtonElement>("#pbpack-std")!;

  const close = () => {
    activeAbort?.abort();
    lifetime.abort();
    if (dialog.open) dialog.close();
    dialog.remove();
  };
  closeBtn.onclick = () => {
    if (requiredStandard && !canBypass) return;
    close();
  };
  bypassBtn.onclick = () => {
    if (!canBypass) return;
    close();
  };
  dialog.addEventListener("cancel", (e) => {
    if (requiredStandard && !canBypass) e.preventDefault();
  });
  dialog.addEventListener("close", close, { once: true });
  host.append(dialog);
  dialog.showModal();

  reloadBtn.onclick = () => location.reload();

  let clearConfirm = false;
  let clearTimer: number | undefined;
  clearAllBtn.onclick = () => {
    if (!clearConfirm) {
      clearConfirm = true;
      clearAllBtn.textContent = "Konfirmasi Hapus & Muat Ulang";
      clearTimer = window.setTimeout(() => {
        clearConfirm = false;
        if (clearAllBtn.isConnected) clearAllBtn.textContent = "Bersihkan Cache Total";
      }, 5000);
      return;
    }
    if (clearTimer) clearTimeout(clearTimer);
    activeAbort?.abort();
    clearAllBtn.disabled = true;
    clearAllBtn.textContent = "Membersihkan cache…";
    void clearAllCachesAndReload();
  };

  const setGlobalStatus = (text: string, tone: "normal" | "err" | "ok" = "normal") => {
    statusEl.textContent = text;
    statusEl.className = tone === "err" ? "pbpack-status err" : tone === "ok" ? "pbpack-status ok" : "pbpack-status";
  };

  const enableEscapeHatch = () => {
    if (!requiredStandard) return;
    canBypass = true;
    closeBtn.style.display = "inline-flex";
    bypassBtn.style.display = "inline-flex";
  };

  void (async () => {
    const nativeApk = isNativeAppCache();
    if (nativeApk) {
      void getCacheUsageSummary()
        .then((usage) => {
          if (lifetime.signal.aborted) return;
          const filesText = typeof usage.nativeFiles === "number" ? `${usage.nativeFiles.toLocaleString("id-ID")} file` : "aktif";
          summaryNativeEl.textContent = `Cache Disk Native Android: ${usage.label} (${filesText}) aktif di samping paket aset di bawah.`;
          summaryNativeEl.style.display = "block";
        })
        .catch(() => {});
    }

    if (typeof caches === "undefined") {
      reloadBtn.style.display = "inline-flex";
      summaryMainEl.textContent = "Penyimpanan cache browser tidak tersedia";
      enableEscapeHatch();
      throw new Error("Browser saat ini memblokir CacheStorage (mis. mode privat ketat).");
    }

    if (!nativeApk) {
      const registration = await ensureAssetPackServiceWorker(4500);
      if (registration?.active) {
        try { (navigator.serviceWorker.controller ?? registration.active).postMessage("pb-asset-packs-opened"); } catch { /* ignore */ }
      } else {
        reloadBtn.style.display = "inline-flex";
        setGlobalStatus("Cache langsung aktif (Service Worker belum mengontrol tab ini; klik Muat Ulang Halaman jika perlu).");
      }
    }

    const index = await downloadIndex(lifetime.signal);
    const cache = await caches.open(CACHE);

    interface PackUiState {
      pack: AssetPack;
      isStandard: boolean;
      complete: number[];
      saved: number;
      card: HTMLElement;
      badge: HTMLElement;
      dlBtn: HTMLButtonElement;
      delBtn: HTMLButtonElement;
      prog: HTMLProgressElement;
      pStatus: HTMLElement;
    }

    const states: PackUiState[] = [];

    const refreshPackState = async (pack: AssetPack): Promise<{ complete: number[]; saved: number }> => {
      const complete = await Promise.all(
        pack.chunks.map(async (b) => ((await cache.match(marker(b, pack.version))) ? b.bytes : 0)),
      );
      const saved = complete.reduce((s, n) => s + n, 0);
      return { complete, saved };
    };

    const renderSummaryAndButtons = () => {
      const totalSaved = states.reduce((s, st) => s + st.saved, 0);
      const stdStates = states.filter((st) => st.isStandard);
      const stdTotalBytes = stdStates.reduce((s, st) => s + st.pack.bytes, 0);
      const stdSavedBytes = stdStates.reduce((s, st) => s + st.saved, 0);
      const stdMissingBytes = Math.max(0, stdTotalBytes - stdSavedBytes);
      const stdDone = stdMissingBytes === 0;

      summaryMainEl.textContent =
        `Standar Wajib: ${formatCacheBytes(stdSavedBytes)} / ${formatCacheBytes(stdTotalBytes)} · ` +
        `Total Semua: ${formatCacheBytes(totalSaved)} / ${formatCacheBytes(index.bytes)}`;

      for (const st of states) {
        const done = st.saved === st.pack.bytes;
        const partial = st.saved > 0 && !done;
        st.prog.max = st.pack.bytes;
        st.prog.value = st.saved;
        st.prog.className = partial || busyPackId === st.pack.id ? "pbpack-progress show" : "pbpack-progress";

        if (done) {
          st.badge.textContent = "✓ Tersimpan";
          st.badge.className = "pbpack-badge ok";
          st.dlBtn.textContent = "Tersimpan";
          st.dlBtn.disabled = true;
        } else if (partial) {
          st.badge.textContent = st.isStandard ? "Wajib • Sebagian" : "Sebagian";
          st.badge.className = "pbpack-badge part";
          st.dlBtn.textContent = busyPackId === st.pack.id ? "Mengunduh…" : "Lanjutkan";
          st.dlBtn.disabled = busyPackId !== null;
        } else {
          st.badge.textContent = st.isStandard ? "Wajib • Standar" : "Opsional";
          st.badge.className = st.isStandard ? "pbpack-badge rec" : "pbpack-badge";
          st.dlBtn.textContent = busyPackId === st.pack.id ? "Mengunduh…" : "Download";
          st.dlBtn.disabled = busyPackId !== null;
        }

        st.delBtn.style.display = st.saved > 0 ? "inline-flex" : "none";
        st.delBtn.disabled = busyPackId !== null || (requiredStandard && st.isStandard && !canBypass);
      }

      if (busyPackId !== null) {
        downloadStdBtn.style.display = "none";
        downloadAllBtn.textContent = "Hentikan Unduhan";
        downloadAllBtn.className = "pbpack-btn danger";
        downloadAllBtn.disabled = false;
      } else {
        if (!stdDone) {
          downloadStdBtn.style.display = "inline-flex";
          downloadStdBtn.textContent = stdSavedBytes > 0
            ? `Lanjutkan Standar (${formatCacheBytes(stdMissingBytes)})`
            : `Download Aset Standar (~${formatCacheBytes(stdTotalBytes)})`;
          downloadStdBtn.className = "pbpack-btn primary";
          downloadStdBtn.disabled = false;
          downloadAllBtn.className = "pbpack-btn";
          downloadAllBtn.textContent = totalSaved > 0 ? "Lanjutkan Semua (Opsional)" : "Download Semua (Opsional)";
          downloadAllBtn.disabled = false;
        } else {
          downloadStdBtn.style.display = "none";
          if (totalSaved >= index.bytes) {
            downloadAllBtn.textContent = "Semua Tersimpan";
            downloadAllBtn.className = "pbpack-btn";
            downloadAllBtn.disabled = true;
          } else {
            downloadAllBtn.textContent = totalSaved > 0 ? "Lanjutkan Semua" : "Download Semua (Opsional)";
            downloadAllBtn.className = "pbpack-btn primary";
            downloadAllBtn.disabled = false;
          }
          if (requiredStandard && !standardCompleted) {
            standardCompleted = true;
            canBypass = true;
            closeBtn.style.display = "inline-flex";
            setGlobalStatus("Aset standar selesai diunduh! Memasuki lobi…", "ok");
            opts?.onStandardComplete?.();
            window.setTimeout(() => {
              if (!lifetime.signal.aborted && dialog.open) close();
            }, 450);
          }
        }
      }
    };

    const runDownloadPacks = async (targets: PackUiState[]) => {
      if (busyPackId !== null) return;
      const netConn = (navigator as unknown as { connection?: { type?: string } }).connection;
      if (wifiOnly && netConn?.type === "cellular") {
        setGlobalStatus("Mode Hemat Kuota (Wi-Fi) aktif — matikan centang atau sambungkan ke Wi-Fi untuk mengunduh paket.", "err");
        return;
      }
      void navigator.storage?.persist?.().catch(() => false);
      const pending = targets.filter((t) => t.saved < t.pack.bytes);
      if (!pending.length) return;

      const controller = new AbortController();
      activeAbort = controller;
      const onLifetimeAbort = () => controller.abort();
      lifetime.signal.addEventListener("abort", onLifetimeAbort, { once: true });

      const execute = async () => {
        const needed = pending.reduce((s, t) => s + (t.pack.bytes - t.saved), 0);
        const estimate = await navigator.storage?.estimate?.().catch(() => null);
        if (estimate?.quota && estimate.usage !== undefined && estimate.quota - estimate.usage < needed) {
          throw new DOMException("Storage quota too small", "QuotaExceededError");
        }

        for (const st of pending) {
          busyPackId = st.pack.id;
          renderSummaryAndButtons();
          let lastUpdate = 0;
          const allUrls = new Set<string>();
          const metaHit = await cache.match(packFilesMetaUrl(st.pack.id)).catch(() => null);
          if (metaHit) {
            try {
              const prev = (await metaHit.json()) as string[];
              for (const u of prev) allUrls.add(u);
            } catch { /* ignore */ }
          }

          for (const [i, block] of st.pack.chunks.entries()) {
            if (st.complete[i]) continue;
            st.pStatus.textContent = `Menyimpan ${formatCacheBytes(st.saved)} dari ${formatCacheBytes(st.pack.bytes)}…`;
            const chunkUrls = await downloadBlock(cache, block, st.pack.version, controller.signal, (bytes) => {
              if (performance.now() - lastUpdate < 120) return;
              lastUpdate = performance.now();
              st.prog.value = st.saved + bytes;
            });
            for (const u of chunkUrls) allUrls.add(u);
            st.complete[i] = block.bytes;
            st.saved += block.bytes;
            st.prog.value = st.saved;
            await cache.put(
              packFilesMetaUrl(st.pack.id),
              new Response(JSON.stringify([...allUrls]), { headers: { "content-type": "application/json" } }),
            );
            window.dispatchEvent(new Event("pb-pack-cache-updated"));
            renderSummaryAndButtons();
          }
          st.pStatus.textContent = `${st.pack.name} tersimpan (${formatCacheBytes(st.pack.bytes)}).`;
        }
        if (!requiredStandard) {
          setGlobalStatus("Paket pilihan berhasil disimpan ke perangkat ini.", "ok");
        }
      };

      try {
        setGlobalStatus("");
        if (navigator.locks) {
          await navigator.locks.request(CACHE, { ifAvailable: true }, (lock) => {
            if (lock) return execute();
            setGlobalStatus("Unduhan aset sedang berjalan di tab lain.", "err");
          });
        } else {
          await execute();
        }
      } catch (error) {
        if (lifetime.signal.aborted) return;
        const isQuota = error instanceof DOMException && error.name === "QuotaExceededError";
        const isAbort = error instanceof DOMException && error.name === "AbortError";
        const msg = isAbort
          ? "Unduhan dihentikan. Progres tersimpan dan bisa dilanjutkan kapan saja."
          : isQuota
            ? "Penyimpanan perangkat tidak cukup untuk paket ini. Hapus paket lain atau kosongkan ruang terlebih dahulu."
            : "Unduhan terputus. Klik Lanjutkan untuk meneruskan.";
        if (isQuota) enableEscapeHatch();
        setGlobalStatus(msg, isQuota ? "err" : "normal");
      } finally {
        lifetime.signal.removeEventListener("abort", onLifetimeAbort);
        activeAbort = null;
        busyPackId = null;
        renderSummaryAndButtons();
      }
    };

    const deleteSinglePack = async (st: PackUiState) => {
      if (busyPackId !== null) return;
      st.delBtn.disabled = true;
      st.pStatus.textContent = "Menghapus cache paket ini…";
      try {
        const metaRes = await cache.match(packFilesMetaUrl(st.pack.id)).catch(() => null);
        if (metaRes) {
          const urls = (await metaRes.json().catch(() => [])) as string[];
          for (const url of urls) {
            await cache.delete(url).catch(() => false);
          }
        }
        for (const b of st.pack.chunks) {
          const mUrl = marker(b, st.pack.version);
          const mRes = await cache.match(mUrl).catch(() => null);
          if (mRes) {
            const urls = (await mRes.json().catch(() => [])) as string[];
            for (const url of urls) {
              await cache.delete(url).catch(() => false);
            }
          }
          await cache.delete(mUrl).catch(() => false);
        }
        await cache.delete(packFilesMetaUrl(st.pack.id)).catch(() => false);
        st.complete = st.pack.chunks.map(() => 0);
        st.saved = 0;
        st.pStatus.textContent = "Cache paket berhasil dihapus.";
        setGlobalStatus(`Paket ${st.pack.name} dihapus.`);
        window.dispatchEvent(new Event("pb-pack-cache-updated"));
      } finally {
        renderSummaryAndButtons();
      }
    };

    const sortedPacks = [...index.packs].sort((a, b) => {
      const aIdx = STANDARD_PACK_IDS.indexOf(a.id as (typeof STANDARD_PACK_IDS)[number]);
      const bIdx = STANDARD_PACK_IDS.indexOf(b.id as (typeof STANDARD_PACK_IDS)[number]);
      const ra = aIdx === -1 ? 99 : aIdx;
      const rb = bIdx === -1 ? 99 : bIdx;
      return ra - rb;
    });

    for (const pack of sortedPacks) {
      const { complete, saved } = await refreshPackState(pack);
      if (lifetime.signal.aborted) return;
      const isStandard = STANDARD_SET.has(pack.id);

      const card = document.createElement("div");
      card.className = isStandard ? "pbpack-card recommended" : "pbpack-card";
      card.innerHTML = `
        <div class="pbpack-card-top">
          <div class="pbpack-card-info">
            <div class="pbpack-name-row">
              <span class="pbpack-name"></span>
              <span class="pbpack-badge"></span>
            </div>
            <div class="pbpack-desc"></div>
            <div class="pbpack-meta"></div>
          </div>
          <div class="pbpack-actions">
            <button type="button" class="pbpack-btn ${isStandard ? "primary" : ""}" data-act="dl"></button>
            <button type="button" class="pbpack-btn danger" data-act="del" style="display:none;">Hapus</button>
          </div>
        </div>
        <progress class="pbpack-progress" aria-label="Progres unduhan paket"></progress>
        <div class="pbpack-pack-status"></div>`;

      card.querySelector(".pbpack-name")!.textContent = pack.name;
      card.querySelector(".pbpack-desc")!.textContent = pack.description;
      card.querySelector(".pbpack-meta")!.textContent = `${formatCacheBytes(pack.bytes)} · ${pack.count.toLocaleString("id-ID")} file`;

      const st: PackUiState = {
        pack,
        isStandard,
        complete,
        saved,
        card,
        badge: card.querySelector<HTMLElement>(".pbpack-badge")!,
        dlBtn: card.querySelector<HTMLButtonElement>("[data-act='dl']")!,
        delBtn: card.querySelector<HTMLButtonElement>("[data-act='del']")!,
        prog: card.querySelector<HTMLProgressElement>("progress")!,
        pStatus: card.querySelector<HTMLElement>(".pbpack-pack-status")!,
      };

      st.dlBtn.onclick = () => void runDownloadPacks([st]);
      st.delBtn.onclick = () => void deleteSinglePack(st);

      states.push(st);
      listEl.appendChild(card);
    }

    downloadStdBtn.onclick = () => {
      if (busyPackId !== null) return;
      void runDownloadPacks(states.filter((st) => st.isStandard));
    };

    downloadAllBtn.onclick = () => {
      if (busyPackId !== null) {
        activeAbort?.abort();
        return;
      }
      void runDownloadPacks(states);
    };

    renderSummaryAndButtons();
  })().catch((error) => {
    if (!lifetime.signal.aborted) {
      enableEscapeHatch();
      setGlobalStatus(error instanceof Error ? error.message : "Penyimpanan aset tidak tersedia.", "err");
    }
  });

  return close;
}

export async function checkStandardAssetsInstalled(signal?: AbortSignal): Promise<StandardAssetsStatus> {
  if (!import.meta.env.PROD || typeof caches === "undefined") {
    return { ready: true, missingBytes: 0, totalBytes: 0, available: false };
  }
  const timeoutCtrl = new AbortController();
  const timer = typeof window !== "undefined" ? window.setTimeout(() => timeoutCtrl.abort(), 5000) : 0;
  const onCallerAbort = () => timeoutCtrl.abort();
  signal?.addEventListener("abort", onCallerAbort, { once: true });
  try {
    const index = await downloadIndex(timeoutCtrl.signal);
    const cache = await caches.open(CACHE);
    const stdPacks = index.packs.filter((p) => STANDARD_SET.has(p.id));
    if (!stdPacks.length) {
      return { ready: true, missingBytes: 0, totalBytes: 0, available: true };
    }
    let totalBytes = 0;
    let missingBytes = 0;
    for (const pack of stdPacks) {
      totalBytes += pack.bytes;
      const chunkHits = await Promise.all(
        pack.chunks.map(async (b) => Boolean(await cache.match(marker(b, pack.version)))),
      );
      for (let i = 0; i < pack.chunks.length; i++) {
        if (!chunkHits[i]) missingBytes += pack.chunks[i].bytes;
      }
    }
    return { ready: missingBytes === 0, missingBytes, totalBytes, available: true };
  } catch {
    return { ready: true, missingBytes: 0, totalBytes: 0, available: false };
  } finally {
    if (timer) clearTimeout(timer);
    signal?.removeEventListener("abort", onCallerAbort);
  }
}

export async function ensureStandardAssets(host: HTMLElement): Promise<boolean> {
  const status = await checkStandardAssetsInstalled();
  if (status.ready) return true;
  return new Promise<boolean>((resolve) => {
    let settled = false;
    const finish = (ok: boolean) => {
      if (settled) return;
      settled = true;
      resolve(ok);
    };
    const closeDialog = openAssetDownload(host, {
      requiredStandard: true,
      onStandardComplete: () => finish(true),
    });
    const dialog = host.querySelector<HTMLDialogElement>("dialog.pbpack-dialog");
    if (!dialog) {
      closeDialog();
      finish(false);
      return;
    }
    dialog.addEventListener("close", () => finish(false), { once: true });
  });
}
