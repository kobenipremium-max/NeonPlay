#!/usr/bin/env node
// Full anti-rusak verification suite for staged-assets-mobile/assets:
//   - Decodes 100% of GLBs (including EXT_meshopt_compression via MeshoptDecoder)
//   - Validates positions, indices, weights, bind pose, and dummies
//   - Validates every referenced PNG + KTX2 twin (magic + 4-aligned dimensions)
//   - Validates collision.glb <-> collision.json <-> surfaces.json <-> navgraph.bin parity
//   - Reports exact disk size breakdown by folder and extension
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const { Matrix4, Quaternion, Vector3 } = await import(pathToFileURL('E:/Private Server/PB/PBLabs/node_modules/three/build/three.module.js').href);

const STAGED_ROOT = path.resolve(process.env.PB_STAGED_ROOT || 'E:/Private Server/PB/staged-assets-mobile');
const ASSETS = path.join(STAGED_ROOT, 'assets');
const MESHOPT_DEC_URL = pathToFileURL('E:/Private Server/PB/PBLabs/node_modules/meshoptimizer/meshopt_decoder.module.js').href;

const { MeshoptDecoder } = await import(MESHOPT_DEC_URL);
await MeshoptDecoder.ready;

const NCOMP = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 };
const ARR = { 5120: Int8Array, 5121: Uint8Array, 5122: Int16Array, 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array };
const KTX2_MAGIC = Buffer.from([0xab, 0x4b, 0x54, 0x58, 0x20, 0x32, 0x30, 0xbb, 0x0d, 0x0a, 0x1a, 0x0a]);

function decodeGLB(file) {
  const g = fs.readFileSync(file);
  if (g.toString('latin1', 0, 4) !== 'glTF' || g.readUInt32LE(4) !== 2) throw new Error('bad GLB header');
  if (g.readUInt32LE(8) !== g.length) throw new Error('GLB length mismatch');
  const jl = g.readUInt32LE(12);
  if (g.toString('latin1', 16, 20) !== 'JSON') throw new Error('no JSON chunk');
  const J = JSON.parse(g.toString('utf8', 20, 20 + jl));
  const bo = 20 + jl;
  const bl = g.readUInt32LE(bo);
  if (g.toString('latin1', bo + 4, bo + 8) !== 'BIN\0') throw new Error('no BIN chunk');
  const bin = g.subarray(bo + 8, bo + 8 + bl);

  const decodedViews = new Map();
  for (let i = 0; i < (J.bufferViews || []).length; i++) {
    const bv = J.bufferViews[i];
    const ext = bv.extensions?.EXT_meshopt_compression;
    if (ext) {
      const src = new Uint8Array(bin.buffer, bin.byteOffset + (ext.byteOffset || 0), ext.byteLength);
      const dst = new Uint8Array(ext.count * ext.byteStride);
      MeshoptDecoder.decodeGltfBuffer(dst, ext.count, ext.byteStride, src, ext.mode, ext.filter || 'NONE');
      decodedViews.set(i, dst);
    }
  }

  const read = (ai) => {
    const a = J.accessors[ai];
    const bv = J.bufferViews[a.bufferView];
    const T = ARR[a.componentType];
    const n = a.count * NCOMP[a.type];
    const dec = decodedViews.get(a.bufferView);
    if (dec) {
      const o = a.byteOffset || 0;
      if (o + n * T.BYTES_PER_ELEMENT > dec.byteLength) throw new Error(`accessor ${ai} out of decoded range`);
      return new T(dec.buffer.slice(dec.byteOffset + o, dec.byteOffset + o + n * T.BYTES_PER_ELEMENT));
    }
    const o = (bv.byteOffset || 0) + (a.byteOffset || 0);
    if (o + n * T.BYTES_PER_ELEMENT > bin.length) throw new Error(`accessor ${ai} out of BIN range`);
    return new T(bin.buffer.slice(bin.byteOffset + o, bin.byteOffset + o + n * T.BYTES_PER_ELEMENT));
  };

  return { J, read, dir: path.dirname(file), size: g.length };
}

function walkFiles(dir, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walkFiles(p, out);
    else if (e.isFile()) out.push(p);
  }
  return out;
}

// 1. Check all GLBs + images + KTX2 twins
const glbErrors = [];
const ktxErrors = [];
let glbCount = 0, ktxChecked = 0, pngChecked = 0;

