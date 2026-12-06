#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { parsePack } from './i3pack/unpack.mjs';
import { encodePNG } from './i3r2/skin-glb.mjs';
import { decodeI3IPackEntry } from './lib/i3ib-3123.mjs';

const CLIENT_ROOT = process.env.PB_CLIENT_BR3123 || 'E:/Private Server/PB Sea v3.123';
const PACK_DIR = path.join(CLIENT_ROOT, 'Pack');
const OUT_DIR = process.env.PBNC_OUT_DIR || './out/pbnc-textures';

const TARGETS = [
  { itemId: 103809, id: 'aug_a3_pbic2023', pack: 'Weapon_AUG_A3_PBIC2023.i3Pack', diffPattern: /^AUG_A3_PBIC2023_Diff\.i3i$/i },
  { itemId: 103811, id: 'famas_g2_commando_pbic2023', pack: 'Weapon_Famas_G2_Commando_PBIC2023.i3Pack', diffPattern: /^Famas_G2_PBIC2023_Diff\.i3i$/i },
  { itemId: 103811, id: 'famas_g2_commando_pbic2023_dotsight', pack: 'Weapon_Famas_G2_Commando_PBIC2023.i3Pack', diffPattern: /^DotSight_PBIC2023_2_Diff\.i3i$/i },
  { itemId: 103811, id: 'famas_g2_commando_pbic2023_rail', pack: 'Weapon_Famas_G2_Commando_PBIC2023.i3Pack', diffPattern: /^Rail_PBIC2023_Diff\.i3i$/i },
  { itemId: 103791, id: 'sc_2010_pbnc2022', pack: 'Weapon_SC-2010_PBNC2022.i3Pack', diffPattern: /^SC-2010_PBNC2022_Diff\.i3i$/i },
  { itemId: 106256, id: 'm1887_pbic2023', pack: 'Weapon_M1887_PBIC2023.i3Pack', diffPattern: /^M1887_PBIC2023_Diff\.i3i$/i },
  { itemId: 105536, id: 'taclite_t2_pbnc2022', pack: 'Weapon_Tactilite_T2_PBNC2022.i3Pack', diffPattern: /^Tactilite_T2_PBNC2022_Diff\.i3i$/i },
  { itemId: 105548, id: 'taclite_t2_pbic2023', pack: 'Weapon_Tactilite_T2_PBIC2023.i3Pack', diffPattern: /^Tactilite_T2_PBIC2023_Diff\.i3i$/i },
  { itemId: 106293, id: 'zombieslayer_pbnc2025_xv', pack: 'Weapon_Zombie_Slayer_PBNC2025_XV.i3Pack', diffPattern: /^Zombie_Slayer_PBNC2025_XV_Diff\.i3i$/i },
  { itemId: 106332, id: 'zombieslayer_pbnc2026_xvi', pack: 'Weapon_Zombie_Slayer_PBNC2026_XVI.i3Pack', diffPattern: /^Zombie_Slayer_PBNC2026_XVI_Diff\.i3i$/i },
  { itemId: 301397, id: 'fangblade_pbic2023', pack: 'Weapon_FangBlade_PBIC2023.i3Pack', diffPattern: /^FangBlade_PBIC2023_Diff\.i3i$/i },
  { itemId: 301450, id: 'fangblade_pbnc2025_xv', pack: 'Weapon_FangBlade_PBNC2025_XV.i3Pack', diffPattern: /^FangBlade_PBNC2025_XV_Diff\.i3i$/i },
  { itemId: 301498, id: 'fangblade_pbnc2026_xvi', pack: 'Weapon_FangBlade_PBNC2026_XVI.i3Pack', diffPattern: /^FangBlade_PBNC2026_XVI_Diff\.i3i$/i },
];

function findEntry(pack, re) {
  for (const n of pack.nodes) {
    for (const f of n.files) {
      if (re.test(f.name) && f.offset != null) return f;
    }
  }
  return null;
}

fs.mkdirSync(OUT_DIR, { recursive: true });
for (const t of TARGETS) {
  const packPath = path.join(PACK_DIR, t.pack);
  if (!fs.existsSync(packPath)) throw new Error(`Missing pack: ${packPath}`);
  const packBuf = fs.readFileSync(packPath);
  const parsed = parsePack(packBuf);
  const entry = findEntry(parsed, t.diffPattern);
  if (!entry) throw new Error(`Texture ${t.diffPattern} not found in ${t.pack}`);
  const tex = decodeI3IPackEntry(packBuf, entry);
  if (!tex) throw new Error(`Failed to decode ${entry.name} in ${t.pack}`);
  const outFile = path.join(OUT_DIR, `${t.id}.png`);
  fs.writeFileSync(outFile, encodePNG(tex.rgba, tex.w, tex.h));
  console.log(`Extracted ${t.id} (${t.itemId}) -> ${outFile} (${tex.w}x${tex.h})`);
}
