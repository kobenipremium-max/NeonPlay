// PB Private Server Web API: VIP Shop, Free Coin, Daily Login Bonus, VIP Upgrade, and Redeem Codes.
import type http from "node:http";
import { pool } from "../db.ts";
import * as dao from "../shared/dao.ts";
import { ItemsModel } from "../shared/items.ts";
import * as pu from "../shared/playerUtils.ts";
import { pointCashAck } from "../auth/packets.ts";
import { onlineAccounts, type GameClient } from "../game/gameServer.ts";
import { AccountApiError } from "./accounts/accounts.ts";
import { storedToken } from "./accounts/token.ts";

export interface VipCatalogItem {
  itemId: number;
  name: string;
  category: string;
  days: number;
  cash: number;
  minVip: 0 | 1 | 2;
  note: string;
}

export const VIP_CATALOG: VipCatalogItem[] = [
  { itemId: 103063, name: "AUG A3 E-Sport", category: "Senjata Utama · AR", days: 30, cash: 15000, minVip: 0, note: "Akurasi tinggi & stabil untuk turnamen" },
  { itemId: 103130, name: "AUG A3 Gold Bloody", category: "Senjata Utama · AR", days: 30, cash: 30000, minVip: 1, note: "Edisi VIP Silver+ dengan skin Gold Bloody" },
  { itemId: 104005, name: "Kriss S.V Cupid", category: "Senjata Utama · SMG", days: 30, cash: 18000, minVip: 0, note: "Dual-SMG fire rate cepat jarak dekat" },
  { itemId: 104134, name: "OA-93", category: "Senjata Utama · SMG", days: 30, cash: 22000, minVip: 1, note: "Dual-SMG ringan eksklusif VIP Silver+" },
  { itemId: 104011, name: "P90 Ext.", category: "Senjata Utama · SMG", days: 30, cash: 12000, minVip: 0, note: "Magasin besar 50 peluru & laser dot" },
  { itemId: 105030, name: "Cheytac M200", category: "Senjata Utama · Sniper", days: 30, cash: 20000, minVip: 0, note: "Bolt-action damage tinggi untuk quick-scope" },
  { itemId: 105123, name: "Tactilite T2", category: "Senjata Utama · Sniper", days: 30, cash: 28000, minVip: 1, note: "Sniper ringan cepat eksklusif VIP Silver+" },
  { itemId: 105005, name: "L115A1", category: "Senjata Utama · Sniper", days: 30, cash: 14000, minVip: 0, note: "Sniper klasik favorit map jarak jauh" },
  { itemId: 301017, name: "Fang Blade", category: "Melee", days: 30, cash: 25000, minVip: 1, note: "Pisau dual-slash eksklusif VIP Silver+" },
  { itemId: 301004, name: "Amok Kukri", category: "Melee", days: 30, cash: 12000, minVip: 0, note: "Jangkauan tebasan lebar & cepat" },
  { itemId: 602009, name: "Hide", category: "Karakter · CT-Force", days: 30, cash: 20000, minVip: 0, note: "Karakter wanita hitbox ramping & lincah" },
];

export interface RedeemDef {
  label: string;
  gold?: number;
  cash?: number;
  vipTier?: 1 | 2;
}

export const REDEEM_CODES: Record<string, RedeemDef> = {
  PBLABS2026: { label: "Bonus Komunitas PBLabs", gold: 200000, cash: 100000 },
  STARTERPACK: { label: "Paket Pemula Private Server", gold: 150000, cash: 150000 },
  FREEVIP: { label: "Gratis VIP Silver (+250 EXP & +1.000 Gold/Match)", vipTier: 1 },
  VIPGOLD: { label: "Gratis VIP Gold (+500 EXP & +5.000 Gold/Match)", vipTier: 2 },
};

const FREE_COIN_GOLD = 50000;
const FREE_COIN_CASH = 25000;
const FREE_COIN_COOLDOWN_SEC = 600; // 10 menit
const DAILY_GOLD = 100000;
const DAILY_CASH = 50000;
const VIP_PRICES: Record<1 | 2, number> = { 1: 50000, 2: 120000 };