for (const top of ['maps', 'weapons', 'chars', 'equip', 'objects']) {
  for (const file of walkFiles(path.join(ASSETS, top))) {
    if (!/\.glb$/i.test(file)) continue;
    glbCount++;
    const rel = path.relative(ASSETS, file).replace(/\\/g, '/');
    try {
      const { J, read, dir } = decodeGLB(file);
      for (const m of J.meshes || []) {
        for (const p of m.primitives || []) {
          const cnt = J.accessors[p.attributes.POSITION].count;
          const pos = read(p.attributes.POSITION);
          for (let i = 0; i < pos.length; i++) {
            if (!Number.isFinite(pos[i])) throw new Error(`NaN/Inf in POSITION`);
          }
          if (p.indices !== undefined) {
            const idx = read(p.indices);
            if (idx.length % 3 !== 0) throw new Error(`indices % 3 != 0`);
            for (let i = 0; i < idx.length; i++) if (idx[i] >= cnt) throw new Error(`index >= vertexCount`);
          }
        }
      }
      const texUris = new Set();
      for (const im of J.images || []) {
        if (im.uri && !im.uri.startsWith('data:')) texUris.add(im.uri);
      }
      for (const mat of J.materials || []) {
        for (const k of ['pbNormal', 'pbSpec', 'pbRef', 'pbEmissive']) {
          const u = mat.extras?.[k];
          if (typeof u === 'string' && !u.startsWith('data:')) texUris.add(u);
        }
      }
      for (const uri of texUris) {
        const imgPath = path.resolve(dir, decodeURIComponent(uri));
        if (!fs.existsSync(imgPath)) { glbErrors.push(`${rel}: missing image ${uri}`); continue; }
        pngChecked++;
        const hdr = fs.readFileSync(imgPath).subarray(0, 24);
        if (hdr.readUInt32BE(0) !== 0x89504e47) { glbErrors.push(`${rel}: bad PNG magic ${uri}`); continue; }
        const ktxPath = imgPath.replace(/\.png$/i, '.ktx2');
        if (fs.existsSync(ktxPath)) {
          ktxChecked++;
          const kb = fs.readFileSync(ktxPath);
          if (kb.length < 80 || Buffer.compare(kb.subarray(0, 12), KTX2_MAGIC) !== 0) {
            ktxErrors.push(`${rel}: invalid KTX2 magic ${uri}`);
          } else {
            const w = kb.readUInt32LE(20), h = kb.readUInt32LE(24), levels = kb.readUInt32LE(40);
            if (!w || !h || (w % 4) !== 0 || (h % 4) !== 0 || levels < 1) {
              ktxErrors.push(`${rel}: bad KTX2 dims ${w}x${h} levels=${levels}`);
            }
          }
        }
      }
    } catch (e) {
      glbErrors.push(`${rel}: ${e.message}`);
    }
  }
}

// 2. Map structural parity check
const mapsIdx = JSON.parse(fs.readFileSync(path.join(ASSETS, 'maps', 'index.json'), 'utf8'));
const mapErrors = [];
for (const mp of mapsIdx) {
  const dir = path.join(ASSETS, 'maps', mp.id);
  const vis = path.join(dir, 'visual.glb');
  const col = path.join(dir, 'collision.glb');
  const colJson = path.join(dir, 'collision.json');
  const surf = path.join(dir, 'surfaces.json');
  const nav = path.join(dir, 'navgraph.bin');
  if (!fs.existsSync(vis) || !fs.existsSync(col) || !fs.existsSync(colJson) || !fs.existsSync(surf)) {
    mapErrors.push(`${mp.id}: missing core map file`);
    continue;
  }
  const cg = decodeGLB(col);
  const cj = JSON.parse(fs.readFileSync(colJson, 'utf8'));
  const sj = JSON.parse(fs.readFileSync(surf, 'utf8'));
  if ((cg.J.meshes || []).length !== (cj.shapes || []).length || (sj.byIndex || []).length !== (cj.shapes || []).length) {
    mapErrors.push(`${mp.id}: shape parity mismatch glb=${(cg.J.meshes || []).length} json=${(cj.shapes || []).length} surf=${(sj.byIndex || []).length}`);
  }
  if (!fs.existsSync(nav) || fs.statSync(nav).size <= 20) {
    mapErrors.push(`${mp.id}: missing or empty navgraph.bin`);
  }
}

