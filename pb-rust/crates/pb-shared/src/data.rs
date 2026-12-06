use crate::dao::{
    as_bool, as_int, as_int64, as_str, as_u32, query_maps,
};
use crate::items::{validate_stock_id, ItemsModel, ITEM_EQUIP_CAFE_PC, ITEM_EQUIP_DURABLE, ITEM_EQUIP_PERMANENT};
use crate::models::{BattlePassCard, BattlePassSeason, EventLoginModel, EventQuestModel, EventVisitModel, EventXmasModel, MissionAwards, MissionCardAwards, MissionCardModel, MissionItem, PCCafeModel, RandomBoxItem, RandomBoxModel, VisitBox};
use crate::time::{convert_date, now_num64, parse_tz};
use arc_swap::ArcSwap;
use bytes::Bytes;
use chrono::{DateTime, TimeZone};
use chrono_tz::Tz;
use deadpool_postgres::Pool;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use pb_config::{Config, PlaytimeEvent, ServerConfigJson};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use tracing::{info, warn};

pub fn zlib_compress(raw: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(
        Vec::with_capacity(raw.len() / 2 + 64),
        Compression::new(6),
    );
    if enc.write_all(raw).is_err() {
        return Vec::new();
    }
    enc.finish().unwrap_or_default()
}

pub fn coupon_effects_map() -> HashMap<&'static str, u64> {
    const NAMES: &[&str] = &[
        "Defense90",
        "Ketupat",
        "Defense20",
        "HollowPointPlus",
        "Defense10",
        "HP5",
        "JackHollowPoint",
        "ExtraGrenade",
        "C4SpeedKit",
        "HollowPoint",
        "FullMetalJack",
        "Defense5",
        "Invincible",
        "HP10",
        "QuickChangeReload",
        "QuickChangeWeapon",
        "FlashProtect",
        "GetDroppedWeapon",
        "Ammo40",
        "Respawn20",
        "Respawn30",
        "Respawn50",
        "Respawn100",
        "",
        "Ammo10",
        "ExtraThrowGrenade",
        "Unk1",
        "Unk2",
        "Unk3",
        "Unk4",
        "Camoflage50",
        "Camoflage99",
        "Unk7",
        "Unk8",
        "Unk9",
        "Unk10",
        "Unk11",
        "Unk12",
        "Unk13",
        "Unk14",
        "Unk15",
        "Unk16",
        "Unk17",
        "Unk18",
        "Unk19",
    ];
    let mut m = HashMap::with_capacity(NAMES.len() + 1);
    m.insert("None", 0);
    for (i, &n) in NAMES.iter().enumerate() {
        if !n.is_empty() {
            m.insert(n, 1u64 << i);
        }
    }
    m
}

pub fn parse_coupon_effects(text: &str) -> Result<u64, pb_db::DbError> {
    let map = coupon_effects_map();
    let mut v = 0u64;
    for raw in text.split(',') {
        let part = raw.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((_, &val)) = map.iter().find(|(k, _)| k.eq_ignore_ascii_case(part)) {
            v |= val;
            continue;
        }
        if let Ok(n) = part.parse::<i64>() {
            v |= n as u64;
            continue;
        }
        return Err(pb_db::DbError::Message(format!(
            "CouponEffects value not found: {part}"
        )));
    }
    Ok(v)
}

