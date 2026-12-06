#!/usr/bin/env node
// PB Sea v3.123 avatar skins (F_S_*) Wraith / Hwarang -> chars/<id>/{model.glb,arms_1pv.glb,ragdoll.json}
//   node export-chars-3123.mjs
// LOD1 = 3PV full body, LOD0 = 1PV arms. Avatar skins carry no attach dummies / hit shapes: both are injected from
// out-v12/chars-3123-ref/inject.json (taken from the live `chou` GLB, same female skeleton naming).
import fs from 'node:fs';
import path from 'node:path';
import { loadPack, exportCharaGLB } from './export-model.mjs';
import { readSkeleton } from './i3r2/skin.mjs';

const PACKS = 'E:/Private Server/PB Sea v3.123/Pack';
const OUT = 'E:/Private Server/PB/pb-extract-tools/out-v12/chars-3123';
const REF = 'E:/Private Server/PB/pb-extract-tools/out-v12/chars-3123-ref';
const inject = JSON.parse(fs.readFileSync(path.join(REF, 'inject.json'), 'utf8'));
const AC = path.join(PACKS, 'Avatar_Common.i3Pack');
const HB = path.join(PACKS, 'F_S_DY_Hwarang-Blue.i3Pack');
const HR = path.join(PACKS, 'F_S_DY_Hwarang-Red.i3Pack');

const CHARS = [
  { id: 'wraith_red', pack: 'F_S_CH_Wraith-Red', team: 'red', itemId: 601528, itemName: 'Rica Wraith', hp: 120, itemIds: [601528, 601529], fb: [AC] },
  { id: 'wraith_blue', pack: 'F_S_CH_Wraith-Blue', team: 'blue', itemId: 602526, itemName: 'Chou Wraith', hp: 120, itemIds: [602526, 602527], fb: [AC] },
  { id: 'hwarang_red', pack: 'F_S_DY_Hwarang-Red', team: 'red', itemId: 601854, itemName: 'ViperRed Hwarang', hp: 115, itemIds: [601854, 601856], fb: [HB, AC] },
  { id: 'hwarang_blue', pack: 'F_S_DY_Hwarang-Blue', team: 'blue', itemId: 602853, itemName: 'KeenEyes Hwarang', hp: 115, itemIds: [602853, 602855], fb: [HR, AC] },
];

const log = console.log;
const entries = [];
let failed = 0;
for (const c of CHARS) {
  try {
    const outDir = path.join(OUT, 'chars', c.id);
    fs.rmSync(outDir, { recursive: true, force: true });
    fs.mkdirSync(outDir, { recursive: true });
    const run = (lodName, glbName, hitboxes) => {
      const P = loadPack(c.pack, { packDir: PACKS, texFallback: c.fb, i3s: `${c.pack}_${lodName}` });
      const lod = P.body.lods.map((l) => ({ l, n: readSkeleton(P.d, P.scene, P.scene.byId.get(l.skeleton)).bones.length })).sort((a, b) => b.n - a.n)[0].l;
      return exportCharaGLB(P, c.pack, lod, { outDir, glbName, texUri: 'tex', clips: null, hitboxes, log, inject: { dummies: inject.dummies, hitboxes: hitboxes ? inject.hitboxes : null } });
    };
    const main = run('LOD1', 'model.glb', true);
    const arms = run('LOD0', 'arms_1pv.glb', false);
    fs.copyFileSync(path.join(REF, 'chou', 'ragdoll.json'), path.join(outDir, 'ragdoll.json'));
    log(`${c.id}: body ${main.bones}b ${main.check.tris}t ${main.check.images}img boxes ${main.boxes.length} missing [${main.missing}] bounds ${JSON.stringify(main.check.bounds)} | arms ${arms.bones}b ${arms.check.tris}t missing [${arms.missing}]`);
    entries.push({ name: c.id, source: `PBSea3123/Pack/${c.pack}.i3Pack`, team: c.team, id: c.id, pack: `${c.pack}.i3Pack`, client: 'br3123', sourceVersion: 'Sea3123',
      itemId: c.itemId, itemName: c.itemName, hp: c.hp, itemIds: c.itemIds, charaResId: null, family: 'female', clipsFrom: 'swat_female',
      sourceStatus: { br3123: 'plain' }, model: `${c.id}/model.glb`, bones: main.bones, tris: main.check.tris, textures: main.check.images, bounds: main.check.bounds,
      clips: [], hitboxes: main.boxes, attach: main.attach, missingTextures: main.missing, keyedGeometriesSkipped: main.stats.keyed,
      arms1pv: { model: `${c.id}/arms_1pv.glb`, bones: arms.bones, tris: arms.check.tris, clips: [] } });
  } catch (e) { failed++; console.error(`${c.id}: FAILED ${e.stack}`); }
}
fs.writeFileSync(path.join(OUT, 'entries.json'), JSON.stringify(entries, null, 1));
console.log('entries', entries.length, 'failed', failed);
process.exit(failed ? 1 : 0);
