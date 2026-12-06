// Verify HitColliders.sync against an independent per-bone refresh on a real character skeleton.
//
//   npx esbuild src/game/dev/hitboxBatch.smoke.node.ts --bundle --platform=node --format=esm --outfile=<tmp>/hbb.mjs && node <tmp>/hbb.mjs
import fs from "node:fs";
import path from "node:path";
import * as THREE from "three";
import RAPIER from "@dimforge/rapier3d-compat";
import { boneHitboxWorld, getBoneHitboxes } from "../charModel";
import { HitColliders } from "../hitColliders";
import type { Actor } from "../types";

interface GlbNode { name?: string; translation?: number[]; rotation?: number[]; scale?: number[]; matrix?: number[]; children?: number[] }
function parseGLB(buf: Buffer): { nodes: GlbNode[]; roots: number[] } {
  let off = 12, json: { nodes?: GlbNode[]; scenes?: { nodes: number[] }[] } | null = null;
  while (off < buf.readUInt32LE(8)) {
    const clen = buf.readUInt32LE(off);
    if (buf.readUInt32LE(off + 4) === 0x4e4f534a) json = JSON.parse(buf.subarray(off + 8, off + 8 + clen).toString("utf8"));
    off += 8 + clen;
  }
  return { nodes: json?.nodes ?? [], roots: json?.scenes?.[0]?.nodes ?? [] };
}
function build(nodes: GlbNode[], i: number): THREE.Object3D {
  const n = nodes[i], o = new THREE.Object3D();
  o.name = n.name ?? `node${i}`;
  if (n.matrix) new THREE.Matrix4().fromArray(n.matrix).decompose(o.position, o.quaternion, o.scale);
  else { if (n.translation) o.position.fromArray(n.translation); if (n.rotation) o.quaternion.fromArray(n.rotation); if (n.scale) o.scale.fromArray(n.scale); }
  for (const c of n.children ?? []) o.add(build(nodes, c));
  return o;
}

const PUB = path.resolve("public");
const entry = JSON.parse(fs.readFileSync(path.join(PUB, "assets/chars/index.json"), "utf8")).chars[0] as { model: string; hitboxes: unknown[] };
const { nodes, roots } = parseGLB(fs.readFileSync(path.join(PUB, "assets/chars", entry.model)));
const scene = new THREE.Group();
for (const r of roots) scene.add(build(nodes, r));
scene.userData.hitboxDefs = entry.hitboxes;
const actor = new THREE.Group(); // like CharVisual.root: moved / rotated every frame
actor.add(scene);
const parent = new THREE.Group();
parent.add(actor);
const hbs = getBoneHitboxes(actor);
const accessory = new THREE.Group();
const hand = scene.getObjectByName("WeaponPointDummy") ?? scene;
hand.add(accessory);
let accessoryUpdates = 0;
const updateAccessory = accessory.updateWorldMatrix.bind(accessory);
accessory.updateWorldMatrix = (...args) => {
  accessoryUpdates++;
  updateAccessory(...args);
};

await RAPIER.init();
const world = new RAPIER.World({ x: 0, y: -9.81, z: 0 });
const hitColliders = new HitColliders(world, RAPIER);
hitColliders.add({ id: "test", visualRoot: actor, alive: true } as unknown as Actor);
const cols: RAPIER.Collider[] = [];
world.forEachCollider((c) => cols.push(c));

let seed = 7;
const rnd = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 2 ** 32) - 0.5;
let worstPosition = 0, worstRotation = 0;
for (let frame = 0; frame < 50; frame++) {
  parent.position.set(rnd() * 9, 0, rnd() * 9);
  parent.rotation.y = rnd() * 3;
  actor.position.set(rnd() * 50, rnd() * 5, rnd() * 50);
  actor.rotation.y = rnd() * 6;
  actor.traverse((o) => { if (o !== actor && o.name) { o.rotation.x += rnd() * 0.3; o.rotation.z += rnd() * 0.3; } });
  const a = hbs.map(() => ({ c: new THREE.Vector3(), q: new THREE.Quaternion() }));
  for (let i = 0; i < hbs.length; i++) boneHitboxWorld(hbs[i], a[i].c, a[i].q);
  parent.traverse((o) => o.matrixWorld.identity());
  hitColliders.sync();
  for (let i = 0; i < hbs.length; i++) {
    const c = cols[i].translation(), r = cols[i].rotation(), q = a[i].q;
    worstPosition = Math.max(worstPosition, a[i].c.distanceTo(c));
    worstRotation = Math.max(worstRotation, Math.min(
      Math.hypot(q.x - r.x, q.y - r.y, q.z - r.z, q.w - r.w),
      Math.hypot(q.x + r.x, q.y + r.y, q.z + r.z, q.w + r.w),
    ));
  }
}
const ok = hbs.length === 20 && cols.length === hbs.length && worstPosition < 0.00001 && worstRotation < 0.00001 && accessoryUpdates === 0;
console.log(`${ok ? "ok  " : "FAIL"} ${hbs.length} hitboxes x 50 poses: position ${worstPosition}, rotation ${worstRotation}, accessory updates ${accessoryUpdates}`);
world.free();
process.exit(ok ? 0 : 1);
