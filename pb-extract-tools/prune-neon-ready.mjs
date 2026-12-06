#!/usr/bin/env node
// Strict PB Neon "ready-to-use" asset pruner for staged-assets-mobile/assets.
// Keeps only playable server maps, their referenced props/objects, complete in-game
// ready weapons/skins/characters/equipment/icons matching live PB Neon DB + PBLabs gates,
// and deduplicates identical equip GLBs across character families.
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { execFileSync } from 'node:child_process';

const STAGED_ROOT = path.resolve(process.env.PB_STAGED_ROOT || 'E:/Private Server/PB/staged-assets-mobile');
const ASSETS = path.join(STAGED_ROOT, 'assets');
const WEB_ROOT = path.resolve('E:/Private Server/PB/PBLabs');
const rj = (p) => JSON.parse(fs.readFileSync(p, 'utf8'));
const sha1File = (p) => crypto.createHash('sha1').update(fs.readFileSync(p)).digest('hex');

function walkFiles(dir, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walkFiles(p, out);
    else if (e.isFile()) out.push(p);
  }
  return out;
}

function pruneEmptyDirs(dir) {
  if (!fs.existsSync(dir)) return;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (e.isDirectory()) {
      const p = path.join(dir, e.name);
      pruneEmptyDirs(p);
      if (fs.readdirSync(p).length === 0) fs.rmdirSync(p);
    }
  }
}

function glbTextureUris(glbPath) {
  const out = [];
  if (!fs.existsSync(glbPath)) return out;
  const g = fs.readFileSync(glbPath);
  if (g.length < 20 || g.readUInt32LE(0) !== 0x46546c67) return out;
  const jl = g.readUInt32LE(12);
  const J = JSON.parse(g.toString('utf8', 20, 20 + jl));
  for (const im of J.images || []) {
    if (im.uri && !im.uri.startsWith('data:')) out.push(decodeURIComponent(im.uri));
  }
  for (const mat of J.materials || []) {
    for (const k of ['pbNormal', 'pbSpec', 'pbRef', 'pbEmissive']) {
      const u = mat.extras?.[k];
      if (typeof u === 'string' && !u.startsWith('data:')) out.push(decodeURIComponent(u));
    }
  }
  return out;
}

function queryDbIds(sql) {
  const out = execFileSync('ssh', [
    '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5', 'deploy@10.0.0.10',
    `docker exec pblabs-lan-db-1 psql -U postgres -d pb -At -c "${sql}"`,
  ], { encoding: 'utf8', maxBuffer: 16 << 20 });
  return new Set(out.split(/\r?\n/).map((x) => Number(x.trim())).filter((n) => Number.isFinite(n) && n > 0));
}

console.log('Querying live PB Neon DB (read-only) for active/visible/owned items...');
const visShop = queryDbIds('SELECT DISTINCT item_id FROM system_shop WHERE item_visible = true');
const limitedShop = queryDbIds('SELECT DISTINCT item_id FROM system_shop_limited WHERE enabled = true');
const ownedItems = queryDbIds('SELECT DISTINCT id FROM player_items');
console.log(`DB sets: visShop=${visShop.size}, limitedShop=${limitedShop.size}, ownedItems=${ownedItems.size}`);

// Parse authoritative PBLabs sets
const wsSrc = fs.readFileSync(path.join(WEB_ROOT, 'src/lobby/state/weaponSupport.ts'), 'utf8');
const extractNums = (block) => new Set([...block.matchAll(/\b(\d{6,9})\b/g)].map((m) => Number(m[1])));
const alwaysShown = extractNums(wsSrc.split('ALWAYS_SHOWN_WEAPONS')[1].split('UNPORTED_FALLBACK_WEAPONS')[0]);
const unportedFb = extractNums(wsSrc.split('UNPORTED_FALLBACK_WEAPONS')[1]);
const glacierSrc = fs.readFileSync(path.join(WEB_ROOT, 'src/weapons/glacierSeries.ts'), 'utf8');
const glacierIds = extractNums(glacierSrc);
const loadoutSrc = fs.readFileSync(path.join(WEB_ROOT, 'src/game/loadout.ts'), 'utf8');
const fastReloadMatch = loadoutSrc.match(/FAST_RELOAD_BERETS[^=]*=\s*\[([^\]]+)\]/);
const fastReloadBerets = new Set(fastReloadMatch ? [...fastReloadMatch[1].matchAll(/\d+/g)].map((m) => Number(m[0])) : [2700046]);

