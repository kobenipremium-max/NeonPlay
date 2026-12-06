use crate::gateway::{parse_json_body, Gateway};
use crate::{WebError, WebResult};
use axum::{
    body::Bytes,
    extract::State,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{Duration as ChronoDuration, Utc};
use chrono_tz::Asia::Jakarta;
use deadpool_postgres::Pool;
use pb_db::stored_token;
use pb_shared::{
    convert_date, item_price, now_num, upsert_player_vip, ITEM_EQUIP_DURABLE,
    ITEM_EQUIP_TEMPORARY, ITEM_PRICE_MULTIPLIER, PERMANENT_VIP_EXPIRATE,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

pub const FREE_COIN_GOLD: i32 = 500;
pub const FREE_COIN_CASH: i32 = 0;
pub const FREE_COIN_COOLDOWN_SEC: i32 = 24 * 60 * 60;
pub const DAILY_GOLD: i32 = 1000;
pub const DAILY_CASH: i32 = 500;
pub const PLAYTIME_TARGET_MINUTES: u32 = 30;
pub const PLAYTIME_GOLD: i32 = 1500;
pub const PLAYTIME_CASH: i32 = 300;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VipCatalogItem {
    pub item_id: i32,
    pub name: String,
    pub category: String,
    pub days: i32,
    pub cash: i32,
    pub min_vip: i32,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedeemDef {
    pub label: String,
    pub gold: i32,
    pub cash: i32,
    pub vip_tier: i32,
    pub item_id: i32,
    pub item_name: String,
    pub item_days: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MedalPackItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub cash: i32,
    pub ribbon: i32,
    pub ensign: i32,
    pub medal: i32,
    pub master: i32,
    pub unlock_all_titles: bool,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct AuthedPrivateRow {
    pub player_id: i64,
    pub nickname: String,
    pub gold: i32,
    pub cash: i32,
    pub tags: i32,
    pub vip_tier: i32,
    pub ribbon: i32,
    pub ensign: i32,
    pub medal: i32,
    pub master: i32,
}

pub fn builtin_vip_catalog() -> &'static [VipCatalogItem] {
    static CAT: OnceLock<Vec<VipCatalogItem>> = OnceLock::new();
    CAT.get_or_init(|| {
        let p = |base: i32| item_price(base);
        vec![
            VipCatalogItem { item_id: 105991, name: "Kar98k TSR Glacier".into(), category: "❄️ Xmas Glacier · Sniper".into(), days: 7, cash: p(6500), min_vip: 0, note: "Edisi Spesial Xmas Glacier! Sniper kristal es bercahaya + efek switch swirl biru & Kill Message Glacier (7 Hari)".into() },
            VipCatalogItem { item_id: 103913, name: "Pindad SS3 Silence Glacier".into(), category: "❄️ Xmas Glacier · AR".into(), days: 7, cash: p(6500), min_vip: 0, note: "Edisi Spesial Xmas Glacier! Pindad SS3 peredam kristal es bercahaya + efek switch salju (7 Hari)".into() },
            VipCatalogItem { item_id: 104744, name: "T77 Glacier (Dual Mode)".into(), category: "❄️ Xmas Glacier · SMG Dual".into(), days: 7, cash: p(6800), min_vip: 0, note: "Edisi Spesial Xmas Glacier! SMG cepat dengan fitur Single ↔ Dual Mode + efek switch es (7 Hari)".into() },
            VipCatalogItem { item_id: 103914, name: "AUG A3 Glacier".into(), category: "❄️ Xmas Glacier · AR".into(), days: 7, cash: p(6000), min_vip: 0, note: "Edisi Spesial Xmas Glacier! AUG A3 motif keping salju bercahaya + efek switch es (7 Hari)".into() },
            VipCatalogItem { item_id: 104120, name: "P90 Silence Glacier".into(), category: "❄️ Xmas Glacier · SMG".into(), days: 7, cash: p(6000), min_vip: 0, note: "Edisi Spesial Xmas Glacier! SMG berperedam 75 peluru dengan motif kristal es bercahaya (7 Hari)".into() },
            VipCatalogItem { item_id: 105992, name: "Tactilite T2 Glacier".into(), category: "❄️ Xmas Glacier · Sniper".into(), days: 7, cash: p(6500), min_vip: 0, note: "Edisi Spesial Xmas Glacier! Sniper modern Tactilite T2 berlapis es bercahaya + efek switch es (7 Hari)".into() },
            VipCatalogItem { item_id: 301991, name: "Butterfly Knife Glacier".into(), category: "❄️ Xmas Glacier · Melee".into(), days: 7, cash: p(5000), min_vip: 0, note: "Edisi Spesial Xmas Glacier! Pisau lipat dengan bilah kristal es menyala & efek tebasan salju (7 Hari)".into() },
            VipCatalogItem { item_id: 106991, name: "M1887 Glacier".into(), category: "❄️ Xmas Glacier · Shotgun".into(), days: 7, cash: p(5800), min_vip: 0, note: "Edisi Spesial Xmas Glacier! Shotgun klasik lever-action berlapis kristal es bercahaya (7 Hari)".into() },
            VipCatalogItem { item_id: 104078, name: "P90 Neon (Limited)".into(), category: "⚡ Neon Series · SMG".into(), days: 7, cash: p(6000), min_vip: 0, note: "Edisi Terbatas PB Neon! Cyber Cyan-Magenta bercahaya + 75 peluru (7 Hari)".into() },
            VipCatalogItem { item_id: 103699, name: "AUG A3 Neon (Limited)".into(), category: "⚡ Neon Series · AR".into(), days: 7, cash: p(6000), min_vip: 0, note: "Edisi Terbatas Neon Series! Rifle bullpup AUG A3 serat karbon & sirkuit Cyan-Magenta bercahaya (7 Hari)".into() },
            VipCatalogItem { item_id: 105995, name: "Cheytac M200 Neon (Limited)".into(), category: "⚡ Neon Series · Sniper".into(), days: 7, cash: p(6500), min_vip: 0, note: "Edisi Terbatas Neon Series! Sniper bolt-action plasma Cyan-Magenta dengan efek switch orbital (7 Hari)".into() },
            VipCatalogItem { item_id: 301995, name: "Karambit Neon (Limited)".into(), category: "⚡ Neon Series · Melee".into(), days: 7, cash: p(5000), min_vip: 0, note: "Edisi Terbatas Neon Series! Pisau lengkung berbilah plasma Cyan-Magenta & slash switch cyber (7 Hari)".into() },
            VipCatalogItem { item_id: 103099, name: "AK-47 SOPMOD GRS".into(), category: "Senjata Utama · AR".into(), days: 3, cash: p(4200), min_vip: 0, note: "Rifle klasik GRS Edition dengan dot sight presisi (3 Hari)".into() },
            VipCatalogItem { item_id: 103051, name: "FAMAS G2 Scope".into(), category: "Senjata Utama · AR".into(), days: 3, cash: p(3600), min_vip: 0, note: "Bullpup fire-rate tinggi dilengkapi scope presisi (3 Hari)".into() },
            VipCatalogItem { item_id: 104079, name: "Kriss S.V PBTN".into(), category: "Senjata Utama · SMG".into(), days: 3, cash: p(4600), min_vip: 0, note: "Dual-SMG turnamen PBTN dengan kecepatan tembak tinggi (3 Hari)".into() },
            VipCatalogItem { item_id: 104054, name: "Kriss Vector SV".into(), category: "Senjata Utama · SMG".into(), days: 3, cash: p(4400), min_vip: 0, note: "Dual-SMG recoil rendah super stabil untuk rusher — tekan B untuk Single/Dual (3 Hari)".into() },
            VipCatalogItem { item_id: 105052, name: "Cheytac GRS".into(), category: "Senjata Utama · Sniper".into(), days: 3, cash: p(5200), min_vip: 1, note: "Sniper GRS Edition eksklusif VIP Silver+ (3 Hari)".into() },
            VipCatalogItem { item_id: 106026, name: "M1887 GRS".into(), category: "Senjata Utama · Shotgun".into(), days: 3, cash: p(3800), min_vip: 0, note: "Shotgun lever-action GRS jarak dekat mematikan (3 Hari)".into() },
            VipCatalogItem { item_id: 110005, name: "MK46 SteadyAim".into(), category: "Senjata Utama · MG".into(), days: 3, cash: p(4200), min_vip: 0, note: "Light Machine Gun peluru jumbo dengan kontrol steady aim (3 Hari)".into() },
            VipCatalogItem { item_id: 202071, name: "Glock18 Gold".into(), category: "Pistol · Secondary".into(), days: 3, cash: p(3000), min_vip: 0, note: "Pistol full-auto Gold Edition untuk backup cepat (3 Hari)".into() },
            VipCatalogItem { item_id: 315005, name: "BoneKnife GRS".into(), category: "Melee · Dual Pisau".into(), days: 3, cash: p(3500), min_vip: 0, note: "Dual-pisau tulang GRS ringan & cepat (3 Hari)".into() },
            VipCatalogItem { item_id: 301022, name: "Compound Bow Blue Arrow".into(), category: "Melee · Spesial".into(), days: 3, cash: p(4800), min_vip: 1, note: "Busur panah spesial Blue Arrow eksklusif VIP Silver+ (3 Hari)".into() },
            VipCatalogItem { item_id: 103063, name: "AUG A3 E-Sport".into(), category: "Senjata Utama · AR".into(), days: 3, cash: p(3500), min_vip: 0, note: "Akurasi tinggi & stabil untuk turnamen (3 Hari)".into() },
            VipCatalogItem { item_id: 103130, name: "AUG A3 Gold Bloody".into(), category: "Senjata Utama · AR".into(), days: 3, cash: p(5500), min_vip: 1, note: "Edisi VIP Silver+ dengan skin Gold Bloody (3 Hari)".into() },
            VipCatalogItem { item_id: 104005, name: "Kriss S.V Cupid".into(), category: "Senjata Utama · SMG".into(), days: 3, cash: p(4000), min_vip: 0, note: "Dual-SMG fire rate cepat jarak dekat (3 Hari)".into() },
            VipCatalogItem { item_id: 104134, name: "OA-93".into(), category: "Senjata Utama · SMG".into(), days: 3, cash: p(5000), min_vip: 1, note: "Dual-SMG ringan eksklusif VIP Silver+ (3 Hari)".into() },
            VipCatalogItem { item_id: 104011, name: "P90 Ext.".into(), category: "Senjata Utama · SMG".into(), days: 3, cash: p(3000), min_vip: 0, note: "Magasin besar 75 peluru & laser dot (3 Hari)".into() },
            VipCatalogItem { item_id: 105030, name: "Cheytac M200".into(), category: "Senjata Utama · Sniper".into(), days: 3, cash: p(4500), min_vip: 0, note: "Bolt-action damage tinggi untuk quick-scope (3 Hari)".into() },
            VipCatalogItem { item_id: 105120, name: "Cheytac M200 PBIC 2015".into(), category: "Senjata Utama · Sniper".into(), days: 3, cash: p(5500), min_vip: 1, note: "Sniper edisi PBIC eksklusif VIP Silver+ (3 Hari)".into() },
            VipCatalogItem { item_id: 105005, name: "L115A1".into(), category: "Senjata Utama · Sniper".into(), days: 3, cash: p(3200), min_vip: 0, note: "Sniper klasik favorit map jarak jauh (3 Hari)".into() },
            VipCatalogItem { item_id: 301017, name: "Fang Blade".into(), category: "Melee".into(), days: 3, cash: p(4500), min_vip: 1, note: "Pisau dual-slash eksklusif VIP Silver+ (3 Hari)".into() },
            VipCatalogItem { item_id: 301004, name: "Amok Kukri".into(), category: "Melee".into(), days: 3, cash: p(2800), min_vip: 0, note: "Jangkauan tebasan lebar & cepat (3 Hari)".into() },
            VipCatalogItem { item_id: 602009, name: "Hide".into(), category: "Karakter · CT-Force".into(), days: 3, cash: p(4000), min_vip: 0, note: "Karakter wanita CT-Force hitbox ramping & lincah (3 Hari)".into() },
            VipCatalogItem { item_id: 601002, name: "Viper Red".into(), category: "Karakter · Free Rebels".into(), days: 3, cash: p(4000), min_vip: 0, note: "Karakter wanita Free Rebels lincah & ikonik (3 Hari)".into() },
            VipCatalogItem { item_id: 601528, name: "Wraith (Free Rebels)".into(), category: "Karakter · Free Rebels".into(), days: 3, cash: p(4500), min_vip: 0, note: "Karakter Grim Reaper spesial tim Free Rebels lengkap dengan animasi 1PV (3 Hari)".into() },
            VipCatalogItem { item_id: 602526, name: "Wraith (CT-Force)".into(), category: "Karakter · CT-Force".into(), days: 3, cash: p(4500), min_vip: 0, note: "Karakter Grim Reaper spesial tim CT-Force lengkap dengan animasi 1PV (3 Hari)".into() },
            VipCatalogItem { item_id: 601854, name: "Hwarang (Free Rebels)".into(), category: "Karakter · Free Rebels".into(), days: 3, cash: p(4500), min_vip: 0, note: "Karakter ksatria Hwarang tim Free Rebels lengkap dengan animasi 1PV (3 Hari)".into() },
            VipCatalogItem { item_id: 602853, name: "Hwarang (CT-Force)".into(), category: "Karakter · CT-Force".into(), days: 3, cash: p(4500), min_vip: 0, note: "Karakter ksatria Hwarang tim CT-Force lengkap dengan animasi 1PV (3 Hari)".into() },
        ]
    })
}

pub fn builtin_redeem_codes() -> &'static BTreeMap<String, RedeemDef> {
    static CODES: OnceLock<BTreeMap<String, RedeemDef>> = OnceLock::new();
    CODES.get_or_init(|| {
        let mut m = BTreeMap::new();
        m.insert("PBNEON2026".into(), RedeemDef { label: "Hadiah AUG A3 E-Sport (3 Hari) + 1.000 Gold".into(), gold: 1000, cash: 0, vip_tier: 0, item_id: 103063, item_name: "AUG A3 E-Sport".into(), item_days: 3 });
        m.insert("NEONPLAY2026".into(), RedeemDef { label: "Hadiah AUG A3 E-Sport (3 Hari) + 1.000 Gold".into(), gold: 1000, cash: 0, vip_tier: 0, item_id: 103063, item_name: "AUG A3 E-Sport".into(), item_days: 3 });
        m.insert("STARTERPACK".into(), RedeemDef { label: "Paket Pemula Kriss S.V Cupid (3 Hari) + 1.000 Gold".into(), gold: 1000, cash: 0, vip_tier: 0, item_id: 104005, item_name: "Kriss S.V Cupid".into(), item_days: 3 });
        m.insert("SNIPER3HARI".into(), RedeemDef { label: "Hadiah Cheytac M200 (3 Hari) + 500 Gold".into(), gold: 500, cash: 0, vip_tier: 0, item_id: 105030, item_name: "Cheytac M200".into(), item_days: 3 });
        m.insert("FREEVIP".into(), RedeemDef { label: "VIP Silver + P90 Ext. (3 Hari)".into(), gold: 0, cash: 0, vip_tier: 1, item_id: 104011, item_name: "P90 Ext.".into(), item_days: 3 });
        m.insert("P90NEON".into(), RedeemDef { label: "Edisi Terbatas P90 Neon (3 Hari) + 1.000 Gold".into(), gold: 1000, cash: 0, vip_tier: 0, item_id: 104078, item_name: "P90 Neon (Limited)".into(), item_days: 3 });
        m.insert("AUGNEON".into(), RedeemDef { label: "Edisi Terbatas AUG A3 Neon (3 Hari) + 1.000 Gold".into(), gold: 1000, cash: 0, vip_tier: 0, item_id: 103699, item_name: "AUG A3 Neon (Limited)".into(), item_days: 3 });
        m.insert("CHEYTACNEON".into(), RedeemDef { label: "Edisi Terbatas Cheytac M200 Neon (3 Hari) + 1.000 Gold".into(), gold: 1000, cash: 0, vip_tier: 0, item_id: 105995, item_name: "Cheytac M200 Neon (Limited)".into(), item_days: 3 });
        m.insert("KARAMBITNEON".into(), RedeemDef { label: "Edisi Terbatas Karambit Neon (3 Hari) + 1.000 Gold".into(), gold: 1000, cash: 0, vip_tier: 0, item_id: 301995, item_name: "Karambit Neon (Limited)".into(), item_days: 3 });
        m.insert("GLACIERXMAS".into(), RedeemDef { label: "Xmas Special AUG A3 Glacier (3 Hari) + 1.000 Gold".into(), gold: 1000, cash: 0, vip_tier: 0, item_id: 103914, item_name: "AUG A3 Glacier".into(), item_days: 3 });
        m.insert("XMAS2026".into(), RedeemDef { label: "Xmas Special T77 Glacier Dual (3 Hari) + 1.000 Gold".into(), gold: 1000, cash: 0, vip_tier: 0, item_id: 104744, item_name: "T77 Glacier (Dual Mode)".into(), item_days: 3 });
        m
    })
}

pub fn medal_catalog() -> &'static [MedalPackItem] {
    static PACKS: OnceLock<Vec<MedalPackItem>> = OnceLock::new();
    PACKS.get_or_init(|| {
        let m = ITEM_PRICE_MULTIPLIER;
        vec![
            MedalPackItem { id: "pack-ribbon".into(), name: "Paket Bros (+25 Ribbon)".into(), category: "Medal Title".into(), cash: 1500 * m, ribbon: 25, ensign: 0, medal: 0, master: 0, unlock_all_titles: false, note: "Untuk membuka Title dasar (Baris 1–4)".into() },
            MedalPackItem { id: "pack-ensign".into(), name: "Paket Insignia (+25 Ensign)".into(), category: "Medal Title".into(), cash: 2000 * m, ribbon: 0, ensign: 25, medal: 0, master: 0, unlock_all_titles: false, note: "Untuk membuka Title cabang Assault / SMG / Sniper / SG".into() },
            MedalPackItem { id: "pack-medal".into(), name: "Paket Medal (+25 Medal)".into(), category: "Medal Title".into(), cash: 2500 * m, ribbon: 0, ensign: 0, medal: 25, master: 0, unlock_all_titles: false, note: "Untuk membuka Title tingkat menengah & tinggi".into() },
            MedalPackItem { id: "pack-master".into(), name: "Paket Blue Order (+20 Master Medal)".into(), category: "Medal Title".into(), cash: 3000 * m, ribbon: 0, ensign: 0, medal: 0, master: 20, unlock_all_titles: false, note: "Order Biru untuk Title elite & baret".into() },
            MedalPackItem { id: "pack-all-medals".into(), name: "Paket Komplit Medal (+30 Semua)".into(), category: "Paket Hemat".into(), cash: 6500 * m, ribbon: 30, ensign: 30, medal: 30, master: 30, unlock_all_titles: false, note: "Dapat +30 semua 4 jenis medal sekaligus".into() },
            MedalPackItem { id: "unlock-all-titles".into(), name: "Buka Semua 44 Title + 3 Slot (Instan)".into(), category: "Unlock Instan".into(), cash: 15000 * m, ribbon: 0, ensign: 0, medal: 0, master: 0, unlock_all_titles: true, note: "Langsung buka seluruh 44 Title & 3 slot pasang Title".into() },
        ]
    })
}

pub fn vip_price_for_tier(tier: i32) -> Option<i32> {
    match tier {
        1 => Some(5000),
        2 => Some(12000),
        _ => None,
    }
}

pub fn cafe_benefit_name(tier: i32) -> String {
    match tier {
        0 => "None".to_string(),
        1 => "Silver".to_string(),
        2 => "Gold".to_string(),
        _ => tier.to_string(),
    }
}

pub fn jakarta_date_key() -> String {
    Utc::now()
        .with_timezone(&Jakarta)
        .format("%Y-%m-%d")
        .to_string()
}

pub fn format_id_int(n: i32) -> String {
    let neg = n < 0;
    let s = (n as i64).abs().to_string();
    if s.len() <= 3 {
        return if neg { format!("-{s}") } else { s };
    }
    let mut out = String::with_capacity(s.len() + s.len() / 3 + 1);
    if neg {
        out.push('-');
    }
    let rem = s.len() % 3;
    if rem > 0 {
        out.push_str(&s[..rem]);
        if s.len() > rem {
            out.push('.');
        }
    }
    for (idx, ch) in s[rem..].as_bytes().chunks(3).enumerate() {
        if idx > 0 {
            out.push('.');
        }
        out.push_str(std::str::from_utf8(ch).unwrap_or(""));
    }
    out
}

pub fn count_unlocked_titles(flags: i64) -> i32 {
    let uf = flags as u64;
    let mut cnt = 0;
    for id in 1..=44u32 {
        if (uf & (1u64 << id)) != 0 {
            cnt += 1;
        }
    }
    cnt
}

fn no_store_json(status: StatusCode, body: serde_json::Value) -> Response {
    let mut resp = (status, Json(body)).into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

pub async fn auth_private_account(
    gw: &Gateway,
    headers: &HeaderMap,
) -> Result<AuthedPrivateRow, WebError> {
    let hdr = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let Some(raw_tok) = hdr.strip_prefix("Bearer ") else {
        return Err(WebError::unauthorized(
            "Sesi tidak ditemukan, silakan login ulang.",
        ));
    };
    let tok = raw_tok.trim();
    if tok.is_empty() {
        return Err(WebError::unauthorized(
            "Sesi tidak ditemukan, silakan login ulang.",
        ));
    }
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let hashed = stored_token(tok);
    let row = client
        .query_opt(
            "SELECT player_id, COALESCE(nickname,''), COALESCE(gold,0), COALESCE(cash,0), COALESCE(tags,0), COALESCE(pc_cafe,0),
                    COALESCE(ribbon,0), COALESCE(ensign,0), COALESCE(medal,0), COALESCE(master_medal,0)
               FROM accounts WHERE token = $1 OR token = $2 LIMIT 1",
            &[&hashed, &tok],
        )
        .await?;
    let Some(r) = row else {
        return Err(WebError::unauthorized(
            "Sesi tidak valid, silakan login ulang.",
        ));
    };
    Ok(AuthedPrivateRow {
        player_id: r.get(0),
        nickname: r.get(1),
        gold: r.get(2),
        cash: r.get(3),
        tags: r.get(4),
        vip_tier: r.get(5),
        ribbon: r.get(6),
        ensign: r.get(7),
        medal: r.get(8),
        master: r.get(9),
    })
}

async fn add_money_db(
    pool: &Pool,
    pid: i64,
    gold_delta: i32,
    cash_delta: i32,
) -> Result<(i32, i32, bool), WebError> {
    let client = pool.get().await?;
    if cash_delta < 0 || gold_delta < 0 {
        let row = client
            .query_opt(
                "UPDATE accounts
                    SET gold = gold + $2, cash = cash + $3
                  WHERE player_id = $1 AND gold + $2 >= 0 AND cash + $3 >= 0
                  RETURNING gold, cash",
                &[&pid, &gold_delta, &cash_delta],
            )
            .await?;
        match row {
            Some(r) => Ok((r.get(0), r.get(1), true)),
            None => Ok((0, 0, false)),
        }
    } else {
        let row = client
            .query_opt(
                "UPDATE accounts SET gold = gold + $2, cash = cash + $3 WHERE player_id = $1 RETURNING gold, cash",
                &[&pid, &gold_delta, &cash_delta],
            )
            .await?;
        match row {
            Some(r) => Ok((r.get(0), r.get(1), true)),
            None => Ok((0, 0, false)),
        }
    }
}

async fn claim_reward(
    pool: &Pool,
    pid: i64,
    key: &str,
    cooldown: i32,
    gold: i32,
    cash: i32,
) -> Result<Option<(i64, i32, i32)>, WebError> {
    let mut client = pool.get().await?;
    let tx = client.transaction().await?;
    let row = tx
        .query_opt(
            "INSERT INTO pb_private_claims (player_id, claim_key, claimed_at)
             VALUES ($1, $2, now())
             ON CONFLICT (player_id, claim_key) DO UPDATE SET claimed_at = now()
             WHERE $3::integer > 0 AND pb_private_claims.claimed_at <= now() - ($3 * interval '1 second')
             RETURNING EXTRACT(EPOCH FROM claimed_at)::bigint",
            &[&pid, &key, &cooldown],
        )
        .await?;
    let Some(r) = row else {
        return Ok(None);
    };
    let claimed_at: i64 = r.get(0);
    let money_row = tx
        .query_one(
            "UPDATE accounts SET gold = gold + $2, cash = cash + $3 WHERE player_id = $1 RETURNING gold, cash",
            &[&pid, &gold, &cash],
        )
        .await?;
    let ng: i32 = money_row.get(0);
    let nc: i32 = money_row.get(1);
    tx.commit().await?;
    Ok(Some((claimed_at, ng, nc)))
}

pub async fn effective_vip_catalog(pool: &Pool) -> Vec<VipCatalogItem> {
    let base = builtin_vip_catalog();
    let Ok(client) = pool.get().await else {
        return base.to_vec();
    };
    let Ok(rows) = client
        .query(
            "SELECT item_id, name, category, days, cash, min_vip, note, active
               FROM pb_gm_vip_items
              ORDER BY sort_order ASC, item_id ASC",
            &[],
        )
        .await
    else {
        return base.to_vec();
    };

    let base_set: HashSet<i32> = base.iter().map(|b| b.item_id).collect();
    let mut overrides: HashMap<i32, VipCatalogItem> = HashMap::new();
    let mut disabled: HashSet<i32> = HashSet::new();
    let mut extra: Vec<VipCatalogItem> = Vec::new();

    for r in rows {
        let it = VipCatalogItem {
            item_id: r.get(0),
            name: r.get(1),
            category: r.get(2),
            days: r.get(3),
            cash: r.get(4),
            min_vip: r.get(5),
            note: r.get(6),
        };
        let active: bool = r.get(7);
        if !active {
            disabled.insert(it.item_id);
        } else if base_set.contains(&it.item_id) {
            overrides.insert(it.item_id, it);
        } else {
            extra.push(it);
        }
    }

    let mut out = Vec::with_capacity(base.len() + extra.len());
    for b in base {
        if disabled.contains(&b.item_id) {
            continue;
        }
        if let Some(ov) = overrides.remove(&b.item_id) {
            out.push(ov);
        } else {
            out.push(b.clone());
        }
    }
    out.extend(extra);
    out
}

pub async fn effective_redeem_codes(pool: &Pool) -> BTreeMap<String, RedeemDef> {
    let mut out = builtin_redeem_codes().clone();
    let Ok(client) = pool.get().await else {
        return out;
    };
    let Ok(rows) = client
        .query(
            "SELECT code, label, gold, cash, vip_tier, item_id, item_name, item_days, active
               FROM pb_gm_redeem_codes",
            &[],
        )
        .await
    else {
        return out;
    };
    for r in rows {
        let code_raw: String = r.get(0);
        let code = code_raw.trim().to_ascii_uppercase();
        if code.is_empty() {
            continue;
        }
        let active: bool = r.get(8);
        if !active {
            out.remove(&code);
        } else {
            out.insert(
                code,
                RedeemDef {
                    label: r.get(1),
                    gold: r.get(2),
                    cash: r.get(3),
                    vip_tier: r.get(4),
                    item_id: r.get(5),
                    item_name: r.get(6),
                    item_days: r.get(7),
                },
            );
        }
    }
    out
}

async fn grant_private_item(
    gw: &Gateway,
    pool: &Pool,
    pid: i64,
    item_id: i32,
    name: &str,
    days: i32,
) -> Result<(), WebError> {
    let dur_sec = (days.max(1) as u32).saturating_mul(86400);
    let (handled, ok) = gw.hooks.grant_item_live(pid, item_id, name, dur_sec);
    if handled {
        if !ok {
            return Err(WebError::internal("grant live item failed"));
        }
        return Ok(());
    }

    let client = pool.get().await?;
    let row = client
        .query_opt(
            "SELECT object_id, equip, count FROM player_items WHERE owner_id = $1 AND id = $2 LIMIT 1",
            &[&pid, &item_id],
        )
        .await?;
    let Some(r) = row else {
        let cnt = i64::from(dur_sec);
        client
            .execute(
                "INSERT INTO player_items(owner_id, id, name, count, equip) VALUES($1, $2, $3, $4, 1)",
                &[&pid, &item_id, &name, &cnt],
            )
            .await?;
        return Ok(());
    };

    let obj_id: i64 = r.get(0);
    let equip: i32 = r.get(1);
    let count: i64 = r.get(2);
    if equip == ITEM_EQUIP_DURABLE {
        let delta = i64::from(dur_sec);
        client
            .execute(
                "UPDATE player_items SET count = count + $1 WHERE object_id = $2",
                &[&delta, &obj_id],
            )
            .await?;
    } else if equip == ITEM_EQUIP_TEMPORARY {
        let now = gw.cfg.now();
        let tz = now.timezone();
        let mut exact = convert_date(&count.to_string(), tz);
        if exact < now {
            exact = now;
        }
        let next_dt = exact + ChronoDuration::seconds(i64::from(dur_sec));
        let next = i64::from(now_num(&next_dt, "yyMMddHHmm"));
        client
            .execute(
                "UPDATE player_items SET count = $1 WHERE object_id = $2",
                &[&next, &obj_id],
            )
            .await?;
    }
    Ok(())
}

async fn build_private_status(gw: &Gateway, a: &AuthedPrivateRow) -> Result<serde_json::Value, WebError> {
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let daily_key = format!("daily:{}", jakarta_date_key());
    let rows = client
        .query(
            "SELECT claim_key, EXTRACT(EPOCH FROM claimed_at)::bigint AS ts
               FROM pb_private_claims
              WHERE (player_id = $1 AND claim_key IN ('free_coin', $2))
                 OR (player_id = $1 AND claim_key LIKE 'code:%')",
            &[&a.player_id, &daily_key],
        )
        .await?;

    let mut free_coin_next_at: i64 = 0;
    let mut daily_claimed = false;
    let mut redeemed_set: HashSet<String> = HashSet::new();
    let mut redeemed_codes: Vec<String> = Vec::new();
    let now_sec = Utc::now().timestamp();

    for r in rows {
        let k: String = r.get(0);
        let ts: i64 = r.get(1);
        if k == "free_coin" {
            let next = ts + i64::from(FREE_COIN_COOLDOWN_SEC);
            if next > now_sec {
                free_coin_next_at = next * 1000;
            }
        } else if k == daily_key {
            daily_claimed = true;
        } else if let Some(code) = k.strip_prefix("code:") {
            let c = code.to_string();
            redeemed_set.insert(c.clone());
            redeemed_codes.push(c);
        }
    }

    let mult = if a.vip_tier >= 1 { 2 } else { 1 };
    let codes_map = effective_redeem_codes(&db.pool).await;
    let avail: Vec<serde_json::Value> = codes_map
        .iter()
        .map(|(code, def)| {
            serde_json::json!({
                "code": code,
                "label": def.label,
                "claimed": redeemed_set.contains(code),
            })
        })
        .collect();
    let vip_cat = effective_vip_catalog(&db.pool).await;

    let mut title_flags: i64 = 0;
    let mut title_slots: i32 = 1;
    if let Ok(Some(tr)) = client
        .query_opt(
            "SELECT COALESCE(flags,0), COALESCE(slots,1) FROM player_titles WHERE owner_id = $1",
            &[&a.player_id],
        )
        .await
    {
        title_flags = tr.get(0);
        title_slots = tr.get(1);
    }
    if title_slots < 1 {
        title_slots = 1;
    }

    Ok(serde_json::json!({
        "ok": true,
        "nickname": a.nickname,
        "gold": a.gold,
        "cash": a.cash,
        "vipTier": a.vip_tier,
        "freeCoin": {
            "gold": FREE_COIN_GOLD,
            "cash": FREE_COIN_CASH,
            "cooldownSec": FREE_COIN_COOLDOWN_SEC,
            "nextClaimAt": free_coin_next_at,
        },
        "dailyBonus": {
            "gold": DAILY_GOLD * mult,
            "cash": DAILY_CASH,
            "claimedToday": daily_claimed,
            "vipMultiplier": mult,
        },
        "vipPrices": { "1": 5000, "2": 12000 },
        "catalog": vip_cat,
        "medals": {
            "ribbon": a.ribbon,
            "ensign": a.ensign,
            "medal": a.medal,
            "master": a.master,
            "titleSlots": title_slots,
            "unlockedTitles": count_unlocked_titles(title_flags),
        },
        "medalCatalog": medal_catalog(),
        "redeemedCodes": redeemed_codes,
        "availableCodes": avail,
    }))
}

pub async fn handle_status(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let st = build_private_status(&gw, &acc).await?;
    Ok(no_store_json(StatusCode::OK, st))
}

pub async fn handle_get_hud_config(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let db = gw.require_db()?;
    let (cfg_json, updated_at) = db.get_player_hud_config(acc.player_id).await?;
    if cfg_json.is_empty() {
        return Ok(no_store_json(
            StatusCode::OK,
            serde_json::json!({ "ok": true, "config": null, "updatedAt": 0i64 }),
        ));
    }
    let parsed: serde_json::Value = serde_json::from_str(&cfg_json).unwrap_or(serde_json::Value::Null);
    Ok(no_store_json(
        StatusCode::OK,
        serde_json::json!({ "ok": true, "config": parsed, "updatedAt": updated_at }),
    ))
}

pub async fn handle_post_hud_config(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let db = gw.require_db()?;
    if body_bytes.len() > 16384 {
        return Err(WebError::bad_request("body too large"));
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct HudBody {
        config: serde_json::Value,
        #[serde(default)]
        updated_at: i64,
    }
    let body: HudBody = serde_json::from_slice(&body_bytes)
        .map_err(|_| WebError::bad_request("invalid JSON body"))?;
    if !body.config.is_object() {
        return Err(WebError::bad_request("config must be a JSON object"));
    }
    let serialized = serde_json::to_string(&body.config)
        .map_err(|_| WebError::bad_request("config must be a JSON object"))?;
    let updated_at = if body.updated_at > 0 {
        body.updated_at
    } else {
        Utc::now().timestamp_millis()
    };
    db.save_player_hud_config(acc.player_id, &serialized, updated_at)
        .await?;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "updatedAt": updated_at })),
    )
        .into_response())
}

