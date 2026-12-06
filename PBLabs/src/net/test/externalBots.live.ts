import { randomBytes, randomInt } from "node:crypto";
import { readFile } from "node:fs/promises";
import { setTimeout as wait } from "node:timers/promises";
import assert from "node:assert/strict";
import { Group, Scene, Vector3 } from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import RAPIER from "@dimforge/rapier3d-compat";
import type { PlayerState, Vec3 } from "../../game/netAdapter.ts";
import { NavGraph } from "../../game/navGraph.ts";
import { assignTeams } from "../../game/spawns.ts";
import { Bot, resetBotFrameBudget, type BotHost } from "../../game/bots.ts";
import { BOT_WEAPON, PRO_BOT_WEAPONS, spreadDir } from "../../game/weaponAdapter.ts";
import { EquipSlot } from "../../lobby/types.ts";
import { loadCharaCombat } from "../../gameplay/charaCombat.ts";
import { computeDamage, rangeFalloff } from "../../game/damage.ts";
import { rayVsActor } from "../../game/hitbox.ts";
import { WORLD_ONLY_QUERY, type Actor, type Team } from "../../game/types.ts";
import { AuthClient, gameTargetForServer } from "../authClient.ts";
import { PbBattleNet } from "../battle.ts";
import { GameClient } from "../gameClient.ts";
import { loadMapIndex, mapFromRoomMapId, mapIndexEntry, setCurrentMap } from "../../config.ts";
import { NSTATION_TDM, RoomClient, RoomState, WIRE_LOAD, WIRE_READY } from "../roomClient.ts";

const value = (flag: string) => process.argv[process.argv.indexOf(flag) + 1];
assert.ok(process.argv.includes("--api") && value("--api"), "Pass the test server with --api");
const api = new URL(value("--api"));
const gw = api.origin.replace(/^http/, "ws");
const publicMode = process.argv.includes("--public");
const observePublic = process.argv.includes("--observe-public");
const observeFill = process.argv.includes("--observe-fill");
const observeReplace = process.argv.includes("--observe-replace");
const observeFull = process.argv.includes("--observe-full");
const customMapId = process.argv.includes("--map-id") ? Number(value("--map-id")) : NSTATION_TDM.mapId;
const assetOrigin = process.argv.includes("--assets") ? new URL(value("--assets")) : api;
const channelArgIdx = process.argv.indexOf("--channel");
const fleetNumber = channelArgIdx >= 0 ? Number(process.argv[channelArgIdx + 1]) : 1;
if (!Number.isInteger(fleetNumber) || fleetNumber < 1 || fleetNumber > 11) {
  throw new Error(`Invalid bot channel: ${fleetNumber}`);
}
if (publicMode) assert.ok(api.hostname === "127.0.0.1" && process.argv.includes("--accounts"), "The public runner requires the local gateway and a private accounts file");
const botCount = process.argv.includes("--eight") ? 8 : 4;
const invite = process.argv.includes("--invite");
const roomCode = String(randomInt(1000, 10000));
const runId = randomBytes(3).toString("hex");
const password = randomBytes(24).toString("base64url");
const controller = new AbortController();
process.once("SIGINT", () => controller.abort());
process.once("SIGTERM", () => controller.abort());

const httpFetch = globalThis.fetch.bind(globalThis);
globalThis.fetch = (input, init) => httpFetch(typeof input === "string" && input.startsWith("/") ? new URL(input, input.startsWith("/assets/") ? assetOrigin : api) : input, init);

interface BotGear {
  primary: number; secondary: number; melee: number; grenade: number; special: number;
  red: number; blue: number; head: number; beret: number;
}
interface BotAccount { token?: string; nickname?: string; gear?: BotGear; skill?: number }
type Session = { name: string; playerId: bigint; game: GameClient; room: RoomClient; net?: PbBattleNet; profile?: BotAccount };
const OWNED_ROOMS = [
  { name: "Neon Arena | Pro", mapId: 4, mapName: "M. Station" },
  { name: "Redline | Expert", mapId: 7, mapName: "Burning Hall" },
  { name: "Red Rock | Scrim 8v8", mapId: 2, mapName: "Red Rock" },
] as const;
const ROOM_NAMES = OWNED_ROOMS.map((r) => r.name);
const isBotLabel = (name: string) => /^(?:VOLT|ONYX|RIFT|NOVA|FANG)_[A-Z][a-z]+(?:[0-9]{3})?$/.test(name) || name.endsWith("_AI");
const clients = new Set<Session>();
const tag = (message: string, details: unknown) => console.log(JSON.stringify({ message, details }));

async function until(label: string, check: () => boolean, timeout = 15000): Promise<void> {
  const deadline = performance.now() + timeout;
  while (!check()) {
    if (performance.now() >= deadline) throw new Error(`Timeout: ${label}`);
    await wait(50, undefined, { signal: controller.signal });
  }
}

async function registerTestAccount(name: string): Promise<string> {
  const res = await fetch("/api/register", {
    method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ username: name, password }),
  });
  const body = await res.json() as { token?: string; error?: string };
  assert.ok(res.ok && body.token, `register ${name}: ${res.status} ${body.error ?? ""}`);
  return body.token;
}

async function enter(name: string, profile?: BotAccount): Promise<Session> {
  const token = profile?.token ?? await registerTestAccount(name);
  const auth = new AuthClient(gw);
  (auth.conn as { target: string }).target = "auth-bot";
  const mac = randomBytes(6);
  mac[0] = (mac[0] & 0xfe) | 2;
  try {
    const login = await auth.connectAndLogin({ token: Buffer.from(token, "base64"), mac });
    if (!login.ok) throw new Error(`Auth ${name}: ${login.errorName}`);
    const server = (await auth.getServers()).find((s) => s.index > 0);
    assert.ok(server, "Server list is empty");
    await auth.leave();
    const game = new GameClient(gameTargetForServer(server), gw);
    const session = { name: profile?.nickname ?? name, playerId: login.playerId, game, room: new RoomClient(game), profile };
    try {
      await game.enter(login.username, login.playerId, server.index);
      await game.selectChannel(fleetNumber - 1);
      await game.enterLobby();
      clients.add(session);
      return session;
    } catch (error) {
      session.room.dispose();
      game.close();
      throw error;
    }
  } finally {
    auth.conn.close();
  }
}

