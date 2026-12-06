#!/usr/bin/env node
// Pure Known-Plaintext Attack (KPA, zero Viterbi) recovering exact 16-byte IIA2 base seed keys
// from shared baseline weapons (weapons/models/*.glb) and baseline maps (maps/*/visual.glb)
// against PB Sea v3.123 Pack/*.i3Pack.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { scanI3R2 } from '../i3r2/i3r2.mjs';
import { collectMeshes } from '../i3r2/scene.mjs';
import { readBody, collectBodyMeshes, xformPoint, IDENTITY } from '../i3r2/skin.mjs';
import { readGLB } from '../i3r2/skin-glb.mjs';
import { KEYS } from './decode-kpa.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const KPA_PATH = path.join(HERE, 'kpa-keys.json');
const PACK_DIR = path.resolve(process.env.PB_CLIENT_BR3123 || 'E:/Private Server/PB Sea v3.123', 'Pack');
const BASELINE_ASSETS = path.resolve(process.env.PB_BASELINE_ASSETS || 'E:/Private Server/PB/staged-assets-mobile/assets');

const S = [0, 0, 0, 1, -1, 1, -1, 0, 0, 0, 0, 0, 0, 1, -1, 0];
const BT = [
  () => 0, (j) => j, (j) => -j, (j) => -j, (j) => j, () => 0, () => 0, () => 0,
  () => 0, () => 0, (j, L) => j ^ L, (j, L) => -(j ^ L), () => 0, (j) => j, (j) => -j, () => 0,
];
const CT = [
  () => 0, () => 0, () => 0, () => 0, () => 0, () => 0, () => 0, (j, L) => L,
  (j) => j, (j, L) => L - j, () => 0, () => 0, (j, L) => j ^ L, () => 0, () => 0, (j, L) => j + L,
];

function preByte(e, j, L) {
  const q = j & 15;
  return ((e ^ (CT[q](j, L) & 255)) - (BT[q](j, L) & 255)) & 255;
}

const xformMap = (m, x, y, z) => [
  x * m[0] + y * m[4] + z * m[8] + m[12],
  x * m[1] + y * m[5] + z * m[9] + m[13],
  x * m[2] + y * m[6] + z * m[10] + m[14],
];

function det3(m) {
  const a = m[0], b = m[1], c = m[2], d = m[4], e = m[5], f = m[6], g = m[8], h = m[9], i = m[10];
  return a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
}

const qKey = (p, u, v) => `${Math.round(p[0] * 1000)},${Math.round(p[1] * 1000)},${Math.round(p[2] * 1000)}|${Math.round((u ?? 0) * 1000)},${Math.round((v ?? 0) * 1000)}`;

// votes[seed][q] -> Map(baseByte -> count)
const votes = new Map();
function vote(seed, q, baseByte) {
  if (!votes.has(seed)) votes.set(seed, Array.from({ length: 16 }, () => new Map()));
  const m = votes.get(seed)[q];
  m.set(baseByte, (m.get(baseByte) || 0) + 1);
}

