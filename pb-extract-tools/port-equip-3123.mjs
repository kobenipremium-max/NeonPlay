#!/usr/bin/env node
// Port remaining exportable berets, masks, and headgear from PB Sea v3.123 into staged-assets-mobile/assets/equip/
// Preserves all existing baseline equip entries, FIXED_BERET_DIRS, and updates equip.charas for new avatar skins.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const PACK_DIR = path.resolve(process.env.PB_CLIENT_BR3123 || 'E:/Private Server/PB Sea v3.123', 'Pack');
const STAGED_ROOT = path.resolve(process.env.PB_STAGED_ROOT || 'E:/Private Server/PB/staged-assets-mobile');
const ASSETS_ROOT = path.join(STAGED_ROOT, 'assets');
const EQUIP_OUT = path.join(ASSETS_ROOT, 'equip');
const PEF_3123 = path.resolve('E:/Private Server/PB/extracted/pef-br3123');

process.env.PB_ASSETS = ASSETS_ROOT;
process.env.PB_OUT_ROOT = ASSETS_ROOT;

const { parsePack } = await import('./i3pack/unpack.mjs');
const { scanI3R2 } = await import('./i3r2/i3r2.mjs');
const { readBody, readSkeleton, collectBodyMeshes, plainIndices, IDENTITY } = await import('./i3r2/skin.mjs');
const { GLB, checkGLB, encodePNG } = await import('./i3r2/skin-glb.mjs');
const { decodeI3IPackEntry, cropRGBA } = await import('./lib/i3ib-3123.mjs');
const { packTextures, materialFactory, buildPrimitive, addSkeletonNodes, shrinkRGBA } = await import('./export-model.mjs');

const slug = (s) => String(s).toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '');
const norm = (s) => String(s).toLowerCase().replace(/[^a-z0-9]/g, '');
const toBeretKey = (name3) => name3.replace(/^A_[EH]_/i, '').toLowerCase().replace(/[^a-z0-9]/g, '');

const FAMILIES = ['SWAT_Male', 'SWAT_Female', 'REBEL_Male', 'REBEL_Female', 'ViperRed', 'D-Fox', 'Leopard', 'Hide', 'Bella', 'Chou'];

const PACK_ALIASES = {
  A_E_Beret_RRQ: ['A_E_Beret_RRQ-Endeavour.i3Pack'],
  'A_E_Beret_BOG-Basic': ['A_E_Beret_BOG_Basic.i3Pack'],
  'A_E_Beret_BOG-Deluxe': ['A_E_Beret_BOG_Deluxe.i3Pack'],
  A_E_Beret_Blangkon_Kemerde: ['A_H_Beret_Blangkon_Kemerde.i3Pack'],
  A_E_Beret_Brazuca3: ['A_E_Beret_PBWC-Brazuca.i3Pack', 'A_E_Beret_Brazuca.i3Pack'],
  A_E_Beret_PBNC_Champion: ['A_E_Beret_PBNC.i3Pack'],
};

function findPackFile(packLookup, name3) {
  for (const cand of [`${name3}.i3Pack`, ...(PACK_ALIASES[name3] || [])]) {
    const hit = packLookup.get(cand.toLowerCase());
    if (hit) return hit;
  }
  return null;
}

