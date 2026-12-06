#!/usr/bin/env node
// Non-destructive mobile optimization pipeline for staged-assets-mobile/assets:
//   Pass A: Cross-skin texture URI deduplication in weapons/models/
//   Pass B: Parallel KTX2 (UASTC + Zstd, linear, mipmapped) + compact fallback PNG + 2D DDS cleanup
//   Pass C: Generate 256px models_lod/ (weapons & chars) with KTX2 twins
//   Pass D: Lossless Float32 EXT_meshopt_compression on all GLBs (validated via MeshoptDecoder)
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads';
import { fileURLToPath, pathToFileURL } from 'node:url';

const execFileAsync = promisify(execFile);
const TOOLS = path.resolve(path.dirname(fileURLToPath(import.meta.url)));
const STAGED_ROOT = path.resolve(process.env.PB_STAGED_ROOT || 'E:/Private Server/PB/staged-assets-mobile');
const ASSETS = path.join(STAGED_ROOT, 'assets');
const CACHE_DIR = path.resolve('E:/Private Server/PB/extracted/cache/ktx2-v1');
const TOKTX = path.join(TOOLS, '.bin', 'ktx', 'bin', 'toktx.exe');
const MESHOPT_ENC_URL = pathToFileURL('E:/Private Server/PB/PBLabs/node_modules/meshoptimizer/meshopt_encoder.module.js').href;
const MESHOPT_DEC_URL = pathToFileURL('E:/Private Server/PB/PBLabs/node_modules/meshoptimizer/meshopt_decoder.module.js').href;

const { decodePNG } = await import('./asset-lod/png.mjs');
const { boxDownscale } = await import('./asset-lod/resize.mjs');
const { encodePNG } = await import('./i3r2/skin-glb.mjs');

const JOBS = Math.max(2, Math.min(12, os.availableParallelism()));

