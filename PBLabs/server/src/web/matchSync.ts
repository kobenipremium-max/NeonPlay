// Game -> Go Dedicated Match Server (pb-match) HTTP sync bridge.
// Active only when PB_MATCH_SYNC_URL is configured; otherwise all helpers are fast no-ops so P2P remains untouched.
import { config } from "../config.ts";
import { KNUCKLE_STAGE } from "../../../src/game/respawnSelect.ts";
import type { Account } from "../shared/account.ts";
import { Team, type RoomModel, type SlotModel } from "../game/roomModel.ts";

const syncBase = () => (process.env.PB_MATCH_SYNC_URL ?? "").trim().replace(/\/+$/, "");
const publicUrl = () => (process.env.PB_MATCH_PUBLIC_URL ?? "").trim().replace(/\/+$/, "");

export function isDedicatedMatchEnabled(): boolean {
  return syncBase().length > 0;
}

export function dedicatedMatchPublicUrl(): string {
  return publicUrl();
}

function postInternal(path: string, body: unknown): void {
  const base = syncBase();
  if (!base) return;
  const headers: Record<string, string> = { "content-type": "application/json" };
  if (config.ticketSecret) headers["x-pb-node"] = config.ticketSecret;
  void fetch(`${base}${path}`, {
    method: "POST",
    headers,
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(2500),
  }).catch((err: unknown) => {
    console.warn(`[match-sync] POST ${path} failed:`, (err as Error)?.message ?? err);
  });
}

export function syncMatchRespawn(r: RoomModel, s: SlotModel, p: Account, isFirstRespawn: boolean): void {
  if (!syncBase() || !s.equipment) return;
  const e = s.equipment;
  const charaId = r.validateTeam(s.team, s.team) === Team.FR ? e.charaRedId : e.charaBlueId;
  postInternal("/internal/respawn", {
    uniqueRoomId: r.uniqueRoomId >>> 0,
    roomSeed: r.seed >>> 0,
    startTick: r.battleStart || Date.now(),
    type: isFirstRespawn ? 0 : 2,
    round: r.rounds,
    slot: s.id,
    respawnCount: s.spawnsCount & 0xff,
    accountId: Number(p.playerId & 0xffn),
    charaId,
    hpBonus: 0,
    c4SpeedKit: false,
    weapons: {
      primary: e.weaponPrimary,
      secondary: e.weaponSecondary,
      melee: e.weaponMelee,
      explosive: e.weaponExplosive,
      special: e.weaponSpecial,
    },
    accessory: e.accessoryId,
    barefistOnly: r.stage === KNUCKLE_STAGE,
    leaderSlot: r.leader,
  });
}

export function syncMatchEnd(r: RoomModel): void {
  if (!syncBase()) return;
  postInternal("/internal/end", {
    uniqueRoomId: r.uniqueRoomId >>> 0,
    roomSeed: r.seed >>> 0,
  });
}

export function syncMatchKick(key: string, slot: number): void {
  if (!syncBase()) return;
  postInternal("/internal/kick", { key, slot });
}

export function syncMatchLeader(r: RoomModel, leaderSlot: number): void {
  if (!syncBase()) return;
  postInternal("/internal/leader", {
    uniqueRoomId: r.uniqueRoomId >>> 0,
    roomSeed: r.seed >>> 0,
    leaderSlot,
  });
}
