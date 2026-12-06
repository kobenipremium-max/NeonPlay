import type RAPIER from "@dimforge/rapier3d-compat";
import * as THREE from "three";
import { boneHitboxWorld, getBoneHitboxes, hitboxGameZone, type BoneHitbox } from "./charModel";
import { HITBOX_CROUCH, HITBOX_STAND, type ZoneShape } from "./hitbox";
import { HITBOX_COLLISION_GROUPS, type Actor, type HitZone } from "./types";

/** Shape handed to src/weapons resolveTarget (structurally its HitTarget). */
export interface ActorHitTarget {
  hitzone: HitZone;
  id: string;
  hasHelmet: boolean;
  data: Actor;
  chara?: number;
  damageZone?: DamageZone;
}

function toHitZone(z: ReturnType<typeof hitboxGameZone>): HitZone {
  return z === "head" ? "head" : z === "body" ? "torso" : "limb"; // arm/leg -> limb (game/types has no separate limb split)
}

type DamageZone = ReturnType<typeof hitboxGameZone>;

interface BoneEntry {
  kind: "bones";
  actor: Actor;
  root: THREE.Object3D;
  matrixNodes: THREE.Object3D[];
  cols: RAPIER.Collider[];
  hbs: BoneHitbox[];
  enabled: boolean;
  lastPoseSeq: number;
  lastX: number;
  lastY: number;
  lastZ: number;
  lastYaw: number;
  lastScaleY: number;
  lastMatPoseSeq: number;
  lastMatX: number;
  lastMatY: number;
  lastMatZ: number;
  lastMatYaw: number;
  lastMatScaleY: number;
}

interface CapsuleEntry {
  kind: "capsule";
  actor: Actor;
  body: RAPIER.RigidBody;
  cols: RAPIER.Collider[];
  crouch: boolean;
  enabled: boolean;
}

type Entry = BoneEntry | CapsuleEntry;

function hitboxMatrixNodes(root: THREE.Object3D, hbs: readonly BoneHitbox[]): THREE.Object3D[] {
  const nodes = new Set<THREE.Object3D>();
  function addPath(node: THREE.Object3D): void {
    if (node === root || nodes.has(node)) return;
    if (node.parent) addPath(node.parent);
    nodes.add(node);
  }
  for (const hb of hbs) addPath(hb.bone);
  return [...nodes];
}

/**
 * Rapier sensor mirrors of the character hitboxes so src/weapons, which raycasts colliders, can
 * resolve head/torso/limb. When the actor has a loaded GLB visual (bots/remotes), one standalone
 * (body-less) sensor cuboid per bone hitbox (charModel.getBoneHitboxes) tracks that bone's world
 * transform every frame, so crouch/lean/animation all move the hitboxes for free. Placeholder
 * visuals (no GLB) fall back to the old 3-capsule analytic shape (hitbox.ts), one kinematic body
 * per actor. Sensors on bit 2: invisible to the KCC (KCC_QUERY) and to world-only rays.
 */
export class HitColliders {
  private byHandle = new Map<number, { actor: Actor; zone: HitZone; damageZone?: DamageZone }>();
  private entries = new Map<string, Entry>();
  private _q = new THREE.Quaternion();
  private _e = new THREE.Euler();
  private _f = new THREE.Vector3();
  private _c = new THREE.Vector3();
  private _half = new THREE.Vector3();
  private _t = { x: 0, y: 0, z: 0 };
  private _r = { x: 0, y: 0, z: 0, w: 1 };
  private _invMat = new THREE.Matrix4();
  private _rayO = new THREE.Vector3();
  private _pA = new THREE.Vector3();
  private _pB = new THREE.Vector3();

  constructor(private world: RAPIER.World, private R: typeof RAPIER) {}

