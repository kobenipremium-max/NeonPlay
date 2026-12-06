#!/usr/bin/env python3
"""Generate idempotent PostgreSQL migration to upgrade PB Neon shop to the latest working catalog.

Sources:
  - Working asset manifests (weapons/complete-cross.json, chars/complete-cross.json, ui/complete-items-cross.json)
  - PB Sea v3.123 Shop.dat (authentic durations & normal prices)
  - Live system_shop / system_shop_effects snapshot (TSV exported read-only)

Rules:
  - Only enable items that have complete working client assets (plus class 27 berets which have icon/3D fallbacks).
  - Keep Major Title Berets (2700014..2700018) hidden from shop (earned exclusively via Major Title awards).
  - Keep GM-only Vest 90% (1700065) and event-only Fake Nick (1700186) hidden in system_shop_effects.
  - Replace sentinel price=1 slots with authentic Shop.dat pricing or clean standard PB tier pricing.
"""
import argparse
import json
import os
import struct
from pathlib import Path

MAJOR_TITLE_BERETS = {2700014, 2700015, 2700016, 2700017, 2700018}
HIDDEN_EFFECTS = {1700065, 1700186}
DEFAULT_PERIODS = [86400, 259200, 604800, 2592000]  # 1d, 3d, 7d, 30d

# Fallback normal PB pricing (ItemPriceMultiplier = 1) when neither Shop.dat nor DB has real (> 1) prices.
# (consume_type, counts, cash_list, gold_list)
FALLBACK_TIERS = {
    1: (2, DEFAULT_PERIODS, [170, 340, 510, 1700], [0, 0, 0, 0]),       # Primary
    2: (2, DEFAULT_PERIODS, [120, 240, 360, 1200], [0, 0, 0, 0]),       # Secondary
    3: (2, DEFAULT_PERIODS, [120, 240, 360, 1200], [0, 0, 0, 0]),       # Melee
    4: (2, DEFAULT_PERIODS, [100, 200, 300, 1000], [0, 0, 0, 0]),       # Explosive
    5: (2, DEFAULT_PERIODS, [150, 300, 450, 1500], [0, 0, 0, 0]),       # Special
    6: (2, DEFAULT_PERIODS, [200, 400, 600, 2000], [0, 0, 0, 0]),       # Character
    7: (2, DEFAULT_PERIODS, [150, 300, 450, 1500], [0, 0, 0, 0]),       # Head
    8: (2, DEFAULT_PERIODS, [150, 300, 450, 1500], [0, 0, 0, 0]),       # Mask
    27: (2, DEFAULT_PERIODS, [170, 340, 510, 1700], [0, 0, 0, 0]),      # Beret
    16: (2, DEFAULT_PERIODS, [180, 320, 600, 1800], [0, 0, 0, 0]),      # Maintenance
    18: (1, [1, 5], [150, 650], [0, 0]),                                 # Function
}


def sql_str(s: str) -> str:
    return "'" + s.replace("'", "''") + "'"


def read_tsv(path: Path) -> dict[int, list[str]]:
    raw = path.read_bytes()
    enc = "utf-16" if raw[:2] in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"
    out: dict[int, list[str]] = {}
    for line in raw.decode(enc).splitlines():
        parts = line.split("|")
        if parts and parts[0].strip().isdigit():
            out[int(parts[0])] = parts
    return out


def parse_shopdat(path: Path):
    d = path.read_bytes()
    magic, ng, ni, nr, nm, _ = struct.unpack_from("<6I", d, 0)
    o = 52
    sd_goods: dict[int, tuple[int, list[tuple[int, int, int, int]]]] = {}
    for i in range(ng):
        r = d[o + i * 210 : o + (i + 1) * 210]
        gid = struct.unpack_from("<I", r, 0)[0]
        vis = r[5]
        opts = []
        for k in range(12):
            gold, cash, _d2, period, code = struct.unpack_from("<IIIIB", r, 6 + k * 17)
            if gold or cash or period or code:
                opts.append((gold, cash, period, code))
        sd_goods[gid] = (vis, opts)
    o += ng * 210
    sd_items: dict[int, tuple[int, int, int]] = {}
    for i in range(ni):
        r = d[o + i * 11 : o + (i + 1) * 11]
        iid, auth, _b2, _b3, title, tf = struct.unpack("<IBBBBB2x", r)
        sd_items[iid] = (auth, title, tf)
    o += ni * 11 + nr * 16
    sd_match: dict[int, list[tuple[int, int]]] = {}
    for i in range(nm):
        g, iid, cnt, _ = struct.unpack_from("<IIII", d, o + i * 16)
        sd_match.setdefault(iid, []).append((g, cnt))
    return sd_goods, sd_items, sd_match


