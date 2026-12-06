import * as THREE from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { registerModelCompressedTextures } from "../render/compressedTex";
import { loadLodFirst } from "../assetLod";
import { jsonOnce, bustAssetJson } from "../jsonOnce";
import { isServerThrowable, pack2017Id, throwableBaseId } from "./throwables";
import { GLACIER_WEAPONS, glacierModelAlias, isGlacierWeaponId, isGlacierWeaponName } from "./glacierSeries";
import { NEON_WEAPONS, isNeonWeaponId, isNeonWeaponName, neonModelAlias } from "./neonSeries";
import { cleanItemDisplayName, classifyWeaponItemId, resolveArchetypeBaseId } from "./universalWeaponFallback";
import { getMobileTier, isMobileDevice } from "../gameplay/settings";
import { itemName } from "../lobby/state/itemNames";
import type { Family } from "./types";
import { BAREFIST_ID } from "../game/respawnSelect";
import { loadWeaponAnimSet, WeaponAnimator, type WeaponView } from "./weaponAnim";

/*
 * Original PB weapon models (public/assets/weapons/models/<file>.glb, pb-extract-tools export-model.mjs).
 * Each GLB is  AxisRotate (i3 -> three axes)  >  GunDummy (grip, origin)  >  meshes + dummies (FXDummy = muzzle,
 * EmptyCartridgeFXDummy = shell eject, LHandGunDummy = support hand). Character GLBs share the same i3 frame under
 * their own AxisRotate, so a weapon is attached by parenting the i3-space content (AxisRotate's children) to the
 * character's WeaponPointDummyRight node — no extra rotation needed.
 *
 * Model choice: weapon name ("AK-47 SOPMOD", "Desert Eagle GRS", or a numeric id resolved through weapons.json)
 * -> best token match against models/index.json ids; otherwise the family's default model (prefers textured).
 */

export interface WeaponModelEntry {
  id: string;
  kind: string; // rifle | smg | shotgun | pistol | knife | sniper | mg ...
  file: string;
  textured?: boolean;
  muzzle?: string;
  grip?: string;
  /** Primary Weapon.pef ITEMID owned by this model entry */
  itemId?: number;
  /** Weapon.pef ITEMIDs rendered by this model (skins share one model) */
  itemIds?: number[];
}

export interface WeaponModelInstance {
  /** i3-space content: parent it to a WeaponPointDummy* node (or any grip frame). */
  object: THREE.Group;
  /** FXDummy (muzzle) and EmptyCartridgeFXDummy (eject); null if the model lacks them. */
  muzzle: THREE.Object3D | null;
  eject: THREE.Object3D | null;
  entry: WeaponModelEntry;
  /** i3 -> three transform (the stripped AxisRotate; a mirror, det -1). Parent `object` under a group with this
   *  matrix to get three space: grip at 0, barrel +Z */
  axis: THREE.Matrix4;
  /** The weapon's own clips (magazine, slide, pump: weaponAnim.ts) bound to this instance; null = none exported. */
  animator(view: WeaponView): Promise<WeaponAnimator | null>;
}

const BASE = "/assets/weapons";
const loader = registerModelCompressedTextures(new GLTFLoader());
let indexP: Promise<WeaponModelEntry[]> | null = null;
let statsP: Promise<{ fam: Map<string, Family>; names: Map<string, string>; cls: Map<string, string> }> | null = null;
const glbCache = new Map<string, Promise<THREE.Group | null>>();

const FAMILY_KINDS: Record<Family, string[]> = {
  AR: ["rifle", "assault", "mg", "sniper", "smg"],
  SMG: ["smg", "rifle"],
  MG: ["mg", "rifle"],
  SR: ["sniper", "rifle"],
  SG: ["shotgun", "rifle"],
  HG: ["pistol", "handgun"],
  KNIFE: ["knife"],
  GRENADE: ["grenade"],
  OTHER: ["rifle"],
};

export const norm = (s: string): string => s.toLowerCase().replace(/[^a-z0-9]/g, "");

async function fetchJson<T>(url: string): Promise<T | null> {
  try {
    const r = await fetch(url);
    if (!r.ok || !(r.headers.get("content-type") ?? "").includes("json")) return null;
    return (await r.json()) as T;
  } catch {
    return null;
  }
}

export function loadWeaponModelIndex(): Promise<WeaponModelEntry[]> {
  indexP ??= fetchJson<{ weapons?: WeaponModelEntry[] }>(bustAssetJson(`${BASE}/models/index.json`)).then((j) =>
    Array.isArray(j?.weapons) ? j!.weapons.filter((w) => w && w.id && w.file) : []
  );
  return indexP;
}

