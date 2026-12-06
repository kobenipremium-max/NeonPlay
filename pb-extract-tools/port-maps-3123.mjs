#!/usr/bin/env node
// Port all remaining exportable playable maps from PB Sea v3.123 into staged-assets-mobile/assets
// while preserving the 70 verified baseline maps and enforcing strict anti-rusak quality gates.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync, spawn } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import './lib/nodeTs.mjs';

const TOOLS = path.resolve(path.dirname(fileURLToPath(import.meta.url)));
const PACK_DIR = path.resolve(process.env.PB_CLIENT_BR3123 || 'E:/Private Server/PB Sea v3.123', 'Pack');
const STAGED_ROOT = path.resolve(process.env.PB_STAGED_ROOT || 'E:/Private Server/PB/staged-assets-mobile');
const ASSETS_ROOT = path.join(STAGED_ROOT, 'assets');
const MAPS_ROOT = path.join(ASSETS_ROOT, 'maps');
const WEB_ROOT = path.resolve(process.env.PB_WEB || 'E:/Private Server/PB/PBLabs');
const STAGE_JSON = path.resolve('E:/Private Server/PB/extracted/pef-br3123/Stage.json');
const REJECTED_DIR = path.join(STAGED_ROOT, 'logs', 'rejected-maps');

// Set PB_ASSETS / PB_WEB before importing tools that read them
process.env.PB_ASSETS = ASSETS_ROOT;
process.env.PB_WEB = WEB_ROOT;

const { exportVisual, checkGLB } = await import('./export-visual.mjs');
const { parsePack, decodeContent, readI3R2Header } = await import('./i3pack/unpack.mjs');
const { readI3R2, scanI3R2 } = await import('./i3r2/i3r2.mjs');

const STAGE_ALL = JSON.parse(fs.readFileSync(STAGE_JSON, 'utf8')).Stage || {};
const JOBS = Number(process.env.PB_JOBS || Math.min(4, os.availableParallelism()));

// ---- Surfaces helper (mirrors export-surfaces.mjs) ----
function surfaceForShapeName(name) {
  const n = (name || '').toUpperCase().replace(/^TH_/, '').replace(/[_\d]+$/, '');
  switch (n) {
    case 'CCR': return 'Cm';
    case 'GLASS': return 'Gl';
    case 'MARB': return 'Mb';
    case 'MET': return 'Me';
    case 'PAP': return 'Pa';
    case 'PLASTIC': return 'Pl';
    case 'WOOD': return 'Wo';
    case 'WATER': return 'Water';
    case 'CLOTH': case 'RUB': case 'GND': case 'GRASS': case 'CLAY': case 'LEAF': return 'So';
    default: return 'Cm';
  }
}

function packShapeTerrain(packBuf) {
  const { nodes } = parsePack(packBuf);
  const col = nodes.find((n) => {
    if (packBuf.toString('latin1', n.dataStart, n.dataStart + 4) !== 'I3R2') return false;
    const h = readI3R2Header(packBuf, n.dataStart);
    return !!h && h.strings.includes('i3PhysixShapeSet');
  });
  if (!col) return null;
  const d = packBuf.subarray(col.dataStart, col.dataEnd);
  const H = readI3R2Header(d, 0);
  const byId = new Map(H.objects.map((o) => [o.id, o]));
  const sortedOffs = H.objects.map((o) => o.off).sort((a, b) => a - b);
  const nextOffAfter = (off) => sortedOffs.find((o) => o > off) ?? d.length;
  const out = [];
  for (const o of H.objects) {
    if (H.strings[o.cls] !== 'i3PhysixShapeSet') continue;
    const nl = d[o.off];
    const name = d.toString('latin1', o.off + 1, o.off + 1 + nl);
    const h = o.off + 1 + nl;
    const sig = d.toString('latin1', h, h + 4);
    const buf = byId.get(sig === 'PXA4' ? d.readUInt32LE(h + 20) : sig === 'PXA3' ? d.readUInt32LE(h + 16) : -1);
    let terrain = null;
    if (buf && H.strings[buf.cls] === 'i3MemoryBuffer' && d.readUInt32LE(buf.off) >= 24) {
      terrain = [d.readUInt16LE(buf.off + 4), d.readInt32LE(buf.off + 12)];
    }
    const end = o.size <= 32 ? nextOffAfter(o.off) : o.off + o.size;
    let parts = 0;
    for (const tag of ['NXS\x01MESH', 'NXS\x01CVXM']) for (let i = o.off; (i = d.indexOf(tag, i, 'latin1')) >= 0 && i < end; i += 8) parts++;
    for (let k = 0; k < parts; k++) out.push({ name: parts > 1 ? `${name}_${k}` : name, terrain });
  }
  return out;
}