const wComplete = new Set(rj(path.join(ASSETS, 'weapons/complete-cross.json')).complete || []);
const cComplete = new Set(rj(path.join(ASSETS, 'chars/complete-cross.json')).complete || []);
const iComplete = new Set(rj(path.join(ASSETS, 'ui/complete-items-cross.json')).complete || []);

const wDbJson = rj(path.join(ASSETS, 'cross/weapons/weapons.json'));
const wDbById = new Map((wDbJson.weapons || []).map((w) => [Number(w.id), w]));
const defaultLoadoutIds = new Set(Object.values(wDbJson.defaultLoadout || {}).map(Number).filter(Boolean));
const uiCrossIcons = rj(path.join(ASSETS, 'ui/cross/icons/index.json')).icons || {};
const uiV12Path = path.join(ASSETS, 'ui/icons/v12-map.json');
const uiV12 = rj(uiV12Path);

const hasUiIcon = (id) => {
  const c = uiCrossIcons[String(id)];
  if (c && c.status !== 'missing' && (c.sheet || c.p)) return true;
  if (uiV12.icons?.[String(id)]?.p) return true;
  return false;
};

// Official server map IDs (TDM + Bomb + Destroy + Defence + Ace from controller.ts & roomModes.ts)
const SERVER_MAP_IDS = new Set([
  1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 18, 20, 21, 22, 23, 26, 27, 28, 29, 32, 33, 34, 35, 36, 37, 41, 42, 65, 67, 69,
  105, 106, 107, 118, 119, 134, 136, 123, 139,
  131, 138, 135, 88, 91, 13, 14, 15, 19, 24, 25, 43, 44, 45, 46, 47, 48, 89, 109, 111, 112, 117,
  17, 51, 52, 108,
]);

// ---- 1. Prune Maps ----
const mapsIdxPath = path.join(ASSETS, 'maps/index.json');
const mapsIdx = rj(mapsIdxPath);
const keptMaps = [];
const prunedMaps = [];
const seenMapIds = new Set();

const mapPassesCheck = (m) => {
  const c = m.check;
  if (!c?.visual || !c.collisionGlb) return false;
  const [h, w] = (c.respawnsInside ?? '0/0').split('/').map(Number);
  return h === w && fs.existsSync(path.join(ASSETS, 'maps', m.id, 'navgraph.bin'));
};

for (const m of mapsIdx) {
  if (m.mapId != null && SERVER_MAP_IDS.has(m.mapId) && !seenMapIds.has(m.mapId) && mapPassesCheck(m)) {
    seenMapIds.add(m.mapId);
    keptMaps.push(m);
  } else {
    prunedMaps.push(m.id);
    fs.rmSync(path.join(ASSETS, 'maps', m.id), { recursive: true, force: true });
  }
}
fs.writeFileSync(mapsIdxPath, JSON.stringify(keptMaps, null, 2));

const keptMapSet = new Set(keptMaps.map((m) => m.id));
const bombsPath = path.join(ASSETS, 'cross/maps/bombsites.json');
if (fs.existsSync(bombsPath)) {
  const bj = rj(bombsPath);
  if (bj.maps) {
    for (const k of Object.keys(bj.maps)) {
      if (!keptMapSet.has(k)) delete bj.maps[k];
    }
    fs.writeFileSync(bombsPath, JSON.stringify(bj, null, 2));
  }
}
console.log(`1. Maps: kept ${keptMaps.length}/${mapsIdx.length}, pruned ${prunedMaps.length}`);

// ---- 2. Prune Objects referenced by kept Maps ----
const refObjs = new Set();
for (const m of keptMaps) {
  const pf = path.join(ASSETS, 'maps', m.id, 'props.json');
  if (!fs.existsSync(pf)) continue;
  const pj = rj(pf);
  for (const k of Object.keys(pj.objects || {})) refObjs.add(k);
  for (const p of pj.props || []) if (p.object) refObjs.add(p.object);
}
const objIdxPath = path.join(ASSETS, 'objects/index.json');
const objIdx = rj(objIdxPath);
const keptObjs = {};
let prunedObjCount = 0;
const keptObjTex = new Set();

