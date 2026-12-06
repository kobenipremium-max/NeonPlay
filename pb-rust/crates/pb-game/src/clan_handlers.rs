use crate::clan_war_handlers::{clan_rank_bounds, release_clan_match_player};
use crate::db_worker::AccountHandle;
use crate::game_server::{GameManager, GameSession};
use crate::player_commands::{write_u16z, write_utf16_raw};
use crate::room_model::{SLOT_STATE_CLAN, SLOT_STATE_NORMAL};
use crate::room_packets::{err_ack, slot_one_info_ack};
use crate::social_handlers::{
    ban_state, create_note, NoteEntry, FRIEND_STATE_LOBBY, FRIEND_STATE_OFFLINE,
    FRIEND_STATE_ONLINE, FRIEND_STATE_ROOM,
};
use chrono::Utc;
use deadpool_postgres::Pool;
use pb_auth::packets::cs_write_u;
use pb_auth::announce_ack;
use pb_proto_pb::packet::{Reader, Writer};
use pb_shared::{
    as_bool, as_int, as_int64, as_str, as_u32, config_now, get_account_db, get_clan_db,
    get_clan_players, now_num64, query_maps, query_one_map, update1, update_db, Account,
    ClanModel, SqlParam,
};
use rand::Rng;
use std::sync::Arc;

pub const CLAN_NOTE_INVITE: i32 = 1;
pub const CLAN_NOTE_INVITE_ACCEPT: i32 = 2;
pub const CLAN_NOTE_INVITE_DENY: i32 = 3;
pub const CLAN_NOTE_JOIN_ACCEPT: i32 = 4;
pub const CLAN_NOTE_JOIN_DENY: i32 = 5;
pub const CLAN_NOTE_SECESSION: i32 = 6;
pub const CLAN_NOTE_DEPORTATION: i32 = 7;
pub const CLAN_NOTE_MASTER: i32 = 8;
pub const CLAN_NOTE_STAFF: i32 = 9;
pub const CLAN_NOTE_REGULAR: i32 = 10;

pub const NOTE_TYPE_CLAN: i32 = 4;
pub const NOTE_TYPE_CLAN_ASK: i32 = 5;

#[derive(Debug, Clone, Default)]
pub struct ClanRow {
    pub id: i32,
    pub name: String,
    pub logo: u32,
    pub info: String,
    pub news: String,
    pub owner_id: i64,
    pub rank: i32,
    pub exp: i32,
    pub points: i32,
    pub create_date: i32,
    pub max_players: i32,
    pub name_color: i32,
    pub effects: i32,
    pub matches: i32,
    pub wins: i32,
    pub loses: i32,
    pub authority: i32,
    pub rank_limit: i32,
    pub min_age: i32,
    pub max_age: i32,
    pub join_permission: i32,
}

#[derive(Debug, Clone, Default)]
pub struct ClanHighlight {
    pub nick: String,
    pub nick_color: i32,
    pub value: u32,
}

const MEDAL_STEPS: &[[u32; 4]] = &[
    [500, 2, 1, 0x3E4CCCCD],
    [700, 3, 1, 0x3D4CCCCD],
    [1000, 5, 1, 0x3E4CCCCD],
    [1300, 8, 1, 0x3D4CCCCD],
    [1700, 2, 2, 0x3F000000],
    [2000, 3, 2, 0x3DCCCCCD],
    [2500, 5, 2, 0x3E99999A],
    [3000, 8, 2, 0x3DA3D70A],
    [4000, 4, 1, 0x40000000],
    [5000, 7, 1, 0x3E99999A],
    [6000, 2, 3, 0x3F400000],
    [7000, 3, 3, 0x3E19999A],
    [8000, 5, 3, 0x3F000000],
    [10000, 8, 3, 0x3DF5C28F],
    [12000, 4, 2, 0x40400000],
    [14000, 7, 2, 0x3F000000],
    [16000, 1, 1, 0x3E4CCCCD],
    [18000, 2, 4, 0x3F800000],
    [20000, 3, 4, 0x3E4CCCCD],
    [23000, 5, 4, 0x3F333333],
    [25000, 8, 4, 0x3E19999A],
    [28000, 4, 3, 0x40800000],
    [30000, 7, 3, 0x3F333333],
    [32000, 1, 2, 0x3F000000],
    [35000, 4, 4, 0x40A00000],
    [37000, 7, 4, 0x3F666666],
    [40000, 1, 3, 0x3F400000],
    [43000, 6, 1, 0x3D4CCCCD],
    [45000, 1, 4, 0x3F800000],
    [50000, 6, 2, 0x3DCCCCCD],
];

pub fn clan_unit(n: i32) -> i32 {
    if n >= 250 {
        7
    } else if n >= 200 {
        6
    } else if n >= 150 {
        5
    } else if n >= 100 {
        4
    } else if n >= 50 {
        3
    } else if n >= 30 {
        2
    } else if n >= 10 {
        1
    } else {
        0
    }
}

pub fn clan_status_u64(status: u32, online: bool) -> u64 {
    let ch = status & 0xff;
    let room = (status >> 8) & 0xff;
    let srv = (status >> 16) & 0xff;
    let cm = (status >> 24) & 0xff;

    let mut st = FRIEND_STATE_ONLINE as u32;
    let mut rr = 0u32;
    let mut cc = 0u32;
    let mut ss = 0u32;
    if !online {
        st = FRIEND_STATE_OFFLINE as u32;
    } else if room != 255 && !(cm != 255 || room == 255) {
        st = FRIEND_STATE_ROOM as u32;
        rr = room;
        cc = ch;
    } else if (cm != 255 || room == 255) && ch != 255 {
        st = FRIEND_STATE_LOBBY as u32;
        cc = ch;
    }
    if online && srv != 255 {
        ss = srv;
    }
    let low = ((st & 0xff) << 28) | ((ss & 0xff) << 20) | ((cc & 0xff) << 12) | (rr & 0xfff);
    let high = if cm != 255 { u64::from(cm + 1) } else { 0 };
    (high << 32) | u64::from(low)
}

pub async fn update_clan_online_status(mgr: &GameManager, p: &Account, online: bool) {
    if p.is_bot_sim || p.clan_id <= 0 {
        return;
    }
    let st = clan_status_u64(p.status.buffer(), online);
    let mut w = Writer::new(20);
    w.write_h(851).write_i64(p.player_id).write_q(st);
    mgr.send_to_clan(p.clan_id, &w.into_bytes());
}

fn row_to_clan(x: &pb_shared::RowMap) -> ClanRow {
    let mut max_p = as_int(x.get("max_players"));
    if max_p <= 0 {
        max_p = 50;
    }
    let pts = if x.get("point").map_or(false, |v| !matches!(v, pb_shared::DbVal::Null)) {
        as_int(x.get("point"))
    } else {
        1000
    };
    ClanRow {
        id: as_int(x.get("id")),
        name: as_str(x.get("name")),
        logo: as_u32(x.get("logo")),
        info: as_str(x.get("info")),
        news: as_str(x.get("news")),
        owner_id: as_int64(x.get("owner_id")),
        rank: as_int(x.get("rank")),
        exp: as_int(x.get("exp")),
        points: pts,
        create_date: as_int(x.get("create_date")),
        max_players: max_p,
        name_color: as_int(x.get("name_color")),
        effects: as_int(x.get("effects")),
        matches: as_int(x.get("matches")),
        wins: as_int(x.get("match_wins")),
        loses: as_int(x.get("match_loses")),
        authority: as_int(x.get("authority")),
        rank_limit: as_int(x.get("rank_limit")),
        min_age: as_int(x.get("min_age_limit")),
        max_age: as_int(x.get("max_age_limit")),
        join_permission: as_int(x.get("join_permission")),
    }
}

pub async fn clan_by_id(pool: Option<&Pool>, id: i32) -> Option<ClanRow> {
    if id <= 0 {
        return None;
    }
    let pool = pool?;
    let x = query_one_map(pool, "SELECT * FROM system_clan WHERE id=$1", &[&id])
        .await
        .ok()
        .flatten()?;
    Some(row_to_clan(&x))
}

pub async fn all_clans_db(pool: Option<&Pool>) -> Vec<ClanRow> {
    let Some(pool) = pool else {
        return Vec::new();
    };
    let Ok(rows) = query_maps(pool, "SELECT * FROM system_clan ORDER BY id ASC", &[]).await else {
        return Vec::new();
    };
    rows.iter().map(row_to_clan).collect()
}

pub(crate) async fn clan_account_lookup(mgr: &GameManager, pid: i64) -> Option<AccountHandle> {
    if let Some(a) = mgr.get_account(pid) {
        if !a.lock().is_bot_sim {
            return Some(a);
        }
    }
    let pool = mgr.db_pool()?;
    let acc = get_account_db(pool, "player_id", SqlParam::I64(pid), 31, false, Utc::now())
        .await
        .ok()
        .flatten()?;
    Some(Arc::new(parking_lot::Mutex::new(acc)))
}

async fn clan_message_count(pool: Option<&Pool>, pid: i64) -> i32 {
    let Some(pool) = pool else {
        return 0;
    };
    query_one_map(
        pool,
        "SELECT COUNT(*) AS n FROM player_messages WHERE owner_id=$1",
        &[&pid],
    )
    .await
    .ok()
    .flatten()
    .map_or(0, |m| as_int(m.get("n")))
}

fn is_clan_staff(clan_access: i32, player_id: i64, cl: &ClanRow) -> bool {
    (1..=2).contains(&clan_access) || player_id == cl.owner_id
}

pub fn clan_medal_info_ack() -> Vec<u8> {
    let mut w = Writer::new(16 + 16 + MEDAL_STEPS.len() * 24);
    w.write_h(991).write_d(0).write_c(0);
    for slot in [1u32, 2u32] {
        w.write_d(slot).write_d(MEDAL_STEPS.len() as u32);
        for st in MEDAL_STEPS {
            w.write_d(st[0])
                .write_h(st[1] as u16)
                .write_h(st[2] as u16)
                .write_d(st[3]);
        }
    }
    w.into_bytes()
}