def parse_int_list(s: str) -> list[int]:
    out = []
    for part in s.split(","):
        part = part.strip()
        if part.lstrip("-").isdigit():
            out.append(int(part))
    return out


def valid_db_options(row: list[str]) -> list[tuple[int, int, int]]:
    cnts = parse_int_list(row[3])
    cashs = parse_int_list(row[4])
    golds = parse_int_list(row[5])
    n = min(len(cnts), len(cashs), len(golds))
    out = []
    for i in range(n):
        c, ca, go = cnts[i], cashs[i], golds[i]
        if c > 0 and (ca > 1 or go > 1):
            out.append((c, ca if ca > 1 else 0, go if go > 1 else 0))
    return out


def shopdat_options(item_id: int, sd_goods, sd_match) -> list[tuple[int, int, int]]:
    out: dict[int, tuple[int, int, int]] = {}
    for gid, cnt in sd_match.get(item_id, []):
        vis, opts = sd_goods.get(gid, (0, []))
        for gold, cash, _period, _code in opts:
            if cnt > 0 and (gold > 1 or cash > 1):
                g_val = gold if gold > 1 else 0
                c_val = cash if cash > 1 else 0
                prev = out.get(cnt)
                if prev is None or (c_val > 0 and prev[1] == 0):
                    out[cnt] = (cnt, c_val, g_val)
    return [out[k] for k in sorted(out)[:4]]


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--scratch", required=True)
    ap.add_argument("--shopdat", default=r"E:\Private Server\PB Sea v3.123\Shop.dat")
    ap.add_argument("--item-names", default=r"E:\Private Server\PB\PBLabs\src\lobby\state\data\itemNames.json")
    ap.add_argument("--out", default=r"E:\Private Server\PB\PBLabs\db\migrations\002_upgrade_shop_latest.sql")
    args = ap.parse_args()

    scratch = Path(args.scratch)
    weapons = set(json.loads((scratch / "weapons-complete.json").read_text(encoding="utf-8"))["complete"])
    chars = set(json.loads((scratch / "chars-complete.json").read_text(encoding="utf-8"))["complete"])
    items_data = json.loads((scratch / "items-complete.json").read_text(encoding="utf-8"))
    items = set(items_data["complete"])
    item_names_json = json.loads(Path(args.item_names).read_text(encoding="utf-8")).get("names", {})

    live_shop = read_tsv(scratch / "live_shop.tsv")
    live_eff = read_tsv(scratch / "live_shop_effects.tsv")
    sd_goods, sd_items, sd_match = parse_shopdat(Path(args.shopdat))

    # All working shop items: complete weapons + complete chars + complete parts/items + all non-title berets in DB
    shop_berets = {iid for iid in live_shop if iid // 100000 == 27 and iid not in MAJOR_TITLE_BERETS}
    target_ids = sorted((weapons | chars | items | shop_berets) - MAJOR_TITLE_BERETS)

    lines: list[str] = [
        "-- PB Neon Shop Latest Upgrade Migration (Working Assets Only)",
        "-- Generated by PBLabs/scripts/generateShopUpgradeSql.py",
        "-- Safe & idempotent: enables complete working items, normalizes sentinel prices, preserves Major Title Berets exclusivity.",
        "",
        "BEGIN;",
        "",
    ]

    stats = {"updated": 0, "inserted": 0, "berets_enabled": 0, "effects_enabled": 0, "already_ok": 0}

    for iid in target_ids:
        cls = iid // 100000
        # 16xxxxx maintenance items are sold via 17xxxxx coupons in system_shop_effects unless already in system_shop
        if cls == 16 and iid not in live_shop:
            continue

        row = live_shop.get(iid)
        db_opts = valid_db_options(row) if row else []
        sd_opts = shopdat_options(iid, sd_goods, sd_match)

        # Prefer valid DB options if complete, or Shop.dat options if DB was sentinel/incomplete, else tier fallback
        chosen_opts = db_opts if db_opts else sd_opts
        consume = int(row[2]) if row else (sd_items[iid][0] if iid in sd_items else FALLBACK_TIERS.get(cls, (2,))[0])
        if consume <= 0:
            consume = FALLBACK_TIERS.get(cls, (2,))[0]

        if not chosen_opts:
            tier_consume, t_cnts, t_cash, t_gold = FALLBACK_TIERS.get(cls, FALLBACK_TIERS[1])
            consume = tier_consume
            chosen_opts = list(zip(t_cnts, t_cash, t_gold))

        # Sort by count ascending and limit to 4 variants (matching pb-go shop.go max 4 variants)
        chosen_opts = sorted(chosen_opts, key=lambda x: x[0])[:4]
        cnt_str = ",".join(str(x[0]) for x in chosen_opts)
        cash_str = ",".join(str(x[1]) for x in chosen_opts)
        gold_str = ",".join(str(x[2]) for x in chosen_opts)

        if row is None:
            raw_entry = item_names_json.get(str(iid))
            if not raw_entry and iid not in sd_items:
                # Internal/un-named 18xxxxx item not sold in system_shop or Shop.dat
                continue
            raw_name = raw_entry[0] if raw_entry else f"Item {iid}"
            lines.append(
                f"UPDATE system_shop SET item_visible = true, item_consume = {consume}, "
                f"\"Item_count_list\" = {sql_str(cnt_str)}, price_cash_list = {sql_str(cash_str)}, price_gold_list = {sql_str(gold_str)} "
                f"WHERE item_id = {iid};"
            )
            lines.append(
                f"INSERT INTO system_shop (item_id, item_name, item_consume, \"Item_count_list\", price_cash_list, price_gold_list, shop_tag, item_visible, discount_percent, sale_type, title_requi) "
                f"SELECT {iid}, {sql_str(raw_name)}, {consume}, {sql_str(cnt_str)}, {sql_str(cash_str)}, {sql_str(gold_str)}, 0, true, 0, 2, 0 "
                f"WHERE NOT EXISTS (SELECT 1 FROM system_shop WHERE item_id = {iid});"
            )
            stats["inserted"] += 1
        else:
            needs_update = (
                row[7] != "t"
                or row[3] != cnt_str
                or row[4] != cash_str
                or row[5] != gold_str
                or int(row[2]) != consume
            )
            if needs_update:
                lines.append(
                    f"UPDATE system_shop SET item_visible = true, item_consume = {consume}, "
                    f"\"Item_count_list\" = {sql_str(cnt_str)}, price_cash_list = {sql_str(cash_str)}, price_gold_list = {sql_str(gold_str)} "
                    f"WHERE item_id = {iid};"
                )
                stats["updated"] += 1
                if cls == 27:
                    stats["berets_enabled"] += 1
            else:
                stats["already_ok"] += 1

    # Ensure Major Title Berets stay earned-only (not directly sold in shop)
    lines.append("")
    lines.append("-- Keep Major Title Berets earned exclusively via Major Title awards")
    lines.append(
        "UPDATE system_shop SET item_visible = false WHERE item_id IN ("
        + ", ".join(str(x) for x in sorted(MAJOR_TITLE_BERETS))
        + ");"
    )

    # Enable non-GM cash/effect coupons in system_shop_effects
    lines.append("")
    lines.append("-- Enable functional shop coupons (excluding GM-only Vest 90% and event-only Fake Nick)")
    for cid in sorted(live_eff):
        if cid in HIDDEN_EFFECTS:
            continue
        erow = live_eff[cid]
        if erow[7] != "t":
            lines.append(f"UPDATE system_shop_effects SET coupon_visible = true WHERE coupon_id = {cid};")
            stats["effects_enabled"] += 1

    lines.append("")
    lines.append("COMMIT;")
    lines.append("")

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text("\n".join(lines), encoding="utf-8")
    print(f"Wrote {out_path} ({len(lines)} lines)")
    print("Stats:", stats)


if __name__ == "__main__":
    main()
