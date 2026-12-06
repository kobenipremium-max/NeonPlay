#!/usr/bin/env node
// Step 1 FPS & Size Optimizer for PB Neon Staged Mobile Assets:
//   A) Prune & downscale ui/cross/loading/ (keep loading.png + active *_red.png -> max 512px)
//   B) Normalize map diffuse KTX2 -> 256x256 and lightmaps -> 512x512 so mapMerge collapses into 1 array per bucket
//   C) Offline static visual.glb same-material mesh merge + lossless Float32 EXT_meshopt_compression
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads';
import { fileURLToPath, pathToFileURL } from 'node:url';

const execFileAsync = promisify(execFile);
const TOOLS = path.resolve(path.dirname(fileURLToPath(import.meta.url)));
const STAGED_ROOT = path.resolve(process.env.PB_STAGED_ROOT || 'E:/Private Server/PB/staged-assets-mobile');
const ASSETS = path.join(STAGED_ROOT, 'assets');
const WEB_ROOT = path.resolve('E:/Private Server/PB/PBLabs');
const TOKTX = path.join(TOOLS, '.bin', 'ktx', 'bin', 'toktx.exe');
const THREE_URL = pathToFileURL(path.join(WEB_ROOT, 'node_modules/three/build/three.module.js')).href;
const MESHOPT_ENC_URL = pathToFileURL(path.join(WEB_ROOT, 'node_modules/meshoptimizer/meshopt_encoder.module.js')).href;
const MESHOPT_DEC_URL = pathToFileURL(path.join(WEB_ROOT, 'node_modules/meshoptimizer/meshopt_decoder.module.js')).href;

const { decodePNG } = await import(pathToFileURL(path.join(TOOLS, 'asset-lod/png.mjs')).href);
const { boxDownscale } = await import(pathToFileURL(path.join(TOOLS, 'asset-lod/resize.mjs')).href);
const { encodePNG } = await import(pathToFileURL(path.join(TOOLS, 'i3r2/skin-glb.mjs')).href);

const JOBS = Math.max(2, Math.min(12, os.availableParallelism()));

function stretchBilinearRgba(rgba, sw, sh, dw, dh) {
  if (sw === dw && sh === dh) return { rgba, w: sw, h: sh };
  const out = new Uint8Array(dw * dh * 4);
  for (let y = 0; y < dh; y++) {
    const sy = dh > 1 ? (y * (sh - 1)) / (dh - 1) : 0;
    const y0 = Math.floor(sy);
    const y1 = Math.min(sh - 1, y0 + 1);
    const fy = sy - y0;
    for (let x = 0; x < dw; x++) {
      const sx = dw > 1 ? (x * (sw - 1)) / (dw - 1) : 0;
      const x0 = Math.floor(sx);
      const x1 = Math.min(sw - 1, x0 + 1);
      const fx = sx - x0;
      const w00 = (1 - fx) * (1 - fy);
      const w10 = fx * (1 - fy);
      const w01 = (1 - fx) * fy;
      const w11 = fx * fy;
      const i00 = (y0 * sw + x0) * 4;
      const i10 = (y0 * sw + x1) * 4;
      const i01 = (y1 * sw + x0) * 4;
      const i11 = (y1 * sw + x1) * 4;
      const di = (y * dw + x) * 4;
      out[di] = Math.round(rgba[i00] * w00 + rgba[i10] * w10 + rgba[i01] * w01 + rgba[i11] * w11);
      out[di + 1] = Math.round(rgba[i00 + 1] * w00 + rgba[i10 + 1] * w10 + rgba[i01 + 1] * w01 + rgba[i11 + 1] * w11);
      out[di + 2] = Math.round(rgba[i00 + 2] * w00 + rgba[i10 + 2] * w10 + rgba[i01 + 2] * w01 + rgba[i11 + 2] * w11);
      out[di + 3] = Math.round(rgba[i00 + 3] * w00 + rgba[i10 + 3] * w10 + rgba[i01 + 3] * w01 + rgba[i11 + 3] * w11);
    }
  }
  return { rgba: out, w: dw, h: dh };
}