function patrolMapFor(room: { mapId: number; roomType: number; rule: number; stage: number; flag?: number; opts?: { flag: number } }): string | undefined {
  if (room.roomType !== 4 || room.stage === 2 || ((room.flag ?? room.opts?.flag ?? 0) & 4)) return;
  const slug = mapFromRoomMapId(room.mapId);
  const entry = mapIndexEntry(slug);
  if (entry?.mapId === room.mapId && entry.teams.red > 0 && entry.teams.blue > 0) return slug;
}

let mapBuild: Promise<unknown> = Promise.resolve();
function loadPatrolMap(slug: string) {
  // buildRealLevel reads shared map paths across awaits.
  const next = mapBuild.then(() => buildPatrolMap(slug));
  mapBuild = next.catch(() => {});
  return next;
}

const COLLISION_GLB_CACHE = new Map<string, ArrayBuffer>();
const NAV_BIN_CACHE = new Map<string, ArrayBuffer>();
const CACHE_LIMIT = 4;

function cacheSet<T>(map: Map<string, T>, key: string, val: T): void {
  if (map.size >= CACHE_LIMIT) {
    const oldest = map.keys().next().value;
    if (oldest !== undefined) map.delete(oldest);
  }
  map.set(key, val);
}

async function buildPatrolMap(slug: string) {
  const [meta, navOk] = await Promise.all([
    fetch(`/assets/maps/${slug}/collision.json`),
    NAV_BIN_CACHE.has(slug)
      ? Promise.resolve(true)
      : fetch(`/assets/maps/${slug}/navgraph.bin`).then(async (r) => {
          if (!r.ok) return false;
          cacheSet(NAV_BIN_CACHE, slug, await r.arrayBuffer());
          return true;
        }),
  ]);
  assert.ok(meta.ok, `Collision metadata missing for ${slug}`);
  const data = await meta.json() as { bounds: { min: Vec3; max: Vec3 }; respawns: Parameters<typeof assignTeams>[0] };
  const spawns = assignTeams(data.respawns);
  assert.ok(spawns.some((spawn) => spawn.team === 0) && spawns.some((spawn) => spawn.team === 1), `Missing team spawns for ${slug}`);
  const bounds = {
    min: new Vector3(...data.bounds.min), max: new Vector3(...data.bounds.max),
  };
  const seeds = spawns.map((spawn) => spawn.feet);
  const bakedBuf = navOk ? NAV_BIN_CACHE.get(slug) : undefined;
  let graph = bakedBuf ? NavGraph.fromBuffer(bakedBuf, bounds, seeds) : null;
  {
    const { buildRealLevel } = await import("../../realLevel.ts");
    await RAPIER.init();
    setCurrentMap(slug);
    const world = new RAPIER.World({ x: 0, y: -9.81, z: 0 });
    const loader = new GLTFLoader();
    loader.loadAsync = async (url) => {
      if (!url.endsWith("/collision.glb")) return { scene: new Group(), animations: [] } as never;
      let raw = COLLISION_GLB_CACHE.get(slug);
      if (!raw) {
        const response = await fetch(url);
        assert.ok(response.ok, `Map collision: ${response.status}`);
        raw = await response.arrayBuffer();
        cacheSet(COLLISION_GLB_CACHE, slug, raw);
      }
      return loader.parseAsync(raw.slice(0), api.href);
    };
    try {
      await buildRealLevel(world, RAPIER, true, loader);
      world.step();
      graph ??= NavGraph.build(world, RAPIER, bounds, seeds);
      assert.ok(graph.size > 20, `Navigation graph is empty for ${slug}`);
      return { graph, spawns, world, minY: bounds.min.y };
    } catch (error) {
      world.free();
      throw error;
    }
  }
}

type PatrolMap = Awaited<ReturnType<typeof loadPatrolMap>>;

class Remote implements Actor {
  readonly kind = "remote";
  armor = 100;
  helmet = false;
  helmetLost = true;
  invulnUntil = 0;
  maxHp = 100;
  seenAt = performance.now();
  constructor(public state: PlayerState) {}
  get id() { return this.state.id; }
  get name() { return this.state.name; }
  get chara() { return this.state.chara; }
  get team() { return this.state.team; }
  get hp() { return this.state.hp; }
  get alive() { return this.state.alive; }
  get weaponName() { return this.state.weapon; }
  feet(out: Vector3) { return out.set(...this.state.pos); }
  eye(out: Vector3) { return this.feet(out).add(new Vector3(0, this.isCrouching() ? 1.1 : 1.65, 0)); }
  yaw() { return this.state.yaw; }
  isCrouching() { return this.state.crouch; }
  isNoisy() { return !!this.state.running || this.state.firing; }
}