pub fn clan_chat_ack(nick: &str, gm: bool, nick_color: i32, text: &str) -> Vec<u8> {
    let n_runes = nick.chars().count();
    let t_runes = text.chars().count();
    let mut w = Writer::new(64 + t_runes * 2);
    w.write_h(855).write_c((n_runes + 1) as u8);
    write_u16z(&mut w, nick);
    w.write_c(if gm { 1 } else { 0 })
        .write_c(nick_color as u8)
        .write_c((t_runes + 1) as u8);
    write_u16z(&mut w, text);
    w.into_bytes()
}

pub async fn clan_member_info_ack_bytes(pool: Option<&Pool>, p: &Account) -> Vec<u8> {
    let Some(pool) = pool else {
        let mut w = Writer::new(8);
        w.write_h(845).write_c(0);
        return w.into_bytes();
    };
    if p.clan_id <= 0 {
        let mut w = Writer::new(8);
        w.write_h(845).write_c(0);
        return w.into_bytes();
    }
    let rows = query_maps(
        pool,
        "SELECT a.player_id, a.nickname, a.rank, a.online, a.status,
                COALESCE(s.clan_match_wins,0) AS w, COALESCE(s.clan_match_loses,0) AS l,
                COALESCE(e.namecard_id,0) AS nc, COALESCE(b.nick_border_color,0) AS nb
         FROM accounts a
         LEFT JOIN player_stat_clans s ON s.owner_id=a.player_id
         LEFT JOIN player_equipments e ON e.owner_id=a.player_id
         LEFT JOIN player_bonus b ON b.owner_id=a.player_id
         WHERE a.clan_id=$1 AND a.player_id<>$2",
        &[&p.clan_id, &p.player_id],
    )
    .await
    .unwrap_or_default();

    let valid: Vec<_> = rows
        .into_iter()
        .filter(|x| !as_str(x.get("nickname")).is_empty() && as_int64(x.get("player_id")) >= 1)
        .collect();

    let mut w = Writer::new(16 + valid.len() * 96);
    w.write_h(845).write_c(valid.len() as u8);
    for x in &valid {
        let nick = as_str(x.get("nickname"));
        w.write_c((nick.chars().count() + 1) as u8);
        write_u16z(&mut w, &nick);
        w.write_i64(as_int64(x.get("player_id")))
            .write_q(clan_status_u64(
                as_u32(x.get("status")),
                as_bool(x.get("online")),
            ))
            .write_c(as_int(x.get("rank")) as u8)
            .write_d(as_int(x.get("w")) as u32)
            .write_d(as_int(x.get("l")) as u32)
            .write_d(as_int(x.get("nc")) as u32)
            .write_c(as_int(x.get("nb")) as u8)
            .write_d(10)
            .write_d(20)
            .write_d(30);
    }
    w.into_bytes()
}

pub async fn clan_member_insert_ack(mgr: &GameManager, a: &Account) -> Vec<u8> {
    let mut w = Writer::new(128);
    w.write_h(847)
        .write_c((a.nickname.chars().count() + 1) as u8);
    write_u16z(&mut w, &a.nickname);
    w.write_i64(a.player_id)
        .write_q(clan_status_u64(
            a.status.buffer(),
            mgr.is_real_online(a.player_id),
        ))
        .write_c(a.get_rank() as u8)
        .write_c(a.nick_color as u8);

    let mut wins = 0i32;
    let mut loses = 0i32;
    if let Some(pool) = mgr.db_pool() {
        if let Ok(Some(row)) = query_one_map(
            pool,
            "SELECT clan_match_wins AS w, clan_match_loses AS l FROM player_stat_clans WHERE owner_id=$1",
            &[&a.player_id],
        )
        .await
        {
            wins = as_int(row.get("w"));
            loses = as_int(row.get("l"));
        }
    }
    w.write_d(wins as u32)
        .write_d(loses as u32)
        .write_d(a.equipment.name_card_id as u32)
        .write_c(a.bonus.nick_border_color as u8)
        .write_d(10)
        .write_d(20)
        .write_d(30);
    w.into_bytes()
}

fn clip_utf8_bytes(s: &str, max_bytes: usize) -> &[u8] {
    let b = s.as_bytes();
    if b.len() <= max_bytes {
        return b;
    }
    let mut cut = 0usize;
    for (idx, _) in s.char_indices() {
        if idx > max_bytes {
            break;
        }
        cut = idx;
    }
    &b[..cut]
}

pub fn encode_clan_detail_tail(
    prev_exp: u32,
    next_exp: u32,
    highlights: &[ClanHighlight; 5],
) -> Vec<u8> {
    let mut tail = vec![0u8; 148];
    tail[0] = 0x53; // 'S': extended Sorotan + EXP bounds block
    tail[1..5].copy_from_slice(&prev_exp.to_le_bytes());
    tail[5..9].copy_from_slice(&next_exp.to_le_bytes());
    for (i, h) in highlights.iter().enumerate() {
        let off = 9 + i * 27;
        let nick_bytes = clip_utf8_bytes(&h.nick, 22);
        tail[off..off + nick_bytes.len()].copy_from_slice(nick_bytes);
        tail[off + 22] = h.nick_color as u8;
        tail[off + 23..off + 27].copy_from_slice(&h.value.to_le_bytes());
    }
    tail
}

pub async fn clan_highlights(
    mgr: &GameManager,
    cl: Option<&ClanRow>,
    owner_nick: &str,
    owner_color: i32,
) -> [ClanHighlight; 5] {
    let mut out = [
        ClanHighlight {
            nick: owner_nick.to_string(),
            nick_color: owner_color,
            value: 0,
        },
        ClanHighlight {
            nick: owner_nick.to_string(),
            nick_color: owner_color,
            value: 0,
        },
        ClanHighlight {
            nick: owner_nick.to_string(),
            nick_color: owner_color,
            value: 0,
        },
        ClanHighlight {
            nick: owner_nick.to_string(),
            nick_color: owner_color,
            value: 0,
        },
        ClanHighlight {
            nick: owner_nick.to_string(),
            nick_color: owner_color,
            value: 0,
        },
    ];
    let (Some(cl), Some(pool)) = (cl, mgr.db_pool()) else {
        return out;
    };
    let Ok(rows) = query_maps(
        pool,
        "SELECT a.player_id, a.nickname, a.nick_color, COALESCE(a.experience,0) AS exp,
                COALESCE(b.kills_count,0) AS kills,
                COALESCE(b.deaths_count,0) AS deaths,
                COALESCE(b.matches,0) AS matches,
                COALESCE(b.match_wins,0) AS wins
         FROM accounts a
         LEFT JOIN player_stat_basics b ON b.owner_id=a.player_id
         WHERE a.clan_id=$1
         ORDER BY (CASE WHEN a.player_id=$2 THEN 0 ELSE 1 END), a.experience DESC",
        &[&cl.id, &cl.owner_id],
    )
    .await
    else {
        return out;
    };
    if rows.is_empty() {
        return out;
    }

    let mut best_val = [-1i64; 5];
    let mut best_owner = [false; 5];
    for r in &rows {
        let nick = as_str(r.get("nickname"));
        if nick.is_empty() {
            continue;
        }
        let color = as_int(r.get("nick_color"));
        let is_owner = as_int64(r.get("player_id")) == cl.owner_id;
        let exp_v = as_int64(r.get("exp"));
        let kills_v = as_int64(r.get("kills"));
        let deaths_v = as_int64(r.get("deaths"));
        let wins_v = as_int64(r.get("wins"));
        let matches_v = as_int64(r.get("matches"));
        let kd_scaled = if kills_v > 0 || deaths_v > 0 {
            let denom = (deaths_v as f64).max(1.0);
            ((kills_v as f64 / denom) * 100.0).round() as i64
        } else {
            0
        };
        let vals = [exp_v, kills_v, wins_v, kd_scaled, matches_v];
        for (i, &raw_v) in vals.iter().enumerate() {
            let v = raw_v.max(0);
            if v > best_val[i] || (v == best_val[i] && is_owner && !best_owner[i]) {
                best_val[i] = v;
                best_owner[i] = is_owner;
                out[i].nick = nick.clone();
                out[i].nick_color = color;
                out[i].value = v.min(i64::from(u32::MAX)) as u32;
            }
        }
    }
    out
}

pub async fn clan_detail_ack(mgr: &GameManager, echo: u32, cl: Option<&ClanRow>) -> Vec<u8> {
    let mut full = vec![0u8; 1607];
    if let (Some(cl), Some(pool)) = (cl, mgr.db_pool()) {
        let mut blob = Writer::new(1620);
        let owner = query_one_map(
            pool,
            "SELECT nickname, nick_color, rank FROM accounts WHERE player_id=$1",
            &[&cl.owner_id],
        )
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        let owner_nick = as_str(owner.get("nickname"));
        let owner_color = as_int(owner.get("nick_color"));
        let n = get_clan_players(pool, cl.id).await;
        blob.write_d(cl.id as u32);
        let _ = cs_write_u(&mut blob, &cl.name, 34);
        blob.write_c(cl.rank as u8)
            .write_c(n as u8)
            .write_c(cl.max_players as u8)
            .write_d(cl.create_date as u32)
            .write_d(cl.logo);
        blob.write_c(cl.name_color as u8)
            .write_c(cl.effects as u8)
            .write_c(clan_unit(n) as u8);
        blob.write_d(cl.exp as u32)
            .write_i64(cl.owner_id)
            .zeros(4);
        let _ = cs_write_u(&mut blob, &owner_nick, 66);
        blob.write_c(owner_color as u8)
            .write_c(as_int(owner.get("rank")) as u8);
        let _ = cs_write_u(&mut blob, &cl.info, 510);
        blob.zeros(41);
        blob.write_c(cl.join_permission as u8)
            .write_c(cl.rank_limit as u8)
            .write_c(cl.max_age as u8)
            .write_c(cl.min_age as u8)
            .write_c(cl.authority as u8);
        let _ = cs_write_u(&mut blob, &cl.news, 510);
        blob.write_d(cl.points as u32)
            .write_d(cl.wins as u32)
            .write_d(cl.loses as u32)
            .zeros(96);
        blob.write_d(cl.matches as u32)
            .write_d(cl.wins as u32)
            .write_d(cl.loses as u32)
            .write_d(0)
            .write_d(0)
            .zeros(20);
        blob.zeros(48)
            .zeros(48)
            .write_d(0)
            .write_d(0)
            .write_c(0)
            .write_d(cl.rank as u32);
        let (prev_exp, next_exp) = clan_rank_bounds(cl.rank, cl.exp);
        let hi = clan_highlights(mgr, Some(cl), &owner_nick, owner_color).await;
        blob.write_b(&encode_clan_detail_tail(prev_exp, next_exp, &hi));
        let raw = blob.into_bytes();
        let n_copy = raw.len().min(full.len());
        full[..n_copy].copy_from_slice(&raw[..n_copy]);
    }
    let mut w = Writer::new(1616);
    w.write_h(801).write_d(echo).write_b(&full);
    w.into_bytes()
}