pub async fn handle_free_coin(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let db = gw.require_db()?;
    let claimed = claim_reward(
        &db.pool,
        acc.player_id,
        "free_coin",
        FREE_COIN_COOLDOWN_SEC,
        FREE_COIN_GOLD,
        FREE_COIN_CASH,
    )
    .await?;
    let Some((ts, ng, nc)) = claimed else {
        let st = build_private_status(&gw, &acc).await?;
        let next_at = st["freeCoin"]["nextClaimAt"].as_i64().unwrap_or(0);
        let wait_sec = ((next_at - Utc::now().timestamp_millis()) as f64 / 1000.0)
            .ceil()
            .max(1.0) as i64;
        return Err(WebError::too_many_requests(format!(
            "Free Coin masih cooldown. Coba lagi dalam {wait_sec} detik."
        )));
    };
    gw.hooks.sync_wallet(acc.player_id, ng, nc, None);
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": format!("Berhasil klaim +{} Gold!", format_id_int(FREE_COIN_GOLD)),
            "gold": ng,
            "cash": nc,
            "nextClaimAt": (ts + i64::from(FREE_COIN_COOLDOWN_SEC)) * 1000,
        })),
    )
        .into_response())
}

pub async fn handle_daily_bonus(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let db = gw.require_db()?;
    let daily_key = format!("daily:{}", jakarta_date_key());
    let mult = if acc.vip_tier >= 1 { 2 } else { 1 };
    let g_add = DAILY_GOLD * mult;
    let c_add = DAILY_CASH;
    let claimed = claim_reward(&db.pool, acc.player_id, &daily_key, 0, g_add, c_add).await?;
    let Some((_, ng, nc)) = claimed else {
        return Err(WebError::conflict("Bonus Harian hari ini sudah diklaim."));
    };
    gw.hooks.sync_wallet(acc.player_id, ng, nc, None);
    let vip_note = if mult > 1 { " (Gold 2× VIP)" } else { "" };
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": format!("Bonus Harian{vip_note}: +{} Gold & +{} Cash!", format_id_int(g_add), format_id_int(c_add)),
            "gold": ng,
            "cash": nc,
        })),
    )
        .into_response())
}