function startSimulation(sessions: Session[], map: PatrolMap, probe?: Session) {
  const { world, graph, spawns } = map;
  const remote = new Map<string, Remote>();
  const byId = new Map<string, { bot: Bot; net: PbBattleNet; respawnAt: number; index: number; offHit: () => void }>();
  const actors = new Map<string, Actor>();
  const off: (() => void)[] = [];
  const stats = { ticks: 0, shots: 0, hits: 0, kills: 0, totalStepMs: 0, maxStepMs: 0 };
  const now = () => performance.now() / 1000;
  const rules = sessions[0].room.room ?? undefined;
  if (probe) {
    // The observer keeps its seat and subscribes, without becoming a target for the AI.
    const net = probe.net!;
    const team = (probe.room.mySlot % 2) as Team;
    const spawn = spawns.find((info) => info.team === team)!;
    const tick = setInterval(() => net.sendState({
      id: net.localId, name: probe.name, team, pos: spawn.feet.toArray(), vel: [0, 0, 0], yaw: spawn.yaw,
      pitch: 0, crouch: false, alive: true, hp: 100, weapon: BOT_WEAPON.name, weaponId: BOT_WEAPON.id,
      firing: false, t: Date.now(),
    }), 50);
    off.push(() => clearInterval(tick));
  }
  const botIds = new Set(sessions.map((session) => session.net!.localId));
  const receiveState = (state: PlayerState) => {
    if (botIds.has(state.id) || state.id === probe?.net?.localId) return;
    let entry = remote.get(state.id);
    if (!entry) {
      entry = new Remote(state);
      remote.set(state.id, entry);
      actors.set(state.id, entry);
    } else {
      entry.state = state;
      entry.seenAt = performance.now();
    }
  };
  let feed = sessions[0].net!;
  let offFeed = feed.onRemoteState(receiveState);
  const vec = new Vector3();
  const host: BotHost = {
    world, R: RAPIER, nav: graph, scene: new Scene(), now, canAct: () => true, actors: () => actors.values(),
    enemySpawns: (team) => spawns.filter((spawn) => spawn.team !== team),
    botFire(shooter, weapon, origin, dir) {
      stats.shots++;
      const pellets = Math.max(1, weapon.pellets ?? 1);
      const pelletDir = new Vector3();
      const perTarget = new Map<Actor, { count: number; zone: "head" | "torso" | "limb"; distance: number }>();
      for (let i = 0; i < pellets; i++) {
        const rayDir = pellets > 1 ? spreadDir(dir, weapon.spreadBase || 3.4, pelletDir) : dir;
        const ray = new RAPIER.Ray(origin, rayDir);
        let distance = world.castRay(ray, weapon.range, true, undefined, WORLD_ONLY_QUERY)?.timeOfImpact ?? weapon.range;
        let target: Actor | undefined;
        let zone: "head" | "torso" | "limb" = "torso";
        for (const actor of actors.values()) {
          if (actor === shooter || !actor.alive) continue;
          const hit = rayVsActor(origin, rayDir, distance, actor);
          if (!hit) continue;
          distance = hit.distance;
          target = actor;
          zone = hit.zone;
        }
        if (!target || target.team === shooter.team || now() < target.invulnUntil) continue;
        const prev = perTarget.get(target);
        if (!prev) {
          perTarget.set(target, { count: 1, zone, distance });
        } else {
          prev.count++;
          if (zone === "head") prev.zone = "head";
          if (distance < prev.distance) prev.distance = distance;
        }
      }
      if (!perTarget.size) return;
      stats.hits++;
      const sender = byId.get(shooter.id)!.net;
      const maxCoalesced = Math.floor(weapon.damage * 3.5);
      for (const [target, info] of perTarget) {
        let zone = info.zone;
        const headDamp = publicMode ? 0.68 : 0.60;
        if (zone === "head" && target.kind === "remote" && Math.random() < headDamp) zone = "torso";
        const rawDmg = pellets > 1
          ? Math.min(maxCoalesced, Math.max(1, Math.round(weapon.damage * info.count * (publicMode ? 1 : 0.85))))
          : Math.max(1, Math.round(weapon.damage * (publicMode ? 1 : 0.85)));
        sender.sendHit({
          attackerId: shooter.id, victimId: target.id, weapon: weapon.name, zone,
          baseDamage: rawDmg,
          helmetPenetrate: Math.round(weapon.helmetPenetrate * (publicMode ? 0.92 : 0.65)),
          falloff: rangeFalloff(info.distance, weapon.range, weapon.dpdRate),
          point: vec.copy(origin).addScaledVector(dir, info.distance).toArray(), t: Date.now(),
        });
      }
    },
  };
  const respawn = (entry: { bot: Bot; index: number; respawnAt: number }) => {
    const starts = spawns.filter((s) => s.team === entry.bot.team);
    entry.bot.spawn(starts[entry.index % starts.length], now() + 1.5);
    entry.respawnAt = Infinity;
  };
  const stage = rules?.stage ?? 1;
  const sniperWeapons = PRO_BOT_WEAPONS.filter((w) => Math.floor((w.id % 100000) / 1000) === 5);
  const shotgunWeapons = PRO_BOT_WEAPONS.filter((w) => Math.floor((w.id % 100000) / 1000) === 6);
  for (const [index, session] of sessions.entries()) {
    const net = session.net!;
    const team = (session.room.mySlot % 2) as Team;
    const gear = session.profile?.gear;
    const baseWeapon = PRO_BOT_WEAPONS.find((w) => w.id === gear?.primary) ?? BOT_WEAPON;
    const weapon = stage === 96
      ? (sniperWeapons[index % sniperWeapons.length] ?? baseWeapon)
      : stage === 128
        ? (shotgunWeapons[index % shotgunWeapons.length] ?? baseWeapon)
        : baseWeapon;
    const bot = new Bot(host, team, net.localId, session.profile?.skill ?? 0.85, session.name, weapon);
    if (gear) {
      const pair = (itemId: number) => ({ itemId, objectId: 0 });
      const equip = Array.from({ length: 18 }, () => pair(0));
      equip[EquipSlot.Chara] = pair(team === 0 ? gear.red : gear.blue);
      equip[EquipSlot.Head] = pair(gear.head);
      equip[EquipSlot.Beret] = pair(gear.beret);
      const primaryId = (stage === 96 || stage === 128) ? weapon.id : gear.primary;
      net.setRespawnWeapons([primaryId, gear.secondary, gear.melee, gear.grenade, gear.special].map(pair), equip);
    }
    const entry = { net, bot, index, respawnAt: 0, offHit: () => {} };
    byId.set(bot.id, entry);
    actors.set(bot.id, bot);
    respawn(entry);
    entry.offHit = net.onRemoteHit((hit) => {
      if (stopped || !byId.has(bot.id) || bot.isDisposed || hit.victimId !== bot.id) return;
      let attacker = actors.get(hit.attackerId) ?? null;
      if (!attacker) {
        const slot = Number(hit.attackerId.replace(/^slot/, ""));
        const latest = Number.isFinite(slot) ? net.latest(slot) : undefined;
        if (latest) {
          const r = new Remote(latest);
          remote.set(hit.attackerId, r);
          actors.set(hit.attackerId, r);
          attacker = r;
        }
      }
      const result = computeDamage({
        attacker, target: bot, base: hit.baseDamage, zone: hit.zone, helmetPenetrate: hit.helmetPenetrate,
        falloff: hit.falloff, preScaled: hit.preScaled, now: now(), room: rules,
      });
      bot.onDamaged(attacker, result.dealt, hit.zone, new Vector3(...hit.point));
      if (!result.killed) return;
      stats.kills++;
      bot.kill();
      entry.respawnAt = now() + 3;
      net.sendKill({ killerId: hit.attackerId, victimId: bot.id, weapon: hit.weapon, headshot: result.headshot, t: Date.now() });
    });
  }
  let stopped = false;
  let worldFreed = false;
  const simHz = publicMode ? 30 : 60;
  const simDt = 1 / simHz;
  world.timestep = simDt;
  const tick = setInterval(() => {
    if (stopped) return;
    const start = performance.now();
    try {
      for (const [id, actor] of remote) if (start - actor.seenAt > 1800) {
        remote.delete(id);
        actors.delete(id);
        actor.state = { ...actor.state, alive: false };
      }
      resetBotFrameBudget();
      for (const entry of [...byId.values()]) {
        if (entry.bot.isDisposed) continue;
        if (entry.respawnAt <= now()) respawn(entry);
        entry.bot.update(simDt);
        if (entry.bot.alive && entry.bot.feet(vec).y < map.minY - 10) respawn(entry);
      }
      world.step();
      for (const { net, bot } of [...byId.values()]) {
        if (bot.isDisposed) continue;
        // Each actor has a normal dedicated match seat and its own authenticated connection.
        net.sendState({ ...bot.netState(), bot: false, weaponId: bot.weaponDef.id });
      }
    } catch (error) {
      tag("SIM_TICK_ERROR", { error: error instanceof Error ? error.message : String(error) });
    }
    const took = performance.now() - start;
    stats.ticks++;
    stats.totalStepMs += took;
    stats.maxStepMs = Math.max(stats.maxStepMs, took);
  }, 1000 / simHz);
  return {
    stats,
    remove(net: PbBattleNet) {
      const entry = byId.get(net.localId);
      if (!entry) return;
      byId.delete(net.localId);
      botIds.delete(net.localId);
      actors.delete(net.localId);
      for (const other of byId.values()) other.bot.forgetActor(entry.bot);
      entry.offHit();
      entry.bot.dispose();
      if (feed === net) {
        offFeed();
        const next = byId.values().next().value?.net;
        if (next) {
          feed = next;
          offFeed = feed.onRemoteState(receiveState);
        }
      }
    },
    stop() {
      if (stopped) return;
      stopped = true;
      clearInterval(tick);
      offFeed();
      off.forEach((fn) => fn());
      for (const { bot, offHit } of byId.values()) {
        offHit();
        bot.dispose();
      }
      byId.clear();
      botIds.clear();
      actors.clear();
      remote.clear();
      if (!worldFreed) {
        worldFreed = true;
        world.free();
      }
    },
  };
}

