import { jsonOnce } from "../jsonOnce.ts";
import { PB_CHARA, type DirSpeeds, type PbCharacter } from "./pbConfig.ts";

type CharacterRow = {
  ITEMID?: number;
  FrontMoveSpeed?: number; SideMoveSpeed?: number; DiagonalMoveSpeed?: number; BackMoveSpeed?: number;
  WalkFrontMove?: number; WalkSideMove?: number; WalkDiagonalMove?: number; WalkBackMove?: number;
  DamageRate?: Partial<Record<"Head" | "Body" | "Arm" | "Hand" | "Leg" | "Foot", number>>;
};

type CombatStats = Pick<PbCharacter, "run" | "walk" | "damageRate">;
let byItem = new Map<number, CombatStats>();
let loading: Promise<void> | undefined;

const positive = (value: number | undefined, fallback: number) =>
  value !== undefined && Number.isFinite(value) && value > 0 ? value : fallback;

function speeds(base: DirSpeeds, front?: number, side?: number, diagonal?: number, back?: number): DirSpeeds {
  return { front: positive(front, base.front), side: positive(side, base.side),
    diagonal: positive(diagonal, base.diagonal), back: positive(back, base.back) };
}

export function loadCharaCombat(): Promise<void> {
  return loading ??= jsonOnce<{ Character?: Record<string, CharacterRow> }>("/assets/cross/config/character.json")
    .then((doc) => {
      const stats = new Map<number, CombatStats>();
      for (const c of Object.values(doc.Character ?? {})) {
        const itemId = c.ITEMID;
        if (itemId === undefined || !Number.isInteger(itemId) || Math.floor(itemId / 100_000) !== 6) continue;
        const r = c.DamageRate, base = PB_CHARA.damageRate;
        stats.set(itemId, {
          run: speeds(PB_CHARA.run, c.FrontMoveSpeed, c.SideMoveSpeed, c.DiagonalMoveSpeed, c.BackMoveSpeed),
          walk: speeds(PB_CHARA.walk, c.WalkFrontMove, c.WalkSideMove, c.WalkDiagonalMove, c.WalkBackMove),
          damageRate: {
            head: positive(r?.Head, base.head), body: positive(r?.Body, base.body),
            arm: positive(r?.Arm, base.arm), hand: positive(r?.Hand, base.hand),
            leg: positive(r?.Leg, base.leg), foot: positive(r?.Foot, base.foot),
          },
        });
      }
      byItem = stats;
    })
    .catch((error) => {
      loading = undefined;
      console.warn("[charaCombat] character stats:", error);
    });
}

export function charaCombat(itemId?: number): CombatStats {
  return (itemId === undefined ? undefined : byItem.get(itemId)) ?? PB_CHARA;
}