async fn read_daily_playtime_minutes(pool: &Pool, player_id: i64) -> u32 {
    let Ok(client) = pool.get().await else {
        return 0;
    };
    let mut max_secs: i64 = 0;
    if let Ok(Some(r)) = client
        .query_opt(
            "SELECT COALESCE(playtime, 0)::bigint FROM player_stat_dailies WHERE owner_id = $1",
            &[&player_id],
        )
        .await
    {
        max_secs = max_secs.max(r.get::<_, i64>(0));
    }
    if let Ok(Some(r)) = client
        .query_opt(
            "SELECT COALESCE(last_playtime_value, 0)::bigint FROM player_events WHERE owner_id = $1",
            &[&player_id],
        )
        .await
    {
        max_secs = max_secs.max(r.get::<_, i64>(0));
    }
    (max_secs.max(0) / 60) as u32
}

pub async fn handle_get_playtime(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let db = gw.require_db()?;
    let minutes_played = read_daily_playtime_minutes(&db.pool, acc.player_id).await;
    let claim_key = format!("playtime:{}", jakarta_date_key());
    let client = db.pool.get().await?;
    let claimed = client
        .query_opt(
            "SELECT 1 FROM pb_private_claims WHERE player_id = $1 AND claim_key = $2",
            &[&acc.player_id, &claim_key],
        )
        .await?
        .is_some();
    let claimable = !claimed && minutes_played >= PLAYTIME_TARGET_MINUTES;
    Ok(no_store_json(
        StatusCode::OK,
        serde_json::json!({
            "ok": true,
            "minutesPlayed": minutes_played,
            "targetMinutes": PLAYTIME_TARGET_MINUTES,
            "rewardLabel": format!("+{} Gold & +{} Cash ({} Menit)", format_id_int(PLAYTIME_GOLD), format_id_int(PLAYTIME_CASH), PLAYTIME_TARGET_MINUTES),
            "claimable": claimable,
            "claimed": claimed,
        }),
    ))
}

