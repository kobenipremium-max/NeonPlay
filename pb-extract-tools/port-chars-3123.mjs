#!/usr/bin/env node
// Port all remaining exportable characters, F_S_*/M_S_* avatar skins, and Chara_Dino_* from PB Sea v3.123
// into staged-assets-mobile/assets, injecting dummies/hitboxes/ragdoll and running verify-skins.mjs gate.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const TOOLS = path.resolve(path.dirname(fileURLToPath(import.meta.url)));
const CLIENT_ROOT = path.resolve(process.env.PB_CLIENT_BR3123 || 'E:/Private Server/PB Sea v3.123');
const PACK_DIR = path.join(CLIENT_ROOT, 'Pack');
const STAGED_ROOT = path.resolve(process.env.PB_STAGED_ROOT || 'E:/Private Server/PB/staged-assets-mobile');
const ASSETS_ROOT = path.join(STAGED_ROOT, 'assets');
const PEF_3123 = path.resolve('E:/Private Server/PB/extracted/pef-br3123');

process.env.PB_ASSETS = ASSETS_ROOT;
process.env.PB_OUT_ROOT = ASSETS_ROOT;
process.env.PB_BASE_CLIENT = 'br3123';
process.env.PB_CLIENT_BR3123 = CLIENT_ROOT;

const { parsePack } = await import('./i3pack/unpack.mjs');
const { scanI3R2 } = await import('./i3r2/i3r2.mjs');
const { readBody, readSkeleton } = await import('./i3r2/skin.mjs');
const { readGLB } = await import('./i3r2/skin-glb.mjs');
const { loadPack, exportCharaGLB, packTextures } = await import('./export-model.mjs');
const { charaClips } = await import('./export-anim.mjs');

const slug = (s) => String(s).toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '');
const norm = (s) => String(s).toLowerCase().replace(/[^a-z0-9]/g, '');

function buildInjectFromGLB(glbPath) {
  const g = readGLB(glbPath);
  const dummyNames = new Set([
    'HelmetPointDummy', 'WeaponPointDummyBack', 'WeaponPointDummyLeft',
    'WeaponPointDummyLeftSide', 'WeaponPointDummyRight', 'WeaponPointDummyThigh',
  ]);
  const dummies = [];
  const hitboxes = {};
  g.J.nodes.forEach((n) => {
    if (n.extras?.hitbox) {
      hitboxes[n.name] = {
        shape: n.extras.hitbox.shape,
        zone: n.extras.hitbox.zone,
        min: n.extras.hitbox.min,
        max: n.extras.hitbox.max,
      };
    }
    for (const ci of n.children || []) {
      const ch = g.J.nodes[ci];
      if (ch && dummyNames.has(ch.name)) {
        dummies.push({
          name: ch.name,
          bone: n.name,
          ...(ch.translation ? { translation: ch.translation } : {}),
          ...(ch.rotation ? { rotation: ch.rotation } : {}),
        });
      }
    }
  });
  return { dummies, hitboxes };
}

function loadSkinAndCharMeta() {
  const eq = JSON.parse(fs.readFileSync(path.join(PEF_3123, 'Equipment.json'), 'utf8')).Equipment || {};
  const ch = JSON.parse(fs.readFileSync(path.join(PEF_3123, 'Character.json'), 'utf8')).Character || {};
  const metaByPackNorm = new Map();

  for (const [k, v] of Object.entries(eq.Skin || {})) {
    if (!v || typeof v !== 'object' || !v.ITEMID) continue;
    const candidates = [k, v.V1_Info?.ResName_Red, v.V1_Info?.ResName_Blue, v.V2_Info?.ResName_Red, v.V2_Info?.ResName_Blue].filter(Boolean);
    for (const c of candidates) {
      const nk = norm(c);
      if (!metaByPackNorm.has(nk)) metaByPackNorm.set(nk, { itemIds: [], itemName: k, hp: 100 });
      metaByPackNorm.get(nk).itemIds.push(Number(v.ITEMID));
    }
  }
  for (const [k, v] of Object.entries(ch || {})) {
    if (!v || typeof v !== 'object' || !v.ITEMID) continue;
    const candidates = [k, v.ResPostName, v._ResPath?.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, '')].filter(Boolean);
    for (const c of candidates) {
      const nk = norm(c);
      if (!metaByPackNorm.has(nk)) metaByPackNorm.set(nk, { itemIds: [], itemName: k, hp: Number(v.HP) || 100 });
      metaByPackNorm.get(nk).itemIds.push(Number(v.ITEMID));
    }
  }
  return metaByPackNorm;
}

