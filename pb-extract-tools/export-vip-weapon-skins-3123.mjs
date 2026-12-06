#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { parsePack } from './i3pack/unpack.mjs';
import { encodePNG } from './i3r2/skin-glb.mjs';
import { decodeI3IPackEntry } from './lib/i3ib-3123.mjs';

const CLIENT_ROOT = process.env.PB_CLIENT_BR3123 || 'E:/Private Server/PB Sea v3.123';
const PACK_DIR = path.join(CLIENT_ROOT, 'Pack');
const OUT_DIR = path.join(process.env.PB_ASSETS || 'E:/Private Server/PB/pb-extract-tools/out-v12', 'weapon-skins');

const TARGETS = [
  {
    itemId: 105052,
    id: 'cheytac_m200_grs',
    kind: 'sniper',
    classType: 5,
    family: 'cheytac_m200',
    baseGlb: 'cheytac_m200.glb',
    pack: 'Weapon_Cheytac_M200_GRS.i3Pack',
    diffPattern: /cheytac_m200_grs_diff\.i3i$/i,
    replaceUri: 'tex/cheytac_m200/cheytac_m200_diff.png',
    outRel: 'cheytac_m200_grs/cheytac_m200_grs_diff.png',
    sharedCopies: [['cheytac_m200', 'psg-1_diff.png']],
  },
  {
    itemId: 106026,
    id: 'm1887_w_grs',
    kind: 'shotgun',
    classType: 6,
    family: 'm1887',
    baseGlb: 'm1887.glb',
    pack: 'Weapon_M1887_W_GRS.i3Pack',
    diffPattern: /m1887-w_grs_diff\.i3i$/i,
    replaceUri: 'tex/m1887/m1887_diff.png',
    outRel: 'm1887_w_grs/m1887_w_grs_diff.png',
    sharedCopies: [],
  },
  {
    itemId: 202071,
    id: 'glock18_gold',
    kind: 'handgun',
    classType: 2,
    family: 'glock18_ex',
    baseGlb: 'glock18_ex.glb',
    pack: 'Weapon_Glock18_Gold.i3Pack',
    diffPattern: /glock18_gold_diff\.i3i$/i,
    replaceUri: 'tex/glock18_ex/glock18.png',
    outRel: 'glock18_gold/glock18_gold_diff.png',
    sharedCopies: [['glock18_ex', 'glock18_stock.png']],
  },
];

const ALIAS_ITEMS = [
  { itemId: 103051, baseId: 'famas_g2' },
  { itemId: 110005, baseId: 'mk46' },
  { itemId: 301022, baseId: 'compound_bow_blue' },
];

function findEntry(pack, re) {
  for (const n of pack.nodes) {
    for (const f of n.files) {
      if (re.test(f.name) && f.offset != null) return f;
    }
  }
  return null;
}

function main() {
  fs.mkdirSync(OUT_DIR, { recursive: true });
  const extracted = [];

  for (const t of TARGETS) {
    const packPath = path.join(PACK_DIR, t.pack);
    if (!fs.existsSync(packPath)) throw new Error(`Missing pack: ${packPath}`);
    const packBuf = fs.readFileSync(packPath);
    const parsed = parsePack(packBuf);
    const entry = findEntry(parsed, t.diffPattern);
    if (!entry) throw new Error(`Diffuse .i3i not found in ${t.pack}`);
    const tex = decodeI3IPackEntry(packBuf, entry);
    if (!tex) throw new Error(`Failed to decode ${entry.name} in ${t.pack}`);

    const outPath = path.join(OUT_DIR, t.outRel);
    fs.mkdirSync(path.dirname(outPath), { recursive: true });
    fs.writeFileSync(outPath, encodePNG(tex.rgba, tex.w, tex.h));

    extracted.push({
      ...t,
      diffPattern: undefined,
      newUri: `tex/${t.outRel}`,
      size: `${tex.w}x${tex.h}`,
    });
    console.log(`Extracted ${t.id} (${t.itemId}) -> ${t.outRel} (${tex.w}x${tex.h})`);
  }

  fs.writeFileSync(
    path.join(OUT_DIR, 'weapon-skins-manifest.json'),
    JSON.stringify({ skins: extracted, aliases: ALIAS_ITEMS }, null, 2),
  );
}

main();