async function connectBattle(members: Session[], reference: Session, starter?: Session, onFail?: (p: Session) => void): Promise<void> {
  if (starter) await starter.room.loadingStart();
  const others = members.filter((p) => p !== starter);
  if (onFail) {
    const loadResults = await Promise.allSettled(others.map((p) => p.room.loadingStart()));
    for (let i = 0; i < others.length; i++) {
      if (loadResults[i].status === "rejected") onFail(others[i]);
    }
  } else {
    await Promise.all(others.map((p) => p.room.loadingStart()));
  }
  if (!starter) await until("room leader enters loading", () => {
    const state = reference.room.slots[reference.room.leaderSlot]?.state ?? 0;
    return state > WIRE_LOAD;
  });
  const activeMembers = onFail ? members.filter((p) => p.game.conn.isOpen && p.room.mySlot >= 0) : members;
  const roster = reference.room.slots.filter((s) => s.nick)
    .map((s) => ({ slot: s.slot, name: s.nick, team: (s.slot % 2) as Team }));
  const connectOne = async (p: Session) => {
    const ep = await p.room.preStart();
    assert.ok(ep.signalTicket && ep.matchMode === "dedicated", "Expected an authenticated dedicated match");
    assert.ok(!p.game.conn.simBots, "Legacy BotSim injected into the room");
    p.net = new PbBattleNet({
      session: { ...ep, matchUrl: ep.matchUrl || (publicMode ? gw : undefined), accountId: Number(p.playerId & 0xffn) },
      roster, serverUrl: gw, room: p.room, sendHz: 20,
    });
    await p.net.connect();
  };
  if (onFail) {
    const res = await Promise.allSettled(activeMembers.map(connectOne));
    for (let i = 0; i < activeMembers.length; i++) {
      if (res[i].status === "rejected") {
        const p = activeMembers[i];
        p.net?.dispose();
        p.net = undefined;
        onFail(p);
      }
    }
  } else {
    await Promise.all(activeMembers.map(connectOne));
  }
}