/** weapons.json: name/id -> family (and className), so name-only callers (bots, net PlayerState.weapon) still get one. */
function loadWeaponStats(): Promise<{ fam: Map<string, Family>; names: Map<string, string>; cls: Map<string, string> }> {
  statsP ??= jsonOnce<{ weapons?: { id: number; name: string; family: Family; className?: string; pb?: { base?: string } }[] }>("/assets/cross/weapons/weapons.json").catch(() => null).then((j) => {
    const fam = new Map<string, Family>(), names = new Map<string, string>(), cls = new Map<string, string>();
    for (const w of j?.weapons ?? []) {
      fam.set(String(w.id), w.family);
      names.set(String(w.id), w.name);
      if (!fam.has(norm(w.name))) fam.set(norm(w.name), w.family);
      if (w.className) {
        // Kunai 301107: a Knife whose pef block copies Dual/Dual_Kunai (data.ts dualKnifeAlias)
        const c = w.className === "Knife" && /^Dual\/Dual_(\w*Knife|Kunai)/i.test(w.pb?.base ?? "") ? "DualKnife" : w.className;
        cls.set(String(w.id), c);
        if (!cls.has(norm(w.name))) cls.set(norm(w.name), c);
      }
    }
    for (const g of GLACIER_WEAPONS) {
      fam.set(String(g.id), g.family);
      names.set(String(g.id), g.hudName);
      fam.set(norm(g.hudName), g.family);
      fam.set(norm(g.name), g.family);
      cls.set(String(g.id), g.className);
      cls.set(norm(g.hudName), g.className);
      cls.set(norm(g.name), g.className);
    }
    for (const nw of NEON_WEAPONS) {
      fam.set(String(nw.id), nw.family);
      names.set(String(nw.id), nw.hudName);
      fam.set(norm(nw.hudName), nw.family);
      fam.set(norm(nw.name), nw.family);
      cls.set(String(nw.id), nw.className);
      cls.set(norm(nw.hudName), nw.className);
      cls.set(norm(nw.name), nw.className);
    }
    return { fam, names, cls };
  });
  return statsP;
}

/**
 * How a dual weapon fires (weapon.json className): DualHandGun / DualShotgun (WeaponDualHandGun, WeaponCrossFire HK45
 * [INFERRED same]) alternate the hands, DualSMG (WeaponDualSMG / DualUzi) fires both guns each shot ([INFERIDO] 2
 * rounds per shot, see WeaponSystem shoot()); null = one gun.
 */
export function dualFire(def: { className?: string }): "alt" | "both" | null {
  return def.className === "DualHandGun" || def.className === "DualShotgun" ? "alt" : def.className === "DualSMG" ? "both" : null;
}

/** dualFire for a weapon name / id (3rd-person models: bots, remote players). */
export async function weaponDualFire(key: string | number): Promise<"alt" | "both" | "melee" | null> {
  const cls = (await loadWeaponStats()).cls;
  const className = cls.get(String(key)) ?? cls.get(norm(String(key)));
  // DualKnife (Bone Knife, Kunai): a blade in each hand (WeaponDual::AttachNode), the upper Attack moves both arms
  // Knuckle: one per fist (pack states _Left / _Right, see viewmodel.wieldsTwo)
  return className === "DualKnife" || className === "Knuckle" ? "melee" : dualFire({ className });
}

/** Best-effort family for a weapon name/id ("K-2" -> AR, "Desert Eagle" -> HG). */
export async function weaponFamily(key: string | number, fallback: Family = "AR"): Promise<Family> {
  const fams = (await loadWeaponStats()).fam;
  const k = String(key);
  const f = fams.get(k) ?? fams.get(norm(k));
  if (f) return f;
  const n = norm(k);
  if (/knife|m7|kukri|axe|dagger|machete|fang|keris|amok/.test(n)) return "KNIFE";
  if (/eagle|glock|p99|mk23|colt|revolver|pistol|c5|r8/.test(n)) return "HG";
  if (/grenade|smoke|flash|k400|c4/.test(n)) return "GRENADE";
  return fallback;
}

/** Pure resolver: which models/index.json entry represents this weapon. */
export function pickWeaponModel(list: WeaponModelEntry[], name: string, family: Family): WeaponModelEntry | null {
  const n = norm(name);
  if (n) {
    const exact = list.find((e) => norm(e.id) === n);
    if (exact) return exact;
    // Tokens shared by the whole family (e.g. "aug", "a3") never single out a skin: a candidate only counts as a
    // real match if it scores above what those shared tokens alone would give, otherwise many skins tie and picking
    // the first is an arbitrary wrong skin (103193 "AUG A3 LionFlame" has no exported glb -> was landing on
    // aug_a3_blue). Ties at the best score are therefore ambiguous and fall through to the family default below.
    let best: WeaponModelEntry | null = null, bestScore = 0, tied: WeaponModelEntry[] = [];
    for (const e of list) {
      const toks = e.id.toLowerCase().split(/[_\-\s]+/).filter(Boolean);
      if (!toks.length || !n.startsWith(norm(toks[0]))) continue;
      // tokens under 3 chars ("a3", "g", "e"...) are too common to mean anything: they never contribute a point,
      // so a skin only outscores its siblings by actually naming part of it (e.g. "grs", "blue").
      const score = toks.reduce((s, t) => s + (t.length >= 3 && n.includes(norm(t)) ? t.length : 0), 0) + (e.textured ? 0.5 : 0);
      if (score > bestScore) (best = e), (bestScore = score), (tied = [e]);
      else if (score === bestScore && best) tied.push(e);
    }
    if (best && tied.length <= 1) return best;
    // Skins of the same gun tie (e.g. 23 l115a1_* for an unexported L115A1 skin): use that gun's BASE model (fewest
    // id tokens, e.g. "l115a1"), never the family default, which is a different weapon.
    if (tied.length > 1) {
      const tokCount = (e: WeaponModelEntry) => e.id.split(/[_\-\s]+/).filter(Boolean).length;
      const base = [...tied].sort((a, b) => tokCount(a) - tokCount(b) || Number(!!b.textured) - Number(!!a.textured))[0];
      if (base) return base;
    }
  }
  for (const kind of FAMILY_KINDS[family] ?? []) {
    const of = list.filter((e) => e.kind === kind);
    const e = of.find((x) => x.textured) ?? of[0];
    if (e) return e;
  }
  return null;
}