pub async fn handle_post_playtime(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let db = gw.require_db()?;
    let minutes_played = read_daily_playtime_minutes(&db.pool, acc.player_id).await;
    if minutes_played < PLAYTIME_TARGET_MINUTES {
        return Err(WebError::bad_request(format!(
            "Waktu bermain hari ini baru {}/{} menit.",
            minutes_played, PLAYTIME_TARGET_MINUTES
        )));
    }
    let claim_key = format!("playtime:{}", jakarta_date_key());
    let claimed = claim_reward(
        &db.pool,
        acc.player_id,
        &claim_key,
        0,
        PLAYTIME_GOLD,
        PLAYTIME_CASH,
    )
    .await?;
    let Some((_, ng, nc)) = claimed else {
        return Err(WebError::conflict("Hadiah Playtime hari ini sudah diklaim."));
    };
    gw.hooks.sync_wallet(acc.player_id, ng, nc, None);
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "minutesPlayed": minutes_played,
            "targetMinutes": PLAYTIME_TARGET_MINUTES,
            "rewardLabel": format!("+{} Gold & +{} Cash ({} Menit)", format_id_int(PLAYTIME_GOLD), format_id_int(PLAYTIME_CASH), PLAYTIME_TARGET_MINUTES),
            "claimable": false,
            "claimed": true,
            "gold": ng,
            "cash": nc,
            "message": format!("Hadiah Playtime {} Menit: +{} Gold & +{} Cash!", PLAYTIME_TARGET_MINUTES, format_id_int(PLAYTIME_GOLD), format_id_int(PLAYTIME_CASH)),
        })),
    )
        .into_response())
}