function recordFromVertexMatch(ia, startIndex, idxGlb, posGlb, uvGlb, va, xformFn) {
  const bpi = ia.unit === 4 ? 4 : 2;
  const L = ia.count * bpi;
  if (L < 16 || !ia.key) return 0;

  // Build unique quantized pos+uv -> va vertex index s
  const vaCounts = new Map();
  const vaKeys = new Array(va.count);
  const uvArr = Array.isArray(va.uv) && Array.isArray(va.uv[0]?.constructor === Float32Array ? [va.uv[0]] : va.uv)
    ? (va.uv[0] instanceof Float32Array ? va.uv[0] : va.uv)
    : (va.uv instanceof Float32Array ? va.uv : null);
  for (let s = 0; s < va.count; s++) {
    const p = xformFn(va.pos[s * 3], va.pos[s * 3 + 1], va.pos[s * 3 + 2]);
    const k = qKey(p, uvArr ? uvArr[s * 2] : 0, uvArr ? uvArr[s * 2 + 1] : 0);
    vaKeys[s] = k;
    vaCounts.set(k, (vaCounts.get(k) || 0) + 1);
  }
  const vaKeyToS = new Map();
  for (let s = 0; s < va.count; s++) {
    if (vaCounts.get(vaKeys[s]) === 1) vaKeyToS.set(vaKeys[s], s);
  }

  const nv = posGlb.length / 3;
  const order = new Int32Array(nv).fill(-1);
  for (let r = 0; r < nv; r++) {
    const k = qKey(
      [posGlb[r * 3], posGlb[r * 3 + 1], posGlb[r * 3 + 2]],
      uvGlb ? uvGlb[r * 2] : 0,
      uvGlb ? uvGlb[r * 2 + 1] : 0,
    );
    const s = vaKeyToS.get(k);
    if (s !== undefined) order[r] = s;
  }

  const localVotes = [];
  let matched = 0;
  for (let i = 0; i < idxGlb.length; i++) {
    const s = order[idxGlb[i]];
    if (s < 0) continue;
    matched++;
    const j0 = (startIndex + i) * bpi;
    for (let b = 0; b < bpi; b++) {
      const j = j0 + b;
      const q = j & 15;
      const pByte = (s >>> (8 * b)) & 255;
      const pre = preByte(ia.bytes[j], j, L);
      const keff = (pre - (pByte ^ ((j + 1) & 255))) & 255;
      const base = (keff - S[q] * L) & 255;
      localVotes.push([q, base]);
    }
  }
  // Only trust this mesh match if >= 80% of its vertices matched unambiguously AND votes are self-consistent
  if (matched < idxGlb.length * 0.80) return 0;
  const perSlot = Array.from({ length: 16 }, () => new Set());
  for (const [q, b] of localVotes) perSlot[q].add(b);
  if (perSlot.some((set) => set.size > 1)) return 0; // any internal disagreement = mismatched mesh!
  for (const [q, b] of localVotes) vote(ia.key, q, b);
  return matched;
}

const packsLower = new Map(fs.readdirSync(PACK_DIR).map((f) => [f.toLowerCase(), f]));

// Pass 1: Baseline Weapons
const wIdx = JSON.parse(fs.readFileSync(path.join(BASELINE_ASSETS, 'weapons', 'models', 'index.json'), 'utf8')).weapons || [];
let wChecked = 0, wMatched = 0;
for (const w of wIdx) {
  if (w.skinOf || !w.pack) continue;
  const f = packsLower.get((w.pack.replace(/\.i3Pack$/i, '') + '.i3pack').toLowerCase());
  const glbPath = path.join(BASELINE_ASSETS, 'weapons', 'models', w.file);
  if (!f || !fs.existsSync(glbPath)) continue;
  const buf = fs.readFileSync(path.join(PACK_DIR, f));
  const sc = scanI3R2(buf).find((b) => b.objects.some((o) => o.cls === 'i3Body'));
  if (!sc) continue;
  let body, lod;
  try { body = readBody(buf, sc, sc.objects.find((o) => o.cls === 'i3Body')); lod = body.lods[0]; } catch { continue; }
  if (!lod) continue;
  const rawMeshes = collectBodyMeshes(buf, sc, lod.root).meshes.filter((m) => !/_Master$/i.test(m.name.split('/').pop()));
  const need = (ia) => ia && ia.key && (!KEYS.has(ia.key) || KEYS.get(ia.key).some((b) => b === null));
  if (!rawMeshes.some((m) => need(m.ia))) continue;
  wChecked++;
  const g = readGLB(glbPath);
  if ((g.J.meshes || []).length !== rawMeshes.length) continue;
  for (let k = 0; k < rawMeshes.length; k++) {
    const m = rawMeshes[k], gm = g.J.meshes[k], gp = gm.primitives?.[0];
    if (!need(m.ia) || !gp || gm.name !== m.name.split('/').pop()) continue;
    const idxGlb = g.read(gp.indices);
    if (idxGlb.length !== m.geo.primCount * 3) continue;
    const posGlb = g.read(gp.attributes.POSITION);
    const uvGlb = gp.attributes.TEXCOORD_0 !== undefined ? g.read(gp.attributes.TEXCOORD_0) : null;
    const mat = m.local === IDENTITY ? null : m.local;
    const xf = mat ? (x, y, z) => xformPoint(mat, x, y, z) : (x, y, z) => [x, y, z];
    wMatched += recordFromVertexMatch(m.ia, m.geo.startIndex, idxGlb, posGlb, uvGlb, m.va, xf);
  }
}
console.log(`Pass 1 (weapons): checked=${wChecked} keyed packs, matchedTriangles/indices=${wMatched}, seedsWithVotes=${votes.size}`);

