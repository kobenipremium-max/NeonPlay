import * as THREE from "three";
import { pbWorldArrayMaterial, pbWorldMultiMaterial, WORLD_MULTI_SLOTS } from "./pbLighting";
import { texturesOfMaterial } from "../levelCache";
import { trackAniso } from "./compressedTex";
import { isMobileDevice } from "../gameplay/settings";

/**
 * Draw call merge of the map visual. export-visual.mjs writes one material per (diffuse, lightmap) pair
 * and one mesh per material: giran2 has 467 meshes for 426 diffuse textures and 4 lightmaps, so merging by pair does nothing.
 * Here every DDS diffuse of the same size / mip count / format becomes one layer of a CompressedArrayTexture (same for the
 * lightmaps); the layer of a triangle is a vertex attribute (pbLayer). No atlas: UVs are untouched, wrap, mips and filtering stay per
 * layer, so the image is the one of the separate textures. Meshes with the same texture buckets and the same render state are
 * fused per spatial cell. On WebGL2 devices without S3TC, compatible image textures can use bounded RGBA texture arrays at
 * their original dimensions. ?mapmerge=0 turns batching off.
 */

/** cell side (m, XZ) of a merged mesh: smaller = better culling, more draw calls */
export const MAP_MERGE_CELL = isMobileDevice() ? 28 : 96;

export function mapMergeEnabled(): boolean {
  return typeof location !== "undefined" && new URLSearchParams(location.search).get("mapmerge") !== "0";
}

export interface MergeStats {
  meshesIn: number;
  meshesOut: number;
  /** meshes retained with their original material */
  kept: number;
  trisIn: number;
  trisOut: number;
  diffuseArrays: number;
  luxArrays: number;
  /** every texture array: layers (distinct source images), mip levels, CPU bytes */
  arrays: { key: string; depth: number; mips: number; bytes: number }[];
  /** source textures whose CPU mips were freed after the merge */
  releasedTextures?: number;
}

type CTex = THREE.CompressedTexture;
type WorldArray = THREE.CompressedArrayTexture | THREE.DataArrayTexture;
const RGBA_ARRAY_BUDGET = 32 * 1024 * 1024;
const RGBA_LAYER_LIMIT = 256; // WebGL2 guarantees at least this many layers.

const isCompressed = (t: unknown): t is CTex =>
  !!t &&
  (t as CTex).isCompressedTexture === true &&
  ((t as CTex).mipmaps?.length ?? 0) > 0 &&
  typeof (t as CTex).userData?.ddsUrl === "string" &&
  /\.(dds|ktx2)$/i.test((t as CTex).userData.ddsUrl as string);
const samplerKey = (t: THREE.Texture): string =>
  [t.wrapS, t.wrapT, t.minFilter, t.magFilter, t.anisotropy, t.generateMipmaps].join("/");

function imageLayer(t: THREE.Texture | null | undefined): t is THREE.Texture {
  if (!t || t.flipY || t.premultiplyAlpha || t.format !== THREE.RGBAFormat || t.type !== THREE.UnsignedByteType) return false;
  const image: unknown = t.image;
  return (typeof ImageBitmap !== "undefined" && image instanceof ImageBitmap && image.width > 0 && image.height > 0) ||
    (typeof HTMLImageElement !== "undefined" && image instanceof HTMLImageElement && image.naturalWidth > 0 && image.naturalHeight > 0);
}

const imageWidth = (t: THREE.Texture): number => t.image.naturalWidth ?? t.image.width;
const imageHeight = (t: THREE.Texture): number => t.image.naturalHeight ?? t.image.height;

function bucketKey(t: THREE.Texture): string {
  const size = isCompressed(t)
    ? `dds/${t.mipmaps![0].width}x${t.mipmaps![0].height}/${t.mipmaps!.length}/${t.format}/${t.type}/${t.mipmaps![0].data?.byteLength ?? 0}`
    : `rgba/${imageWidth(t)}x${imageHeight(t)}`;
  return `${size}/${samplerKey(t)}`;
}