  add(actor: Actor): void {
    if (this.entries.has(actor.id)) return;
    const root = actor.visualRoot;
    const hbs = root ? getBoneHitboxes(root) : [];
    if (root && hbs.length) {
      const matrixNodes = hitboxMatrixNodes(root, hbs);
      const cols = hbs.map((hb) => {
        boneHitboxWorld(hb, this._c, this._q, this._half);
        const desc = this.R.ColliderDesc.cuboid(
          Math.max(0.02, this._half.x), Math.max(0.02, this._half.y), Math.max(0.02, this._half.z)
        )
          .setSensor(true)
          .setCollisionGroups(HITBOX_COLLISION_GROUPS)
          .setTranslation(this._c.x, this._c.y, this._c.z)
          .setRotation({ x: this._q.x, y: this._q.y, z: this._q.z, w: this._q.w });
        const c = this.world.createCollider(desc);
        const damageZone = hitboxGameZone(hb.zone);
        this.byHandle.set(c.handle, { actor, zone: toHitZone(damageZone), damageZone });
        return c;
      });
      this.entries.set(actor.id, {
        kind: "bones",
        actor,
        root,
        matrixNodes,
        cols,
        hbs,
        enabled: true,
        lastPoseSeq: -1,
        lastX: NaN,
        lastY: NaN,
        lastZ: NaN,
        lastYaw: NaN,
        lastScaleY: NaN,
        lastMatPoseSeq: -1,
        lastMatX: NaN,
        lastMatY: NaN,
        lastMatZ: NaN,
        lastMatYaw: NaN,
        lastMatScaleY: NaN,
      });
      return;
    }
    const body = this.world.createRigidBody(this.R.RigidBodyDesc.kinematicPositionBased().setTranslation(0, -1000, 0));
    const cols = HITBOX_STAND.map((s) => {
      const desc = (s.a === s.b ? this.R.ColliderDesc.ball(s.r) : this.R.ColliderDesc.capsule((s.b - s.a) / 2, s.r))
        .setSensor(true)
        .setCollisionGroups(HITBOX_COLLISION_GROUPS);
      const c = this.world.createCollider(desc, body);
      this.byHandle.set(c.handle, { actor, zone: s.zone });
      return c;
    });
    const e: CapsuleEntry = { kind: "capsule", actor, body, cols, crouch: true, enabled: true };
    this.applyShapes(e, false);
    this.entries.set(actor.id, e);
  }

  remove(id: string): void {
    const e = this.entries.get(id);
    if (!e) return;
    for (const c of e.cols) this.byHandle.delete(c.handle);
    if (e.kind === "bones") {
      for (const c of e.cols) this.world.removeCollider(c, true);
    } else {
      this.world.removeRigidBody(e.body);
    }
    this.entries.delete(id);
  }

  private applyShapes(e: CapsuleEntry, crouch: boolean): void {
    if (e.crouch === crouch) return;
    e.crouch = crouch;
    const table: ZoneShape[] = crouch ? HITBOX_CROUCH : HITBOX_STAND;
    table.forEach((s, i) => {
      const c = e.cols[i];
      if (s.a !== s.b) c.setHalfHeight((s.b - s.a) / 2);
      c.setRadius(s.r);
      // Body faces -Z at yaw 0, so "forward" is local -Z.
      c.setTranslationWrtParent({ x: 0, y: (s.a + s.b) / 2, z: -(s.forward ?? 0) });
    });
  }

  private refreshBoneEntryMatrices(e: BoneEntry): void {
    const cv = e.root.userData.charVisual as { poseSeq?: number } | undefined;
    const poseSeq = typeof cv?.poseSeq === "number" ? cv.poseSeq : NaN;
    const p = e.root.position;
    const yaw = e.root.rotation.y;
    const sy = e.root.scale.y;
    if (
      poseSeq === e.lastMatPoseSeq &&
      Math.abs(p.x - e.lastMatX) < 1e-4 &&
      Math.abs(p.y - e.lastMatY) < 1e-4 &&
      Math.abs(p.z - e.lastMatZ) < 1e-4 &&
      Math.abs(yaw - e.lastMatYaw) < 1e-4 &&
      sy === e.lastMatScaleY &&
      !e.root.parent?.parent
    ) {
      return;
    }
    e.root.updateWorldMatrix(true, false);
    for (const node of e.matrixNodes) node.updateWorldMatrix(false, false);
    e.lastMatPoseSeq = poseSeq;
    e.lastMatX = p.x; e.lastMatY = p.y; e.lastMatZ = p.z; e.lastMatYaw = yaw; e.lastMatScaleY = sy;
  }