const DEDICATED_NEON_MODEL_IDS = new Set([
  "p90_neon",
  "aug_a3_neon",
  "cheytac_m200_neon",
  "karambit_neon",
]);

function loadGlb(entry: WeaponModelEntry, forceLod = false): Promise<THREE.Group | null> {
  const cacheKey = forceLod ? `${entry.file}|lod` : entry.file;
  let p = glbCache.get(cacheKey);
  if (p) { glbCache.delete(cacheKey); glbCache.set(cacheKey, p); } // LRU touch
  if (!p) {
    // ponytail: LRU without dispose (live instances keep their meshes; an evicted unreferenced model is left to GC),
    // bounds what the shop prefetch (lobby/screensCross/preview.ts) keeps resident while paging 700+ weapons
    if (glbCache.size >= 64) glbCache.delete(glbCache.keys().next().value!);
    const modelUrl = `${BASE}/models/${entry.file}`;
    p = (!forceLod ? loader.loadAsync(modelUrl).catch(() => loadLodFirst(loader, modelUrl, true)) : loadLodFirst(loader, modelUrl, true))
      .then((gltf) => {
        // strip AxisRotate: keep its children (i3 space, grip at origin)
        const axis = gltf.scene.children.length === 1 && !(gltf.scene.children[0] as THREE.Mesh).isMesh ? gltf.scene.children[0] : gltf.scene;
        const g = new THREE.Group();
        g.name = `weapon:${entry.id}`;
        axis.updateMatrix();
        g.userData.axis = axis === gltf.scene ? new THREE.Matrix4() : axis.matrix.clone();
        for (const c of [...axis.children]) g.add(c);
        g.traverse((o) => {
          const m = o as THREE.Mesh;
          if (m.isMesh) m.castShadow = false;
          // sharper oblique views of the small maps (the Cheytac scope is a 256 px psg-1_diff in every client's pack);
          // 3PV LOD models skip high anisotropy & shadow casting for high FPS.
          if (m.isMesh) for (const mat of Array.isArray(m.material) ? m.material : [m.material]) {
            const map = (mat as THREE.MeshStandardMaterial).map;
            if (map) { map.anisotropy = forceLod ? 1 : (isMobileDevice() ? (getMobileTier() === "high" ? 8 : 4) : 16); map.userData.pbAnisoFixed = true; } // exempt from the Gráficos aniso (compressedTex.ts)
          }
        });
        // Model_Vol = the loose round of the magazine-fed snipers (Cheytac, Hecate II, Taclite): every reload clip parks its
        // Vol_AniDummy beside the receiver (one static key), so it hung in the air next to the gun. The exe's visibility rule
        // for it is not decoded [INFERIDO]: hidden.
        g.traverse((o) => { if (/^(Model_Vol\d*|Vol_AniDummy|Vol_Magazine_Dummy|bullet)$/i.test(o.name)) o.visible = false; });
        return g;
      })
      .catch((err) => {
        console.warn(`[weapons] model ${entry.file} failed`, err);
        return null;
      });
    glbCache.set(cacheKey, p);
  }
  return p;
}

const MODEL_ITEM_ALIAS: Readonly<Record<number, number>> = {
  105123: 105536, // Tactilite T2 (Pro Loadout) -> taclite_t2_pbnc2022
  104055: 104054, // Kriss Vector SV legacy VIP ID
  301040: 315005, // BoneKnife GRS legacy ID
};

/**
 * Fresh instance of the weapon model for `key` (name or numeric id). `family` is a hint; when omitted it is looked
 * up in weapons.json. Resolves null for grenades (unless `opts.grenade`: 1PV hand / thrown projectile, K-400 ->
 * models/k_400.glb; `projectile`: the thing that flies / is planted, i.e. the C5 brick <id>_bomb.glb instead of the bomb-trigger
 * the hand holds after the throw, pb-extract-tools export-c5-bomb.mjs) / no model available (callers keep their placeholder).
 */