// Pass 2: Baseline Maps
const mIdx = JSON.parse(fs.readFileSync(path.join(BASELINE_ASSETS, 'maps', 'index.json'), 'utf8'));
let mChecked = 0, mMatched = 0;
for (const mp of mIdx) {
  const f = packsLower.get((mp.pack + '.i3pack').toLowerCase());
  const glbPath = path.join(BASELINE_ASSETS, 'maps', mp.id, 'visual.glb');
  if (!f || !fs.existsSync(glbPath)) continue;
  const buf = fs.readFileSync(path.join(PACK_DIR, f));
  const sc = scanI3R2(buf).filter((b) => b.objects.some((o) => o.cls === 'i3Geometry')).sort((a, b) => b.objects.length - a.objects.length)[0];
  if (!sc) continue;
  const rawMeshes = collectMeshes(buf, sc);
  const need = (ia) => ia && ia.key && (!KEYS.has(ia.key) || KEYS.get(ia.key).some((b) => b === null));
  if (!rawMeshes.some((m) => need(m.ia))) continue;
  mChecked++;

  const byKey = new Map();
  for (const m of rawMeshes) {
    const key = `${m.name}\0${m.geo.primCount}`;
    if (!byKey.has(key)) byKey.set(key, []);
    byKey.get(key).push(m);
  }

  const g = readGLB(glbPath);
  for (const gm of g.J.meshes || []) {
    const srcs = gm.extras?.sources;
    if (!Array.isArray(srcs)) continue;
    for (let pi = 0; pi < gm.primitives.length; pi++) {
      const gp = gm.primitives[pi];
      const idxRaw = g.read(gp.indices);
      const candList = byKey.get(`${srcs[pi]}\0${idxRaw.length / 3}`);
      if (!candList || candList.length !== 1) continue;
      const m = candList[0];
      if (!need(m.ia)) continue;
      let idxGlb = idxRaw;
      if (det3(m.world) < 0) {
        idxGlb = Uint32Array.from(idxRaw);
        for (let t = 0; t + 2 < idxGlb.length; t += 3) {
          const tmp = idxGlb[t + 1]; idxGlb[t + 1] = idxGlb[t + 2]; idxGlb[t + 2] = tmp;
        }
      }
      const posGlb = g.read(gp.attributes.POSITION);
      const uvGlb = gp.attributes.TEXCOORD_0 !== undefined ? g.read(gp.attributes.TEXCOORD_0) : null;
      mMatched += recordFromVertexMatch(m.ia, m.geo.startIndex, idxGlb, posGlb, uvGlb, m.va, (x, y, z) => xformMap(m.world, x, y, z));
    }
  }
}
console.log(`Pass 2 (maps): checked=${mChecked} keyed maps, matchedIndices=${mMatched}, seedsWithVotes=${votes.size}`);

// Merge unanimous / strong-majority seeds into kpa-keys.json
const rawJson = JSON.parse(fs.readFileSync(KPA_PATH, 'utf8'));
let added = 0, upgraded = 0, conflicts = 0;
for (const [seed, slots] of votes) {
  const hexKey = seed.toString(16);
  const existing = KEYS.get(seed);
  const bytes = new Array(16);
  let complete = true;
  for (let q = 0; q < 16; q++) {
    const sorted = [...slots[q].entries()].sort((a, b) => b[1] - a[1]);
    if (!sorted.length) {
      if (existing?.[q] != null) { bytes[q] = existing[q]; continue; }
      complete = false;
      break;
    }
    const [topVal, topCnt] = sorted[0];
    const totalCnt = sorted.reduce((s, x) => s + x[1], 0);
    if (topCnt < 2 || topCnt / totalCnt < 0.95) {
      complete = false;
      conflicts++;
      break;
    }
    if (existing?.[q] != null && existing[q] !== topVal) {
      complete = false;
      conflicts++;
      break;
    }
    bytes[q] = topVal;
  }
  if (!complete) continue;
  const hexVal = bytes.map((b) => b.toString(16).padStart(2, '0')).join('');
  if (!rawJson[hexKey]) added++;
  else if (rawJson[hexKey] !== hexVal) upgraded++;
  rawJson[hexKey] = hexVal;
}

const ordered = Object.fromEntries(Object.entries(rawJson).sort((a, b) => parseInt(a[0], 16) - parseInt(b[0], 16)));
fs.writeFileSync(KPA_PATH, JSON.stringify(ordered, null, 2) + '\n');
console.log(`KPA harvest complete: totalSeeds=${Object.keys(ordered).length}, newlyAdded=${added}, upgradedPartial=${upgraded}, conflicts=${conflicts}`);