function hasRealAlpha(rgba) {
  for (let i = 3; i < rgba.length; i += 4) if (rgba[i] !== 255) return true;
  return false;
}

async function normalizeMapTexture(task, tmpDir) {
  const { pngPath, ktxPath, targetDim, fallbackDim } = task;
  const srcBuf = fs.readFileSync(pngPath);
  const dec = decodePNG(srcBuf);
  const ktxImg = stretchBilinearRgba(dec.rgba, dec.width, dec.height, targetDim, targetDim);
  const pngImg = stretchBilinearRgba(dec.rgba, dec.width, dec.height, fallbackDim, fallbackDim);
  const ktxPng = encodePNG(ktxImg.rgba, targetDim, targetDim, dec.hasAlpha && hasRealAlpha(ktxImg.rgba));
  const fallbackPng = encodePNG(pngImg.rgba, fallbackDim, fallbackDim, dec.hasAlpha && hasRealAlpha(pngImg.rgba));

  const uid = `${path.basename(pngPath, '.png')}_${Math.random().toString(36).slice(2, 9)}`;
  const tmpIn = path.join(tmpDir, `${uid}_in.png`);
  const tmpOut = path.join(tmpDir, `${uid}_out.ktx2`);
  fs.writeFileSync(tmpIn, ktxPng);
  try {
    await execFileAsync(TOKTX, [
      '--threads', '1', '--t2', '--encode', 'uastc',
      '--uastc_quality', '1', '--uastc_rdo_l', '1.5', '--zcmp', '15',
      '--genmipmap', '--assign_oetf', 'linear',
      tmpOut, tmpIn,
    ]);
    const ktxBuf = fs.readFileSync(tmpOut);
    fs.writeFileSync(ktxPath, ktxBuf);
    fs.writeFileSync(pngPath, fallbackPng);
    return { beforeKtx: task.beforeKtx, afterKtx: ktxBuf.length, beforePng: srcBuf.length, afterPng: fallbackPng.length };
  } finally {
    fs.rmSync(tmpIn, { force: true });
    fs.rmSync(tmpOut, { force: true });
  }
}

