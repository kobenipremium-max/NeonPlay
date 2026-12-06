// Service worker of the prod build: keeps the game assets of the R2 asset store
// (Worker pb-assets) in Cache Storage so a player downloads each file once, not once per session. Registered only by
// src/cache/register.ts in a build with VITE_ASSET_BASE (never in dev): `/sw.js?base=<asset origin>`.
// Strategy per URL (strategyFor):
//   asset store, name '<stem>.<hash8>.<ext>' (immutable, includes asset-map.<hash8>.json) -> cache-first
//   asset store, 'asset-map.json' (the map of a build without VITE_ASSET_MAP)              -> network-first
//   asset store, any other name (probe of an optional file, unhashed)                      -> stale-while-revalidate
//   everything else (page, /bundle, /api, WebSocket signalling), non-GET, Range (audio)    -> not intercepted
// Only 200 CORS responses are stored (an opaque one costs ~7 MB of padded quota): the Worker answers
// Access-Control-Allow-Origin: *, so a no-cors request (CSS background) is refetched here with mode cors.
// Cleanup: caches of an older SW version are deleted on activate; when a new asset map is fetched, hashed entries it no
// longer lists are deleted; past BUDGET (or 60% of the quota) the oldest entries go first.
const CACHE = 'pb-assets-v3';
const PACK_CACHE = 'pb-map-packs-v1';
const PACK_MAX_AGE = 7 * 24 * 60 * 60 * 1000;
const PACK_PATH = /^\/assets\/maps\/(?:nstation|crackdown)\//;
const PACK_ASSETS_CACHE = 'pb-asset-packs-v2';
const RUNTIME_CACHE = 'pb-runtime-assets-v9';
const RUNTIME_EXT = /\.(?:glb|bin|ktx2|dds|png|jpg|jpeg|webp|ogg|wav|mp3|ttf|json|ico|cur)$/i;
const IMMUTABLE_ASSET_EXT = /\.(?:glb|bin|ktx2|dds|png|jpg|jpeg|webp|ogg|wav|mp3|ttf|ico|cur)$/i;
const PACK_REVISION = 'x-pb-asset-pack-version';
const BUDGET = 2 * 1024 * 1024 * 1024;
const HASHED = /\.[0-9a-f]{8}\.[A-Za-z0-9]+$/;
const MAP_NAME = /(^|\/)asset-map\.([0-9a-f]{8}\.)?json$/;
const VERSIONED_QUERY = /^\?v=[A-Za-z0-9._-]+$/;
const isVersionedJson = (u) =>
  /\.json$/i.test(u.pathname) &&
  VERSIONED_QUERY.test(u.search) &&
  !MAP_NAME.test(u.pathname) &&
  !u.pathname.includes('/asset-packs/');

/** ctx: { assetOrigin: string|null, method: string, range: boolean } -> 'cache-first' | 'network-first' | 'swr' | 'bypass' */
function strategyFor(url, ctx) {
  if (ctx.method !== 'GET' || ctx.range || !ctx.assetOrigin) return 'bypass';
  let u;
  try { u = new URL(url); } catch { return 'bypass'; }
  if (u.origin !== ctx.assetOrigin) return 'bypass';
  if (isVersionedJson(u)) return 'cache-first';
  if (MAP_NAME.test(u.pathname) || /\.json$/i.test(u.pathname)) return 'network-first';
  if (HASHED.test(u.pathname) || IMMUTABLE_ASSET_EXT.test(u.pathname)) return 'cache-first';
  return 'swr';
}

/** bytes the cache may hold: BUDGET, or 60% of the browser quota when that is smaller */
function budgetFor(quota) {
  return quota && quota > 0 ? Math.min(BUDGET, Math.floor(quota * 0.6)) : BUDGET;
}

/** entries: [{ key, size }] oldest first. Keys to delete (oldest first) so the total ends at <= 90% of budget; none when it fits. */
function planTrim(entries, budget) {
  let total = entries.reduce((s, e) => s + e.size, 0);
  if (total <= budget) return [];
  const out = [];
  for (const e of entries) {
    if (total <= budget * 0.9) break;
    out.push(e.key);
    total -= e.size;
  }
  return out;
}

/** every URL of the asset map (format of src/assetMap.ts) under `base`, normalised like Request.url */
function validUrls(map, base) {
  const root = base.replace(/\/+$/, '');
  const out = new Set();
  for (const [dir, names] of Object.entries(map.dirs || {})) {
    for (const [name, v] of Object.entries(names)) {
      let file;
      if (v.includes('.')) file = `${dir}/${v}`;
      else { const e = name.lastIndexOf('.'); file = e > 0 ? `${dir}/${name.slice(0, e)}.${v}${name.slice(e)}` : `${dir}/${name}.${v}`; }
      out.add(new URL(`${root}/${file.split('/').map(encodeURIComponent).join('/')}`).href);
    }
  }
  return out;
}