pub async fn handle_vip_upgrade(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        tier: i32,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let Some(cost) = vip_price_for_tier(body.tier) else {
        return Err(WebError::bad_request("Tier VIP tidak valid."));
    };
    if acc.vip_tier >= body.tier {
        return Err(WebError::bad_request(
            "Akun kamu sudah memiliki tier VIP ini atau lebih tinggi.",
        ));
    }
    let (ng, nc, ok) = add_money_db(&db.pool, acc.player_id, 0, -cost).await?;
    if !ok {
        return Err(WebError::bad_request(format!(
            "Cash tidak cukup (butuh {} Cash).",
            format_id_int(cost)
        )));
    }
    let client = db.pool.get().await?;
    client
        .execute(
            "UPDATE accounts SET pc_cafe = $1 WHERE player_id = $2",
            &[&body.tier, &acc.player_id],
        )
        .await?;
    upsert_player_vip(
        &db.pool,
        acc.player_id,
        &cafe_benefit_name(body.tier),
        PERMANENT_VIP_EXPIRATE,
    )
    .await;
    gw.hooks.sync_wallet(acc.player_id, ng, nc, Some(body.tier));
    let label = if body.tier == 2 {
        "VIP Gold"
    } else {
        "VIP Silver"
    };
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "vipTier": body.tier,
            "vip_tier": body.tier,
            "gold": ng,
            "cash": nc,
            "message": format!("Selamat! Status akun naik menjadi {label}."),
        })),
    )
        .into_response())
}

