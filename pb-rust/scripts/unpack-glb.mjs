import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const meshoptPath = pathToFileURL(
  "E:/Private Server/PB/PBLabs/node_modules/three/examples/jsm/libs/meshopt_decoder.module.js"
).href;
const { MeshoptDecoder } = await import(meshoptPath);

const [, , inPath, outPath] = process.argv;
if (!inPath || !outPath) {
  console.error("Usage: node unpack-glb.mjs <input.glb> <output.glb>");
  process.exit(1);
}

const raw = fs.readFileSync(inPath);
if (raw.length < 20) {
  throw new Error(`Invalid GLB (too short): ${inPath}`);
}
const magic = raw.readUInt32LE(0);
if (magic !== 0x46546c67) {
  throw new Error(`Invalid GLB magic 0x${magic.toString(16)}: ${inPath}`);
}

let offset = 12;
let jsonBuf = null;
let binBuf = Buffer.alloc(0);
while (offset + 8 <= raw.length) {
  const chunkLen = raw.readUInt32LE(offset);
  const chunkType = raw.readUInt32LE(offset + 4);
  const chunkData = raw.subarray(offset + 8, offset + 8 + chunkLen);
  if (chunkType === 0x4e4f534a && !jsonBuf) {
    jsonBuf = chunkData;
  } else if (chunkType === 0x004e4942 && binBuf.length === 0) {
    binBuf = chunkData;
  }
  offset += 8 + chunkLen;
}

if (!jsonBuf) {
  throw new Error(`Missing JSON chunk in ${inPath}`);
}
const json = JSON.parse(jsonBuf.toString("utf8"));

await MeshoptDecoder.ready;

const decodedBuffers = [];
const bufferViews = json.bufferViews || [];
for (let i = 0; i < bufferViews.length; i++) {
  const bv = bufferViews[i];
  const ext = bv.extensions?.EXT_meshopt_compression;
  if (ext) {
    const srcOff = ext.byteOffset || 0;
    const srcLen = ext.byteLength || 0;
    const src = new Uint8Array(binBuf.buffer, binBuf.byteOffset + srcOff, srcLen);
    const dst = new Uint8Array(ext.count * ext.byteStride);
    MeshoptDecoder.decodeGltfBuffer(
      dst,
      ext.count,
      ext.byteStride,
      src,
      ext.mode,
      ext.filter || "NONE"
    );
    delete bv.extensions.EXT_meshopt_compression;
    if (Object.keys(bv.extensions).length === 0) {
      delete bv.extensions;
    }
    bv.buffer = 0;
    bv.byteOffset = 0;
    bv.byteLength = dst.byteLength;
    decodedBuffers.push(dst);
  } else {
    const srcOff = bv.byteOffset || 0;
    const srcLen = bv.byteLength || 0;
    const copy = new Uint8Array(srcLen);
    if (srcLen > 0) {
      copy.set(new Uint8Array(binBuf.buffer, binBuf.byteOffset + srcOff, srcLen));
    }
    bv.buffer = 0;
    bv.byteOffset = 0;
    decodedBuffers.push(copy);
  }
}

const COMP_COUNT = {
  SCALAR: 1,
  VEC2: 2,
  VEC3: 3,
  VEC4: 4,
  MAT2: 4,
  MAT3: 9,
  MAT4: 16,
};
const COMP_BYTES = {
  5120: 1,
  5121: 1,
  5122: 2,
  5123: 2,
  5125: 4,
  5126: 4,
};

const FLOAT_ATTRS = new Set(["POSITION", "NORMAL", "TANGENT", "TEXCOORD_0", "TEXCOORD_1"]);
const floatAttrAccessors = new Set();
const positionAccessors = new Set();

for (const mesh of json.meshes || []) {
  for (const prim of mesh.primitives || []) {
    for (const [attr, accIdx] of Object.entries(prim.attributes || {})) {
      if (FLOAT_ATTRS.has(attr)) {
        floatAttrAccessors.add(accIdx);
        if (attr === "POSITION") {
          positionAccessors.add(accIdx);
        }
      }
    }
    for (const target of prim.targets || []) {
      for (const [attr, accIdx] of Object.entries(target)) {
        if (FLOAT_ATTRS.has(attr)) {
          floatAttrAccessors.add(accIdx);
        }
      }
    }
  }
}