function setArraySampler<T extends WorldArray>(arr: T, first: THREE.Texture): T {
  arr.colorSpace = THREE.NoColorSpace;
  arr.generateMipmaps = first.generateMipmaps;
  arr.minFilter = first.minFilter;
  arr.magFilter = first.magFilter;
  arr.wrapS = first.wrapS;
  arr.wrapT = first.wrapT;
  arr.anisotropy = first.anisotropy;
  arr.needsUpdate = true;
  trackAniso(arr);
  return arr;
}

function buildArray(texs: CTex[]): THREE.CompressedArrayTexture {
  const first = texs[0];
  const mips = first.mipmaps!.map((m, level) => {
    const bytes = m.data.byteLength;
    const data = new Uint8Array(bytes * texs.length);
    texs.forEach((t, i) => data.set(t.mipmaps![level].data, i * bytes));
    return { data, width: m.width, height: m.height };
  });
  const arr = new THREE.CompressedArrayTexture(mips, mips[0].width, mips[0].height, texs.length, first.format as THREE.CompressedPixelFormat, first.type);
  return setArraySampler(arr, first);
}

function buildImageArray(textures: THREE.Texture[], ctx: CanvasRenderingContext2D): THREE.DataArrayTexture {
  const first = textures[0];
  const width = imageWidth(first), height = imageHeight(first);
  ctx.canvas.width = width;
  ctx.canvas.height = height;
  const stride = width * height * 4;
  const data = new Uint8Array(stride * textures.length);
  textures.forEach((texture, layer) => {
    ctx.clearRect(0, 0, width, height);
    ctx.drawImage(texture.image, 0, 0, width, height);
    data.set(ctx.getImageData(0, 0, width, height).data, stride * layer);
  });
  return setArraySampler(new THREE.DataArrayTexture(data, width, height, textures.length), first);
}

interface Cand {
  mesh: THREE.Mesh;
  mat: THREE.ShaderMaterial;
  d: THREE.Texture;
  l: THREE.Texture;
  dKey: string;
  lKey: string;
  state: string;
  cx: number;
  cz: number;
}

/**
 * Replaces the lightmapped world meshes (pbWorldMaterial) under `root` by merged ones (see the file header). Positions are baked
 * relative to `root`; call before the first render, once per loaded map. Triangles, UVs and per-triangle textures are preserved.
 */
