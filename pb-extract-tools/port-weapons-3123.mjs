#!/usr/bin/env node
// Port all remaining exportable 3D weapon models and texture-swap weapon skins from PB Sea v3.123
// into staged-assets-mobile/assets, preserving existing baseline entries (including Glacier & Neon).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads';
import { fileURLToPath } from 'node:url';

const TOOLS = path.resolve(path.dirname(fileURLToPath(import.meta.url)));
const PACK_DIR = path.resolve(process.env.PB_CLIENT_BR3123 || 'E:/Private Server/PB Sea v3.123', 'Pack');
const STAGED_ROOT = path.resolve(process.env.PB_STAGED_ROOT || 'E:/Private Server/PB/staged-assets-mobile');
const ASSETS_ROOT = path.join(STAGED_ROOT, 'assets');
const PEF_3123 = path.resolve('E:/Private Server/PB/extracted/pef-br3123');

process.env.PB_ASSETS = ASSETS_ROOT;
process.env.PB_OUT_ROOT = ASSETS_ROOT;
process.env.PB_BASE_CLIENT = 'br3123';
process.env.PB_CLIENT_BR3123 = path.resolve(PACK_DIR, '..');

const { scanI3R2 } = await import('./i3r2/i3r2.mjs');
const { readBody, collectBodyMeshes, plainIndices } = await import('./i3r2/skin.mjs');
const { GLB, checkGLB, readGLB, encodePNG, stem } = await import('./i3r2/skin-glb.mjs');
const { exportWeapon, packTextures, shrinkRGBA } = await import('./export-model.mjs');
const { decodeI3IB } = await import('./i3r2/skin-glb.mjs');

const slug = (s) => String(s).toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '');
const norm = (s) => String(s).toLowerCase().replace(/[^a-z0-9]/g, '');

const KIND_MAP = {
  1: 'knife', 2: 'pistol', 3: 'rifle', 4: 'smg', 5: 'sniper', 6: 'shotgun',
  7: 'grenade', 8: 'grenade', 9: 'mission', 10: 'mg', 11: 'grenade_shell',
  12: 'bomb', 13: 'pistol', 14: 'dual_pistol', 15: 'dual_knife', 16: 'launcher',
  17: 'object', 18: 'dual_smg', 19: 'dino', 23: 'knuckle', 26: 'bow',
  27: 'grenade', 28: 'grenade', 34: 'shield', 35: 'dual_shotgun',
};

const FAMILY_FROM_CLASS = {
  1: 'KNIFE', 2: 'HG', 3: 'AR', 4: 'SMG', 5: 'SR', 6: 'SG',
  7: 'GRENADE', 8: 'GRENADE', 10: 'MG', 13: 'HG', 14: 'HG',
  15: 'KNIFE', 18: 'SMG', 23: 'KNIFE', 26: 'SR', 27: 'GRENADE', 28: 'GRENADE', 35: 'SG',
};

function readWeaponPefs() {
  const wJson = JSON.parse(fs.readFileSync(path.join(PEF_3123, 'Weapon.json'), 'utf8'));
  const tcJson = JSON.parse(fs.readFileSync(path.join(PEF_3123, 'texture_change_Weapon.json'), 'utf8'));
  const tc = tcJson['i3s reference']?.Weapon || {};
  const list = [];
  const walk = (o, p) => {
    if (!o || typeof o !== 'object') return;
    if (o._ResName !== undefined) { list.push({ key: p.split('/').pop(), group: p, ...o }); return; }
    for (const k of Object.keys(o)) walk(o[k], p + '/' + k);
  };
  walk(wJson.WeaponList || {}, '');
  const items = list
    .filter((w) => w._ResName && w.ITEMID)
    .map((w) => ({
      itemId: Number(w.ITEMID),
      key: w.key,
      res: w._ResName,
      skin: w._ResName_I3S || w._ResName_i3S || null,
      classType: w._ClassType ?? (w.ITEMID >= 1000000 ? Math.floor(w.ITEMID / 1000) % 1000 : Math.floor(w.ITEMID / 1000) % 100),
      family: w.LinkedToCharaAI || null,
      raw: w,
    }));
  return { items, tc };
}