function writeSurfaces(mapDir, packName) {
  const colJson = path.join(mapDir, 'collision.json');
  if (!fs.existsSync(colJson)) return;
  const info = JSON.parse(fs.readFileSync(colJson, 'utf8'));
  const shapes = info.shapes ?? [];
  const byIndex = shapes.map((s) => surfaceForShapeName(s.name));
  const byName = {};
  for (const s of shapes) byName[s.name] = surfaceForShapeName(s.name);
  const out = { source: 'collision.json shapes[] (i3PhysixShapeSet names)', byIndex, byName };
  const colPack = path.join(PACK_DIR, `${packName}_Col.i3Pack`);
  if (fs.existsSync(colPack) && shapes.length) {
    try {
      const list = packShapeTerrain(fs.readFileSync(colPack));
      if (list && list.length === shapes.length && list.every((s, i) => s.name === shapes[i].name)) {
        out.terrain = list.map((s) => s.terrain);
      }
    } catch { /* fallback without terrain */ }
  }
  fs.writeFileSync(path.join(mapDir, 'surfaces.json'), JSON.stringify(out, null, 1));
}

// ---- Lighting + EnvRef helpers ----
const I3LIGHTOBJECT_CLASS_HASH = 0xd966c30d;
const f32 = (b, o) => +b.readFloatLE(o).toFixed(6);
const rgba = (b, o) => [f32(b, o), f32(b, o + 4), f32(b, o + 8), f32(b, o + 12)];
const BLOCK = { DXT1: 8, DXT3: 16, DXT5: 16 };

function findCubeDds(d) {
  for (let q = d.indexOf('DDS '); q >= 0; q = d.indexOf('DDS ', q + 4)) {
    if (q + 128 > d.length || d.readUInt32LE(q + 4) !== 124 || (d.readUInt32LE(q + 112) & 0xfe00) !== 0xfe00) continue;
    const h = d.readUInt32LE(q + 12), w = d.readUInt32LE(q + 16), mips = Math.max(1, d.readUInt32LE(q + 28));
    const cc = d.toString('latin1', q + 84, q + 88), blk = BLOCK[cc];
    if (!blk) continue;
    let face = 0;
    for (let m = 0; m < mips; m++) face += Math.max(1, (Math.max(1, w >> m) + 3) >> 2) * Math.max(1, (Math.max(1, h >> m) + 3) >> 2) * blk;
    const end = q + 128 + face * 6;
    if (end > d.length) continue;
    return { buf: d.subarray(q, end), w, h, mips, cc };
  }
  return null;
}

function packFiles(file) {
  if (!fs.existsSync(file)) return [];
  const d = fs.readFileSync(file);
  const out = [];
  try {
    for (const n of parsePack(d).nodes) {
      if (!n.indexOk) continue;
      for (const f of n.files) {
        let buf = d.subarray(f.offset, f.offset + f.size);
        if (f.attr) buf = decodeContent(buf, f.attr) ?? buf;
        out.push({ name: `${n.path}/${f.name}`, buf });
      }
    }
  } catch { /* raw only */ }
  out.push({ name: `<raw ${path.basename(file)}>`, buf: d });
  return out;
}

