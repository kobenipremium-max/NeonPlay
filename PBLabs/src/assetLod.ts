import type { GLTF, GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { assetKnown } from "./assetMap";
import { getSettings } from "./gameplay/settings";

/** `/assets/<kind>/<file>` -> its 256 px texture mirror `/assets/<kind>/models_lod/<file>` (pb-extract-tools asset-lod/build.mjs) */
export function lodUrl(url: string): string {
  return url
    .replace(/^\/assets\/weapons\/models\//, "/assets/weapons/models_lod/")
    .replace(/^\/assets\/chars\/(?!models_lod\/)/, "/assets/chars/models_lod/");
}

/** Loads a character / weapon GLB; uses the 256px `models_lod` mirror when `forceLod` or "Texturas leves" is enabled. */
export function loadLodFirst(loader: GLTFLoader, url: string, forceLod = false): Promise<GLTF> {
  if (!forceLod && !getSettings().lowTextures) return loader.loadAsync(url);
  const lod = lodUrl(url);
  if (lod === url || !assetKnown(lod)) return loader.loadAsync(url);
  return loader.loadAsync(lod).catch(() => loader.loadAsync(url));
}