  private syncEntryColliders(e: Entry): void {
    if (e.kind === "bones") {
      const cv = e.root.userData.charVisual as { poseSeq?: number } | undefined;
      const poseSeq = typeof cv?.poseSeq === "number" ? cv.poseSeq : NaN;
      const p = e.root.position;
      const yaw = e.root.rotation.y;
      const sy = e.root.scale.y;
      if (
        poseSeq === e.lastPoseSeq &&
        Math.abs(p.x - e.lastX) < 1e-4 &&
        Math.abs(p.y - e.lastY) < 1e-4 &&
        Math.abs(p.z - e.lastZ) < 1e-4 &&
        Math.abs(yaw - e.lastYaw) < 1e-4 &&
        sy === e.lastScaleY &&
        !e.root.parent?.parent
      ) {
        return;
      }
      this.refreshBoneEntryMatrices(e);
      const t = this._t, r = this._r;
      for (let i = 0; i < e.hbs.length; i++) {
        boneHitboxWorld(e.hbs[i], this._c, this._q, undefined, false);
        t.x = this._c.x; t.y = this._c.y; t.z = this._c.z;
        r.x = this._q.x; r.y = this._q.y; r.z = this._q.z; r.w = this._q.w;
        e.cols[i].setTranslation(t);
        e.cols[i].setRotation(r);
      }
      e.lastPoseSeq = poseSeq;
      e.lastX = p.x; e.lastY = p.y; e.lastZ = p.z; e.lastYaw = yaw; e.lastScaleY = sy;
      return;
    }
    this.applyShapes(e, e.actor.isCrouching());
    const f = e.actor.feet(this._f);
    this._q.setFromEuler(this._e.set(0, e.actor.yaw(), 0));
    e.body.setNextKinematicTranslation({ x: f.x, y: f.y, z: f.z });
    e.body.setNextKinematicRotation({ x: this._q.x, y: this._q.y, z: this._q.z, w: this._q.w });
  }

  sync(): void {
    for (const e of this.entries.values()) {
      const on = e.actor.alive;
      if (on !== e.enabled) {
        e.enabled = on;
        for (const c of e.cols) c.setEnabled(on);
        if (on && e.kind === "bones") {
          e.lastPoseSeq = -1;
          e.lastMatPoseSeq = -1;
        }
      }
      if (!on) continue;
      this.syncEntryColliders(e);
    }
  }

  /** Lazy Rapier collider sync for explosion / Claymore shape overlaps around `center` + `radius`. */
  syncForBlast(center?: THREE.Vector3, radius?: number): void {
    const rLim = center && radius !== undefined ? radius + 2.5 : Infinity;
    const rLimSq = rLim * rLim;
    for (const e of this.entries.values()) {
      const on = e.actor.alive;
      if (on !== e.enabled) {
        e.enabled = on;
        for (const c of e.cols) c.setEnabled(on);
        if (on && e.kind === "bones") {
          e.lastPoseSeq = -1;
          e.lastMatPoseSeq = -1;
        }
      }
      if (!on) continue;
      if (center && Number.isFinite(rLimSq)) {
        const f = e.actor.feet(this._f);
        const dx = f.x - center.x;
        const dy = (f.y + 1.0) - center.y;
        const dz = f.z - center.z;
        if (dx * dx + dy * dy + dz * dz > rLimSq) continue;
      }
      this.syncEntryColliders(e);
    }
  }

