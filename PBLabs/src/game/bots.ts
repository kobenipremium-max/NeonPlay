import * as THREE from "three";
import type RAPIER from "@dimforge/rapier3d-compat";
import { MovementConfig } from "../config";
import { isMobileDevice } from "../gameplay/settings";
import { PB_CAPSULE, PB_CHARA } from "../gameplay/pbConfig";
import { touchedGround } from "../gameplay/kcc";
import { BOT_PEF, pbBotSpeed } from "./botMove";
import { bindWeaponAnim } from "./charAnimLib";
import { actorHasHelmet, actorHeadgearOn, noteActorEquip, type HeadEquip } from "./charEquip";
import { createCharVisual, spawnBlinkAlpha, type CharVisual } from "./charModel";
import { chestPoint, headPoint } from "./hitbox";
import type { NavGraph } from "./navGraph";
import { flashFor, onFlashbang, smokeField, type FlashBurst } from "../weapons/throwables";
import type { SpawnPoint } from "./spawns";
import { ACTOR_COLLISION_GROUPS, KCC_QUERY, WORLD_ONLY_QUERY, type Actor, type HitZone, type ObsState, type Team } from "./types";
import type { DeathHit } from "./ragdoll";
import { proBotWeaponFor, spreadDir, type WeaponDef } from "./weaponAdapter";
import aiTable from "./data/aiCharacter.json" with { type: "json" };
import { botPerf } from "./perf";
import type { PlayerState } from "./netAdapter";
import { BOT_NAMES, botNameOfSlot } from "./botNames";

/** One row of pef-2017 AICharacter.json (Level_1..10 x AI_1..8, pb-extract-tools pef/extract-config.mjs). */
interface AiRow { hp: number; dev: number; atk: number; pre: number; tot: number; ang: number; rng: number; resp: number }
/** Level 1..10 from the bot skill; the archetype AI_1..8 from the bot's index. */
function aiRowFor(skill: number, id: string): AiRow {
  const level = Math.max(1, Math.min(10, Math.round(skill * 10)));
  const rows = (aiTable as unknown as Record<string, AiRow[]>)[String(level)];
  return rows[(Number(id.replace(/\D/g, "")) || 0) % rows.length];
}

/** What a bot needs from the game loop. Implemented by Game. */
export interface BotHost {
  readonly world: RAPIER.World;
  readonly R: typeof RAPIER;
  readonly scene: THREE.Scene;
  readonly nav: NavGraph | null;
  now(): number;
  canAct(): boolean;
  actors(): Iterable<Actor>;
  /** Fire one bullet for `shooter` along `dir`; the game resolves hits/damage/effects. */
  botFire(shooter: Bot, weapon: WeaponDef, origin: THREE.Vector3, dir: THREE.Vector3): void;
  enemySpawns(team: Team): SpawnPoint[];
}

let nameIdx = 0;

/** Cash characters & masks/berets for 3D Pro bots (verified IDs from public/assets/chars/index.json & equip/index.json). */
export const PRO_BOT_CHARAS_RED = [601005, 601007, 601024, 601038, 601068, 601032];
export const PRO_BOT_CHARAS_BLUE = [602009, 602008, 602011, 602034, 602039, 602067, 602035];
export const PRO_BOT_HEADGEAR: HeadEquip[] = [
  { head: 700197, beret: 2700008 }, // Tiger Deluxe + S-General Beret
  { head: 700168, beret: 2700012 }, // Harimau + PBNC5 Beret
  { head: 700167, beret: 2700001 }, // LionFlame + Black Beret
  { head: 700154, beret: 2700024 }, // GRS Gold + PBNC2016 Beret
  { head: 700153, beret: 2700020 }, // GRS Red + 1st Anni Beret
  { head: 700152 },                 // GRS White Mask
  { head: 700180, beret: 2700021 }, // Gatotkaca Gold + Strike Beret
  { head: 700206 },                 // Kitsune Mask
  { head: 700122, beret: 2700001 }, // Skull Mask + Black Beret
  { head: 700128 },                 // Red Devil Mask
  { face: 800019, beret: 2700008 }, // Death Mask + S-General Beret
  { face: 800022, beret: 2700012 }, // Black Mask + PBNC5 Beret
];