async fn clan_accept_result_ack(
    mgr: &GameManager,
    cl: &ClanRow,
    owner: Option<&Account>,
    count: i32,
) -> Vec<u8> {
    let (owner_nick, owner_color, owner_rank) = match owner {
        Some(o) => (o.nickname.as_str(), o.nick_color, o.get_rank()),
        None => ("", 0, 0),
    };
    let unit = if let Some(pool) = mgr.db_pool() {
        clan_unit(get_clan_players(pool, cl.id).await)
    } else {
        0
    };
    let mut w = Writer::new(1300);
    w.write_h(824).write_d(cl.id as u32);
    let _ = cs_write_u(&mut w, &cl.name, 34);
    w.write_c(cl.rank as u8)
        .write_c(count as u8)
        .write_c(cl.max_players as u8)
        .write_d(cl.create_date as u32)
        .write_d(cl.logo);
    w.write_c(cl.name_color as u8)
        .write_c(cl.effects as u8)
        .write_c(unit as u8);
    w.write_d(cl.exp as u32).write_d(10).write_i64(cl.owner_id);
    let _ = cs_write_u(&mut w, owner_nick, 66);
    w.write_c(owner_color as u8).write_c(owner_rank as u8);
    let _ = cs_write_u(&mut w, &cl.info, 510);
    let _ = cs_write_u(&mut w, "Temp", 42);
    w.write_c(cl.rank_limit as u8)
        .write_c(cl.min_age as u8)
        .write_c(cl.max_age as u8)
        .write_c(cl.authority as u8);
    let _ = cs_write_u(&mut w, &cl.news, 510);
    w.write_d(cl.matches as u32)
        .write_d(cl.wins as u32)
        .write_d(cl.loses as u32)
        .write_d(cl.matches as u32)
        .write_d(cl.wins as u32)
        .write_d(cl.loses as u32);
    w.into_bytes()
}

async fn send_clan_note(
    mgr: &GameManager,
    owner: &AccountHandle,
    cl: &ClanRow,
    sender: i64,
    clan_note: i32,
    note_type: i32,
    text: &str,
) {
    create_note(
        mgr,
        owner,
        NoteEntry {
            sender_id: sender,
            sender_name: cl.name.clone(),
            msg_type: note_type,
            text: text.to_string(),
            clan_id: cl.id,
            clan_note,
            days: 15,
            ..Default::default()
        },
    )
    .await;
}

pub async fn handle_clan_enter(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (rm_opt, slot_id, player_id, clan_id, clan_access, nick, clan_struct_id) = {
        let p = acc_arc.lock();
        (
            mgr.room_of(&p),
            p.slot_id,
            p.player_id,
            p.clan_id,
            p.clan_access,
            p.nickname.clone(),
            p.clan.id,
        )
    };
    if let Some(rm) = rm_opt {
        let mut g = rm.lock();
        g.change_slot_state(slot_id, SLOT_STATE_CLAN, false);
        g.update_slots_info();
    }

    let pool = mgr.db_pool();
    let mut req = 0i32;
    if clan_id == 0 && !nick.is_empty() {
        if let Some(pool) = pool {
            if let Ok(Some(row)) = query_one_map(
                pool,
                "SELECT clan_id FROM system_clan_invites WHERE player_id=$1 LIMIT 1",
                &[&player_id],
            )
            .await
            {
                req = as_int(row.get("clan_id"));
            }
        }
    }
    let id = if req > 0 { req } else { clan_struct_id };
    let now = config_now(Some(&mgr.cfg));

    let mut w = Writer::new(32);
    w.write_h(770)
        .write_d(0)
        .write_d(id as u32)
        .write_d(clan_access as u32);
    if !(id != 0 && clan_access != 0) {
        let n = all_clans_db(pool).await.len();
        let pages = (n + 14) / 15;
        w.write_d(n as u32)
            .write_c(15)
            .write_h(pages as u16)
            .write_d(now_num64(&now, "MMddHHmmss") as u32);
    }
    sess.send_packet(&w.into_bytes());
    sess.send_packet(&clan_medal_info_ack());
    if clan_struct_id > 0 && req == 0 {
        if let Some(cl) = clan_by_id(pool, clan_struct_id).await {
            sess.send_packet(&clan_detail_ack(mgr, 0, Some(&cl)).await);
        }
    }
}

pub async fn handle_clan_leave(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (rm_opt, slot_id) = {
        let p = acc_arc.lock();
        (mgr.room_of(&p), p.slot_id)
    };
    if let Some(rm) = rm_opt {
        rm.lock().change_slot_state(slot_id, SLOT_STATE_NORMAL, true);
    }
    sess.send_packet(&err_ack(772, 0));
}