  /** Pure-JS on-demand ray-vs-bone-OBB / capsule hit detection (zero Rapier per-frame sensor sync needed). */
  castRay(
    origin: THREE.Vector3,
    dir: THREE.Vector3,
    maxDist: number,
    all: boolean
  ): { target: ActorHitTarget; dist: number; point: THREE.Vector3; normal: THREE.Vector3 }[] {
    const out: { target: ActorHitTarget; dist: number; point: THREE.Vector3; normal: THREE.Vector3 }[] = [];
    if (maxDist <= 0) return out;
    let bestGlobal = maxDist;
    for (const e of this.entries.values()) {
      if (!e.actor.alive) continue;
      const limit = all ? maxDist : bestGlobal;
      const f = e.actor.feet(this._f);
      const cx = f.x, cy = f.y + 1.0, cz = f.z;
      const ocx = origin.x - cx, ocy = origin.y - cy, ocz = origin.z - cz;
      const b = ocx * dir.x + ocy * dir.y + ocz * dir.z;
      const cc = ocx * ocx + ocy * ocy + ocz * ocz - 2.7225; // radius 1.65 m
      const disc = b * b - cc;
      if (disc < 0) continue;
      const sq = Math.sqrt(disc);
      if (-b + sq < 0 || -b - sq > limit) continue;

      if (e.kind === "bones") {
        this.refreshBoneEntryMatrices(e);
        let bestT = limit;
        let bestHb: BoneHitbox | null = null;
        let bestAxis = 0;
        let bestSign = 0;
        let bestInv = false;
        const te = this._invMat.elements;
        for (let i = 0; i < e.hbs.length; i++) {
          const hb = e.hbs[i];
          this._invMat.copy(hb.bone.matrixWorld).invert();
          this._rayO.copy(origin).applyMatrix4(this._invMat);
          const ldx = te[0] * dir.x + te[4] * dir.y + te[8] * dir.z;
          const ldy = te[1] * dir.x + te[5] * dir.y + te[9] * dir.z;
          const ldz = te[2] * dir.x + te[6] * dir.y + te[10] * dir.z;
          const hx = Math.max(0.02, hb.halfSize.x);
          const hy = Math.max(0.02, hb.halfSize.y);
          const hz = Math.max(0.02, hb.halfSize.z);
          let tmin = 0;
          let tmax = bestT;
          let hitAxis = 0;
          let hitSign = 0;

          // X slab
          if (Math.abs(ldx) < 1e-12) {
            if (this._rayO.x < hb.center.x - hx || this._rayO.x > hb.center.x + hx) continue;
          } else {
            const inv = 1 / ldx;
            const t1 = (hb.center.x - hx - this._rayO.x) * inv;
            const t2 = (hb.center.x + hx - this._rayO.x) * inv;
            const tNear = t1 <= t2 ? t1 : t2;
            const tFar = t1 <= t2 ? t2 : t1;
            if (tNear > tmin) { tmin = tNear; hitAxis = 0; hitSign = inv > 0 ? -1 : 1; }
            if (tFar < tmax) tmax = tFar;
            if (tmin > tmax) continue;
          }
          // Y slab
          if (Math.abs(ldy) < 1e-12) {
            if (this._rayO.y < hb.center.y - hy || this._rayO.y > hb.center.y + hy) continue;
          } else {
            const inv = 1 / ldy;
            const t1 = (hb.center.y - hy - this._rayO.y) * inv;
            const t2 = (hb.center.y + hy - this._rayO.y) * inv;
            const tNear = t1 <= t2 ? t1 : t2;
            const tFar = t1 <= t2 ? t2 : t1;
            if (tNear > tmin) { tmin = tNear; hitAxis = 1; hitSign = inv > 0 ? -1 : 1; }
            if (tFar < tmax) tmax = tFar;
            if (tmin > tmax) continue;
          }
          // Z slab
          if (Math.abs(ldz) < 1e-12) {
            if (this._rayO.z < hb.center.z - hz || this._rayO.z > hb.center.z + hz) continue;
          } else {
            const inv = 1 / ldz;
            const t1 = (hb.center.z - hz - this._rayO.z) * inv;
            const t2 = (hb.center.z + hz - this._rayO.z) * inv;
            const tNear = t1 <= t2 ? t1 : t2;
            const tFar = t1 <= t2 ? t2 : t1;
            if (tNear > tmin) { tmin = tNear; hitAxis = 2; hitSign = inv > 0 ? -1 : 1; }
            if (tFar < tmax) tmax = tFar;
            if (tmin > tmax) continue;
          }

          if (tmin < bestT || !bestHb) {
            bestT = tmin;
            bestHb = hb;
            bestAxis = hitAxis;
            bestSign = hitSign;
            bestInv = true;
          }
        }
        if (bestHb && bestInv) {
          const normal = new THREE.Vector3();
          if (bestSign === 0) {
            normal.copy(dir).negate();
          } else {
            this._invMat.copy(bestHb.bone.matrixWorld).invert();
            const m = this._invMat.elements;
            normal.set(m[bestAxis] * bestSign, m[4 + bestAxis] * bestSign, m[8 + bestAxis] * bestSign);
            if (normal.lengthSq() > 1e-12) normal.normalize();
            else normal.copy(dir).negate();
          }
          const damageZone = hitboxGameZone(bestHb.zone);
          const target: ActorHitTarget = {
            hitzone: toHitZone(damageZone),
            damageZone,
            id: e.actor.id,
            hasHelmet: e.actor.helmet,
            data: e.actor,
            chara: e.actor.chara,
          };
          const hit = { target, dist: bestT, point: origin.clone().addScaledVector(dir, bestT), normal };
          if (all) {
            out.push(hit);
          } else {
            bestGlobal = bestT;
            out[0] = hit;
          }
        }
        continue;
      }

      // Placeholder capsule actor fallback
      const table = e.actor.isCrouching() ? HITBOX_CROUCH : HITBOX_STAND;
      const yaw = e.actor.yaw();
      const fx = -Math.sin(yaw);
      const fz = -Math.cos(yaw);
      let bestT = limit;
      let bestZone: HitZone | null = null;
      const bestN = new THREE.Vector3();
      for (const s of table) {
        const off = s.forward ?? 0;
        this._pA.set(f.x + fx * off, f.y + s.a, f.z + fz * off);
        this._pB.set(this._pA.x, f.y + s.b, this._pA.z);
        const t = s.a === s.b ? raySphereT(origin, dir, this._pA, s.r) : rayCapsuleT(origin, dir, this._pA, this._pB, s.r);
        if (t !== null && t <= bestT) {
          bestT = t;
          bestZone = s.zone;
          const hx = origin.x + dir.x * t;
          const hy = origin.y + dir.y * t;
          const hz = origin.z + dir.z * t;
          const cyAxis = s.a === s.b ? this._pA.y : Math.max(this._pA.y, Math.min(this._pB.y, hy));
          bestN.set(hx - this._pA.x, hy - cyAxis, hz - this._pA.z);
          if (bestN.lengthSq() > 1e-12) bestN.normalize();
          else bestN.copy(dir).negate();
        }
      }
      if (bestZone) {
        const target: ActorHitTarget = {
          hitzone: bestZone,
          id: e.actor.id,
          hasHelmet: e.actor.helmet,
          data: e.actor,
          chara: e.actor.chara,
        };
        const hit = { target, dist: bestT, point: origin.clone().addScaledVector(dir, bestT), normal: bestN };
        if (all) out.push(hit);
        else {
          bestGlobal = bestT;
          out[0] = hit;
        }
      }
    }
    if (all && out.length > 1) out.sort((a, b) => a.dist - b.dist);
    return out;
  }