if (!isMainThread) {
  const { tmpDir } = workerData;
  parentPort.on('message', async ({ i, task }) => {
    try {
      const res = await normalizeMapTexture(task, tmpDir);
      parentPort.postMessage({ i, ok: true, res });
    } catch (e) {
      parentPort.postMessage({ i, ok: false, err: e.message, pngPath: task.pngPath });
    }
  });
} else {
  const { Matrix3, Matrix4, Quaternion, Vector3 } = await import(THREE_URL);
  const { MeshoptEncoder } = await import(MESHOPT_ENC_URL);
  const { MeshoptDecoder } = await import(MESHOPT_DEC_URL);
  await MeshoptEncoder.ready;
  await MeshoptDecoder.ready;

  // ---- A: Prune & resize ui/cross/loading/ ----
  console.log('Part A: Pruning & resizing ui/cross/loading/...');
  const mapsIdx = JSON.parse(fs.readFileSync(path.join(ASSETS, 'maps/index.json'), 'utf8'));
  const keptSlugs = new Set(['loading', 'redrock']);
  for (const m of mapsIdx) {
    keptSlugs.add(m.id.toLowerCase());
    if (m.id.toLowerCase() === 'construction') keptSlugs.add('redrock');
  }
  const accSrc = fs.readFileSync(path.join(WEB_ROOT, 'src/ui/accountScreen.ts'), 'utf8');
  for (const m of accSrc.matchAll(/slug:\s*"([^"]+)"/g)) keptSlugs.add(m[1].toLowerCase());

  const loadingDir = path.join(ASSETS, 'ui/cross/loading');
  let loadingPruned = 0, loadingKept = 0, loadingBefore = 0, loadingAfter = 0;
  for (const fn of fs.readdirSync(loadingDir)) {
    const abs = path.join(loadingDir, fn);
    if (!fs.statSync(abs).isFile()) continue;
    const sz = fs.statSync(abs).size;
    loadingBefore += sz;
    const lower = fn.toLowerCase();
    const isLoadingBase = lower === 'loading.png';
    const redMatch = lower.match(/^(.+)_red\.png$/);
    const keep = isLoadingBase || (redMatch && keptSlugs.has(redMatch[1]));
    if (!keep) {
      fs.rmSync(abs, { force: true });
      loadingPruned++;
      continue;
    }
    const dec = decodePNG(fs.readFileSync(abs));
    if (dec.width > 512 || dec.height > 512) {
      const ds = boxDownscale(dec.rgba, dec.width, dec.height, 512);
      const outPng = encodePNG(ds.rgba, ds.w, ds.h, dec.hasAlpha && hasRealAlpha(ds.rgba));
      fs.writeFileSync(abs, outPng);
      loadingAfter += outPng.length;
    } else {
      loadingAfter += sz;
    }
    loadingKept++;
  }
  console.log(`Part A complete: kept=${loadingKept}, pruned=${loadingPruned}, ${(loadingBefore / 1e6).toFixed(1)}MB -> ${(loadingAfter / 1e6).toFixed(1)}MB`);

  // ---- B: Normalize map KTX2 dimensions (diffuse -> 256x256, actual occlusionTexture lightmap -> 512x512) ----
  const texTasks = [];
  for (const m of mapsIdx) {
    const visPath = path.join(ASSETS, 'maps', m.id, 'visual.glb');
    const luxSet = new Set();
    if (fs.existsSync(visPath)) {
      const vg = fs.readFileSync(visPath);
      const vJ = JSON.parse(vg.toString('utf8', 20, 20 + vg.readUInt32LE(12)));
      for (const mat of vJ.materials || []) {
        const lIdx = mat.occlusionTexture?.index;
        if (lIdx !== undefined) {
          const u = vJ.images?.[vJ.textures?.[lIdx]?.source]?.uri;
          if (u) luxSet.add(path.posix.basename(decodeURIComponent(u)).toLowerCase());
        }
      }
    }
    const texDir = path.join(ASSETS, 'maps', m.id, 'tex');
    if (!fs.existsSync(texDir)) continue;
    for (const fn of fs.readdirSync(texDir)) {
      if (!fn.endsWith('.ktx2')) continue;
      const ktxPath = path.join(texDir, fn);
      const pngPath = ktxPath.replace(/\.ktx2$/i, '.png');
      if (!fs.existsSync(pngPath)) continue;
      const kb = fs.readFileSync(ktxPath).subarray(0, 48);
      if (kb.length < 44) continue;
      const w = kb.readUInt32LE(20);
      const h = kb.readUInt32LE(24);
      const pngBase = fn.replace(/\.ktx2$/i, '.png').toLowerCase();
      const isLux = luxSet.has(pngBase) || /lightingmap|luxmap|_lm\b/i.test(fn);
      const targetDim = isLux ? 512 : 256;
      const minSrc = isLux ? 64 : 16;
      if ((w !== targetDim || h !== targetDim) && w >= minSrc && h >= minSrc) {
        texTasks.push({
          pngPath,
          ktxPath,
          targetDim,
          fallbackDim: isLux ? 256 : 128,
          beforeKtx: fs.statSync(ktxPath).size,
        });
      }
    }
  }
  console.log(`Part B: Normalizing ${texTasks.length} non-square/non-canonical map textures for 1-array batching...`);
  const tmpDir = path.join(STAGED_ROOT, 'logs', 'tmp-map-ktx');
  fs.mkdirSync(tmpDir, { recursive: true });
  const texResults = await new Promise((resolve, reject) => {
    if (!texTasks.length) return resolve([]);
    const out = new Array(texTasks.length);
    let next = 0, done = 0;
    const workers = [];
    const nW = Math.min(JOBS, texTasks.length);
    const give = (w) => {
      if (next < texTasks.length) {
        const idx = next++;
        w.postMessage({ i: idx, task: texTasks[idx] });
      }
    };
    for (let k = 0; k < nW; k++) {
      const w = new Worker(fileURLToPath(import.meta.url), { workerData: { tmpDir } });
      workers.push(w);
      w.on('message', (msg) => {
        out[msg.i] = msg;
        if (++done % 250 === 0 || done === texTasks.length) console.log(`  [map-tex] ${done}/${texTasks.length}`);
        if (done === texTasks.length) {
          workers.forEach((x) => x.terminate());
          resolve(out);
        } else {
          give(w);
        }
      });
      w.on('error', reject);
      give(w);
    }
  });
  fs.rmSync(tmpDir, { recursive: true, force: true });
  let mapTexErr = 0, ktxBeforeB = 0, ktxAfterB = 0;
  for (const r of texResults) {
    if (!r.ok) { mapTexErr++; console.error(`  MAP TEX ERR ${r.pngPath}: ${r.err}`); continue; }
    ktxBeforeB += r.res.beforeKtx;
    ktxAfterB += r.res.afterKtx;
  }
  console.log(`Part B complete: ${texTasks.length} normalized (${mapTexErr} errors), KTX2 ${(ktxBeforeB / 1e6).toFixed(1)}MB -> ${(ktxAfterB / 1e6).toFixed(1)}MB`);

  // ---- C: Offline Static visual.glb Same-Material Mesh Merge + Float32 Meshopt ----
  const COMP_BYTES = { 5120: 1, 5121: 1, 5122: 2, 5123: 2, 5125: 4, 5126: 4 };
  const COMP_N = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 };
  const ARR = { 5120: Int8Array, 5121: Uint8Array, 5122: Int16Array, 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array };

  function decodeRawGlb(raw) {
    const jl = raw.readUInt32LE(12);
    const J = JSON.parse(raw.toString('utf8', 20, 20 + jl));
    const bo = 20 + jl;
    const bl = raw.readUInt32LE(bo);
    const bin = raw.subarray(bo + 8, bo + 8 + bl);
    const decodedViews = new Map();
    for (let i = 0; i < (J.bufferViews || []).length; i++) {
      const ext = J.bufferViews[i].extensions?.EXT_meshopt_compression;
      if (ext) {
        const src = new Uint8Array(bin.buffer, bin.byteOffset + (ext.byteOffset || 0), ext.byteLength);
        const dst = new Uint8Array(ext.count * ext.byteStride);
        MeshoptDecoder.decodeGltfBuffer(dst, ext.count, ext.byteStride, src, ext.mode, ext.filter || 'NONE');
        decodedViews.set(i, dst);
      }
    }
    const readAcc = (ai) => {
      const a = J.accessors[ai];
      const bv = J.bufferViews[a.bufferView];
      const T = ARR[a.componentType];
      const nComp = COMP_N[a.type];
      const n = a.count * nComp;
      const dec = decodedViews.get(a.bufferView);
      if (dec) {
        const o = a.byteOffset || 0;
        const stride = bv.byteStride || nComp * T.BYTES_PER_ELEMENT;
        if (stride === nComp * T.BYTES_PER_ELEMENT) {
          return new T(dec.buffer.slice(dec.byteOffset + o, dec.byteOffset + o + n * T.BYTES_PER_ELEMENT));
        }
        const out = new T(n);
        const dv = new DataView(dec.buffer, dec.byteOffset, dec.byteLength);
        for (let k = 0; k < a.count; k++) {
          const base = o + k * stride;
          for (let c = 0; c < nComp; c++) {
            const pos = base + c * T.BYTES_PER_ELEMENT;
            out[k * nComp + c] = a.componentType === 5126 ? dv.getFloat32(pos, true)
              : a.componentType === 5125 ? dv.getUint32(pos, true)
              : a.componentType === 5123 ? dv.getUint16(pos, true)
              : a.componentType === 5121 ? dv.getUint8(pos) : dv.getInt8(pos);
          }
        }
        return out;
      }
      const o = (bv.byteOffset || 0) + (a.byteOffset || 0);
      const stride = bv.byteStride || nComp * T.BYTES_PER_ELEMENT;
      if (stride === nComp * T.BYTES_PER_ELEMENT) {
        return new T(bin.buffer.slice(bin.byteOffset + o, bin.byteOffset + o + n * T.BYTES_PER_ELEMENT));
      }
      const out = new T(n);
      const dv = new DataView(bin.buffer, bin.byteOffset, bin.byteLength);
      for (let k = 0; k < a.count; k++) {
        const base = o + k * stride;
        for (let c = 0; c < nComp; c++) {
          const pos = base + c * T.BYTES_PER_ELEMENT;
          out[k * nComp + c] = a.componentType === 5126 ? dv.getFloat32(pos, true)
            : a.componentType === 5125 ? dv.getUint32(pos, true)
            : a.componentType === 5123 ? dv.getUint16(pos, true)
            : a.componentType === 5121 ? dv.getUint8(pos) : dv.getInt8(pos);
        }
      }
      return out;
    };
    return { J, readAcc };
  }

  function encodeMergedGlb(J, binChunks, totalBinLen) {
    const pad = (4 - (totalBinLen % 4)) % 4;
    if (pad) { binChunks.push(Buffer.alloc(pad)); totalBinLen += pad; }
    J.buffers = [{ byteLength: totalBinLen }];
    let js = Buffer.from(JSON.stringify(J), 'utf8');
    js = Buffer.concat([js, Buffer.alloc((4 - (js.length % 4)) % 4, 0x20)]);
    const binBuf = Buffer.concat(binChunks);
    const hdr = Buffer.alloc(12);
    hdr.write('glTF', 0, 'latin1'); hdr.writeUInt32LE(2, 4); hdr.writeUInt32LE(12 + 8 + js.length + 8 + binBuf.length, 8);
    const ch = (b, type) => { const h = Buffer.alloc(8); h.writeUInt32LE(b.length, 0); h.write(type, 4, 'latin1'); return Buffer.concat([h, b]); };
    return Buffer.concat([hdr, ch(js, 'JSON'), ch(binBuf, 'BIN\0')]);
  }

  function mergeVisualGlb(glbPath) {
    const raw = fs.readFileSync(glbPath);
    const { J, readAcc } = decodeRawGlb(raw);
    const nodes = J.nodes || [];
    const meshes = J.meshes || [];
    if (!nodes.length || !meshes.length) return { skipped: true };

    // Deduplicate identical materials by canonical JSON (preserving texture image URI)
    const matSig = (m) => {
      const c = structuredClone(m);
      delete c.name;
      const normTexRef = (tr) => (tr && J.textures?.[tr.index]) ? { uri: J.images?.[J.textures[tr.index].source]?.uri, s: J.textures[tr.index].sampler, tc: tr.texCoord || 0 } : tr;
      if (c.pbrMetallicRoughness?.baseColorTexture) c.pbrMetallicRoughness.baseColorTexture = normTexRef(c.pbrMetallicRoughness.baseColorTexture);
      if (c.occlusionTexture) c.occlusionTexture = normTexRef(c.occlusionTexture);
      if (c.normalTexture) c.normalTexture = normTexRef(c.normalTexture);
      if (c.emissiveTexture) c.emissiveTexture = normTexRef(c.emissiveTexture);
      return JSON.stringify(c);
    };
    const origMats = J.materials || [];
    const sigToCanonMat = new Map();
    const remapMat = new Map();
    const nextMats = [];
    for (let i = 0; i < origMats.length; i++) {
      const sig = matSig(origMats[i]);
      let ci = sigToCanonMat.get(sig);
      if (ci === undefined) {
        ci = nextMats.push(origMats[i]) - 1;
        sigToCanonMat.set(sig, ci);
      }
      remapMat.set(i, ci);
    }
    J.materials = nextMats;

    // Compute world matrix for all nodes in scene
    const parent = new Int32Array(nodes.length).fill(-1);
    nodes.forEach((n, i) => (n.children || []).forEach((c) => { parent[c] = i; }));
    const localMat = (n) => {
      if (n.matrix) return new Matrix4().fromArray(n.matrix);
      const t = n.translation || [0, 0, 0];
      const r = n.rotation || [0, 0, 0, 1];
      const s = n.scale || [1, 1, 1];
      return new Matrix4().compose(new Vector3(...t), new Quaternion(...r), new Vector3(...s));
    };
    const worldMat = new Array(nodes.length);
    const getWorld = (ni) => {
      if (worldMat[ni]) return worldMat[ni];
      const lm = localMat(nodes[ni]);
      return (worldMat[ni] = parent[ni] >= 0 ? getWorld(parent[ni]).clone().multiply(lm) : lm);
    };
    nodes.forEach((_, i) => getWorld(i));

    // Traverse nodes with meshes and group primitives
    const groups = new Map();
    const standalone = [];
    let trisBefore = 0;

    for (let ni = 0; ni < nodes.length; ni++) {
      const node = nodes[ni];
      if (node.mesh === undefined) continue;
      const mesh = meshes[node.mesh];
      const wm = worldMat[ni];
      const det = wm.determinant();
      if (!mesh?.primitives?.length) continue;

      for (const prim of mesh.primitives) {
        const mode = prim.mode ?? 4;
        const posA = prim.attributes?.POSITION;
        if (posA === undefined) continue;
        const vCount = J.accessors[posA].count;
        const iCount = prim.indices !== undefined ? J.accessors[prim.indices].count : vCount;
        const primTris = mode === 4 ? iCount / 3 : 0;
        if (primTris <= 0) continue;
        trisBefore += primTris;

        const matIdx = prim.material !== undefined ? remapMat.get(prim.material) : -1;
        const attrs = Object.keys(prim.attributes).sort();
        const mergeable = mode === 4 && det > 0 && attrs.every((a) => ['POSITION', 'NORMAL', 'TEXCOORD_0', 'TEXCOORD_1', 'COLOR_0'].includes(a));
        if (!mergeable) {
          standalone.push({ prim, wm, matIdx, name: mesh.name || node.name || `m${node.mesh}` });
          continue;
        }
        const gKey = `${matIdx}|${attrs.join(',')}`;
        if (!groups.has(gKey)) groups.set(gKey, { matIdx, attrs, items: [] });
        groups.get(gKey).items.push({ prim, wm });
      }
    }

    const outChunks = [];
    let outBinLen = 0;
    const outBvs = [];
    const outAccs = [];
    const outMeshes = [];
    const outNodes = [];
    const outUsedExts = new Set();

    const pushCompressedOrRaw = (u8, target, stride, mode) => {
      const pad = (4 - (outBinLen % 4)) % 4;
      if (pad) { outChunks.push(Buffer.alloc(pad)); outBinLen += pad; }
      const rawLen = u8.byteLength;
      const count = rawLen / stride;
      const canEnc = rawLen >= 64 && count >= 1 && (mode === 'TRIANGLES' ? (stride === 2 || stride === 4) : (stride % 4 === 0));
      if (canEnc) {
        const enc = MeshoptEncoder.encodeGltfBuffer(u8, count, stride, mode);
        if (enc.length + 16 < rawLen) {
          const dec = new Uint8Array(count * stride);
          MeshoptDecoder.decodeGltfBuffer(dec, count, stride, enc, mode, 'NONE');
          if (mode === 'ATTRIBUTES' && Buffer.compare(Buffer.from(u8), Buffer.from(dec)) !== 0) {
            throw new Error(`Meshopt ATTRIBUTES mismatch on ${glbPath}`);
          }
          const off = outBinLen;
          outChunks.push(Buffer.from(enc.buffer, enc.byteOffset, enc.byteLength));
          outBinLen += enc.byteLength;
          outUsedExts.add('EXT_meshopt_compression');
          return outBvs.push({
            buffer: 0,
            byteOffset: 0,
            byteLength: rawLen,
            ...(target ? { target } : {}),
            extensions: {
              EXT_meshopt_compression: {
                buffer: 0, byteOffset: off, byteLength: enc.length, byteStride: stride, count, mode, filter: 'NONE',
              },
            },
          }) - 1;
        }
      }
      const off = outBinLen;
      outChunks.push(Buffer.from(u8.buffer, u8.byteOffset, u8.byteLength));
      outBinLen += rawLen;
      return outBvs.push({ buffer: 0, byteOffset: off, byteLength: rawLen, ...(target ? { target } : {}) }) - 1;
    };

    let trisAfter = 0;
    const vTmp = new Vector3();
    const nTmp = new Vector3();
    const nMat = new Matrix3();

    const emitBakedPrim = (matIdx, attrs, items, meshName, nodeMatrix = null) => {
      let totalV = 0, totalI = 0;
      for (const it of items) {
        const posCount = J.accessors[it.prim.attributes.POSITION].count;
        totalV += posCount;
        totalI += it.prim.indices !== undefined ? J.accessors[it.prim.indices].count : posCount;
      }
      const outPrimAttrs = {};
      for (const attr of attrs) {
        const sampleAcc = J.accessors[items[0].prim.attributes[attr]];
        const nComp = COMP_N[sampleAcc.type];
        const buf = new Float32Array(totalV * nComp);
        let min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity];
        let vo = 0;
        for (const it of items) {
          const ai = it.prim.attributes[attr];
          const srcA = J.accessors[ai];
          let src = readAcc(ai);
          if (srcA.normalized) {
            const div = srcA.componentType === 5121 ? 255 : 65535;
            src = Float32Array.from(src, (v) => v / div);
          }
          if (attr === 'POSITION') {
            for (let k = 0; k < srcA.count; k++) {
              vTmp.set(src[k * 3], src[k * 3 + 1], src[k * 3 + 2]);
              if (!nodeMatrix) vTmp.applyMatrix4(it.wm);
              buf[(vo + k) * 3] = vTmp.x;
              buf[(vo + k) * 3 + 1] = vTmp.y;
              buf[(vo + k) * 3 + 2] = vTmp.z;
              if (vTmp.x < min[0]) min[0] = vTmp.x; if (vTmp.y < min[1]) min[1] = vTmp.y; if (vTmp.z < min[2]) min[2] = vTmp.z;
              if (vTmp.x > max[0]) max[0] = vTmp.x; if (vTmp.y > max[1]) max[1] = vTmp.y; if (vTmp.z > max[2]) max[2] = vTmp.z;
            }
          } else if (attr === 'NORMAL') {
            if (!nodeMatrix) nMat.getNormalMatrix(it.wm);
            for (let k = 0; k < srcA.count; k++) {
              nTmp.set(src[k * 3], src[k * 3 + 1], src[k * 3 + 2]);
              if (!nodeMatrix) nTmp.applyMatrix3(nMat).normalize();
              buf[(vo + k) * 3] = nTmp.x; buf[(vo + k) * 3 + 1] = nTmp.y; buf[(vo + k) * 3 + 2] = nTmp.z;
            }
          } else {
            buf.set(src, vo * nComp);
          }
          vo += srcA.count;
        }
        const bvIdx = pushCompressedOrRaw(new Uint8Array(buf.buffer), 34962, nComp * 4, 'ATTRIBUTES');
        const accObj = { bufferView: bvIdx, componentType: 5126, count: totalV, type: sampleAcc.type };
        if (attr === 'POSITION') { accObj.min = min; accObj.max = max; }
        outPrimAttrs[attr] = outAccs.push(accObj) - 1;
      }

      const use32 = totalV > 65535;
      const indBuf = use32 ? new Uint32Array(totalI) : new Uint16Array(totalI);
      let vo = 0, io = 0;
      for (const it of items) {
        const vCnt = J.accessors[it.prim.attributes.POSITION].count;
        if (it.prim.indices !== undefined) {
          const srcIdx = readAcc(it.prim.indices);
          for (let k = 0; k < srcIdx.length; k++) indBuf[io + k] = srcIdx[k] + vo;
          io += srcIdx.length;
        } else {
          for (let k = 0; k < vCnt; k++) indBuf[io + k] = vo + k;
          io += vCnt;
        }
        vo += vCnt;
      }
      trisAfter += totalI / 3;
      const idxBv = pushCompressedOrRaw(new Uint8Array(indBuf.buffer), 34963, use32 ? 4 : 2, 'TRIANGLES');
      const idxAcc = outAccs.push({ bufferView: idxBv, componentType: use32 ? 5125 : 5123, count: totalI, type: 'SCALAR' }) - 1;
      const primObj = { attributes: outPrimAttrs, indices: idxAcc, mode: 4 };
      if (matIdx >= 0) primObj.material = matIdx;
      const mi = outMeshes.push({ name: meshName, primitives: [primObj] }) - 1;
      const nd = { name: meshName, mesh: mi };
      if (nodeMatrix) nd.matrix = nodeMatrix;
      outNodes.push(nd);
    };

    for (const [, grp] of groups) {
      const mName = nextMats[grp.matIdx]?.name || `mat_${grp.matIdx}`;
      emitBakedPrim(grp.matIdx, grp.attrs, grp.items, `${mName}_merged`);
    }
    for (const s of standalone) {
      const attrs = Object.keys(s.prim.attributes).sort();
      emitBakedPrim(s.matIdx, attrs, [{ prim: s.prim, wm: s.wm }], s.name, Array.from(s.wm.elements));
    }

    if (trisAfter !== trisBefore) throw new Error(`Triangle count mismatch on ${glbPath}: ${trisBefore} vs ${trisAfter}`);

    const outJ = {
      asset: J.asset || { version: '2.0', generator: 'pb optimize-map-meshes.mjs' },
      scene: 0,
      scenes: [{ name: J.scenes?.[0]?.name || 'Scene', nodes: outNodes.map((_, i) => i) }],
      nodes: outNodes,
      meshes: outMeshes,
      materials: J.materials,
      textures: J.textures,
      images: J.images,
      samplers: J.samplers,
      accessors: outAccs,
      bufferViews: outBvs,
      buffers: [],
    };
    if (outUsedExts.size) {
      outJ.extensionsUsed = [...outUsedExts];
      outJ.extensionsRequired = [...outUsedExts];
    }

    const finalBuf = encodeMergedGlb(outJ, outChunks, outBinLen);
    fs.writeFileSync(glbPath, finalBuf);
    return {
      meshesBefore: meshes.length,
      meshesAfter: outMeshes.length,
      matsBefore: origMats.length,
      matsAfter: nextMats.length,
      bytesBefore: raw.length,
      bytesAfter: finalBuf.length,
      tris: trisAfter,
    };
  }

  console.log(`Part C: Pre-merging static visual.glb meshes across ${mapsIdx.length} maps...`);
  let totalMeshesBefore = 0, totalMeshesAfter = 0, totalBytesBefore = 0, totalBytesAfter = 0;
  const perMapStats = [];
  for (const m of mapsIdx) {
    const visPath = path.join(ASSETS, 'maps', m.id, 'visual.glb');
    const st = mergeVisualGlb(visPath);
    if (!st.skipped) {
      totalMeshesBefore += st.meshesBefore;
      totalMeshesAfter += st.meshesAfter;
      totalBytesBefore += st.bytesBefore;
      totalBytesAfter += st.bytesAfter;
      perMapStats.push({ id: m.id, ...st });
    }
  }
  console.log(`Part C complete: meshes ${totalMeshesBefore} -> ${totalMeshesAfter}, GLB ${(totalBytesBefore / 1e6).toFixed(1)}MB -> ${(totalBytesAfter / 1e6).toFixed(1)}MB`);

  const report = {
    generated: new Date().toISOString(),
    loadingUi: { kept: loadingKept, pruned: loadingPruned, bytesBefore: loadingBefore, bytesAfter: loadingAfter },
    mapTexNormalization: { normalizedCount: texTasks.length, errors: mapTexErr, ktxBytesBefore: ktxBeforeB, ktxBytesAfter: ktxAfterB },
    mapMeshMerge: { mapsMerged: perMapStats.length, totalMeshesBefore, totalMeshesAfter, totalBytesBefore, totalBytesAfter },
    topMapReductions: [...perMapStats].sort((a, b) => (b.meshesBefore - b.meshesAfter) - (a.meshesBefore - a.meshesAfter)).slice(0, 15),
  };
  fs.writeFileSync(path.join(STAGED_ROOT, 'logs', 'optimize-map-meshes.json'), JSON.stringify(report, null, 2));
}