pub async fn handle_clan_list(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let mut start = 0usize;
    if r.remaining() >= 2 {
        let sc = r.read_c().unwrap_or(0);
        start = usize::from(sc);
        let n_len = r.read_c().unwrap_or(0);
        let _ = r.read_u(usize::from(n_len) * 2);
        let _ = r.read_c();
        let _ = r.read_c();
    }
    let clans = all_clans_db(mgr.db_pool()).await;
    if start > clans.len() {
        start = clans.len();
    }
    let end = (start + 15).min(clans.len());
    let rows = &clans[start..end];
    let mut w = Writer::new(64 + rows.len() * 128);
    w.write_h(1000)
        .write_d(0)
        .write_h(rows.len() as u16)
        .write_h(clans.len() as u16)
        .write_h(start as u16);
    for cl in rows {
        w.write_d(cl.id as u32)
            .write_c((cl.name.chars().count() + 1) as u8);
        write_u16z(&mut w, &cl.name);
        w.write_d(cl.logo)
            .write_h((cl.info.chars().count() + 1) as u16);
        write_u16z(&mut w, &cl.info);
        w.write_c(0);
    }
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_clan_detail(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let mut id = acc_arc.lock().clan_id;
    let mut echo = 0u32;
    if r.remaining() >= 4 {
        id = r.read_d().unwrap_or(0) as i32;
    }
    if r.remaining() >= 1 {
        echo = u32::from(r.read_c().unwrap_or(0));
    }
    acc_arc.lock().find_clan_id = id;
    let Some(cl) = clan_by_id(mgr.db_pool(), id).await else {
        return;
    };
    sess.send_packet(&clan_detail_ack(mgr, echo, Some(&cl)).await);
}

pub async fn handle_clan_simple_info(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(id32) = r.read_d() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    acc_arc.lock().find_clan_id = id32 as i32;
    let pool = mgr.db_pool();
    let cl_opt = clan_by_id(pool, id32 as i32).await;
    let err_code = if cl_opt.is_none() { 0x8000_0000 } else { 0 };
    let mut w = Writer::new(128);
    w.write_h(1002).write_d(0).write_h(0).write_d(err_code);
    if let Some(cl) = cl_opt {
        let n = if let Some(pool) = pool {
            get_clan_players(pool, cl.id).await
        } else {
            0
        };
        let name: String = cl.name.chars().take(33).collect();
        let name_len = name.chars().count();
        w.write_d(cl.points as u32)
            .write_c(cl.name_color as u8)
            .write_d(cl.loses as u32)
            .write_d(cl.wins as u32)
            .write_d(cl.matches as u32)
            .write_d(cl.logo)
            .write_c(clan_unit(n) as u8)
            .write_c(cl.max_players as u8)
            .write_c(n as u8)
            .write_c(name_len as u8);
        write_utf16_raw(&mut w, &name);
        w.write_i64(cl.owner_id).write_c(cl.rank as u8);
    }
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_clan_member_context(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let id = {
        let p = acc_arc.lock();
        if p.clan_id != 0 {
            p.clan_id
        } else {
            p.find_clan_id
        }
    };
    if id == 0 {
        sess.send_packet(&err_ack(803, 0xffff_ffff));
        return;
    }
    let n = if let Some(pool) = mgr.db_pool() {
        get_clan_players(pool, id).await
    } else {
        0
    };
    let pages = (n + 13) / 14;
    let now = config_now(Some(&mgr.cfg));
    let mut w = Writer::new(16);
    w.write_h(803)
        .write_d(0)
        .write_c(n as u8)
        .write_c(14)
        .write_c(pages as u8)
        .write_d(now_num64(&now, "MMddHHmmss") as u32);
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_clan_member_list(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let page = if r.remaining() >= 1 {
        usize::from(r.read_c().unwrap_or(0))
    } else {
        0
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let id = {
        let p = acc_arc.lock();
        if p.clan_id != 0 {
            p.clan_id
        } else {
            p.find_clan_id
        }
    };
    let pool = mgr.db_pool();
    let Some(cl) = clan_by_id(pool, id).await else {
        sess.send_packet(&err_ack(805, 0xffff_ffff));
        return;
    };
    let all_rows = if let Some(pool) = pool {
        query_maps(
            pool,
            "SELECT a.player_id, a.nickname, a.nick_color, a.rank, a.online, a.clan_access, a.clan_date, a.status,
                    COALESCE(s.clan_match_wins,0) AS w, COALESCE(s.clan_match_loses,0) AS l, COALESCE(e.namecard_id,0) AS nc
             FROM accounts a
             LEFT JOIN player_stat_clans s ON s.owner_id=a.player_id
             LEFT JOIN player_equipments e ON e.owner_id=a.player_id
             WHERE a.clan_id=$1",
            &[&cl.id],
        )
        .await
        .unwrap_or_default()
    } else {
        Vec::new()
    };

    let start = (page * 14).min(all_rows.len());
    let end = (start + 14).min(all_rows.len());
    let rows = &all_rows[start..end];
    let mut w = Writer::new(16 + rows.len() * 114);
    w.write_h(805)
        .write_d(0)
        .write_c(page as u8)
        .write_c(rows.len() as u8);
    for x in rows {
        let pid = as_int64(x.get("player_id"));
        let mut online = as_bool(x.get("online"));
        let mut st = as_u32(x.get("status"));
        if let Some(live) = mgr.get_account(pid) {
            if mgr.is_real_online(pid) {
                online = true;
                st = live.lock().status.buffer();
            }
        }
        w.write_i64(pid);
        let _ = cs_write_u(&mut w, &as_str(x.get("nickname")), 66);
        w.write_c(as_int(x.get("rank")) as u8)
            .write_c(as_int(x.get("clan_access")) as u8)
            .write_q(clan_status_u64(st, online))
            .write_d(as_u32(x.get("clan_date")))
            .write_c(as_int(x.get("nick_color")) as u8)
            .write_d(as_int(x.get("w")) as u32)
            .write_d(as_int(x.get("l")) as u32)
            .write_d(as_int(x.get("nc")) as u32)
            .write_c(0)
            .write_d(10)
            .write_d(20)
            .write_d(30);
    }
    sess.send_packet(&w.into_bytes());
}

fn gen_random_clan_logo() -> u32 {
    let mut rng = rand::thread_rng();
    let bc = rng.gen_range(1u32..=10);
    let bi = rng.gen_range(1u32..=27);
    let si = rng.gen_range(1u32..=81);
    let sc = rng.gen_range(1u32..=10);
    (bc << 24) | (bi << 16) | (si << 8) | sc
}

pub async fn handle_clan_create(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let _ = r.read_d();
    let name = r.read_u(34).unwrap_or_default().trim().to_string();
    let info = r.read_u(510).unwrap_or_default().trim().to_string();
    let mut logo = if r.remaining() >= 4 {
        r.read_d().unwrap_or(0)
    } else {
        0
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };

    let send_create_ack = |err_code: u32, cl: Option<&ClanRow>| {
        let p = acc_arc.lock();
        let mut w = Writer::new(1600);
        w.write_h(807).write_d(err_code);
        if err_code == 0 {
            if let Some(cl) = cl {
                w.write_d(cl.id as u32);
                let _ = cs_write_u(&mut w, &cl.name, 34);
                w.write_c(cl.rank as u8)
                    .write_c(1)
                    .write_c(cl.max_players as u8)
                    .write_d(cl.create_date as u32)
                    .write_d(cl.logo)
                    .zeros(11)
                    .write_i64(cl.owner_id);
                w.write_s(&p.nickname, 66);
                w.write_c(p.nick_color as u8).write_c(p.get_rank() as u8);
                let _ = cs_write_u(&mut w, &cl.info, 510);
                let _ = cs_write_u(&mut w, "Temp", 42);
                w.write_c(cl.rank_limit as u8)
                    .write_c(cl.min_age as u8)
                    .write_c(cl.max_age as u8)
                    .write_c(cl.authority as u8);
                let _ = cs_write_u(&mut w, "", 510);
                w.zeros(44);
                w.write_b(&f64::from(cl.points).to_bits().to_le_bytes());
                w.write_b(&60.0f64.to_bits().to_le_bytes());
                w.zeros(16);
                w.write_b(&f64::from(cl.points).to_bits().to_le_bytes());
                w.write_b(&60.0f64.to_bits().to_le_bytes());
                w.zeros(80).zeros(66).write_d(p.gold as u32);
            }
        }
        sess.send_packet(&w.into_bytes());
    };

    let Some(pool) = mgr.db_pool() else {
        send_create_ack(0x8000_1048, None);
        return;
    };
    let (player_id, clan_id, gold, rank) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id, p.gold, p.get_rank())
    };
    let inv_cnt = query_one_map(
        pool,
        "SELECT COUNT(*) AS n FROM system_clan_invites WHERE player_id=$1",
        &[&player_id],
    )
    .await
    .ok()
    .flatten()
    .map_or(0, |m| as_int(m.get("n")));
    if clan_id > 0 || inv_cnt > 0 {
        send_create_ack(0x8000_105c, None);
        return;
    }
    if gold < mgr.cfg.min_create_gold || rank < mgr.cfg.min_create_rank {
        send_create_ack(0x8000_104a, None);
        return;
    }
    let dup_name = query_one_map(
        pool,
        "SELECT COUNT(*) AS n FROM system_clan WHERE name=$1",
        &[&name],
    )
    .await
    .ok()
    .flatten()
    .map_or(0, |m| as_int(m.get("n")));
    if name.is_empty() || dup_name > 0 {
        send_create_ack(0x8000_105a, None);
        return;
    }
    if logo == 0 || logo == 0xffff_ffff {
        for _ in 0..64 {
            let cand = gen_random_clan_logo();
            let cand64 = i64::from(cand);
            let dup = query_one_map(
                pool,
                "SELECT COUNT(*) AS n FROM system_clan WHERE logo=$1",
                &[&cand64],
            )
            .await
            .ok()
            .flatten()
            .map_or(0, |m| as_int(m.get("n")));
            if dup == 0 {
                logo = cand;
                break;
            }
        }
    }
    let logo64 = i64::from(logo);
    let dup_logo = query_one_map(
        pool,
        "SELECT COUNT(*) AS n FROM system_clan WHERE logo=$1",
        &[&logo64],
    )
    .await
    .ok()
    .flatten()
    .map_or(0, |m| as_int(m.get("n")));
    if logo == 0 || logo == 0xffff_ffff || dup_logo > 0 {
        send_create_ack(0x8000_0000, None);
        return;
    }
    let max_clans = mgr.cfg.max_active_clans;
    if max_clans > 0 && (all_clans_db(Some(pool)).await.len() as i32) > max_clans {
        send_create_ack(0x8000_1055, None);
        return;
    }

    if !crate::item_handlers::debit_or_credit_money_handle(
        Some(pool),
        &acc_arc,
        -mgr.cfg.min_create_gold,
        0,
        0,
    )
    .await
    {
        send_create_ack(0x8000_104a, None);
        return;
    }

    let now = config_now(Some(&mgr.cfg));
    let today_num = now_num64(&now, "yyyyMMdd");
    let Ok(client) = pool.get().await else {
        crate::item_handlers::debit_or_credit_money_handle(
            Some(pool),
            &acc_arc,
            mgr.cfg.min_create_gold,
            0,
            0,
        )
        .await;
        send_create_ack(0x8000_1048, None);
        return;
    };
    let id: i32 = match client
        .query_one(
            "INSERT INTO system_clan (name, owner_id, create_date, info, best_exp, best_participants, best_wins, best_kills, best_headshots, logo)
             VALUES ($1, $2, $3, $4, '0-0', '0-0', '0-0', '0-0', '0-0', $5) RETURNING id",
            &[&name, &player_id, &today_num, &info, &logo64],
        )
        .await
    {
        Ok(row) => row.get(0),
        Err(_) => {
            crate::item_handlers::debit_or_credit_money_handle(
                Some(pool),
                &acc_arc,
                mgr.cfg.min_create_gold,
                0,
                0,
            )
            .await;
            send_create_ack(0x8000_1048, None);
            return;
        }
    };
    if !update_db(
        pool,
        "accounts",
        "player_id",
        SqlParam::I64(player_id),
        &["clan_access", "clan_date", "clan_id"],
        &[
            SqlParam::I32(1),
            SqlParam::I64(today_num),
            SqlParam::I32(id),
        ],
    )
    .await
    {
        send_create_ack(0x8000_1048, None);
        return;
    }
    if id <= 0 {
        send_create_ack(0x8000_104b, None);
        return;
    }
    let clan_model = get_clan_db(pool, id).await;
    {
        let mut p = acc_arc.lock();
        p.clan_id = id;
        p.clan_access = 1;
        p.clan_date = today_num as u32;
        p.clan = clan_model;
    }
    let cl = clan_by_id(Some(pool), id).await;
    send_create_ack(0, cl.as_ref());
}

pub async fn handle_clan_join_request(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(cid32) = r.read_d() else {
        return;
    };
    let t_len = r.read_c().unwrap_or(0);
    let text = r.read_u(usize::from(t_len) * 2).unwrap_or_default();
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let clan_id = cid32 as i32;
    let ack = |e: u32| {
        let mut w = Writer::new(12);
        w.write_h(813).write_d(e);
        if (e as i32) >= 0 {
            w.write_d(clan_id as u32);
        }
        sess.send_packet(&w.into_bytes());
    };
    let (player_id, cur_clan_id, nick, rank) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id, p.nickname.clone(), p.get_rank())
    };
    if cur_clan_id > 0 || nick.is_empty() {
        ack(0x8000_105c);
        return;
    }
    let pool = mgr.db_pool();
    let Some(cl) = clan_by_id(pool, clan_id).await else {
        ack(0x8000_0000);
        return;
    };
    if cl.rank_limit > rank {
        ack(0x8000_107b);
        return;
    }
    let Some(pool) = pool else {
        ack(0x8000_1068);
        return;
    };
    let cnt = query_one_map(
        pool,
        "SELECT COUNT(*) AS n FROM system_clan_invites WHERE clan_id=$1",
        &[&clan_id],
    )
    .await
    .ok()
    .flatten()
    .map_or(0, |m| as_int(m.get("n")));
    if cnt >= 100 {
        ack(0x8000_1057);
        return;
    }
    let Ok(client) = pool.get().await else {
        ack(0x8000_1068);
        return;
    };
    let _ = client
        .execute(
            "DELETE FROM system_clan_invites WHERE player_id=$1",
            &[&player_id],
        )
        .await;
    let today_num = now_num64(&config_now(Some(&mgr.cfg)), "yyyyMMdd");
    if client
        .execute(
            "INSERT INTO system_clan_invites(clan_id, player_id, invite_date, text) VALUES($1, $2, $3, $4)",
            &[&clan_id, &player_id, &today_num, &text],
        )
        .await
        .is_err()
    {
        ack(0x8000_1068);
        return;
    }
    ack(0);
}