function sha1Buf(b) {
  return crypto.createHash('sha1').update(b).digest('hex');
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

function policyForPng(relPath) {
  const r = relPath.replace(/\\/g, '/').toLowerCase();
  const base = path.posix.basename(r);
  if (/^maps\/[^/]+\/tex\//.test(r)) {
    if (/light|lux|_lm\b/.test(base)) return { maxKtx2: 512, maxPng: 256 };
    return { maxKtx2: 256, maxPng: 128 };
  }
  if (/^weapons\/models\/tex\//.test(r)) {
    if (/_(norm|spec|ref|emissive)\./.test(base)) return { maxKtx2: 256, maxPng: 128 };
    return { maxKtx2: 512, maxPng: 256 };
  }
  if (/^chars\/[^/]+\/tex\//.test(r)) {
    if (/_(norm|spec|ref|emissive)\./.test(base)) return { maxKtx2: 256, maxPng: 128 };
    return { maxKtx2: 512, maxPng: 256 };
  }
  if (/^equip\/[^/]+\/tex\//.test(r)) return { maxKtx2: 256, maxPng: 128 };
  if (/^objects\/tex\//.test(r)) return { maxKtx2: 256, maxPng: 128 };
  return null;
}

function shrinkRgbaAndEncodePng(rgba, w, h, hasAlpha, maxDim) {
  const { rgba: small, w: nw, h: nh } = boxDownscale(rgba, w, h, maxDim);
  let realAlpha = false;
  if (hasAlpha) {
    for (let i = 3; i < small.length; i += 4) {
      if (small[i] !== 255) { realAlpha = true; break; }
    }
  }
  return { w: nw, h: nh, realAlpha, png: encodePNG(small, nw, nh, realAlpha) };
}

async function processOneTexture(relPath, maxKtx2, maxPng, tmpDir) {
  const fullPng = path.join(ASSETS, relPath);
  const fullKtx2 = fullPng.replace(/\.png$/i, '.ktx2');
  const srcBuf = fs.readFileSync(fullPng);
  const srcHash = sha1Buf(srcBuf);
  const key = `${srcHash}_${maxKtx2}_${maxPng}`;
  const cPng = path.join(CACHE_DIR, `${key}.png`);
  const cKtx = path.join(CACHE_DIR, `${key}.ktx2`);
  const cSkip = path.join(CACHE_DIR, `${key}.noktx2`);

  if (fs.existsSync(cPng) && (fs.existsSync(cKtx) || fs.existsSync(cSkip))) {
    const newPng = fs.readFileSync(cPng);
    if (Buffer.compare(srcBuf, newPng) !== 0) fs.writeFileSync(fullPng, newPng);
    if (fs.existsSync(cKtx)) fs.copyFileSync(cKtx, fullKtx2);
    return { before: srcBuf.length, afterPng: newPng.length, afterKtx2: fs.existsSync(cKtx) ? fs.statSync(cKtx).size : 0, cached: true };
  }

  const dec = decodePNG(srcBuf);
  const ktxImg = shrinkRgbaAndEncodePng(dec.rgba, dec.width, dec.height, dec.hasAlpha, maxKtx2);
  const pngImg = maxPng === maxKtx2 ? ktxImg : shrinkRgbaAndEncodePng(dec.rgba, dec.width, dec.height, dec.hasAlpha, maxPng);

  fs.mkdirSync(CACHE_DIR, { recursive: true });
  fs.writeFileSync(cPng, pngImg.png);
  fs.writeFileSync(fullPng, pngImg.png);

  let ktxSize = 0;
  if (ktxImg.w >= 4 && ktxImg.h >= 4 && (ktxImg.w % 4) === 0 && (ktxImg.h % 4) === 0) {
    const uid = `${key}_${Math.random().toString(36).slice(2, 10)}`;
    const tmpIn = path.join(tmpDir, `${uid}_in.png`);
    const tmpOut = path.join(tmpDir, `${uid}_out.ktx2`);
    fs.writeFileSync(tmpIn, ktxImg.png);
    try {
      await execFileAsync(TOKTX, [
        '--threads', '1',
        '--t2',
        '--encode', 'uastc',
        '--uastc_quality', '1',
        '--uastc_rdo_l', '1.5',
        '--zcmp', '15',
        '--genmipmap',
        '--assign_oetf', 'linear',
        tmpOut,
        tmpIn,
      ]);
      const ktxBuf = fs.readFileSync(tmpOut);
      fs.writeFileSync(cKtx, ktxBuf);
      fs.writeFileSync(fullKtx2, ktxBuf);
      ktxSize = ktxBuf.length;
    } finally {
      fs.rmSync(tmpIn, { force: true });
      fs.rmSync(tmpOut, { force: true });
    }
  } else {
    fs.writeFileSync(cSkip, '1');
  }

  return { before: srcBuf.length, afterPng: pngImg.png.length, afterKtx2: ktxSize, cached: false };
}

const COMP_BYTES = { 5120: 1, 5121: 1, 5122: 2, 5123: 2, 5125: 4, 5126: 4 };
const COMP_N = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 };

function compressGlbFile(filePath, MeshoptEncoder, MeshoptDecoder) {
  const raw = fs.readFileSync(filePath);
  if (raw.length < 20 || raw.readUInt32LE(0) !== 0x46546c67) return { skipped: 'not-glb' };
  const jl = raw.readUInt32LE(12);
  const J = JSON.parse(raw.toString('utf8', 20, 20 + jl));
  if (Array.isArray(J.extensionsUsed) && J.extensionsUsed.includes('EXT_meshopt_compression')) {
    return { skipped: 'already-compressed', before: raw.length, after: raw.length };
  }
  const bo = 20 + jl;
  if (bo + 8 > raw.length) return { skipped: 'no-bin', before: raw.length, after: raw.length };
  const bl = raw.readUInt32LE(bo);
  const bin = raw.subarray(bo + 8, bo + 8 + bl);

  // Map each bufferView -> { mode, stride } only when unambiguous
  const bvSpecs = new Map();
  const markBv = (ai, mode) => {
    if (ai === undefined) return;
    const acc = J.accessors?.[ai];
    if (!acc || acc.bufferView === undefined) return;
    const bv = J.bufferViews?.[acc.bufferView];
    if (!bv) return;
    const elemBytes = COMP_N[acc.type] * COMP_BYTES[acc.componentType];
    const stride = bv.byteStride || elemBytes;
    const prev = bvSpecs.get(acc.bufferView);
    if (prev && (prev.mode !== mode || prev.stride !== stride)) {
      prev.conflict = true;
    } else if (!prev) {
      bvSpecs.set(acc.bufferView, { mode, stride, conflict: false });
    }
  };

  for (const m of J.meshes || []) {
    for (const p of m.primitives || []) {
      for (const ai of Object.values(p.attributes || {})) markBv(ai, 'ATTRIBUTES');
      if (p.indices !== undefined) markBv(p.indices, 'TRIANGLES');
    }
  }
  for (const a of J.animations || []) {
    for (const s of a.samplers || []) {
      markBv(s.input, 'ATTRIBUTES');
      markBv(s.output, 'ATTRIBUTES');
    }
  }

  // Note: GLTFLoader only reads decoded bufferViews from buffer 0 when uncompressed or from extensionDef.buffer (0)
  // If any bufferView stays uncompressed AND any bufferView is compressed, we keep all uncompressed bufferViews in buffer 0
  // and place compressed bufferViews in buffer 0 as well (GLTFLoader reads extensionDef.byteOffset from buffer 0 directly!).
  const outChunks = [];
  let outLen = 0;
  const pushBytes = (u8) => {
    const pad = (4 - (outLen % 4)) % 4;
    if (pad) { outChunks.push(Buffer.alloc(pad)); outLen += pad; }
    const off = outLen;
    outChunks.push(Buffer.from(u8.buffer, u8.byteOffset, u8.byteLength));
    outLen += u8.byteLength;
    return off;
  };

  let compressedCount = 0;
  const bvs = J.bufferViews || [];
  const nextBvs = bvs.map((bv, idx) => {
    const src = new Uint8Array(bin.buffer, bin.byteOffset + (bv.byteOffset || 0), bv.byteLength);
    const spec = bvSpecs.get(idx);
    const canCompress = spec && !spec.conflict && bv.byteLength >= 64
      && (spec.mode === 'TRIANGLES' ? (spec.stride === 2 || spec.stride === 4) : (spec.stride % 4 === 0))
      && (bv.byteLength % spec.stride === 0);

    if (canCompress) {
      const count = bv.byteLength / spec.stride;
      const enc = MeshoptEncoder.encodeGltfBuffer(src, count, spec.stride, spec.mode);
      if (enc.length + 16 < src.length) {
        // Verify roundtrip before accepting
        const dec = new Uint8Array(count * spec.stride);
        MeshoptDecoder.decodeGltfBuffer(dec, count, spec.stride, enc, spec.mode, 'NONE');
        if (spec.mode === 'ATTRIBUTES' && Buffer.compare(Buffer.from(src), Buffer.from(dec)) !== 0) {
          throw new Error(`Meshopt ATTRIBUTES roundtrip mismatch on ${filePath} bv#${idx}`);
        }
        const off = pushBytes(enc);
        compressedCount++;
        return {
          buffer: 0,
          byteOffset: 0,
          byteLength: bv.byteLength,
          ...(bv.target ? { target: bv.target } : {}),
          ...(bv.byteStride ? { byteStride: bv.byteStride } : {}),
          extensions: {
            ...(bv.extensions || {}),
            EXT_meshopt_compression: {
              buffer: 0,
              byteOffset: off,
              byteLength: enc.length,
              byteStride: spec.stride,
              count,
              mode: spec.mode,
              filter: 'NONE',
            },
          },
        };
      }
    }
    const off = pushBytes(src);
    const copy = { ...bv, buffer: 0, byteOffset: off };
    return copy;
  });

  if (!compressedCount) return { skipped: 'no-gain', before: raw.length, after: raw.length };

  J.bufferViews = nextBvs;
  const binPad = (4 - (outLen % 4)) % 4;
  if (binPad) { outChunks.push(Buffer.alloc(binPad)); outLen += binPad; }
  J.buffers = [{ byteLength: outLen }];
  J.extensionsUsed = [...new Set([...(J.extensionsUsed || []), 'EXT_meshopt_compression'])];
  J.extensionsRequired = [...new Set([...(J.extensionsRequired || []), 'EXT_meshopt_compression'])];

  let js = Buffer.from(JSON.stringify(J), 'utf8');
  js = Buffer.concat([js, Buffer.alloc((4 - (js.length % 4)) % 4, 0x20)]);
  const binBuf = Buffer.concat(outChunks);
  const hdr = Buffer.alloc(12);
  hdr.write('glTF', 0, 'latin1');
  hdr.writeUInt32LE(2, 4);
  hdr.writeUInt32LE(12 + 8 + js.length + 8 + binBuf.length, 8);
  const ch = (b, type) => { const h = Buffer.alloc(8); h.writeUInt32LE(b.length, 0); h.write(type, 4, 'latin1'); return Buffer.concat([h, b]); };
  const finalBuf = Buffer.concat([hdr, ch(js, 'JSON'), ch(binBuf, 'BIN\0')]);

  if (finalBuf.length >= raw.length) return { skipped: 'no-total-gain', before: raw.length, after: raw.length };
  fs.writeFileSync(filePath, finalBuf);
  return { compressed: true, before: raw.length, after: finalBuf.length };
}

if (!isMainThread) {
  const { mode, tmpDir } = workerData;
  if (mode === 'tex') {
    parentPort.on('message', async ({ i, task }) => {
      try {
        const res = await processOneTexture(task.rel, task.maxKtx2, task.maxPng, tmpDir);
        parentPort.postMessage({ i, ok: true, res });
      } catch (e) {
        parentPort.postMessage({ i, ok: false, err: e.message, rel: task.rel });
      }
    });
  } else if (mode === 'glb') {
    const { MeshoptEncoder } = await import(MESHOPT_ENC_URL);
    const { MeshoptDecoder } = await import(MESHOPT_DEC_URL);
    await MeshoptEncoder.ready;
    await MeshoptDecoder.ready;
    parentPort.on('message', ({ i, filePath }) => {
      try {
        const res = compressGlbFile(filePath, MeshoptEncoder, MeshoptDecoder);
        parentPort.postMessage({ i, ok: true, res });
      } catch (e) {
        parentPort.postMessage({ i, ok: false, err: e.message, filePath });
      }
    });
  }
} else {
  const runWorkerPool = (mode, items) => new Promise((resolve, reject) => {
    if (!items.length) return resolve([]);
    const tmpDir = path.join(STAGED_ROOT, 'logs', 'tmp-ktx');
    fs.mkdirSync(tmpDir, { recursive: true });
    const out = new Array(items.length);
    let next = 0, done = 0;
    const workers = [];
    const nW = Math.min(JOBS, items.length);
    const give = (w) => {
      if (next < items.length) {
        const idx = next++;
        w.postMessage(mode === 'tex' ? { i: idx, task: items[idx] } : { i: idx, filePath: items[idx] });
      }
    };
    for (let k = 0; k < nW; k++) {
      const w = new Worker(fileURLToPath(import.meta.url), { workerData: { mode, tmpDir } });
      workers.push(w);
      w.on('message', (m) => {
        out[m.i] = m;
        if (++done % 1000 === 0 || done === items.length) {
          console.log(`  [${mode}] ${done}/${items.length}`);
        }
        if (done === items.length) {
          workers.forEach((x) => x.terminate());
          fs.rmSync(tmpDir, { recursive: true, force: true });
          resolve(out);
        } else {
          give(w);
        }
      });
      w.on('error', reject);
      give(w);
    }
  });

  // ---- Pass A: Deduplicate weapon skin textures in weapons/models/ ----
  console.log('Pass A: Deduplicating weapon skin textures -> base weapon URIs...');
  const wIdx = JSON.parse(fs.readFileSync(path.join(ASSETS, 'weapons', 'models', 'index.json'), 'utf8'));
  const wModelDir = path.join(ASSETS, 'weapons', 'models');
  const orderedWeapons = [
    ...wIdx.weapons.filter((w) => !w.skinOf),
    ...wIdx.weapons.filter((w) => !!w.skinOf),
  ];
  const shaToCanonUri = new Map();
  let dedupRewrites = 0;
  for (const w of orderedWeapons) {
    const glbPath = path.join(wModelDir, w.file);
    if (!fs.existsSync(glbPath)) continue;
    const raw = fs.readFileSync(glbPath);
    const jl = raw.readUInt32LE(12);
    const J = JSON.parse(raw.toString('utf8', 20, 20 + jl));
    const binChunk = raw.subarray(20 + jl);
    let changed = false;

    const canonizeUri = (uri) => {
      if (!uri || uri.startsWith('data:')) return uri;
      const decoded = decodeURIComponent(uri);
      const abs = path.join(wModelDir, decoded);
      if (!fs.existsSync(abs)) return uri;
      const hash = sha1Buf(fs.readFileSync(abs));
      const existing = shaToCanonUri.get(hash);
      if (existing && existing !== uri) {
        changed = true;
        dedupRewrites++;
        return existing;
      }
      if (!existing) shaToCanonUri.set(hash, uri);
      return uri;
    };

    for (const im of J.images || []) im.uri = canonizeUri(im.uri);
    for (const mat of J.materials || []) {
      if (!mat.extras) continue;
      for (const k of ['pbNormal', 'pbSpec', 'pbRef', 'pbEmissive']) {
        if (typeof mat.extras[k] === 'string') mat.extras[k] = canonizeUri(mat.extras[k]);
      }
    }
    if (changed) {
      let js = Buffer.from(JSON.stringify(J), 'utf8');
      js = Buffer.concat([js, Buffer.alloc((4 - (js.length % 4)) % 4, 0x20)]);
      const hdr = Buffer.alloc(12);
      hdr.write('glTF', 0, 'latin1'); hdr.writeUInt32LE(2, 4); hdr.writeUInt32LE(12 + 8 + js.length + binChunk.length, 8);
      const jh = Buffer.alloc(8); jh.writeUInt32LE(js.length, 0); jh.write('JSON', 4, 'latin1');
      fs.writeFileSync(glbPath, Buffer.concat([hdr, jh, js, binChunk]));
    }
  }
  // Remove orphaned PNGs inside weapons/models/tex/
  const referenced = new Set();
  for (const w of wIdx.weapons) {
    const glbPath = path.join(wModelDir, w.file);
    if (!fs.existsSync(glbPath)) continue;
    const raw = fs.readFileSync(glbPath);
    const jl = raw.readUInt32LE(12);
    const J = JSON.parse(raw.toString('utf8', 20, 20 + jl));
    for (const im of J.images || []) if (im.uri) referenced.add(path.resolve(wModelDir, decodeURIComponent(im.uri)));
    for (const mat of J.materials || []) for (const k of ['pbNormal', 'pbSpec', 'pbRef', 'pbEmissive']) {
      if (typeof mat.extras?.[k] === 'string') referenced.add(path.resolve(wModelDir, decodeURIComponent(mat.extras[k])));
    }
  }
  let removedOrphans = 0, removedBytes = 0;
  for (const f of walkFiles(path.join(wModelDir, 'tex'))) {
    if (/\.png$/i.test(f) && !referenced.has(path.resolve(f))) {
      removedBytes += fs.statSync(f).size;
      fs.rmSync(f, { force: true });
      removedOrphans++;
    }
  }
  console.log(`Pass A complete: ${dedupRewrites} URI refs deduplicated, ${removedOrphans} orphan PNGs removed (${(removedBytes / 1e6).toFixed(1)} MB)`);

  // ---- Pass B: Clean 2D DDS & stale KTX2, encode KTX2 + compact PNGs ----
  let ddsRemoved = 0;
  for (const dir of ['maps', 'weapons', 'chars', 'equip', 'objects']) {
    for (const f of walkFiles(path.join(ASSETS, dir))) {
      if (/\.dds$/i.test(f) && path.basename(f).toLowerCase() !== 'env_ref.dds') {
        fs.rmSync(f, { force: true });
        ddsRemoved++;
      } else if (/\.ktx2$/i.test(f)) {
        fs.rmSync(f, { force: true });
      }
    }
  }
  const texTasks = [];
  for (const dir of ['maps', 'weapons', 'chars', 'equip', 'objects']) {
    for (const f of walkFiles(path.join(ASSETS, dir))) {
      if (!/\.png$/i.test(f)) continue;
      const rel = path.relative(ASSETS, f).replace(/\\/g, '/');
      if (rel.includes('/models_lod/')) continue;
      const pol = policyForPng(rel);
      if (pol) texTasks.push({ rel, ...pol });
    }
  }
  console.log(`Pass B: Encoding ${texTasks.length} 3D textures to KTX2 (UASTC+Zstd linear) + compact PNG (${ddsRemoved} leftover 2D DDS removed)...`);
  const texOut = await runWorkerPool('tex', texTasks);
  let pngBefore = 0, pngAfter = 0, ktxAfter = 0, texErr = 0;
  for (const r of texOut) {
    if (!r.ok) { texErr++; console.error(`  TEX ERR ${r.rel}: ${r.err}`); continue; }
    pngBefore += r.res.before;
    pngAfter += r.res.afterPng;
    ktxAfter += r.res.afterKtx2;
  }
  console.log(`Pass B complete: PNG ${(pngBefore / 1e6).toFixed(1)}MB -> ${(pngAfter / 1e6).toFixed(1)}MB + KTX2 ${(ktxAfter / 1e6).toFixed(1)}MB (${texErr} errors)`);

  // ---- Pass D (before Pass C): Lossless Float32 EXT_meshopt_compression on all source GLBs ----
  const glbFiles = [];
  for (const dir of ['maps', 'weapons', 'chars', 'equip', 'objects']) {
    for (const f of walkFiles(path.join(ASSETS, dir))) {
      const rel = path.relative(ASSETS, f).replace(/\\/g, '/');
      if (rel.includes('/models_lod/')) continue;
      if (/\.glb$/i.test(f)) glbFiles.push(f);
    }
  }
  console.log(`Pass D: Compressing ${glbFiles.length} GLBs with lossless Float32 EXT_meshopt_compression...`);
  const glbOut = await runWorkerPool('glb', glbFiles);
  let glbBefore = 0, glbAfter = 0, glbCompressed = 0, glbErr = 0;
  for (const r of glbOut) {
    if (!r.ok) { glbErr++; console.error(`  GLB ERR ${r.filePath}: ${r.err}`); continue; }
    glbBefore += r.res.before || 0;
    glbAfter += r.res.after || 0;
    if (r.res.compressed) glbCompressed++;
  }
  console.log(`Pass D complete: ${glbCompressed}/${glbFiles.length} compressed, ${(glbBefore / 1e6).toFixed(1)}MB -> ${(glbAfter / 1e6).toFixed(1)}MB (${glbErr} errors)`);

  // ---- Pass C: Generate 128px diffuse-only models_lod (for 3PV enemies/other players) ----
  console.log('Pass C: Generating 128px diffuse-only models_lod for weapons and chars...');
  const lodStats = { weapons: 0, chars: 0, lodTexCount: 0, lodTexErr: 0, lodKtxAfter: 0 };
  const lodTexTasks = [];
  const copyLodGlbStripped = (srcGlb, dstGlb, srcRootDir, wantedSrcPngs) => {
    const raw = fs.readFileSync(srcGlb);
    const jl = raw.readUInt32LE(12);
    const J = JSON.parse(raw.toString('utf8', 20, 20 + jl));
    const binChunk = raw.subarray(20 + jl);
    for (const im of J.images || []) {
      if (im.uri && !im.uri.startsWith('data:')) {
        wantedSrcPngs.add(path.resolve(srcRootDir, decodeURIComponent(im.uri)));
      }
    }
    for (const mat of J.materials || []) {
      if (!mat.extras) continue;
      for (const k of ['pbNormal', 'pbSpec', 'pbRef', 'pbEmissive']) delete mat.extras[k];
      if (Object.keys(mat.extras).length === 0) delete mat.extras;
    }
    let js = Buffer.from(JSON.stringify(J), 'utf8');
    js = Buffer.concat([js, Buffer.alloc((4 - (js.length % 4)) % 4, 0x20)]);
    const hdr = Buffer.alloc(12);
    hdr.write('glTF', 0, 'latin1'); hdr.writeUInt32LE(2, 4); hdr.writeUInt32LE(12 + 8 + js.length + binChunk.length, 8);
    const jh = Buffer.alloc(8); jh.writeUInt32LE(js.length, 0); jh.write('JSON', 4, 'latin1');
    fs.mkdirSync(path.dirname(dstGlb), { recursive: true });
    fs.writeFileSync(dstGlb, Buffer.concat([hdr, jh, js, binChunk]));
  };
  const copyLodDiffusePngs = (srcTexRoot, dstTexRoot, wantedSrcPngs) => {
    for (const f of walkFiles(srcTexRoot)) {
      if (!/\.png$/i.test(f)) continue;
      if (!wantedSrcPngs.has(path.resolve(f))) continue;
      const relSub = path.relative(srcTexRoot, f);
      const dst = path.join(dstTexRoot, relSub);
      fs.mkdirSync(path.dirname(dst), { recursive: true });
      fs.copyFileSync(f, dst);
      const relAsset = path.relative(ASSETS, dst).replace(/\\/g, '/');
      lodTexTasks.push({ rel: relAsset, maxKtx2: 128, maxPng: 128 });
    }
  };
  // Weapons models_lod: stripped diffuse-only compressed GLBs + 128px PNG/KTX2
  const wLodDir = path.join(ASSETS, 'weapons', 'models_lod');
  fs.rmSync(wLodDir, { recursive: true, force: true });
  fs.mkdirSync(wLodDir, { recursive: true });
  const lodWeapons = [];
  const wantedWeaponLodPngs = new Set();
  for (const w of wIdx.weapons) {
    const srcGlb = path.join(wModelDir, w.file);
    if (!fs.existsSync(srcGlb)) continue;
    copyLodGlbStripped(srcGlb, path.join(wLodDir, w.file), wModelDir, wantedWeaponLodPngs);
    lodWeapons.push({ id: w.id, file: w.file, itemId: w.itemId, itemIds: w.itemIds, kind: w.kind, family: w.family, skinOf: w.skinOf });
    lodStats.weapons++;
  }
  copyLodDiffusePngs(path.join(wModelDir, 'tex'), path.join(wLodDir, 'tex'), wantedWeaponLodPngs);
  fs.writeFileSync(path.join(wLodDir, 'index.json'), JSON.stringify({ generated: new Date().toISOString(), maxTex: 128, weapons: lodWeapons }, null, 1));

  // Chars models_lod
  const cIdx = JSON.parse(fs.readFileSync(path.join(ASSETS, 'chars', 'index.json'), 'utf8'));
  const cLodDir = path.join(ASSETS, 'chars', 'models_lod');
  fs.rmSync(cLodDir, { recursive: true, force: true });
  fs.mkdirSync(cLodDir, { recursive: true });
  const lodChars = [];
  for (const c of cIdx.chars) {
    const srcGlb = path.join(ASSETS, 'chars', c.model);
    if (!fs.existsSync(srcGlb)) continue;
    const chSrcDir = path.dirname(srcGlb);
    const dstGlb = path.join(cLodDir, c.model);
    const wantedCharLodPngs = new Set();
    copyLodGlbStripped(srcGlb, dstGlb, chSrcDir, wantedCharLodPngs);
    if (c.arms1pv?.model && fs.existsSync(path.join(ASSETS, 'chars', c.arms1pv.model))) {
      copyLodGlbStripped(path.join(ASSETS, 'chars', c.arms1pv.model), path.join(cLodDir, c.arms1pv.model), chSrcDir, wantedCharLodPngs);
    }
    const srcTex = path.join(chSrcDir, 'tex');
    const dstTex = path.join(cLodDir, path.dirname(c.model), 'tex');
    if (fs.existsSync(srcTex)) copyLodDiffusePngs(srcTex, dstTex, wantedCharLodPngs);
    lodChars.push({ name: c.name, id: c.id, model: c.model, arms1pv: c.arms1pv?.model, itemId: c.itemId, itemIds: c.itemIds, team: c.team });
    lodStats.chars++;
  }
  fs.writeFileSync(path.join(cLodDir, 'index.json'), JSON.stringify({ generated: new Date().toISOString(), maxTex: 128, chars: lodChars }, null, 1));

  console.log(`Pass C-tex: Encoding ${lodTexTasks.length} models_lod diffuse textures to 128px KTX2...`);
  lodStats.lodTexCount = lodTexTasks.length;
  const lodTexOut = await runWorkerPool('tex', lodTexTasks);
  for (const r of lodTexOut) {
    if (!r.ok) { lodStats.lodTexErr++; texErr++; console.error(`  LOD TEX ERR ${r.rel}: ${r.err}`); continue; }
    lodStats.lodKtxAfter += r.res.afterKtx2;
  }
  console.log(`Pass C complete: weapons_lod=${lodStats.weapons}, chars_lod=${lodStats.chars}, lodKtx2=${(lodStats.lodKtxAfter / 1e6).toFixed(1)}MB (${lodStats.lodTexErr} errors)`);

  fs.writeFileSync(path.join(STAGED_ROOT, 'logs', 'optimize-mobile-assets.json'), JSON.stringify({
    dedupRewrites, removedOrphans, removedBytes, ddsRemoved,
    texCount: texTasks.length, pngBefore, pngAfter, ktxAfter, texErr,
    lodStats, glbTotal: glbFiles.length, glbCompressed, glbBefore, glbAfter, glbErr,
  }, null, 2));
}