  resolve(collider: RAPIER.Collider): ActorHitTarget | null {
    const m = this.byHandle.get(collider.handle);
    if (!m || !m.actor.alive) return null;
    return { hitzone: m.zone, damageZone: m.damageZone, id: m.actor.id, hasHelmet: m.actor.helmet, data: m.actor, chara: m.actor.chara };
  }
}

function raySphereT(o: THREE.Vector3, d: THREE.Vector3, c: THREE.Vector3, r: number): number | null {
  const ocx = o.x - c.x, ocy = o.y - c.y, ocz = o.z - c.z;
  const b = ocx * d.x + ocy * d.y + ocz * d.z;
  const cc = ocx * ocx + ocy * ocy + ocz * ocz - r * r;
  const disc = b * b - cc;
  if (disc < 0) return null;
  const s = Math.sqrt(disc);
  const t0 = -b - s;
  if (t0 >= 0) return t0;
  return -b + s >= 0 ? 0 : null;
}

function rayCapsuleT(o: THREE.Vector3, d: THREE.Vector3, a: THREE.Vector3, b: THREE.Vector3, r: number): number | null {
  let best: number | null = null;
  const ox = o.x - a.x;
  const oz = o.z - a.z;
  const A = d.x * d.x + d.z * d.z;
  if (A > 1e-8) {
    const B = ox * d.x + oz * d.z;
    const C = ox * ox + oz * oz - r * r;
    const disc = B * B - A * C;
    if (disc >= 0) {
      const t = (-B - Math.sqrt(disc)) / A;
      if (t >= 0) {
        const y = o.y + d.y * t;
        if (y >= a.y && y <= b.y) best = t;
      }
    }
  }
  const ta = raySphereT(o, d, a, r);
  if (ta !== null && (best === null || ta < best)) best = ta;
  const tb = raySphereT(o, d, b, r);
  if (tb !== null && (best === null || tb < best)) best = tb;
  return best;
}
