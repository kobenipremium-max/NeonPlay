// Node smoke test: measured rate of fire of the real WeaponSystem vs 1 / FireDelay (exe cadence 0x9d0910).
//   npx esbuild src/weapons/dev/fireRate.smoke.node.ts --bundle --platform=node --format=esm --outfile=<tmp>/fr.mjs && node <tmp>/fr.mjs
// Auto: trigger held 4 s. Semi / bolt / pump: a click every other frame (fastest possible clicking). Ammo is topped up
// every frame so reloads never interrupt. Expected: auto -> 1/(FireDelay + 1 frame) (remainder carried 0x9d0bb9, plus the
// idle-state frame 0x9d0240 that adds no dt); click-per-shot -> floor(delay*hz) + 2 frames per shot.
import fs from "node:fs";
import path from "node:path";
import * as THREE from "three";
import RAPIER from "@dimforge/rapier3d-compat";
import { WeaponSystem } from "../WeaponSystem";
import type { SlotIndex } from "../types";

const any: any = new Proxy(function () {}, {
  get: (_t, k) => (k === Symbol.toPrimitive ? () => 0 : k === "then" ? undefined : any),
  apply: () => any,
  construct: () => any,
  set: () => true,
});
const g = globalThis as any;
g.document = any;
g.window = any;
g.AudioContext = any;
const PUB = path.resolve("public");
g.fetch = async (url: string) => {
  const p = path.join(PUB, url.replace(/^\//, ""));
  if (!fs.existsSync(p)) return { ok: false, status: 404, json: async () => ({}), arrayBuffer: async () => new ArrayBuffer(0) };
  const buf = fs.readFileSync(p);
  return { ok: true, status: 200, json: async () => JSON.parse(buf.toString("utf8")), arrayBuffer: async () => buf.buffer };
};

let fails = 0;
const check = (name: string, ok: boolean, info = "") => {
  if (!ok) fails++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${info ? "  " + info : ""}`);
};

// AUG A3, K-2, AK-47, P90 MC, P90 Ext, Kriss S.V, MP5K, Ultimax-100, CheyTac, 870MCS, Colt45, Desert Eagle, Taurus 454SS Scope Cobra (semi + NeedToLoadBullet, no LoadBulletTime: LoadBullet clip 0.7667 gates spam clicks)
const IDS = [103028, 103004, 103002, 104010, 104011, 104012, 104001, 110011, 105030, 106001, 202022, 202001, 202073];

(async () => {
  await RAPIER.init();
  const world = new RAPIER.World({ x: 0, y: -9.81, z: 0 });
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(70, 16 / 9, 0.1, 300);
  scene.add(camera);
  const ws = new WeaponSystem({ scene, camera, world, RAPIER, viewmodel: false, audioListener: any, resolveTarget: () => null, loadout: {} });
  await ws.ready;
  const shots: number[] = [];
  let t = 0;
  ws.onFire((e) => { if (e.kind === "bullet") shots.push(t); });
  const W = ws as any;
  const rates = [15, 20, 30, 60, 100, 144, 240];
  for (const id of IDS) {
    const def = ws.db.def(id);
    if (!def) { check(`def ${id}`, false, "missing"); continue; }
    const delay = Math.min(3, Math.max(0.06, def.fireDelay));
    const loadTime = def.params.loadBulletTime;
    const expected = loadTime === undefined
      ? 1 / (def.fireMode === "auto" ? delay + 1 / 60 : (Math.floor(delay * 60 + 1e-9) + 2) / 60)
      : 1 / Math.max(delay, loadTime);
    const cells: string[] = [];
    for (const hz of rates) {
      ws.equip(id);
      const slot = (Math.min(4, Math.max(1, def.slot)) - 1) as SlotIndex;
      const dt = 1 / hz;
      const step = (fire: boolean, firePressed = false, elapsed = dt) => {
        const s = W.slots[slot];
        if (s) { s.ammo = def.loadedBullet; s.reserve = 999; }
        ws.update(Math.min(elapsed, 0.05), { fire, firePressed, aim: false, grounded: true, slot: slot === W.cur ? null : slot }, elapsed);
        t += elapsed;
      };
      for (let i = 0; i < hz * 2; i++) step(false);
      shots.length = 0;
      const frames = hz * 12;
      for (let i = 0; i < frames; i++) step(true, def.fireMode !== "auto");
      const rate = shots.length / 12;
      const allowedError = loadTime === undefined ? 0.03 : 0.11;
      check(`${def.name} @${hz} FPS`, Math.abs(rate - expected) / expected < allowedError, `${rate.toFixed(2)}/s vs ${expected.toFixed(2)}`);
      cells.push(`${hz}=${rate.toFixed(2)}`);
      // A long stall with the trigger released must never add damage.
      const countBeforeStall = shots.length;
      step(false, false, 0.15);
      check(`${def.name} @${hz}: released trigger after stall`, shots.length === countBeforeStall);
      step(true, true, 0.15);
      check(`${def.name} @${hz}: fresh pull after stall`, shots.length - countBeforeStall <= 1);
    }
    console.log(`${def.name}: ${cells.join(" ")}`);
  }
  console.log(fails ? `\n${fails} FAILED` : "\nall ok");
  process.exit(fails ? 1 : 0);
})();