function inspectWeaponPack(filePath) {
  let d;
  try { d = fs.readFileSync(filePath); } catch { return { kind: 'unreadable' }; }
  let sc;
  try { sc = scanI3R2(d).find((b) => b.objects.some((o) => o.cls === 'i3Body')); } catch { sc = null; }
  if (!sc) {
    const tex = packTextures(d, path.basename(filePath));
    return tex.size > 0 ? { kind: 'texOnly', stems: [...tex.stems] } : { kind: 'empty' };
  }
  try {
    const body = readBody(d, sc, sc.objects.find((o) => o.cls === 'i3Body'));
    const lod = body.lods[0];
    if (!lod) return { kind: 'noLod' };
    let plain = 0, keyedBad = 0;
    for (const m of collectBodyMeshes(d, sc, lod.root).meshes) {
      if (/_Master$/.test(m.name)) continue;
      try { plainIndices(m); plain++; } catch { keyedBad++; }
    }
    if (!plain) return { kind: 'keyedFail', keyedBad };
    return { kind: 'model', plain, keyedBad };
  } catch (e) {
    return { kind: 'parseErr', err: e.message };
  }
}

function patchSkinGLB(baseGlbPath, outGlbPath, skinId, replacements) {
  // replacements: Map(baseFileLower -> newUriRelativeToModelsDir)
  const g = fs.readFileSync(baseGlbPath);
  const jl = g.readUInt32LE(12);
  const J = JSON.parse(g.toString('utf8', 20, 20 + jl));
  const binChunk = g.subarray(20 + jl); // includes BIN header + BIN payload

  let swapped = 0;
  for (const im of J.images || []) {
    if (!im.uri) continue;
    const baseName = path.posix.basename(decodeURIComponent(im.uri)).toLowerCase();
    const hit = replacements.get(baseName);
    if (hit) {
      im.uri = hit;
      swapped++;
    }
  }
  for (const mat of J.materials || []) {
    if (!mat.extras) continue;
    for (const k of ['pbNormal', 'pbSpec', 'pbRef', 'pbEmissive']) {
      if (typeof mat.extras[k] !== 'string') continue;
      const baseName = path.posix.basename(decodeURIComponent(mat.extras[k])).toLowerCase();
      const hit = replacements.get(baseName);
      if (hit) {
        mat.extras[k] = hit;
        swapped++;
      }
    }
  }
  if (!swapped) return { ok: false, reason: 'no matching texture slot swapped' };

  J.extras = { ...(J.extras || {}), skinOf: path.basename(baseGlbPath, '.glb'), skinId };
  let js = Buffer.from(JSON.stringify(J), 'utf8');
  js = Buffer.concat([js, Buffer.alloc((4 - (js.length % 4)) % 4, 0x20)]);
  const hdr = Buffer.alloc(12);
  hdr.write('glTF', 0, 'latin1');
  hdr.writeUInt32LE(2, 4);
  hdr.writeUInt32LE(12 + 8 + js.length + binChunk.length, 8);
  const jh = Buffer.alloc(8);
  jh.writeUInt32LE(js.length, 0);
  jh.write('JSON', 4, 'latin1');
  fs.writeFileSync(outGlbPath, Buffer.concat([hdr, jh, js, binChunk]));
  const chk = checkGLB(outGlbPath);
  return { ok: chk.ok, swapped, chk };
}

function buildFallbackTexList(packName, resName, allPacksMap) {
  const out = [];
  const seen = new Set();
  const add = (n) => {
    const f = allPacksMap.get(`weapon_${norm(n)}.i3pack`) || allPacksMap.get(`weapon_${n.toLowerCase()}.i3pack`);
    if (f && !seen.has(f) && n.toLowerCase() !== packName.toLowerCase()) {
      seen.add(f);
      out.push(path.join(PACK_DIR, f));
    }
  };
  if (resName) add(resName);
  const parts = packName.split('_');
  for (let k = parts.length - 1; k >= 1; k--) add(parts.slice(0, k).join('_'));
  return out;
}