const objGlbFiles = fs.readdirSync(path.join(ASSETS, 'objects')).filter((f) => /\.glb$/i.test(f));
for (const [k, v] of Object.entries(objIdx.objects || {})) {
  const glbPath = path.join(ASSETS, 'objects', `${k}.glb`);
  const stateGlbs = objGlbFiles.filter((f) => f.toLowerCase() === `${k.toLowerCase()}.glb` || new RegExp(`^${k.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}_s\\d+\\.glb$`, 'i').test(f));
  if (refObjs.has(k) && fs.existsSync(glbPath)) {
    keptObjs[k] = v;
    for (const f of stateGlbs) {
      for (const u of glbTextureUris(path.join(ASSETS, 'objects', f))) keptObjTex.add(path.resolve(ASSETS, 'objects', u));
    }
  } else {
    for (const f of stateGlbs) fs.rmSync(path.join(ASSETS, 'objects', f), { force: true });
    prunedObjCount++;
  }
}
objIdx.objects = keptObjs;
fs.writeFileSync(objIdxPath, JSON.stringify(objIdx, null, 2));

let prunedObjTex = 0;
for (const f of walkFiles(path.join(ASSETS, 'objects/tex'))) {
  if (/\.png$/i.test(f)) {
    const abs = path.resolve(f);
    if (!keptObjTex.has(abs)) {
      fs.rmSync(f, { force: true });
      fs.rmSync(f.replace(/\.png$/i, '.ktx2'), { force: true });
      prunedObjTex++;
    }
  }
}
pruneEmptyDirs(path.join(ASSETS, 'objects'));
console.log(`2. Objects: kept ${Object.keys(keptObjs).length}, pruned ${prunedObjCount} glbs + ${prunedObjTex} orphan textures`);

// ---- 3. Prune Weapons ----
const wIdxPath = path.join(ASSETS, 'weapons/models/index.json');
const wIdx = rj(wIdxPath);
const wModelDir = path.join(ASSETS, 'weapons/models');
const sfx17 = rj(path.join(ASSETS, 'weapons/sfx/pb2017.json')).weapons || {};
const sfx17Files = rj(path.join(ASSETS, 'weapons/sfx/pb2017.json')).files || {};
const sfxIdxPacks = rj(path.join(ASSETS, 'weapons/sfx/index.json')).packs || {};
const a1M = rj(path.join(ASSETS, 'chars/swat_male/anim1pv/index.json'));
const wAnimModels = rj(path.join(ASSETS, 'weapons/anim/index.json')).models || {};

const wById = new Map(wIdx.weapons.map((w) => [w.id, w]));
const activeWeaponUniverse = new Set([
  ...visShop, ...limitedShop, ...ownedItems, ...wComplete, ...alwaysShown, ...glacierIds, ...defaultLoadoutIds, 104078,
]);

// Helper: check if skin's diffuse texture SHA-1 actually differs from its base model
function skinDiffersFromBase(skinEntry) {
  if (!skinEntry.skinOf) return true;
  const base = wById.get(skinEntry.skinOf);
  if (!base) return true;
  const firstImgHash = (entry) => {
    const uris = glbTextureUris(path.join(wModelDir, entry.file)).filter((u) => !/_(norm|spec|ref|emissive)\./i.test(u));
    if (!uris.length) return null;
    const p = path.resolve(wModelDir, uris[0]);
    return fs.existsSync(p) ? sha1File(p) : null;
  };
  const hSkin = firstImgHash(skinEntry);
  const hBase = firstImgHash(base);
  return hSkin && hBase ? hSkin !== hBase : true;
}

const keepWeaponSet = new Set();
const fixedFallbackIds = [];