async function awaitBattle(members: Session[], onFail?: (p: Session) => void): Promise<void> {
  const ready = new Set<Session>();
  for (const p of members) p.room.onBattleStart = () => ready.add(p);
  for (const p of members) p.room.startBattle();
  if (onFail) {
    await until("STARTBATTLE", () => ready.size === members.length, 65000).catch(() => {});
    if (ready.size === 0) throw new Error("Timeout: STARTBATTLE");
    for (const p of members) {
      if (!ready.has(p)) onFail(p);
    }
  } else {
    await until("STARTBATTLE", () => ready.size === members.length, 35000);
  }
}

type PublicRoom = { id: number; owned: boolean; number: number; task: Promise<void> };

async function runPublicRoom(members: Session[], joinId: number | undefined, number: number,
  knownBots: ReadonlySet<string>, opened: (id: number) => void, reserve: (count: number) => Session[]): Promise<void> {
  const owner = joinId === undefined ? members[0] : undefined;
  const detached = new Map<Session, Promise<void>>();
  const started = new Set<Session>();
  let id = joinId;
  let ended = false;
  let sim: ReturnType<typeof startSimulation> | undefined;
  let map: PatrolMap | undefined;
  const attached = () => members.filter((p) => !detached.has(p) && p.game.conn.isOpen && p.room.mySlot >= 0);
  const detach = (p: Session) => {
    if (detached.has(p)) return;
    if (p.net) {
      sim?.remove(p.net);
      p.net.dispose();
      p.net = undefined;
    }
    detached.set(p, (async () => {
      if (!p.game.conn.isOpen) return;
      if (started.has(p) && !ended) {
        p.room.giveUp();
        await wait(150).catch(() => {});
      }
      await p.room.leave();
    })());
  };

  try {
    if (owner) {
      const spec = OWNED_ROOMS[number - 1] ?? OWNED_ROOMS[0];
      const room = await owner.room.create({
        rule: NSTATION_TDM.rule, stage: NSTATION_TDM.stage, roomType: NSTATION_TDM.roomType,
        name: spec.name, mapId: spec.mapId, slots: 16, killTime: 0x31, cdFlag: 1,
      });
      id = room.roomId;
      owner.room.changeRoomInfo({ balanceType: 1 });
      await until("auto-balance on", () => owner.room.room?.opts?.balanceType === 1);
    }
    assert.ok(id !== undefined);
    const roomId = id;
    opened(roomId);
    async function joinAndReady(p: Session) {
      p.room.onStartGame = () => started.add(p);
      p.room.onEndBattle = () => { ended = true; };
      p.room.onRoomKicked = () => detach(p);
      p.room.onKicked = () => detach(p);
      if (p === owner) return;

      try {
        await p.room.join(roomId);
      } catch (error) {
        if (String(error).includes("0x80001004")) p.game.close();
        throw error;
      }
      const info = p.room.room;
      assert.ok(info && patrolMapFor(info), "Room settings no longer support server bots");
      await until("bot normal seat is visible", () => p.room.slots[p.room.mySlot]?.nick === p.name
        || started.has(p) || detached.has(p), 5000);
      const slot = p.room.slots[p.room.mySlot];
      const teamCounts = [0, 0];
      for (const s of p.room.slots) if (s.nick && s.slot < 16) teamCounts[s.team]++;
      if (slot && teamCounts[slot.team] - teamCounts[1 - slot.team] > 1 && !info.opts?.balanceType) {
        p.room.changeTeam(1 - slot.team);
        await until("bot changes to smaller team", () => p.room.mySlot % 2 !== slot.team
          || started.has(p) || detached.has(p), 1500).catch(() => {});
      }
      if (p.room.slots[p.room.mySlot]?.state === 12 && !detached.has(p)) p.room.ready();
      await until("bot READY confirmed by server", () => started.has(p) || detached.has(p)
        || p.room.slots[p.room.mySlot]?.state === WIRE_READY, 5000);
    }

    for (const p of members) {
      if (started.size > 0) break;
      await joinAndReady(p);
    }
    tag("PUBLIC_ROOM", { id, name: attached()[0]?.room.room?.name, owned: !!owner, bots: attached().length, locked: false });
    const hasHuman = (reference: Session) => reference.room.slots.some((s) => s.nick && !knownBots.has(s.nick));
    const humansReady = (reference: Session) => hasHuman(reference) && reference.room.slots.every((s) =>
      !s.nick || knownBots.has(s.nick) || s.slot >= 16 || s.state === WIRE_READY);
    let fullReported = false;
    const waitingUntil = performance.now() + 7200000;
    while (!started.size && !controller.signal.aborted && performance.now() < waitingUntil) {
      const reference = attached()[0];
      if (!reference || (!owner && !hasHuman(reference)) || (owner && detached.has(owner))) return;
      const info = reference.room.room;
      if (!info || !patrolMapFor(info)) return;
      const seats = reference.room.slots.filter((s) => s.slot < 16 && s.nick);
      const openSeat = reference.room.slots.some((s) => s.slot < 16 && s.state === 0 && !s.nick);
      if (openSeat && info.state === RoomState.READY) {
        const [next] = reserve(1);
        if (next) {
          members.push(next);
          await joinAndReady(next).catch((error: unknown) => {
            detach(next);
            if (!started.size) tag("BOT_SEAT_RETRY", { id, error: String(error) });
          });
          continue;
        }
      }
      if (seats.length === 16 && !fullReported) {
        fullReported = true;
        tag("ROOM_FULL", { id, map: info.mapId, bots: attached().length,
          red: seats.filter((s) => s.team === 0).length, blue: seats.filter((s) => s.team === 1).length });
      }
      if (owner?.room.isLeader && humansReady(reference)) {
        await owner.room.start();
        await until("bot room starts", () => started.size > 0 || detached.has(owner), 20000);
      } else {
        await wait(250, undefined, { signal: controller.signal });
      }
    }
    if (!started.size) return;
    await until("all attached bots get START_GAME", () => attached().every((p) => started.has(p)), 6000).catch(() => {});
    for (const p of attached()) {
      if (!started.has(p)) detach(p);
    }
    const playing = () => attached().filter((p) => started.has(p));
    const reference = playing()[0];
    if (!reference) return;
    await connectBattle(playing(), reference, reference === owner ? owner : undefined, detach);
    const activeRef = playing().find((p) => p.net) ?? playing()[0];
    if (!activeRef) return;
    const slug = activeRef.room.room && patrolMapFor(activeRef.room.room);
    assert.ok(slug, "Room map or mode changed before battle");
    map = await loadPatrolMap(slug);
    if (!playing().length) return;
    await awaitBattle(playing().filter((p) => p.net), detach);
    const connected = playing().filter((p) => p.net);
    if (!connected.length) return;
    sim = startSimulation(connected, map);
    const untilAt = performance.now() + (owner ? 190000 : 31 * 60_000);
    tag("PUBLIC_BATTLE", { id, map: slug, bots: connected.length, host: "server" });
    while (!ended && !controller.signal.aborted && performance.now() < untilAt) {
      for (const p of connected) if (!p.game.conn.isOpen) detach(p);
      const current = playing()[0];
      if (!current || !hasHuman(current)) break;
      if (owner?.room.isLeader && !detached.has(owner)) {
        owner.room.timerSync(Math.max(0, Math.round((untilAt - performance.now() - 10000) / 1000)));
      }
      await wait(1000, undefined, { signal: controller.signal });
    }
    tag("PUBLIC_MATCH_RESULT", { id, ended, ...sim.stats });
  } finally {
    sim?.stop();
    if (!sim) map?.world.free();
    let sentGiveUp = false;
    for (const p of members) {
      if ((p.net || started.has(p)) && !ended && p.game.conn.isOpen) {
        p.room.giveUp();
        sentGiveUp = true;
      }
    }
    if (sentGiveUp) await wait(150).catch(() => {});
    await Promise.all(members.map(async (p) => {
      p.net?.dispose();
      p.net = undefined;
      p.room.onStartGame = null;
      p.room.onBattleStart = null;
      p.room.onEndBattle = null;
      p.room.onRoomKicked = null;
      p.room.onKicked = null;
      if (detached.has(p)) await detached.get(p);
      else if (p.room.mySlot >= 0 && p.game.conn.isOpen) await p.room.leave();
    }));
  }
}