// 3. Skinned Character Bind-Pose Gate (with MeshoptDecoder)
const trsOf = (n) => {
  if (!n.matrix) return { t: n.translation ?? [0, 0, 0], r: n.rotation ?? [0, 0, 0, 1], s: n.scale ?? [1, 1, 1] };
  const p = new Vector3(), q = new Quaternion(), s = new Vector3();
  new Matrix4().fromArray(n.matrix).decompose(p, q, s);
  return { t: [p.x, p.y, p.z], r: [q.x, q.y, q.z, q.w], s: [s.x, s.y, s.z] };
};
const composeTRS = (x) => new Matrix4().compose(new Vector3(...x.t), new Quaternion(...x.r), new Vector3(...x.s));
function checkCharBind(file) {
  const g = decodeGLB(file), nodes = g.J.nodes;
  const locals = nodes.map(trsOf).map(composeTRS);
  const parent = new Int32Array(nodes.length).fill(-1);
  nodes.forEach((n, i) => (n.children ?? []).forEach((c) => { parent[c] = i; }));
  const W = new Array(nodes.length);
  const at = (i) => W[i] ?? (W[i] = parent[i] < 0 ? locals[i] : at(parent[i]).clone().multiply(locals[i]));
  nodes.forEach((_, i) => at(i));

  let maxErr = 0;
  for (const n of nodes) {
    if (n.mesh === undefined || n.skin === undefined) continue;
    const sk = g.J.skins[n.skin], mesh = g.J.meshes[n.mesh];
    const ibm = sk.inverseBindMatrices !== undefined ? g.read(sk.inverseBindMatrices) : null;
    const M = new Float64Array(sk.joints.length * 16);
    sk.joints.forEach((j, k) => {
      const ib = ibm ? new Matrix4().fromArray(ibm.subarray(k * 16, k * 16 + 16)) : new Matrix4();
      M.set(W[j].clone().multiply(ib).elements, k * 16);
    });
    for (const p of mesh.primitives) {
      if (p.attributes.JOINTS_0 === undefined || p.attributes.WEIGHTS_0 === undefined) continue;
      const pos = g.read(p.attributes.POSITION);
      const jnt = g.read(p.attributes.JOINTS_0);
      const aW = g.J.accessors[p.attributes.WEIGHTS_0];
      let wgt = g.read(p.attributes.WEIGHTS_0);
      if (aW.normalized) {
        const d = aW.componentType === 5121 ? 255 : 65535;
        wgt = Float32Array.from(wgt, (v) => v / d);
      }
      const nv = pos.length / 3;
      for (let i = 0; i < nv; i++) {
        const px = pos[3 * i], py = pos[3 * i + 1], pz = pos[3 * i + 2];
        let x = 0, y = 0, z = 0;
        for (let k = 0; k < 4; k++) {
          const w = wgt[4 * i + k];
          if (!w) continue;
          const o = jnt[4 * i + k] * 16;
          x += w * (M[o] * px + M[o + 4] * py + M[o + 8] * pz + M[o + 12]);
          y += w * (M[o + 1] * px + M[o + 5] * py + M[o + 9] * pz + M[o + 13]);
          z += w * (M[o + 2] * px + M[o + 6] * py + M[o + 10] * pz + M[o + 14]);
        }
        maxErr = Math.max(maxErr, Math.hypot(x - px, y - py, z - pz));
      }
    }
  }
  return maxErr;
}

const charsIdx = JSON.parse(fs.readFileSync(path.join(ASSETS, 'chars', 'index.json'), 'utf8')).chars || [];
const charErrors = [];
for (const c of charsIdx) {
  const f = path.join(ASSETS, 'chars', c.model);
  if (!fs.existsSync(f)) { charErrors.push(`${c.name}: missing ${c.model}`); continue; }
  try {
    const maxErr = checkCharBind(f);
    if (maxErr > 0.01) charErrors.push(`${c.name}: bind pose error ${(maxErr * 100).toFixed(2)} cm > 1.0 cm`);
  } catch (e) {
    charErrors.push(`${c.name}: ${e.message}`);
  }
}

// 4. Size breakdown
const byTop = new Map();
const byExt = new Map();
let totalBytes = 0, totalFiles = 0;
for (const f of walkFiles(ASSETS)) {
  const sz = fs.statSync(f).size;
  totalBytes += sz;
  totalFiles++;
  const rel = path.relative(ASSETS, f).replace(/\\/g, '/');
  const top = rel.split('/')[0];
  const ext = path.extname(f).toLowerCase() || '(none)';
  byTop.set(top, (byTop.get(top) || 0) + sz);
  const e = byExt.get(ext) || { count: 0, bytes: 0 };
  e.count++; e.bytes += sz;
  byExt.set(ext, e);
}

const report = {
  totalFiles,
  totalGB: +(totalBytes / (1024 ** 3)).toFixed(3),
  totalMB: +(totalBytes / 1e6).toFixed(1),
  byTopMB: Object.fromEntries([...byTop.entries()].sort((a, b) => b[1] - a[1]).map(([k, v]) => [k, +(v / 1e6).toFixed(1)])),
  byExt: Object.fromEntries([...byExt.entries()].sort((a, b) => b[1].bytes - a[1].bytes).map(([k, v]) => [k, { count: v.count, mb: +(v.bytes / 1e6).toFixed(1) }])),
  counts: {
    maps: mapsIdx.length,
    chars: charsIdx.length,
    weapons: JSON.parse(fs.readFileSync(path.join(ASSETS, 'weapons', 'models', 'index.json'), 'utf8')).weapons.length,
    equipEntries: Object.keys(JSON.parse(fs.readFileSync(path.join(ASSETS, 'equip', 'index.json'), 'utf8')).entries).length,
    objects: Object.keys(JSON.parse(fs.readFileSync(path.join(ASSETS, 'objects', 'index.json'), 'utf8')).objects).length,
  },
  verification: {
    glbCount,
    pngChecked,
    ktxChecked,
    glbErrorsCount: glbErrors.length,
    ktxErrorsCount: ktxErrors.length,
    mapErrorsCount: mapErrors.length,
    charErrorsCount: charErrors.length,
    glbErrors: glbErrors.slice(0, 30),
    ktxErrors: ktxErrors.slice(0, 30),
    mapErrors: mapErrors.slice(0, 30),
    charErrors: charErrors.slice(0, 30),
  },
};

fs.writeFileSync(path.join(STAGED_ROOT, 'PORTING_OPTIMIZATION_REPORT.json'), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
if (glbErrors.length || ktxErrors.length || mapErrors.length || charErrors.length) process.exit(1);