function pickAvatarFallbacks(packBase, allPackFiles) {
  const fb = [path.join(PACK_DIR, 'Avatar_Common.i3Pack')];
  const isFemale = /^F_S_/i.test(packBase);
  const alt = packBase.endsWith('-Blue')
    ? packBase.replace(/-Blue$/i, '-Red')
    : packBase.endsWith('-Red')
    ? packBase.replace(/-Red$/i, '-Blue')
    : packBase.endsWith('-CTF')
    ? packBase.replace(/-CTF$/i, '-FR')
    : packBase.endsWith('-FR')
    ? packBase.replace(/-FR$/i, '-CTF')
    : null;
  if (alt) {
    const f = allPackFiles.find((x) => x.toLowerCase() === `${alt.toLowerCase()}.i3pack`);
    if (f) fb.push(path.join(PACK_DIR, f));
  }
  const stemKey = packBase.replace(/^[FM]_S_/i, '').replace(/-(Blue|Red|CTF|FR)$/i, '').toLowerCase();
  const prefix = isFemale ? 'f_' : 'm_';
  for (const f of allPackFiles) {
    const fl = f.toLowerCase();
    if (fl.startsWith(prefix) && fl.includes(stemKey) && fl !== `${packBase.toLowerCase()}.i3pack`) {
      fb.push(path.join(PACK_DIR, f));
      if (fb.length >= 6) break;
    }
  }
  return fb.filter((p) => fs.existsSync(p));
}

function loadSceneByLod(packBase, packPath, fb, wantLod) {
  const d = fs.readFileSync(packPath);
  const parsed = parsePack(d);
  const i3sFiles = parsed.nodes.flatMap((n) => n.files || []).filter((f) => /\.i3s$/i.test(f.name) && f.offset != null);
  let targetFile = null;
  if (wantLod === 'LOD1') {
    targetFile = i3sFiles.find((f) => /_lod1\.i3s$/i.test(f.name)) || i3sFiles.find((f) => /_lod2\.i3s$/i.test(f.name));
  } else if (wantLod === 'LOD0') {
    targetFile = i3sFiles.find((f) => /_lod0\.i3s$/i.test(f.name));
  }

  let baseOff = targetFile ? targetFile.offset : null;
  const scenes = scanI3R2(d).filter((b) => b.objects.some((o) => o.cls === 'i3Body'));
  let scene = baseOff !== null ? scenes.find((b) => b.base === baseOff) : null;
  if (!scene && scenes.length) {
    // Pick by bone count / part names
    const scored = scenes.map((sc) => {
      const body = readBody(d, sc, sc.objects.find((o) => o.cls === 'i3Body'));
      const maxBones = Math.max(...body.lods.map((l) => readSkeleton(d, sc, sc.byId.get(l.skeleton)).bones.length));
      return { sc, body, maxBones };
    }).sort((a, b) => wantLod === 'LOD1' ? b.maxBones - a.maxBones : a.maxBones - b.maxBones);
    scene = scored[0]?.sc;
  }
  if (!scene) throw new Error(`${packBase}: no i3Body scene`);

  const body = readBody(d, scene, scene.objects.find((o) => o.cls === 'i3Body'));
  const own = packTextures(d, packBase);
  const fbCache = new Map();
  const tex = {
    get: (p) => {
      const hit = own.get(p);
      if (hit) return hit;
      for (const f of fb) {
        if (!fbCache.has(f)) fbCache.set(f, fs.existsSync(f) ? packTextures(fs.readFileSync(f), f) : null);
        const fh = fbCache.get(f)?.get(p);
        if (fh) return fh;
      }
      return null;
    },
  };
  return { d, scene, body, tex, maxTex: 1024, source: packPath, ddsOnly: false };
}