// Essential system/fallback/base items
const kindFallbackPicked = new Set();
for (const w of wIdx.weapons) {
  const isBase = w.client !== 'br3123' && w.sourceVersion !== 'Sea3123';
  const ids = (w.itemIds?.length ? w.itemIds : [w.itemId]).filter(Boolean).map(Number);

  // Essential system / projectile / C4 / Glacier / P90 Neon / ALWAYS_SHOWN / defaultLoadout
  const essential = w.id === 'c4'
    || w.kind === 'projectile'
    || w.kind === 'bomb'
    || /glacier|neon/i.test(w.id)
    || ids.some((id) => defaultLoadoutIds.has(id) || glacierIds.has(id) || alwaysShown.has(id) || id === 104078);

  if (essential && fs.existsSync(path.join(wModelDir, w.file))) {
    keepWeaponSet.add(w.id);
    continue;
  }

  // Fallback textured model per kind (baseline)
  if (isBase && w.textured !== false && w.kind && !kindFallbackPicked.has(w.kind) && fs.existsSync(path.join(wModelDir, w.file))) {
    kindFallbackPicked.add(w.kind);
    keepWeaponSet.add(w.id);
    continue;
  }

  // Genuine fix for UNPORTED_FALLBACK_WEAPONS
  const fbHits = ids.filter((id) => unportedFb.has(id));
  if (!isBase && fbHits.length && w.textured !== false && ids.some(hasUiIcon) && ids.some((id) => wDbById.has(id)) && skinDiffersFromBase(w)) {
    keepWeaponSet.add(w.id);
    fixedFallbackIds.push(...fbHits);
    continue;
  }

  // Active & complete ready-to-use weapons (baseline complete-cross OR visible/owned/limited ready in-game)
  const inActive = ids.some((id) => activeWeaponUniverse.has(id));
  const dbHit = ids.map((id) => wDbById.get(id)).find(Boolean);
  const baseEntry = w.skinOf ? wById.get(w.skinOf) : null;
  const hasSfx = ids.some((id) => sfx17[id]?.fire)
    || (dbHit?.pb?.fireSound && sfx17Files[dbHit.pb.fireSound.toLowerCase()])
    || (dbHit?.sfx && sfxIdxPacks[dbHit.sfx])
    || (baseEntry?.itemId && sfx17[baseEntry.itemId]?.fire);
  const has1pv = ids.some((id) => a1M.weapons?.[id] && !a1M.fallback?.[id])
    || (baseEntry?.itemId && a1M.weapons?.[baseEntry.itemId])
    || (isBase && ids.some((id) => wComplete.has(id)));
  const isPlayableKind = !['object', 'dino', 'mission', 'grenade_shell'].includes(w.kind);

  if (isPlayableKind && inActive && w.textured !== false && dbHit && ids.some(hasUiIcon) && hasSfx && has1pv && fs.existsSync(path.join(wModelDir, w.file))) {
    keepWeaponSet.add(w.id);
  }
}

// Closure: keep skinOf base models of any kept skins (plus glacier baseModelIds)
for (const w of wIdx.weapons) {
  if (keepWeaponSet.has(w.id) && w.skinOf && wById.has(w.skinOf)) keepWeaponSet.add(w.skinOf);
}

const keptWeapons = [];
let prunedWeaponCount = 0;
const keptWeaponTex = new Set();
const keptWeaponIds = new Set();

for (const w of wIdx.weapons) {
  const glbPath = path.join(wModelDir, w.file);
  if (keepWeaponSet.has(w.id) && fs.existsSync(glbPath)) {
    keptWeapons.push(w);
    for (const id of (w.itemIds?.length ? w.itemIds : [w.itemId]).filter(Boolean).map(Number)) keptWeaponIds.add(id);
    for (const u of glbTextureUris(glbPath)) keptWeaponTex.add(path.resolve(wModelDir, u));
  } else {
    fs.rmSync(glbPath, { force: true });
    prunedWeaponCount++;
  }
}
wIdx.weapons = keptWeapons;
fs.writeFileSync(wIdxPath, JSON.stringify(wIdx, null, 1));

let prunedWeaponTex = 0;
for (const f of walkFiles(path.join(wModelDir, 'tex'))) {
  if (/\.(png|ktx2)$/i.test(f)) {
    const abs = path.resolve(f);
    const pngRef = f.endsWith('.ktx2') ? abs.replace(/\.ktx2$/i, '.png') : abs;
    if (!keptWeaponTex.has(pngRef)) {
      fs.rmSync(f, { force: true });
      prunedWeaponTex++;
    }
  }
}
pruneEmptyDirs(wModelDir);
console.log(`3. Weapons: kept ${keptWeapons.length}/${wIdx.weapons.length + prunedWeaponCount}, pruned ${prunedWeaponCount} glbs + ${prunedWeaponTex} orphan tex; fixed unported fallbacks: ${[...new Set(fixedFallbackIds)].length}`);

// ---- 4. Prune Characters ----
const cIdxPath = path.join(ASSETS, 'chars/index.json');
const cIdx = rj(cIdxPath);
const keptChars = [];
let prunedChars = 0;
const keptCharIds = new Set();
const charActiveIds = new Set([...visShop, ...limitedShop, ...ownedItems, ...cComplete, ...alwaysShown]);