pub async fn handle_clan_cancel_request(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let player_id = acc_arc.lock().player_id;
    let Some(pool) = mgr.db_pool() else {
        sess.send_packet(&err_ack(815, 0x8000_0000));
        return;
    };
    let Ok(client) = pool.get().await else {
        sess.send_packet(&err_ack(815, 0x8000_0000));
        return;
    };
    if client
        .execute(
            "DELETE FROM system_clan_invites WHERE player_id=$1",
            &[&player_id],
        )
        .await
        .is_err()
    {
        sess.send_packet(&err_ack(815, 0x8000_0000));
        return;
    }
    sess.send_packet(&err_ack(815, 0));
}

pub async fn handle_clan_secession(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (player_id, clan_id, nick) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id, p.nickname.clone())
    };
    if clan_id <= 0 {
        sess.send_packet(&err_ack(829, 0x8000_105b));
        return;
    }
    let pool = mgr.db_pool();
    let Some(cl) = clan_by_id(pool, clan_id).await else {
        sess.send_packet(&err_ack(829, 0x8000_105e));
        return;
    };
    if cl.owner_id == player_id {
        sess.send_packet(&err_ack(829, 0x8000_105e));
        return;
    }
    let Some(pool) = pool else {
        sess.send_packet(&err_ack(829, 0x8000_106b));
        return;
    };
    if !update_db(
        pool,
        "accounts",
        "player_id",
        SqlParam::I64(player_id),
        &["clan_id", "clan_access"],
        &[SqlParam::I32(0), SqlParam::I32(0)],
    )
    .await
    {
        sess.send_packet(&err_ack(829, 0x8000_106b));
        return;
    }
    let _ = update_db(
        pool,
        "player_stat_clans",
        "owner_id",
        SqlParam::I64(player_id),
        &["clan_matches", "clan_match_wins"],
        &[SqlParam::I32(0), SqlParam::I32(0)],
    )
    .await;

    let mut w_leave = Writer::new(12);
    w_leave.write_h(849).write_i64(player_id);
    let leave_pkt = w_leave.into_bytes();
    for m_arc in mgr.clan_online_members(clan_id) {
        let m_pid = m_arc.lock().player_id;
        if m_pid != player_id {
            mgr.send_account_id(m_pid, &leave_pkt);
        }
    }
    if let Some(owner_arc) = clan_account_lookup(mgr, cl.owner_id).await {
        let owner_pid = owner_arc.lock().player_id;
        if clan_message_count(Some(pool), owner_pid).await < 100 {
            send_clan_note(
                mgr,
                &owner_arc,
                &cl,
                player_id,
                CLAN_NOTE_SECESSION,
                NOTE_TYPE_CLAN,
                &nick,
            )
            .await;
        }
    }
    {
        let mut p = acc_arc.lock();
        p.clan_id = 0;
        p.clan_access = 0;
        p.clan = ClanModel::default();
    }
    release_clan_match_player(mgr, &acc_arc);
    sess.send_packet(&err_ack(829, 0));
}

pub async fn handle_clan_chat(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(t_val) = r.read_h() else {
        return;
    };
    let n_len = r.read_h().unwrap_or(0);
    let text = r.read_u(usize::from(n_len) * 2).unwrap_or_default();
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let now_utc = now.with_timezone(&Utc);
    let (clan_id, nick, gm, nick_color) = {
        let p = acc_arc.lock();
        if t_val != 5 || text.is_empty() || text.chars().count() > 60 || p.clan_id <= 0 {
            return;
        }
        if p.duration_since("chatting", now_utc) < 1.0 {
            return;
        }
        (
            p.clan_id,
            p.nickname.clone(),
            p.use_chat_gm(p.hide_gm_color),
            p.nick_color,
        )
    };
    let st = ban_state(mgr, &acc_arc).await;
    if st == "ban" {
        sess.send_packet(&announce_ack("Your account is banned."));
        return;
    } else if st == "mute" {
        sess.send_packet(&announce_ack("You are muted and cannot use clan chat."));
        return;
    }
    let pkt = clan_chat_ack(&nick, gm, nick_color, &text);
    mgr.send_to_clan(clan_id, &pkt);
    acc_arc.lock().touch("chatting", now_utc);
}

async fn release_clan_members(mgr: &GameManager, clan_id: i32) {
    let Some(pool) = mgr.db_pool() else {
        return;
    };
    if let Ok(client) = pool.get().await {
        let _ = client
            .execute(
                "DELETE FROM system_clan_invites WHERE clan_id=$1",
                &[&clan_id],
            )
            .await;
    }
    let rows = query_maps(
        pool,
        "SELECT player_id FROM accounts WHERE clan_id=$1",
        &[&clan_id],
    )
    .await
    .unwrap_or_default();
    if rows.is_empty() {
        return;
    }
    if let Ok(client) = pool.get().await {
        let _ = client
            .execute(
                "UPDATE accounts SET clan_id=0, clan_access=0 WHERE clan_id=$1",
                &[&clan_id],
            )
            .await;
    }
    let mut w = Writer::new(4);
    w.write_h(832);
    let deport_ack = w.into_bytes();
    for r in rows {
        let pid = as_int64(r.get("player_id"));
        let _ = update_db(
            pool,
            "player_stat_clans",
            "owner_id",
            SqlParam::I64(pid),
            &["clan_matches", "clan_match_wins"],
            &[SqlParam::I32(0), SqlParam::I32(0)],
        )
        .await;
        if let Some(a_arc) = mgr.get_account(pid) {
            if !a_arc.lock().is_bot_sim {
                release_clan_match_player(mgr, &a_arc);
                {
                    let mut a = a_arc.lock();
                    a.clan_id = 0;
                    a.clan_access = 0;
                    a.clan = ClanModel::default();
                }
                if mgr.is_real_online(pid) {
                    mgr.send_account_id(pid, &deport_ack);
                }
            }
        }
    }
}

pub async fn handle_close_clan(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (player_id, clan_id) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id)
    };
    let pool = mgr.db_pool();
    let cl_opt = clan_by_id(pool, clan_id).await;
    let mut err_code = 0x8000_106au32;
    if let (Some(cl), Some(pool)) = (cl_opt, pool) {
        if cl.owner_id == player_id {
            if let Ok(client) = pool.get().await {
                if client
                    .execute("DELETE FROM system_clan WHERE id=$1", &[&cl.id])
                    .await
                    .is_ok()
                {
                    let ok1 = update_db(
                        pool,
                        "accounts",
                        "player_id",
                        SqlParam::I64(player_id),
                        &["clan_id", "clan_access"],
                        &[SqlParam::I32(0), SqlParam::I32(0)],
                    )
                    .await;
                    let ok2 = update_db(
                        pool,
                        "player_stat_clans",
                        "owner_id",
                        SqlParam::I64(player_id),
                        &["clan_matches", "clan_match_wins"],
                        &[SqlParam::I32(0), SqlParam::I32(0)],
                    )
                    .await;
                    if ok1 && ok2 {
                        {
                            let mut p = acc_arc.lock();
                            p.clan_id = 0;
                            p.clan_access = 0;
                            p.clan = ClanModel::default();
                        }
                        release_clan_match_player(mgr, &acc_arc);
                        release_clan_members(mgr, cl.id).await;
                        err_code = 0;
                    }
                }
            }
        }
    }
    sess.send_packet(&err_ack(809, err_code));
}

pub async fn handle_check_join_authority(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(id) = r.read_d() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let rank = acc_arc.lock().get_rank();
    let Some(cl) = clan_by_id(mgr.db_pool(), id as i32).await else {
        sess.send_packet(&err_ack(811, 0x8000_0000));
        return;
    };
    if cl.rank_limit > rank {
        sess.send_packet(&err_ack(811, 0x8000_107b));
        return;
    }
    sess.send_packet(&err_ack(811, 0));
}

