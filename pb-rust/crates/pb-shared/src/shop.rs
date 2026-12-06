use crate::account::Account;
use crate::dao::{as_bool, as_int, as_int64, as_str, as_u32, col, query_maps, DbVal};
use crate::data::zlib_compress;
use crate::items::{ItemsModel, ITEM_EQUIP_DURABLE};
use crate::rewards::item_price;
use crate::time::now_num;
use arc_swap::ArcSwap;
use bytes::Bytes;
use chrono::DateTime;
use chrono_tz::Tz;
use deadpool_postgres::Pool;
use pb_proto_pb::packet::Writer;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tracing::{info, warn};

pub const ITEM_TAG_NONE: i32 = 0;
pub const ITEM_TAG_NEW: i32 = 1;
pub const ITEM_TAG_HOT: i32 = 2;
pub const ITEM_TAG_EVENT: i32 = 3;
pub const ITEM_TAG_PC_CAFE: i32 = 4;
pub const ITEM_TAG_SALE: i32 = 5;

pub const SHOP_CHUNK_SIZE: usize = 8000;
pub const EMPTY_MD5_HEX: &str = "D41D8CD98F00B204E9800998ECF8427E";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GoodsItem {
    pub id: i32,
    pub price_gold: i32,
    pub price_cash: i32,
    pub auth_type: i32,
    pub buy_type2: i32,
    pub buy_type3: i32,
    pub title: i32,
    pub visibility: i32,
    pub star_gold: i32,
    pub star_cash: i32,
    pub tag: i32,
    pub item: ItemsModel,
}