export async function createWeaponModel(key: string | number, family?: Family, opts: { grenade?: boolean; projectile?: boolean; lod?: boolean } = {}): Promise<WeaponModelInstance | null> {
  const [list, stats] = await Promise.all([loadWeaponModelIndex(), loadWeaponStats()]);
  let name = String(key);
  let id = /^\d+$/.test(name) ? +name : null;
  // exact weapons.json name -> itemId first, so a name never falls to the fuzzy picker ("M-7" matched a sword)
  if (id === null) for (const [sid, n] of stats.names) if (n === name) { id = +sid; break; }
  if (id !== null) {
    family ??= stats.fam.get(name) ?? classifyWeaponItemId(id)?.family;
    const known = stats.names.get(name);
    if (known) name = known;
    else {
      const it = itemName(id);
      name = it.source !== "none" ? cleanItemDisplayName(it.name) : "";
    }
  }
  const fam = family ?? (await weaponFamily(name));
  if (fam === "GRENADE" && !opts.grenade) return null;
  // bare fist: no model. Weapon_Barefist_Knuckle's Hull01 VA has 0 valid vertices of 536 (every position 0, header
  // radius 0), so the exe draws no fist; without this guard pickWeaponModel would land on the Brass Knuckle glb
  if (id === BAREFIST_ID) return null;
  // server throwables are numbered differently in the 2017 packs (throwables.ts ROWS: 407053 is WaterBomb there)
  const rawBaseId = id !== null ? (MODEL_ITEM_ALIAS[id] ?? glacierModelAlias(id)) : null;
  const modelBaseId = rawBaseId !== null ? (MODEL_ITEM_ALIAS[rawBaseId] ?? rawBaseId) : null;
  const packId = modelBaseId !== null && isServerThrowable(modelBaseId) ? pack2017Id(modelBaseId) || pack2017Id(throwableBaseId(modelBaseId)) || null : modelBaseId;
  const byItem = (targetId: number | null) =>
    targetId !== null ? list.find((e) => e.itemId === targetId) ?? list.find((e) => e.itemIds?.includes(targetId)) : undefined;
  let entry: WeaponModelEntry | null | undefined = byItem(packId);
  if (!entry && id !== null && isNeonWeaponId(id)) {
    entry = byItem(neonModelAlias(id));
  }
  if (!entry && id !== null && !name) {
    const archId = MODEL_ITEM_ALIAS[resolveArchetypeBaseId(id, name, "stat")] ?? resolveArchetypeBaseId(id, name, "stat");
    entry = byItem(glacierModelAlias(archId));
  }
  if (!entry) entry = pickWeaponModel(list, name, fam);
  if (!entry) return null;
  if (opts.projectile) entry = list.find((e) => e.id === `${entry!.id}_bomb`) ?? entry;
  const tpl = await loadGlb(entry, !!opts.lod);
  if (!tpl) return null;
  const object = tpl.clone(true);
  const axis = (tpl.userData.axis as THREE.Matrix4 | undefined)?.clone() ?? new THREE.Matrix4();
  if (isGlacierWeaponId(id) || isGlacierWeaponName(name)) {
    applyGlacierSkin(object, axis, fam);
  } else if (isNeonVisualWeapon(id, name)) {
    applyP90NeonSkin(object);
  }
  return {
    object,
    muzzle: object.getObjectByName(entry.muzzle ?? "FXDummy") ?? null,
    eject: object.getObjectByName("EmptyCartridgeFXDummy") ?? null,
    entry,
    axis,
    animator: (view) => loadWeaponAnimSet(entry.id).then((set) => (set ? new WeaponAnimator(object, set, view) : null)),
  };
}

export function isNeonVisualWeapon(id: number | null, name = ""): boolean {
  return isNeonWeaponId(id) || isNeonWeaponName(name) || id === 106271 || /\bm1887\b.*\bneon\b/i.test(name);
}

const NEON_CYAN = new THREE.Color(0x00f5ff);
const NEON_MAGENTA = new THREE.Color(0xff2bd6);
let neonCircuitTexCache: THREE.CanvasTexture | null = null;

function getNeonCircuitEmissiveTex(): THREE.CanvasTexture | null {
  if (typeof document === "undefined") return null;
  if (neonCircuitTexCache) return neonCircuitTexCache;
  const size = 256;
  const cv = document.createElement("canvas");
  cv.width = size;
  cv.height = size;
  const ctx = cv.getContext("2d");
  if (!ctx) return null;
  ctx.fillStyle = "#000000";
  ctx.fillRect(0, 0, size, size);

  ctx.lineCap = "round";
  ctx.lineJoin = "round";

  const drawTrace = (pts: [number, number][], color: string, width: number, glow: number) => {
    ctx.save();
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.shadowColor = color;
    ctx.shadowBlur = glow;
    ctx.beginPath();
    ctx.moveTo(pts[0][0], pts[0][1]);
    for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]);
    ctx.stroke();
    ctx.restore();
  };

  // Core horizontal & diagonal Cyber Cyan-Magenta circuit traces
  drawTrace([[0, 36], [84, 36], [116, 68], [216, 68], [256, 36]], "#00f5ff", 4.5, 10);
  drawTrace([[0, 128], [64, 128], [98, 94], [166, 94], [198, 128], [256, 128]], "#ff2bd6", 5, 12);
  drawTrace([[0, 206], [76, 206], [108, 174], [184, 174], [218, 206], [256, 206]], "#00f5ff", 4, 10);
  drawTrace([[42, 0], [42, 72], [74, 104], [74, 178]], "#ff2bd6", 3, 8);
  drawTrace([[154, 0], [154, 48], [188, 82], [188, 152], [224, 188], [224, 256]], "#00f5ff", 3, 8);

  // Subtle node accents along junctions
  for (const [nx, ny, col] of [
    [84, 36, "#7ffbff"],
    [166, 94, "#ff9ef0"],
    [108, 174, "#7ffbff"],
    [188, 82, "#7ffbff"],
    [74, 178, "#ff9ef0"],
  ] as const) {
    ctx.fillStyle = col;
    ctx.beginPath();
    ctx.arc(nx, ny, 4, 0, Math.PI * 2);
    ctx.fill();
  }

  const tex = new THREE.CanvasTexture(cv);
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(2, 2);
  tex.colorSpace = THREE.NoColorSpace;
  tex.needsUpdate = true;
  neonCircuitTexCache = tex;
  return tex;
}

