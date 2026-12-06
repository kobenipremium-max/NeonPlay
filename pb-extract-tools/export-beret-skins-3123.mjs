#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { decodeContent, parsePack } from './i3pack/unpack.mjs';
import { encodePNG } from './i3r2/skin-glb.mjs';
import { decodeI3IPackEntry, cropRGBA } from './lib/i3ib-3123.mjs';
import { parsePef, toJSON } from './pef/pef2json.mjs';

const CLIENT_ROOT = process.env.PB_CLIENT_BR3123 || 'E:/Private Server/PB Sea v3.123';
const PACK_DIR = path.join(CLIENT_ROOT, 'Pack');
const OUT_DIR = path.join(process.env.PB_ASSETS || 'E:/Private Server/PB/pb-extract-tools/out-v12', 'equip-berets');

const EXISTING_BERET_IDS = new Set([
  2700001, 2700002, 2700008, 2700010, 2700012, 2700013,
  2700019, 2700020, 2700021, 2700022, 2700023, 2700024,
]);

const PACK_ALIASES = {
  A_E_Beret_RRQ: ['A_E_Beret_RRQ-Endeavour.i3Pack'],
  'A_E_Beret_BOG-Basic': ['A_E_Beret_BOG_Basic.i3Pack'],
  'A_E_Beret_BOG-Deluxe': ['A_E_Beret_BOG_Deluxe.i3Pack'],
  A_E_Beret_Blangkon_Kemerde: ['A_H_Beret_Blangkon_Kemerde.i3Pack'],
  A_E_Beret_Brazuca3: ['A_E_Beret_PBWC-Brazuca.i3Pack', 'A_E_Beret_Brazuca.i3Pack'],
  A_E_Beret_PBNC_Champion: ['A_E_Beret_PBNC.i3Pack'],
};

const toKey = (name3) => name3.replace(/^A_[EH]_/i, '').toLowerCase().replace(/[^a-z0-9]/g, '');

function loadBeretsFromPef() {
  const scriptBuf = fs.readFileSync(path.join(PACK_DIR, 'Script.i3Pack'));
  const pack = parsePack(scriptBuf);
  for (const node of pack.nodes) {
    for (const file of node.files) {
      if (!/^Equipment\.pef$/i.test(file.name)) continue;
      const buf = decodeContent(scriptBuf.subarray(file.offset, file.offset + file.size), file.attr);
      const parsed = parsePef(buf);
      const json = toJSON(parsed, parsed.roots[0], false, 1);
      return Object.entries(json.Equipment?.Beret || {})
        .filter(([, v]) => v && typeof v === 'object' && v.ITEMID)
        .sort((a, b) => a[1].ITEMID - b[1].ITEMID);
    }
  }
  throw new Error('Equipment.pef not found in Script.i3Pack');
}

function findPackFile(packLookup, name3) {
  const candidates = [`${name3}.i3Pack`, ...(PACK_ALIASES[name3] || [])];
  for (const cand of candidates) {
    const hit = packLookup.get(cand.toLowerCase());
    if (hit) return hit;
  }
  return null;
}

function pickDiffEntry(pack) {
  const i3is = [];
  for (const n of pack.nodes) {
    for (const f of n.files) {
      if (/\.i3i$/i.test(f.name) && f.offset != null) i3is.push(f);
    }
  }
  const diffs = i3is.filter((f) => /_diff\.i3i$/i.test(f.name) || /diff.*\.i3i$/i.test(f.name));
  if (!diffs.length) return null;
  diffs.sort((a, b) => {
    const score = (fn) => (/blue/i.test(fn) ? 2 : /_red_diff\.i3i$/i.test(fn) ? 1 : 0);
    return score(a.name) - score(b.name) || a.name.length - b.name.length;
  });
  return diffs[0];
}

function main() {
  const packFiles = fs.readdirSync(PACK_DIR);
  const packLookup = new Map(packFiles.map((f) => [f.toLowerCase(), f]));
  const berets = loadBeretsFromPef();

  fs.mkdirSync(OUT_DIR, { recursive: true });
  const generated = [];
  const skipped = [];

  for (const [name3, val] of berets) {
    const itemId = val.ITEMID;
    if (EXISTING_BERET_IDS.has(itemId)) continue;

    const packFile = findPackFile(packLookup, name3);
    if (!packFile) {
      skipped.push({ itemId, name3, reason: 'pack_not_found' });
      continue;
    }

    const packBuf = fs.readFileSync(path.join(PACK_DIR, packFile));
    const parsedPack = parsePack(packBuf);
    const diffEntry = pickDiffEntry(parsedPack);
    if (!diffEntry) {
      skipped.push({ itemId, name3, pack: packFile, reason: 'no_diff_i3i' });
      continue;
    }

    const tex = decodeI3IPackEntry(packBuf, diffEntry);
    if (!tex || tex.w < 128 || tex.h < 128) {
      skipped.push({ itemId, name3, pack: packFile, diff: diffEntry.name, reason: 'decode_failed' });
      continue;
    }

    const key = toKey(name3);
    const hw = Math.floor(tex.w / 2);
    const hh = Math.floor(tex.h / 2);
    const clothRgba = cropRGBA(tex.rgba, tex.w, 0, hh, hw, hh);
    const emblemRgba = cropRGBA(tex.rgba, tex.w, hw, 0, hw, hh);

    const texDir = path.join(OUT_DIR, key, 'tex');
    fs.mkdirSync(texDir, { recursive: true });
    fs.writeFileSync(path.join(texDir, 'beret_black.png'), encodePNG(clothRgba, hw, hh));
    fs.writeFileSync(path.join(texDir, 'emblem_winner.png'), encodePNG(emblemRgba, hw, hh));

    generated.push({ itemId, key, name3, pack: packFile, diff: diffEntry.name, size: `${tex.w}x${tex.h}` });
  }

  fs.writeFileSync(
    path.join(OUT_DIR, 'beret-manifest.json'),
    JSON.stringify({ generatedCount: generated.length, skippedCount: skipped.length, generated, skipped }, null, 2),
  );
  console.log(`Berets extracted: ${generated.length}, skipped: ${skipped.length}`);
  if (skipped.length) console.log('Skipped:', skipped.map((s) => `${s.itemId}:${s.name3}(${s.reason})`).join(', '));
}

main();