function readLight(files) {
  const hit = files.find((f) => /\/Light\/[^/]*\.i3Light$/i.test(f.name) || /Light\/\d+\.i3r2$/i.test(f.name));
  if (!hit) return null;
  const r = readI3R2(hit.buf);
  const la = r.objects.find((o) => o.cls === 'i3LightAttr');
  const lo = r.objects.find((o) => o.cls === 'i3LightObject');
  if (!la) return null;
  const b = hit.buf, o = la.off;
  let name = path.basename(hit.name).replace(/\.i3Light$/i, '');
  if (lo && b[lo.off] > 0 && b[lo.off] < 64) {
    const n = b.toString('latin1', lo.off + 1, lo.off + 1 + b[lo.off]);
    if (/^[\x20-\x7e]+$/.test(n)) name = n;
  }
  return {
    file: hit.name, name, persistType: b.readUInt16LE(o),
    diffuse: rgba(b, o + 0x12), specular: rgba(b, o + 0x22),
    innerAngle: f32(b, o + 0x3e), outerAngle: f32(b, o + 0x42),
    shadowMapSize: b.readUInt32LE(o + 0x46), range: f32(b, o + 0x4a),
  };
}

function readLightTransform(files, lightName) {
  const cands = [];
  for (const f of files) {
    const b = f.buf;
    for (let p = 4; p + 44 <= b.length; p++) {
      if (b.readUInt32LE(p) !== I3LIGHTOBJECT_CLASS_HASH) continue;
      const pos = [f32(b, p + 4), f32(b, p + 8), f32(b, p + 12)];
      const q = [f32(b, p + 16), f32(b, p + 20), f32(b, p + 24), f32(b, p + 28)];
      const s = [f32(b, p + 32), f32(b, p + 36), f32(b, p + 40)];
      if (![...pos, ...q, ...s].every(Number.isFinite) || Math.abs(Math.hypot(...q) - 1) > 1e-3) continue;
      const tail = b.toString('latin1', p + 44, Math.min(b.length, p + 140));
      const m = tail.match(/[A-Za-z0-9_]*Light[A-Za-z0-9_]*/);
      cands.push({ file: f.name, offset: p - 4, name: m ? m[0] : null, pos, quat: q, scale: s });
    }
    if (cands.length) break;
  }
  return cands.find((c) => c.name === lightName) ?? cands.find((c) => c.name && lightName && c.name.startsWith(lightName)) ?? cands[0] ?? null;
}

const zAxis = ([x, y, z, w]) => {
  const v = [2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)];
  const l = Math.hypot(...v) || 1;
  return v.map((c) => +(c / l).toFixed(6));
};

function readWorld(files) {
  for (const f of files) {
    let blobs;
    try { blobs = scanI3R2(f.buf); } catch { continue; }
    for (const r of blobs) {
      const w = r.objects.find((o) => o.cls === 'i3World');
      if (!w) continue;
      const b = f.buf, at = b.indexOf('WRD2', w.off, 'latin1');
      if (at < 0 || at > w.off + w.size) continue;
      const fog = [0, 1].map((i) => {
        const o = at + 0x2c + i * 0x1c;
        return {
          index: i, target: i === 0 ? 'world' : 'sky',
          enable: b[o] !== 0, mode: b[o + 1], modeName: ['NONE', 'EXP', 'EXP2', 'LINEAR'][b[o + 1]] ?? String(b[o + 1]),
          color: [b[o + 4], b[o + 5], b[o + 6], b[o + 7]],
          density: f32(b, o + 8), near: f32(b, o + 12), far: f32(b, o + 16),
        };
      });
      const mats = r.objects.filter((o) => o.cls === 'i3MaterialAttr' && o.size >= 68).map((o) => ({
        ambient: rgba(b, o.off), diffuse: rgba(b, o.off + 16), specular: rgba(b, o.off + 32), emissive: rgba(b, o.off + 48), shininess: f32(b, o.off + 64),
      }));
      const af = r.objects.find((o) => o.cls === 'i3AlphaFuncAttr');
      return { file: f.name, fog, materials: mats, alphaFunc: af ? { ref: b[af.off], func: b[af.off + 4] } : null };
    }
  }
  return null;
}

