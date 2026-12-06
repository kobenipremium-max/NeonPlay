import { test } from "node:test";
import assert from "node:assert/strict";

(globalThis as any).fetch = async () => ({ json: async () => ({ weapons: [] }) });
const { PbBattleNet } = await import("../battle.ts");
const { WIRE_LOAD, WIRE_READY } = await import("../roomClient.ts");

test("allocBotSlots allocates all 15 bots with exact lobby nicknames in a 16/16 simBot room", () => {
  const lobbyBots = Array.from({ length: 15 }, (_, i) => {
    const slot = i + 1;
    return { slot, team: (slot % 2) as 0 | 1, name: `VIPER_Pro${String(slot).padStart(2, "0")}` };
  });
  const slots = Array.from({ length: 18 }, (_, slot) => {
    if (slot === 0) return { slot, nick: "HumanLeader", state: WIRE_LOAD, team: 0, rank: 20 };
    const b = lobbyBots.find((x) => x.slot === slot);
    return b ? { slot, nick: b.name, state: WIRE_READY, team: b.team, rank: 30 } : { slot, nick: "", state: 0, team: slot % 2, rank: 0 };
  });
  const room: any = { mySlot: 0, slots, room: null, onDeath: null, onRespawnAck: null, leaderSlot: 0 };
  const roster = slots
    .filter((s) => s.state >= WIRE_LOAD)
    .map((s) => ({ slot: s.slot, name: s.nick || `slot ${s.slot + 1}`, team: (s.slot % 2) as 0 | 1 }));

  const net = new PbBattleNet({
    session: { uniqueRoomId: 1, roomSeed: 1, slot: 0, accountId: 1, signalTicket: "t" } as any,
    roster,
    room,
  });

  const teams = lobbyBots.map((b) => b.team);
  const allocated = net.allocBotSlots(teams, lobbyBots);
  assert.equal(allocated.length, 15);
  assert.deepEqual(
    [...allocated].sort((a, b) => a - b),
    Array.from({ length: 15 }, (_, i) => i + 1),
  );
  for (const b of lobbyBots) {
    assert.equal(b.slot % 2, b.team);
    assert.equal(net.botNameForSlot(b.slot), b.name);
  }
  net.dispose();
});

test("allocBotSlots stays defensive if caller passes WIRE_READY seats in roster", () => {
  const lobbyBots = Array.from({ length: 15 }, (_, i) => {
    const slot = i + 1;
    return { slot, team: (slot % 2) as 0 | 1, name: `RRQ_Ace${String(slot).padStart(2, "0")}` };
  });
  const slots = Array.from({ length: 18 }, (_, slot) => {
    if (slot === 0) return { slot, nick: "HumanLeader", state: WIRE_LOAD, team: 0, rank: 20 };
    const b = lobbyBots.find((x) => x.slot === slot);
    return b ? { slot, nick: b.name, state: WIRE_READY, team: b.team, rank: 30 } : { slot, nick: "", state: 0, team: slot % 2, rank: 0 };
  });
  const room: any = { mySlot: 0, slots, room: null, onDeath: null, onRespawnAck: null, leaderSlot: 0 };
  const staleRoster = slots
    .filter((s) => s.state >= 12)
    .map((s) => ({ slot: s.slot, name: s.nick, team: (s.slot % 2) as 0 | 1 }));

  const net = new PbBattleNet({
    session: { uniqueRoomId: 1, roomSeed: 1, slot: 0, accountId: 1, signalTicket: "t" } as any,
    roster: staleRoster,
    room,
  });

  const allocated = net.allocBotSlots(lobbyBots.map((b) => b.team), lobbyBots);
  assert.equal(allocated.length, 15);
  for (const b of lobbyBots) {
    assert.equal(net.botNameForSlot(b.slot), b.name);
  }
  net.dispose();
});