pub fn cafe_enum(name: &str) -> Option<i32> {
    match name.trim().to_ascii_lowercase().as_str() {
        "none" => Some(0),
        "silver" => Some(1),
        "gold" => Some(2),
        "unk" => Some(3),
        _ => None,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ItemStatistic {
    pub id: i32,
    pub name: String,
    pub loaded_bullet: i32,
    pub total_bullet: i32,
    pub damage: i32,
    pub fire_delay: f64,
    pub helmet_penetrate: i32,
    pub range: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapAnimSync {
    pub id: i32,
    pub date: f64,
    pub next: i32,
    pub other_obj: i32,
    pub other_anim: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapDestroyEffect {
    pub id: i32,
    pub percent: i32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapObjectDef {
    pub id: i32,
    pub need_sync: bool,
    pub animation: i32,
    pub life: i32,
    pub anims: Vec<MapAnimSync>,
    pub destroy_effects: Vec<MapDestroyEffect>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapStructure {
    pub id: i32,
    pub objects: Vec<MapObjectDef>,
    pub bomb_positions: Vec<[f64; 3]>,
}

#[derive(Debug, Clone, Default)]
pub struct StaticData {
    // DB-backed static tables
    pub basics: Vec<ItemsModel>,
    pub awards: Vec<ItemsModel>,
    pub cafes: Vec<PCCafeModel>,
    pub coupons: HashMap<i32, u64>,
    pub quest_events: Vec<EventQuestModel>,
    pub login_events: Vec<EventLoginModel>,
    pub visit_events: Vec<EventVisitModel>,
    pub xmas_events: Vec<EventXmasModel>,
    pub seasons: Vec<BattlePassSeason>,
    pub active_season: Option<BattlePassSeason>,
    pub bp_cards: Vec<BattlePassCard>,
    pub mission_cards: Vec<MissionCardModel>,
    pub mission_card_awards: Vec<MissionCardAwards>,
    pub mission_items: Vec<MissionItem>,
    pub mission_awards: Vec<MissionAwards>,
    pub random_boxes: HashMap<i32, RandomBoxModel>,
    pub random_box_raw: Vec<u8>,
    pub battle_rewards: Vec<crate::models::BattleRewardGroup>,
    pub system_servers: Vec<pb_db::ServerRow>,
    pub system_channels: Vec<pb_db::ChannelRow>,

    // File-backed static data
    pub chara_health: HashMap<i32, i32>,
    pub item_statistics: HashMap<i32, ItemStatistic>,
    pub map_structures: HashMap<i32, MapStructure>,
    pub quest_bin_raw: Vec<u8>,
    pub quest_bin_packed: Bytes,
    pub quest_bin_chunks: Vec<Bytes>,
    pub server_configs: Vec<ServerConfigJson>,
    pub active_server_config: ServerConfigJson,
    pub playtime_events: Vec<PlaytimeEvent>,
    pub chat_filters: Vec<String>,
    pub nick_filters: Vec<String>,
}

fn unescape_xml_basic(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

pub fn parse_chara_health_xml(xml: &str) -> HashMap<i32, i32> {
    let mut out = HashMap::new();
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if e.name().into_inner() == "Chara" {
                    let mut id = 0i32;
                    let mut hp = 0i32;
                    for a in e.attributes().flatten() {
                        let val = a.value.as_ref();
                        match a.key.into_inner() {
                            "Id" => id = val.trim().parse().unwrap_or(0),
                            "HP" => hp = val.trim().parse().unwrap_or(0),
                            _ => {}
                        }
                    }
                    if id > 0 {
                        out.insert(id, hp);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

pub fn parse_item_statistics_xml(xml: &str) -> HashMap<i32, ItemStatistic> {
    let mut out = HashMap::new();
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if e.name().into_inner() == "Statistic" {
                    let mut st = ItemStatistic::default();
                    for a in e.attributes().flatten() {
                        let t = a.value.as_ref().trim();
                        match a.key.into_inner() {
                            "Id" => st.id = t.parse().unwrap_or(0),
                            "Name" => st.name = unescape_xml_basic(t),
                            "LoadedBullet" => st.loaded_bullet = t.parse().unwrap_or(0),
                            "TotalBullet" => st.total_bullet = t.parse().unwrap_or(0),
                            "Damage" => st.damage = t.parse().unwrap_or(0),
                            "FireDelay" => st.fire_delay = t.parse().unwrap_or(0.0),
                            "HelmetPenetrate" => st.helmet_penetrate = t.parse().unwrap_or(0),
                            "Range" => st.range = t.parse().unwrap_or(0.0),
                            _ => {}
                        }
                    }
                    if st.id > 0 {
                        out.insert(st.id, st);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

pub fn parse_map_structure_xml(xml: &str) -> HashMap<i32, MapStructure> {
    let mut out = HashMap::new();
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut cur_map: Option<MapStructure> = None;
    let mut cur_obj: Option<MapObjectDef> = None;

    let parse_obj_attrs = |e: &quick_xml::events::BytesStart<'_>| -> MapObjectDef {
        let mut obj = MapObjectDef::default();
        for a in e.attributes().flatten() {
            let t = a.value.as_ref().trim();
            match a.key.into_inner() {
                "Id" => obj.id = t.parse().unwrap_or(0),
                "NeedSync" => obj.need_sync = t.eq_ignore_ascii_case("true"),
                "Animation" => obj.animation = t.parse().unwrap_or(0),
                "Life" => obj.life = t.parse().unwrap_or(0),
                _ => {}
            }
        }
        obj
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.name().into_inner() {
                "Map" => {
                    let mut id = 0i32;
                    for a in e.attributes().flatten() {
                        if a.key.into_inner() == "Id" {
                            id = a.value.as_ref().trim().parse().unwrap_or(0);
                        }
                    }
                    cur_map = Some(MapStructure {
                        id,
                        objects: Vec::new(),
                        bomb_positions: Vec::new(),
                    });
                }
                "Obj" => {
                    cur_obj = Some(parse_obj_attrs(&e));
                }
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.name().into_inner() {
                "Map" => {
                    let mut id = 0i32;
                    for a in e.attributes().flatten() {
                        if a.key.into_inner() == "Id" {
                            id = a.value.as_ref().trim().parse().unwrap_or(0);
                        }
                    }
                    if id > 0 {
                        out.insert(
                            id,
                            MapStructure {
                                id,
                                objects: Vec::new(),
                                bomb_positions: Vec::new(),
                            },
                        );
                    }
                }
                "Obj" => {
                    let obj = parse_obj_attrs(&e);
                    if let Some(m) = cur_map.as_mut() {
                        m.objects.push(obj);
                    }
                }
                "Sync" => {
                    if let Some(obj) = cur_obj.as_mut() {
                        let mut sync = MapAnimSync::default();
                        for a in e.attributes().flatten() {
                            let t = a.value.as_ref().trim();
                            match a.key.into_inner() {
                                "Id" => sync.id = t.parse().unwrap_or(0),
                                "Date" => sync.date = t.parse().unwrap_or(0.0),
                                "Next" => sync.next = t.parse().unwrap_or(0),
                                "OtherOBJ" => sync.other_obj = t.parse().unwrap_or(0),
                                "OtherANIM" => sync.other_anim = t.parse().unwrap_or(0),
                                _ => {}
                            }
                        }
                        obj.anims.push(sync);
                    }
                }
                "Effect" => {
                    if let Some(obj) = cur_obj.as_mut() {
                        let mut eff = MapDestroyEffect::default();
                        for a in e.attributes().flatten() {
                            let t = a.value.as_ref().trim();
                            match a.key.into_inner() {
                                "Id" => eff.id = t.parse().unwrap_or(0),
                                "Percent" => eff.percent = t.parse().unwrap_or(0),
                                _ => {}
                            }
                        }
                        obj.destroy_effects.push(eff);
                    }
                }
                "Bomb" => {
                    if let Some(m) = cur_map.as_mut() {
                        let mut pos = [0.0f64; 3];
                        for a in e.attributes().flatten() {
                            let t = a.value.as_ref().trim();
                            match a.key.into_inner() {
                                "X" => pos[0] = t.parse().unwrap_or(0.0),
                                "Y" => pos[1] = t.parse().unwrap_or(0.0),
                                "Z" => pos[2] = t.parse().unwrap_or(0.0),
                                _ => {}
                            }
                        }
                        m.bomb_positions.push(pos);
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) => match e.name().into_inner() {
                "Obj" => {
                    if let (Some(m), Some(obj)) = (cur_map.as_mut(), cur_obj.take()) {
                        m.objects.push(obj);
                    }
                }
                "Map" => {
                    if let Some(m) = cur_map.take() {
                        if m.id > 0 {
                            out.insert(m.id, m);
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

const MISSION_FILES: &[(&str, i32)] = &[
    ("TutorialCard_Russia", 1),
    ("Dino_Tutorial", 2),
    ("Human_Tutorial", 3),
    ("AssaultCard", 5),
    ("BackUpCard", 6),
    ("InfiltrationCard", 7),
    ("SpecialCard", 8),
    ("DefconCard", 9),
    ("Commissioned_o", 10),
    ("Company_o", 11),
    ("Field_o", 12),
    ("EventCard", 13),
    ("Dino_Basic", 14),
    ("Human_Basic", 15),
    ("Dino_Intensify", 16),
    ("Human_Intensify", 17),
];

fn read_le_i32(b: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn read_le_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn read_le_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

pub fn load_mission_cards(
    data_dir: &Path,
) -> (Vec<MissionCardModel>, Vec<MissionCardAwards>, Vec<MissionItem>) {
    let mut out = Vec::new();
    let mut card_awards = Vec::new();
    let mut items = Vec::new();

    for &(name, mission_id) in MISSION_FILES {
        let file = data_dir.join("Missions").join(format!("{name}.mqf"));
        let Ok(b) = fs::read(&file) else {
            continue;
        };
        if b.len() < 24 {
            continue;
        }
        let mut o = 4usize;
        let quest_type = read_le_i32(&b, o);
        o += 4 + 16;

        let mut v1 = 0i32;
        let mut v2 = 0i32;
        for _ in 0..40 {
            if o + 8 > b.len() {
                break;
            }
            let mission_bid = v2;
            v2 += 1;
            let card_bid = v1;
            if v2 == 4 {
                v2 = 0;
                v1 += 1;
            }
            o += 2; // ReqType
            let typ = i32::from(b[o]);
            let map_id = i32::from(b[o + 1]);
            let limit = i32::from(b[o + 2]);
            let weapon_class = i32::from(b[o + 3]);
            o += 4;
            let weapon_id = i32::from(read_le_u16(&b, o));
            o += 2;
            out.push(MissionCardModel {
                mission_id,
                card_basic_id: card_bid,
                mission_basic_id: mission_bid,
                array_idx: card_bid * 4 + mission_bid,
                flag: 15 << (4 * mission_bid),
                mission_limit: limit,
                mission_type: typ,
                map_id,
                weapon_req: weapon_class,
                weapon_req_id: weapon_id,
            });
            if quest_type == 1 {
                o += 24;
            }
        }

        let per = if quest_type == 2 { 5 } else { 1 };
        let mut short = false;
        for card in 0..10 {
            if o + 12 > b.len() {
                short = true;
                break;
            }
            let gold = read_le_i32(&b, o);
            let exp = read_le_i32(&b, o + 4);
            let medals = read_le_i32(&b, o + 8);
            o += 12 + per * 16;
            let final_exp = if quest_type == 1 { exp * 10 } else { exp };
            let mut a = MissionCardAwards {
                id: mission_id,
                card,
                ensign: 0,
                medal: 0,
                ribbon: 0,
                exp: final_exp,
                gold,
            };
            if (1..=50).contains(&medals) {
                a.ribbon += 1;
            } else if (51..=100).contains(&medals) {
                a.ensign += 1;
            } else if (101..=116).contains(&medals) {
                a.medal += 1;
            }
            if !(a.ensign == 0 && a.medal == 0 && a.ribbon == 0 && a.exp == 0 && a.gold == 0) {
                card_awards.push(a);
            }
        }

        if !short && quest_type == 2 {
            o += 12;
            for _ in 0..5 {
                if o + 16 > b.len() {
                    break;
                }
                let unk = read_le_i32(&b, o);
                let item_id = read_le_i32(&b, o + 8);
                let count = read_le_u32(&b, o + 12);
                o += 16;
                if unk > 0 {
                    items.push(MissionItem {
                        mission_id,
                        item: ItemsModel::new(item_id, "Mission Item", ITEM_EQUIP_DURABLE, count),
                    });
                }
            }
        }
    }

    (out, card_awards, items)
}

pub fn load_quest_bin(data_dir: &Path) -> (Vec<u8>, Bytes, Vec<Bytes>) {
    let raw = match fs::read(data_dir.join("Quest.bin")) {
        Ok(b) if !b.is_empty() && b.len() % 16224 == 0 => b,
        _ => vec![0u8; 16224],
    };
    let packed = Bytes::from(zlib_compress(&raw));
    let mut chunks = Vec::new();
    let mut off = 0usize;
    while off < packed.len() {
        let end = (off + 8875).min(packed.len());
        chunks.push(packed.slice(off..end));
        off = end;
    }
    (raw, packed, chunks)
}

pub fn load_server_configs(data_dir: &Path, active_id: i32) -> (Vec<ServerConfigJson>, ServerConfigJson) {
    let mut active = ServerConfigJson {
        config_id: active_id,
        ..Default::default()
    };
    let Ok(raw) = fs::read_to_string(data_dir.join("ServerConfig.json")) else {
        return (Vec::new(), active);
    };
    let Ok(serde_json::Value::Object(root)) = serde_json::from_str::<serde_json::Value>(&raw)
    else {
        return (Vec::new(), active);
    };
    let Some(serde_json::Value::Array(rows)) = root.get("Server") else {
        return (Vec::new(), active);
    };

    let as_bool = |row: &serde_json::Map<String, serde_json::Value>, k: &str, def: bool| -> bool {
        match row.get(k) {
            Some(serde_json::Value::Bool(b)) => *b,
            Some(serde_json::Value::String(s)) => s.eq_ignore_ascii_case("true"),
            _ => def,
        }
    };
    let as_str_val = |row: &serde_json::Map<String, serde_json::Value>, k: &str| -> String {
        match row.get(k) {
            Some(serde_json::Value::String(s)) => s.clone(),
            _ => String::new(),
        }
    };

    let mut all = Vec::with_capacity(rows.len());
    for item in rows {
        let Some(row) = item.as_object() else {
            continue;
        };
        let cid = match row.get("ConfigId") {
            Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(0) as i32,
            Some(serde_json::Value::String(s)) => s.parse::<i32>().unwrap_or(0),
            _ => 0,
        };
        let sc = ServerConfigJson {
            config_id: cid,
            client_version: as_str_val(row, "ClientVersion"),
            access_ufl: as_bool(row, "AccessUFL", false),
            user_file_list: as_str_val(row, "UserFileList"),
            channel_only_gm: as_bool(row, "ChannelOnlyGM", false),
            enable_clan: as_bool(row, "EnableClan", true),
            enable_ticket: as_bool(row, "EnableTicket", true),
            enable_tags: as_bool(row, "EnableTags", true),
            enable_playtime: as_bool(row, "EnablePlaytime", true),
            enable_missions: as_bool(row, "EnableMissions", true),
        };
        if cid == active_id {
            active = sc.clone();
        }
        all.push(sc);
    }
    (all, active)
}

pub fn load_playtime_events(data_dir: &Path) -> Vec<PlaytimeEvent> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct ListDoc {
        event: Vec<PlaytimeEvent>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Doc {
        list: ListDoc,
    }
    let Ok(raw) = fs::read_to_string(data_dir.join("Events").join("Play.json")) else {
        return Vec::new();
    };
    serde_json::from_str::<Doc>(&raw)
        .map(|d| d.list.event)
        .unwrap_or_default()
}

pub fn load_filter_file(path: &Path, skip_comments: bool) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let mut out = Vec::new();
    for line in text.split('\n') {
        let t = line.strip_suffix('\r').unwrap_or(line).trim();
        if t.is_empty() || (skip_comments && t.starts_with('#')) {
            continue;
        }
        out.push(t.to_string());
    }
    out
}

fn load_files_into(sd: &mut StaticData, cfg: &Config) {
    let match_dir = cfg.data_dir.join("Match");
    if let Ok(xml) = fs::read_to_string(match_dir.join("CharaHealth.xml")) {
        sd.chara_health = parse_chara_health_xml(&xml);
    }
    if let Ok(xml) = fs::read_to_string(match_dir.join("ItemStatistics.xml")) {
        sd.item_statistics = parse_item_statistics_xml(&xml);
    }
    if let Ok(xml) = fs::read_to_string(match_dir.join("MapStructure.xml")) {
        sd.map_structures = parse_map_structure_xml(&xml);
    }

    let (cards, card_awards, mission_items) = load_mission_cards(&cfg.data_dir);
    sd.mission_cards = cards;
    sd.mission_card_awards = card_awards;
    sd.mission_items = mission_items;

    let (q_raw, q_packed, q_chunks) = load_quest_bin(&cfg.data_dir);
    sd.quest_bin_raw = q_raw;
    sd.quest_bin_packed = q_packed;
    sd.quest_bin_chunks = q_chunks;

    let (sc_all, sc_active) = load_server_configs(&cfg.data_dir, cfg.server.config_id);
    sd.server_configs = sc_all;
    sd.active_server_config = sc_active;

    sd.playtime_events = load_playtime_events(&cfg.data_dir);
    if sd.playtime_events.is_empty() && !cfg.playtime_events.is_empty() {
        sd.playtime_events = cfg.playtime_events.clone();
    }

    let filters_dir = cfg.config_dir.join("Filters");
    sd.chat_filters = load_filter_file(&filters_dir.join("Chat.txt"), true);
    sd.nick_filters = load_filter_file(&filters_dir.join("Nicks.txt"), false);
}

async fn load_template_items(
    pool: &Pool,
    kind: &str,
    equip: i32,
    stock_id: bool,
) -> Result<Vec<ItemsModel>, pb_db::DbError> {
    let rows = query_maps(
        pool,
        "SELECT item_id, name, item_count FROM system_template_items WHERE kind = $1 ORDER BY seq ASC",
        &[&kind],
    )
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for x in rows {
        let mut it = ItemsModel::new(
            as_int(x.get("item_id")),
            as_str(x.get("name")),
            equip,
            as_u32(x.get("item_count")),
        );
        if stock_id {
            it.object_id = i64::from(validate_stock_id(it.id));
        }
        out.push(it);
    }
    Ok(out)
}

async fn load_cafes(pool: &Pool) -> Result<Vec<PCCafeModel>, pb_db::DbError> {
    let rows = query_maps(
        pool,
        "SELECT cafe_type, exp_up, point_up FROM system_pc_cafes ORDER BY cafe_type ASC",
        &[],
    )
    .await?;
    let mut by_type: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();
    for x in rows {
        let t = as_str(x.get("cafe_type"));
        if by_type.contains_key(&t) {
            continue;
        }
        let typ = cafe_enum(&t).unwrap_or_else(|| t.trim().parse::<i32>().unwrap_or(0));
        by_type.insert(t, out.len());
        out.push(PCCafeModel {
            cafe_type: typ,
            exp_up: as_int(x.get("exp_up")),
            point_up: as_int(x.get("point_up")),
            rewards: Vec::new(),
        });
    }
    if !by_type.is_empty() {
        let rw_rows = query_maps(
            pool,
            "SELECT cafe_type, item_id, name FROM system_pc_cafe_rewards ORDER BY cafe_type ASC, seq ASC",
            &[],
        )
        .await?;
        for x in rw_rows {
            let ct = as_str(x.get("cafe_type"));
            let Some(&idx) = by_type.get(&ct) else {
                continue;
            };
            let mut it = ItemsModel::new(
                as_int(x.get("item_id")),
                as_str(x.get("name")),
                ITEM_EQUIP_CAFE_PC,
                1,
            );
            it.object_id = i64::from(validate_stock_id(it.id));
            out[idx].rewards.push(it);
        }
    }
    Ok(out)
}

fn active_season_from_list(seasons: &[BattlePassSeason], now: &DateTime<Tz>) -> Option<BattlePassSeason> {
    let now_sec = now.timestamp();
    let tz = now.timezone();

    let is_fmt = |d: &str| -> bool {
        if d.len() != 10 || !d.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let mm: u32 = d[2..4].parse().unwrap_or(0);
        let dd: u32 = d[4..6].parse().unwrap_or(0);
        let hh: u32 = d[6..8].parse().unwrap_or(24);
        let ss: u32 = d[8..10].parse().unwrap_or(60);
        (1..=12).contains(&mm) && (1..=31).contains(&dd) && hh <= 23 && ss <= 59
    };

    let to_unix = |d: &str| -> Option<i64> {
        let yy: i32 = d[0..2].parse().ok()?;
        let mm: u32 = d[2..4].parse().ok()?;
        let dd: u32 = d[4..6].parse().ok()?;
        let hh: u32 = d[6..8].parse().ok()?;
        let ss: u32 = d[8..10].parse().ok()?;
        let naive = chrono::NaiveDate::from_ymd_opt(2000 + yy, mm, dd)?.and_hms_opt(hh, ss, 0)?;
        tz.from_local_datetime(&naive)
            .earliest()
            .map(|dt| dt.timestamp())
    };

    for s in seasons {
        if s.start_date.is_empty() || s.end_date.is_empty() {
            continue;
        }
        let start = if is_fmt(&s.start_date) {
            let Some(ts) = to_unix(&s.start_date) else { continue; };
            ts
        } else if let Ok(n) = s.start_date.parse::<i64>() {
            n
        } else {
            continue;
        };
        let end = if is_fmt(&s.end_date) {
            let Some(ts) = to_unix(&s.end_date) else { continue; };
            ts
        } else if let Ok(n) = s.end_date.parse::<i64>() {
            n
        } else {
            continue;
        };
        if now_sec >= start && now_sec <= end && s.season_enabled == 1 {
            return Some(s.clone());
        }
    }
    None
}

async fn fetch_battlepass_seasons(pool: &Pool) -> Result<Vec<BattlePassSeason>, pb_db::DbError> {
    let s_rows = query_maps(
        pool,
        "SELECT season_id, name, description, enabled, enabled_for_free, enabled_for_premium, price, start_date, end_date, max_daily_points FROM system_battlepass_seasons ORDER BY season_id ASC",
        &[],
    )
    .await?;
    let mut seasons = Vec::with_capacity(s_rows.len());
    let mut by_id: HashMap<i32, usize> = HashMap::with_capacity(s_rows.len());
    for x in s_rows {
        let sid_int = as_int(x.get("season_id"));
        let s = BattlePassSeason {
            season_id: as_str(x.get("season_id")),
            name: as_str(x.get("name")),
            season_enabled: as_int(x.get("enabled")),
            enabled_for_free: as_bool(x.get("enabled_for_free")),
            enabled_for_premium: as_bool(x.get("enabled_for_premium")),
            start_date: as_str(x.get("start_date")),
            end_date: as_str(x.get("end_date")),
            max_daily_points: as_int(x.get("max_daily_points")),
            price: as_str(x.get("price")),
            cards: Vec::new(),
        };
        by_id.insert(sid_int, seasons.len());
        seasons.push(s);
    }

    let c_rows = query_maps(
        pool,
        "SELECT season_id, card_number, required_exp, normal_card, premium_card_a, premium_card_b FROM system_battlepass_cards ORDER BY season_id ASC, card_number ASC",
        &[],
    )
    .await?;
    for x in c_rows {
        if let Some(&idx) = by_id.get(&as_int(x.get("season_id"))) {
            seasons[idx].cards.push(BattlePassCard {
                number: as_int(x.get("card_number")),
                required_exp: as_int(x.get("required_exp")),
                normal_card: as_int(x.get("normal_card")),
                premium_card_a: as_int(x.get("premium_card_a")),
                premium_card_b: as_int(x.get("premium_card_b")),
            });
        }
    }
    Ok(seasons)
}

async fn fetch_random_boxes(
    pool: &Pool,
) -> Result<(HashMap<i32, RandomBoxModel>, Vec<u8>), pb_db::DbError> {
    let rows = query_maps(
        pool,
        "SELECT box_id, items_count FROM system_random_boxes ORDER BY box_id ASC",
        &[],
    )
    .await?;
    let mut boxes: HashMap<i32, RandomBoxModel> = HashMap::new();
    for x in rows {
        let id = as_int(x.get("box_id"));
        boxes.entry(id).or_insert_with(|| RandomBoxModel {
            items_count: as_int(x.get("items_count")),
            min_percent: 0,
            max_percent: 0,
            items: Vec::new(),
        });
    }
    if !boxes.is_empty() {
        let rw_rows = query_maps(
            pool,
            "SELECT box_id, idx, good_id, percent, is_special FROM system_random_box_rewards ORDER BY box_id ASC, seq ASC",
            &[],
        )
        .await?;
        for x in rw_rows {
            if let Some(b) = boxes.get_mut(&as_int(x.get("box_id"))) {
                b.items.push(RandomBoxItem {
                    index: as_int(x.get("idx")),
                    goods_id: as_int(x.get("good_id")),
                    percent: as_int(x.get("percent")),
                    special: as_bool(x.get("is_special")),
                });
            }
        }
    } else {
        info!("[data] system_random_boxes empty");
    }

    let mut ids: Vec<i32> = boxes.keys().copied().collect();
    ids.sort_unstable();
    for &id in &ids {
        if let Some(b) = boxes.get_mut(&id) {
            let mut lo = 100;
            let mut hi = 0;
            for it in &b.items {
                lo = lo.min(it.percent);
                hi = hi.max(it.percent);
            }
            b.min_percent = lo;
            b.max_percent = hi;
        }
    }
    if ids.len() > 500 {
        ids.truncate(500);
    }

    let mut raw = Vec::new();
    if !ids.is_empty() {
        raw.resize(ids.len() * 24928, 0u8);
        for (i, id) in ids.iter().enumerate() {
            let off = i * 24928;
            raw[off] = 3;
            raw[off + 4..off + 8].copy_from_slice(&id.to_le_bytes());
            if let Some(b) = boxes.get(id) {
                let n = b.items.len().min(100);
                raw[off + 524] = n as u8;
                for (k, item) in b.items.iter().take(n).enumerate() {
                    let ro = off + k * 244;
                    raw[ro + 529] = 1;
                    raw[ro + 532..ro + 536].copy_from_slice(&item.goods_id.to_le_bytes());
                }
            }
        }
    }

    Ok((boxes, raw))
}

#[derive(Debug)]
pub struct DataStore {
    inner: ArcSwap<StaticData>,
}

impl Default for DataStore {
    fn default() -> Self {
        Self::new()
    }
}

impl DataStore {
    pub fn new() -> Self {
        Self {
            inner: ArcSwap::from_pointee(StaticData::default()),
        }
    }

    /// Lock-free O(1) snapshot access.
    pub fn snapshot(&self) -> Arc<StaticData> {
        self.inner.load_full()
    }

    /// Replaces visit events in the active snapshot (primarily for tests).
    pub fn set_visit_events(&self, events: Vec<EventVisitModel>) {
        let mut next = (*self.inner.load_full()).clone();
        next.visit_events = events;
        self.inner.store(Arc::new(next));
    }

    pub fn load_files_only(&self, cfg: &Config) {
        let mut next = (*self.inner.load_full()).clone();
        load_files_into(&mut next, cfg);
        self.inner.store(Arc::new(next));
    }

    pub async fn load_static_data(
        &self,
        pool: &Pool,
        cfg: &Config,
    ) -> Result<(), pb_db::DbError> {
        let basics = load_template_items(pool, "basic", ITEM_EQUIP_PERMANENT, true).await?;
        let awards = load_template_items(pool, "award", ITEM_EQUIP_DURABLE, false).await?;
        if basics.is_empty() {
            warn!("[data] WARNING system_template_items(basic) empty");
        }
        let cafes = load_cafes(pool).await?;

        let br_rows = query_maps(
            pool,
            "SELECT reward_type, slot_count, percentage FROM system_battle_rewards ORDER BY reward_type ASC",
            &[],
        )
        .await?;
        let mut battle_rewards = Vec::with_capacity(br_rows.len());
        let mut br_by_type: HashMap<String, usize> = HashMap::with_capacity(br_rows.len());
        for x in br_rows {
            let rt = as_str(x.get("reward_type"));
            let sc = as_int(x.get("slot_count")).max(0) as usize;
            br_by_type.insert(rt.clone(), battle_rewards.len());
            battle_rewards.push(crate::models::BattleRewardGroup {
                reward_type: rt,
                percentage: as_int(x.get("percentage")),
                rewards: vec![0; sc],
            });
        }
        let br_goods_rows = query_maps(
            pool,
            "SELECT reward_type, slot_index, good_id FROM system_battle_reward_goods ORDER BY reward_type ASC, slot_index ASC",
            &[],
        )
        .await?;
        for x in br_goods_rows {
            if let Some(&idx) = br_by_type.get(&as_str(x.get("reward_type"))) {
                let slot_idx = as_int(x.get("slot_index"));
                if slot_idx >= 0 && (slot_idx as usize) < battle_rewards[idx].rewards.len() {
                    battle_rewards[idx].rewards[slot_idx as usize] = as_int(x.get("good_id"));
                }
            }
        }
        if battle_rewards.is_empty() {
            warn!("[data] WARNING system_battle_rewards empty");
        }

        let coupon_rows = query_maps(
            pool,
            "SELECT item_id, effect_flag FROM system_coupon_effects",
            &[],
        )
        .await?;
        let mut coupons = HashMap::with_capacity(coupon_rows.len());
        for x in coupon_rows {
            let flag = parse_coupon_effects(&as_str(x.get("effect_flag")))?;
            coupons.insert(as_int(x.get("item_id")), flag);
        }

        let q_rows = query_maps(
            pool,
            "SELECT begin_date, ended_date FROM system_event_quest ORDER BY id ASC",
            &[],
        )
        .await?;
        let quest_events: Vec<EventQuestModel> = q_rows
            .into_iter()
            .map(|x| EventQuestModel {
                begin_date: as_int64(x.get("begin_date")),
                ended_date: as_int64(x.get("ended_date")),
            })
            .collect();

        let l_rows = query_maps(
            pool,
            "SELECT id, begin_date, ended_date, name, period, priority FROM system_event_login ORDER BY id ASC",
            &[],
        )
        .await?;
        let mut login_events = Vec::with_capacity(l_rows.len());
        let mut login_idx: HashMap<i32, usize> = HashMap::with_capacity(l_rows.len());
        for x in l_rows {
            let id = as_int(x.get("id"));
            login_idx.insert(id, login_events.len());
            login_events.push(EventLoginModel {
                id,
                begin_date: as_int64(x.get("begin_date")),
                ended_date: as_int64(x.get("ended_date")),
                name: as_str(x.get("name")),
                period: as_bool(x.get("period")),
                priority: as_bool(x.get("priority")),
                goods: Vec::new(),
            });
        }
        let lr_rows = query_maps(
            pool,
            "SELECT event_id, good_id FROM system_event_login_rewards ORDER BY event_id ASC, ordinal ASC",
            &[],
        )
        .await?;
        for x in lr_rows {
            if let Some(&idx) = login_idx.get(&as_int(x.get("event_id"))) {
                login_events[idx].goods.push(as_int(x.get("good_id")));
            }
        }

        let v_rows = query_maps(
            pool,
            "SELECT id, begin_date, ended_date, title, check_days FROM system_event_visit ORDER BY id ASC",
            &[],
        )
        .await?;
        let mut visit_events = Vec::with_capacity(v_rows.len());
        let mut visit_idx: HashMap<i32, usize> = HashMap::with_capacity(v_rows.len());
        for x in v_rows {
            let id = as_int(x.get("id"));
            visit_idx.insert(id, visit_events.len());
            visit_events.push(EventVisitModel {
                id,
                begin_date: as_int64(x.get("begin_date")),
                ended_date: as_int64(x.get("ended_date")),
                title: as_str(x.get("title")),
                checks: as_int(x.get("check_days")),
                boxes: vec![VisitBox::default(); 31],
            });
        }
        let vb_rows = query_maps(
            pool,
            "SELECT event_id, day, good_id_1, good_id_2, is_both FROM system_event_visit_boxes ORDER BY event_id ASC, day ASC",
            &[],
        )
        .await?;
        for x in vb_rows {
            let Some(&idx) = visit_idx.get(&as_int(x.get("event_id"))) else {
                continue;
            };
            let day = as_int(x.get("day")) - 1;
            if day < 0 || (day as usize) >= visit_events[idx].boxes.len() {
                continue;
            }
            let b = &mut visit_events[idx].boxes[day as usize];
            b.reward1 = as_int(x.get("good_id_1"));
            b.reward2 = as_int(x.get("good_id_2"));
            b.is_both_reward = as_bool(x.get("is_both"));
        }
        for ev in &mut visit_events {
            for b in &mut ev.boxes {
                let mut cnt = 0;
                if b.reward1 > 0 {
                    cnt += 1;
                }
                if b.reward2 > 0 {
                    cnt += 1;
                }
                b.reward_count = cnt;
            }
        }

        let x_rows = query_maps(
            pool,
            "SELECT begin_date, ended_date, good_id FROM system_event_xmas ORDER BY id ASC",
            &[],
        )
        .await?;
        let xmas_events: Vec<EventXmasModel> = x_rows
            .into_iter()
            .map(|x| EventXmasModel {
                begin_date: as_int64(x.get("begin_date")),
                ended_date: as_int64(x.get("ended_date")),
                good_id: as_int(x.get("good_id")),
            })
            .collect();

        let ma_rows = query_maps(
            pool,
            "SELECT id, master_medal, exp, gold FROM system_mission_awards ORDER BY id ASC",
            &[],
        )
        .await?;
        let mission_awards: Vec<MissionAwards> = ma_rows
            .into_iter()
            .map(|x| MissionAwards {
                id: as_int(x.get("id")),
                master_medal: as_int(x.get("master_medal")),
                exp: as_int(x.get("exp")),
                gold: as_int(x.get("gold")),
            })
            .collect();

        let db_wrap = pb_db::DB::from_pool(pool.clone());
        let system_servers = db_wrap.system_servers().await.unwrap_or_default();
        let system_channels = db_wrap.system_channels().await.unwrap_or_default();

        let seasons = fetch_battlepass_seasons(pool).await?;
        let tz = parse_tz(&cfg.time_zone);
        let now_tz = chrono::Utc::now().with_timezone(&tz);
        let active_season = active_season_from_list(&seasons, &now_tz)
            .or_else(|| seasons.first().cloned());
        let bp_cards = active_season
            .as_ref()
            .map(|s| s.cards.clone())
            .unwrap_or_default();
        let (random_boxes, random_box_raw) = fetch_random_boxes(pool).await?;

        let mut next = StaticData {
            basics,
            awards,
            cafes,
            coupons,
            quest_events,
            login_events,
            visit_events,
            xmas_events,
            seasons,
            active_season,
            bp_cards,
            mission_awards,
            random_boxes,
            random_box_raw,
            battle_rewards,
            system_servers,
            system_channels,
            ..Default::default()
        };
        load_files_into(&mut next, cfg);

        let active_id = next
            .active_season
            .as_ref()
            .map(|s| s.season_id.as_str())
            .unwrap_or("-");
        info!(
            "[data] {} basics, {} awards, {} cafes, {} coupons, {} visit events, {} seasons (active {}), {} mission cards, {} chara hp, {} item stats, {} maps",
            next.basics.len(),
            next.awards.len(),
            next.cafes.len(),
            next.coupons.len(),
            next.visit_events.len(),
            next.seasons.len(),
            active_id,
            next.mission_cards.len(),
            next.chara_health.len(),
            next.item_statistics.len(),
            next.map_structures.len()
        );

        self.inner.store(Arc::new(next));
        Ok(())
    }

    pub async fn load_battle_pass(
        &self,
        pool: &Pool,
        now: &DateTime<Tz>,
    ) -> Result<(), pb_db::DbError> {
        let seasons = fetch_battlepass_seasons(pool).await?;
        let active_season = active_season_from_list(&seasons, now)
            .or_else(|| seasons.first().cloned());
        let bp_cards = active_season
            .as_ref()
            .map(|s| s.cards.clone())
            .unwrap_or_default();

        let mut next = (*self.inner.load_full()).clone();
        next.seasons = seasons;
        next.active_season = active_season;
        next.bp_cards = bp_cards;
        self.inner.store(Arc::new(next));
        Ok(())
    }

    pub async fn load_random_boxes(&self, pool: &Pool) -> Result<(), pb_db::DbError> {
        let (random_boxes, random_box_raw) = fetch_random_boxes(pool).await?;
        let mut next = (*self.inner.load_full()).clone();
        next.random_boxes = random_boxes;
        next.random_box_raw = random_box_raw;
        self.inner.store(Arc::new(next));
        Ok(())
    }

    pub fn active_season_at(&self, now: &DateTime<Tz>) -> Option<BattlePassSeason> {
        let snap = self.inner.load();
        active_season_from_list(&snap.seasons, now)
    }

    pub fn bp_level_info(&self, player_exp: i32) -> (i32, i32) {
        let snap = self.inner.load();
        let mut cards = snap
            .seasons
            .first()
            .map(|s| s.cards.clone())
            .unwrap_or_default();
        if cards.is_empty() {
            return (1, 0);
        }
        cards.sort_by_key(|c| c.number);
        let mut completed = 0;
        if player_exp > 0 {
            for c in &cards {
                if player_exp >= c.required_exp {
                    completed = c.number;
                } else {
                    break;
                }
            }
        }
        let last = cards.last().expect("non-empty cards");
        let current = if player_exp > 0 {
            if player_exp >= last.required_exp {
                last.number
            } else {
                cards
                    .iter()
                    .find(|c| player_exp < c.required_exp)
                    .map(|c| c.number)
                    .unwrap_or(1)
            }
        } else {
            1
        };
        let in_cards = cards.iter().any(|c| c.number == current);
        if !(current == last.number && player_exp >= last.required_exp) && !in_cards {
            return (1, 0);
        }
        (current, completed)
    }

    pub fn get_mission_cards(&self, mission_id: i32, card_basic_id: i32) -> Vec<MissionCardModel> {
        let snap = self.inner.load();
        snap.mission_cards
            .iter()
            .filter(|c| {
                c.mission_id == mission_id
                    && (card_basic_id == -1
                        || (card_basic_id >= 0 && c.card_basic_id == card_basic_id))
            })
            .cloned()
            .collect()
    }

    pub fn get_mission_card_award(&self, mission_id: i32, card: i32) -> Option<MissionCardAwards> {
        let snap = self.inner.load();
        snap.mission_card_awards
            .iter()
            .find(|a| a.id == mission_id && a.card == card)
            .cloned()
    }

    pub fn get_mission_award(&self, id: i32) -> Option<MissionAwards> {
        let snap = self.inner.load();
        snap.mission_awards.iter().find(|a| a.id == id).cloned()
    }

    pub fn get_mission_items(&self, id: i32) -> Vec<ItemsModel> {
        let snap = self.inner.load();
        snap.mission_items
            .iter()
            .filter(|m| m.mission_id == id)
            .map(|m| m.item.clone())
            .collect()
    }

    pub fn mission_card_flags(&self, mission_id: i32, progress: &[u8]) -> [u8; 20] {
        let mut out = [0u8; 20];
        if mission_id == 0 {
            return out;
        }
        let cards = self.get_mission_cards(mission_id, -1);
        if cards.is_empty() {
            return out;
        }
        for cb in 0..10 {
            let mut num = 0i32;
            for c in &cards {
                if c.card_basic_id == cb && c.array_idx >= 0 {
                    let idx = c.array_idx as usize;
                    if idx < progress.len() && i32::from(progress[idx]) >= c.mission_limit {
                        num |= c.flag;
                    }
                }
            }
            let cb_idx = cb as usize;
            out[cb_idx * 2] = (num & 0xff) as u8;
            out[cb_idx * 2 + 1] = ((num >> 8) & 0xff) as u8;
        }
        out
    }

    pub fn running_quest_event(&self, now: &DateTime<Tz>) -> Option<EventQuestModel> {
        let snap = self.inner.load();
        let n = now_num64(now, "yyMMddHHmm");
        snap.quest_events
            .iter()
            .find(|e| e.begin_date <= n && n < e.ended_date)
            .cloned()
    }

    pub fn running_login_event(&self, now: &DateTime<Tz>) -> Option<EventLoginModel> {
        let snap = self.inner.load();
        let n = now_num64(now, "yyMMddHHmm");
        snap.login_events
            .iter()
            .find(|e| e.begin_date <= n && n < e.ended_date)
            .cloned()
    }

    pub fn running_visit_event(&self, now: &DateTime<Tz>) -> Option<EventVisitModel> {
        let snap = self.inner.load();
        let n = now_num64(now, "yyMMddHHmm");
        snap.visit_events
            .iter()
            .find(|e| e.begin_date <= n && n < e.ended_date)
            .cloned()
    }

    pub fn running_xmas_event(&self, now: &DateTime<Tz>) -> Option<EventXmasModel> {
        let snap = self.inner.load();
        let n = now_num64(now, "yyMMddHHmm");
        snap.xmas_events
            .iter()
            .find(|e| e.begin_date <= n && n < e.ended_date)
            .cloned()
    }

    pub fn visit_event_by_id(&self, id: i32) -> Option<EventVisitModel> {
        let snap = self.inner.load();
        snap.visit_events.iter().find(|e| e.id == id).cloned()
    }

    pub fn visit_event_enabled(e: Option<&EventVisitModel>, now: &DateTime<Tz>) -> bool {
        let Some(e) = e else {
            return false;
        };
        let n = now_num64(now, "yyMMddHHmm");
        e.begin_date <= n && n < e.ended_date
    }

    pub fn get_pc_cafe(&self, typ: i32) -> Option<PCCafeModel> {
        let snap = self.inner.load();
        snap.cafes.iter().find(|c| c.cafe_type == typ).cloned()
    }

    pub fn get_pc_cafe_rewards(&self, typ: i32) -> Vec<ItemsModel> {
        self.get_pc_cafe(typ)
            .map(|c| c.rewards)
            .unwrap_or_default()
    }
}

// Keep `convert_date` referenced here for callers migrating from Go.
#[allow(dead_code)]
fn _unused_convert_date_ref(s: &str, tz: Tz) -> DateTime<Tz> {
    convert_date(s, tz)
}

pub fn visit_event_enabled<T: chrono::Datelike + chrono::Timelike>(
    e: &EventVisitModel,
    now: T,
) -> bool {
    let n = now_num64(&now, "yyMMddHHmm");
    e.begin_date <= n && n < e.ended_date
}