function readLightVolume(files, pack) {
  const hit = files.find((f) => new RegExp(`${pack}(_Col)?_Light\\.i3s$`, 'i').test(f.name));
  if (!hit) return null;
  const b = hit.buf, r = readI3R2(b);
  const positions = [], tris = [], colors = [];
  const vecCache = new Map();
  const vec3Array = (id) => {
    if (vecCache.has(id)) return vecCache.get(id);
    const o = r.byId.get(id);
    if (!o || o.cls !== 'i3Vector3Array') return null;
    const n = b.readUInt32LE(o.off), base = positions.length / 3;
    for (let i = 0; i < n; i++) positions.push(+b.readFloatLE(o.off + 4 + i * 12).toFixed(4), +b.readFloatLE(o.off + 8 + i * 12).toFixed(4), +b.readFloatLE(o.off + 12 + i * 12).toFixed(4));
    const v = { base, n };
    vecCache.set(id, v);
    return v;
  };
  let meshes = 0, bad = 0;
  for (const o of r.objects) {
    if (o.cls !== 'i3CollideeMesh') continue;
    const ver = b.readUInt16LE(o.off), posId = b.readUInt32LE(o.off + 2), triCount = b.readUInt32LE(o.off + 10);
    if (ver !== 5) { bad++; continue; }
    const va = vec3Array(posId);
    if (!va) { bad++; continue; }
    let p = o.off + 14 + 0x20;
    for (let t = 0; t < triCount; t++, p += 0x18) {
      const i0 = b.readUInt32LE(p), i1 = b.readUInt32LE(p + 4), i2 = b.readUInt32LE(p + 8);
      if (i0 >= va.n || i1 >= va.n || i2 >= va.n) { bad++; continue; }
      tris.push(va.base + i0, va.base + i1, va.base + i2);
      colors.push(b[p + 0x14], b[p + 0x15], b[p + 0x16]);
    }
    meshes++;
  }
  return { file: hit.name, meshes, skipped: bad, positions, tris, colors };
}

function writeLightingAndEnvRef(mapDir, id, packName) {
  const stageKey = Object.keys(STAGE_ALL).find((k) => k.toLowerCase() === packName.toLowerCase() && typeof STAGE_ALL[k] === 'object');
  const st = stageKey ? STAGE_ALL[stageKey] : null;
  const P = (s) => path.join(PACK_DIR, `${packName}${s}.i3Pack`);
  const sub = packFiles(P('_SubData')), scene = packFiles(P('_Scene')), world = packFiles(P(''));
  const cube = fs.existsSync(P('')) ? findCubeDds(fs.readFileSync(P(''))) : null;
  if (cube) fs.writeFileSync(path.join(mapDir, 'env_ref.dds'), cube.buf);

  if (!st) return { stageKey: null, stageUid: null };
  const light = readLight(sub);
  const xf = light ? readLightTransform(scene, light.name) : null;
  const w = readWorld(world);
  const lv = readLightVolume([...sub, ...packFiles(P('_Col'))], packName);
  const c255 = (c) => Array.isArray(c) ? c.slice(0, 3).map((v) => +(v / 255).toFixed(6)) : [0.5, 0.5, 0.5];
  const J = {
    map: id,
    sources: { packDir: 'PBSea3123/Pack', stage: `Stage.pef [${stageKey}] (pef-br3123/Stage.json)`, light: light?.file ?? null, transform: xf ? `${xf.file} @${xf.offset}` : null, world: w?.file ?? null, lightVolume: lv?.file ?? null },
    ambient: c255(st.Ambient),
    ambientI3Color: st.Ambient ?? [128, 128, 128, 255],
    defaultDiffuse: c255(st.DefaultDiffuse),
    defaultDiffuseI3Color: st.DefaultDiffuse ?? [60, 60, 60, 255],
    camFar: st.CamFar ?? null,
    light: light && { name: light.name, persistType: light.persistType, diffuse: light.diffuse, specular: light.specular, range: light.range, shadowMapSize: light.shadowMapSize, position: xf?.pos ?? null, quat: xf?.quat ?? null, dirToLight: xf ? zAxis(xf.quat) : [0, 0, 1] },
    fog: w?.fog ?? [],
    worldMaterials: w?.materials ?? [],
    alphaFunc: w?.alphaFunc ?? null,
    lightVolume: lv && { meshes: lv.meshes, triangles: lv.tris.length / 3, skipped: lv.skipped, positions: lv.positions, tris: lv.tris, colors: lv.colors },
    ...(cube ? { envRef: 'env_ref.dds' } : {}),
  };
  fs.writeFileSync(path.join(mapDir, 'lighting.json'), JSON.stringify(J));
  return { stageKey, stageUid: st.StageUID ?? null };
}

