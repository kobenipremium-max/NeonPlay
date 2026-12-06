import { CONTENT_CHUNK, decodeContent, iiaDecode } from '../i3pack/unpack.mjs';
import { decodeI3IB, readI3IB } from '../i3r2/skin-glb.mjs';

const IIA_FORMS = [
  [() => 0, () => 0], [j => j, () => 0], [j => -j, () => 0], [(j, L) => L - j, () => 0],
  [(j, L) => j - L, () => 0], [(j, L) => L, () => 0], [(j, L) => -L, () => 0], [() => 0, (j, L) => L],
  [() => 0, j => j], [() => 0, (j, L) => L - j], [(j, L) => j ^ L, () => 0], [(j, L) => -(j ^ L), () => 0],
  [() => 0, (j, L) => j ^ L], [(j, L) => j + L, () => 0], [(j, L) => -j - L, () => 0], [() => 0, (j, L) => j + L],
];

const iiaKeyByte = (e, p, j, L) => {
  const [B, C] = IIA_FORMS[j & 15];
  return ((((e ^ (C(j, L) & 255)) - (B(j, L) & 255)) & 255) - (p ^ ((j + 1) & 255))) & 255;
};

/**
 * Decrypts a 3.123 `.i3i` (I3IB) payload using IIA2 key recovery from header zero bytes `0x1C..0x3B`.
 */
export function decodeI3IBContent(raw, attr) {
  if (!(attr & 0x08000000)) return raw;
  if (!(attr & 0x00010000)) return decodeContent(Buffer.from(raw), attr);
  if (raw.length < 0x3c) return null;
  const L0 = Math.min(CONTENT_CHUNK, raw.length);
  const K = [];
  for (let q = 0; q < 16; q++) {
    const j1 = 0x1c + ((q - 0x1c) & 15);
    const j2 = j1 + 16;
    const k1 = iiaKeyByte(raw[j1], 0, j1, L0);
    const k2 = iiaKeyByte(raw[j2], 0, j2, L0);
    if (k1 !== k2) return null;
    K.push(k1);
  }
  const out = Buffer.alloc(raw.length);
  for (let c = 0; c < raw.length; c += CONTENT_CHUNK) {
    iiaDecode(raw.subarray(c, Math.min(c + CONTENT_CHUNK, raw.length)), K, out, c);
  }
  return out.toString('latin1', 0, 4) === 'I3IB' ? out : null;
}

/**
 * Decodes an `.i3i` buffer entry from a pack into `{ w, h, rgba }`.
 */
export function decodeI3IPackEntry(packBuf, entry) {
  if (entry.offset == null || entry.offset + entry.size > packBuf.length) return null;
  const raw = packBuf.subarray(entry.offset, entry.offset + entry.size);
  const dec = decodeI3IBContent(raw, entry.attr);
  if (!dec) return null;
  const info = readI3IB(dec, 0);
  if (!info || info.kind === 'unsupported') return null;
  const rgba = decodeI3IB(dec, info);
  return { w: info.w, h: info.h, rgba };
}

/**
 * Crops an RGBA rectangle from an image buffer.
 */
export function cropRGBA(rgba, srcW, x, y, w, h) {
  const out = Buffer.alloc(w * h * 4);
  for (let row = 0; row < h; row++) {
    const srcOff = ((y + row) * srcW + x) * 4;
    rgba.copy(out, row * w * 4, srcOff, srcOff + w * 4);
  }
  return out;
}
