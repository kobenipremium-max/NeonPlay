#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { parsePack } from './i3pack/unpack.mjs';
import { encodePNG } from './i3r2/skin-glb.mjs';
import { decodeI3IPackEntry } from './lib/i3ib-3123.mjs';

const CLIENT_ROOT = process.env.PB_CLIENT_BR3123 || 'E:/Private Server/PB Sea v3.123';
const PACK_DIR = path.join(CLIENT_ROOT, 'Pack');
const OUT_DIR = path.join(process.env.PB_ASSETS || 'E:/Private Server/PB/pb-extract-tools/out-v12', 'exclusive-weapons');

const TARGETS = [
  {
    itemId: 106271,
    id: 'm1887_pbic2024_neon',
    name: 'M1887 PBIC2024 Neon',
    kind: 'shotgun',
    classType: 6,
    family: 'm1887',
    baseGlb: 'm1887.glb',
    baseStatId: 106005,
    pack: 'Weapon_M1887_PBIC2024_Neon.i3Pack',
    textures: [
      { diffPattern: /^m1887_pbic2024_diff\.i3i$/i, replaceUri: 'tex/m1887/m1887_diff.png', outRel: 'm1887_pbic2024_neon/m1887_pbic2024_neon_diff.png' },
    ],
  },
  {
    itemId: 103623,
    id: 'aug_a3_cyberpunk_deluxe',
    name: 'AUG A3 Cyberpunk Deluxe',
    kind: 'assault',
    classType: 3,
    family: 'aug_a3',
    baseGlb: 'aug_a3.glb',
    baseStatId: 103063,
    pack: 'Weapon_AUG_A3_Cyberpunk_Deluxe.i3Pack',
    textures: [
      { diffPattern: /aug_a3_cyberpunk_deluxe_diff\.i3i$/i, replaceUri: 'tex/aug_a3/aug_a3.png', outRel: 'aug_a3_cyberpunk_deluxe/aug_a3_cyberpunk_deluxe_diff.png' },
    ],
  },
  {
    itemId: 103543,
    id: 'aug_a3_evosgalaxy',
    name: 'AUG A3 EvosGalaxy',
    kind: 'assault',
    classType: 3,
    family: 'aug_a3',
    baseGlb: 'aug_a3.glb',
    baseStatId: 103063,
    pack: 'Weapon_AUG_A3_EvosGalaxy.i3Pack',
    textures: [
      { diffPattern: /aug_a3_evosgalaxy_diff\.i3i$/i, replaceUri: 'tex/aug_a3/aug_a3.png', outRel: 'aug_a3_evosgalaxy/aug_a3_evosgalaxy_diff.png' },
    ],
  },
  {
    itemId: 103544,
    id: 'sc_2010_evosgalaxy',
    name: 'SC-2010 EvosGalaxy',
    kind: 'assault',
    classType: 3,
    family: 'sc_2010',
    baseGlb: 'sc_2010.glb',
    baseStatId: 103153,
    pack: 'Weapon_SC-2010_EvosGalaxy.i3Pack',
    textures: [
      { diffPattern: /sc-2010_evosgalaxy_diff\.i3i$/i, replaceUri: 'tex/sc_2010/sc-2010_diff.png', outRel: 'sc_2010_evosgalaxy/sc_2010_evosgalaxy_diff.png' },
    ],
  },
  {
    itemId: 103787,
    id: 'aug_a3_element_fire',
    name: 'AUG A3 Element of Fire',
    kind: 'assault',
    classType: 3,
    family: 'aug_a3',
    baseGlb: 'aug_a3.glb',
    baseStatId: 103063,
    pack: 'Weapon_AUG_A3_Element_Fire.i3Pack',
    textures: [
      { diffPattern: /aug_a3_element_fire_diff\.i3i$/i, replaceUri: 'tex/aug_a3/aug_a3.png', outRel: 'aug_a3_element_fire/aug_a3_element_fire_diff.png' },
    ],
  },
  {
    itemId: 103274,
    id: 'aug_a3_demonic',
    name: 'AUG A3 Demonic',
    kind: 'assault',
    classType: 3,
    family: 'aug_a3',
    baseGlb: 'aug_a3.glb',
    baseStatId: 103063,
    pack: 'Weapon_AUG_A3_Demonic.i3Pack',
    textures: [
      { diffPattern: /aug_a3_demonic_diff\.i3i$/i, replaceUri: 'tex/aug_a3/aug_a3.png', outRel: 'aug_a3_demonic/aug_a3_demonic_diff.png' },
    ],
  },
  {
    itemId: 103336,
    id: 'aug_a3_samurai',
    name: 'AUG A3 Samurai',
    kind: 'assault',
    classType: 3,
    family: 'aug_a3',
    baseGlb: 'aug_a3.glb',
    baseStatId: 103063,
    pack: 'Weapon_AUG_A3_Samurai.i3Pack',
    textures: [
      { diffPattern: /aug_a3_samurai_diff\.i3i$/i, replaceUri: 'tex/aug_a3/aug_a3.png', outRel: 'aug_a3_samurai/aug_a3_samurai_diff.png' },
    ],
  },
  {
    itemId: 202115,
    id: 'glock18_samurai',
    name: 'Glock 18 Samurai',
    kind: 'handgun',
    classType: 2,
    family: 'glock18_ex',
    baseGlb: 'glock18_ex.glb',
    baseStatId: 202011,
    pack: 'Weapon_Glock18_Samurai.i3Pack',
    textures: [
      { diffPattern: /^glock18_samurai_diff\.i3i$/i, replaceUri: 'tex/glock18_ex/glock18.png', outRel: 'glock18_samurai/glock18_samurai_diff.png' },
      { diffPattern: /^glock18_samurai_stock_diff\.i3i$/i, replaceUri: 'tex/glock18_ex/glock18_stock.png', outRel: 'glock18_samurai/glock18_samurai_stock_diff.png' },
    ],
  },
  {
    itemId: 202175,
    id: 'glock18_shark',
    name: 'Glock 18 Shark',
    kind: 'handgun',
    classType: 2,
    family: 'glock18_ex',
    baseGlb: 'glock18_ex.glb',
    baseStatId: 202011,
    pack: 'Weapon_Glock18_Shark.i3Pack',
    textures: [
      { diffPattern: /^glock18_shark_diff\.i3i$/i, replaceUri: 'tex/glock18_ex/glock18.png', outRel: 'glock18_shark/glock18_shark_diff.png' },
      { diffPattern: /^glock18_stock_shark_diff\.i3i$/i, replaceUri: 'tex/glock18_ex/glock18_stock.png', outRel: 'glock18_shark/glock18_shark_stock_diff.png' },
    ],
  },
  {
    itemId: 301453,
    id: 'fangblade_mecha',
    name: 'FangBlade Mecha',
    kind: 'melee',
    classType: 1,
    family: 'fangblade',
    baseGlb: 'fangblade.glb',
    baseStatId: 301017,
    pack: 'Weapon_FangBlade_Mecha.i3Pack',
    textures: [
      { diffPattern: /fangblade_mecha_diff\.i3i$/i, replaceUri: 'tex/fangblade/fangblade_diff.png', outRel: 'fangblade_mecha/fangblade_mecha_diff.png' },
    ],
  },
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
    const replacements = [];

    for (const tx of t.textures) {
      const entry = findEntry(parsed, tx.diffPattern);
      if (!entry) throw new Error(`Texture matching ${tx.diffPattern} not found in ${t.pack}`);
      const tex = decodeI3IPackEntry(packBuf, entry);
      if (!tex) throw new Error(`Failed to decode ${entry.name} in ${t.pack}`);
      const outPath = path.join(OUT_DIR, tx.outRel);
      fs.mkdirSync(path.dirname(outPath), { recursive: true });
      fs.writeFileSync(outPath, encodePNG(tex.rgba, tex.w, tex.h));
      replacements.push({ replaceUri: tx.replaceUri, newUri: `tex/${tx.outRel}`, size: `${tex.w}x${tex.h}` });
      console.log(`Extracted ${t.id} (${t.itemId}) -> ${tx.outRel} (${tex.w}x${tex.h})`);
    }

    extracted.push({
      itemId: t.itemId,
      id: t.id,
      name: t.name,
      kind: t.kind,
      classType: t.classType,
      family: t.family,
      baseGlb: t.baseGlb,
      baseStatId: t.baseStatId,
      baseStatName: t.baseStatName || null,
      pack: t.pack,
      replacements,
    });
  }

  fs.writeFileSync(path.join(OUT_DIR, 'exclusive-manifest.json'), JSON.stringify({ weapons: extracted }, null, 2));
  console.log(`Total exclusive weapons extracted: ${extracted.length}`);
}

main();