// ---- Staged NavGraph baker (runs in --bake mode) ----
async function bakeNavForMap(mapId) {
  process.env.PB_PUBLIC_DIR = STAGED_ROOT;
  const { installNodeEnv, buildNodeLevel } = await import(pathToFileURL(path.join(WEB_ROOT, 'src/game/dev/navLevel.node.ts')).href);
  installNodeEnv();
  const { NavGraph } = await import(pathToFileURL(path.join(WEB_ROOT, 'src/game/navGraph.ts')).href);
  const lvl = await buildNodeLevel(mapId);
  const { bounds, spawns } = lvl.meta;
  if (!bounds) return { map: mapId, skipped: 'no bounds' };
  const seeds = spawns.map((s) => s.feet);
  const graph = NavGraph.build(lvl.world, lvl.R, bounds, seeds);
  if (graph.size < 20) return { map: mapId, skipped: `only ${graph.size} nodes` };
  const buf = Buffer.from(graph.toBuffer(bounds, seeds));
  fs.writeFileSync(path.join(MAPS_ROOT, mapId, 'navgraph.bin'), buf);
  return { map: mapId, nodes: graph.size, bytes: buf.length };
}

// ---- Single map worker (--one <PackName>) ----
function exportOneBase(packName) {
  const id = packName.toLowerCase();
  const mapDir = path.join(MAPS_ROOT, id);
  const { summary: s } = exportVisual(packName, { packDir: PACK_DIR, outRoot: MAPS_ROOT, dirName: id, log: () => {} });
  execFileSync(process.execPath, [path.join(TOOLS, 'export-collision.mjs'), packName, '--pack-dir', PACK_DIR, '--out', MAPS_ROOT, '--name', id], { stdio: 'pipe' });
  writeSurfaces(mapDir, packName);
  const lt = writeLightingAndEnvRef(mapDir, id, packName);
  console.log(`MAP_OK ${JSON.stringify({ id, pack: packName, s, lt })}`);
}

const argv = process.argv.slice(2);
if (argv[0] === '--one') {
  try { exportOneBase(argv[1]); } catch (e) { console.error(`MAP_ERR ${argv[1]}: ${e.message}`); process.exit(1); }
  process.exit(0);
}
if (argv[0] === '--bake') {
  try {
    const r = await bakeNavForMap(argv[1]);
    console.log('BAKE ' + JSON.stringify(r));
  } catch (e) { console.error(`BAKE_ERR ${argv[1]}: ${e.stack}`); process.exit(1); }
  process.exit(0);
}