for (const c of cIdx.chars) {
  const isBase = c.client !== 'br3123' && c.sourceVersion !== 'Sea3123';
  const ids = (c.itemIds?.length ? c.itemIds : [c.itemId]).filter(Boolean).map(Number);
  const ready3123 = ids.some((id) => charActiveIds.has(id) && hasUiIcon(id))
    && fs.existsSync(path.join(ASSETS, 'chars', c.model))
    && !!c.arms1pv?.model && fs.existsSync(path.join(ASSETS, 'chars', c.arms1pv.model))
    && !(c.missingTextures?.length);

  if ((isBase && fs.existsSync(path.join(ASSETS, 'chars', c.model))) || ready3123) {
    keptChars.push(c);
    for (const id of ids) keptCharIds.add(id);
  } else {
    fs.rmSync(path.join(ASSETS, 'chars', c.id), { recursive: true, force: true });
    prunedChars++;
  }
}
cIdx.chars = keptChars;
fs.writeFileSync(cIdxPath, JSON.stringify(cIdx, null, 2));
console.log(`4. Chars: kept ${keptChars.length}, pruned ${prunedChars}`);

// ---- 5. Prune & Deduplicate Equipment ----
const eqIdxPath = path.join(ASSETS, 'equip/index.json');
const eqIdx = rj(eqIdxPath);
const keptCharNames = new Set(keptChars.map((c) => c.id));
const filteredCharas = {};
const neededDefaultHelmets = new Set();
for (const [chName, meta] of Object.entries(eqIdx.charas || {})) {
  if (keptCharNames.has(chName)) {
    filteredCharas[chName] = meta;
    if (meta.helmet) neededDefaultHelmets.add(meta.helmet);
  }
}

const eqActiveIds = new Set([...visShop, ...limitedShop, ...ownedItems, ...iComplete, ...fastReloadBerets, 2700001, 2700010, 2700012]);
const neededEquipKeys = new Set(neededDefaultHelmets);
const keptEqItems = {};
const keptEquipIds = new Set();
for (const [idStr, ref] of Object.entries(eqIdx.items || {})) {
  const id = Number(idStr);
  const keepItem = eqActiveIds.has(id) && eqIdx.entries?.[ref.key] && (iComplete.has(id) || hasUiIcon(id) || fastReloadBerets.has(id) || [2700001, 2700010, 2700012].includes(id));
  if (keepItem) {
    keptEqItems[idStr] = ref;
    neededEquipKeys.add(ref.key);
    keptEquipIds.add(id);
  }
}

const keptEqEntries = {};
let prunedEquipDirs = 0;
let dedupEquipGlbs = 0;
for (const [key, entry] of Object.entries(eqIdx.entries || {})) {
  const eqDir = path.join(ASSETS, 'equip', key);
  if (!neededEquipKeys.has(key) || !fs.existsSync(eqDir)) {
    fs.rmSync(eqDir, { recursive: true, force: true });
    prunedEquipDirs++;
    continue;
  }
  // Deduplicate byte-identical family GLBs inside equip/<key>/
  const hashToCanonRel = new Map();
  const keptRelFiles = new Set();
  const nextFiles = {};
  for (const [fam, relGlb] of Object.entries(entry.files || {})) {
    const abs = path.join(ASSETS, 'equip', relGlb);
    if (!fs.existsSync(abs)) continue;
    const h = sha1File(abs);
    const canonRel = hashToCanonRel.get(h);
    if (canonRel) {
      nextFiles[fam] = canonRel;
      if (canonRel !== relGlb) {
        fs.rmSync(abs, { force: true });
        dedupEquipGlbs++;
      }
    } else {
      hashToCanonRel.set(h, relGlb);
      nextFiles[fam] = relGlb;
      keptRelFiles.add(relGlb);
    }
  }
  if (!Object.keys(nextFiles).length) {
    fs.rmSync(eqDir, { recursive: true, force: true });
    prunedEquipDirs++;
    continue;
  }
  entry.files = nextFiles;
  keptEqEntries[key] = entry;

  // Prune any orphan textures in equip/<key>/tex
  const usedTex = new Set();
  for (const relGlb of keptRelFiles) {
    for (const u of glbTextureUris(path.join(ASSETS, 'equip', relGlb))) {
      usedTex.add(path.resolve(eqDir, u));
    }
  }
  for (const f of walkFiles(path.join(eqDir, 'tex'))) {
    if (/\.(png|ktx2)$/i.test(f)) {
      const pngRef = f.endsWith('.ktx2') ? path.resolve(f.replace(/\.ktx2$/i, '.png')) : path.resolve(f);
      if (!usedTex.has(pngRef)) fs.rmSync(f, { force: true });
    }
  }
  pruneEmptyDirs(eqDir);
}
eqIdx.charas = filteredCharas;
eqIdx.items = keptEqItems;
eqIdx.entries = keptEqEntries;
fs.writeFileSync(eqIdxPath, JSON.stringify(eqIdx, null, 1));
console.log(`5. Equip: kept ${Object.keys(keptEqEntries).length} entries / ${Object.keys(keptEqItems).length} items, pruned ${prunedEquipDirs} dirs, deduplicated ${dedupEquipGlbs} family GLBs`);