if (!isMainThread) {
  const { allPacksMap } = workerData;
  const packMap = new Map(allPacksMap);
  parentPort.on('message', ({ i, job }) => {
    try {
      if (job.type === 'model') {
        const entry = exportWeapon({
          pack: job.pack,
          id: job.id,
          kind: job.kind,
          packDir: PACK_DIR,
          texFallback: buildFallbackTexList(job.n, job.res, packMap),
          maxTex: 1024,
          extra: job.extra,
        }, { outRoot: ASSETS_ROOT, log: () => {}, maxTex: 1024 });
        if (!entry || entry.tris <= 0) {
          parentPort.postMessage({ i, ok: false, reason: '0 tris' });
        } else {
          parentPort.postMessage({ i, ok: true, entry });
        }
      } else if (job.type === 'skin') {
        const baseGlb = path.join(ASSETS_ROOT, 'weapons', 'models', job.baseFile);
        const { J } = readGLB(baseGlb);
        const slotFiles = new Set();
        for (const im of J.images || []) if (im.uri) slotFiles.add(path.posix.basename(decodeURIComponent(im.uri)).toLowerCase());
        for (const mat of J.materials || []) for (const k of ['pbNormal', 'pbSpec', 'pbRef', 'pbEmissive']) {
          if (typeof mat.extras?.[k] === 'string') slotFiles.add(path.posix.basename(decodeURIComponent(mat.extras[k])).toLowerCase());
        }
        const skinPackPath = path.join(PACK_DIR, `Weapon_${job.skinPack}.i3Pack`);
        const lib = packTextures(fs.readFileSync(skinPackPath), skinPackPath);
        const texOutDir = path.join(ASSETS_ROOT, 'weapons', 'models', 'tex', job.sid);
        const replacements = new Map();

        // 1) Explicit texture_change_Weapon LOD 0 mapping if present
        if (job.lod0) {
          for (const [origTex, newTex] of Object.entries(job.lod0)) {
            if (!newTex || newTex === '(null)') continue;
            const origBase = `${stem(origTex).replace(/[^\w.-]+/g, '_')}.png`.toLowerCase();
            if (!slotFiles.has(origBase)) continue;
            const t = lib.get(newTex);
            if (!t) continue;
            const rgba = shrinkRGBA(decodeI3IB(t.buf, t), t.w, t.h, 1024);
            let hasAlpha = false;
            for (let p = 3; p < rgba.rgba.length; p += 4) if (rgba.rgba[p] < 250) { hasAlpha = true; break; }
            const outName = `${stem(t.srcPath || newTex).replace(/[^\w.-]+/g, '_')}.png`;
            fs.mkdirSync(texOutDir, { recursive: true });
            fs.writeFileSync(path.join(texOutDir, outName), encodePNG(rgba.rgba, rgba.w, rgba.h, hasAlpha));
            replacements.set(origBase, `tex/${job.sid}/${encodeURIComponent(outName)}`);
          }
        }
        // 2) Suffix/stem match for remaining slots (e.g. *_diff.png vs *_Diff.i3i)
        if (!replacements.size && lib.size > 0) {
          const skinStems = [...lib.stems];
          for (const slot of slotFiles) {
            const roleMatch = slot.match(/_(diff|norm|spec|ref|emissive|mask)\.png$/i);
            const role = roleMatch ? roleMatch[1].toLowerCase() : 'diff';
            const cand = skinStems.find((s) => s.toLowerCase().endsWith(`_${role}`)) || (role === 'diff' ? skinStems.find((s) => !/_(norm|spec|ref|emissive)$/i.test(s)) : null);
            if (!cand) continue;
            const t = lib.get(cand);
            if (!t) continue;
            const rgba = shrinkRGBA(decodeI3IB(t.buf, t), t.w, t.h, 1024);
            let hasAlpha = false;
            for (let p = 3; p < rgba.rgba.length; p += 4) if (rgba.rgba[p] < 250) { hasAlpha = true; break; }
            const outName = `${stem(t.srcPath || cand).replace(/[^\w.-]+/g, '_')}.png`;
            fs.mkdirSync(texOutDir, { recursive: true });
            fs.writeFileSync(path.join(texOutDir, outName), encodePNG(rgba.rgba, rgba.w, rgba.h, hasAlpha));
            replacements.set(slot, `tex/${job.sid}/${encodeURIComponent(outName)}`);
          }
        }
        if (!replacements.size) {
          parentPort.postMessage({ i, ok: false, reason: 'no textures matched base slots' });
          return;
        }
        const outGlb = path.join(ASSETS_ROOT, 'weapons', 'models', `${job.sid}.glb`);
        const res = patchSkinGLB(baseGlb, outGlb, job.sid, replacements);
        if (!res.ok) {
          fs.rmSync(outGlb, { force: true });
          fs.rmSync(texOutDir, { recursive: true, force: true });
          parentPort.postMessage({ i, ok: false, reason: res.reason || res.chk?.errors?.join('; ') });
          return;
        }
        const entry = {
          ...job.baseTemplate,
          id: job.sid,
          file: `${job.sid}.glb`,
          pack: `Weapon_${job.skinPack}`,
          client: 'br3123',
          sourceVersion: 'Sea3123',
          skinOf: job.baseId,
          textured: res.chk.images > 0,
          itemId: job.itemId ?? job.baseTemplate.itemId,
          itemIds: job.itemIds?.length ? job.itemIds : [job.itemId].filter(Boolean),
          items: job.sItems,
          source: `PBSea3123/Pack/Weapon_${job.skinPack}.i3Pack`,
        };
        parentPort.postMessage({ i, ok: true, entry });
      }
    } catch (e) {
      parentPort.postMessage({ i, ok: false, reason: e.message });
    }
  });
} else {
  const modelsIndexPath = path.join(ASSETS_ROOT, 'weapons', 'models', 'index.json');
  const modelsIndex = JSON.parse(fs.readFileSync(modelsIndexPath, 'utf8'));
  const existingWeapons = modelsIndex.weapons || [];
  const existingById = new Map(existingWeapons.map((w) => [w.id, w]));
  const existingPacks = new Set(existingWeapons.map((w) => (w.pack || '').replace(/\.i3Pack$/i, '').toLowerCase()));

  const { items, tc } = readWeaponPefs();
  const resOf = new Map();
  for (const it of items) {
    for (const r of [it.res, it.skin]) {
      if (!r) continue;
      const k = norm(r);
      if (!resOf.has(k)) resOf.set(k, []);
      resOf.get(k).push(it);
    }
  }

  const allPackFiles = fs.readdirSync(PACK_DIR).filter((f) => /^Weapon_.*\.i3Pack$/i.test(f)).sort();
  const allPacksMap = allPackFiles.map((f) => [f.toLowerCase(), f]);
  const allPackEntries = [];
  console.log(`Inspecting ${allPackFiles.length} Weapon_*.i3Pack files in PB Sea v3.123...`);

  const modelJobs = [];
  const texOnlyPacks = new Map(); // norm(n) -> n

  for (const f of allPackFiles) {
    const n = f.replace(/^Weapon_/i, '').replace(/\.i3Pack$/i, '');
    const id = slug(n);
    if (existingById.has(id) || existingPacks.has(`weapon_${n.toLowerCase()}`)) continue;
    const insp = inspectWeaponPack(path.join(PACK_DIR, f));
    if (insp.kind === 'model') {
      const own = resOf.get(norm(n)) || [];
      const main = own.find((it) => norm(it.key) === norm(n)) || own[0];
      const classType = main?.classType ?? null;
      const kind = KIND_MAP[classType] || 'rifle';
      modelJobs.push({
        type: 'model', n, pack: `Weapon_${n}`, id, kind, res: main?.res || n,
        extra: {
          client: 'br3123', sourceVersion: 'Sea3123',
          itemId: main?.itemId ?? null, itemSource: main ? 'Weapon.pef (3.123)' : null,
          itemIds: [...new Set(own.map((x) => x.itemId))],
          classType, family: slug(main?.family || n.split('_')[0]), animSet: main?.family || null,
          items: own.map((it) => ({ itemId: it.itemId, key: it.key, skin: it.skin })),
        },
      });
    } else if (insp.kind === 'texOnly') {
      texOnlyPacks.set(norm(n), n);
    } else {
      allPackEntries.push({ pack: f, skipped: insp.kind, err: insp.err });
    }
  }

  const JOBS = Number(process.env.PB_JOBS || Math.min(4, os.availableParallelism()));
  function runWorkerJobs(jobs) {
    return new Promise((resolve) => {
      if (!jobs.length) return resolve([]);
      const out = new Array(jobs.length);
      let next = 0, done = 0;
      const workers = [];
      const give = (w) => { if (next < jobs.length) w.postMessage({ i: next, job: jobs[next++] }); };
      for (let k = 0; k < Math.min(JOBS, jobs.length); k++) {
        const w = new Worker(fileURLToPath(import.meta.url), { workerData: { allPacksMap } });
        workers.push(w);
        w.on('message', (m) => {
          out[m.i] = m;
          if (++done === jobs.length) { workers.forEach((x) => x.terminate()); resolve(out); }
          else give(w);
        });
        give(w);
      }
    });
  }

  console.log(`Phase 1: Exporting ${modelJobs.length} new standalone 3D weapon models...`);
  const modelResults = await runWorkerJobs(modelJobs);
  const newModels = [];
  const rejectedModels = [];
  for (let i = 0; i < modelJobs.length; i++) {
    const r = modelResults[i];
    if (r?.ok && r.entry) {
      newModels.push(r.entry);
      existingById.set(r.entry.id, r.entry);
    } else {
      rejectedModels.push({ id: modelJobs[i].id, pack: modelJobs[i].pack, reason: r?.reason || 'failed' });
    }
  }
  console.log(`Phase 1 complete: ${newModels.length} models exported, ${rejectedModels.length} skipped/rejected`);

  // Phase 2: Texture-swap skins from texture_change_Weapon.json and remaining texOnly packs
  const baseCandidates = [...existingById.values()].filter((w) => !w.skinOf && fs.existsSync(path.join(ASSETS_ROOT, 'weapons', 'models', w.file)));
  const baseByNorm = new Map();
  for (const b of baseCandidates) {
    baseByNorm.set(norm(b.id), b);
    if (b.pack) baseByNorm.set(norm(b.pack.replace(/^Weapon_/i, '')), b);
  }
  const baseSorted = [...baseByNorm.entries()].sort((a, b) => b[0].length - a[0].length);

  const skinJobs = [];
  const seenSkinIds = new Set(existingById.keys());
  for (const [nKey, packBase] of texOnlyPacks) {
    const sid = slug(packBase);
    if (seenSkinIds.has(sid)) continue;
    // Find base via texture_change_Weapon first, then prefix match
    let baseEntry = null, lod0 = null;
    for (const [tcBaseKey, skinsMap] of Object.entries(tc)) {
      const hitSkin = Object.keys(skinsMap).find((k) => norm(k) === nKey);
      if (hitSkin) {
        const bNorm = norm(tcBaseKey.split('/')[0]);
        baseEntry = baseByNorm.get(bNorm);
        if (baseEntry) { lod0 = skinsMap[hitSkin]?.['LOD 0'] || null; break; }
      }
    }
    if (!baseEntry) {
      const hit = baseSorted.find(([k]) => k.length >= 3 && nKey.startsWith(k));
      if (hit) baseEntry = hit[1];
    }
    if (!baseEntry) continue;

    seenSkinIds.add(sid);
    const own = resOf.get(nKey) || [];
    const main = own[0];
    skinJobs.push({
      type: 'skin',
      sid,
      skinPack: packBase,
      baseId: baseEntry.id,
      baseFile: baseEntry.file,
      baseTemplate: {
        kind: baseEntry.kind,
        classType: main?.classType ?? baseEntry.classType,
        family: baseEntry.family,
        animSet: baseEntry.animSet,
        muzzle: baseEntry.muzzle,
        muzzlePos: baseEntry.muzzlePos,
        grip: baseEntry.grip,
        dummies: baseEntry.dummies,
      },
      lod0,
      itemId: main?.itemId ?? null,
      itemIds: [...new Set(own.map((x) => x.itemId))],
      sItems: own.map((it) => ({ itemId: it.itemId, key: it.key, inServer: false })),
    });
  }

  console.log(`Phase 2: Exporting ${skinJobs.length} texture-swap weapon skins (shared base URIs)...`);
  const skinResults = await runWorkerJobs(skinJobs);
  const newSkins = [];
  const rejectedSkins = [];
  for (let i = 0; i < skinJobs.length; i++) {
    const r = skinResults[i];
    if (r?.ok && r.entry) {
      newSkins.push(r.entry);
      existingById.set(r.entry.id, r.entry);
    } else {
      rejectedSkins.push({ id: skinJobs[i].sid, pack: skinJobs[i].skinPack, reason: r?.reason || 'failed' });
    }
  }
  console.log(`Phase 2 complete: ${newSkins.length} skins exported, ${rejectedSkins.length} skipped`);

  // Save merged weapons/models/index.json
  const merged = [...existingById.values()]
    .filter((e) => fs.existsSync(path.join(ASSETS_ROOT, 'weapons', 'models', e.file)))
    .sort((a, b) => a.id.localeCompare(b.id));
  fs.writeFileSync(modelsIndexPath, JSON.stringify({ generated: new Date().toISOString(), tool: 'port-weapons-3123.mjs', weapons: merged }, null, 1));

  // Merge missing itemIds into cross/weapons/weapons.json so client loadout/stats resolve them
  const cwPath = path.join(ASSETS_ROOT, 'cross', 'weapons', 'weapons.json');
  if (fs.existsSync(cwPath)) {
    const cw = JSON.parse(fs.readFileSync(cwPath, 'utf8'));
    const byWeaponId = new Set((cw.weapons || []).map((w) => w.id));
    let addedStats = 0;
    for (const it of items) {
      if (byWeaponId.has(it.itemId)) continue;
      const fam = FAMILY_FROM_CLASS[it.classType];
      if (!fam) continue;
      byWeaponId.add(it.itemId);
      const fireDelay = Number(it.raw.FireDelay) || 0.1;
      cw.weapons.push({
        id: it.itemId,
        name: it.key.replace(/_/g, ' '),
        slot: [3, 4, 5, 6, 10, 18, 26, 35].includes(it.classType) ? 1 : [2, 13, 14].includes(it.classType) ? 2 : [1, 15, 23].includes(it.classType) ? 3 : 4,
        slotName: [2, 13, 14].includes(it.classType) ? 'secondary' : [1, 15, 23].includes(it.classType) ? 'melee' : [7, 8, 27, 28].includes(it.classType) ? 'throwing' : 'primary',
        classType: it.classType,
        className: KIND_MAP[it.classType] || 'Assault',
        family: fam,
        loadedBullet: Number(it.raw.LoadBullet) || 30,
        totalBullet: Number(it.raw.MaxBullet) || 120,
        damage: Number(it.raw.Damage) || 30,
        fireDelay,
        rpm: fireDelay > 0 ? Math.round(60 / fireDelay) : 600,
        helmetPenetrate: Number(it.raw.HelmetPenetrate) || 50,
        range: Number(it.raw.Range) || 100,
        pb: { src: 'pef-br3123', base: it.res, res: it.skin || it.res },
      });
      addedStats++;
    }
    if (addedStats) {
      cw.weapons.sort((a, b) => a.id - b.id);
      fs.writeFileSync(cwPath, JSON.stringify(cw, null, 1));
    }
    console.log(`cross/weapons/weapons.json: added ${addedStats} 3.123 items (total ${cw.weapons.length})`);
  }

  fs.writeFileSync(path.join(STAGED_ROOT, 'logs', 'port-weapons-3123.json'), JSON.stringify({
    baseline: existingWeapons.length,
    newModels: newModels.length,
    newSkins: newSkins.length,
    total: merged.length,
    rejectedModels: rejectedModels.slice(0, 50),
    rejectedSkinsCount: rejectedSkins.length,
    otherPackSkips: allPackEntries.length,
  }, null, 2));
  console.log(`Weapons porting done: total=${merged.length} (+${newModels.length} models, +${newSkins.length} skins)`);
}