function makeNeonRailBar(
  length: number,
  thickness: number,
  longAxis: "x" | "y" | "z",
  hex: number,
  opacity = 0.92,
): THREE.Mesh {
  const dims: [number, number, number] = [thickness, thickness, thickness];
  if (longAxis === "x") dims[0] = length;
  else if (longAxis === "y") dims[1] = length;
  else dims[2] = length;
  const geo = new THREE.BoxGeometry(dims[0], dims[1], dims[2]);
  const mat = new THREE.MeshBasicMaterial({
    color: hex,
    transparent: true,
    opacity,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
  });
  mat.userData.pb = true; // bypass PbMtl conversion so bars glow bright unlit neon everywhere
  const mesh = new THREE.Mesh(geo, mat);
  mesh.renderOrder = 4;
  return mesh;
}

function isDedicatedP90NeonModel(object: THREE.Group): boolean {
  if (/^weapon:(p90|aug_a3|cheytac_m200|karambit)_neon$/i.test(object.name)) return true;
  let found = false;
  object.traverse((o) => {
    const m = o as THREE.Mesh;
    if (found || !m.isMesh || !m.material) return;
    for (const mat of Array.isArray(m.material) ? m.material : [m.material]) {
      const u = mat.userData as Record<string, unknown> | undefined;
      if (typeof u?.pbEmissiveUrl === "string" && /(p90|aug_a3|cheytac_m200|karambit)_neon/i.test(u.pbEmissiveUrl)) {
        found = true;
        return;
      }
      if (/^(p90|p90ext|aug_a3|dotsight_aug_a3|cheytac_m200|psg1|karambit)_neon_/i.test(mat.name)) {
        found = true;
        return;
      }
    }
  });
  return found;
}

function applyP90NeonSkin(object: THREE.Group): void {
  const dedicated = isDedicatedP90NeonModel(object);
  const circuitTex = dedicated ? null : getNeonCircuitEmissiveTex();
  let meshIdx = 0;
  object.traverse((o) => {
    const m = o as THREE.Mesh;
    if (!m.isMesh || !m.material) return;
    const isTrim = meshIdx % 4 === 1;
    const glow = isTrim ? NEON_MAGENTA : NEON_CYAN;
    meshIdx++;
    const cloneMat = (mat: THREE.Material) => {
      const cloned = mat.clone() as THREE.MeshStandardMaterial;
      if (dedicated) {
        // Dedicated aligned texture + emissive map: keep full true-color albedo and boost selective neon bloom.
        if (cloned.color) cloned.color.setRGB(1, 1, 1);
        cloned.userData = {
          ...cloned.userData,
          pbEmissiveColor: [0.58, 0.58, 0.58],
          pbAlwaysEmissive: true,
        };
        if (typeof cloned.metalness === "number") cloned.metalness = Math.max(cloned.metalness, 0.42);
        if (typeof cloned.roughness === "number") cloned.roughness = Math.min(cloned.roughness, 0.34);
      } else {
        // Non-dedicated Neon skin (e.g. 106271 M1887 PBIC2024 Neon or fallback): strip any mismatched GLB emissive map,
        // attach our procedural Cyber Cyan-Magenta circuit emissive map, and lift dark albedo slightly.
        const nextUserData: Record<string, unknown> = { ...cloned.userData };
        delete nextUserData.pbEmissiveUrl;
        nextUserData.pbEmissiveColor = [0.68, 0.68, 0.68];
        nextUserData.pbAlwaysEmissive = true;
        cloned.userData = nextUserData;
        if (circuitTex) cloned.emissiveMap = circuitTex;
        if (cloned.color) {
          if (isTrim) cloned.color.setRGB(0.86, 0.54, 0.90);
          else cloned.color.setRGB(0.64, 0.80, 0.96);
        }
        if ("emissive" in cloned && cloned.emissive) {
          if (circuitTex) cloned.emissive.setRGB(1, 1, 1);
          else cloned.emissive.copy(glow);
          cloned.emissiveIntensity = circuitTex ? 1.35 : 0.65;
        }
        if (typeof cloned.metalness === "number") cloned.metalness = Math.max(cloned.metalness, 0.65);
        if (typeof cloned.roughness === "number") cloned.roughness = Math.min(cloned.roughness, 0.26);
      }
      cloned.needsUpdate = true;
      return cloned;
    };
    m.material = Array.isArray(m.material) ? m.material.map(cloneMat) : cloneMat(m.material);
  });

  if (!dedicated) {
    attachEnergyRails(object, 0x00f5ff, 0xff2bd6);
  }
}