// ---- Main orchestrator ----
function runPool(flag, items, jobs, timeoutMs = 45000) {
  return new Promise((resolve) => {
    let next = 0, active = 0;
    const res = [];
    const pump = () => {
      while (active < jobs && next < items.length) {
        const item = items[next++];
        const c = spawn(process.execPath, [fileURLToPath(import.meta.url), flag, item], { stdio: ['ignore', 'pipe', 'pipe'] });
        let out = '', err = '', timedOut = false;
        const timer = setTimeout(() => { timedOut = true; try { c.kill('SIGKILL'); } catch {} }, timeoutMs);
        c.stdout.on('data', (d) => { out += d; });
        c.stderr.on('data', (d) => { err += d; });
        c.on('close', (code) => {
          clearTimeout(timer);
          res.push({ item, code: timedOut ? 124 : code, out, err: timedOut ? `Timed out after ${timeoutMs}ms` : err });
          active--;
          pump();
        });
        active++;
      }
      if (active === 0 && next >= items.length) resolve(res);
    };
    pump();
  });
}

const indexFile = path.join(MAPS_ROOT, 'index.json');
const existingIndex = JSON.parse(fs.readFileSync(indexFile, 'utf8'));
const existingIds = new Set(existingIndex.map((m) => m.id.toLowerCase()));

const packs = fs.readdirSync(PACK_DIR);
const packSet = new Set(packs.map((p) => p.toLowerCase()));
const all3123 = packs
  .filter((p) => /_Col\.i3Pack$/i.test(p))
  .map((p) => p.replace(/_Col\.i3Pack$/i, ''))
  .filter((m) => packSet.has(`${m.toLowerCase()}.i3pack`))
  .sort();

const resumeMode = argv.includes('--resume');
const todo = all3123.filter((m) => !existingIds.has(m.toLowerCase()));
console.log(`Baseline maps: ${existingIndex.length}. PB Sea v3.123 maps: ${all3123.length}. New candidates: ${todo.length}`);

// In --resume mode, restore any already-exported maps from REJECTED_DIR that failed only on --bake
const readyFromResume = [];
if (resumeMode && fs.existsSync(REJECTED_DIR)) {
  for (const dir of fs.readdirSync(REJECTED_DIR)) {
    const src = path.join(REJECTED_DIR, dir);
    if (fs.existsSync(path.join(src, 'visual.glb')) && fs.existsSync(path.join(src, 'collision.glb')) && fs.existsSync(path.join(src, 'props.json'))) {
      const dst = path.join(MAPS_ROOT, dir);
      fs.rmSync(dst, { recursive: true, force: true });
      fs.renameSync(src, dst);
      const pack = todo.find((m) => m.toLowerCase() === dir.toLowerCase());
      if (pack) readyFromResume.push(pack);
    }
  }
  console.log(`Resumed ${readyFromResume.length} previously exported maps with props.json`);
}

const resumedSet = new Set(readyFromResume.map((m) => m.toLowerCase()));
const remainingTodo = resumeMode ? [] : todo.filter((m) => !resumedSet.has(m.toLowerCase()) && !/^Xmas_/i.test(m));

// Phase 1: Visual + Collision + Surfaces + Lighting + EnvRef
const baseResults = await runPool('--one', remainingTodo, JOBS, 120000);
const builtMaps = [];
const rejected = [];

for (const packName of readyFromResume) {
  const id = packName.toLowerCase();
  const stageKey = Object.keys(STAGE_ALL).find((k) => k.toLowerCase() === packName.toLowerCase() && typeof STAGE_ALL[k] === 'object');
  const stageUid = stageKey ? (STAGE_ALL[stageKey]?.StageUID ?? null) : null;
  builtMaps.push({ id, pack: packName, lt: { stageKey, stageUid }, resumed: true });
}