// ---- 6. Prune UI Standalone Icons (ui/icons/) ----
const allActiveIds = new Set([
  ...visShop, ...limitedShop, ...ownedItems, ...wComplete, ...cComplete, ...iComplete,
  ...alwaysShown, ...glacierIds, ...defaultLoadoutIds, ...keptWeaponIds, ...keptCharIds, ...keptEquipIds,
]);
const keepRelIcons = new Set();
const nextIcons = {};
for (const [idStr, info] of Object.entries(uiV12.icons || {})) {
  if (allActiveIds.has(Number(idStr))) {
    nextIcons[idStr] = info;
    if (info?.p) keepRelIcons.add(path.resolve(ASSETS, 'ui', info.p));
  }
}
const nextGoods = {};
for (const [gidStr, info] of Object.entries(uiV12.goods || {})) {
  const gid = Number(gidStr);
  const derivedItem = gid >= 10_000_000 ? Math.floor(gid / 100) : gid;
  if (gid === 0 || allActiveIds.has(derivedItem) || allActiveIds.has(gid)) {
    nextGoods[gidStr] = info;
    if (info?.p) keepRelIcons.add(path.resolve(ASSETS, 'ui', info.p));
  }
}
uiV12.icons = nextIcons;
uiV12.goods = nextGoods;
fs.writeFileSync(uiV12Path, JSON.stringify(uiV12, null, 1));

let prunedUiIcons = 0;
for (const f of walkFiles(path.join(ASSETS, 'ui/icons'))) {
  const abs = path.resolve(f);
  if (abs === path.resolve(uiV12Path)) continue;
  if (!keepRelIcons.has(abs)) {
    fs.rmSync(f, { force: true });
    prunedUiIcons++;
  }
}
pruneEmptyDirs(path.join(ASSETS, 'ui/icons'));
console.log(`6. UI Icons: kept ${Object.keys(nextIcons).length} item icons + ${Object.keys(nextGoods).length} good icons, pruned ${prunedUiIcons} orphan icon files`);

// Clean up empty leftover dirs cleanly
for (const top of ['maps', 'objects', 'weapons', 'chars', 'equip']) pruneEmptyDirs(path.join(ASSETS, top));

const summary = {
  generated: new Date().toISOString(),
  maps: { kept: keptMaps.length, pruned: prunedMaps.length, prunedIds: prunedMaps },
  objects: { kept: Object.keys(keptObjs).length, prunedGlbs: prunedObjCount, prunedTex: prunedObjTex },
  weapons: { kept: keptWeapons.length, prunedGlbs: prunedWeaponCount, prunedTex: prunedWeaponTex, fixedUnportedFallbackIds: [...new Set(fixedFallbackIds)].sort((a, b) => a - b) },
  chars: { kept: keptChars.length, pruned: prunedChars, keptIds: keptChars.map((c) => c.id) },
  equip: { keptEntries: Object.keys(keptEqEntries).length, keptItems: Object.keys(keptEqItems).length, keptCharas: Object.keys(filteredCharas).length, prunedDirs: prunedEquipDirs, dedupGlbs: dedupEquipGlbs },
  uiIcons: { keptIcons: Object.keys(nextIcons).length, keptGoods: Object.keys(nextGoods).length, prunedFiles: prunedUiIcons },
};
fs.writeFileSync(path.join(STAGED_ROOT, 'logs', 'prune-neon-ready.json'), JSON.stringify(summary, null, 2));
console.log('Saved summary to staged-assets-mobile/logs/prune-neon-ready.json');