function attachEnergyRails(object: THREE.Group, sideHex: number, coreHex: number): void {
  object.updateMatrixWorld(true);
  const box = new THREE.Box3().setFromObject(object);
  if (box.isEmpty()) return;
  const size = box.getSize(new THREE.Vector3());
  const center = box.getCenter(new THREE.Vector3());

  const axes: ["x" | "y" | "z", number][] = [["x", size.x], ["y", size.y], ["z", size.z]];
  axes.sort((a, b) => b[1] - a[1]);
  const longAxis = axes[0][0];
  const vertAxis = axes[1][0];
  const widthAxis = axes[2][0];
  const length = axes[0][1];
  const height = axes[1][1];
  const width = axes[2][1];

  const railLen = Math.max(0.14, length * 0.56);
  for (const side of [-1, 1] as const) {
    const bar = makeNeonRailBar(railLen, 0.0042, longAxis, sideHex, 0.92);
    bar.position.copy(center);
    bar.position[widthAxis] += side * (width * 0.47);
    bar.position[vertAxis] += height * 0.14;
    object.add(bar);
  }

  const coreBar = makeNeonRailBar(Math.max(0.08, length * 0.34), 0.0036, longAxis, coreHex, 0.88);
  coreBar.position.copy(center);
  coreBar.position[vertAxis] += height * 0.28;
  object.add(coreBar);
}

let glacierAtlasCache: THREE.CanvasTexture | null = null;