const newlyBuilt = [];
for (const r of baseResults) {
  const id = r.item.toLowerCase();
  const line = r.out.split('\n').find((l) => l.startsWith('MAP_OK '));
  if (r.code !== 0 || !line) {
    rejected.push({ id, pack: r.item, reason: (r.err || r.out).trim().slice(0, 200) });
    fs.rmSync(path.join(MAPS_ROOT, id), { recursive: true, force: true });
    continue;
  }
  const info = JSON.parse(line.slice(7));
  const s = info.s;
  if (!s.check.ok || s.tris <= 0 || s.skipped.untrustedIIA2 > 0 || s.skipped.keyedTris > s.tris * 0.05) {
    rejected.push({ id, pack: r.item, reason: `visual gate failed: ok=${s.check.ok} tris=${s.tris} untrustedIIA2=${s.skipped.untrustedIIA2} keyedTris=${s.skipped.keyedTris}` });
    fs.mkdirSync(REJECTED_DIR, { recursive: true });
    fs.rmSync(path.join(REJECTED_DIR, id), { recursive: true, force: true });
    fs.renameSync(path.join(MAPS_ROOT, id), path.join(REJECTED_DIR, id));
    continue;
  }
  builtMaps.push(info);
  newlyBuilt.push(info);
}
console.log(`Phase 1 (visual/col/light): ${newlyBuilt.length} newly passed (+ ${readyFromResume.length} resumed = ${builtMaps.length}), ${rejected.length} rejected`);

// Phase 2: Props (export-props.mjs in single pass over PB Sea v3.123 for newlyBuilt only)
if (newlyBuilt.length) {
  console.log(`Phase 2: Exporting GINS props & objects for ${newlyBuilt.length} newly built maps...`);
  execFileSync(process.execPath, [path.join(TOOLS, 'export-props.mjs'), '--pack-dir', PACK_DIR, ...newlyBuilt.map((m) => m.pack)], {
    stdio: 'inherit',
    env: { ...process.env, PB_ASSETS: ASSETS_ROOT, PB_WEB: WEB_ROOT },
  });
}

// Phase 3: Bake navgraph.bin for new maps
console.log(`Phase 3: Baking navgraph.bin for ${builtMaps.length} new maps...`);
const bakeResults = await runPool('--bake', builtMaps.map((m) => m.id), JOBS, 90000);
const bakeMap = new Map();
for (const r of bakeResults) {
  const line = r.out.split('\n').find((l) => l.startsWith('BAKE '));
  bakeMap.set(r.item, line ? JSON.parse(line.slice(5)) : { error: r.err.trim().slice(0, 200) });
}

// Phase 4: Strict Final Gate & Index Merge
const r2 = (v) => v.map((x) => +x.toFixed(2));
const acceptedEntries = [];
const maxExistingId = existingIndex.reduce((mx, m) => Math.max(mx, Number(m.mapId) || 0), 100);
let nextSynthId = maxExistingId + 1;
const usedMapIds = new Set(existingIndex.map((m) => m.mapId).filter((x) => x != null));