export async function ensurePrivateSchema(): Promise<void> {
  await pool.query(`
    CREATE TABLE IF NOT EXISTS pb_private_claims (
      player_id bigint NOT NULL,
      claim_key text NOT NULL,
      claimed_at timestamptz NOT NULL DEFAULT now(),
      PRIMARY KEY (player_id, claim_key)
    )
  `);
}

function jakartaDateKey(): string {
  return new Intl.DateTimeFormat("en-CA", {
    timeZone: "Asia/Jakarta",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(new Date());
}

interface AuthedRow {
  playerId: bigint;
  nickname: string;
  gold: number;
  cash: number;
  tags: number;
  vipTier: number;
}

async function authAccount(req: http.IncomingMessage): Promise<AuthedRow> {
  const hdr = req.headers.authorization;
  const token = hdr?.startsWith("Bearer ") ? hdr.slice(7).trim() : "";
  if (!token) throw new AccountApiError(401, "Sesi tidak ditemukan, silakan login ulang.");
  const r = await pool.query(
    `SELECT player_id, nickname, gold, cash, tags, pc_cafe FROM accounts WHERE token = $1 OR token = $2 LIMIT 1`,
    [storedToken(token), token],
  );
  if (!r.rowCount) throw new AccountApiError(401, "Sesi tidak valid, silakan login ulang.");
  const row = r.rows[0];
  return {
    playerId: BigInt(row.player_id),
    nickname: String(row.nickname ?? ""),
    gold: Number(row.gold ?? 0),
    cash: Number(row.cash ?? 0),
    tags: Number(row.tags ?? 0),
    vipTier: Number(row.pc_cafe ?? 0),
  };
}

function syncLiveAccount(playerId: bigint, gold: number, cash: number, vipTier?: number): void {
  const acc = onlineAccounts.get(playerId);
  if (!acc) return;
  acc.gold = gold;
  acc.cash = cash;
  if (vipTier !== undefined) acc.cafePC = vipTier;
  const session = (acc.connection as GameClient | null | undefined)?.session;
  if (session && !session.closed) session.send(pointCashAck(0, acc));
}

async function buildStatus(acc: AuthedRow) {
  const dailyKey = `daily:${jakartaDateKey()}`;
  const r = await pool.query(
    `SELECT claim_key, EXTRACT(EPOCH FROM claimed_at)::bigint AS ts
       FROM pb_private_claims
      WHERE player_id = $1 AND claim_key IN ('free_coin', $2) OR (player_id = $1 AND claim_key LIKE 'code:%')`,
    [String(acc.playerId), dailyKey],
  );
  let freeCoinNextAt = 0;
  let dailyClaimed = false;
  const redeemedCodes: string[] = [];
  const nowSec = Math.floor(Date.now() / 1000);
  for (const row of r.rows) {
    const k = String(row.claim_key);
    if (k === "free_coin") {
      const next = Number(row.ts) + FREE_COIN_COOLDOWN_SEC;
      if (next > nowSec) freeCoinNextAt = next * 1000;
    } else if (k === dailyKey) {
      dailyClaimed = true;
    } else if (k.startsWith("code:")) {
      redeemedCodes.push(k.slice(5));
    }
  }
  return {
    ok: true,
    nickname: acc.nickname,
    gold: acc.gold,
    cash: acc.cash,
    vipTier: acc.vipTier,
    freeCoin: {
      gold: FREE_COIN_GOLD,
      cash: FREE_COIN_CASH,
      cooldownSec: FREE_COIN_COOLDOWN_SEC,
      nextClaimAt: freeCoinNextAt,
    },
    dailyBonus: {
      gold: acc.vipTier >= 1 ? DAILY_GOLD * 2 : DAILY_GOLD,
      cash: acc.vipTier >= 1 ? DAILY_CASH * 2 : DAILY_CASH,
      claimedToday: dailyClaimed,
      vipMultiplier: acc.vipTier >= 1 ? 2 : 1,
    },
    vipPrices: VIP_PRICES,
    catalog: VIP_CATALOG,
    redeemedCodes,
    availableCodes: Object.entries(REDEEM_CODES).map(([code, def]) => ({
      code,
      label: def.label,
      claimed: redeemedCodes.includes(code),
    })),
  };
}

export async function handlePrivateApi(
  req: http.IncomingMessage,
  res: http.ServerResponse,
  pathname: string,
  readJsonBody: (req: http.IncomingMessage) => Promise<unknown>,
  sendJson: (res: http.ServerResponse, status: number, body: unknown) => void,
): Promise<void> {
  const acc = await authAccount(req);
  const pid = String(acc.playerId);

  if (req.method === "GET" && pathname === "/api/private/status") {
    res.setHeader("Cache-Control", "no-store");
    sendJson(res, 200, await buildStatus(acc));
    return;
  }

  if (req.method === "POST" && pathname === "/api/private/free-coin") {
    const upd = await pool.query(
      `INSERT INTO pb_private_claims (player_id, claim_key, claimed_at)
       VALUES ($1, 'free_coin', now())
       ON CONFLICT (player_id, claim_key) DO UPDATE
         SET claimed_at = now()
         WHERE pb_private_claims.claimed_at <= now() - ($2 * interval '1 second')
       RETURNING EXTRACT(EPOCH FROM claimed_at)::bigint AS ts`,
      [pid, FREE_COIN_COOLDOWN_SEC],
    );
    if (!upd.rowCount) {
      const st = await buildStatus(acc);
      throw new AccountApiError(429, `Free Coin masih cooldown. Coba lagi dalam ${Math.max(1, Math.ceil((st.freeCoin.nextClaimAt - Date.now()) / 1000))} detik.`);
    }
    const wallet = { playerId: acc.playerId, gold: acc.gold, cash: acc.cash, tags: acc.tags };
    await dao.addMoney(wallet, FREE_COIN_GOLD, FREE_COIN_CASH);
    syncLiveAccount(acc.playerId, wallet.gold, wallet.cash);
    sendJson(res, 200, {
      ok: true,
      message: `Berhasil klaim +${FREE_COIN_GOLD.toLocaleString("id-ID")} Gold & +${FREE_COIN_CASH.toLocaleString("id-ID")} Cash!`,
      gold: wallet.gold,
      cash: wallet.cash,
      nextClaimAt: (Number(upd.rows[0].ts) + FREE_COIN_COOLDOWN_SEC) * 1000,
    });
    return;
  }

  if (req.method === "POST" && pathname === "/api/private/daily-bonus") {
    const dailyKey = `daily:${jakartaDateKey()}`;
    const ins = await pool.query(
      `INSERT INTO pb_private_claims (player_id, claim_key) VALUES ($1, $2) ON CONFLICT DO NOTHING`,
      [pid, dailyKey],
    );
    if (!ins.rowCount) {
      throw new AccountApiError(409, "Bonus Harian hari ini sudah diklaim.");
    }
    const mult = acc.vipTier >= 1 ? 2 : 1;
    const gAdd = DAILY_GOLD * mult;
    const cAdd = DAILY_CASH * mult;
    const wallet = { playerId: acc.playerId, gold: acc.gold, cash: acc.cash, tags: acc.tags };
    await dao.addMoney(wallet, gAdd, cAdd);
    syncLiveAccount(acc.playerId, wallet.gold, wallet.cash);
    sendJson(res, 200, {
      ok: true,
      message: `Bonus Harian${mult > 1 ? " (2× VIP)" : ""}: +${gAdd.toLocaleString("id-ID")} Gold & +${cAdd.toLocaleString("id-ID")} Cash!`,
      gold: wallet.gold,
      cash: wallet.cash,
    });
    return;
  }

  if (req.method === "POST" && pathname === "/api/private/vip-upgrade") {
    const body = (await readJsonBody(req)) as { tier?: unknown };
    const tier = body.tier === 1 || body.tier === 2 ? body.tier : 0;
    if (!tier) throw new AccountApiError(400, "Tier VIP tidak valid.");
    if (acc.vipTier >= tier) throw new AccountApiError(400, "Akun kamu sudah memiliki tier VIP ini atau lebih tinggi.");
    const cost = VIP_PRICES[tier];
    const wallet = { playerId: acc.playerId, gold: acc.gold, cash: acc.cash, tags: acc.tags };
    if (!(await dao.addMoney(wallet, 0, -cost))) {
      throw new AccountApiError(400, `Cash tidak cukup (butuh ${cost.toLocaleString("id-ID")} Cash).`);
    }
    await pool.query(`UPDATE accounts SET pc_cafe = $1 WHERE player_id = $2`, [tier, pid]);
    syncLiveAccount(acc.playerId, wallet.gold, wallet.cash, tier);
    sendJson(res, 200, {
      ok: true,
      vipTier: tier,
      gold: wallet.gold,
      cash: wallet.cash,
      message: `Selamat! Status akun naik menjadi ${tier === 2 ? "VIP Gold" : "VIP Silver"}.`,
    });
    return;
  }

  if (req.method === "POST" && pathname === "/api/private/vip-buy") {
    const body = (await readJsonBody(req)) as { itemId?: unknown };
    const itemId = Number(body.itemId);
    const item = VIP_CATALOG.find((x) => x.itemId === itemId);
    if (!item) throw new AccountApiError(404, "Item VIP tidak ditemukan.");
    if (acc.vipTier < item.minVip) {
      throw new AccountApiError(403, `Item ini khusus ${item.minVip === 2 ? "VIP Gold" : "VIP Silver+"}. Silakan upgrade VIP dulu.`);
    }
    const wallet = { playerId: acc.playerId, gold: acc.gold, cash: acc.cash, tags: acc.tags };
    if (!(await dao.addMoney(wallet, 0, -item.cash))) {
      throw new AccountApiError(400, `Cash tidak cukup untuk membeli ${item.name} (${item.cash.toLocaleString("id-ID")} Cash).`);
    }
    const durationSec = item.days * 86400;
    const live = onlineAccounts.get(acc.playerId);
    let ok = false;
    if (live) {
      ok = await pu.tryCreateItem(new ItemsModel(item.itemId, item.name, 1, durationSec), live);
    } else {
      const ex = await pool.query(`SELECT object_id, equip FROM player_items WHERE owner_id = $1 AND id = $2 LIMIT 1`, [pid, item.itemId]);
      if (ex.rowCount) {
        await pool.query(`UPDATE player_items SET count = count + $1 WHERE object_id = $2`, [durationSec, String(ex.rows[0].object_id)]);
      } else {
        await pool.query(`INSERT INTO player_items(owner_id, id, name, count, equip) VALUES($1, $2, $3, $4, 1)`, [pid, item.itemId, item.name, durationSec]);
      }
      ok = true;
    }
    if (!ok) {
      await dao.addMoney(wallet, 0, item.cash);
      throw new AccountApiError(500, "Gagal menambahkan item ke Inventori.");
    }
    syncLiveAccount(acc.playerId, wallet.gold, wallet.cash);
    sendJson(res, 200, {
      ok: true,
      item,
      gold: wallet.gold,
      cash: wallet.cash,
      message: `${item.name} (${item.days} hari) berhasil dibeli! Masuk ulang channel/lobby jika belum muncul di Inventori.`,
    });
    return;
  }

  if (req.method === "POST" && pathname === "/api/private/redeem") {
    const body = (await readJsonBody(req)) as { code?: unknown };
    const code = typeof body.code === "string" ? body.code.trim().toUpperCase() : "";
    const def = REDEEM_CODES[code];
    if (!def) throw new AccountApiError(404, "Kode redeem tidak ditemukan atau sudah kedaluwarsa.");
    const ins = await pool.query(
      `INSERT INTO pb_private_claims (player_id, claim_key) VALUES ($1, $2) ON CONFLICT DO NOTHING`,
      [pid, `code:${code}`],
    );
    if (!ins.rowCount) throw new AccountApiError(409, `Kode ${code} sudah pernah digunakan di akun ini.`);
    const wallet = { playerId: acc.playerId, gold: acc.gold, cash: acc.cash, tags: acc.tags };
    if (def.gold || def.cash) await dao.addMoney(wallet, def.gold ?? 0, def.cash ?? 0);
    let nextVip = acc.vipTier;
    if (def.vipTier && def.vipTier > acc.vipTier) {
      nextVip = def.vipTier;
      await pool.query(`UPDATE accounts SET pc_cafe = $1 WHERE player_id = $2`, [nextVip, pid]);
    }
    syncLiveAccount(acc.playerId, wallet.gold, wallet.cash, nextVip);
    sendJson(res, 200, {
      ok: true,
      code,
      gold: wallet.gold,
      cash: wallet.cash,
      vipTier: nextVip,
      message: `Kode ${code} berhasil ditukar (${def.label})!`,
    });
    return;
  }

  throw new AccountApiError(404, "Endpoint private tidak ditemukan.");
}