function drawCrystalSnowflake(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  r: number,
  fill: string,
  rot = 0,
): void {
  ctx.save();
  ctx.translate(cx, cy);
  ctx.rotate(rot);
  ctx.strokeStyle = fill;
  ctx.fillStyle = fill;
  ctx.lineWidth = Math.max(1.6, r * 0.088);
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  for (let i = 0; i < 6; i++) {
    ctx.save();
    ctx.rotate((Math.PI / 3) * i);
    // Main crystal spear
    ctx.beginPath();
    ctx.moveTo(0, -r * 0.14);
    ctx.lineTo(0, -r);
    // Outer & inner dendrite V-branches
    ctx.moveTo(0, -r * 0.42);
    ctx.lineTo(-r * 0.24, -r * 0.62);
    ctx.moveTo(0, -r * 0.42);
    ctx.lineTo(r * 0.24, -r * 0.62);
    ctx.moveTo(0, -r * 0.68);
    ctx.lineTo(-r * 0.18, -r * 0.85);
    ctx.moveTo(0, -r * 0.68);
    ctx.lineTo(r * 0.18, -r * 0.85);
    ctx.stroke();
    // Side twig needle barbs + diamond spear tip
    ctx.beginPath();
    ctx.moveTo(0, -r * 1.04);
    ctx.lineTo(-r * 0.055, -r * 0.90);
    ctx.lineTo(0, -r * 0.82);
    ctx.lineTo(r * 0.055, -r * 0.90);
    ctx.closePath();
    ctx.fill();
    ctx.restore();
  }
  // Center hexagonal crystal plate
  ctx.beginPath();
  for (let i = 0; i < 6; i++) {
    const a = (Math.PI / 3) * i - Math.PI / 6;
    const px = Math.cos(a) * r * 0.21;
    const py = Math.sin(a) * r * 0.21;
    if (i === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  }
  ctx.closePath();
  ctx.fill();
  ctx.restore();
}

/**
 * 1024x1024 4-channel Glacier Crystal Atlas:
 *  - R: crisp multi-scale ornate 6-pointed snowflakes & frost sparkles
 *  - G: branching glowing icy lightning cracks & veins (tiled across X)
 *  - B: faceted angular crystal shards & frost texture
 *  - A: single high-res Hero Snowflake centered at (512, 512) for buttstock/receiver stamping
 */
function getGlacierAtlas(): THREE.CanvasTexture | null {
  if (typeof document === "undefined") return null;
  if (glacierAtlasCache) return glacierAtlasCache;
  const S = 1024;
  const mk = () => {
    const c = document.createElement("canvas");
    c.width = S;
    c.height = S;
    const ctx = c.getContext("2d");
    return ctx ? { c, ctx } : null;
  };
  const chR = mk(), chG = mk(), chB = mk(), chA = mk(), out = mk();
  if (!chR || !chG || !chB || !chA || !out) return null;

  // R: Snowflake scatter (non-grid organic sizes) + fine frost glints
  chR.ctx.fillStyle = "#000000";
  chR.ctx.fillRect(0, 0, S, S);
  const flakes: [number, number, number, number, number][] = [
    [98, 118, 46, 0.25, 0.95], [278, 86, 30, 0.8, 0.88], [472, 134, 52, 0.12, 0.98], [704, 96, 36, 0.5, 0.9], [908, 148, 42, 0.4, 0.92],
    [164, 310, 32, 0.6, 0.86], [374, 286, 56, 0.35, 1.0], [608, 320, 38, 0.9, 0.9], [836, 294, 48, 0.15, 0.95],
    [82, 512, 42, 0.45, 0.92], [290, 496, 30, 0.1, 0.85], [520, 524, 54, 0.55, 0.98], [748, 488, 34, 0.2, 0.88], [946, 532, 40, 0.7, 0.92],
    [176, 704, 50, 0.18, 0.96], [410, 728, 32, 0.65, 0.88], [648, 696, 48, 0.38, 0.95], [872, 738, 30, 0.85, 0.86],
    [118, 910, 36, 0.5, 0.9], [336, 922, 48, 0.05, 0.95], [568, 896, 34, 0.72, 0.88], [798, 916, 44, 0.3, 0.94],
  ];
  for (const [fx, fy, fr, rot, a] of flakes) {
    chR.ctx.save();
    chR.ctx.shadowColor = "#ffffff";
    chR.ctx.shadowBlur = fr * 0.22;
    drawCrystalSnowflake(chR.ctx, fx, fy, fr, `rgba(255,255,255,${a})`, rot);
    chR.ctx.restore();
  }
  for (let i = 0; i < 240; i++) {
    const x = (i * 229 + 37) % S;
    const y = (i * 389 + 71) % S;
    chR.ctx.fillStyle = `rgba(255,255,255,${0.25 + (i % 4) * 0.14})`;
    chR.ctx.fillRect(x, y, 2, 2);
  }

  // G: Jagged electric ice lightning cracks (seamless across left/right edges)
  chG.ctx.fillStyle = "#000000";
  chG.ctx.fillRect(0, 0, S, S);
  const bolts: [number, number][][] = [
    [[0, 210], [118, 192], [234, 246], [362, 208], [492, 258], [620, 194], [744, 238], [880, 184], [1024, 210]],
    [[0, 560], [134, 594], [268, 526], [398, 578], [540, 514], [674, 568], [802, 524], [918, 588], [1024, 560]],
    [[0, 824], [156, 790], [312, 842], [460, 796], [596, 858], [748, 804], [890, 846], [1024, 824]],
    [[148, 0], [190, 128], [138, 260], [218, 398], [174, 540], [236, 704], [180, 870], [148, 1024]],
    [[644, 0], [592, 160], [662, 310], [608, 464], [680, 620], [612, 790], [664, 916], [644, 1024]],
  ];
  const branches: [number, number, number, number][] = [
    [234, 246, 304, 336], [492, 258, 560, 140], [620, 194, 708, 118],
    [268, 526, 344, 430], [540, 514, 626, 616], [802, 524, 882, 434],
    [312, 842, 404, 938], [596, 858, 692, 748], [218, 398, 326, 368], [662, 310, 774, 356],
  ];
  for (const [lw, blur, alpha] of [[7.5, 14, 0.35], [2.8, 4, 0.85], [1.3, 0, 1.0]] as const) {
    chG.ctx.save();
    chG.ctx.strokeStyle = `rgba(255,255,255,${alpha})`;
    chG.ctx.lineWidth = lw;
    chG.ctx.lineCap = "round";
    chG.ctx.lineJoin = "round";
    chG.ctx.shadowColor = "#ffffff";
    chG.ctx.shadowBlur = blur;
    for (const poly of bolts) {
      chG.ctx.beginPath();
      poly.forEach(([x, y], idx) => (idx === 0 ? chG.ctx.moveTo(x, y) : chG.ctx.lineTo(x, y)));
      chG.ctx.stroke();
    }
    for (const [x1, y1, x2, y2] of branches) {
      chG.ctx.beginPath();
      chG.ctx.moveTo(x1, y1);
      chG.ctx.lineTo((x1 + x2) * 0.52 + 12, (y1 + y2) * 0.48 - 10);
      chG.ctx.lineTo(x2, y2);
      chG.ctx.stroke();
    }
    chG.ctx.restore();
  }

  // B: Faceted cut-glacier crystal planes + frost grain
  chB.ctx.fillStyle = "#5a5a5a";
  chB.ctx.fillRect(0, 0, S, S);
  const shardCols = [0, 160, 340, 510, 690, 860, 1024];
  const shardRows = [0, 170, 350, 520, 700, 870, 1024];
  for (let r = 0; r < shardRows.length - 1; r++) {
    for (let c = 0; c < shardCols.length - 1; c++) {
      const x0 = shardCols[c], x1 = shardCols[c + 1];
      const y0 = shardRows[r], y1 = shardRows[r + 1];
      const mx = (x0 + x1) * 0.5 + (((r * 7 + c * 13) % 5) - 2) * 18;
      const my = (y0 + y1) * 0.5 + (((r * 11 + c * 3) % 5) - 2) * 18;
      const tris: [number, number, number, number, number, number, number][] = [
        [x0, y0, x1, y0, mx, my, 92 + ((r * 37 + c * 59) % 130)],
        [x1, y0, x1, y1, mx, my, 64 + ((r * 53 + c * 29) % 150)],
        [x1, y1, x0, y1, mx, my, 82 + ((r * 19 + c * 73) % 140)],
        [x0, y1, x0, y0, mx, my, 108 + ((r * 43 + c * 61) % 120)],
      ];
      for (const [ax, ay, bx, by, cx, cy, v] of tris) {
        chB.ctx.beginPath();
        chB.ctx.moveTo(ax, ay);
        chB.ctx.lineTo(bx, by);
        chB.ctx.lineTo(cx, cy);
        chB.ctx.closePath();
        chB.ctx.fillStyle = `rgb(${v},${v},${v})`;
        chB.ctx.fill();
        chB.ctx.strokeStyle = "rgba(255,255,255,0.22)";
        chB.ctx.lineWidth = 1.5;
        chB.ctx.stroke();
      }
    }
  }
  for (let i = 0; i < 1600; i++) {
    const x = (i * 197 + 19) % S;
    const y = (i * 313 + 53) % S;
    const b = i % 2 === 0 ? 225 : 40;
    chB.ctx.fillStyle = `rgba(${b},${b},${b},0.16)`;
    chB.ctx.fillRect(x, y, 2 + (i % 2), 2 + (i % 2));
  }

  // A: Crisp centered giant Hero Snowflake for clean buttstock/receiver stamping
  chA.ctx.fillStyle = "#000000";
  chA.ctx.fillRect(0, 0, S, S);
  chA.ctx.save();
  chA.ctx.shadowColor = "#ffffff";
  chA.ctx.shadowBlur = 18;
  drawCrystalSnowflake(chA.ctx, S / 2, S / 2, 345, "rgba(255,255,255,0.98)", 0.14);
  chA.ctx.restore();

  // Pack channels into final RGBA CanvasTexture
  const rData = chR.ctx.getImageData(0, 0, S, S).data;
  const gData = chG.ctx.getImageData(0, 0, S, S).data;
  const bData = chB.ctx.getImageData(0, 0, S, S).data;
  const aData = chA.ctx.getImageData(0, 0, S, S).data;
  const packed = out.ctx.createImageData(S, S);
  const dst = packed.data;
  for (let i = 0; i < dst.length; i += 4) {
    dst[i] = rData[i];
    dst[i + 1] = gData[i];
    dst[i + 2] = bData[i];
    dst[i + 3] = aData[i];
  }
  out.ctx.putImageData(packed, 0, 0);

  const atlas = new THREE.CanvasTexture(out.c);
  atlas.wrapS = atlas.wrapT = THREE.RepeatWrapping;
  atlas.colorSpace = THREE.NoColorSpace;
  atlas.userData.pbAnisoFixed = true;
  atlas.anisotropy = 8;
  atlas.needsUpdate = true;

  glacierAtlasCache = atlas;
  return glacierAtlasCache;
}

const GLACIER_ICE = new THREE.Color(0x52c8ff);

function applyGlacierSkin(object: THREE.Group, axis: THREE.Matrix4, family: Family): void {
  const atlas = getGlacierAtlas();
  object.updateMatrixWorld(true);
  const gunBox = new THREE.Box3();
  const tmpBox = new THREE.Box3();
  const meshToThree = new Map<THREE.Mesh, THREE.Matrix4>();
  object.traverse((o) => {
    const m = o as THREE.Mesh;
    if (!m.isMesh || !m.geometry || !m.visible) return;
    if (/laser|beam|ray|fx|dummy|muzzle|flash|lens|glass|reticle|sight|dot|vol_?0|bullet/i.test(m.name)) return;
    const mat3d = axis.clone().multiply(m.matrixWorld);
    meshToThree.set(m, mat3d);
    if (!m.geometry.boundingBox) m.geometry.computeBoundingBox();
    if (m.geometry.boundingBox) {
      tmpBox.copy(m.geometry.boundingBox).applyMatrix4(mat3d);
      gunBox.union(tmpBox);
    }
  });
  const gunMin = gunBox.isEmpty() ? new THREE.Vector3(-0.05, -0.1, -0.4) : gunBox.min.clone();
  const gunSize = gunBox.isEmpty() ? new THREE.Vector3(0.1, 0.2, 0.8) : gunBox.getSize(new THREE.Vector3());

  object.traverse((o) => {
    const m = o as THREE.Mesh;
    const fromLocal = meshToThree.get(m);
    if (!fromLocal || !m.material) return;
    const cloneMat = (mat: THREE.Material) => {
      const std = mat as THREE.MeshStandardMaterial;
      if (std.transparent || std.opacity < 0.99 || std.alphaTest > 0 || std.alphaMap || std.blending !== THREE.NormalBlending) {
        return mat;
      }
      const cloned = mat.clone() as THREE.MeshStandardMaterial;
      if (atlas && "emissiveMap" in cloned) cloned.emissiveMap = atlas;
      if (cloned.color) cloned.color.setRGB(1, 1, 1);
      cloned.userData = {
        ...cloned.userData,
        pbGlacier: true,
        pbGlacierFromLocal: fromLocal,
        pbGlacierMin: gunMin,
        pbGlacierSize: gunSize,
        pbGlacierKnife: family === "KNIFE" ? 1 : 0,
        pbEmissiveColor: [0.16, 0.65, 1.0],
      };
      if ("emissive" in cloned && cloned.emissive) {
        cloned.emissive.copy(GLACIER_ICE);
        cloned.emissiveIntensity = 0.38;
      }
      if (typeof cloned.metalness === "number") cloned.metalness = Math.max(cloned.metalness, 0.72);
      if (typeof cloned.roughness === "number") cloned.roughness = Math.min(cloned.roughness, 0.22);
      cloned.needsUpdate = true;
      return cloned;
    };
    m.material = Array.isArray(m.material) ? m.material.map(cloneMat) : cloneMat(m.material);
  });
}