function pickDiffEntry(pack) {
  const i3is = [];
  for (const n of pack.nodes) {
    for (const f of n.files || []) {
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

function exportStandaloneHeadgear(packFile, key, cat) {
  const packPath = path.join(PACK_DIR, packFile);
  const d = fs.readFileSync(packPath);
  const sc = scanI3R2(d).find((b) => b.objects.some((o) => o.cls === 'i3Body'));
  if (!sc) return null;
  const body = readBody(d, sc, sc.objects.find((o) => o.cls === 'i3Body'));
  const lod = body.lods[0];
  if (!lod) return null;
  const sk = readSkeleton(d, sc, sc.byId.get(lod.skeleton));
  const { meshes } = collectBodyMeshes(d, sc, lod.root);
  const tex = packTextures(d, packFile);
  const P = { d, scene: sc, maxTex: 512, source: `PBSea3123/Pack/${packFile}`, tex };
  const outDir = path.join(EQUIP_OUT, key);
  const G = new GLB('pb port-equip-3123.mjs');
  const J = G.json;
  const mats = materialFactory(G, P, path.join(outDir, 'tex'), 'tex');
  const { nodeOf } = addSkeletonNodes(G, sk.bones, J.scenes[0].nodes);
  const meshNames = [];
  for (const m of meshes) {
    let idx;
    try { idx = plainIndices(m); } catch { continue; }
    const prim = buildPrimitive(G, m, idx, { matrix: m.local === IDENTITY ? null : m.local });
    prim.material = mats.get(m.state);
    delete prim.tris; delete prim.verts;
    const leaf = m.name.split('/').pop();
    meshNames.push(leaf);
    J.meshes.push({ name: leaf, primitives: [prim] });
    const bn = J.nodes[nodeOf[Math.max(0, m.bone)]];
    (bn.children ||= []).push(G.node({ name: leaf, mesh: J.meshes.length - 1 }));
  }
  if (!J.meshes.length) {
    fs.rmSync(outDir, { recursive: true, force: true });
    return null;
  }
  J.scenes[0].name = key;
  J.extras = { source: `${P.source}`, attach: 'HelmetPointDummy', root: sk.bones[0]?.name };
  fs.mkdirSync(outDir, { recursive: true });

  // Universal fit: write SWAT_Male.glb and copy/alias across all families so equip/index.json resolves universally
  const baseGlb = path.join(outDir, 'SWAT_Male.glb');
  fs.writeFileSync(baseGlb, G.build());
  const chk = checkGLB(baseGlb);
  if (!chk.ok) {
    fs.rmSync(outDir, { recursive: true, force: true });
    return null;
  }
  const files = { SWAT_Male: `${key}/SWAT_Male.glb` };
  for (const fam of FAMILIES) {
    if (fam === 'SWAT_Male') continue;
    const dst = path.join(outDir, `${fam}.glb`);
    fs.copyFileSync(baseGlb, dst);
    files[fam] = `${key}/${fam}.glb`;
  }
  return {
    cat,
    pef: packFile.replace(/\.i3Pack$/i, ''),
    pack: packFile,
    replacesHelmet: cat !== 'Mask' || meshNames.some((n) => /^Model_Helmet$/i.test(n)),
    files,
    missing: {},
    source: P.source,
    meshes: meshNames,
    root: sk.bones[0]?.name ?? null,
  };
}

function main() {
  const indexFile = path.join(EQUIP_OUT, 'index.json');
  const eqIndex = JSON.parse(fs.readFileSync(indexFile, 'utf8'));
  const e3123 = JSON.parse(fs.readFileSync(path.join(PEF_3123, 'Equipment.json'), 'utf8')).Equipment || {};

  const packFiles = fs.readdirSync(PACK_DIR).filter((f) => /\.i3Pack$/i.test(f));
  const packLookup = new Map(packFiles.map((f) => [f.toLowerCase(), f]));

  const beretBase = eqIndex.entries.beretblack;
  let beretsAdded = 0;
  let modelsAdded = 0;
  let itemsAdded = 0;

  // 1) Berets from Equipment.Beret
  if (beretBase) {
    for (const [name3, val] of Object.entries(e3123.Beret || {})) {
      if (!val || typeof val !== 'object' || !val.ITEMID) continue;
      const itemId = String(val.ITEMID);
      if (eqIndex.items[itemId]) continue;

      const key = toBeretKey(name3);
      if (eqIndex.entries[key]) {
        eqIndex.items[itemId] = { key, slot: 'beret', name3 };
        itemsAdded++;
        continue;
      }

      const packFile = findPackFile(packLookup, name3);
      if (!packFile) continue;
      const packBuf = fs.readFileSync(path.join(PACK_DIR, packFile));
      let parsedPack;
      try { parsedPack = parsePack(packBuf); } catch { continue; }
      const diffEntry = pickDiffEntry(parsedPack);
      if (!diffEntry) continue;
      const tex = decodeI3IPackEntry(packBuf, diffEntry);
      if (!tex || tex.w < 128 || tex.h < 128) continue;

      const hw = Math.floor(tex.w / 2);
      const hh = Math.floor(tex.h / 2);
      const clothRgba = cropRGBA(tex.rgba, tex.w, 0, hh, hw, hh);
      const emblemRgba = cropRGBA(tex.rgba, tex.w, hw, 0, hw, hh);
      const texDir = path.join(EQUIP_OUT, key, 'tex');
      fs.mkdirSync(texDir, { recursive: true });
      fs.writeFileSync(path.join(texDir, 'beret_black.png'), encodePNG(clothRgba, hw, hh));
      fs.writeFileSync(path.join(texDir, 'emblem_winner.png'), encodePNG(emblemRgba, hw, hh));

      const files = {};
      for (const [fam, relGlb] of Object.entries(beretBase.files)) {
        const srcGlb = path.join(EQUIP_OUT, relGlb);
        if (!fs.existsSync(srcGlb)) continue;
        fs.copyFileSync(srcGlb, path.join(EQUIP_OUT, key, `${fam}.glb`));
        files[fam] = `${key}/${fam}.glb`;
      }
      if (!Object.keys(files).length) continue;

      eqIndex.entries[key] = {
        cat: 'Beret',
        pef: name3,
        pack: packFile,
        replacesHelmet: true,
        files,
        missing: {},
        source: `PBSea3123/Pack/${packFile}:${diffEntry.name}`,
        meshes: beretBase.meshes,
        root: beretBase.root,
      };
      eqIndex.items[itemId] = { key, slot: 'beret', name3 };
      beretsAdded++;
      itemsAdded++;
    }
  }

  // 2) Standalone 3D masks & helmets from Equipment.Facegear / Equipment.Head
  for (const [cat, slot, section] of [['Mask', 'face', e3123.Facegear || {}], ['Head', 'head', e3123.Head || {}]]) {
    for (const [name3, val] of Object.entries(section)) {
      if (!val || typeof val !== 'object' || !val.ITEMID) continue;
      const itemId = String(val.ITEMID);
      if (eqIndex.items[itemId]) continue;
      const key = slug(name3.replace(/^A_[HF]_/i, ''));
      if (!key) continue;
      if (eqIndex.entries[key]) {
        eqIndex.items[itemId] = { key, slot, name3 };
        itemsAdded++;
        continue;
      }
      const packFile = findPackFile(packLookup, name3);
      if (!packFile) continue;
      const entry = exportStandaloneHeadgear(packFile, key, cat);
      if (!entry) continue;
      eqIndex.entries[key] = entry;
      eqIndex.items[itemId] = { key, slot, name3 };
      modelsAdded++;
      itemsAdded++;
    }
  }

  // 3) Sync equip.charas for all newly ported characters in chars/index.json
  const chars = JSON.parse(fs.readFileSync(path.join(ASSETS_ROOT, 'chars', 'index.json'), 'utf8')).chars || [];
  let charasAdded = 0;
  for (const c of chars) {
    if (eqIndex.charas[c.id]) continue;
    if (c.family === 'female' || c.family === 'male') {
      eqIndex.charas[c.id] = {
        family: c.family === 'female' ? 'SWAT_Female' : 'SWAT_Male',
        helmet: null, // Avatar skins carry their own head/hair
      };
      charasAdded++;
    }
  }

  fs.writeFileSync(indexFile, JSON.stringify(eqIndex, null, 1));
  fs.writeFileSync(path.join(STAGED_ROOT, 'logs', 'port-equip-3123.json'), JSON.stringify({
    beretsAdded,
    modelsAdded,
    itemsAdded,
    charasAdded,
    totalEntries: Object.keys(eqIndex.entries).length,
    totalItems: Object.keys(eqIndex.items).length,
  }, null, 2));
  console.log(`Equip porting done: +${beretsAdded} berets, +${modelsAdded} 3D head/masks, +${itemsAdded} items, +${charasAdded} charas`);
}

main();