pub async fn handle_create_clan_condition(mgr: &GameManager, sess: &Arc<GameSession>) {
    let mut w = Writer::new(8);
    w.write_h(917)
        .write_c(mgr.cfg.min_create_rank as u8)
        .write_d(mgr.cfg.min_create_gold as u32);
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_request_context(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let clan_id = acc_arc.lock().clan_id;
    let Some(pool) = mgr.db_pool() else {
        sess.send_packet(&err_ack(817, 0xffff_ffff));
        return;
    };
    if clan_id <= 0 {
        sess.send_packet(&err_ack(817, 0xffff_ffff));
        return;
    }
    let n = query_one_map(
        pool,
        "SELECT COUNT(*) AS n FROM system_clan_invites WHERE clan_id=$1",
        &[&clan_id],
    )
    .await
    .ok()
    .flatten()
    .map_or(0, |m| as_int(m.get("n")));
    let pages = (n + 12) / 13;
    let now = config_now(Some(&mgr.cfg));
    let mut w = Writer::new(16);
    w.write_h(817)
        .write_d(0)
        .write_c(n as u8)
        .write_c(13)
        .write_c(pages as u8)
        .write_d(now_num64(&now, "MMddHHmmss") as u32);
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_request_list(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let page = usize::from(r.read_c().unwrap_or(0));
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let clan_id = acc_arc.lock().clan_id;
    let Some(pool) = mgr.db_pool() else {
        sess.send_packet(&err_ack(819, 0xffff_ffff));
        return;
    };
    if clan_id == 0 {
        sess.send_packet(&err_ack(819, 0xffff_ffff));
        return;
    }
    let list = query_maps(
        pool,
        "SELECT * FROM system_clan_invites WHERE clan_id=$1",
        &[&clan_id],
    )
    .await
    .unwrap_or_default();

    let mut body = Writer::new(2048);
    let stride = if page != 0 { 14 } else { 13 };
    let mut n = 0usize;
    let start = page * stride;
    for inv in list.iter().skip(start) {
        let pid = as_int64(inv.get("player_id"));
        let date = as_u32(inv.get("invite_date"));
        body.write_i64(pid);
        if let Some(a_arc) = clan_account_lookup(mgr, pid).await {
            let a = a_arc.lock();
            let _ = cs_write_u(&mut body, &a.nickname, 66);
            body.write_c(a.get_rank() as u8)
                .write_c(a.nick_color as u8)
                .write_d(date);
            let b = &a.statistic.basic;
            body.write_d(b.get("killsCount").copied().unwrap_or(0) as u32)
                .write_d(b.get("deathsCount").copied().unwrap_or(0) as u32)
                .write_d(b.get("matches").copied().unwrap_or(0) as u32)
                .write_d(b.get("matchWins").copied().unwrap_or(0) as u32)
                .write_d(b.get("matchLoses").copied().unwrap_or(0) as u32);
            write_u16z(&mut body, &as_str(inv.get("text")));
        }
        body.write_d(date);
        n += 1;
        if n == 13 {
            break;
        }
    }
    let body_bytes = body.into_bytes();
    let mut w = Writer::new(2100);
    w.write_h(819)
        .write_d(0)
        .write_c(page as u8)
        .write_c(n as u8)
        .write_b(&body_bytes);
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_request_info(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(pid) = r.read_q() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let clan_id = acc_arc.lock().clan_id;
    let Some(pool) = mgr.db_pool() else {
        return;
    };
    let row = query_one_map(
        pool,
        "SELECT text FROM system_clan_invites WHERE clan_id=$1 AND player_id=$2",
        &[&clan_id, &pid],
    )
    .await
    .ok()
    .flatten();
    let a_opt = clan_account_lookup(mgr, pid).await;
    let (Some(a_arc), Some(row)) = (a_opt, row) else {
        sess.send_packet(&err_ack(821, 0x8000_0000));
        return;
    };
    let pkt = {
        let a = a_arc.lock();
        let mut w = Writer::new(256);
        w.write_h(821).write_d(0).write_i64(a.player_id);
        let _ = cs_write_u(&mut w, &a.nickname, 66);
        w.write_c(a.get_rank() as u8);
        let b = &a.statistic.basic;
        w.write_d(b.get("killsCount").copied().unwrap_or(0) as u32)
            .write_d(b.get("deathsCount").copied().unwrap_or(0) as u32)
            .write_d(b.get("matches").copied().unwrap_or(0) as u32)
            .write_d(b.get("matchWins").copied().unwrap_or(0) as u32)
            .write_d(b.get("matchLoses").copied().unwrap_or(0) as u32);
        write_u16z(&mut w, &as_str(row.get("text")));
        w.into_bytes()
    };
    sess.send_packet(&pkt);
}

fn read_clan_id_list(r: &mut Reader<'_>) -> Vec<i64> {
    let Ok(n) = r.read_c() else {
        return Vec::new();
    };
    let mut ids = Vec::with_capacity(usize::from(n));
    for _ in 0..n {
        if r.remaining() < 8 {
            break;
        }
        if let Ok(id) = r.read_q() {
            ids.push(id);
        }
    }
    ids
}

pub async fn handle_accept_request(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let ids = read_clan_id_list(r);
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, self_clan_id, self_clan_access) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id, p.clan_access)
    };
    let pool = mgr.db_pool();
    let cl_opt = clan_by_id(pool, self_clan_id).await;
    let mut res = 0u32;

    if let (Some(cl), Some(pool)) = (cl_opt, pool) {
        if is_clan_staff(self_clan_access, self_id, &cl) {
            let mut count = get_clan_players(pool, cl.id).await;
            if count >= cl.max_players {
                return;
            }
            let today_num = now_num64(&config_now(Some(&mgr.cfg)), "yyyyMMdd");
            for id in ids {
                let Some(a_arc) = clan_account_lookup(mgr, id).await else {
                    continue;
                };
                let inv = query_one_map(
                    pool,
                    "SELECT 1 FROM system_clan_invites WHERE clan_id=$1 AND player_id=$2",
                    &[&cl.id, &id],
                )
                .await
                .ok()
                .flatten();
                let (a_pid, a_clan_id, a_status) = {
                    let a = a_arc.lock();
                    (a.player_id, a.clan_id, a.status.buffer())
                };
                if count >= cl.max_players || a_clan_id != 0 || inv.is_none() {
                    continue;
                }
                let online = mgr.is_real_online(a_pid);
                let mut cw = Writer::new(20);
                cw.write_h(851)
                    .write_i64(a_pid)
                    .write_q(clan_status_u64(a_status, online));
                let change = cw.into_bytes();
                for m_arc in mgr.clan_online_members(cl.id) {
                    let m_pid = m_arc.lock().player_id;
                    mgr.send_account_id(m_pid, &change);
                }
                {
                    let mut a = a_arc.lock();
                    a.clan_id = self_clan_id;
                    a.clan_date = today_num as u32;
                    a.clan_access = 3;
                }
                update_db(
                    pool,
                    "accounts",
                    "player_id",
                    SqlParam::I64(a_pid),
                    &["clan_access", "clan_id", "clan_date"],
                    &[
                        SqlParam::I32(3),
                        SqlParam::I32(self_clan_id),
                        SqlParam::I64(today_num),
                    ],
                )
                .await;
                if let Ok(client) = pool.get().await {
                    let _ = client
                        .execute(
                            "DELETE FROM system_clan_invites WHERE player_id=$1",
                            &[&a_pid],
                        )
                        .await;
                }
                if online {
                    let clan_model = get_clan_db(pool, self_clan_id).await;
                    let a_snap = {
                        let mut a = a_arc.lock();
                        a.clan = clan_model;
                        a.clone()
                    };
                    mgr.send_account_id(
                        a_pid,
                        &clan_member_info_ack_bytes(Some(pool), &a_snap).await,
                    );
                    if let Some(rm) = mgr.room_of(&a_snap) {
                        let mut g = rm.lock();
                        let pkt = slot_one_info_ack(&a_snap, &g);
                        let all = g.get_all_players(-1, -1, &[]);
                        g.send_about_slot(a_snap.slot_id, &pkt, &all);
                    }
                    let owner_snap = match clan_account_lookup(mgr, cl.owner_id).await {
                        Some(o) => Some(o.lock().clone()),
                        None => None,
                    };
                    let accept_pkt =
                        clan_accept_result_ack(mgr, &cl, owner_snap.as_ref(), count + 1).await;
                    mgr.send_account_id(a_pid, &accept_pkt);
                }
                if clan_message_count(Some(pool), a_pid).await < 100 {
                    send_clan_note(
                        mgr,
                        &a_arc,
                        &cl,
                        self_id,
                        CLAN_NOTE_INVITE_ACCEPT,
                        NOTE_TYPE_CLAN,
                        "",
                    )
                    .await;
                }
                res += 1;
                count += 1;
            }
        } else {
            res = 0xffff_ffff;
        }
    } else {
        res = 0xffff_ffff;
    }
    sess.send_packet(&err_ack(823, res));
}

pub async fn handle_denial_request(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let ids = read_clan_id_list(r);
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, self_clan_id, self_clan_access) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id, p.clan_access)
    };
    let pool = mgr.db_pool();
    let cl_opt = clan_by_id(pool, self_clan_id).await;
    let mut n = 0u32;
    if let (Some(cl), Some(pool)) = (cl_opt, pool) {
        if is_clan_staff(self_clan_access, self_id, &cl) {
            if let Ok(client) = pool.get().await {
                for id in ids {
                    if client
                        .execute(
                            "DELETE FROM system_clan_invites WHERE clan_id=$1 AND player_id=$2",
                            &[&cl.id, &id],
                        )
                        .await
                        .is_err()
                    {
                        continue;
                    }
                    if clan_message_count(Some(pool), id).await < 100 {
                        if let Some(a_arc) = clan_account_lookup(mgr, id).await {
                            send_clan_note(
                                mgr,
                                &a_arc,
                                &cl,
                                self_id,
                                CLAN_NOTE_INVITE_DENY,
                                NOTE_TYPE_CLAN,
                                "",
                            )
                            .await;
                        }
                    }
                    n += 1;
                }
            }
        }
    }
    sess.send_packet(&err_ack(826, n));
}