async function serveChannel(): Promise<void> {
  await Promise.all([loadMapIndex(), loadCharaCombat()]);
  assert.ok(mapIndexEntry("nstation"), "Public bot map index unavailable");
  const pool = new Map<string, Session>();
  const busy = new Set<Session>();
  const rooms = new Set<PublicRoom>();
  const cooldown = new Map<number, number>();
  const knownBots = new Set<string>();
  const nextLogin = new Map<string, number>();
  const connecting = new Map<string, Promise<void>>();
  let lastCount = -1;
  let roomScanAt = 0;
  let provisionAt = 0;
  let idleCursor = 0;
  let credentials: Record<string, BotAccount> = {};
  const pickIdle = (count: number): Session[] => {
    const avail = [...pool.values()].filter((p) => !busy.has(p) && p.game.conn.isOpen && p.room.mySlot < 0);
    if (avail.length === 0) return [];
    const start = idleCursor % avail.length;
    const rotated = [...avail.slice(start), ...avail.slice(0, start)];
    const picked = rotated.slice(0, count);
    for (const p of picked) busy.add(p);
    idleCursor = (idleCursor + picked.length) % Math.max(1, avail.length);
    return picked;
  };
  const launch = (members: Session[], id?: number) => {
    for (const p of members) busy.add(p);
    const number = [1, 2, 3].find((n) => ![...rooms].some((room) => room.owned && room.number === n)) ?? 1;
    const room = { id: id ?? -1, owned: id === undefined, number, task: Promise.resolve() };
    rooms.add(room);
    room.task = runPublicRoom(members, id, number, knownBots, (roomId) => { room.id = roomId; }, pickIdle)
      .catch((error) => {
        if (!controller.signal.aborted) tag("ROOM_RETRY", { id: room.id, error: error instanceof Error ? error.message : String(error) });
      }).finally(() => {
        rooms.delete(room);
        if (!room.owned && room.id >= 0) cooldown.set(room.id, Date.now() + 8000);
        for (const p of members) busy.delete(p);
      });
  };
  try {
    while (!controller.signal.aborted) {
      for (const [name, p] of pool) if (!p.game.conn.isOpen && !busy.has(p)) {
        p.room.dispose();
        clients.delete(p);
        pool.delete(name);
      }
      if (Date.now() >= provisionAt) {
        const raw = await readFile(value("--accounts"), "utf8").catch((error) => {
          if (error.code === "ENOENT") return "{}";
          throw error;
        });
        credentials = JSON.parse(raw);
        for (const [name, profile] of Object.entries(credentials)) knownBots.add(profile.nickname ?? name);
        provisionAt = Date.now() + 2500;
      }
      const next = Object.entries(credentials).find(([name, account]) => account.token && !pool.has(name) && !connecting.has(name)
        && Date.now() >= (nextLogin.get(name) ?? 0));
      if (next && connecting.size < 6) {
        const [name, account] = next;
        const pending = enter(name, account).then((session) => { pool.set(name, session); })
          .catch((error) => {
            nextLogin.set(name, Date.now() + 30000);
            tag("LOGIN_RETRY", { name, error: error instanceof Error ? error.message : String(error) });
          }).finally(() => { connecting.delete(name); });
        connecting.set(name, pending);
      }
      const online = [...pool.values()].filter((p) => p.game.conn.isOpen).length;
      if (online !== lastCount) {
        lastCount = online;
        tag("CHANNEL_AI", { target: Object.keys(credentials).length, online, channel: fleetNumber, inAssignedRooms: busy.size });
      }
      const idle = [...pool.values()].filter((p) => !busy.has(p) && p.game.conn.isOpen && p.room.mySlot < 0);
      const owned = [...rooms].filter((r) => r.owned).length;
      const maxOwned = pool.size < 85 ? 2 : 3;
      if (owned < maxOwned && idle.length >= (owned === maxOwned - 1 && maxOwned === 3 ? 16 : 5)) {
        launch(pickIdle(4));
      }
      if (Date.now() >= roomScanAt && rooms.size < 7) {
        const scanner = pickIdle(1)[0];
        if (scanner) {
          roomScanAt = Date.now() + 3000;
          try {
            const list = await scanner.game.getRoomList();
            const target = list?.rooms.find((r) => patrolMapFor(r) && r.state === RoomState.READY &&
              !(r.flag & 4) && r.players > 0 && r.slots > r.players &&
              !OWNED_ROOMS.some((o) => o.name === r.name) && ![...rooms].some((room) => room.id === r.roomId)
              && Date.now() >= (cooldown.get(r.roomId) ?? 0));
            if (target) {
              launch([scanner], target.roomId);
            } else {
              busy.delete(scanner);
            }
          } catch {
            busy.delete(scanner);
          }
        }
      }
      await wait(1150, undefined, { signal: controller.signal });
    }
  } finally {
    await Promise.all([...connecting.values(), ...[...rooms].map((room) => room.task)]);
  }
}