pub async fn handle_vip_buy(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        item_id: i32,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let catalog = effective_vip_catalog(&db.pool).await;
    let Some(item) = catalog.into_iter().find(|it| it.item_id == body.item_id) else {
        return Err(WebError::not_found("Item VIP tidak ditemukan."));
    };
    if acc.vip_tier < item.min_vip {
        let req_tier = if item.min_vip == 2 {
            "VIP Gold"
        } else {
            "VIP Silver+"
        };
        return Err(WebError::forbidden(format!(
            "Item ini khusus {req_tier}. Silakan upgrade VIP dulu."
        )));
    }
    let (ng, nc, ok) = add_money_db(&db.pool, acc.player_id, 0, -item.cash).await?;
    if !ok {
        return Err(WebError::bad_request(format!(
            "Cash tidak cukup untuk membeli {} ({} Cash).",
            item.name,
            format_id_int(item.cash)
        )));
    }
    if grant_private_item(&gw, &db.pool, acc.player_id, item.item_id, &item.name, item.days)
        .await
        .is_err()
    {
        let _ = add_money_db(&db.pool, acc.player_id, 0, item.cash).await;
        return Err(WebError::internal("Gagal menambahkan item ke Inventori."));
    }
    gw.hooks.sync_wallet(acc.player_id, ng, nc, None);
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "item": item,
            "gold": ng,
            "cash": nc,
            "message": format!("{} ({} hari) berhasil dibeli dan langsung masuk ke Inventori!", item.name, item.days),
        })),
    )
        .into_response())
}