pub async fn handle_deportation(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let ids = read_clan_id_list(r);
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, self_clan_id, self_clan_access) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id, p.clan_access)
    };
    let pool = mgr.db_pool();
    let Some(cl) = clan_by_id(pool, self_clan_id).await else {
        return;
    };
    if !is_clan_staff(self_clan_access, self_id, &cl) {
        return;
    }
    let Some(pool) = pool else {
        return;
    };
    let mut res = 0u32;
    for id in ids {
        let Some(a_arc) = clan_account_lookup(mgr, id).await else {
            res = 0x8000_1059;
            break;
        };
        let (a_pid, a_clan_id, a_access) = {
            let a = a_arc.lock();
            (a.player_id, a.clan_id, a.clan_access)
        };
        if a_clan_id == cl.id
            && a_pid != cl.owner_id
            && a_pid != self_id
            && (self_id == cl.owner_id || a_access > 2)
            && update_db(
                pool,
                "accounts",
                "player_id",
                SqlParam::I64(a_pid),
                &["clan_id", "clan_access"],
                &[SqlParam::I32(0), SqlParam::I32(0)],
            )
            .await
        {
            let _ = update_db(
                pool,
                "player_stat_clans",
                "owner_id",
                SqlParam::I64(a_pid),
                &["clan_matches", "clan_match_wins"],
                &[SqlParam::I32(0), SqlParam::I32(0)],
            )
            .await;
            let mut dw = Writer::new(12);
            dw.write_h(849).write_i64(a_pid);
            let del = dw.into_bytes();
            for m_arc in mgr.clan_online_members(cl.id) {
                let m_pid = m_arc.lock().player_id;
                if m_pid != a_pid {
                    mgr.send_account_id(m_pid, &del);
                }
            }
            release_clan_match_player(mgr, &a_arc);
            {
                let mut a = a_arc.lock();
                a.clan_id = 0;
                a.clan_access = 0;
                a.clan = ClanModel::default();
            }
            if clan_message_count(Some(pool), a_pid).await < 100 {
                send_clan_note(
                    mgr,
                    &a_arc,
                    &cl,
                    self_id,
                    CLAN_NOTE_DEPORTATION,
                    NOTE_TYPE_CLAN,
                    "",
                )
                .await;
            }
            if mgr.is_real_online(a_pid) {
                let mut w832 = Writer::new(4);
                w832.write_h(832);
                mgr.send_account_id(a_pid, &w832.into_bytes());
            }
            res += 1;
            continue;
        }
        res = 0x8000_1059;
        break;
    }
    sess.send_packet(&err_ack(831, res));
}

pub async fn handle_commission_master(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(target) = r.read_q() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, self_clan_id, self_clan_access) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id, p.clan_access)
    };
    if self_clan_access != 1 {
        return;
    }
    let pool = mgr.db_pool();
    let a_opt = clan_account_lookup(mgr, target).await;
    let mut err_code = 0u32;

    if let (Some(a_arc), Some(pool)) = (a_opt, pool) {
        let (a_pid, a_clan_id, a_access) = {
            let a = a_arc.lock();
            (a.player_id, a.clan_id, a.clan_access)
        };
        if a_clan_id == self_clan_id && a_pid != self_id {
            let cl_opt = clan_by_id(Some(pool), self_clan_id).await;
            if let Some(cl) = cl_opt {
                if cl.owner_id == self_id
                    && (a_access == 2 || a_access == 3)
                    && update1(
                        pool,
                        "system_clan",
                        "owner_id",
                        SqlParam::I64(target),
                        "id",
                        SqlParam::I32(cl.id),
                    )
                    .await
                    && update1(
                        pool,
                        "accounts",
                        "clan_access",
                        SqlParam::I32(1),
                        "player_id",
                        SqlParam::I64(target),
                    )
                    .await
                    && update1(
                        pool,
                        "accounts",
                        "clan_access",
                        SqlParam::I32(2),
                        "player_id",
                        SqlParam::I64(self_id),
                    )
                    .await
                {
                    {
                        let mut a = a_arc.lock();
                        a.clan_access = 1;
                        a.clan.owner_id = target;
                    }
                    {
                        let mut p = acc_arc.lock();
                        p.clan_access = 2;
                        p.clan.owner_id = target;
                    }
                    if clan_message_count(Some(pool), a_pid).await < 100 {
                        send_clan_note(
                            mgr,
                            &a_arc,
                            &cl,
                            self_id,
                            CLAN_NOTE_MASTER,
                            NOTE_TYPE_CLAN,
                            "",
                        )
                        .await;
                    }
                    if mgr.is_real_online(a_pid) {
                        let mut w835 = Writer::new(4);
                        w835.write_h(835);
                        mgr.send_account_id(a_pid, &w835.into_bytes());
                    }
                } else {
                    err_code = 0x8000_1000;
                }
            } else {
                err_code = 0x8000_1000;
            }
        } else {
            err_code = 0x8000_0000;
        }
    } else {
        err_code = 0x8000_0000;
    }
    sess.send_packet(&err_ack(834, err_code));
}

pub async fn handle_commission_role(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
    from: i32,
    to: i32,
    op_ack: u16,
    result_op: u16,
    note_id: i32,
    need_owner: bool,
) {
    let ids = read_clan_id_list(r);
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, self_clan_id, self_clan_access) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id, p.clan_access)
    };
    let pool = mgr.db_pool();
    let Some(cl) = clan_by_id(pool, self_clan_id).await else {
        return;
    };
    if need_owner {
        if self_clan_access != 1 && cl.owner_id != self_id {
            return;
        }
    } else if !is_clan_staff(self_clan_access, self_id, &cl) {
        return;
    }
    let Some(pool) = pool else {
        sess.send_packet(&err_ack(op_ack, 0));
        return;
    };

    let mut n = 0u32;
    for id in ids {
        let Some(a_arc) = clan_account_lookup(mgr, id).await else {
            continue;
        };
        let (a_pid, a_clan_id, a_access) = {
            let a = a_arc.lock();
            (a.player_id, a.clan_id, a.clan_access)
        };
        if a_clan_id != cl.id || a_access != from {
            continue;
        }
        if !update1(
            pool,
            "accounts",
            "clan_access",
            SqlParam::I32(to),
            "player_id",
            SqlParam::I64(a_pid),
        )
        .await
        {
            continue;
        }
        a_arc.lock().clan_access = to;
        if clan_message_count(Some(pool), a_pid).await < 100 {
            send_clan_note(mgr, &a_arc, &cl, self_id, note_id, NOTE_TYPE_CLAN, "").await;
        }
        if mgr.is_real_online(a_pid) {
            let mut wr = Writer::new(4);
            wr.write_h(result_op);
            mgr.send_account_id(a_pid, &wr.into_bytes());
        }
        n += 1;
    }
    sess.send_packet(&err_ack(op_ack, n));
}

pub async fn handle_check_mark(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(logo) = r.read_d() else {
        return;
    };
    let acc_opt = sess.account();
    let pool = mgr.db_pool();
    let mut own = 0xffff_ffffu32;
    if let Some(ref acc_arc) = acc_opt {
        let cid = acc_arc.lock().clan_id;
        if let Some(cl) = clan_by_id(pool, cid).await {
            own = cl.logo;
        }
    }
    let exists = if let Some(pool) = pool {
        let logo64 = i64::from(logo);
        query_one_map(
            pool,
            "SELECT COUNT(*) AS n FROM system_clan WHERE logo=$1",
            &[&logo64],
        )
        .await
        .ok()
        .flatten()
        .map_or(false, |m| as_int(m.get("n")) > 0)
    } else {
        false
    };
    let err_code = if acc_opt.is_none() || own == logo || exists {
        0x8000_0000
    } else {
        0
    };
    sess.send_packet(&err_ack(857, err_code));
}

pub async fn handle_replace_clan_text(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
    col: &str,
    ack_op: u16,
    db_err: u32,
) {
    let n_len = r.read_c().unwrap_or(0);
    let text = r.read_u(usize::from(n_len) * 2).unwrap_or_default();
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, self_clan_id, self_clan_access) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id, p.clan_access)
    };
    let pool = mgr.db_pool();
    let cl_opt = clan_by_id(pool, self_clan_id).await;
    let mut err_code = 0u32;
    if let (Some(cl), Some(pool)) = (cl_opt, pool) {
        if is_clan_staff(self_clan_access, self_id, &cl) {
            let cur = if col == "info" { &cl.info } else { &cl.news };
            if cur != &text
                && !update1(
                    pool,
                    "system_clan",
                    col,
                    SqlParam::Str(text),
                    "id",
                    SqlParam::I32(cl.id),
                )
                .await
            {
                err_code = db_err;
            }
        } else {
            err_code = 0x8000_105b;
        }
    } else {
        err_code = 0x8000_105b;
    }
    sess.send_packet(&err_ack(ack_op, err_code));
}

pub async fn handle_replace_management(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let authority = i32::from(r.read_c().unwrap_or(0));
    let rank_limit = i32::from(r.read_c().unwrap_or(0));
    let max_age = i32::from(r.read_c().unwrap_or(0));
    let min_age = i32::from(r.read_c().unwrap_or(0));
    let join_perm = i32::from(r.read_c().unwrap_or(0));
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, self_clan_id) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id)
    };
    let pool = mgr.db_pool();
    let cl_opt = clan_by_id(pool, self_clan_id).await;
    let mut err_code = 0u32;
    if let (Some(cl), Some(pool)) = (cl_opt, pool) {
        if cl.owner_id == self_id {
            if let Ok(client) = pool.get().await {
                let _ = client
                    .execute(
                        "UPDATE system_clan SET authority=$1, rank_limit=$2, min_age_limit=$3, max_age_limit=$4, join_permission=$5 WHERE id=$6",
                        &[&authority, &rank_limit, &min_age, &max_age, &join_perm, &cl.id],
                    )
                    .await;
            }
        } else {
            err_code = 0x8000_0000;
        }
    } else {
        err_code = 0x8000_0000;
    }
    sess.send_packet(&err_ack(869, err_code));
}

pub async fn handle_room_invited(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(sid64) = r.read_q() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, self_nick, server_id, channel_id, rm_opt) = {
        let p = acc_arc.lock();
        (
            p.player_id,
            p.nickname.clone(),
            p.server_id,
            p.channel_id,
            mgr.room_of(&p),
        )
    };
    let Some(rm) = rm_opt else {
        return;
    };
    let (leader_pid, rm_id, pwd) = {
        let mut g = rm.lock();
        let lpid = g.get_leader().map(|l| l.lock().player_id);
        (lpid, g.room_id, g.password.clone())
    };
    if leader_pid != Some(self_id) {
        return;
    }
    let Some(target_arc) = mgr.find_real_by_session_id(sid64 as u32) else {
        return;
    };
    let target_pid = {
        let t = target_arc.lock();
        if t.player_id == self_id
            || t.server_id != server_id
            || t.channel_id != channel_id
            || mgr.room_of(&t).is_some()
        {
            return;
        }
        t.player_id
    };
    let mut w = Writer::new(96);
    w.write_h(3077);
    let _ = cs_write_u(&mut w, &self_nick, 66);
    w.write_d(rm_id as u32)
        .write_i64(self_id)
        .write_s(&pwd, 4);
    mgr.send_account_id(target_pid, &w.into_bytes());
}