async function checkPublicRoom(): Promise<void> {
  const observer = await enter(`Probe_${runId}`);
  await wait(1200);
  const started = new Set<Session>();
  observer.room.onStartGame = () => started.add(observer);
  let id: number;
  let waitingGuest: Session | undefined;
  if (observeFill) {
    id = (await observer.room.create({ ...NSTATION_TDM, name: `Uji AutoJoin ${runId}`, mapId: customMapId, slots: 16, cdFlag: 1 })).roomId;
    await until("fifteen bots fill the player room and ready", () => observer.room.slots.filter((s) =>
      isBotLabel(s.nick) && s.state === WIRE_READY).length === 15, 40000);
    if (observeReplace) {
      waitingGuest = await enter(`Guest_${runId}`);
      const before = observer.room.slots.filter((s) => isBotLabel(s.nick));
      await waitingGuest.room.join(id);
      assert.ok(before.some((slot) => slot.slot === waitingGuest!.room.mySlot));
      waitingGuest.room.onStartGame = () => started.add(waitingGuest!);
      const guestSlot = waitingGuest.room.mySlot;
      await until("waiting guest visible at taken seat", () => {
        const seat = observer.room.slots[guestSlot];
        return !!seat?.nick && !isBotLabel(seat.nick);
      });
      const guestName = waitingGuest.room.slots[guestSlot]?.nick;
      const readyReply = waitingGuest.game.conn.on((opcode, packet) => {
        if (opcode === 5124 || opcode === 3076) tag("READY_REPLY", { opcode, body: [...packet.readB(packet.remaining)] });
      });
      try {
        await wait(1100);
        waitingGuest.room.ready();
        await wait(1000);
        if (waitingGuest.room.slots[guestSlot]?.state === 12) waitingGuest.room.ready();
        await until("waiting guest readies", () => observer.room.slots[guestSlot]?.state === WIRE_READY, 10000);
      } catch (error) {
        tag("WAITING_SWAP_STATE", { guestName, guestSlot, guest: waitingGuest.room.slots[guestSlot],
          leader: waitingGuest.room.leaderSlot, observed: observer.room.slots[guestSlot] });
        throw error;
      } finally {
        readyReply();
      }
      tag("WAITING_SWAP_OK", { room: id, slot: waitingGuest.room.mySlot });
    }
  } else {
    const list = await observer.game.getRoomList();
    const target = list?.rooms.find((room) => room.name === ROOM_NAMES[observeFull ? 2 : 0] && !(room.flag & 4) && room.state === RoomState.READY);
    assert.ok(target, `No unlocked public AI room found: ${JSON.stringify(list?.rooms.map(({ name, flag, state }) => ({ name, flag, state })))}`);
    id = target.roomId;
    await observer.room.join(id);
    assert.equal(observer.room.room?.opts?.balanceType, 1, "AI room should balance teams");
  }
  if (observeFill) await observer.room.start();
  else observer.room.ready();
  await until("public room starts", () => started.has(observer), 30000);
  const seats = observer.room.slots.filter((s) => s.nick && s.slot < 16);
  const peers = seats.filter((slot) => isBotLabel(slot.nick));
  assert.equal(peers.length, observeFill ? (waitingGuest ? 14 : 15) : 15);
  if (observeFull || observeFill) assert.deepEqual([0, 1].map((team) => seats.filter((s) => s.team === team).length), [8, 8]);
  const humans = waitingGuest ? [observer, waitingGuest] : [observer];
  await connectBattle(humans, observer, observeFill ? observer : undefined);
  const seenMoves = new Set<string>();
  const seenFire = new Set<string>();
  observer.net!.onRemoteState((state) => {
    if (!isBotLabel(state.name)) return;
    if (state.moving) seenMoves.add(state.id);
    if (state.firing) seenFire.add(state.id);
  });
  await awaitBattle(humans);
  await until("public AI performs movement and shots", () => seenMoves.size === peers.length && seenFire.size > 0, 40000);
  for (const peer of peers) observer.room.requestEquip(peer.slot);
  const currentLoadout = (slot: number) => observer.room.respawnAcks.get(slot) ?? observer.room.equipAcks.get(slot);
  const hasProLoadout = (peer: typeof peers[number]) => {
    const loadout = currentLoadout(peer.slot);
    return !!loadout && PRO_BOT_WEAPONS.some((weapon) => weapon.id === loadout.weapons.primary)
      && loadout.weapons.secondary === 214004 && loadout.weapons.melee === 301017 && loadout.weapons.grenade === 407007
      && loadout.weapons.special === 508004 && loadout.chara !== 601001 && loadout.chara !== 602002 && loadout.parts[0] > 0 && loadout.beret > 0;
  };
  await until("pro loadouts replicated after respawn", () => peers.every(hasProLoadout)).catch((error: unknown) => {
    tag("LOADOUT_MISMATCH", peers.filter((peer) => !hasProLoadout(peer)).map((peer) => ({
      name: peer.nick, slot: peer.slot, loadout: currentLoadout(peer.slot),
    })));
    throw error;
  });
  tag(observeFull ? "SCRIM_OK" : observeFill ? "AUTOJOIN_OK" : "PUBLIC_OK", { room: id, names: peers.map((slot) => slot.nick),
    ranks: peers.map((slot) => slot.rank), gear: peers.map((slot) => currentLoadout(slot.slot)?.weapons.primary),
    movement: seenMoves.size, firing: seenFire.size });
  if (observeReplace) {
    const late = await enter(`Late_${runId}`);
    await late.room.join(id);
    assert.ok(peers.some((slot) => slot.slot === late.room.mySlot));
    late.room.onStartGame = () => started.add(late);
    await wait(1100);
    late.room.ready();
    await until("late guest enters running battle", () => started.has(late));
    await connectBattle([late], late);
    const moving = new Set<string>();
    late.net!.onRemoteState((state) => {
      if (state.moving && isBotLabel(state.name)) moving.add(state.id);
    });
    await awaitBattle([late]);
    await until("late guest sees remaining thirteen bots move", () => moving.size === 13, 30000);
    tag("BATTLE_SWAP_OK", { room: id, slot: late.room.mySlot, movingBots: moving.size });
    humans.push(late);
  }
  for (const human of humans) human.room.giveUp();
  await Promise.all(humans.map((human) => human.room.leave()));
}