export function mergeWorldMeshes(root: THREE.Object3D, cell = MAP_MERGE_CELL, batchImages = true): MergeStats {
  root.updateWorldMatrix(true, true);
  const toRoot = new THREE.Matrix4().copy(root.matrixWorld).invert();
  const stats: MergeStats = { meshesIn: 0, meshesOut: 0, kept: 0, trisIn: 0, trisOut: 0, diffuseArrays: 0, luxArrays: 0, arrays: [] };
  let cands: Cand[] = [];
  const m4 = new THREE.Matrix4(), v = new THREE.Vector3(), box = new THREE.Box3();
  const rgbaDiffuse = new Set<string>(), rgbaLux = new Set<string>();
  let rgbaBytes = 0;
  const imageBytes = (t: THREE.Texture): number => imageWidth(t) * imageHeight(t) * (t.generateMipmaps ? 16 / 3 : 4);

  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    stats.meshesIn++;
    const g = mesh.geometry, mat = mesh.material as THREE.ShaderMaterial;
    const d = mat.uniforms?.map?.value, l = mat.uniforms?.luxMap?.value;
    m4.multiplyMatrices(toRoot, mesh.matrixWorld);
    if (
      Array.isArray(mat) || !mat.isShaderMaterial || !mat.userData.pb || mat.transparent || mesh.renderOrder !== 0 ||
      !g.getAttribute("position") || !g.getAttribute("uv") || !g.getAttribute("uv1") || m4.determinant() <= 0
    ) {
      return;
    }
    let dKey: string, lKey: string;
    if (!(isCompressed(d) && isCompressed(l))) {
      if (!batchImages || typeof document === "undefined" || mat.uniforms.alphaTest.value >= 0 || !imageLayer(d) || !imageLayer(l)) {
        return;
      }
      dKey = bucketKey(d);
      lKey = bucketKey(l);
      const diffuseLayer = `${d.source.uuid}|${dKey}`, luxLayer = `${l.source.uuid}|${lKey}`;
      const extra = (rgbaDiffuse.has(diffuseLayer) ? 0 : imageBytes(d)) + (rgbaLux.has(luxLayer) ? 0 : imageBytes(l));
      if (rgbaBytes + extra > RGBA_ARRAY_BUDGET || rgbaDiffuse.size >= RGBA_LAYER_LIMIT || rgbaLux.size >= RGBA_LAYER_LIMIT) {
        return;
      }
      rgbaBytes += extra;
      rgbaDiffuse.add(diffuseLayer);
      rgbaLux.add(luxLayer);
    } else {
      dKey = bucketKey(d);
      lKey = bucketKey(l);
    }
    g.computeBoundingBox();
    box.copy(g.boundingBox!).applyMatrix4(m4).getCenter(v);
    const state = [mat.uniforms.alphaTest.value, mat.side, mat.depthWrite, mat.depthTest, mat.blending, mat.opacity].join("/");
    cands.push({ mesh, mat, d, l, dKey, lKey, state, cx: Math.floor(v.x / cell), cz: Math.floor(v.z / cell) });
  });
  const groupKey = (c: Cand): string => `${c.dKey}|${c.lKey}|${c.state}`;
  const cellKey = (c: Cand): string => `${c.cx},${c.cz}`;
  const imageGroups = new Map<string, number>();
  for (const c of cands) {
    if (isCompressed(c.d)) continue;
    const key = `${groupKey(c)}@${cellKey(c)}`;
    imageGroups.set(key, (imageGroups.get(key) ?? 0) + 1);
  }
  cands = cands.filter((c) => isCompressed(c.d) || (imageGroups.get(`${groupKey(c)}@${cellKey(c)}`) ?? 0) > 1);
  stats.kept = stats.meshesIn - cands.length;
  for (const c of cands) {
    const g = c.mesh.geometry;
    stats.trisIn += (g.index ? g.index.count : g.getAttribute("position").count) / 3;
  }
  stats.meshesOut = stats.kept;

  const p = new THREE.Vector3();
  const released = new Set<THREE.Texture>();
  if (cands.length) {
    // one array per diffuse bucket and per lightmap bucket (every distinct texture = one layer)
    // Layers are deduped by source image (userData.ddsUrl + sampling params), not by Texture object: the glTF has one texture
    // object per material for the same file (giran2: 4 distinct lightmaps, 467 objects).
    type Arr = { tex: WorldArray; layer: Map<THREE.Texture, number> };
    const created: WorldArray[] = [];
    let ctx: CanvasRenderingContext2D | null = null;
    const arrays = (pick: (c: Cand) => [string, THREE.Texture]): Map<string, Arr> => {
      const lists = new Map<string, { list: THREE.Texture[]; byImg: Map<string | THREE.Source, number> }>();
      const layerOf = new Map<THREE.Texture, number>();
      const owner = new Map<THREE.Texture, string>();
      for (const c of cands) {
        const [k, t] = pick(c);
        let a = lists.get(k);
        if (!a) lists.set(k, (a = { list: [], byImg: new Map() }));
        if (layerOf.has(t) && owner.get(t) === k) continue;
        const url = t.userData?.ddsUrl as string | undefined;
        const ik = url ?? t.source;
        let i = a.byImg.get(ik);
        if (i === undefined) {
          i = a.list.push(t) - 1;
          a.byImg.set(ik, i);
        }
        layerOf.set(t, i);
        owner.set(t, k);
      }
      const out = new Map<string, Arr>();
      for (const [k, { list }] of lists) {
        let arr: WorldArray;
        if (isCompressed(list[0])) {
          arr = buildArray(list as CTex[]);
        } else {
          ctx ??= document.createElement("canvas").getContext("2d", { willReadFrequently: true });
          if (!ctx) throw new Error("Map texture arrays need a 2D canvas");
          arr = buildImageArray(list, ctx);
        }
        created.push(arr);
        const { mips, bytes } = arr instanceof THREE.DataArrayTexture
          ? { mips: 1, bytes: arr.image.data.byteLength }
          : { mips: arr.mipmaps!.length, bytes: arr.mipmaps!.reduce((n, m) => n + m.data!.byteLength, 0) };
        stats.arrays.push({ key: k, depth: list.length, mips, bytes });
        out.set(k, { tex: arr, layer: new Map() });
      }
      for (const [t, i] of layerOf) out.get(owner.get(t)!)!.layer.set(t, i);
      return out;
    };
    let dArr: Map<string, Arr>, lArr: Map<string, Arr>;
    try {
      dArr = arrays((c) => [c.dKey, c.d]);
      lArr = arrays((c) => [c.lKey, c.l]);
    } catch (error) {
      for (const arr of created) arr.dispose();
      if (!cands.some((c) => !isCompressed(c.d))) throw error;
      console.warn("[mapmerge] Image batching unavailable", error);
      return mergeWorldMeshes(root, cell, false);
    }
    stats.diffuseArrays = dArr.size;
    stats.luxArrays = lArr.size;

    // groups: render state + buckets (one material), then spatial cell (one mesh)
    const groups = new Map<string, { mat: THREE.ShaderMaterial; cells: Map<string, Cand[]> }>();
    for (const c of cands) {
      const k = groupKey(c);
      let gr = groups.get(k);
      if (!gr) {
        gr = { mat: pbWorldArrayMaterial(c.mat, dArr.get(c.dKey)!.tex, lArr.get(c.lKey)!.tex), cells: new Map() };
        groups.set(k, gr);
      }
      const ck = cellKey(c);
      let list = gr.cells.get(ck);
      if (!list) gr.cells.set(ck, (list = []));
      list.push(c);
    }

    for (const [k, gr] of groups) {
      for (const [ck, list] of gr.cells) {
        let verts = 0, idx = 0;
        for (const c of list) {
          const g = c.mesh.geometry;
          verts += g.getAttribute("position").count;
          idx += g.index ? g.index.count : g.getAttribute("position").count;
        }
        const pos = new Float32Array(verts * 3), uv = new Float32Array(verts * 2), uv1 = new Float32Array(verts * 2), lay = new Float32Array(verts * 2);
        const ind = verts > 65535 ? new Uint32Array(idx) : new Uint16Array(idx);
        let vo = 0, io = 0;
        for (const c of list) {
          const g = c.mesh.geometry;
          const P = g.getAttribute("position"), A = g.getAttribute("uv"), B = g.getAttribute("uv1");
          m4.multiplyMatrices(toRoot, c.mesh.matrixWorld);
          const dl = dArr.get(c.dKey)!.layer.get(c.d)!, ll = lArr.get(c.lKey)!.layer.get(c.l)!;
          for (let i = 0; i < P.count; i++) {
            p.fromBufferAttribute(P, i).applyMatrix4(m4).toArray(pos, (vo + i) * 3);
            uv[(vo + i) * 2] = A.getX(i); uv[(vo + i) * 2 + 1] = A.getY(i);
            uv1[(vo + i) * 2] = B.getX(i); uv1[(vo + i) * 2 + 1] = B.getY(i);
            lay[(vo + i) * 2] = dl; lay[(vo + i) * 2 + 1] = ll;
          }
          if (g.index) for (let i = 0; i < g.index.count; i++) ind[io + i] = g.index.getX(i) + vo;
          else for (let i = 0; i < P.count; i++) ind[io + i] = vo + i;
          io += g.index ? g.index.count : P.count;
          vo += P.count;
        }
        const geom = new THREE.BufferGeometry();
        geom.setAttribute("position", new THREE.BufferAttribute(pos, 3));
        geom.setAttribute("uv", new THREE.BufferAttribute(uv, 2));
        geom.setAttribute("uv1", new THREE.BufferAttribute(uv1, 2));
        geom.setAttribute("pbLayer", new THREE.BufferAttribute(lay, 2));
        geom.setIndex(new THREE.BufferAttribute(ind, 1));
        const merged = new THREE.Mesh(geom, gr.mat);
        merged.name = `merged:${k}@${ck}`;
        merged.userData.merged = list.length;
        merged.matrixAutoUpdate = false; // static world: positions are baked, identity matrix
        merged.updateMatrix();
        root.add(merged);
        stats.meshesOut++;
        stats.trisOut += idx / 3;
      }
    }

    for (const c of cands) {
      c.mesh.removeFromParent();
      c.mesh.geometry.dispose();
    }
  }

  // Pass 2: multi-texture static mesh batching (8 diffuse slots per draw call sharing luxMap + render state + spatial cell).
  // Handles Mobile KTX2+PNG lightmaps and alphaTest meshes skipped by Pass 1 texture arrays.
  interface MultiCand {
    mesh: THREE.Mesh;
    mat: THREE.ShaderMaterial;
    d: THREE.Texture;
    l: THREE.Texture;
  }
  const texId = (t: THREE.Texture): string =>
    `${(t.userData?.ddsUrl as string | undefined) ?? t.source?.uuid ?? t.uuid}|${samplerKey(t)}`;
  const multiGroups = new Map<string, MultiCand[]>();
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh || mesh.userData.merged) return;
    const g = mesh.geometry, mat = mesh.material as THREE.ShaderMaterial;
    const d = mat.uniforms?.map?.value as THREE.Texture | undefined;
    const l = mat.uniforms?.luxMap?.value as THREE.Texture | undefined;
    m4.multiplyMatrices(toRoot, mesh.matrixWorld);
    if (
      Array.isArray(mat) || !mat.isShaderMaterial || !mat.userData.pb || mat.transparent || mesh.renderOrder !== 0 ||
      !d?.isTexture || !l?.isTexture || !g.getAttribute("position") || !g.getAttribute("uv") || !g.getAttribute("uv1") || m4.determinant() <= 0
    ) {
      return;
    }
    g.computeBoundingBox();
    box.copy(g.boundingBox!).applyMatrix4(m4).getCenter(v);
    const state = [mat.uniforms.alphaTest.value, mat.side, mat.depthWrite, mat.depthTest, mat.blending, mat.opacity].join("/");
    const gk = `${texId(l)}|${state}@${Math.floor(v.x / cell)},${Math.floor(v.z / cell)}`;
    let list = multiGroups.get(gk);
    if (!list) multiGroups.set(gk, (list = []));
    list.push({ mesh, mat, d, l });
  });

  for (const [gk, list] of multiGroups) {
    if (list.length < 2) continue;
    interface MultiChunk {
      meshes: { cand: MultiCand; slot: number }[];
      slotByTex: Map<string, number>;
      slotTexs: THREE.Texture[];
    }
    const chunks: MultiChunk[] = [];
    let cur: MultiChunk = { meshes: [], slotByTex: new Map(), slotTexs: [] };
    for (const cand of list) {
      const tid = texId(cand.d);
      let slot = cur.slotByTex.get(tid);
      if (slot === undefined) {
        if (cur.slotTexs.length >= WORLD_MULTI_SLOTS) {
          chunks.push(cur);
          cur = { meshes: [], slotByTex: new Map(), slotTexs: [] };
        }
        slot = cur.slotTexs.push(cand.d) - 1;
        cur.slotByTex.set(tid, slot);
      }
      cur.meshes.push({ cand, slot });
    }
    if (cur.meshes.length) chunks.push(cur);

    for (let ci = 0; ci < chunks.length; ci++) {
      const ch = chunks[ci];
      if (ch.meshes.length < 2) continue;
      let verts = 0, idx = 0;
      for (const { cand } of ch.meshes) {
        const g = cand.mesh.geometry;
        verts += g.getAttribute("position").count;
        idx += g.index ? g.index.count : g.getAttribute("position").count;
      }
      const pos = new Float32Array(verts * 3);
      const uv = new Float32Array(verts * 2);
      const uv1 = new Float32Array(verts * 2);
      const slots = new Float32Array(verts);
      const ind = verts > 65535 ? new Uint32Array(idx) : new Uint16Array(idx);
      let vo = 0, io = 0;
      for (const { cand, slot } of ch.meshes) {
        const g = cand.mesh.geometry;
        const P = g.getAttribute("position"), A = g.getAttribute("uv"), B = g.getAttribute("uv1");
        m4.multiplyMatrices(toRoot, cand.mesh.matrixWorld);
        for (let i = 0; i < P.count; i++) {
          p.fromBufferAttribute(P, i).applyMatrix4(m4).toArray(pos, (vo + i) * 3);
          uv[(vo + i) * 2] = A.getX(i); uv[(vo + i) * 2 + 1] = A.getY(i);
          uv1[(vo + i) * 2] = B.getX(i); uv1[(vo + i) * 2 + 1] = B.getY(i);
          slots[vo + i] = slot;
        }
        if (g.index) for (let i = 0; i < g.index.count; i++) ind[io + i] = g.index.getX(i) + vo;
        else for (let i = 0; i < P.count; i++) ind[io + i] = vo + i;
        io += g.index ? g.index.count : P.count;
        vo += P.count;
      }
      const geom = new THREE.BufferGeometry();
      geom.setAttribute("position", new THREE.BufferAttribute(pos, 3));
      geom.setAttribute("uv", new THREE.BufferAttribute(uv, 2));
      geom.setAttribute("uv1", new THREE.BufferAttribute(uv1, 2));
      geom.setAttribute("pbSlot", new THREE.BufferAttribute(slots, 1));
      geom.setIndex(new THREE.BufferAttribute(ind, 1));
      const merged = new THREE.Mesh(geom, pbWorldMultiMaterial(ch.meshes[0].cand.mat, ch.slotTexs, ch.meshes[0].cand.l));
      merged.name = `multi:${gk}#${ci}`;
      merged.userData.merged = ch.meshes.length;
      merged.matrixAutoUpdate = false;
      merged.updateMatrix();
      root.add(merged);
      for (const { cand } of ch.meshes) {
        cand.mesh.removeFromParent();
        cand.mesh.geometry.dispose();
      }
      stats.kept -= ch.meshes.length;
      stats.meshesOut = stats.meshesOut - ch.meshes.length + 1;
      stats.trisIn += idx / 3;
      stats.trisOut += idx / 3;
    }
  }

  // Pass 3: Same-material static transparent world merge (e.g. alpha fences, decals, glass layers).
  const transGroups = new Map<string, { mesh: THREE.Mesh; mat: THREE.ShaderMaterial }[]>();
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh || mesh.userData.merged) return;
    const g = mesh.geometry, mat = mesh.material as THREE.ShaderMaterial;
    m4.multiplyMatrices(toRoot, mesh.matrixWorld);
    if (
      Array.isArray(mat) || !mat?.isShaderMaterial || !mat.userData?.pb || !mat.transparent ||
      !g.getAttribute("position") || !g.getAttribute("uv") || !g.getAttribute("uv1") || m4.determinant() <= 0
    ) {
      return;
    }
    const d = mat.uniforms?.map?.value as THREE.Texture | undefined;
    const l = mat.uniforms?.luxMap?.value as THREE.Texture | undefined;
    g.computeBoundingBox();
    box.copy(g.boundingBox!).applyMatrix4(m4).getCenter(v);
    const state = [mat.uniforms?.alphaTest?.value, mat.side, mat.depthWrite, mat.depthTest, mat.blending, mat.opacity].join("/");
    const gk = `${d?.isTexture ? texId(d) : mat.uuid}|${l?.isTexture ? texId(l) : "nolux"}|${state}|${mesh.renderOrder}@${Math.floor(v.x / cell)},${Math.floor(v.z / cell)}`;
    let list = transGroups.get(gk);
    if (!list) transGroups.set(gk, (list = []));
    list.push({ mesh, mat });
  });

  for (const [gk, list] of transGroups) {
    if (list.length < 2) continue;
    let verts = 0, idx = 0;
    for (const c of list) {
      const g = c.mesh.geometry;
      verts += g.getAttribute("position").count;
      idx += g.index ? g.index.count : g.getAttribute("position").count;
    }
    const pos = new Float32Array(verts * 3);
    const uv = new Float32Array(verts * 2);
    const uv1 = new Float32Array(verts * 2);
    const ind = verts > 65535 ? new Uint32Array(idx) : new Uint16Array(idx);
    let vo = 0, io = 0;
    for (const c of list) {
      const g = c.mesh.geometry;
      const P = g.getAttribute("position"), A = g.getAttribute("uv"), B = g.getAttribute("uv1");
      m4.multiplyMatrices(toRoot, c.mesh.matrixWorld);
      for (let i = 0; i < P.count; i++) {
        p.fromBufferAttribute(P, i).applyMatrix4(m4).toArray(pos, (vo + i) * 3);
        uv[(vo + i) * 2] = A.getX(i); uv[(vo + i) * 2 + 1] = A.getY(i);
        uv1[(vo + i) * 2] = B.getX(i); uv1[(vo + i) * 2 + 1] = B.getY(i);
      }
      if (g.index) for (let i = 0; i < g.index.count; i++) ind[io + i] = g.index.getX(i) + vo;
      else for (let i = 0; i < P.count; i++) ind[io + i] = vo + i;
      io += g.index ? g.index.count : P.count;
      vo += P.count;
    }
    const geom = new THREE.BufferGeometry();
    geom.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    geom.setAttribute("uv", new THREE.BufferAttribute(uv, 2));
    geom.setAttribute("uv1", new THREE.BufferAttribute(uv1, 2));
    geom.setIndex(new THREE.BufferAttribute(ind, 1));
    const merged = new THREE.Mesh(geom, list[0].mat);
    merged.name = `trans:${gk}`;
    merged.renderOrder = list[0].mesh.renderOrder;
    merged.userData.merged = list.length;
    merged.matrixAutoUpdate = false;
    merged.updateMatrix();
    root.add(merged);
    for (const c of list) {
      c.mesh.removeFromParent();
      c.mesh.geometry.dispose();
    }
    stats.kept -= list.length;
    stats.meshesOut = stats.meshesOut - list.length + 1;
    stats.trisIn += idx / 3;
    stats.trisOut += idx / 3;
  }

  // The source DDS (one Uint8Array view per mip over the whole file) now live only as layers of the arrays (the single CPU copy,
  // kept for a re-upload when the renderer is recreated). Drop them unless a kept mesh (PNG / blended...) still samples them.
  if (cands.length) {
    const stillUsed = new Set<THREE.Texture>();
    root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (mesh.isMesh) for (const t of texturesOfMaterial(mesh.material as THREE.Material)) stillUsed.add(t);
    });
    for (const c of cands) for (const t of [c.d, c.l]) {
      if (released.has(t) || stillUsed.has(t)) continue;
      released.add(t);
      if (isCompressed(t)) t.mipmaps = [];
      t.dispose();
    }
  }
  stats.releasedTextures = released.size;
  return stats;
}