pub async fn handle_redeem(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        code: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let code = body.code.trim().to_ascii_uppercase();
    let codes_map = effective_redeem_codes(&db.pool).await;
    let Some(def) = codes_map.get(&code).cloned() else {
        return Err(WebError::not_found(
            "Kode redeem tidak ditemukan atau sudah kedaluwarsa.",
        ));
    };

    let client = db.pool.get().await?;
    let claim_key = format!("code:{code}");
    let affected = client
        .execute(
            "INSERT INTO pb_private_claims (player_id, claim_key) VALUES ($1, $2) ON CONFLICT DO NOTHING",
            &[&acc.player_id, &claim_key],
        )
        .await?;
    if affected == 0 {
        return Err(WebError::conflict(format!(
            "Kode {code} sudah pernah digunakan di akun ini."
        )));
    }

    let (mut ng, mut nc) = (acc.gold, acc.cash);
    if def.gold != 0 || def.cash != 0 {
        let (g2, c2, _) = add_money_db(&db.pool, acc.player_id, def.gold, def.cash).await?;
        ng = g2;
        nc = c2;
    }
    let mut next_vip = acc.vip_tier;
    if def.vip_tier > acc.vip_tier {
        next_vip = def.vip_tier;
        let _ = client
            .execute(
                "UPDATE accounts SET pc_cafe = $1 WHERE player_id = $2",
                &[&next_vip, &acc.player_id],
            )
            .await;
        upsert_player_vip(
            &db.pool,
            acc.player_id,
            &cafe_benefit_name(next_vip),
            PERMANENT_VIP_EXPIRATE,
        )
        .await;
    }
    if def.item_id > 0 && def.item_days > 0 {
        if grant_private_item(
            &gw,
            &db.pool,
            acc.player_id,
            def.item_id,
            &def.item_name,
            def.item_days,
        )
        .await
        .is_err()
        {
            return Err(WebError::internal(
                "Gagal menambahkan hadiah senjata ke Inventori.",
            ));
        }
    }
    let vt = if next_vip != acc.vip_tier {
        Some(next_vip)
    } else {
        None
    };
    gw.hooks.sync_wallet(acc.player_id, ng, nc, vt);
    let mut msg = format!("Kode {code} berhasil ditukar ({})!", def.label);
    if def.item_id > 0 {
        msg.push_str(" Senjata langsung masuk ke Inventori!");
    }
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "code": code,
            "gold": ng,
            "cash": nc,
            "vipTier": next_vip,
            "vip_tier": next_vip,
            "message": msg,
        })),
    )
        .into_response())
}