pub async fn handle_page_chat(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(t_val) = r.read_h() else {
        return;
    };
    let n_len = r.read_h().unwrap_or(0);
    let text = r.read_u(usize::from(n_len) * 2).unwrap_or_default();
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let now_utc = now.with_timezone(&Utc);
    let (clan_id, nick, gm, nick_color) = {
        let p = acc_arc.lock();
        if t_val != 8 || p.clan_id <= 0 {
            return;
        }
        if p.duration_since("chatting", now_utc) < 1.0 {
            return;
        }
        (
            p.clan_id,
            p.nickname.clone(),
            p.use_chat_gm(p.hide_gm_color),
            p.nick_color,
        )
    };
    let st = ban_state(mgr, &acc_arc).await;
    if st == "ban" {
        sess.send_packet(&announce_ack("Your account is banned."));
        return;
    } else if st == "mute" {
        sess.send_packet(&announce_ack("You are muted and cannot use clan page chat."));
        return;
    }
    let mut w = Writer::new(64 + text.len() * 2);
    w.write_h(887)
        .write_c(0)
        .write_c((nick.chars().count() + 1) as u8);
    write_u16z(&mut w, &nick);
    w.write_c(if gm { 1 } else { 0 })
        .write_c(nick_color as u8)
        .write_c((text.chars().count() + 1) as u8);
    write_u16z(&mut w, &text);
    mgr.send_to_clan(clan_id, &w.into_bytes());
    acc_arc.lock().touch("chatting", now_utc);
}

pub async fn handle_clan_invite(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let now_utc = now.with_timezone(&Utc);
    let (self_id, clan_id, clan_access, find_player) = {
        let p = acc_arc.lock();
        if p.clan_id == 0
            || p.find_player.is_empty()
            || p.duration_since("clanInvite", now_utc) < 1.0
        {
            return;
        }
        (
            p.player_id,
            p.clan_id,
            p.clan_access,
            p.find_player.clone(),
        )
    };

    let pool = mgr.db_pool();
    let target_opt = mgr.find_real_account_by_nick(&find_player).await;
    let cl_opt = clan_by_id(pool, clan_id).await;
    let mut err_code = 0u32;

    match (target_opt, cl_opt) {
        (Some(target_arc), Some(cl)) if is_clan_staff(clan_access, self_id, &cl) => {
            let (t_pid, t_clan_id) = {
                let t = target_arc.lock();
                (t.player_id, t.clan_id)
            };
            if t_clan_id == 0 {
                if clan_message_count(pool, t_pid).await >= 100 {
                    err_code = 0x8000_0000;
                } else {
                    create_note(
                        mgr,
                        &target_arc,
                        NoteEntry {
                            sender_id: self_id,
                            sender_name: cl.name.clone(),
                            msg_type: NOTE_TYPE_CLAN_ASK,
                            text: String::new(),
                            clan_id,
                            clan_note: CLAN_NOTE_INVITE,
                            days: 15,
                            ..Default::default()
                        },
                    )
                    .await;
                }
            } else {
                err_code = 0x8000_0000;
            }
        }
        _ => {
            err_code = 0x8000_0000;
        }
    }

    sess.send_packet(&err_ack(889, err_code));
    acc_arc.lock().touch("clanInvite", now_utc);
}

pub async fn handle_clan_invite_accept(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(cid32) = r.read_d() else {
        return;
    };
    let accept = r.read_c().unwrap_or(0);
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, self_clan_id, nick) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id, p.nickname.clone())
    };
    if nick.is_empty() {
        return;
    }
    let pool = mgr.db_pool();
    let Some(cl) = clan_by_id(pool, cid32 as i32).await else {
        sess.send_packet(&err_ack(891, 0x8000_105b));
        return;
    };
    if self_clan_id > 0 {
        sess.send_packet(&err_ack(891, 0x8000_1058));
        return;
    }
    let Some(pool) = pool else {
        sess.send_packet(&err_ack(1922, 0x8000_0000));
        return;
    };
    let count = get_clan_players(pool, cl.id).await;
    if count >= cl.max_players {
        sess.send_packet(&err_ack(891, 0x8000_1056));
        return;
    }
    if accept != 0 && accept != 1 {
        return;
    }
    let mut err_code = 0u32;
    if let Some(owner_arc) = clan_account_lookup(mgr, cl.owner_id).await {
        if clan_message_count(Some(pool), cl.owner_id).await < 100 {
            let nid = if accept == 1 {
                CLAN_NOTE_JOIN_ACCEPT
            } else {
                CLAN_NOTE_JOIN_DENY
            };
            send_clan_note(mgr, &owner_arc, &cl, self_id, nid, NOTE_TYPE_CLAN, &nick).await;
        }
        if accept == 1 {
            let today_num = now_num64(&config_now(Some(&mgr.cfg)), "yyyyMMdd");
            if update_db(
                pool,
                "accounts",
                "player_id",
                SqlParam::I64(self_id),
                &["clan_id", "clan_access", "clan_date"],
                &[
                    SqlParam::I32(cl.id),
                    SqlParam::I32(3),
                    SqlParam::I64(today_num),
                ],
            )
            .await
            {
                let p_snap_before = acc_arc.lock().clone();
                let ins = clan_member_insert_ack(mgr, &p_snap_before).await;
                for m_arc in mgr.clan_online_members(cl.id) {
                    let m_pid = m_arc.lock().player_id;
                    mgr.send_account_id(m_pid, &ins);
                }
                let clan_model = get_clan_db(pool, cl.id).await;
                let p_snap = {
                    let mut p = acc_arc.lock();
                    p.clan_id = cl.id;
                    p.clan_date = today_num as u32;
                    p.clan_access = 3;
                    p.clan = clan_model;
                    p.clone()
                };
                sess.send_packet(&clan_member_info_ack_bytes(Some(pool), &p_snap).await);
                if let Some(rm) = mgr.room_of(&p_snap) {
                    let mut g = rm.lock();
                    let pkt = slot_one_info_ack(&p_snap, &g);
                    let all = g.get_all_players(-1, -1, &[]);
                    g.send_about_slot(p_snap.slot_id, &pkt, &all);
                }
                let owner_snap = owner_arc.lock().clone();
                sess.send_packet(
                    &clan_accept_result_ack(mgr, &cl, Some(&owner_snap), count + 1).await,
                );
            } else {
                err_code = 0x8000_0000;
            }
        }
    } else {
        err_code = 0x8000_0000;
    }
    sess.send_packet(&err_ack(1922, err_code));
}

pub async fn handle_clan_note(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let target = r.read_c().unwrap_or(0);
    let n_len = r.read_c().unwrap_or(0);
    let text = r.read_u(usize::from(n_len) * 2).unwrap_or_default();
    if text.chars().count() > 120 {
        return;
    }
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, clan_id) = {
        let p = acc_arc.lock();
        (p.player_id, p.clan_id)
    };
    let pool = mgr.db_pool();
    let cl_opt = clan_by_id(pool, clan_id).await;
    let mut n = 0u32;
    if let (Some(cl), Some(pool)) = (cl_opt, pool) {
        if cl.owner_id == self_id {
            let rows = query_maps(
                pool,
                "SELECT player_id, clan_access FROM accounts WHERE clan_id=$1 AND player_id<>$2",
                &[&cl.id, &self_id],
            )
            .await
            .unwrap_or_default();
            for x in rows {
                let acc_level = as_int(x.get("clan_access"));
                let pid = as_int64(x.get("player_id"));
                if (target == 0 || (acc_level == 2 && target == 1) || (acc_level == 3 && target == 2))
                    && clan_message_count(Some(pool), pid).await < 100
                {
                    n += 1;
                    if let Some(a_arc) = clan_account_lookup(mgr, pid).await {
                        send_clan_note(mgr, &a_arc, &cl, self_id, 0, NOTE_TYPE_CLAN, &text).await;
                    }
                }
            }
        }
    }
    sess.send_packet(&err_ack(893, n));
    if n > 0 {
        sess.send_packet(&err_ack(1922, 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pb_config::Config;

    #[tokio::test]
    async fn test_encode_clan_detail_tail_layout_and_length() {
        let hi = [
            ClanHighlight {
                nick: "YouKnowJAVANESE_".to_string(),
                nick_color: 2,
                value: 2_193_092,
            },
            ClanHighlight {
                nick: "PlayerTwo".to_string(),
                nick_color: 5,
                value: 1972,
            },
            ClanHighlight {
                nick: "Winner".to_string(),
                nick_color: 1,
                value: 109,
            },
            ClanHighlight {
                nick: "KDMaster".to_string(),
                nick_color: 3,
                value: 116,
            },
            ClanHighlight {
                nick: "MatchPro".to_string(),
                nick_color: 4,
                value: 234,
            },
        ];

        let tail = encode_clan_detail_tail(1_000_000, 11_680_000, &hi);
        assert_eq!(tail.len(), 148);
        assert_eq!(tail[0], 0x53);
        assert_eq!(u32::from_le_bytes(tail[1..5].try_into().unwrap()), 1_000_000);
        assert_eq!(u32::from_le_bytes(tail[5..9].try_into().unwrap()), 11_680_000);
        let kd_off = 9 + 3 * 27 + 23;
        assert_eq!(
            u32::from_le_bytes(tail[kd_off..kd_off + 4].try_into().unwrap()),
            116
        );

        let mgr = GameManager::new_for_tests(Config::default());
        let pkt = clan_detail_ack(&mgr, 7, None).await;
        assert_eq!(pkt.len(), 1613);
    }
}