export function proBotCharaFor(id: string, team: Team): { charaId: number; equip: HeadEquip } {
  let h = 2166136261;
  for (let i = 0; i < id.length; i++) {
    h ^= id.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  const u = h >>> 0;
  const charPool = team === 0 ? PRO_BOT_CHARAS_RED : PRO_BOT_CHARAS_BLUE;
  return {
    charaId: charPool[u % charPool.length],
    equip: PRO_BOT_HEADGEAR[(u >>> 4) % PRO_BOT_HEADGEAR.length],
  };
}

type BotState = "patrol" | "combat" | "investigate";

const _a = new THREE.Vector3();
const _b = new THREE.Vector3();
const _c = new THREE.Vector3();
const _waypoint = new THREE.Vector3();
const _botDisplacement = { x: 0, y: 0, z: 0 };
// per-call scratch for perceive / fireLogic (never stored: botFire / shoot only read origin + dir)
const _eye = new THREE.Vector3();
const _dir = new THREE.Vector3();
const _spread = new THREE.Vector3();
const _avoidScratch: number[] = [];
const _coverPos = new THREE.Vector3();
let _losRay: RAPIER.Ray | null = null;

function yawTo(dx: number, dz: number): number {
  return Math.atan2(-dx, -dz);
}
function angleDiff(a: number, b: number): number {
  let d = b - a;
  while (d > Math.PI) d -= Math.PI * 2;
  while (d < -Math.PI) d += Math.PI * 2;
  return d;
}

/** [RECRIADO] how far a bot fires at a Destroy objective (the AI rows have no objective range; the rifle range of the bot weapons) */
const OBJECTIVE_RANGE = 40;

const MOBILE_BOTS = isMobileDevice();
/** NOT ORIGINAL: bot KCC rate (perf). Hz of the fixed physics step; max steps folded into one frame after a hitch. */
export const BOT_PHYS_HZ = MOBILE_BOTS ? 20 : 30;
const BOT_PHYS_DT = 1 / BOT_PHYS_HZ;
const BOT_PHYS_MAX_STEPS = 3;
let physPhaseIdx = 0;

let perceptionsLeft = 0;
let pathSearchesLeft = 0;

export function resetBotFrameBudget(): void {
  perceptionsLeft = MOBILE_BOTS ? 2 : 3;
  pathSearchesLeft = MOBILE_BOTS ? 1 : 2;
}

export class Bot implements Actor {
  readonly kind = "bot" as const;
  readonly id: string;
  name: string;
  hp = PB_CHARA.hp;
  maxHp = PB_CHARA.hp;
  armor = 100;
  /** popped off by HELMET PROTECTION this life (reset on respawn) */
  helmetLost = false;
  /** wears a helmet: a head item is equipped (charEquip.ts actorHasHelmet) and it has not popped off this life */
  get helmet(): boolean { return !this.helmetLost && actorHasHelmet(this.id); }
  set helmet(on: boolean) { this.helmetLost = !on; }
  alive = false;
  invulnUntil = 0;
  weaponName: string;
  readonly skill: number;
  /** AICharacter row of this bot (hp, aim deviation, attack timing, sight, respawn time) */
  readonly ai: AiRow;
  private disposed = false;
  get isDisposed(): boolean { return this.disposed; }
  private burstT = 0;

  readonly body: RAPIER.RigidBody;
  readonly collider: RAPIER.Collider;
  private controller: RAPIER.KinematicCharacterController;
  private visual?: CharVisual;

  private yawV = 0;
  private pitchV = 0;
  private crouch = false;
  private crouchTimer = 0;
  /** aiming down sights (upper Zoom stance, MoveNormal_Zoom) */
  private zoom = false;
  private firingT = 0;
  private vel = new THREE.Vector3();
  private grounded = false;
  /** NOT ORIGINAL: 30 Hz KCC accumulator (phase spread per bot so the cost is flat) + the last two physics feet for the visual */
  private physAcc = (physPhaseIdx++ * 0.6180339887 % 1) * BOT_PHYS_DT;
  private prevFeet = new THREE.Vector3();
  private curFeet = new THREE.Vector3();
  private readonly restGroundRay: RAPIER.Ray;

  private state: BotState = "patrol";
  /** Bomb Mission objective set by Game each frame (game.ts bombBots): walk here instead of patrolling; `holding` = stand still while the plant / defuse hold runs */
  objective: THREE.Vector3 | null = null;
  /** Destroy mode: the enemy objective this bot shoots when it is in front of it (game.ts destroyBots, perceive) [RECRIADO] */
  objTarget: Actor | null = null;
  holding = false;
  /** which hold it is (botBomb.ts): replicated as the torso action so the other peers play the C4 hold sound from the bot */
  holdKind: "plant" | "defuse" | null = null;
  /** shooting at somebody: the objective hold is broken */
  get inCombat(): boolean { return this.state === "combat"; }
  private path: number[] = [];
  private pathIdx = 0;
  private repathIn = 0;
  private pathSearchAfter = 0;
  private navWarned = false;
  /** straight-line goal while no nav route exists (retried every 1.5 s) */
  private direct: THREE.Vector3 | null = null;
  private stuckCheck = 0;
  private stuckPos = new THREE.Vector3();
  private stuckCount = 0;
  private laneSide = 1;
  private rolloutUntil = 0;
  private holdAngleUntil = 0;
  private holdAngleYaw = 0;
  private flankWaypointPending = true;
  private coverTarget: THREE.Vector3 | null = null;
  private coverCheckAfter = 0;
  private evadeUntil = 0;
  private evadeDir: -1 | 1 = 1;
  private evadeFlipAt = 0;
  private evadeRayAfter = 0;
  private evadeJumpCooldownUntil = 0;
  private evadeJumpQueued = false;
  private dropShotUntil = 0;
  private threatPos = new THREE.Vector3();
  private hasThreatPos = false;
  /** Nav nodes claimed for squad lane diversity so allies spread instead of marching in a single-file line. */
  claimedGoalNode = -1;
  claimedMidNode = -1;

  private target: Actor | null = null;
  private targetVisible = false;
  private lastSeen = new THREE.Vector3();
  private lastSeenTime = -999;
  private perceiveIn = 0;
  private reaction = 0;
  private fireCd = 0;
  private burstPause = 0;
  private ammo: number;
  private reloadLeft = 0;
  private strafe = 1;
  private strafeTimer = 0;
  private lastAimTargetId = "";
  private lastAimPos = new THREE.Vector3();
  private lastAimTime = -1;
  private targetVel = new THREE.Vector3();
  private aimHead = false;
  private rollAimHead(): boolean {
    return this.skill >= 0.78 && Math.random() < 0.025 + (this.skill - 0.78) * 0.22;
  }
  private role: "rusher" | "flanker" | "anchor" = "rusher";
  private weapon: WeaponDef;
  get weaponDef(): WeaponDef { return this.weapon; }
  /** flashbang white time left (throwables.ts flashFor, same test as the player's) */
  private blindUntil = -1;
  private offFlash: () => void;

  private host: BotHost;
  readonly team: Team;

  // plain fields (no parameter properties) so Node's type stripping can load this file (scripts/dev/test-anim-states.mjs)
  constructor(host: BotHost, team: Team, id: string, skill = 0.85, nameOverride?: string, headlessWeapon?: WeaponDef) {
    this.host = host;
    this.team = team;
    this.id = id;
    const idNum = Number(id.replace(/\D/g, "")) || 0;
    this.role = (["rusher", "flanker", "anchor"] as const)[idNum % 3];
    this.laneSide = idNum % 2 === 0 ? 1 : -1;
    const { charaId, equip } = proBotCharaFor(id, team);
    if (!headlessWeapon) noteActorEquip(id, equip);
    const netSlot = /^slot(\d+)$/.exec(id); // online: the name follows the slot, so every peer shows the same one
    this.name = nameOverride?.trim()
      ? nameOverride.trim()
      : netSlot ? botNameOfSlot(Number(netSlot[1])) : `${BOT_NAMES[nameIdx++ % BOT_NAMES.length]}`;
    this.skill = skill;
    this.ai = aiRowFor(skill, id);
    this.maxHp = this.hp = this.ai.hp;
    this.weapon = headlessWeapon ?? proBotWeaponFor(id);
    this.weaponName = this.weapon.name;
    this.ammo = this.weapon.mag;

    const { world, R } = host;
    this.restGroundRay = new R.Ray({ x: 0, y: 0, z: 0 }, { x: 0, y: -1, z: 0 });
    this.body = world.createRigidBody(R.RigidBodyDesc.kinematicPositionBased().setTranslation(0, -1000, 0));
    this.collider = world.createCollider(
      R.ColliderDesc.capsule(MovementConfig.capsuleHalfHeightStand, MovementConfig.capsuleRadius).setCollisionGroups(ACTOR_COLLISION_GROUPS),
      this.body
    );
    this.collider.setEnabled(false);
    this.controller = world.createCharacterController(0.02);
    this.controller.setMaxSlopeClimbAngle((MovementConfig.maxSlopeClimbDeg * Math.PI) / 180);
    this.controller.enableAutostep(MovementConfig.maxStepHeight, 0.3, true);
    this.controller.enableSnapToGround(0.3);

    if (!headlessWeapon) {
      this.visual = createCharVisual(team, { itemId: charaId, equip, equipActor: id });
      this.visual.root.visible = false;
      host.scene.add(this.visual.root);
    }
    this.offFlash = onFlashbang((f) => this.onFlash(f));
  }

  /**
   * A flashbang went off: the exe blinds each client's own character (0x633e70); a bot runs that test for itself and,
   * [RECRIADO] (no PB AI reaction traced), sees nothing and holds fire for the white time.
   */
  private onFlash(f: FlashBurst): void {
    if (this.disposed || !this.alive) return;
    const eye = this.eye(new THREE.Vector3());
    const facing = new THREE.Vector3(-Math.sin(this.yawV), 0, -Math.cos(this.yawV));
    const { R, world } = this.host;
    const dur = flashFor(f, eye, facing, (o, d, len) =>
      world.castRay(new R.Ray({ x: o.x, y: o.y, z: o.z }, { x: d.x, y: d.y, z: d.z }), len, true, undefined, WORLD_ONLY_QUERY)?.timeOfImpact ?? null);
    if (dur > 0) this.blindUntil = Math.max(this.blindUntil, this.host.now() + dur);
  }

  /** flashed: nothing is seen */
  blind(now = this.host.now()): boolean { return now < this.blindUntil; }

  // ---- Actor ----
  feet(out: THREE.Vector3): THREE.Vector3 {
    if (this.disposed) return out.copy(this.curFeet);
    const t = this.body.translation();
    return out.set(t.x, t.y - MovementConfig.capsuleHalfHeightStand - MovementConfig.capsuleRadius, t.z);
  }
  aimDir(out = new THREE.Vector3()): THREE.Vector3 {
    const cp = Math.cos(this.pitchV);
    return out.set(-Math.sin(this.yawV) * cp, Math.sin(this.pitchV), -Math.cos(this.yawV) * cp);
  }

  eye(out: THREE.Vector3): THREE.Vector3 {
    this.feet(out);
    out.y += this.crouch ? MovementConfig.eyeHeightCrouch : MovementConfig.eyeHeightStand;
    return out;
  }
  yaw(): number {
    return this.yawV;
  }
  isCrouching(): boolean {
    return this.crouch;
  }
  isNoisy(): boolean {
    return this.alive && (this.firingT > 0 || (!this.crouch && Math.hypot(this.vel.x, this.vel.z) > 2.5));
  }

  private isTargetValid(a: Actor | null): a is Actor {
    return !!a && a.alive && !(a instanceof Bot && a.isDisposed);
  }

  forgetActor(actor: Actor): void {
    if (this.target === actor) {
      this.target = null;
      this.targetVisible = false;
      if (this.state === "combat") this.state = "patrol";
    }
    if (this.objTarget === actor) {
      this.objTarget = null;
    }
  }

  onDamaged(attacker: Actor | null, _dealt: number, _zone: HitZone, hitOrigin?: THREE.Vector3): void {
    if (this.disposed || !this.alive || attacker === this) return;
    if (attacker instanceof Bot && attacker.isDisposed) attacker = null;
    const now = this.host.now();
    this.holding = false;
    this.holdKind = null;
    this.holdAngleUntil = 0;
    this.evadeUntil = Math.max(this.evadeUntil, now + 0.95 + Math.random() * 0.55);
    this.evadeDir = Math.random() < 0.5 ? -1 : 1;
    this.evadeFlipAt = now + 0.18 + Math.random() * 0.16;
    this.perceiveIn = 0;
    this.reaction = Math.min(this.reaction, 0.05 + (1 - this.skill) * 0.10);
    this.burstPause = 0;

    if (this.grounded && now >= this.evadeJumpCooldownUntil && Math.random() < 0.55) {
      this.evadeJumpQueued = true;
      this.evadeJumpCooldownUntil = now + 1.35 + Math.random() * 0.75;
    } else if (this.targetVisible && Math.random() < 0.28) {
      this.dropShotUntil = now + 0.22;
    }

    if (attacker) {
      attacker.feet(this.threatPos);
      this.hasThreatPos = true;
      if (!this.target || !this.targetVisible) {
        this.target = attacker;
        this.lastSeen.copy(this.threatPos);
        this.lastSeenTime = now;
        this.state = "combat";
        this.path = [];
      }
    } else {
      if (hitOrigin) {
        this.threatPos.copy(hitOrigin);
      } else {
        this.feet(_c);
        this.threatPos.set(_c.x + Math.sin(this.yawV) * 10, _c.y, _c.z + Math.cos(this.yawV) * 10);
      }
      this.hasThreatPos = true;
      if (!this.targetVisible) {
        this.yawV += this.evadeDir * (1.85 + Math.random() * 0.65);
      }
    }
    this.strafe = this.evadeDir;
    this.strafeTimer = 0.22 + Math.random() * 0.22;
  }

  spawn(sp: SpawnPoint, protectUntil: number): void {
    if (this.disposed) return;
    const c = sp.feet.y + MovementConfig.capsuleHalfHeightStand + MovementConfig.capsuleRadius + 0.05;
    this.body.setTranslation({ x: sp.feet.x, y: c, z: sp.feet.z }, true);
    this.body.setNextKinematicTranslation({ x: sp.feet.x, y: c, z: sp.feet.z });
    this.collider.setEnabled(true);
    this.prevFeet.set(sp.feet.x, c - MovementConfig.capsuleHalfHeightStand - MovementConfig.capsuleRadius, sp.feet.z);
    this.curFeet.copy(this.prevFeet);
    this.hp = this.maxHp;
    this.armor = 100;
    this.helmetLost = false;
    this.alive = true;
    this.invulnUntil = protectUntil;
    this.yawV = sp.yaw;
    this.pitchV = 0;
    this.crouch = false;
    this.vel.set(0, 0, 0);
    this.grounded = false;
    this.state = "patrol";
    this.objective = null;
    this.direct = null;
    this.holding = false;
    this.holdKind = null;
    this.path = [];
    this.pathSearchAfter = 0;
    this.target = null;
    this.targetVisible = false;
    this.ammo = this.weapon.mag;
    this.reloadLeft = 0;
    this.stuckCount = 0;
    this.zoom = false;
    this.reaction = this.ai.pre;
    this.burstT = 0;
    this.burstPause = 0;
    this.claimedGoalNode = -1;
    this.claimedMidNode = -1;
    this.holdAngleUntil = 0;
    this.flankWaypointPending = this.role === "flanker";
    this.coverTarget = null;
    this.coverCheckAfter = 0;
    this.evadeUntil = 0;
    this.evadeFlipAt = 0;
    this.evadeJumpCooldownUntil = 0;
    this.evadeJumpQueued = false;
    this.dropShotUntil = 0;
    this.hasThreatPos = false;
    this.lastAimTargetId = "";
    this.lastAimTime = -1;
    this.targetVel.set(0, 0, 0);
    // Slight role-based rollout stagger prevents 8 bots clumping in spawn doorways simultaneously.
    const stagger = this.role === "rusher" ? Math.random() * 0.16 : this.role === "flanker" ? 0.25 + Math.random() * 0.3 : 0.55 + Math.random() * 0.4;
    this.rolloutUntil = this.host.now() + stagger;
    if (this.visual) {
      this.visual.root.visible = true;
      this.visual.respawn();
      this.visual.setWeapon(this.weapon.id);
      void bindWeaponAnim(this.visual.anim, this.weapon.id, undefined, this.visual.animSkel);
      this.syncVisual(0);
    }
  }

  /** Host change: the bot goes on from the last replicated state of the old host (position, aim, hp) instead of a fresh spawn. */
  resumeAt(feet: THREE.Vector3, yaw: number, hp: number): void {
    this.spawn({ name: "resume", feet, yaw, team: this.team }, 0);
    this.hp = Math.max(1, Math.min(this.maxHp, hp));
  }

  /** What the match host replicates of this bot: the same PlayerState a player sends (net/battle.ts packs it into a slot record). */
  netState(): PlayerState {
    this.feet(_c);
    const speed = Math.hypot(this.vel.x, this.vel.z);
    const moving = this.alive && speed > 0.15;
    const torsoAction: PlayerState["torsoAction"] = this.alive && this.holding && this.holdKind ? this.holdKind : this.firingT > 0 ? "fire" : this.reloadLeft > 0 ? "reload" : this.zoom ? "zoom" : "idle";
    return {
      id: this.id, name: this.name, team: this.team, pos: [_c.x, _c.y, _c.z], vel: [this.vel.x, this.vel.y, this.vel.z], yaw: this.yawV, pitch: this.pitchV,
      crouch: this.crouch, alive: this.alive, hp: this.alive ? this.hp : 0, weapon: this.weapon.name, weaponSlot: 0, // no weaponId: the net layer looks the item id up by name (battle.ts WEAPON_IDS)
      firing: this.firingT > 0, torsoAction, moving, running: moving && speed > 3.5, airborne: this.alive && !this.grounded,
      zoomType: this.zoom ? 2 : 0, bot: true, t: performance.now(),
    };
  }

  kill(): void {
    if (this.disposed) return;
    this.alive = false;
    this.collider.setEnabled(false);
    this.vel.set(0, 0, 0);
  }

  hide(): void {
    if (this.visual) this.visual.root.visible = false;
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.alive = false;
    this.target = null;
    this.objTarget = null;
    this.targetVisible = false;
    this.offFlash();
    this.visual?.dispose();
    this.host.world.removeCharacterController(this.controller);
    this.host.world.removeRigidBody(this.body);
  }

  // ---- AI ----
  /** new Bomb Mission goal (null = patrol): the path is recomputed when it moves */
  setObjective(p: THREE.Vector3 | null): void {
    if (!p) { if (this.objective) { this.objective = null; this.path = []; } return; }
    if (!this.objective || this.objective.distanceTo(p) > 0.5) { this.objective = (this.objective ?? new THREE.Vector3()).copy(p); this.path = []; }
  }

  update(dt: number): void {
    if (this.disposed) return;
    const now = this.host.now();
    if (this.target && !this.isTargetValid(this.target)) {
      this.target = null;
      this.targetVisible = false;
      if (this.state === "combat") this.state = "patrol";
    }
    if (this.objTarget && !this.isTargetValid(this.objTarget)) {
      this.objTarget = null;
    }
    if (!this.alive) {
      this.driveVisual(dt, this.feet(_c));
      return;
    }
    if (!this.host.canAct()) {
      this.stepPhysics(dt, 0, 0, 0);
      this.syncVisual(dt);
      return;
    }

    this.perceiveIn -= dt;
    if (this.perceiveIn <= 0 && perceptionsLeft > 0) {
      perceptionsLeft--;
      const inFight = this.state === "combat" || now < this.evadeUntil;
      this.perceiveIn = inFight ? 0.09 + Math.random() * 0.05 : 0.16 + Math.random() * 0.07;
      const t = performance.now();
      this.perceive(now);
      botPerf().perceive += performance.now() - t;
    }

    let wishX = 0, wishZ = 0;
    const me = this.feet(_a);
    this.firingT = Math.max(0, this.firingT - dt);

    if (this.state === "combat" && this.isTargetValid(this.target)) {
      this.holdAngleUntil = 0;
      const tp = this.target.feet(_b);
      const dist = Math.hypot(tp.x - me.x, tp.z - me.z);
      this.aimAt(dt, now);
      const isSniper = this.weapon.fireDelay >= 0.65 || /Cheytac|L115|Tactilite|AWP|Dragunov/i.test(this.weapon.name);
      const isClose = !isSniper && (this.weapon.range <= 65 || /M1887|SPAS|Kriss|OA-93|P90/i.test(this.weapon.name));
      this.strafeTimer -= dt;
      if (this.strafeTimer <= 0) {
        this.strafeTimer = isClose ? 0.26 + Math.random() * 0.36 : 0.34 + Math.random() * 0.48;
        this.strafe = Math.random() < 0.5 ? -1 : 1;
        // Brief counter-strafe stop at medium range when healthy or taking sniper shot.
        if (dist >= 15 && this.hp >= this.maxHp * 0.55 && Math.random() < 0.14 + this.skill * 0.12) this.strafe = 0;
      }
      this.crouchTimer -= dt;
      if (now < this.dropShotUntil) {
        this.crouch = true;
      } else if (now < this.evadeUntil || this.reloadLeft > 0 || this.hp < this.maxHp * 0.45) {
        this.crouch = false;
      } else if (this.crouchTimer <= 0) {
        this.crouchTimer = 0.65 + Math.random() * 1.1;
        if (isSniper) this.crouch = dist > 16 && this.fireCd <= 0.15 && Math.random() < 0.55;
        else this.crouch = dist > 10 && !isClose && Math.random() < 0.28;
      }
      const fx = -Math.sin(this.yawV), fz = -Math.cos(this.yawV);
      if (this.reloadLeft > 0 || (this.hp < this.maxHp * 0.35 && dist > 6)) {
        // Tactical cover-seeking: pick a nav neighbor that breaks enemy LOS or cuts laterally instead of backing straight up in the open.
        if (now >= this.coverCheckAfter) {
          this.coverCheckAfter = now + 0.55;
          this.coverTarget = this.findCoverPoint(me, tp);
        }
        if (this.coverTarget && Math.hypot(this.coverTarget.x - me.x, this.coverTarget.z - me.z) > 0.8) {
          wishX = this.coverTarget.x - me.x;
          wishZ = this.coverTarget.z - me.z;
        } else {
          wishX = -fz * this.strafe * 0.85 - fx * 0.9;
          wishZ = fx * this.strafe * 0.85 - fz * 0.9;
        }
      } else if (isSniper && this.fireCd > 0.28) {
        // Re-peek / dodge laterally during bolt cycle.
        wishX = -fz * this.strafe * 1.15 - fx * 0.4;
        wishZ = fx * this.strafe * 1.15 - fz * 0.4;
      } else {
        this.coverTarget = null;
        wishX = -fz * this.strafe;
        wishZ = fx * this.strafe;
        if (isSniper) {
          if (dist > 44) { wishX += fx; wishZ += fz; }
          else if (dist < 14) { wishX -= fx; wishZ -= fz; }
        } else if (isClose) {
          if (dist > 12) { wishX += fx * 1.1; wishZ += fz * 1.1; }
          else if (dist < 3.5) { wishX -= fx * 0.8; wishZ -= fz * 0.8; }
        } else {
          if (dist > 25) { wishX += fx; wishZ += fz; }
          else if (dist < 6.5) { wishX -= fx; wishZ -= fz; }
        }
      }
      // [RECRIADO] bots aim down sights at range (the PB AI bots' zoom rule is not decoded)
      this.zoom = (isSniper ? dist > 10 : dist > 18) && this.reloadLeft <= 0;
      this.fireLogic(dt, dist);
    } else {
      this.zoom = false;
      this.coverTarget = null;
      if (this.state === "investigate" && now - this.lastSeenTime > 7) this.state = "patrol";
      if (this.state === "patrol" && !this.objective && now < this.holdAngleUntil && !this.holding) {
        // Anchor angle hold: crouch/watch sightline calmly for 2-4s before rotating.
        this.crouch = true;
        this.yawV += angleDiff(this.yawV, this.holdAngleYaw) * Math.min(1, dt * 6);
        this.pitchV *= 1 - Math.min(1, dt * 5);
      } else {
        this.crouch = false;
        const holdingSpawn = now < this.rolloutUntil && this.state === "patrol";
        const wp = this.holding || holdingSpawn ? null : this.nextWaypoint(me, now, dt);
        if (wp) {
          wishX = wp.x - me.x;
          wishZ = wp.z - me.z;
          const lookNode = this.pathIdx + 2 < this.path.length ? this.path[this.pathIdx + 2] : -1;
          const lookDx = lookNode >= 0 && this.host.nav ? this.host.nav.px[lookNode] - me.x : wishX;
          const lookDz = lookNode >= 0 && this.host.nav ? this.host.nav.pz[lookNode] - me.z : wishZ;
          const want = Math.hypot(lookDx, lookDz) > 0.4 ? yawTo(lookDx, lookDz) : yawTo(wishX, wishZ);
          this.yawV += angleDiff(this.yawV, want) * Math.min(1, dt * 8);
          this.pitchV *= 1 - Math.min(1, dt * 4);
        }
      }
      this.reloadTick(dt);
      if (this.ammo < this.weapon.mag * 0.55 && this.reloadLeft <= 0 && this.state === "patrol") this.startReload();
      this.detectStuck(dt, me);
    }

    // Active reactive hit-evasion: zig-zag sprint, wall-aware direction flips, and PB jump-strafe under fire.
    if (now < this.evadeUntil) {
      if (now >= this.evadeFlipAt) {
        this.evadeDir = this.evadeDir === 1 ? -1 : 1;
        this.evadeFlipAt = now + 0.18 + Math.random() * 0.18;
        this.strafe = this.evadeDir;
      }
      if (now >= this.dropShotUntil) this.crouch = false;
      if (this.evadeJumpQueued) {
        this.evadeJumpQueued = false;
        if (this.grounded) {
          this.vel.y = Math.sqrt(2 * MovementConfig.gravity * MovementConfig.jumpHeight);
          this.grounded = false;
        }
      }
      let toTx = 0, toTz = 0;
      if (this.isTargetValid(this.target)) {
        this.target.feet(_b);
        toTx = _b.x - me.x;
        toTz = _b.z - me.z;
      } else if (this.hasThreatPos) {
        toTx = this.threatPos.x - me.x;
        toTz = this.threatPos.z - me.z;
      } else {
        toTx = -Math.sin(this.yawV);
        toTz = -Math.cos(this.yawV);
      }
      const dT = Math.max(0.1, Math.hypot(toTx, toTz));
      const uxT = toTx / dT, uzT = toTz / dT;
      let rx = -uzT * this.evadeDir, rz = uxT * this.evadeDir;
      if (now >= this.evadeRayAfter) {
        this.evadeRayAfter = now + 0.14;
        const evadeRay = (_losRay ??= new this.host.R.Ray({ x: 0, y: 0, z: 0 }, { x: 0, y: 0, z: 1 }));
        evadeRay.origin.x = me.x; evadeRay.origin.y = me.y + 0.9; evadeRay.origin.z = me.z;
        evadeRay.dir.x = rx; evadeRay.dir.y = 0; evadeRay.dir.z = rz;
        if (this.host.world.castRay(evadeRay, 1.35, true, undefined, WORLD_ONLY_QUERY)) {
          this.evadeDir = this.evadeDir === 1 ? -1 : 1;
          this.strafe = this.evadeDir;
          rx = -rx;
          rz = -rz;
        }
      }
      if (!this.coverTarget && this.reloadLeft <= 0) {
        wishX = rx * 1.35 - uxT * 0.25;
        wishZ = rz * 1.35 - uzT * 0.25;
      } else {
        wishX += rx * 0.85;
        wishZ += rz * 0.85;
      }
    }

    // Squad boid separation + crossfire line discipline: prevent bots from clumping into a single-file train.
    if (!this.holding) {
      let sepX = 0, sepZ = 0;
      const fx = -Math.sin(this.yawV), fz = -Math.cos(this.yawV);
      for (const a of this.host.actors()) {
        if (a === this || !a.alive || a.team !== this.team) continue;
        const ap = a.feet(_b);
        const adx = me.x - ap.x, ady = me.y - ap.y, adz = me.z - ap.z;
        if (Math.abs(ady) > 2.0) continue;
        const d = Math.hypot(adx, adz);
        if (d > 0.05 && d < 2.65) {
          const push = ((2.65 - d) / 2.65) * 1.75;
          sepX += (adx / d) * push;
          sepZ += (adz / d) * push;
        }
        // If teammate right ahead is actively shooting, sidestep into a wide crossfire angle.
        if (d > 0.2 && d < 3.4 && "inCombat" in a && (a as Bot).inCombat && ((-adx * fx - adz * fz) / d) > 0.55) {
          sepX += -fz * this.laneSide * 1.3;
          sepZ += fx * this.laneSide * 1.3;
        }
      }
      if (sepX !== 0 || sepZ !== 0) {
        const wLen = Math.hypot(wishX, wishZ);
        if (wLen > 0.01) {
          wishX = (wishX / wLen) + sepX;
          wishZ = (wishZ / wLen) + sepZ;
        }
      }
    }

    if (this.state === "combat" && this.isTargetValid(this.target) && this.targetVisible && now >= this.evadeUntil && this.reloadLeft <= 0) {
      const isSniper = this.weapon.fireDelay >= 0.65 || /Cheytac|L115|Tactilite|AWP|Dragunov/i.test(this.weapon.name);
      const dTarget = me.distanceTo(this.target.feet(_b));
      if ((isSniper && this.fireCd <= 0.18) || (dTarget > 15 && this.firingT > 0 && this.skill >= 0.8)) {
        wishX *= 0.3;
        wishZ *= 0.3;
      }
    }

    const wl = Math.hypot(wishX, wishZ);
    const ux = wl > 0 ? wishX / wl : 0, uz = wl > 0 ? wishZ / wl : 0;
    // wish direction in the actor frame (x right, z forward) -> PB direction type and speed
    const fwdX = -Math.sin(this.yawV), fwdZ = -Math.cos(this.yawV);
    const localZ = ux * fwdX + uz * fwdZ, localX = ux * -fwdZ + uz * fwdX;
    const speed = pbBotSpeed(localX, localZ, { crouch: this.crouch, zoom: this.zoom, firing: this.firingT > 0 });
    const P = botPerf(), t0 = performance.now();
    this.stepPhysics(dt, ux, uz, speed);
    const t1 = performance.now();
    this.syncVisual(dt);
    P.move += t1 - t0;
    P.visual += performance.now() - t1;
  }

  private perceive(now: number): void {
    const eye = this.eye(_eye);
    const fx = -Math.sin(this.yawV), fz = -Math.cos(this.yawV);
    let best: Actor | null = null;
    let bestD = Infinity;
    let heard: Actor | null = null;
    let heardD = Infinity;
    const blind = this.blind(now);
    for (const a of this.host.actors()) {
      if (blind) break;
      if (a === this || !a.alive || a.team === this.team) continue;
      const p = chestPoint(a, _c);
      const dx = p.x - eye.x, dy = p.y - eye.y, dz = p.z - eye.z;
      const d = Math.hypot(dx, dy, dz);
      if (d > 90) continue;
      const facing = (dx * fx + dz * fz) / Math.max(1e-3, Math.hypot(dx, dz));
      const known = a === this.target && now - this.lastSeenTime < 3;
      // AICharacter SeeSight_Angle = cos of the view half-angle (-1 = all around), SeeSight_Range = sees anyone closer;
      // CGameCharaInputControlAI::FindTarget 0x97cd50 tests dot > [+0x40] or dist < [+0x44], then a world ray
      if ((facing > this.ai.ang || d < this.ai.rng || known) && d < bestD && this.los(eye, p, d)) {
        best = a;
        bestD = d;
      } else if (a.isNoisy?.() && d < 36 && d < heardD) {
        heard = a;
        heardD = d;
      }
    }
    // Destroy mode: no player in sight, so an enemy objective in front of the bot is the target (no sight ray: the bullet decides)
    if (!best && this.isTargetValid(this.objTarget) && !blind) {
      const p = chestPoint(this.objTarget, _c);
      const d = Math.hypot(p.x - eye.x, p.y - eye.y, p.z - eye.z);
      if (d <= OBJECTIVE_RANGE && (fx * (p.x - eye.x) + fz * (p.z - eye.z)) / Math.max(1e-3, Math.hypot(p.x - eye.x, p.z - eye.z)) > this.ai.ang) best = this.objTarget;
    }
    if (best) {
      if (!this.targetVisible || best !== this.target) {
        this.reaction = Math.max(0.09, this.ai.pre * (0.85 - this.skill * 0.55));
        this.aimHead = this.rollAimHead();
      }
      this.target = best;
      this.targetVisible = true;
      best.feet(this.lastSeen);
      this.lastSeenTime = now;
      this.state = "combat";
    } else {
      this.targetVisible = false;
      if (this.target && !this.isTargetValid(this.target)) this.target = null;
      if (this.state === "combat") {
        this.state = "investigate";
        this.path = [];
      }
      if (heard && this.state === "patrol") {
        heard.feet(this.lastSeen);
        this.lastSeenTime = now;
        this.state = "investigate";
        this.path = [];
      }
    }
  }

  private los(from: THREE.Vector3, to: THREE.Vector3, dist: number): boolean {
    const { R, world } = this.host;
    const ray = (_losRay ??= new R.Ray({ x: 0, y: 0, z: 0 }, { x: 0, y: 0, z: 1 }));
    ray.origin.x = from.x; ray.origin.y = from.y; ray.origin.z = from.z;
    ray.dir.x = (to.x - from.x) / dist; ray.dir.y = (to.y - from.y) / dist; ray.dir.z = (to.z - from.z) / dist;
    // a smoke cloud blocks the sight line like a wall (throwables.ts smokeField: the live Exp_Sm_01 particles)
    return !world.castRay(ray, dist - 0.1, true, undefined, WORLD_ONLY_QUERY) && !smokeField.blocks(from, to);
  }

  private aimAt(dt: number, now: number): void {
    if (!this.isTargetValid(this.target)) return;
    const eye = this.eye(_c);
    const feetNow = this.target.feet(_a);
    if (this.lastAimTargetId === this.target.id && this.lastAimTime > 0) {
      const span = now - this.lastAimTime;
      if (span > 0.002 && span < 0.35) {
        const vx = (feetNow.x - this.lastAimPos.x) / span;
        const vy = (feetNow.y - this.lastAimPos.y) / span;
        const vz = (feetNow.z - this.lastAimPos.z) / span;
        if (Math.hypot(vx, vz) <= 10.5) {
          this.targetVel.lerp(_dir.set(vx, vy, vz), 0.45);
        }
      } else if (span >= 0.35) {
        this.targetVel.set(0, 0, 0);
      }
    } else {
      this.targetVel.set(0, 0, 0);
    }
    this.lastAimTargetId = this.target.id;
    this.lastAimPos.copy(feetNow);
    this.lastAimTime = now;

    const p = this.aimHead ? headPoint(this.target, _b) : chestPoint(this.target, _b);
    if (!this.aimHead) p.y -= this.target.isCrouching() ? 0.06 : 0.12;
    const dist = Math.hypot(p.x - eye.x, p.z - eye.z);
    const leadT = Math.min(0.11, Math.max(0.012, dist / 95)) * this.skill;
    p.x += this.targetVel.x * leadT;
    p.y += this.targetVel.y * leadT * 0.45;
    p.z += this.targetVel.z * leadT;
    // Slight residual sway (minimal for Pro/Expert skill).
    const sway = 0.015 + (1 - this.skill) * 0.14;
    p.x += Math.sin(now * 1.7 + this.skill * 10) * sway;
    p.y += Math.sin(now * 2.3) * sway * 0.5;
    const dx = p.x - eye.x, dy = p.y - eye.y, dz = p.z - eye.z;
    const wantYaw = yawTo(dx, dz);
    const wantPitch = Math.atan2(dy, Math.hypot(dx, dz));
    const turnBoost = now < this.evadeUntil ? 1.85 : 1;
    const turn = (6.5 + this.skill * 9.5) * turnBoost * dt;
    const dyaw = angleDiff(this.yawV, wantYaw);
    this.yawV += Math.sign(dyaw) * Math.min(Math.abs(dyaw), turn * Math.max(0.35, Math.abs(dyaw)) * 2);
    this.pitchV += (wantPitch - this.pitchV) * Math.min(1, dt * (9.0 + this.skill * 9.5));
  }

  /** Character model root (for charModel.getBoneHitboxes). */
  /** the helmet on the head (world transform + model to copy) for the HELMET PROTECTION drop */
  helmetSource() {
    return this.visual?.helmetSource() ?? null;
  }
  /** Flinch on a bullet hit (DamageFrontLeftA / DamageBackA). Only seen in observer mode — the bot's 3PV model is
   *  hidden while it is a live opponent (bots.ts respawn/spawn hide it) — but it is driven so the death/kill cam
   *  does not show a mannequin that never reacts. */
  noteHit(h: DeathHit): void {
    this.visual?.noteHit(h);
  }
  playHurt(shotDir?: THREE.Vector3): void {
    this.visual?.hurt(shotDir);
  }
  /** Muzzle(s) of the last shot on the 3rd-person model: the firing hand, or both guns for a DualSMG. */
  muzzles(): THREE.Vector3[] {
    const v = this.visual;
    if (!v) return [this.eye(new THREE.Vector3())];
    return v.dualMode === "both" ? [v.muzzleWorld(new THREE.Vector3(), false), v.muzzleWorld(new THREE.Vector3(), true)] : [v.muzzleWorld()];
  }
  get visualRoot(): THREE.Object3D | undefined {
    return this.visual?.root;
  }

  private fireSeq = 0;
  private reloadSeq = 0;
  obsState(): ObsState {
    return { speed: Math.hypot(this.vel.x, this.vel.z), grounded: this.grounded, aiming: this.zoom, fireSeq: this.fireSeq, reloadSeq: this.reloadSeq, reloadSecs: BOT_PEF.reloadTime };
  }

  private startReload(): void {
    this.reloadSeq++;
    this.reloadLeft = BOT_PEF.reloadTime;
    this.zoom = false;
    this.visual?.reload(BOT_PEF.reloadTime);
  }

  private reloadTick(dt: number): boolean {
    if (this.reloadLeft > 0) {
      this.reloadLeft -= dt;
      if (this.reloadLeft <= 0) this.ammo = this.weapon.mag;
      return true;
    }
    return false;
  }

  private fireLogic(dt: number, dist: number): void {
    this.fireCd -= dt;
    this.reaction -= dt;
    if (this.reloadTick(dt)) return;
    if (!this.targetVisible || this.reaction > 0 || !this.isTargetValid(this.target) || this.blind()) return;
    // a spawn-protected target takes no damage: hold fire until its protection is over
    if (this.host.now() < this.target.invulnUntil) return;
    if (this.burstPause > 0) {
      this.burstPause -= dt;
      return;
    }
    // AICharacter AttackTime = how long a burst lasts; AttackTime_Total = the whole cycle, so the rest is Total - AttackTime
    if (this.burstT > 0) {
      this.burstT -= dt;
      if (this.burstT <= 0) {
        this.burstPause = Math.min(0.65, Math.max(0.10, (this.ai.tot - this.ai.atk) * (0.75 - this.skill * 0.45)));
        return;
      }
    }
    if (this.fireCd > 0) return;
    const eye = this.eye(_eye);
    const aimPt = this.aimHead ? headPoint(this.target, _b) : chestPoint(this.target, _b);
    const aimErr = Math.abs(angleDiff(this.yawV, yawTo(aimPt.x - eye.x, aimPt.z - eye.z)));
    if (aimErr > 0.14) return;
    const flat = Math.hypot(aimPt.x - eye.x, aimPt.z - eye.z);
    if (Math.abs(this.pitchV - Math.atan2(aimPt.y - eye.y, flat)) > 0.09) return;

    if (this.burstT <= 0) {
      this.burstT = Math.max(this.ai.atk, 0.35 + this.skill * 0.45);
      this.aimHead = this.rollAimHead();
    }
    this.invulnUntil = Math.min(this.invulnUntil, this.host.now()); // firing drops spawn protection (same rule as the player)
    this.fireCd = this.weapon.fireDelay;
    this.firingT = Math.max(this.fireCd, 0.15);
    this.ammo--;
    if (this.ammo <= 0) this.startReload();

    const cp = Math.cos(this.pitchV);
    const dir = _dir.set(-Math.sin(this.yawV) * cp, Math.sin(this.pitchV), -Math.cos(this.yawV) * cp);
    this.fireSeq++;
    this.visual?.fire(); // first: a dual-wield visual picks the firing hand, botFire traces from its muzzle
    const tF = performance.now();
    const isSniper = this.weapon.range >= 180 && !this.weapon.auto;
    const isShotgun = (this.weapon.pellets ?? 1) > 1;
    const airPenalty = this.grounded ? 0 : isSniper ? 1.4 : 0.4;
    const effDev = isSniper
      ? Math.max(0.24, 1.45 - this.skill * 1.15 + airPenalty)
      : isShotgun
        ? Math.max(0.85, 2.0 - this.skill * 1.15 + airPenalty)
        : Math.max(0.85, Math.min(5.5, this.ai.dev * Math.max(0.32, 1.28 - 0.45 * this.skill) + airPenalty));
    this.host.botFire(this, this.weapon, eye, spreadDir(dir, effDev, _spread));
    botPerf().fire += performance.now() - tF;
  }

  private findCoverPoint(me: THREE.Vector3, threatFeet: THREE.Vector3): THREE.Vector3 | null {
    const nav = this.host.nav;
    if (!nav) return null;
    const cur = nav.nearest(me, 2);
    if (cur < 0) return null;
    const threatEye = _coverPos.set(threatFeet.x, threatFeet.y + 1.5, threatFeet.z);
    let bestNode = -1;
    let bestScore = -Infinity;
    const nbs = nav.adj[cur];
    const check = (idx: number) => {
      const nx = nav.px[idx], ny = nav.py[idx], nz = nav.pz[idx];
      const dMove = Math.hypot(nx - me.x, nz - me.z);
      if (dMove < 0.8) return;
      _c.set(nx, ny + 1.15, nz);
      const dThreat = _c.distanceTo(threatEye);
      if (dThreat < 2.5) return;
      const hidden = !this.los(_c, threatEye, dThreat) ? 20 : 0;
      const score = hidden + Math.min(10, dThreat * 0.35) - dMove * 0.4;
      if (score > bestScore) { bestScore = score; bestNode = idx; }
    };
    for (const a of nbs) {
      check(a);
      for (const b of nav.adj[a]) check(b);
    }
    if (bestNode < 0) return null;
    return new THREE.Vector3(nav.px[bestNode], nav.py[bestNode], nav.pz[bestNode]);
  }

  private pickGoal(me: THREE.Vector3): number {
    const nav = this.host.nav;
    if (!nav) return -1;
    if (this.state === "investigate") {
      // Flankers try to approach gunfights from an angled offset rather than walking straight at the shooter.
      if (this.role === "flanker") {
        const dx = this.lastSeen.x - me.x, dz = this.lastSeen.z - me.z;
        const len = Math.max(1, Math.hypot(dx, dz));
        if (len > 10) {
          _c.set(this.lastSeen.x + (-dz / len) * this.laneSide * 10, this.lastSeen.y, this.lastSeen.z + (dx / len) * this.laneSide * 10);
          const off = nav.nearest(_c, 5);
          if (off >= 0) return off;
        }
      }
      return nav.nearest(this.lastSeen, 3);
    }
    if (this.objective) return nav.nearest(this.objective, 3);

    const spawns = this.host.enemySpawns(this.team);
    const enemy = spawns.length ? spawns[Math.floor(Math.random() * spawns.length)].feet : null;

    // 1. Flanker: swing wide left or right perpendicular to spawn-to-spawn axis before collapsing behind enemies.
    if (this.role === "flanker" && enemy) {
      const dx = enemy.x - me.x, dz = enemy.z - me.z;
      const span = Math.max(1, Math.hypot(dx, dz));
      const rx = -dz / span, rz = dx / span;
      if (this.flankWaypointPending && span > 18) {
        this.flankWaypointPending = false;
        const lat = (14 + Math.random() * 14) * this.laneSide;
        const t = 0.38 + Math.random() * 0.24;
        _c.set(me.x + dx * t + rx * lat, (me.y + enemy.y) * 0.5, me.z + dz * t + rz * lat);
        const sideNode = nav.nearest(_c, 7);
        if (sideNode >= 0) return sideNode;
      }
      if (Math.random() < 0.6) {
        const lat = (8 + Math.random() * 12) * this.laneSide;
        _c.set(enemy.x + rx * lat, enemy.y, enemy.z + rz * lat);
        const flankEnd = nav.nearest(_c, 6);
        if (flankEnd >= 0) return flankEnd;
      }
    }

    // 2. Anchor: advance to strong mid-map sightlines (35%-58% toward enemy) and later hold the angle crouched.
    if (this.role === "anchor" && enemy) {
      const dx = enemy.x - me.x, dz = enemy.z - me.z;
      const span = Math.max(1, Math.hypot(dx, dz));
      const rx = -dz / span, rz = dx / span;
      const t = 0.34 + Math.random() * 0.24;
      const lat = (4 + Math.random() * 10) * this.laneSide;
      _c.set(me.x + dx * t + rx * lat, (me.y + enemy.y) * 0.5, me.z + dz * t + rz * lat);
      const midNode = nav.nearest(_c, 6);
      if (midNode >= 0) return midNode;
    }

    // 3. Rusher / general pressure: pick distinct enemy spawns or lateral offset nodes rather than converging blindly on one node.
    if (enemy && Math.random() < (this.role === "rusher" ? 0.58 : 0.36)) {
      const dx = enemy.x - me.x, dz = enemy.z - me.z;
      const span = Math.max(1, Math.hypot(dx, dz));
      const rx = -dz / span, rz = dx / span;
      const lat = (Math.random() * 12 - 6);
      _c.set(enemy.x + rx * lat, enemy.y, enemy.z + rz * lat);
      const gNode = nav.nearest(_c, 5);
      if (gNode >= 0) return gNode;
      return nav.nearest(enemy, 3);
    }

    for (let i = 0; i < 8; i++) {
      const n = nav.randomNode();
      const dist = n >= 0 ? nav.pos(n, _c).distanceTo(me) : 0;
      if (dist > 16) return n;
    }
    return nav.randomNode();
  }

  private collectAllyLaneClaims(me: THREE.Vector3): readonly number[] | undefined {
    const nav = this.host.nav;
    if (!nav) return undefined;
    _avoidScratch.length = 0;
    for (const a of this.host.actors()) {
      if (a === this || !a.alive || a.team !== this.team) continue;
      if (a instanceof Bot) {
        if (a.claimedMidNode >= 0) _avoidScratch.push(a.claimedMidNode);
        if (a.claimedGoalNode >= 0 && _avoidScratch.length < 14) _avoidScratch.push(a.claimedGoalNode);
      }
      const n = nav.nearest(a.feet(_b), 1);
      if (n >= 0 && _avoidScratch.length < 16 && me.distanceToSquared(_b) < 900) _avoidScratch.push(n);
    }
    return _avoidScratch.length ? _avoidScratch : undefined;
  }

  private nextWaypoint(me: THREE.Vector3, now: number, dt: number): THREE.Vector3 | null {
    const nav = this.host.nav;
    if (!nav) {
      // No graph (test level): wander toward last-seen or enemy spawn directly.
      const sp = this.host.enemySpawns(this.team)[0];
      return this.state === "investigate" ? this.lastSeen : sp ? sp.feet : null;
    }
    // at the objective: nothing left to walk (Game starts the hold)
    if (this.objective && this.state !== "investigate" && Math.hypot(this.objective.x - me.x, this.objective.z - me.z) < 1.0) return null;
    this.repathIn -= dt;
    if (!this.path.length && this.direct && this.repathIn > 0) return this.direct;
    const needsPath = this.pathIdx >= this.path.length || this.repathIn <= 0;
    if (needsPath && now >= this.pathSearchAfter && pathSearchesLeft > 0) {
      pathSearchesLeft--;
      // A bot that immediately consumes a short route must let other bots search.
      this.pathSearchAfter = now + 0.33;
      this.repathIn = this.state === "investigate" ? 2.5 : this.objective ? 3.2 : 6.0;
      // a spawn can sit farther than 3 cells from every node (or in a piece the graph does not link): look wider before giving up
      let start = nav.nearest(me, 3);
      if (start < 0) start = nav.nearest(me, 10);
      const goal = this.pickGoal(me);
      const avoid = this.objective ? undefined : this.collectAllyLaneClaims(me);
      this.path = (avoid ? nav.path(start, goal, avoid, 64, 14) : null) ?? nav.path(start, goal) ?? [];
      this.pathIdx = 0;
      this.claimedGoalNode = goal;
      this.claimedMidNode = this.path.length > 3 ? this.path[Math.floor(this.path.length / 2)] : goal;
      if (!this.path.length) {
        // no route: retry in 1.5 s (not every frame: the failed A* walks the whole graph) and head straight for the goal meanwhile,
        // instead of standing at the spawn for good
        this.repathIn = 1.5;
        if (!this.navWarned) { this.navWarned = true; console.warn(`[bot] ${this.id} (team ${this.team}) has no route: start node ${start}, goal node ${goal}`); }
        this.direct = goal >= 0 ? nav.pos(goal, new THREE.Vector3()) : this.objective ? this.objective.clone() : this.host.enemySpawns(this.team)[0]?.feet.clone() ?? null;
        return this.direct;
      }
      this.direct = null;
    }
    if (this.pathIdx >= this.path.length) return this.direct;
    const wp = nav.pos(this.path[this.pathIdx], _waypoint);
    if (Math.hypot(wp.x - me.x, wp.z - me.z) < 0.7 && Math.abs(wp.y - me.y) < 1.4) {
      this.pathIdx++;
      if (this.pathIdx >= this.path.length) {
        if (this.state === "investigate") this.lastSeenTime = now - 5; // looked around, give up soon
        else if (this.state === "patrol" && !this.objective && (this.role === "anchor" || Math.random() < 0.35)) {
          // Hold tactical angle toward nearest enemy spawn when reaching an anchor/mid node.
          const sp = this.host.enemySpawns(this.team)[0];
          this.holdAngleYaw = sp ? yawTo(sp.feet.x - me.x, sp.feet.z - me.z) : this.yawV;
          this.holdAngleUntil = now + (this.role === "anchor" ? 2.2 + Math.random() * 1.8 : 1.0 + Math.random() * 1.0);
        }
        return null;
      }
      nav.pos(this.path[this.pathIdx], wp);
    }
    // Skip ahead when the node after is directly reachable (light string pulling).
    if (this.pathIdx + 1 < this.path.length) {
      const nxt = nav.pos(this.path[this.pathIdx + 1], _c);
      if (Math.abs(nxt.y - me.y) < 0.3 && Math.hypot(nxt.x - me.x, nxt.z - me.z) < 2.2) {
        this.pathIdx++;
        wp.copy(nxt);
      }
    }
    return wp;
  }

  private detectStuck(dt: number, me: THREE.Vector3): void {
    this.stuckCheck -= dt;
    if (this.stuckCheck > 0) return;
    this.stuckCheck = 1.2;
    if (me.distanceTo(this.stuckPos) < 0.4 && this.path.length) {
      this.stuckCount++;
      if (this.grounded) this.vel.y = 6; // hop over the lip
      if (this.stuckCount >= 2) {
        this.path = [];
        this.stuckCount = 0;
      }
    } else {
      this.stuckCount = 0;
    }
    this.stuckPos.copy(me);
  }

  /**
   * NOT ORIGINAL: the KCC runs at BOT_PHYS_HZ with a fixed step (staggered per bot by the
   * accumulator phase) instead of every render frame; the visual interpolates between the last two steps. AI / LOS / fire
   * keep running every frame. Speed per second is unchanged (velocity and gravity integrate with the step dt).
   */
  private stepPhysics(dt: number, wx: number, wz: number, speed: number): void {
    this.physAcc += dt;
    const n = Math.min(BOT_PHYS_MAX_STEPS, Math.floor(this.physAcc / BOT_PHYS_DT));
    if (n > 0) {
      this.physAcc = Math.min(this.physAcc - n * BOT_PHYS_DT, BOT_PHYS_DT); // a long hitch drops the rest instead of bursting
      this.prevFeet.copy(this.curFeet);
      if (speed === 0 && this.grounded && this.vel.lengthSq() === 0 && this.hasFlatSupport()) return;
      this.move(n * BOT_PHYS_DT, wx, wz, speed);
    }
  }

  private hasFlatSupport(): boolean {
    const ray = this.restGroundRay;
    ray.origin.x = this.curFeet.x;
    ray.origin.y = this.curFeet.y + 0.02;
    ray.origin.z = this.curFeet.z;
    const ground = this.host.world.castRayAndGetNormal(ray, 0.07, false, undefined, WORLD_ONLY_QUERY);
    // Check support each step so a destroyed floor immediately returns to the full controller.
    if (!ground || ground.normal.y < 0.999) return false;
    const body = ground.collider.parent();
    return body === null || body.isFixed();
  }

  private move(dt: number, wx: number, wz: number, speed: number): void {
    const v = this.vel;
    // PB Movement.AccelerationTime: 0 -> full run speed in 0.2 s, linear (reduced air control kept from the old bot code)
    const maxDv = (PB_CHARA.run.front / PB_CHARA.accelerationTime) * dt * (this.grounded ? 1 : 0.2);
    const dx = wx * speed - v.x, dz = wz * speed - v.z, dl = Math.hypot(dx, dz);
    const k = dl > maxDv ? maxDv / dl : 1;
    v.x += dx * k;
    v.z += dz * k;
    v.y -= MovementConfig.gravity * dt;
    _botDisplacement.x = v.x * dt;
    _botDisplacement.y = v.y * dt;
    _botDisplacement.z = v.z * dt;
    this.controller.computeColliderMovement(this.collider, _botDisplacement, undefined, KCC_QUERY);
    const m = this.controller.computedMovement();
    this.grounded = this.controller.computedGrounded() || touchedGround(this.controller, PB_CAPSULE.maxSlopeClimbDeg);
    if (this.grounded && v.y < 0) v.y = 0;
    const t = this.body.nextTranslation();
    // Use the same float32 coordinates Rapier stores for the interpolation endpoint.
    t.x = Math.fround(t.x + m.x);
    t.y = Math.fround(t.y + m.y);
    t.z = Math.fround(t.z + m.z);
    this.body.setNextKinematicTranslation(t);
    this.curFeet.set(t.x, t.y - MovementConfig.capsuleHalfHeightStand - MovementConfig.capsuleRadius, t.z);
  }

  private syncVisual(dt: number): void {
    if (!this.visual) return;
    const root = this.visual.root;
    this.driveVisual(dt, _c.lerpVectors(this.prevFeet, this.curFeet, Math.min(1, this.physAcc / BOT_PHYS_DT)));
    // Spawn protection pulse (exe ProcessMaterial 0x8221d0)
    root.visible = true;
    this.visual.setAlpha(spawnBlinkAlpha(this.invulnUntil - this.host.now()));
  }

  private driveVisual(dt: number, feet: THREE.Vector3): void {
    if (!this.visual) return;
    this.visual.setHelmet(actorHeadgearOn(this.id, this.helmetLost));
    this.visual.update(dt, {
      pos: feet,
      yaw: this.yawV,
      pitch: this.pitchV,
      vel: this.vel,
      crouch: this.crouch,
      grounded: this.grounded,
      alive: this.alive,
      zoom: this.zoom,
    });
  }
}