pub async fn handle_buy_medals(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let acc = auth_private_account(&gw, &headers).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        pack_id: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let Some(pack) = medal_catalog().iter().find(|p| p.id == body.pack_id) else {
        return Err(WebError::not_found("Paket Medal/Title tidak ditemukan."));
    };
    let (ng, nc, ok) = add_money_db(&db.pool, acc.player_id, 0, -pack.cash).await?;
    if !ok {
        return Err(WebError::bad_request(format!(
            "Cash tidak cukup untuk {} ({} Cash).",
            pack.name,
            format_id_int(pack.cash)
        )));
    }

    let client = db.pool.get().await?;
    let (mut n_rib, mut n_ens, mut n_med, mut n_mas) =
        (acc.ribbon, acc.ensign, acc.medal, acc.master);
    let mut title_flags_opt: Option<u64> = None;
    let mut title_slots_opt: Option<i32> = None;
    let unlocked_titles: i32;
    let mut title_slots: i32 = 1;

    if pack.unlock_all_titles {
        let all_flags: u64 = (1u64 << 45) - 2;
        let all_flags_i64 = all_flags as i64;
        if client
            .execute(
                "INSERT INTO player_titles (owner_id, flags, slots)
                 VALUES ($1, $2, 3)
                 ON CONFLICT (owner_id) DO UPDATE SET flags = (player_titles.flags | $2), slots = GREATEST(player_titles.slots, 3)",
                &[&acc.player_id, &all_flags_i64],
            )
            .await
            .is_err()
        {
            let _ = add_money_db(&db.pool, acc.player_id, 0, pack.cash).await;
            return Err(WebError::internal("Gagal membuka semua Title di database."));
        }
        let _ = client
            .execute(
                "INSERT INTO player_items (owner_id, id, name, count, equip)
                 SELECT $1, v.id, v.name, 1, 3
                   FROM (VALUES
                     (2700014, 'Beret Title Assault'),
                     (2700015, 'Beret Title Handgun'),
                     (2700016, 'Beret Title Sniper'),
                     (2700017, 'Beret Title Submachine'),
                     (2700018, 'Beret Title Shotgun')
                   ) AS v(id, name)
                  WHERE NOT EXISTS (
                    SELECT 1 FROM player_items pi WHERE pi.owner_id = $1 AND pi.id = v.id
                  )",
                &[&acc.player_id],
            )
            .await;
        title_flags_opt = Some(all_flags);
        title_slots_opt = Some(3);
        unlocked_titles = 44;
        title_slots = 3;
    } else {
        let upd = client
            .query_one(
                "UPDATE accounts
                    SET ribbon = COALESCE(ribbon,0) + $2,
                        ensign = COALESCE(ensign,0) + $3,
                        medal = COALESCE(medal,0) + $4,
                        master_medal = COALESCE(master_medal,0) + $5
                  WHERE player_id = $1
                  RETURNING ribbon, ensign, medal, master_medal",
                &[
                    &acc.player_id,
                    &pack.ribbon,
                    &pack.ensign,
                    &pack.medal,
                    &pack.master,
                ],
            )
            .await;
        match upd {
            Ok(r) => {
                n_rib = r.get(0);
                n_ens = r.get(1);
                n_med = r.get(2);
                n_mas = r.get(3);
            }
            Err(_) => {
                let _ = add_money_db(&db.pool, acc.player_id, 0, pack.cash).await;
                return Err(WebError::internal("Gagal menambahkan medal ke akun."));
            }
        }
        let mut tf: i64 = 0;
        if let Ok(Some(tr)) = client
            .query_opt(
                "SELECT COALESCE(flags,0), COALESCE(slots,1) FROM player_titles WHERE owner_id = $1",
                &[&acc.player_id],
            )
            .await
        {
            tf = tr.get(0);
            title_slots = tr.get(1);
        }
        unlocked_titles = count_unlocked_titles(tf);
    }

    gw.hooks.sync_profile(
        acc.player_id,
        ng,
        nc,
        n_rib,
        n_ens,
        n_med,
        n_mas,
        title_flags_opt,
        title_slots_opt,
    );
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "gold": ng,
            "cash": nc,
            "ribbon": n_rib,
            "ensign": n_ens,
            "medal": n_med,
            "master": n_mas,
            "titleSlots": title_slots,
            "unlockedTitles": unlocked_titles,
            "message": format!("{} berhasil dibeli dan langsung aktif di akunmu!", pack.name),
        })),
    )
        .into_response())
}

pub async fn handle_private_not_found() -> WebError {
    WebError::not_found("Endpoint private tidak ditemukan.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_and_redeem_codes_present() {
        let cat = builtin_vip_catalog();
        assert!(cat.iter().any(|i| i.item_id == 103914 && i.name.contains("Glacier")));
        assert!(cat.iter().any(|i| i.item_id == 104078 && i.name.contains("Neon")));
        let codes = builtin_redeem_codes();
        assert!(codes.contains_key("GLACIERXMAS"));
        assert!(codes.contains_key("XMAS2026"));
        assert_eq!(format_id_int(15000), "15.000");
        assert_eq!(count_unlocked_titles(((1u64 << 45) - 2) as i64), 44);
    }
}