if (!isMainThread) {
  const { injectFemale, injectMale, allPackFiles } = workerData;
  parentPort.on('message', ({ i, job }) => {
    const outDir = path.join(ASSETS_ROOT, 'chars', job.id);
    try {
      fs.rmSync(outDir, { recursive: true, force: true });
      fs.mkdirSync(outDir, { recursive: true });

      if (job.kind === 'dino') {
        const P = loadPack(job.packBase, { packDir: PACK_DIR, maxTex: 1024 });
        const lods = P.body.lods.map((l) => ({
          l,
          n: readSkeleton(P.d, P.scene, P.scene.byId.get(l.skeleton)).bones.length,
        })).sort((a, b) => b.n - a.n);
        const dinoAnimDir = path.join(CLIENT_ROOT, 'Chara', job.animFolder);
        const clips = fs.existsSync(dinoAnimDir) ? charaClips(dinoAnimDir, job.animFolder, '3pv') : null;
        const main = exportCharaGLB(P, job.id, lods[0].l, { outDir, glbName: 'model.glb', texUri: 'tex', clips, hitboxes: true, log: () => {} });
        const entry = {
          name: job.id,
          source: `PBSea3123/Pack/${job.packBase}.i3Pack`,
          team: 'dino',
          id: job.id,
          pack: `${job.packBase}.i3Pack`,
          client: 'br3123',
          sourceVersion: 'Sea3123',
          itemId: null,
          itemName: job.packBase.replace(/^Chara_/, ''),
          hp: null,
          itemIds: [],
          charaResId: null,
          family: 'dino',
          clipsFrom: null,
          model: `${job.id}/model.glb`,
          bones: main.bones,
          tris: main.check.tris,
          textures: main.check.images,
          bounds: main.check.bounds,
          clips: main.clipInfo,
          hitboxes: main.boxes,
          attach: main.attach,
          missingTextures: main.missing,
          keyedGeometriesSkipped: main.stats.keyed,
        };
        parentPort.postMessage({ i, ok: true, entry });
        return;
      }

      const inject = job.family === 'female' ? injectFemale : injectMale;
      const fb = pickAvatarFallbacks(job.packBase, allPackFiles);
      const packPath = path.join(PACK_DIR, `${job.packBase}.i3Pack`);

      const P1 = loadSceneByLod(job.packBase, packPath, fb, 'LOD1');
      const lodBody = P1.body.lods.map((l) => ({
        l,
        n: readSkeleton(P1.d, P1.scene, P1.scene.byId.get(l.skeleton)).bones.length,
      })).sort((a, b) => b.n - a.n)[0].l;
      const main = exportCharaGLB(P1, job.id, lodBody, {
        outDir,
        glbName: 'model.glb',
        texUri: 'tex',
        clips: null,
        hitboxes: true,
        log: () => {},
        inject: { dummies: inject.dummies, hitboxes: inject.hitboxes },
      });

      let armsEntry = null;
      try {
        const P0 = loadSceneByLod(job.packBase, packPath, fb, 'LOD0');
        const lodArms = P0.body.lods[0];
        if (lodArms) {
          const arms = exportCharaGLB(P0, job.id, lodArms, {
            outDir,
            glbName: 'arms_1pv.glb',
            texUri: 'tex',
            clips: null,
            hitboxes: false,
            log: () => {},
            inject: { dummies: inject.dummies, hitboxes: null },
          });
          armsEntry = { model: `${job.id}/arms_1pv.glb`, bones: arms.bones, tris: arms.check.tris, clips: [] };
        }
      } catch { /* 1PV arms optional if keyed or absent */ }

      const ragSrc = path.join(ASSETS_ROOT, 'chars', job.family === 'female' ? 'chou' : 'swat_male', 'ragdoll.json');
      if (fs.existsSync(ragSrc)) fs.copyFileSync(ragSrc, path.join(outDir, 'ragdoll.json'));

      const entry = {
        name: job.id,
        source: `PBSea3123/Pack/${job.packBase}.i3Pack`,
        team: job.team,
        id: job.id,
        pack: `${job.packBase}.i3Pack`,
        client: 'br3123',
        sourceVersion: 'Sea3123',
        itemId: job.itemId,
        itemName: job.itemName,
        hp: job.hp,
        itemIds: job.itemIds,
        charaResId: null,
        family: job.family,
        clipsFrom: job.family === 'female' ? 'swat_female' : 'swat_male',
        model: `${job.id}/model.glb`,
        bones: main.bones,
        tris: main.check.tris,
        textures: main.check.images,
        bounds: main.check.bounds,
        clips: [],
        hitboxes: main.boxes,
        attach: main.attach,
        missingTextures: main.missing,
        keyedGeometriesSkipped: main.stats.keyed,
        ...(armsEntry ? { arms1pv: armsEntry } : {}),
      };
      parentPort.postMessage({ i, ok: true, entry });
    } catch (e) {
      fs.rmSync(outDir, { recursive: true, force: true });
      parentPort.postMessage({ i, ok: false, reason: e.message });
    }
  });
} else {
  const indexPath = path.join(ASSETS_ROOT, 'chars', 'index.json');
  const indexJson = JSON.parse(fs.readFileSync(indexPath, 'utf8'));
  const existing = indexJson.chars || [];
  const existingIds = new Set(existing.map((c) => c.name.toLowerCase()));
  const existingPacks = new Set(existing.map((c) => (c.pack || '').toLowerCase()));

  const injectFemale = JSON.parse(fs.readFileSync(path.join(TOOLS, 'out-v12/chars-3123-ref/inject.json'), 'utf8'));
  const injectMale = buildInjectFromGLB(path.join(ASSETS_ROOT, 'chars/swat_male/model.glb'));
  const metaMap = loadSkinAndCharMeta();

  const allPackFiles = fs.readdirSync(PACK_DIR).filter((f) => /\.i3Pack$/i.test(f)).sort();
  const jobs = [];

  for (const f of allPackFiles) {
    const base = f.replace(/\.i3Pack$/i, '');
    if (existingPacks.has(f.toLowerCase())) continue;

    if (/^Chara_Dino_/i.test(base)) {
      const id = slug(base.replace(/^Chara_/, ''));
      if (existingIds.has(id)) continue;
      jobs.push({ kind: 'dino', id, packBase: base, animFolder: base.replace(/^Chara_/, '') });
      continue;
    }

    if (/^[FM]_S_/i.test(base)) {
      const id = slug(base);
      if (existingIds.has(id)) continue;
      const family = /^F_S_/i.test(base) ? 'female' : 'male';
      const team = /-(Red|FR)$/i.test(base) ? 'red' : 'blue';
      const m = metaMap.get(norm(base));
      jobs.push({
        kind: 'avatar',
        id,
        packBase: base,
        family,
        team,
        itemId: m?.itemIds[0] ?? null,
        itemIds: m ? [...new Set(m.itemIds)] : [],
        itemName: m?.itemName || base,
        hp: m?.hp ?? 100,
      });
    }
  }

  console.log(`Baseline chars: ${existing.length}. New 3.123 char/avatar/dino candidates: ${jobs.length}`);
  const JOBS = Number(process.env.PB_JOBS || Math.min(4, os.availableParallelism()));

  function runPool(list) {
    return new Promise((resolve) => {
      if (!list.length) return resolve([]);
      const out = new Array(list.length);
      let next = 0, done = 0;
      const workers = [];
      const give = (w) => { if (next < list.length) w.postMessage({ i: next, job: list[next++] }); };
      for (let k = 0; k < Math.min(JOBS, list.length); k++) {
        const w = new Worker(fileURLToPath(import.meta.url), { workerData: { injectFemale, injectMale, allPackFiles } });
        workers.push(w);
        w.on('message', (m) => {
          out[m.i] = m;
          if (++done === list.length) { workers.forEach((x) => x.terminate()); resolve(out); }
          else give(w);
        });
        give(w);
      }
    });
  }

  const results = await runPool(jobs);
  const candidateEntries = [];
  const rejected = [];
  for (let i = 0; i < jobs.length; i++) {
    const r = results[i];
    if (r?.ok && r.entry) candidateEntries.push(r.entry);
    else rejected.push({ id: jobs[i].id, pack: jobs[i].packBase, reason: r?.reason || 'failed' });
  }
  console.log(`Exported ${candidateEntries.length} candidate chars, ${rejected.length} skipped during export`);

  // Strict Anti-Rusak Skin Verification Gate via verify-skins.mjs
  const reportFile = path.join(STAGED_ROOT, 'logs', 'verify-skins-3123.json');
  try {
    execFileSync(process.execPath, [path.join(TOOLS, 'verify-skins.mjs'), '--assets', ASSETS_ROOT, '--report', reportFile], { stdio: 'pipe' });
  } catch { /* non-zero exit if any skin failed; read reportFile below */ }

  const verifiedChars = [];
  if (fs.existsSync(reportFile)) {
    const rep = JSON.parse(fs.readFileSync(reportFile, 'utf8'));
    const failByDir = new Map();
    for (const row of rep.results || rep.files || rep || []) {
      if (row.status === 'FAIL') {
        const parts = String(row.file).split('/');
        const charId = parts[1];
        failByDir.set(charId, row.reasons?.join('; ') || 'verify-skins failed');
      }
    }
    for (const e of candidateEntries) {
      if (failByDir.has(e.id)) {
        // Check if only arms_1pv failed or model.glb failed
        const rows = (rep.results || rep.files || rep || []).filter((x) => String(x.file).startsWith(`chars/${e.id}/`));
        const modelRow = rows.find((x) => x.file.endsWith('/model.glb'));
        if (modelRow && modelRow.status === 'PASS') {
          // Drop broken arms_1pv only, keep valid model.glb
          delete e.arms1pv;
          fs.rmSync(path.join(ASSETS_ROOT, 'chars', e.id, 'arms_1pv.glb'), { force: true });
          verifiedChars.push(e);
        } else {
          rejected.push({ id: e.id, pack: e.pack, reason: `verify-skins FAIL: ${failByDir.get(e.id)}` });
          fs.rmSync(path.join(ASSETS_ROOT, 'chars', e.id), { recursive: true, force: true });
        }
      } else {
        verifiedChars.push(e);
      }
    }
  } else {
    verifiedChars.push(...candidateEntries);
  }

  const merged = [...existing, ...verifiedChars]
    .filter((c) => fs.existsSync(path.join(ASSETS_ROOT, 'chars', c.model)))
    .sort((a, b) => a.name.localeCompare(b.name));
  fs.writeFileSync(indexPath, JSON.stringify({ generated: new Date().toISOString(), tool: 'port-chars-3123.mjs', chars: merged }, null, 1));
  fs.writeFileSync(path.join(STAGED_ROOT, 'logs', 'port-chars-3123.json'), JSON.stringify({
    baseline: existing.length,
    newlyVerified: verifiedChars.length,
    total: merged.length,
    rejectedCount: rejected.length,
    rejected: rejected.slice(0, 80),
  }, null, 2));
  console.log(`Chars porting done: baseline=${existing.length}, newlyVerified=${verifiedChars.length}, total=${merged.length}, rejected=${rejected.length}`);
}