for (const info of builtMaps) {
  const { id, pack, lt } = info;
  const mapDir = path.join(MAPS_ROOT, id);
  const visCheck = checkGLB(path.join(mapDir, 'visual.glb'));
  const colJsonPath = path.join(mapDir, 'collision.json');
  const colGlbPath = path.join(mapDir, 'collision.glb');
  const navPath = path.join(mapDir, 'navgraph.bin');
  const col = fs.existsSync(colJsonPath) ? JSON.parse(fs.readFileSync(colJsonPath, 'utf8')) : null;
  const colGlbOk = fs.existsSync(colGlbPath) && fs.readFileSync(colGlbPath).toString('latin1', 0, 4) === 'glTF';
  const navBytes = fs.existsSync(navPath) ? fs.statSync(navPath).size : 0;
  const bake = bakeMap.get(id);

  const sp = (col?.respawns || []).filter((p) => p.pos);
  const inside = sp.filter((p) => p.pos.every((v, k) => v >= visCheck.bounds.min[k] - 1 && v <= visCheck.bounds.max[k] + 1)).length;
  const dMin = col?.bounds ? r2(visCheck.bounds.min.map((v, k) => v - col.bounds.min[k])) : null;
  const dMax = col?.bounds ? r2(visCheck.bounds.max.map((v, k) => v - col.bounds.max[k])) : null;
  const colInside = dMin && dMax ? (dMin.every((v) => v <= 1) && dMax.every((v) => v >= -1)) : null;

  const failReason = !visCheck.ok ? `visCheck: ${visCheck.errors.join('; ')}`
    : !colGlbOk || !(col?.shapes?.length) ? 'missing/empty collision.glb'
    : sp.length === 0 || inside === 0 ? `no valid respawns (${inside}/${sp.length})`
    : navBytes <= 20 ? `navgraph failed (${JSON.stringify(bake)})`
    : null;

  if (failReason) {
    rejected.push({ id, pack, reason: failReason });
    fs.mkdirSync(REJECTED_DIR, { recursive: true });
    fs.rmSync(path.join(REJECTED_DIR, id), { recursive: true, force: true });
    fs.renameSync(mapDir, path.join(REJECTED_DIR, id));
    continue;
  }

  let mapId = lt.stageUid && !usedMapIds.has(lt.stageUid) ? lt.stageUid : null;
  if (mapId == null) {
    while (usedMapIds.has(nextSynthId)) nextSynthId++;
    mapId = nextSynthId++;
  }
  usedMapIds.add(mapId);

  acceptedEntries.push({
    id,
    pack,
    mapId,
    mapIdSource: lt.stageUid ? 'Stage.pef StageUID (3.123)' : 'synthetic-3123',
    name: pack,
    nameEn: pack,
    source: 'br3123',
    tris: visCheck.tris,
    collisionTris: col?.tris ?? null,
    bounds: { min: r2(visCheck.bounds.min), max: r2(visCheck.bounds.max) },
    respawns: sp.length,
    teams: { red: sp.filter((p) => p.team === 'red').length, blue: sp.filter((p) => p.team === 'blue').length },
    respawnSource: col?.respawnSource ? 'generated' : 'GINS',
    check: { visual: visCheck.ok, collisionGlb: colGlbOk, respawnsInside: `${inside}/${sp.length}`, collisionInsideVisual: colInside, dMin, dMax },
  });
}

const mergedIndex = [...existingIndex, ...acceptedEntries].sort((a, b) => a.id.localeCompare(b.id));
fs.writeFileSync(indexFile, JSON.stringify(mergedIndex, null, 1));

// Also update bombsites.json for newly accepted maps that have BombPosition_A/B in Stage.json
const bombsPath = path.join(ASSETS_ROOT, 'cross', 'maps', 'bombsites.json');
if (fs.existsSync(bombsPath)) {
  const bombs = JSON.parse(fs.readFileSync(bombsPath, 'utf8'));
  const present = (p) => Array.isArray(p) && !(p[0] === 0 && p[1] === 0 && p[2] === 0);
  for (const e of acceptedEntries) {
    if (bombs.maps[e.id]) continue;
    const stKey = Object.keys(STAGE_ALL).find((k) => k.toLowerCase() === e.pack.toLowerCase() && typeof STAGE_ALL[k] === 'object');
    const st = stKey && STAGE_ALL[stKey];
    if (!st) continue;
    const A = st.BombPosition_A, B = st.BombPosition_B;
    if (!present(A) && !present(B)) continue;
    const sites = [A, B].map((p, i) => (present(p) ? { area: i, pos: p, floor: st[`BombFloorOnMiniMap_${'AB'[i]}`] ?? 0, floorDy: 0 } : null));
    bombs.maps[e.id] = { stage: stKey, mapId: e.mapId, sites };
  }
  fs.writeFileSync(bombsPath, JSON.stringify(bombs, null, 1));
}

fs.writeFileSync(path.join(STAGED_ROOT, 'logs', 'port-maps-3123.json'), JSON.stringify({ baseline: existingIndex.length, accepted: acceptedEntries.length, rejected }, null, 2));
console.log(`Maps porting finished: baseline=${existingIndex.length}, newlyAccepted=${acceptedEntries.length}, total=${mergedIndex.length}, rejected=${rejected.length}`);
for (const r of rejected) console.log(`  REJECTED ${r.id}: ${r.reason}`);