async function main(): Promise<void> {
  const map = await loadPatrolMap("nstation");
  const lead = await enter(`AI_${runId}_1`);
  for (let i = 1; i < botCount; i++) {
    await wait(1250);
    await enter(`AI_${runId}_${i + 1}`);
  }
  const bots = [...clients];
  await wait(1250);
  const probe = invite ? undefined : await enter(`Probe_${runId}`);
  const summary = await lead.room.create({ name: `Uji AI Eksternal ${runId}`, mapId: 4, password: roomCode, slots: 16, killTime: 0x31, cdFlag: 1 });
  const id = summary.roomId;
  assert.ok(lead.room.changeRoomInfo({ balanceType: 1 }), "Could not enable count balance");
  await until("server enables count balance", () => lead.room.room?.opts?.balanceType === 1);
  for (const guest of [...clients].slice(1)) {
    await guest.room.join(id, roomCode);
    guest.room.ready();
  }
  await until("all runner seats ready", () => [...clients].slice(1).every((p) => lead.room.slots[p.room.mySlot]?.state === WIRE_READY));
  tag(invite ? "ROOM_READY" : "ROOM_SMOKE", { channel: 1, id, name: summary.name, ...(invite ? { code: roomCode } : {}), bots: botCount });

  if (invite) {
    const botSlots = new Set(bots.map((bot) => bot.room.mySlot));
    await until("player joins and clicks Ready", () => lead.room.slots.some((s) => s.nick && !botSlots.has(s.slot) && s.state === WIRE_READY), 600000);
  }

  const started = new Set<number>();
  for (const p of clients) p.room.onStartGame = () => started.add(p.room.mySlot);
  await lead.room.start();
  await until("START_GAME", () => started.size === clients.size, 20000);
  await connectBattle([...clients], lead, lead);

  const first = new Map<string, PlayerState>();
  const moved = new Set<string>();
  const fired = new Set<string>();
  let relayedHits = 0;
  probe?.net?.onRemoteHit(() => relayedHits++);
  probe?.net?.onRemoteState((s) => {
    if (s.bot) return;
    const initial = first.get(s.id) ?? s;
    first.set(s.id, initial);
    if (Math.hypot(...s.pos.map((x, i) => x - initial.pos[i])) >= 2) moved.add(s.id);
    if (s.firing) fired.add(s.id);
  });

  await awaitBattle([...clients]);
  const simulation = startSimulation(bots, map, probe);
  try {
    if (probe) {
      await until("external AI moves, fires and lands a real hit", () => moved.size === botCount && fired.size >= 2 && relayedHits > 0 && simulation.stats.kills > 0, 60000);
      tag("EXTERNAL_OK", { clients: bots.length, navNodes: map.graph.size, remoteMoves: moved.size, remoteFires: fired.size, relayedHits, localBotSim: false });
    } else {
      tag("BATTLE_READY", { channel: 1, id, bots: bots.length, navNodes: map.graph.size });
      await wait(60000, undefined, { signal: controller.signal });
    }
    for (const p of clients) p.room.giveUp();
    await Promise.all([...clients].map((p) => p.room.leave()));
    tag("ROOM_CLOSED", { clients: clients.size });
  } finally {
    simulation.stop();
    tag("SIMULATION", simulation.stats);
  }
}

try {
  Object.assign(globalThis, { window: { location: { search: "", href: api.href } } });
  if (publicMode) {
    process.on("unhandledRejection", (err) => {
      tag("UNHANDLED_REJECTION", { error: err instanceof Error ? err.message : String(err) });
    });
    await serveChannel();
  }
  else if (observePublic || observeFill || observeFull) await checkPublicRoom();
  else await main();
} catch (error) {
  if (!controller.signal.aborted) throw error;
} finally {
  for (const p of clients) {
    p.net?.dispose();
    p.room.dispose();
    p.game.close();
  }
}