impl GoodsItem {
    pub fn new() -> Self {
        Self {
            item: ItemsModel::new(0, "", ITEM_EQUIP_DURABLE, 0),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemsRepair {
    pub id: i32,
    pub point: i32,
    pub cash: i32,
    pub quantity: u32,
    pub enable: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ShopData {
    pub buffer: Bytes,
    pub items_count: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemsLimited {
    pub good_id: i32,
    pub item_id: i32,
    pub variant_index: i32,
    pub start_date: i64,
    pub end_date: i64,
    pub sale_type: i32,
    pub initial_stock: u32,
    pub remain: u32,
    pub enabled: bool,
    pub item_count: i32,
    pub cash_price: i32,
    pub gold_price: i32,
}

#[derive(Debug, Clone, Default)]
pub struct ShopCatalog {
    pub all: Vec<GoodsItem>,
    pub buyable: Vec<GoodsItem>,
    pub unique: HashMap<i32, GoodsItem>,
    pub repairs: Vec<ItemsRepair>,
    pub limited: Vec<ItemsLimited>,
    pub tags: HashMap<i32, bool>,
    pub set4p: i32,

    pub by_good_id: HashMap<i32, usize>,
    pub by_item_id: HashMap<i32, usize>,
    pub repairable_ids: HashSet<i32>,

    pub flash_sale_good_ids: Vec<i32>,
    pub flash_sale_start_date: u32,
    pub flash_sale_end_minute: i32,

    pub mt1: Vec<ShopData>,
    pub mt2: Vec<ShopData>,
    pub goods: Vec<ShopData>,
    pub items: Vec<ShopData>,
    pub item_repairs: Vec<ShopData>,
    pub total_goods: usize,
    pub total_items: usize,
    pub total_mt1: usize,
    pub total_mt2: usize,
    pub total_repairs: usize,

    pub packed_goods_ids: HashSet<i32>,
    pub packed_goods: Bytes,
    pub packed_items: Bytes,
    pub packed_repairs: Bytes,
    pub packed_mt1: Bytes,
    pub packed_mt2: Bytes,
    pub catalog_version: i32,

    // Pre-sliced 8000-byte packet chunks built once during load_shop for O(1) FullCatalog delivery.
    pub packets_items: Vec<Bytes>,
    pub packets_goods: Vec<Bytes>,
    pub packets_repairs: Vec<Bytes>,
    pub packets_battle_boxes: Vec<Bytes>,
    pub packet_flash_sale: Bytes,
    pub packets_mt1: Vec<Bytes>,
    pub packets_mt2: Vec<Bytes>,
    pub packet_catalog_version: Bytes,

    pub battle_boxes: Vec<ShopData>,
    pub total_boxes: usize,

    pub shop_dat_md5: String,
    pub shop_dat_size: usize,
}

/// Pure-Rust RFC 1321 MD5 digest formatted as uppercase 32-char hex.
pub fn md5_hex_upper(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(((data.len() + 8) / 64 + 1) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x6745_2301;
    let mut b0: u32 = 0xefcd_ab89;
    let mut c0: u32 = 0x98ba_dcfe;
    let mut d0: u32 = 0x1032_5476;

    for chunk in padded.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            let off = i * 4;
            *w = u32::from_le_bytes([
                chunk[off],
                chunk[off + 1],
                chunk[off + 2],
                chunk[off + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let tmp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = tmp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut digest = [0u8; 16];
    digest[0..4].copy_from_slice(&a0.to_le_bytes());
    digest[4..8].copy_from_slice(&b0.to_le_bytes());
    digest[8..12].copy_from_slice(&c0.to_le_bytes());
    digest[12..16].copy_from_slice(&d0.to_le_bytes());

    let mut hex = String::with_capacity(32);
    for b in digest {
        hex.push_str(&format!("{b:02X}"));
    }
    hex
}

pub fn csv_field(v: Option<&DbVal>) -> Vec<String> {
    let s = crate::dao::as_str(v).replace(';', ",");
    s.split(',').map(|p| p.trim().to_string()).collect()
}

fn try_int_str(s: &str) -> Option<i32> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let n = t.parse::<i64>().ok()?;
    if n > i64::from(i32::MAX) || n < i64::from(i32::MIN) {
        return None;
    }
    Some(n as i32)
}

fn try_uint_str(s: &str) -> Option<u32> {
    let mut t = s.trim();
    if t.is_empty() || t.starts_with('-') {
        return None;
    }
    t = t.strip_prefix('+').unwrap_or(t);
    let n = t.parse::<u64>().ok()?;
    if n > u64::from(u32::MAX) {
        return None;
    }
    Some(n as u32)
}

fn pad2_signed(n: i32) -> String {
    if n < 0 {
        format!("-{:02}", -n)
    } else {
        format!("{n:02}")
    }
}

fn shop_percentage(total: i32, pct: i32) -> i32 {
    total.wrapping_mul(pct) / 100
}

fn make_pages<T, F>(list: &[T], per: usize, size: usize, mut write: F) -> Vec<ShopData>
where
    F: FnMut(&mut [u8], usize, &T),
{
    let mut out = Vec::new();
    let mut p = 0usize;
    while p * per < list.len() {
        let start = p * per;
        let end = ((p + 1) * per).min(list.len());
        let part = &list[start..end];
        let mut buf = vec![0u8; part.len() * size];
        for (i, x) in part.iter().enumerate() {
            write(&mut buf, i * size, x);
        }
        out.push(ShopData {
            buffer: Bytes::from(buf),
            items_count: part.len(),
            offset: start,
        });
        p += 1;
    }
    out
}

fn put_le_u32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_le_u16(buf: &mut [u8], off: usize, v: u16) {
    buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn write_matching_record(buf: &mut [u8], o: usize, g: &GoodsItem) {
    put_le_u32(buf, o, g.id as u32);
    put_le_u32(buf, o + 4, g.item.id as u32);
    put_le_u32(buf, o + 8, g.item.count);
    put_le_u32(buf, o + 12, 0);
}

fn chunked_catalog_packets(op: u16, buf: &Bytes) -> Vec<Bytes> {
    let mut out = Vec::new();
    let total = buf.len() as u32;
    let mut off = 0usize;
    while off < buf.len() {
        let end = (off + SHOP_CHUNK_SIZE).min(buf.len());
        let c = &buf[off..end];
        let mut w = Writer::new(16 + c.len());
        w.write_h(op)
            .write_d(total)
            .write_d(off as u32)
            .write_d(c.len() as u32)
            .write_b(c);
        out.push(Bytes::from(w.into_bytes()));
        off = end;
    }
    out
}

fn build_flash_sale_packet(
    flash_ids: &[i32],
    start_date: u32,
    end_minute: i32,
) -> Bytes {
    let mut w = Writer::new(128);
    w.write_h(1120);
    if flash_ids.is_empty() || start_date == 0 || end_minute <= 0 {
        w.write_d(0);
        return Bytes::from(w.into_bytes());
    }
    let mut e = [0u8; 121];
    e[0] = 0x0d;
    e[4..8].copy_from_slice(&start_date.to_le_bytes());
    e[18] = 1;
    e[20] = 1;
    let em = end_minute as u32;
    e[22..26].copy_from_slice(&em.to_le_bytes());
    let n = flash_ids.len().min(3);
    e[26] = n as u8;
    for (i, &gid) in flash_ids.iter().take(n).enumerate() {
        let id = gid as u32;
        e[27 + 4 * i..31 + 4 * i].copy_from_slice(&id.to_le_bytes());
    }
    e[120] = 0x38;
    w.write_d(1).write_b(&e);
    Bytes::from(w.into_bytes())
}

impl ShopCatalog {
    fn is_repairable_item(&self, id: i32) -> bool {
        self.repairable_ids.contains(&id)
    }

    fn add_good(&mut self, g: GoodsItem, capped: bool, junk: bool, emitted: &mut usize) {
        if g.visibility != 2 && g.visibility != 4 {
            if !capped {
                self.buyable.push(g.clone());
            } else if !junk && *emitted < 4 {
                self.buyable.push(g.clone());
                *emitted += 1;
            }
        }
        if !self.unique.contains_key(&g.item.id) && g.auth_type > 0 {
            if g.visibility == 4 {
                self.set4p += 1;
            }
            self.unique.insert(g.item.id, g.clone());
        }
        let idx = self.all.len();
        self.by_good_id.entry(g.id).or_insert(idx);
        self.by_item_id.entry(g.item.id).or_insert(idx);
        self.all.push(g);
    }

    async fn load_repairable_items(&mut self, pool: &Pool, typ: i32) {
        let rows = match query_maps(pool, "SELECT * FROM system_shop_repair", &[]).await {
            Ok(r) => r,
            Err(e) => {
                warn!("[shop] LoadRepairableItems: {e}");
                return;
            }
        };
        for x in rows {
            let r = ItemsRepair {
                id: as_int(x.get("item_id")),
                point: as_int(x.get("price_gold")),
                cash: as_int(x.get("price_cash")),
                quantity: as_u32(x.get("quantity")),
                enable: as_bool(x.get("repairable")),
            };
            if typ == 1 && r.enable && r.quantity <= 100 {
                self.repairable_ids.insert(r.id);
                self.repairs.push(r);
            }
        }
    }

    async fn load_shop_items(&mut self, pool: &Pool, typ: i32) {
        let rows = match query_maps(pool, "SELECT * FROM system_shop", &[]).await {
            Ok(r) => r,
            Err(e) => {
                warn!("[shop] LoadShopItems: {e}");
                return;
            }
        };
        for x in rows {
            let item_id = as_int(x.get("item_id"));
            let counts = csv_field(col(&x, "item_count_list"));
            let mut cash = csv_field(x.get("price_cash_list"));
            let mut gold = csv_field(x.get("price_gold_list"));
            let codes = csv_field(x.get("variant_code_list"));
            let n = counts.len();
            while cash.len() < n {
                cash.push("0".to_string());
            }
            while gold.len() < n {
                gold.push("0".to_string());
            }
            let mut has_priced = false;
            for p in 0..n {
                let pc = try_int_str(&cash[p]).unwrap_or(0);
                let pg = try_int_str(&gold[p]).unwrap_or(0);
                if pc > 0 || pg > 0 {
                    has_priced = true;
                }
            }
            let mut emitted = 0usize;
            for (vi, count_str) in counts.iter().enumerate() {
                let idx = vi + 1;
                let Some(cnt) = try_uint_str(count_str) else {
                    continue;
                };
                let Some(pc) = try_int_str(&cash[vi]) else {
                    continue;
                };
                let Some(pg) = try_int_str(&gold[vi]) else {
                    continue;
                };
                let cat = item_id / 100_000;
                let special = matches!(cat, 22 | 26 | 36 | 37 | 40);
                let mut suffix = if special {
                    "00".to_string()
                } else {
                    pad2_signed(idx as i32)
                };
                if codes.len() >= idx {
                    if let Some(vc) = try_int_str(&codes[vi]) {
                        suffix = pad2_signed(vc);
                    }
                }
                let Some(gid) = try_int_str(&format!("{item_id}{suffix}")) else {
                    continue;
                };
                let mut g = GoodsItem::new();
                g.id = gid;
                g.price_gold = item_price(pg);
                g.price_cash = item_price(pc);
                g.visibility = if as_bool(x.get("item_visible")) { 0 } else { 4 };
                let mut disc = as_int(x.get("discount_percent"));
                if g.visibility == 4 {
                    disc = 0;
                }
                if disc > 0 && g.price_cash > 1 {
                    g.star_cash = g.price_cash.wrapping_mul(255);
                    g.price_cash = shop_percentage(g.price_cash, disc);
                }
                if disc > 0 && g.price_gold > 1 {
                    g.star_gold = g.price_gold.wrapping_mul(255);
                    g.price_gold = shop_percentage(g.price_gold, disc);
                }
                let tag = as_int(x.get("shop_tag"));
                g.tag = tag & 0xff;
                if (1..=255).contains(&tag) {
                    self.tags.insert(tag, true);
                }
                g.title = as_int(x.get("title_requi"));
                g.auth_type = as_int(x.get("item_consume"));
                g.buy_type2 = if g.auth_type == 2 {
                    1
                } else if self.is_repairable_item(item_id) {
                    2
                } else {
                    1
                };
                g.buy_type3 = if g.auth_type == 1 { 2 } else { 1 };
                g.item.set_item_id(item_id);
                let name = as_str(x.get("item_name"));
                g.item.name = match g.auth_type {
                    1 => format!("{name} ({cnt} qty)"),
                    2 => format!("{name} ({} hours)", cnt / 3600),
                    _ => name,
                };
                g.item.count = cnt;
                let junk = g.price_cash == 0 && g.price_gold == 0 && has_priced;
                if typ == 1 || (typ == 2 && (cat == 16 || g.visibility == 4)) {
                    self.add_good(g, true, junk, &mut emitted);
                }
            }
        }
    }

    async fn load_shop_effects(&mut self, pool: &Pool, typ: i32) {
        let rows = match query_maps(pool, "SELECT * FROM system_shop_effects", &[]).await {
            Ok(r) => r,
            Err(e) => {
                warn!("[shop] LoadShopEffects: {e}");
                return;
            }
        };
        for x in rows {
            let coupon_id = as_int(x.get("coupon_id"));
            if coupon_id == 1700017 {
                continue; // Dropped weapons are available to all players.
            }
            let days = csv_field(x.get("coupon_count_day_list"));
            let cash = csv_field(x.get("price_cash_list"));
            let gold = csv_field(x.get("price_gold_list"));
            if days.len() != cash.len() || days.len() != gold.len() {
                continue;
            }
            let cs = coupon_id.to_string();
            if cs.len() < 7 {
                continue;
            }
            for (vi, d_str) in days.iter().enumerate() {
                let idx = vi + 1;
                let Some(mut day_count) = try_int_str(d_str) else {
                    continue;
                };
                let Some(pc) = try_int_str(&cash[vi]) else {
                    continue;
                };
                let Some(pg) = try_int_str(&gold[vi]) else {
                    continue;
                };
                if day_count >= 100 {
                    day_count = 100;
                }
                let Some(item_id) = try_int_str(&format!("{}{}{}", &cs[0..2], pad2_signed(day_count), &cs[4..7])) else {
                    continue;
                };
                let Some(gid) = try_int_str(&format!("{coupon_id}{}", pad2_signed(idx as i32))) else {
                    continue;
                };
                let mut g = GoodsItem::new();
                g.id = gid;
                g.price_gold = item_price(pg);
                g.price_cash = item_price(pc);
                let disc = as_int(x.get("discount_percent"));
                if disc > 0 && g.price_cash > 1 {
                    g.star_cash = g.price_cash.wrapping_mul(255);
                    g.price_cash = shop_percentage(g.price_cash, disc);
                }
                if disc > 0 && g.price_gold > 1 {
                    // C# quirk preserved verbatim from shop.ts:158
                    g.price_gold = g.price_gold.wrapping_mul(255);
                    g.price_gold = shop_percentage(g.price_gold, disc);
                }
                let mut tag = as_int(x.get("shop_tag"));
                if coupon_id == 1700034 && tag == ITEM_TAG_PC_CAFE {
                    tag = 0; // C4 Speed Kit is offered in the regular shop.
                }
                g.tag = tag & 0xff;
                if (1..=255).contains(&tag) {
                    self.tags.insert(tag, true);
                }
                g.auth_type = 1;
                g.buy_type2 = 1;
                g.buy_type3 = 2;
                g.visibility = if as_bool(x.get("coupon_visible")) { 0 } else { 4 };
                g.item.set_item_id(item_id);
                g.item.name = format!("{} ({day_count} days)", as_str(x.get("coupon_name")));
                g.item.count = 1;
                let mut dummy = 0usize;
                if typ == 1 || (typ == 2 && item_id / 100_000 == 16) {
                    self.add_good(g, false, false, &mut dummy);
                }
            }
        }
    }

    async fn load_shop_sets(&self, pool: &Pool) {
        match query_maps(
            pool,
            "SELECT count(*) AS n FROM system_shop_sets WHERE visible = 'True'",
            &[],
        )
        .await
        {
            Ok(rows) => {
                if let Some(first) = rows.first() {
                    let n = as_int(first.get("n"));
                    if n > 0 {
                        warn!("[shop] WARNING {n} visible system_shop_sets (set goods not ported)");
                    }
                }
            }
            Err(e) => warn!("[shop] LoadShopSets: {e}"),
        }
    }

    async fn load_limited_items(&mut self, pool: &Pool) {
        self.limited.clear();
        let rows = match query_maps(
            pool,
            "SELECT * FROM system_shop WHERE count_limited IS NOT NULL AND count_limited > 0",
            &[],
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                warn!("[shop] LoadLimitedItems: {e}");
                return;
            }
        };
        for x in rows {
            let item_id = as_int(x.get("item_id"));
            let cat = item_id / 100_000;
            let suf = if matches!(cat, 22 | 26 | 36 | 37 | 40) {
                "00"
            } else {
                "01"
            };
            let Some(gid) = try_int_str(&format!("{item_id}{suf}")) else {
                continue;
            };
            let stock = as_u32(x.get("count_limited"));
            let sale_type = match x.get("sale_type") {
                Some(DbVal::Null) | None => 2,
                v => as_int(v),
            };
            let cnt = csv_field(col(&x, "item_count_list"))
                .first()
                .and_then(|s| try_int_str(s))
                .unwrap_or(0);
            let cash = csv_field(x.get("price_cash_list"))
                .first()
                .and_then(|s| try_int_str(s))
                .unwrap_or(0);
            let gold = csv_field(x.get("price_gold_list"))
                .first()
                .and_then(|s| try_int_str(s))
                .unwrap_or(0);
            self.limited.push(ItemsLimited {
                good_id: gid,
                item_id,
                variant_index: 1,
                start_date: as_int64(x.get("start_date")),
                end_date: as_int64(x.get("end_date")),
                sale_type,
                initial_stock: stock,
                remain: stock,
                enabled: true,
                item_count: cnt,
                cash_price: item_price(cash),
                gold_price: item_price(gold),
            });
        }
    }

    async fn load_flash_sale(&mut self, pool: &Pool, now_t: &DateTime<Tz>) {
        self.flash_sale_good_ids.clear();
        self.flash_sale_start_date = 0;
        self.flash_sale_end_minute = 0;
        let now = i64::from(now_num(now_t, "yyMMddHHmm"));
        let rows = match query_maps(
            pool,
            "SELECT l.item_id, l.variant_index, l.start_date, l.end_date, s.variant_code_list
               FROM system_shop_limited l
               JOIN system_shop s ON s.item_id = l.item_id
              WHERE l.enabled = TRUE AND s.item_visible = TRUE
                AND l.start_date <= $1 AND l.end_date >= $1
              ORDER BY l.id LIMIT 3",
            &[&now],
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                warn!("[shop] LoadFlashSale: {e}");
                return;
            }
        };
        let mut ids = Vec::new();
        let mut start = 0i64;
        let mut end = 0i64;
        for x in rows {
            let raw_codes = as_str(x.get("variant_code_list"));
            let codes: Vec<&str> = raw_codes.split(',').collect();
            let mut vi = as_int(x.get("variant_index"));
            if vi < 1 || (vi as usize) > codes.len() {
                vi = 1;
            }
            let Some(code) = codes.get((vi - 1) as usize).and_then(|s| try_int_str(s)) else {
                continue;
            };
            ids.push(as_int(x.get("item_id")) * 100 + code);
            let sd = as_int64(x.get("start_date"));
            let ed = as_int64(x.get("end_date"));
            if start == 0 || sd < start {
                start = sd;
            }
            if end == 0 || ed < end {
                end = ed;
            }
        }
        if ids.is_empty() {
            return;
        }
        self.flash_sale_good_ids = ids;
        self.flash_sale_start_date = start as u32;
        self.flash_sale_end_minute = if end / 10_000 > now / 10_000 {
            1439
        } else {
            (((end % 10_000) / 100) * 60 + (end % 100)) as i32
        };
    }

    fn build_matching(&mut self) {
        let mut priced: HashSet<i32> = HashSet::new();
        for g in &self.all {
            if g.price_cash > 0 || g.price_gold > 0 {
                priced.insert(g.item.id);
            }
        }
        let eligible = |g: &GoodsItem| -> bool {
            g.visibility != 4
                && (g.price_cash > 0 || g.price_gold > 0 || !priced.contains(&g.item.id))
        };
        let matches_filter = |g: &GoodsItem, f: i32| -> bool {
            eligible(g)
                && (g.tag != ITEM_TAG_PC_CAFE || f != 0)
                && ((g.tag == ITEM_TAG_PC_CAFE && f > 0) || g.visibility != 2)
        };

        let mut mt1: Vec<&GoodsItem> = Vec::new();
        let mut goods: Vec<&GoodsItem> = Vec::new();
        let mut mt2: Vec<&GoodsItem> = Vec::new();
        for g in &self.all {
            if g.item.count == 0 {
                continue;
            }
            if matches_filter(g, 0) {
                mt1.push(g);
            }
            if g.visibility < 2 || g.visibility == 4 {
                goods.push(g);
            }
            if matches_filter(g, 1) {
                mt2.push(g);
            }
        }
        self.total_mt1 = mt1.len();
        self.total_goods = goods.len();
        self.total_mt2 = mt2.len();

        self.mt1 = make_pages(&mt1, 500, 16, |buf, o, g| write_matching_record(buf, o, g));
        self.mt2 = make_pages(&mt2, 500, 16, |buf, o, g| write_matching_record(buf, o, g));
        self.goods = make_pages(&goods, 50, 128, |buf, o, g| {
            put_le_u32(buf, o, g.id as u32);
            buf[o + 4] = 1;
            buf[o + 5] = if g.visibility == 4 { 4 } else { 1 };
            put_le_u32(buf, o + 6, g.price_gold as u32);
            put_le_u32(buf, o + 10, g.price_cash as u32);
            buf[o + 18] = g.tag as u8;
            let star = if g.star_cash > 0 {
                g.star_cash
            } else if g.star_gold > 0 {
                g.star_gold
            } else {
                0
            };
            put_le_u32(buf, o + 22, star as u32);
        });
    }

    fn build_unique_and_repairs(&mut self) {
        let mut uniq: Vec<&GoodsItem> = self.unique.values().collect();
        uniq.sort_by_key(|g| g.item.id);
        let filtered: Vec<&GoodsItem> = uniq
            .into_iter()
            .filter(|g| g.visibility != 1 && g.visibility != 3)
            .collect();

        self.total_items = filtered.len();
        self.items = make_pages(&filtered, 800, 11, |buf, o, g| {
            put_le_u32(buf, o, g.item.id as u32);
            buf[o + 4] = g.auth_type as u8;
            buf[o + 5] = g.buy_type2 as u8;
            buf[o + 6] = g.buy_type3 as u8;
            buf[o + 7] = g.title as u8;
            if g.title != 0 {
                buf[o + 8] = 2;
            }
        });

        let div = |a: i32, b: i32| -> u32 {
            if b == 0 {
                0x8000_0000 // int32::MIN matching JS -2147483648
            } else {
                (a / b) as u32
            }
        };
        self.total_repairs = self.repairs.len();
        self.item_repairs = make_pages(&self.repairs, 100, 16, |buf, o, r| {
            put_le_u32(buf, o, r.id as u32);
            put_le_u32(buf, o + 4, div(r.point, r.quantity as i32));
            put_le_u32(buf, o + 8, div(r.cash, r.quantity as i32));
            put_le_u32(buf, o + 12, r.quantity);
        });
    }

    fn build_packed(&mut self) {
        let limit = self.buyable.len().min(20000);
        let list = &self.buyable[..limit];
        let mut raw = vec![0u8; list.len() * 210];
        let opt = |buf: &mut [u8], o: usize, k: usize, gold: i32, cash: i32, code: u8| {
            let b = o + 6 + k * 17;
            put_le_u32(buf, b, gold as u32);
            put_le_u32(buf, b + 4, cash as u32);
            buf[b + 16] = code;
        };

        self.packed_goods_ids = HashSet::with_capacity(list.len());
        let flash_set: HashSet<i32> = self.flash_sale_good_ids.iter().copied().collect();

        for (i, g) in list.iter().enumerate() {
            self.packed_goods_ids.insert(g.id);
            let o = i * 210;
            put_le_u32(&mut raw, o, g.id as u32);
            raw[o + 4] = 1;
            raw[o + 5] = if g.visibility == 4 { 4 } else { 1 };
            opt(&mut raw, o, 0, g.price_gold, g.price_cash, 0);
            raw[o + 22] = g.tag as u8;
            if flash_set.contains(&g.id) {
                let full_gold = if g.star_gold > 0 {
                    g.star_gold / 255
                } else {
                    g.price_gold
                };
                let full_cash = if g.star_cash > 0 {
                    g.star_cash / 255
                } else {
                    g.price_cash
                };
                let promo = if g.price_gold > 0 {
                    g.price_gold
                } else {
                    g.price_cash
                };
                let full = if full_gold > 0 {
                    full_gold
                } else {
                    full_cash
                };
                opt(&mut raw, o, 6, promo, g.price_cash, 0);
                opt(&mut raw, o, 7, full, full_cash, 0);
                raw[o + 22] = g.tag as u8;
            }
        }
        self.packed_goods = Bytes::from(zlib_compress(&raw));

        let rows_buf = |chunks: &[ShopData], count: usize, max_count: usize, size: usize| -> Vec<u8> {
            let c = count.min(max_count);
            let mut out = vec![0u8; c * size];
            for ch in chunks {
                let dst = ch.offset * size;
                if dst >= out.len() {
                    continue;
                }
                let take = ch.buffer.len().min(out.len() - dst);
                out[dst..dst + take].copy_from_slice(&ch.buffer[..take]);
            }
            out
        };

        self.packed_items = Bytes::from(zlib_compress(&rows_buf(
            &self.items,
            self.total_items,
            16000,
            11,
        )));
        self.packed_repairs = Bytes::from(zlib_compress(&rows_buf(
            &self.item_repairs,
            self.total_repairs,
            16000,
            16,
        )));
        self.packed_mt1 = Bytes::from(zlib_compress(&rows_buf(
            &self.mt1,
            self.total_mt1,
            30000,
            16,
        )));
        self.packed_mt2 = Bytes::from(zlib_compress(&rows_buf(
            &self.mt2,
            self.total_mt2,
            30000,
            16,
        )));

        let mut h: u32 = 2_166_136_261;
        for buf in [&self.packed_items, &self.packed_goods, &self.packed_mt1] {
            for &b in buf.iter() {
                h = (h ^ u32::from(b)).wrapping_mul(16_777_619);
            }
        }
        let mut v = h as i32;
        if v == 0 {
            v = 1;
        }
        self.catalog_version = v;

        // Pre-slice 8000-byte packet chunks for zero-copy O(1) cloning in FullCatalog.
        self.packets_items = chunked_catalog_packets(1039, &self.packed_items);
        self.packets_goods = chunked_catalog_packets(1037, &self.packed_goods);
        self.packets_repairs = chunked_catalog_packets(1075, &self.packed_repairs);
        self.packets_mt1 = chunked_catalog_packets(1042, &self.packed_mt1);
        self.packets_mt2 = chunked_catalog_packets(1042, &self.packed_mt2);
        self.packet_flash_sale = build_flash_sale_packet(
            &self.flash_sale_good_ids,
            self.flash_sale_start_date,
            self.flash_sale_end_minute,
        );
        let mut ver_w = Writer::new(8);
        ver_w.write_h(1041).write_d(self.catalog_version as u32);
        self.packet_catalog_version = Bytes::from(ver_w.into_bytes());
    }

    async fn load_battle_boxes(&mut self, pool: &Pool) {
        let rows = match query_maps(
            pool,
            "SELECT coupon_id, require_tags FROM system_battle_boxes ORDER BY coupon_id ASC",
            &[],
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                warn!("[shop] loadBattleBoxes: {e}");
                return;
            }
        };
        let mut seen = HashSet::new();
        let mut boxes: Vec<(i32, i32)> = Vec::new();
        for x in rows {
            let id = as_int(x.get("coupon_id"));
            if seen.insert(id) {
                boxes.push((id, as_int(x.get("require_tags"))));
            }
        }
        self.total_boxes = boxes.len();
        self.battle_boxes = make_pages(&boxes, 100, 11, |buf, o, &(coupon_id, require_tags)| {
            put_le_u32(buf, o, coupon_id as u32);
            put_le_u16(buf, o + 4, require_tags as u16);
        });
        self.packets_battle_boxes = self
            .battle_boxes
            .iter()
            .map(|p| {
                let mut w = Writer::new(32 + p.buffer.len());
                w.write_h(7426)
                    .write_d(self.total_boxes as u32)
                    .write_d(p.items_count as u32)
                    .write_d(p.offset as u32)
                    .write_b(&p.buffer)
                    .write_d(585);
                Bytes::from(w.into_bytes())
            })
            .collect();
    }

    async fn load_type(&mut self, pool: &Pool, typ: i32, now: &DateTime<Tz>) {
        self.load_repairable_items(pool, typ).await;
        self.load_shop_items(pool, typ).await;
        self.load_shop_effects(pool, typ).await;
        self.load_shop_sets(pool).await;
        self.load_limited_items(pool).await;
        self.load_flash_sale(pool, now).await;
        if typ != 1 {
            return;
        }
        self.build_matching();
        self.build_unique_and_repairs();
        self.build_packed();
    }

    fn load_shop_dat(&mut self, data_dir: Option<&Path>) {
        self.shop_dat_md5 = EMPTY_MD5_HEX.to_string();
        self.shop_dat_size = 0;
        let Some(dir) = data_dir else {
            return;
        };
        if let Ok(raw) = fs::read(dir.join("Raws").join("Shop.dat")) {
            self.shop_dat_size = raw.len();
            self.shop_dat_md5 = md5_hex_upper(&raw);
        }
    }
}

#[derive(Debug)]
pub struct ShopStore {
    inner: ArcSwap<ShopCatalog>,
}

impl Default for ShopStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ShopStore {
    pub fn new() -> Self {
        let mut cat = ShopCatalog::default();
        cat.shop_dat_md5 = EMPTY_MD5_HEX.to_string();
        cat.packet_flash_sale = build_flash_sale_packet(&[], 0, 0);
        let mut ver_w = Writer::new(8);
        ver_w.write_h(1041).write_d(0);
        cat.packet_catalog_version = Bytes::from(ver_w.into_bytes());
        Self {
            inner: ArcSwap::from_pointee(cat),
        }
    }

    /// Lock-free O(1) snapshot access.
    pub fn snapshot(&self) -> Arc<ShopCatalog> {
        self.inner.load_full()
    }

    /// Inserts a packed good id into the active snapshot (primarily for tests).
    pub fn insert_packed_good_for_test(&self, good_id: i32) {
        let mut next = (*self.inner.load_full()).clone();
        next.packed_goods_ids.insert(good_id);
        self.inner.store(Arc::new(next));
    }

    pub async fn load_shop(&self, pool: &Pool, now: &DateTime<Tz>) {
        self.load_shop_with_data_dir(pool, None, now).await;
    }

    pub async fn load_shop_with_data_dir(
        &self,
        pool: &Pool,
        data_dir: Option<&Path>,
        now: &DateTime<Tz>,
    ) {
        let mut cat = ShopCatalog::default();
        cat.load_shop_dat(data_dir);
        cat.load_type(pool, 1, now).await;
        cat.load_type(pool, 2, now).await;
        cat.load_battle_boxes(pool).await;
        info!(
            "[shop] {} goods, {} buyable, {} unique, packed goods {}, items {}, mt1 {}, mt2 {}, repairs {}, catalog {}, md5 {}",
            cat.all.len(),
            cat.buyable.len(),
            cat.unique.len(),
            cat.packed_goods_ids.len(),
            cat.total_items,
            cat.total_mt1,
            cat.total_mt2,
            cat.total_repairs,
            cat.catalog_version,
            cat.shop_dat_md5
        );
        self.inner.store(Arc::new(cat));
    }

    pub fn get_good(&self, good_id: i32) -> Option<GoodsItem> {
        if good_id == 0 {
            return None;
        }
        let snap = self.inner.load();
        snap.by_good_id
            .get(&good_id)
            .and_then(|&idx| snap.all.get(idx))
            .cloned()
    }

    pub fn get_good_by_item_id(&self, item_id: i32) -> Option<GoodsItem> {
        if item_id == 0 {
            return None;
        }
        let snap = self.inner.load();
        snap.by_item_id
            .get(&item_id)
            .and_then(|&idx| snap.all.get(idx))
            .cloned()
    }

    pub fn is_packed_good(&self, good_id: i32) -> bool {
        good_id != 0 && self.inner.load().packed_goods_ids.contains(&good_id)
    }

    pub fn is_repairable(&self, id: i32) -> bool {
        self.inner.load().is_repairable_item(id)
    }

    pub fn shop_dat_md5(&self) -> String {
        self.inner.load().shop_dat_md5.clone()
    }

    /// Returns the full pre-sliced catalog packet sequence (`1039`, `1037`, `1075`, `7426`, `1120`, `1042`, `1041`).
    /// Each chunk is a `bytes::Bytes` pointer clone (`O(1)`, zero payload buffer copying).
    pub fn full_catalog(&self, a: &Account, include_packed_goods: bool) -> Vec<Bytes> {
        self.full_catalog_for_cafe(a.cafe_pc, include_packed_goods)
    }

    pub fn full_catalog_for_cafe(&self, cafe_pc: i32, include_packed_goods: bool) -> Vec<Bytes> {
        let cat = self.inner.load();
        let mt_pkts = if cafe_pc == 0 {
            &cat.packets_mt1
        } else {
            &cat.packets_mt2
        };
        let cap = cat.packets_items.len()
            + if include_packed_goods {
                cat.packets_goods.len()
            } else {
                0
            }
            + cat.packets_repairs.len()
            + cat.packets_battle_boxes.len()
            + 1
            + mt_pkts.len()
            + 1;
        let mut out = Vec::with_capacity(cap);
        out.extend(cat.packets_items.iter().cloned());
        if include_packed_goods {
            out.extend(cat.packets_goods.iter().cloned());
        }
        out.extend(cat.packets_repairs.iter().cloned());
        out.extend(cat.packets_battle_boxes.iter().cloned());
        out.push(cat.packet_flash_sale.clone());
        out.extend(mt_pkts.iter().cloned());
        out.push(cat.packet_catalog_version.clone());
        out
    }

    pub fn flash_sale_list_ack(&self) -> Bytes {
        self.inner.load().packet_flash_sale.clone()
    }
}