const accessors = json.accessors || [];
for (const accIdx of floatAttrAccessors) {
  const acc = accessors[accIdx];
  if (!acc || acc.componentType === 5126 || acc.bufferView === undefined) {
    continue;
  }
  const numComps = COMP_COUNT[acc.type];
  const compBytes = COMP_BYTES[acc.componentType];
  if (!numComps || !compBytes) {
    continue;
  }
  const srcBv = bufferViews[acc.bufferView];
  const srcBuf = decodedBuffers[acc.bufferView];
  const srcView = new DataView(srcBuf.buffer, srcBuf.byteOffset, srcBuf.byteLength);
  const stride = srcBv.byteStride || numComps * compBytes;
  const baseOff = acc.byteOffset || 0;
  const count = acc.count;
  const normalized = Boolean(acc.normalized);

  const outF32 = new Float32Array(count * numComps);
  const minArr = positionAccessors.has(accIdx) ? new Array(numComps).fill(Infinity) : null;
  const maxArr = positionAccessors.has(accIdx) ? new Array(numComps).fill(-Infinity) : null;

  for (let i = 0; i < count; i++) {
    const elemOff = baseOff + i * stride;
    for (let c = 0; c < numComps; c++) {
      const off = elemOff + c * compBytes;
      let val = 0;
      switch (acc.componentType) {
        case 5120:
          val = srcView.getInt8(off);
          if (normalized) val = Math.max(val / 127.0, -1.0);
          break;
        case 5121:
          val = srcView.getUint8(off);
          if (normalized) val = val / 255.0;
          break;
        case 5122:
          val = srcView.getInt16(off, true);
          if (normalized) val = Math.max(val / 32767.0, -1.0);
          break;
        case 5123:
          val = srcView.getUint16(off, true);
          if (normalized) val = val / 65535.0;
          break;
        case 5125:
          val = srcView.getUint32(off, true);
          break;
      }
      outF32[i * numComps + c] = val;
      if (minArr) {
        if (val < minArr[c]) minArr[c] = val;
        if (val > maxArr[c]) maxArr[c] = val;
      }
    }
  }

  const outBytes = new Uint8Array(outF32.buffer, outF32.byteOffset, outF32.byteLength);
  const newBvIdx = bufferViews.length;
  bufferViews.push({
    buffer: 0,
    byteOffset: 0,
    byteLength: outBytes.byteLength,
    target: 34962,
    byteStride: numComps * 4,
  });
  decodedBuffers.push(outBytes);

  acc.bufferView = newBvIdx;
  acc.byteOffset = 0;
  acc.componentType = 5126;
  delete acc.normalized;
  if (minArr && count > 0) {
    acc.min = minArr;
    acc.max = maxArr;
  }
}

// Improve matte concrete/wall shading for lightmapped PB maps in standard Bevy PBR
for (const mat of json.materials || []) {
  if (mat?.extras?.lightMap) {
    mat.pbrMetallicRoughness = mat.pbrMetallicRoughness || {};
    if (mat.pbrMetallicRoughness.roughnessFactor === undefined) {
      mat.pbrMetallicRoughness.roughnessFactor = 0.90;
    }
    if (mat.pbrMetallicRoughness.metallicFactor === undefined) {
      mat.pbrMetallicRoughness.metallicFactor = 0.0;
    }
  }
}

// Re-pack decoded bufferViews into a single 4-byte aligned BIN chunk
let totalBinLen = 0;
for (let i = 0; i < bufferViews.length; i++) {
  totalBinLen = (totalBinLen + 3) & ~3;
  bufferViews[i].byteOffset = totalBinLen;
  totalBinLen += decodedBuffers[i].byteLength;
}
totalBinLen = (totalBinLen + 3) & ~3;

const packedBin = Buffer.alloc(totalBinLen);
for (let i = 0; i < bufferViews.length; i++) {
  const bytes = decodedBuffers[i];
  if (bytes.byteLength > 0) {
    packedBin.set(bytes, bufferViews[i].byteOffset);
  }
}

if (totalBinLen > 0) {
  json.buffers = [{ byteLength: totalBinLen }];
} else {
  delete json.buffers;
}

const stripExts = new Set(["EXT_meshopt_compression", "KHR_mesh_quantization"]);
if (Array.isArray(json.extensionsUsed)) {
  json.extensionsUsed = json.extensionsUsed.filter((e) => !stripExts.has(e));
  if (json.extensionsUsed.length === 0) delete json.extensionsUsed;
}
if (Array.isArray(json.extensionsRequired)) {
  json.extensionsRequired = json.extensionsRequired.filter((e) => !stripExts.has(e));
  if (json.extensionsRequired.length === 0) delete json.extensionsRequired;
}

let jsonOut = Buffer.from(JSON.stringify(json), "utf8");
const jsonPad = (4 - (jsonOut.length % 4)) % 4;
if (jsonPad > 0) {
  jsonOut = Buffer.concat([jsonOut, Buffer.alloc(jsonPad, 0x20)]);
}

const header = Buffer.alloc(12);
const totalOutLen = 12 + 8 + jsonOut.length + (totalBinLen > 0 ? 8 + totalBinLen : 0);
header.writeUInt32LE(0x46546c67, 0);
header.writeUInt32LE(2, 4);
header.writeUInt32LE(totalOutLen, 8);

const jsonHdr = Buffer.alloc(8);
jsonHdr.writeUInt32LE(jsonOut.length, 0);
jsonHdr.writeUInt32LE(0x4e4f534a, 4);

const parts = [header, jsonHdr, jsonOut];
if (totalBinLen > 0) {
  const binHdr = Buffer.alloc(8);
  binHdr.writeUInt32LE(totalBinLen, 0);
  binHdr.writeUInt32LE(0x004e4942, 4);
  parts.push(binHdr, packedBin);
}

fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, Buffer.concat(parts));
