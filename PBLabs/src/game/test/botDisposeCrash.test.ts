import test from "node:test";
import assert from "node:assert/strict";
import { Scene, Vector3 } from "three";
import RAPIER from "@dimforge/rapier3d-compat";
import { Bot, resetBotFrameBudget, type BotHost } from "../bots.ts";
import { BOT_WEAPON } from "../weaponAdapter.ts";
import type { Actor, Team } from "../types.ts";

test("disposing a targeted bot does not trigger Rapier WASM unreachable in Bot.update or Bot.feet", async () => {
  await RAPIER.init();
  const world = new RAPIER.World({ x: 0, y: -9.81, z: 0 });
  // Flat floor so bots are grounded cleanly.
  const floorBody = world.createRigidBody(RAPIER.RigidBodyDesc.fixed().setTranslation(0, -0.5, 0));
  world.createCollider(RAPIER.ColliderDesc.cuboid(50, 0.5, 50), floorBody);
  world.step();

  let clock = 10.0;
  const actors = new Map<string, Actor>();
  const host: BotHost = {
    world,
    R: RAPIER,
    scene: new Scene(),
    nav: null,
    now: () => clock,
    canAct: () => true,
    actors: () => actors.values(),
    botFire: () => {},
    enemySpawns: (team: Team) => [{ name: "sp", feet: new Vector3(team === 0 ? -5 : 5, 0, 0), yaw: 0, team }],
  };

  const botA = new Bot(host, 0, "slot0", undefined, "BotA", BOT_WEAPON);
  const botB = new Bot(host, 1, "slot1", 0.8, "BotB", BOT_WEAPON);
  assert.equal(botA.skill, 0.85, "default bot skill should be 0.85 (Level 8-9)");

  actors.set(botA.id, botA);
  actors.set(botB.id, botB);
  botA.spawn({ name: "spA", feet: new Vector3(-4, 0, 0), yaw: 0, team: 0 }, 0);
  botB.spawn({ name: "spB", feet: new Vector3(4, 0, 0), yaw: Math.PI, team: 1 }, 0);

  // botA gets hit by botB -> sets botA.target = botB and evadeUntil > clock
  botA.onDamaged(botB, 10, "torso", new Vector3(4, 1.5, 0));

  // Dispose botB mid-match WITHOUT calling forgetActor first (worst-case dangling target test)
  botB.dispose();
  actors.delete(botB.id);

  assert.doesNotThrow(() => {
    for (let i = 0; i < 5; i++) {
      clock += 1 / 30;
      resetBotFrameBudget();
      botA.update(1 / 30);
      botB.update(1 / 30);
      botB.feet(new Vector3());
      botB.dispose();
      world.step();
    }
  });

  // Also verify explicit forgetActor works cleanly on another pair
  const botC = new Bot(host, 1, "slot3", 0.9, "BotC", BOT_WEAPON);
  actors.set(botC.id, botC);
  botC.spawn({ name: "spC", feet: new Vector3(4, 0, 2), yaw: Math.PI, team: 1 }, 0);
  botA.onDamaged(botC, 10, "torso", new Vector3(4, 1.5, 2));
  botA.forgetActor(botC);
  botC.dispose();
  actors.delete(botC.id);

  assert.doesNotThrow(() => {
    clock += 1 / 30;
    resetBotFrameBudget();
    botA.update(1 / 30);
    world.step();
  });

  botA.dispose();
  world.free();
});