/** cached asset-store URLs (hashed names, not maps) that `valid` does not list */
function staleKeys(keys, valid, assetOrigin) {
  return keys.filter((k) => {
    const u = new URL(k);
    return u.origin === assetOrigin && HASHED.test(u.pathname) && !MAP_NAME.test(u.pathname) && !valid.has(u.href);
  });
}

const core = { CACHE, RUNTIME_CACHE, strategyFor, budgetFor, planTrim, validUrls, staleKeys };

if (typeof module === 'object' && module.exports) {
  module.exports = core; // node smoke (tools/test-sw.mjs)
} else {
  const params = new URL(self.location.href).searchParams;
  const assetOrigin = params.get('base');
  const ok = (res) => res && res.status === 200 && res.type !== 'opaque';
  const fetchAsset = (req) => fetch(req.url, { mode: 'cors', credentials: 'omit' }).catch(() => fetch(req));
  let packCacheExists;
  let revision, revisionUntil = 0;

  const assetPacksBase = assetOrigin ? assetOrigin.replace(/\/+$/, '') : '';
  async function downloadRevision() {
    if (Date.now() >= revisionUntil) {
      revisionUntil = Date.now() + 5 * 60 * 1000;
      revision = fetch(assetPacksBase + '/asset-packs/index.json', { cache: 'no-cache', signal: AbortSignal.timeout(2500) })
        .then(async (res) => {
          if (!res.ok) return undefined;
          const idx = await res.json();
          const versions = new Set();
          if (typeof idx?.version === 'string' && idx.version) versions.add(idx.version);
          if (Array.isArray(idx?.packs)) {
            for (const p of idx.packs) {
              if (typeof p?.version === 'string' && p.version) versions.add(p.version);
            }
          }
          return versions;
        })
        .catch(() => undefined);
    }
    return revision;
  }

  function rangeFromCache(req, hit) {
    const range = req.headers.get('range');
    if (req.method === 'HEAD') return new Response(null, { headers: hit.headers });
    if (!range) return hit;
    const m = /^bytes=(\d*)-(\d*)$/.exec(range);
    if (!m || (!m[1] && !m[2])) return fetch(req);
    return hit.blob().then((file) => {
      const total = file.size;
      const start = m[1] ? Number(m[1]) : Math.max(0, total - Number(m[2]));
      const end = m[1] && m[2] ? Math.min(total - 1, Number(m[2])) : total - 1;
      if (start > end || start >= total || !Number.isSafeInteger(start) || !Number.isSafeInteger(end)) {
        return new Response(null, { status: 416, headers: { 'content-range': `bytes */${total}` } });
      }
      const headers = new Headers(hit.headers);
      headers.set('content-range', `bytes ${start}-${end}/${total}`);
      headers.set('content-length', String(end - start + 1));
      headers.set('accept-ranges', 'bytes');
      return new Response(file.slice(start, end + 1), { status: 206, headers });
    });
  }

  self.addEventListener('message', (ev) => {
    if (ev.data === 'pb-asset-packs-opened' || ev.data === 'pb-full-assets-opened') {
      packCacheExists = Promise.resolve(true);
    }
  });

  let trimAt = 0;
  async function trim(cache) {
    if (Date.now() - trimAt < 300000) return;
    trimAt = Date.now();
    const est = (await navigator.storage?.estimate?.().catch(() => null)) || {};
    const budget = budgetFor(est.quota);
    if (typeof est.usage === 'number' && est.usage > 0 && est.usage <= budget * 0.85) return;
    const keys = await cache.keys();
    const entries = [];
    for (const k of keys) {
      const r = await cache.match(k);
      entries.push({ key: k, size: Number(r?.headers.get('content-length')) || 0 });
    }
    for (const k of planTrim(entries, budget)) await cache.delete(k);
  }

  async function store(cache, req, res) {
    try { await cache.put(req.url, res); await trim(cache); } catch { /* quota exceeded: the file just is not kept */ }
  }

  async function pruneForMap(cache, res) {
    try {
      const map = await res.json();
      if (map.v !== 1 || !map.dirs || !Object.keys(map.dirs).length) return;
      const keys = (await cache.keys()).map((r) => r.url);
      for (const k of staleKeys(keys, validUrls(map, assetOrigin), assetOrigin)) await cache.delete(k);
    } catch { /* not a map */ }
  }

  async function handle(ev, kind) {
    const req = ev.request;
    packCacheExists ??= caches.has(PACK_ASSETS_CACHE).catch(() => false);
    if (await packCacheExists) {
      const packHit = await caches.match(req.url, { cacheName: PACK_ASSETS_CACHE }).catch(() => null);
      if (packHit) {
        if (HASHED.test(new URL(req.url).pathname)) return rangeFromCache(req, packHit);
        const live = await downloadRevision();
        const savedRev = packHit.headers.get(PACK_REVISION);
        if (!live || (savedRev && live.has(savedRev))) return rangeFromCache(req, packHit);
      }
    }
    const cache = await caches.open(CACHE);
    const hit = await cache.match(req.url);
    const isMap = MAP_NAME.test(new URL(req.url).pathname);
    const refresh = async () => {
      const res = await fetchAsset(req);
      if (ok(res)) {
        if (isMap) ev.waitUntil(pruneForMap(cache, res.clone()));
        ev.waitUntil(store(cache, req, res.clone()));
      }
      return res;
    };
    if (kind === 'cache-first') return hit || refresh();
    if (kind === 'swr') { const p = refresh().catch(() => hit); if (hit) { ev.waitUntil(p); return hit; } return p; }
    try { return await refresh(); } catch (e) { if (hit) return hit; throw e; } // network-first
  }

  self.addEventListener('install', () => self.skipWaiting());
  self.addEventListener('activate', (ev) => {
    ev.waitUntil((async () => {
      for (const k of await caches.keys()) {
        if ((k.startsWith('pb-assets-') && k !== CACHE) ||
            (k.startsWith('pb-runtime-assets-') && k !== RUNTIME_CACHE) ||
            k.startsWith('pb-full-assets-') ||
            k.startsWith('pb-map-packs-')) {
          await caches.delete(k);
        }
      }
      await self.clients.claim();
    })());
  });
  self.addEventListener('fetch', (ev) => {
    const req = ev.request;
    const url = new URL(req.url);
    if (url.origin === self.location.origin &&
        (url.pathname === '/' || url.pathname === '/index.html' || url.pathname === '/version.json' || url.pathname === '/sw.js')) {
      return;
    }
    if (url.origin === self.location.origin && url.pathname.startsWith('/assets/') && (!url.search || VERSIONED_QUERY.test(url.search)) &&
        (req.method === 'GET' || req.method === 'HEAD') && req.cache !== 'reload') {
      ev.respondWith((async () => {
        if (url.pathname.endsWith('.json') && !req.headers.has('range')) {
          const rCache = await caches.open(RUNTIME_CACHE).catch(() => null);
          const rHit = rCache ? await rCache.match(req.url).catch(() => null) : null;
          if (isVersionedJson(url) && rHit && req.method === 'GET' && Number(rHit.headers.get('content-length') || '1') > 0) {
            return rHit;
          }
          if (req.method === 'HEAD') return fetch(new Request(req.url, { method: 'HEAD', cache: 'no-cache' }));
          try {
            const netRes = await fetch(isVersionedJson(url) ? req : new Request(req.url, { cache: 'no-cache' }));
            if (rCache && req.method === 'GET' && ok(netRes) && Number(netRes.headers.get('content-length') || '1') > 0) {
              ev.waitUntil(store(rCache, req, netRes.clone()));
            }
            return netRes;
          } catch (e) {
            if (rHit) return rHit;
            const packFallback = await caches.match(req.url, { cacheName: PACK_ASSETS_CACHE }).catch(() => null);
            if (packFallback) return packFallback;
            throw e;
          }
        }
        packCacheExists ??= caches.has(PACK_ASSETS_CACHE).catch(() => false);
        if (await packCacheExists) {
          const packHit = await caches.match(req.url, { cacheName: PACK_ASSETS_CACHE }).catch(() => null);
          if (packHit) {
            if (HASHED.test(url.pathname)) return rangeFromCache(req, packHit);
            const live = await downloadRevision();
            const savedRev = packHit.headers.get(PACK_REVISION);
            if (!live || (savedRev && live.has(savedRev))) return rangeFromCache(req, packHit);
          }
        }
        if (PACK_PATH.test(url.pathname) && !req.headers.has('range')) {
          const hit = await caches.match(req.url, { cacheName: PACK_CACHE }).catch(() => null);
          if (hit) {
            const saved = req.method === 'HEAD' ? new Response(null, { headers: hit.headers }) : hit;
            const age = Date.now() - Date.parse(hit.headers.get('date') ?? '');
            if (age >= 0 && age < PACK_MAX_AGE) return saved;
            try { return await fetch(req); } catch { return saved; }
          }
        }
        if (RUNTIME_EXT.test(url.pathname) && !req.headers.has('range')) {
          const rCache = await caches.open(RUNTIME_CACHE).catch(() => null);
          if (rCache) {
            const rHit = await rCache.match(req.url).catch(() => null);
            if (req.method === 'HEAD') {
              if (rHit) return new Response(null, { headers: rHit.headers });
              return fetch(req);
            }
            if (rHit && Number(rHit.headers.get('content-length') || '1') > 0) return rHit;
            const netRes = await fetch(req);
            if (req.method === 'GET' && ok(netRes) && Number(netRes.headers.get('content-length') || '1') > 0) {
              ev.waitUntil(store(rCache, req, netRes.clone()));
            }
            return netRes;
          }
        }
        return fetch(req);
      })());
      return;
    }
    const kind = strategyFor(ev.request.url, { assetOrigin, method: ev.request.method, range: ev.request.headers.has('range') });
    if (kind !== 'bypass') ev.respondWith(handle(ev, kind));
  });
}
