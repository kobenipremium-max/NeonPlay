use crate::chat_guard::clean_chat_text;
use crate::clan_handlers::clan_chat_ack;
use crate::clan_war_handlers::{find_clan_team_by_player, team_chat_ack};
use crate::db_worker::AccountHandle;
use crate::game_server::{GameManager, GameSession};
use crate::gm_commands::try_gm_command;
use crate::player_commands::{send_system_chat, try_player_command, write_u16z};
use crate::reports::is_muted;
use crate::room_model::{
    ChatLine, DEAD_ALIVE, DEAD_DEAD, DEAD_USE_CHAT, SLOT_STATE_LOAD, SLOT_STATE_NORMAL,
    SLOT_STATE_READY,
};
use chrono::{Offset, TimeZone, Utc};
use deadpool_postgres::Pool;
use parking_lot::Mutex;
use pb_auth::meta_packets::questing_info;
use pb_auth::packets::cs_write_u;
use pb_auth::announce_ack;
use pb_proto_pb::packet::{Reader, Writer};
use pb_shared::{
    as_bool, as_int, as_int64, as_str, as_u32, config_now, convert_date, get_account_db,
    now_num64, parse_tz, query_maps, query_one_map, update1, update_player_mission_slot_progress,
    zlib_compress, Account, DataStore, FriendModel, SqlParam, ACCESS_BANNED, MISSION_PROGRESS_SIZE,
    MISSION_SLOTS,
};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use tracing::warn;

pub const FRIEND_STATE_SENT: i32 = 1;
pub const FRIEND_STATE_RECEIVED: i32 = 2;
pub const FRIEND_STATE_OFFLINE: i32 = 3;
pub const FRIEND_STATE_ONLINE: i32 = 4;
pub const FRIEND_STATE_LOBBY: i32 = 5;
pub const FRIEND_STATE_ROOM: i32 = 8;

pub const FRIEND_ERR_SELF: u32 = 0x8000_1037;
pub const FRIEND_ERR_FULL: u32 = 0x8000_1038;
pub const FRIEND_ERR_FAIL: u32 = 0x8000_1039;
pub const FRIEND_ERR_ALREADY: u32 = 0x8000_1041;
pub const FRIEND_ERR_NOT_FOUND: u32 = 0x8000_1042;

static QUEST_PACKED_DATA: LazyLock<Mutex<Option<Vec<u8>>>> = LazyLock::new(|| Mutex::new(None));

#[derive(Debug, Clone, Default)]
pub struct FriendInfoData {
    pub nickname: String,
    pub rank: i32,
    pub nick_color: i32,
    pub online: bool,
    pub status: u32,
    pub clan_logo: u32,
}

#[derive(Debug, Clone, Default)]
pub struct NoteEntry {
    pub object_id: i64,
    pub sender_id: i64,
    pub sender_name: String,
    pub msg_type: i32,
    pub text: String,
    pub clan_id: i32,
    pub clan_note: i32,
    pub days: i32,
    pub state: i32,
}

pub async fn ban_state(mgr: &GameManager, p_arc: &AccountHandle) -> &'static str {
    let p_snap = {
        let p = p_arc.lock();
        if p.access == ACCESS_BANNED {
            return "ban";
        }
        p.clone()
    };
    let player_id = p_snap.player_id;
    let now_ms = Utc::now().timestamp_millis();
    if is_muted(mgr, &p_snap, now_ms).await > 0 {
        return "mute";
    }
    if let Some(pool) = mgr.db_pool() {
        let now_naive = Utc::now().naive_utc();
        if let Ok(Some(row)) = query_one_map(
            pool,
            "SELECT type FROM base_ban_history WHERE (owner_id=$1 OR player_id=$1) AND expire_date > $2 ORDER BY object_id DESC LIMIT 1",
            &[&player_id, &now_naive],
        )
        .await
        {
            if as_str(row.get("type")).eq_ignore_ascii_case("MUTE") {
                return "mute";
            }
            return "ban";
        }
    }
    ""
}

fn slot_valid_message(
    a_state: i32,
    a_spec_gm: bool,
    a_death: i32,
    a_spec: bool,
    b_state: i32,
    b_spec_gm: bool,
    b_death: i32,
    b_spec: bool,
) -> bool {
    let is_wait = |st: i32| st == SLOT_STATE_NORMAL || st == SLOT_STATE_READY;
    if is_wait(a_state) && is_wait(b_state) {
        return true;
    }
    if a_state < SLOT_STATE_LOAD || b_state < SLOT_STATE_LOAD {
        return false;
    }
    if a_spec_gm
        || b_spec_gm
        || (a_death & DEAD_USE_CHAT) != 0
        || ((a_death & DEAD_DEAD) != 0 && (b_death & DEAD_DEAD) != 0)
        || (a_spec && b_spec)
    {
        return true;
    }
    if (a_death & DEAD_ALIVE) == 0 || (b_death & DEAD_ALIVE) == 0 {
        return false;
    }
    !a_spec && !b_spec
}

pub fn lobby_chat_ack(
    session_id: u32,
    nick: &str,
    nick_color: i32,
    gm: bool,
    msg: &str,
) -> Vec<u8> {
    let mut w = Writer::new(64 + msg.len() * 2);
    w.write_h(2571)
        .write_d(session_id)
        .write_c((nick.chars().count() + 1) as u8);
    write_u16z(&mut w, nick);
    w.write_c(nick_color as u8)
        .write_c(u8::from(gm))
        .write_h((msg.chars().count() + 1) as u16);
    write_u16z(&mut w, msg);
    w.into_bytes()
}

pub fn room_chat_ack(typ: i32, slot: i32, gm: bool, msg: &str) -> Vec<u8> {
    let mut w = Writer::new(32 + msg.len() * 2);
    w.write_h(3606)
        .write_h(typ as u16)
        .write_d(slot as u32)
        .write_c(u8::from(gm))
        .write_d((msg.chars().count() + 1) as u32);
    write_u16z(&mut w, msg);
    w.into_bytes()
}

pub async fn handle_chat(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(chat_type_c) = r.read_h() else {
        return;
    };
    let chat_type = i32::from(chat_type_c);
    let Ok(str_len) = r.read_h() else {
        return;
    };
    let raw_text = match r.read_u(usize::from(str_len) * 2) {
        Ok(s) => s,
        Err(_) => {
            let rem = r.remaining();
            r.read_u(rem).unwrap_or_default()
        }
    };
    let mut text = clean_chat_text(&raw_text);
    if text.is_empty() {
        return;
    }
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() {
        return;
    }

    let is_gm = acc_arc.lock().is_gm();
    if text.starts_with(':') && is_gm && try_gm_command(mgr, sess, &text).await {
        return;
    }
    if text.starts_with('/') && try_player_command(mgr, sess, &text, chat_type).await {
        return;
    }

    let now_ms = Utc::now().timestamp_millis();
    let st = ban_state(mgr, &acc_arc).await;
    if st == "ban" {
        sess.send_packet(&announce_ack("Your account is banned."));
        return;
    }
    let rem = {
        let p_snap = acc_arc.lock().clone();
        is_muted(mgr, &p_snap, now_ms).await
    };
    if rem > 0 || st == "mute" {
        if rem > 0 {
            send_system_chat(
                mgr,
                sess,
                &format!("Voce esta silenciado por mais {rem} segundos."),
            )
            .await;
        } else {
            sess.send_packet(&announce_ack("You are muted and cannot chat."));
        }
        return;
    }

    if !is_gm {
        let fr = sess.flood.check(now_ms);
        if !fr.ok {
            if fr.notice {
                send_system_chat(
                    mgr,
                    sess,
                    &format!(
                        "Aguarde {} segundos para enviar novas mensagens.",
                        fr.muted_for
                    ),
                )
                .await;
            }
            return;
        }
        text = mgr.chat_filter.filter_text(&text);
    }

    let (
        pid,
        nick,
        nick_color,
        gm,
        clan_id,
        slot_id,
        session_id,
        server_id,
        channel_id,
        rm_opt,
    ) = {
        let p = acc_arc.lock();
        (
            p.player_id,
            p.nickname.clone(),
            p.nick_color,
            p.use_chat_gm(p.hide_gm_color),
            p.clan_id,
            p.slot_id,
            p.session_id,
            p.server_id,
            p.channel_id,
            mgr.room_of(&p),
        )
    };

    match chat_type {
        7 => {
            if text.chars().count() > 60 {
                return;
            }
            if let Some(mt_arc) = find_clan_team_by_player(mgr, pid) {
                let pkt = team_chat_ack(&nick, &text, 0);
                let members = mt_arc.lock().members();
                for m_arc in members {
                    let m_pid = m_arc.lock().player_id;
                    mgr.send_account_id(m_pid, &pkt);
                }
            }
        }
        5 => {
            if clan_id > 0 {
                mgr.send_to_clan(clan_id, &clan_chat_ack(&nick, gm, nick_color, &text));
            }
        }
        4 => {
            if let Some(rm) = rm_opt {
                let (pkt, targets) = {
                    let mut g = rm.lock();
                    g.chat_ring.push(ChatLine {
                        t: now_ms,
                        slot: slot_id,
                        nick: nick.clone(),
                        msg_type: chat_type,
                        text: text.clone(),
                    });
                    if g.chat_ring.len() > 24 {
                        let drop_n = g.chat_ring.len() - 24;
                        g.chat_ring.drain(0..drop_n);
                    }
                    let pkt = room_chat_ack(chat_type, slot_id, gm, &text);
                    let mut targets = Vec::new();
                    if let Some(me) = g.get_slot(slot_id) {
                        let (me_team, me_state, me_sgm, me_death, me_spec) =
                            (me.team, me.state, me.spec_gm, me.death_state, me.spectator);
                        for s in &g.slots {
                            if s.player_id <= 0 || s.team != me_team {
                                continue;
                            }
                            if slot_valid_message(
                                me_state,
                                me_sgm,
                                me_death,
                                me_spec,
                                s.state,
                                s.spec_gm,
                                s.death_state,
                                s.spectator,
                            ) {
                                if let Some(a) = mgr.get_account(s.player_id) {
                                    targets.push(a);
                                }
                            }
                        }
                    }
                    (pkt, targets)
                };
                for t in targets {
                    let tpid = t.lock().player_id;
                    mgr.send_account_id(tpid, &pkt);
                }
            }
        }
        _ => {
            if let Some(rm) = rm_opt {
                let (pkt, targets) = {
                    let mut g = rm.lock();
                    g.chat_ring.push(ChatLine {
                        t: now_ms,
                        slot: slot_id,
                        nick: nick.clone(),
                        msg_type: chat_type,
                        text: text.clone(),
                    });
                    if g.chat_ring.len() > 24 {
                        let drop_n = g.chat_ring.len() - 24;
                        g.chat_ring.drain(0..drop_n);
                    }
                    let pkt = room_chat_ack(chat_type, slot_id, gm, &text);
                    let mut targets = Vec::new();
                    if let Some(me) = g.get_slot(slot_id) {
                        let (me_state, me_sgm, me_death, me_spec) =
                            (me.state, me.spec_gm, me.death_state, me.spectator);
                        for s in &g.slots {
                            if s.player_id <= 0 {
                                continue;
                            }
                            if slot_valid_message(
                                me_state,
                                me_sgm,
                                me_death,
                                me_spec,
                                s.state,
                                s.spec_gm,
                                s.death_state,
                                s.spectator,
                            ) {
                                if let Some(a) = mgr.get_account(s.player_id) {
                                    targets.push(a);
                                }
                            }
                        }
                    }
                    (pkt, targets)
                };
                for t in targets {
                    let tpid = t.lock().player_id;
                    mgr.send_account_id(tpid, &pkt);
                }
            } else if let Some(ch) = mgr.get_channel(server_id, channel_id) {
                let pkt = lobby_chat_ack(session_id, &nick, nick_color, gm, &text);
                for a_arc in ch.lobby_snapshot() {
                    let apid = a_arc.lock().player_id;
                    mgr.send_account_id(apid, &pkt);
                }
            }
        }
    }
}

pub fn whisper_err_ack(nick: &str, text: &str, err_code: u32) -> Vec<u8> {
    let mut w = Writer::new(96);
    w.write_h(1827)
        .write_d(err_code)
        .write_c((err_code & 0xff) as u8);
    let _ = cs_write_u(&mut w, nick, 66);
    if err_code == 0 {
        w.write_h((text.chars().count() + 1) as u16);
        write_u16z(&mut w, text);
    }
    w.into_bytes()
}

pub async fn handle_whisper(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    op: u16,
    r: &mut Reader<'_>,
) {
    let mut target_id = 0i64;
    if op == 1828 {
        let Ok(id) = r.read_q() else {
            return;
        };
        target_id = id;
    }
    let Ok(nick_raw) = r.read_u(66) else {
        return;
    };
    let target_nick = nick_raw.trim().to_string();
    let Ok(msg_len) = r.read_h() else {
        return;
    };
    let msg_raw = r.read_u(usize::from(msg_len) * 2).unwrap_or_default();
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_nick, is_gm) = {
        let p = acc_arc.lock();
        (p.nickname.clone(), p.is_gm())
    };
    if self_nick.eq_ignore_ascii_case(&target_nick) || msg_raw.chars().count() > 60 {
        return;
    }

    let now_ms = Utc::now().timestamp_millis();
    if !is_gm {
        let fr = sess.flood.check(now_ms);
        if !fr.ok {
            if fr.notice {
                send_system_chat(
                    mgr,
                    sess,
                    &format!(
                        "Aguarde {} segundos para enviar novas mensagens.",
                        fr.muted_for
                    ),
                )
                .await;
            }
            return;
        }
    }
    let b = ban_state(mgr, &acc_arc).await;
    if !b.is_empty() {
        if b == "ban" {
            sess.send_packet(&announce_ack("Your account is banned."));
        } else {
            sess.send_packet(&announce_ack("You are muted and cannot send whispers."));
        }
        return;
    }
    let mut msg = clean_chat_text(&msg_raw);
    if msg.is_empty() {
        return;
    }

    let target_opt = if op == 1828 && target_id > 0 {
        mgr.get_account(target_id)
    } else {
        mgr.find_real_online_by_nick(&target_nick)
    };
    let valid_target = target_opt.as_ref().map_or(false, |t_arc| {
        let t = t_arc.lock();
        !t.is_bot_sim
            && t.is_online
            && (op != 1826 || t.nickname.eq_ignore_ascii_case(&target_nick))
    });
    if !valid_target {
        sess.send_packet(&whisper_err_ack(&target_nick, &msg, 0x8000_0000));
        return;
    }
    if !is_gm {
        msg = mgr.chat_filter.filter_text(&msg);
    }
    if let Some(target_arc) = target_opt {
        send_whisper_packet(mgr, sess, &target_arc, &msg).await;
    }
}

pub async fn send_whisper_packet(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    target_arc: &AccountHandle,
    msg: &str,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_nick, gm) = {
        let p = acc_arc.lock();
        (p.nickname.clone(), p.use_chat_gm(p.hide_gm_color))
    };
    let (target_pid, target_nick) = {
        let t = target_arc.lock();
        (t.player_id, t.nickname.clone())
    };
    let mut w2 = Writer::new(128);
    w2.write_h(1830);
    let _ = cs_write_u(&mut w2, &self_nick, 66);
    w2.write_c(u8::from(gm))
        .write_c(0)
        .write_h((msg.chars().count() + 1) as u16);
    write_u16z(&mut w2, msg);
    w2.write_c(0);
    mgr.send_account_id(target_pid, &w2.into_bytes());

    if let Some(tc) = mgr.get_session(target_pid) {
        tc.set_last_whisper_from(self_nick);
    }
    sess.set_last_whisper_from(target_nick);
}

// ---- Friends ----

async fn load_friend_info_db(
    pool: Option<&Pool>,
    accounts: Option<&HashMap<i64, AccountHandle>>,
    fid: i64,
) -> Option<FriendInfoData> {
    if fid <= 0 {
        return None;
    }
    if let Some(map) = accounts {
        if let Some(a_arc) = map.get(&fid) {
            let a = a_arc.lock();
            if !a.is_bot_sim {
                return Some(FriendInfoData {
                    nickname: a.nickname.clone(),
                    rank: a.get_rank(),
                    nick_color: a.nick_color,
                    online: a.is_online,
                    status: a.status.buffer(),
                    clan_logo: a.clan.logo,
                });
            }
        }
    }
    let pool = pool?;
    let row = query_one_map(
        pool,
        "SELECT a.nickname, a.rank, a.nick_color, a.online, a.status, COALESCE(c.logo, 4294967295) AS logo
         FROM accounts a
         LEFT JOIN system_clan c ON c.id = a.clan_id AND a.clan_id > 0
         WHERE a.player_id = $1",
        &[&fid],
    )
    .await
    .ok()
    .flatten()?;
    Some(FriendInfoData {
        nickname: as_str(row.get("nickname")),
        rank: as_int(row.get("rank")),
        nick_color: as_int(row.get("nick_color")),
        online: as_bool(row.get("online")),
        status: as_u32(row.get("status")),
        clan_logo: as_u32(row.get("logo")),
    })
}

async fn load_friend_info(mgr: &GameManager, fid: i64) -> Option<FriendInfoData> {
    if fid <= 0 {
        return None;
    }
    if let Some(a_arc) = mgr.get_account(fid) {
        let a = a_arc.lock();
        if !a.is_bot_sim {
            return Some(FriendInfoData {
                nickname: a.nickname.clone(),
                rank: a.get_rank(),
                nick_color: a.nick_color,
                online: a.is_online,
                status: a.status.buffer(),
                clan_logo: a.clan.logo,
            });
        }
    }
    load_friend_info_db(mgr.db_pool(), None, fid).await
}

pub fn friend_location_status(info: Option<&FriendInfoData>) -> u32 {
    let Some(info) = info else {
        return (FRIEND_STATE_OFFLINE as u32) << 28;
    };
    if !info.online {
        return (FRIEND_STATE_OFFLINE as u32) << 28;
    }
    let ch = info.status & 0xff;
    let room = (info.status >> 8) & 0xff;
    let srv = (info.status >> 16) & 0xff;
    let mut state = FRIEND_STATE_ONLINE as u32;
    let mut rr = 0u32;
    let mut cc = 0u32;
    let mut ss = 0u32;
    if room != 255 {
        state = FRIEND_STATE_ROOM as u32;
        rr = room;
        cc = ch;
    } else if ch != 255 {
        state = FRIEND_STATE_LOBBY as u32;
        cc = ch;
    }
    if srv != 255 {
        ss = srv;
    }
    ((state & 0xff) << 28) | ((ss & 0xff) << 20) | ((cc & 0xff) << 12) | (rr & 0xfff)
}

pub fn friend_status_word(
    f: &FriendModel,
    info: Option<&FriendInfoData>,
    state_override: i32,
) -> u32 {
    if f.removed {
        return (FRIEND_STATE_OFFLINE as u32) << 28;
    }
    if f.state > 0 {
        return (f.state as u32) << 28;
    }
    if state_override > 0 {
        return (state_override as u32) << 28;
    }
    friend_location_status(info)
}

pub fn encode_friend_info_ack(
    infos: &[(FriendModel, Option<FriendInfoData>)],
    is_auth: bool,
) -> Vec<u8> {
    let mut w = Writer::new(64 + infos.len() * 64);
    w.write_h(1810).write_c(infos.len() as u8);
    for (f, info_opt) in infos {
        let Some(info) = info_opt.as_ref().filter(|i| !i.nickname.is_empty() && f.player_id > 0)
        else {
            w.zeros(31);
            continue;
        };
        w.write_c((info.nickname.chars().count() + 1) as u8);
        write_u16z(&mut w, &info.nickname);
        w.write_i64(f.player_id)
            .write_d(friend_status_word(f, Some(info), 0));
        if is_auth {
            w.write_d(0xffff_ffff);
        } else {
            w.write_d(0);
        }
        w.write_c(info.rank as u8);
        if is_auth {
            w.zeros(8);
            w.write_d(info.clan_logo).write_c(0);
        } else {
            w.zeros(13);
        }
    }
    w.into_bytes()
}

pub async fn build_friend_info_ack(
    mgr: &GameManager,
    list: &[FriendModel],
    is_auth: bool,
) -> Vec<u8> {
    let mut pairs = Vec::with_capacity(list.len());
    for f in list {
        let info = load_friend_info(mgr, f.player_id).await;
        pairs.push((f.clone(), info));
    }
    encode_friend_info_ack(&pairs, is_auth)
}

pub fn encode_friend_change_ack(
    cs: u8,
    idx: u8,
    f: Option<&FriendModel>,
    info: Option<&FriendInfoData>,
    state_override: i32,
    is_auth: bool,
) -> Vec<u8> {
    let mut w = Writer::new(96);
    w.write_h(1815).write_c(cs).write_c(idx);
    if (cs == 1 || cs == 4) && f.is_some() {
        if let (Some(f), Some(info)) = (f, info) {
            if !info.nickname.is_empty() {
                w.write_c((info.nickname.chars().count() + 1) as u8);
                write_u16z(&mut w, &info.nickname);
                w.write_i64(f.player_id)
                    .write_d(friend_status_word(f, Some(info), state_override));
                if is_auth {
                    w.write_d(0xffff_ffff);
                } else {
                    w.write_d(0);
                }
                w.write_c(info.rank as u8).zeros(6);
                return w.into_bytes();
            }
        }
    }
    w.zeros(24);
    w.into_bytes()
}

pub async fn build_friend_change_ack(
    mgr: &GameManager,
    cs: i32,
    idx: i32,
    f: Option<&FriendModel>,
    state_override: i32,
    is_auth: bool,
) -> Vec<u8> {
    let info = match f {
        Some(fr) if cs == 1 || cs == 4 => load_friend_info(mgr, fr.player_id).await,
        _ => None,
    };
    encode_friend_change_ack(cs as u8, idx as u8, f, info.as_ref(), state_override, is_auth)
}

async fn friends_of_player(mgr: &GameManager, pid: i64) -> Vec<FriendModel> {
    if let Some(a_arc) = mgr.get_account(pid) {
        let a = a_arc.lock();
        if !a.is_bot_sim {
            return a.friends.clone();
        }
    }
    let Some(pool) = mgr.db_pool() else {
        return Vec::new();
    };
    let Ok(rows) = query_maps(
        pool,
        "SELECT object_id, id, state, removed FROM player_friends WHERE owner_id = $1 ORDER BY id",
        &[&pid],
    )
    .await
    else {
        return Vec::new();
    };
    rows.iter()
        .map(|x| FriendModel {
            player_id: as_int64(x.get("id")),
            object_id: as_int64(x.get("object_id")),
            state: as_int(x.get("state")),
            removed: as_bool(x.get("removed")),
        })
        .collect()
}

pub fn friend_index(list: &[FriendModel], fid: i64) -> Option<usize> {
    list.iter().position(|f| f.player_id == fid)
}

pub async fn sync_player_to_friends(mgr: &GameManager, p: &Account) {
    if p.is_bot_sim {
        return;
    }
    for f in &p.friends {
        if f.state != 0 || f.removed {
            continue;
        }
        if mgr.get_session(f.player_id).is_some() {
            if let Some(fc_arc) = mgr.get_account(f.player_id) {
                let entry_opt = {
                    let fc = fc_arc.lock();
                    friend_index(&fc.friends, p.player_id)
                        .map(|idx| (idx, fc.friends[idx].clone()))
                };
                if let Some((idx, entry)) = entry_opt {
                    let pkt = build_friend_change_ack(mgr, 4, idx as i32, Some(&entry), 0, false).await;
                    mgr.send_account_id(f.player_id, &pkt);
                }
            }
        }
    }
}

async fn add_friend_row(
    mgr: &GameManager,
    owner_id: i64,
    friend_id: i64,
    state: i32,
) -> i32 {
    let list = friends_of_player(mgr, owner_id).await;
    for (i, f) in list.iter().enumerate() {
        if f.player_id == friend_id {
            if f.removed {
                if let Some(pool) = mgr.db_pool() {
                    let Ok(client) = pool.get().await else {
                        return -1;
                    };
                    if client
                        .execute(
                            "UPDATE player_friends SET removed = false WHERE owner_id = $1 AND id = $2",
                            &[&owner_id, &friend_id],
                        )
                        .await
                        .is_err()
                    {
                        return -1;
                    }
                }
                if let Some(a_arc) = mgr.get_account(owner_id) {
                    let mut a = a_arc.lock();
                    if let Some(entry) = a.friends.get_mut(i) {
                        entry.removed = false;
                    }
                }
            }
            return 1;
        }
    }

    let mut obj_id = 0i64;
    if let Some(pool) = mgr.db_pool() {
        let Ok(client) = pool.get().await else {
            return -1;
        };
        let Ok(row) = client
            .query_one(
                "INSERT INTO player_friends (id, owner_id, state) VALUES ($1, $2, $3) RETURNING object_id",
                &[&friend_id, &owner_id, &state],
            )
            .await
        else {
            return -1;
        };
        obj_id = row.get(0);
    }
    if let Some(a_arc) = mgr.get_account(owner_id) {
        a_arc.lock().friends.push(FriendModel {
            player_id: friend_id,
            object_id: obj_id,
            state,
            removed: false,
        });
    }
    0
}

pub async fn handle_friend_invite(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    op: u16,
    r: &mut Reader<'_>,
) {
    let Ok(nick_raw) = r.read_u(66) else {
        return;
    };
    let nick = nick_raw.trim().to_string();
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let ack_op = if op == 1818 { 1819 } else { 1812 };
    let send_err = |code: u32| {
        let mut w = Writer::new(8);
        w.write_h(ack_op).write_d(code);
        sess.send_packet(&w.into_bytes());
    };
    let now = config_now(Some(&mgr.cfg));
    let now_utc = now.with_timezone(&Utc);
    let (self_id, self_nick, friends_len, self_friends_snap) = {
        let p = acc_arc.lock();
        if nick.is_empty()
            || nick.eq_ignore_ascii_case(&p.nickname)
            || (op == 1811 && p.duration_since("friendInvite", now_utc) < 1.0)
        {
            send_err(FRIEND_ERR_SELF);
            return;
        }
        (p.player_id, p.nickname.clone(), p.friends.len(), p.friends.clone())
    };
    let _ = self_nick;
    if friends_len >= 50 {
        send_err(FRIEND_ERR_FULL);
        return;
    }

    let Some(target_arc) = mgr.find_real_account_by_nick(&nick).await else {
        send_err(FRIEND_ERR_NOT_FOUND);
        return;
    };
    let target_id = target_arc.lock().player_id;
    if target_id <= 0 || target_id == self_id || target_arc.lock().is_bot_sim {
        send_err(FRIEND_ERR_NOT_FOUND);
        return;
    }
    if friend_index(&self_friends_snap, target_id).is_some() {
        send_err(FRIEND_ERR_ALREADY);
        return;
    }
    if friends_of_player(mgr, target_id).await.len() >= 50 {
        send_err(FRIEND_ERR_FULL);
        return;
    }

    let num = add_friend_row(mgr, target_id, self_id, FRIEND_STATE_RECEIVED).await;
    let my_state = if num == 1 { 0 } else { FRIEND_STATE_SENT };
    let rr = add_friend_row(mgr, self_id, target_id, my_state).await;
    if rr == -1 || num == -1 {
        send_err(FRIEND_ERR_FAIL);
        return;
    }

    let tl = friends_of_player(mgr, target_id).await;
    if let Some(ti) = friend_index(&tl, self_id) {
        if mgr.get_account(target_id).is_some() {
            let cs = if num != 0 { 4 } else { 1 };
            let pkt = build_friend_change_ack(mgr, cs, ti as i32, Some(&tl[ti]), 0, false).await;
            mgr.send_account_id(target_id, &pkt);
        }
    }
    let my_friends_after = acc_arc.lock().friends.clone();
    if let Some(mi) = friend_index(&my_friends_after, target_id) {
        let pkt =
            build_friend_change_ack(mgr, 1, mi as i32, Some(&my_friends_after[mi]), 0, false).await;
        sess.send_packet(&pkt);
    }
    if op == 1811 {
        acc_arc.lock().touch("friendInvite", now_utc);
    }
}

pub async fn handle_friend_list(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    send_friend_list(mgr, sess, &acc_arc).await;
}

pub async fn send_friend_list(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    acc_arc: &AccountHandle,
) {
    let friends = acc_arc.lock().friends.clone();
    let pkt = build_friend_info_ack(mgr, &friends, false).await;
    sess.send_packet(&pkt);
}

pub async fn handle_friend_accept(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(idx) = r.read_c() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let idx_u = usize::from(idx);
    let (self_id, f_opt) = {
        let mut p = acc_arc.lock();
        if idx_u >= p.friends.len() || p.friends[idx_u].state != FRIEND_STATE_RECEIVED {
            (p.player_id, None)
        } else {
            p.friends[idx_u].state = 0;
            (p.player_id, Some(p.friends[idx_u].clone()))
        }
    };
    let Some(f) = f_opt else {
        let mut w = Writer::new(10);
        w.write_h(1817).write_d(0x8000_0000);
        sess.send_packet(&w.into_bytes());
        return;
    };

    if let Some(pool) = mgr.db_pool() {
        if let Ok(client) = pool.get().await {
            let _ = client
                .execute(
                    "UPDATE player_friends SET state = 0 WHERE owner_id = $1 AND id = $2",
                    &[&self_id, &f.player_id],
                )
                .await;
            let _ = client
                .execute(
                    "UPDATE player_friends SET state = 0 WHERE owner_id = $1 AND id = $2",
                    &[&f.player_id, &self_id],
                )
                .await;
        }
    }

    sess.send_packet(&build_friend_change_ack(mgr, 2, i32::from(idx), None, 0, false).await);
    sess.send_packet(&build_friend_change_ack(mgr, 4, i32::from(idx), Some(&f), 0, false).await);

    if mgr.get_session(f.player_id).is_some() {
        if let Some(fc_arc) = mgr.get_account(f.player_id) {
            let update_entry = {
                let mut fc = fc_arc.lock();
                if let Some(i2) = friend_index(&fc.friends, self_id) {
                    fc.friends[i2].state = 0;
                    Some((i2, fc.friends[i2].clone()))
                } else {
                    None
                }
            };
            if let Some((i2, entry)) = update_entry {
                let pkt = build_friend_change_ack(mgr, 4, i2 as i32, Some(&entry), 0, false).await;
                mgr.send_account_id(f.player_id, &pkt);
            }
        }
    }
}

pub async fn handle_friend_remove(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(idx) = r.read_c() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let now_utc = now.with_timezone(&Utc);
    let idx_u = usize::from(idx);

    let (self_id, f_opt) = {
        let mut p = acc_arc.lock();
        if p.duration_since("friendDelete", now_utc) < 1.0 {
            return;
        }
        if idx_u >= p.friends.len() {
            (p.player_id, None)
        } else {
            let f = p.friends.remove(idx_u);
            (p.player_id, Some(f))
        }
    };
    let Some(f) = f_opt else {
        let mut w = Writer::new(10);
        w.write_h(1821).write_d(0x8000_0000);
        sess.send_packet(&w.into_bytes());
        return;
    };

    if let Some(pool) = mgr.db_pool() {
        if let Ok(client) = pool.get().await {
            let _ = client
                .execute(
                    "DELETE FROM player_friends WHERE owner_id = $1 AND id = $2",
                    &[&self_id, &f.player_id],
                )
                .await;
            let _ = client
                .execute(
                    "UPDATE player_friends SET removed = true WHERE owner_id = $1 AND id = $2",
                    &[&f.player_id, &self_id],
                )
                .await;
        }
    }

    if mgr.get_session(f.player_id).is_some() {
        if let Some(fc_arc) = mgr.get_account(f.player_id) {
            let update_entry = {
                let mut fc = fc_arc.lock();
                if let Some(i2) = friend_index(&fc.friends, self_id) {
                    fc.friends[i2].removed = true;
                    Some((i2, fc.friends[i2].clone()))
                } else {
                    None
                }
            };
            if let Some((i2, entry)) = update_entry {
                let pkt = build_friend_change_ack(mgr, 4, i2 as i32, Some(&entry), 0, false).await;
                mgr.send_account_id(f.player_id, &pkt);
            }
        }
    }

    sess.send_packet(&build_friend_change_ack(mgr, 3, i32::from(idx), None, 0, false).await);
    let mut w1821 = Writer::new(10);
    w1821.write_h(1821).write_d(0);
    sess.send_packet(&w1821.into_bytes());
    send_friend_list(mgr, sess, &acc_arc).await;
    acc_arc.lock().touch("friendDelete", now_utc);
}

// ---- Notes (1921/1930, 1926 -> 1927, 1928 -> 1929, push 1931, Auth list 1925) ----

fn write_note_body(w: &mut Writer, n: &NoteEntry) {
    let ask = n.msg_type == 5;
    let clan = n.msg_type == 4;
    let s_len = n.sender_name.chars().count();
    let t_len = n.text.chars().count();
    w.write_c((s_len + 1) as u8);
    if n.msg_type == 7 || ask || (clan && n.clan_note != 0) {
        w.write_c(0);
    } else {
        w.write_c((t_len + 1) as u8);
    }
    write_u16z(w, &n.sender_name);
    if !clan && !ask {
        write_u16z(w, &n.text);
    } else if (4..=6).contains(&n.clan_note) {
        w.write_h((t_len + 1) as u16)
            .write_h(n.clan_note as u16);
        for unit in n.text.encode_utf16() {
            w.write_h(unit);
        }
        w.write_c(0);
    } else if n.clan_note == 0 {
        write_u16z(w, &n.text);
    } else {
        w.write_h(3).write_d(n.clan_note as u32).write_h(0);
    }
}

pub fn note_receive_ack(n: &NoteEntry) -> Vec<u8> {
    let mut typ = n.msg_type;
    if typ == 5 {
        typ = 6;
    }
    let state = if n.state == 0 { 1 } else { n.state };
    let days = if n.days <= 0 { 1 } else { n.days };
    let mut w = Writer::new(128 + n.text.len() * 2);
    w.write_h(1931)
        .write_d(n.object_id as u32)
        .write_i64(n.sender_id)
        .write_c(typ as u8)
        .write_c(state as u8)
        .write_c(days as u8)
        .write_d(n.clan_id as u32);
    write_note_body(&mut w, n);
    w.into_bytes()
}

pub async fn create_note(mgr: &GameManager, owner_arc: &AccountHandle, mut n: NoteEntry) -> bool {
    let (owner_pid, is_bot) = {
        let o = owner_arc.lock();
        (o.player_id, o.is_bot_sim)
    };
    if is_bot {
        return false;
    }
    let days = if n.days <= 0 { 15 } else { n.days };
    let now = config_now(Some(&mgr.cfg));
    let exp = now_num64(&(now + chrono::Duration::days(i64::from(days))), "yyMMddHHmm");

    if let Some(pool) = mgr.db_pool() {
        let Ok(client) = pool.get().await else {
            return false;
        };
        let msg_type64 = i64::from(n.msg_type);
        let row = match client
            .query_one(
                "INSERT INTO player_messages(owner_id, sender_id, sender_name, clan_id, clan_note, text, type, state, expire_date)
                 VALUES($1, $2, $3, $4, $5, $6, $7, 1, $8) RETURNING object_id",
                &[
                    &owner_pid,
                    &n.sender_id,
                    &n.sender_name,
                    &n.clan_id,
                    &n.clan_note,
                    &n.text,
                    &msg_type64,
                    &exp,
                ],
            )
            .await
        {
            Ok(r) => r,
            Err(e) => {
                warn!("[social] create_note failed: {e}");
                return false;
            }
        };
        n.object_id = row.get(0);
    }
    n.state = 1;
    n.days = days;
    mgr.send_account_id(owner_pid, &note_receive_ack(&n));
    true
}

pub fn note_days_left<Z: chrono::TimeZone>(exp: i64, now: &chrono::DateTime<Z>) -> i32 {
    let off_secs = now.offset().fix().local_minus_utc();
    let tz = parse_tz(crate::progress::tz_name_for_offset(off_secs));
    let tz_now = tz.from_utc_datetime(&now.naive_utc());
    let s = format!("{exp:010}");
    let end = convert_date(&s, tz);
    if chrono::Datelike::year(&end) <= 1 {
        return 1;
    }
    let ms = (end - tz_now).num_milliseconds();
    let d = ((ms + 86_399_999) / 86_400_000) as i32;
    d.max(1)
}

pub async fn build_note_list_ack<Z: chrono::TimeZone>(
    pool: Option<&Pool>,
    now: &chrono::DateTime<Z>,
    owner_id: i64,
) -> Option<Vec<u8>> {
    let pool = pool?;
    if owner_id <= 0 {
        return None;
    }
    let now_num = now_num64(now, "yyMMddHHmm");
    if let Ok(client) = pool.get().await {
        let _ = client
            .execute(
                "DELETE FROM player_messages WHERE owner_id=$1 AND expire_date <= $2",
                &[&owner_id, &now_num],
            )
            .await;
    }
    let mut rows = query_maps(
        pool,
        "SELECT * FROM player_messages WHERE owner_id=$1 ORDER BY object_id ASC",
        &[&owner_id],
    )
    .await
    .ok()?;
    if rows.is_empty() {
        return None;
    }
    if rows.len() > 100 {
        rows.truncate(100);
    }
    let notes: Vec<NoteEntry> = rows
        .iter()
        .map(|x| NoteEntry {
            object_id: as_int64(x.get("object_id")),
            sender_id: as_int64(x.get("sender_id")),
            sender_name: as_str(x.get("sender_name")),
            msg_type: as_int(x.get("type")),
            text: as_str(x.get("text")),
            clan_id: as_int(x.get("clan_id")),
            clan_note: as_int(x.get("clan_note")),
            state: as_int(x.get("state")),
            days: note_days_left(as_int64(x.get("expire_date")), now),
        })
        .collect();

    let mut w = Writer::new(256 + notes.len() * 128);
    w.write_h(1925).write_c(0).write_c(notes.len() as u8);
    for n in &notes {
        w.write_d(n.object_id as u32)
            .write_i64(n.sender_id)
            .write_c(n.msg_type as u8)
            .write_c(n.state as u8)
            .write_c(n.days as u8)
            .write_d(n.clan_id as u32);
    }
    for n in &notes {
        write_note_body(&mut w, n);
    }
    Some(w.into_bytes())
}

pub async fn handle_note_read(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(cnt) = r.read_c() else {
        return;
    };
    if cnt > 100 {
        return;
    }
    let mut ids = Vec::with_capacity(usize::from(cnt));
    for _ in 0..cnt {
        if r.remaining() < 4 {
            break;
        }
        if let Ok(id) = r.read_d() {
            if id > 0 {
                ids.push(i64::from(id));
            }
        }
    }
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if ids.is_empty() {
        return;
    }
    let player_id = acc_arc.lock().player_id;
    if let Some(pool) = mgr.db_pool() {
        let now = config_now(Some(&mgr.cfg));
        let exp = now_num64(&(now + chrono::Duration::days(7)), "yyMMddHHmm");
        if let Ok(client) = pool.get().await {
            let _ = client
                .execute(
                    "UPDATE player_messages SET expire_date=$1, state=0 WHERE object_id = ANY($2) AND owner_id=$3",
                    &[&exp, &ids, &player_id],
                )
                .await;
        }
    }
    let mut w = Writer::new(8 + ids.len() * 4);
    w.write_h(1927).write_c(ids.len() as u8);
    for id in ids {
        w.write_d(id as u32);
    }
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_note_send(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    op: u16,
    r: &mut Reader<'_>,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (self_id, self_nick) = {
        let p = acc_arc.lock();
        (p.player_id, p.nickname.clone())
    };
    let pool = mgr.db_pool();
    let text: String;
    let target_arc_opt: Option<AccountHandle>;

    if op == 1921 {
        let Ok(n_len) = r.read_c() else {
            return;
        };
        let Ok(t_len) = r.read_c() else {
            return;
        };
        let nick = r
            .read_u(usize::from(n_len) * 2)
            .unwrap_or_default()
            .trim()
            .to_string();
        text = r.read_u(usize::from(t_len) * 2).unwrap_or_default();
        if nick.is_empty() || nick.eq_ignore_ascii_case(&self_nick) {
            return;
        }
        let b = ban_state(mgr, &acc_arc).await;
        if !b.is_empty() {
            if b == "ban" {
                sess.send_packet(&announce_ack("Your account is banned."));
            } else {
                sess.send_packet(&announce_ack("You are muted and cannot send notes."));
            }
            return;
        }
        if let Some(acc) = mgr.find_real_account_by_nick(&nick).await {
            target_arc_opt = Some(acc);
        } else if let Some(pool) = pool {
            if let Ok(Some(acc)) = get_account_db(
                pool,
                "nickname",
                SqlParam::Str(nick),
                0,
                false,
                Utc::now(),
            )
            .await
            {
                target_arc_opt = Some(Arc::new(Mutex::new(acc)));
            } else {
                target_arc_opt = None;
            }
        } else {
            target_arc_opt = None;
        }
    } else {
        let Ok(pid) = r.read_q() else {
            return;
        };
        if pid == self_id || pid <= 0 {
            return;
        }
        let Ok(t_len) = r.read_c() else {
            return;
        };
        text = r.read_u(usize::from(t_len) * 2).unwrap_or_default();
        if let Some(acc) = mgr.get_account(pid) {
            target_arc_opt = Some(acc);
        } else if let Some(pool) = pool {
            if let Ok(Some(acc)) =
                get_account_db(pool, "player_id", SqlParam::I64(pid), 0, false, Utc::now()).await
            {
                target_arc_opt = Some(Arc::new(Mutex::new(acc)));
            } else {
                target_arc_opt = None;
            }
        } else {
            target_arc_opt = None;
        }
    }

    let mut err_code = 0u32;
    if let Some(ref target_arc) = target_arc_opt {
        let (t_pid, t_bot) = {
            let t = target_arc.lock();
            (t.player_id, t.is_bot_sim)
        };
        if t_bot {
            err_code = 0x8000_107e;
        } else if let Some(pool) = pool {
            let cnt = query_one_map(
                pool,
                "SELECT COUNT(*) AS n FROM player_messages WHERE owner_id=$1",
                &[&t_pid],
            )
            .await
            .ok()
            .flatten()
            .map_or(0, |m| as_int(m.get("n")));
            if cnt >= 100 {
                err_code = 0x8000_107f;
            }
        }
    } else {
        err_code = 0x8000_107e;
    }

    if err_code == 0 {
        if let Some(ref target_arc) = target_arc_opt {
            let ok = create_note(
                mgr,
                target_arc,
                NoteEntry {
                    sender_id: self_id,
                    sender_name: self_nick,
                    msg_type: 0,
                    text,
                    days: 15,
                    ..Default::default()
                },
            )
            .await;
            if !ok {
                err_code = 0x8000_0000;
            }
        }
    }

    let mut w = Writer::new(8);
    w.write_h(1922).write_d(err_code);
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_note_delete(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(cnt) = r.read_c() else {
        return;
    };
    let mut ids = Vec::with_capacity(usize::from(cnt));
    for _ in 0..cnt {
        if r.remaining() < 4 {
            break;
        }
        if let Ok(id) = r.read_d() {
            ids.push(i64::from(id));
        }
    }
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let player_id = acc_arc.lock().player_id;
    let mut err_code = 0u32;
    if ids.is_empty() {
        err_code = 0x8000_0000;
    } else if let Some(pool) = mgr.db_pool() {
        let ok = match pool.get().await {
            Ok(client) => client
                .execute(
                    "DELETE FROM player_messages WHERE object_id = ANY($1) AND owner_id=$2",
                    &[&ids, &player_id],
                )
                .await
                .is_ok(),
            Err(_) => false,
        };
        if !ok {
            err_code = 0x8000_0000;
        }
    }
    let mut w = Writer::new(8 + ids.len() * 4);
    w.write_h(1929)
        .write_d(err_code)
        .write_c(ids.len() as u8);
    for id in ids {
        w.write_d(id as u32);
    }
    sess.send_packet(&w.into_bytes());
}

// ---- Missions 2364 / 2360 / 2366 & Quest.bin 8709 & Gifts 1041/1043 ----

pub fn mission_card_set_price(set_id: i32) -> i32 {
    match set_id {
        1 | 2 | 3 | 13 => 0,
        5 | 6 | 7 | 15 => 5000,
        8 => 5400,
        9 => 5800,
        10 => 8300,
        11 => 11_000,
        12 => 14_000,
        14 => 5500,
        16 => 9500,
        17 => 9000,
        _ => 5000,
    }
}

pub fn mission_card_set_min_rank(set_id: i32) -> i32 {
    match set_id {
        10 => 5,
        11 => 17,
        12 => 31,
        _ => 0,
    }
}

pub async fn mission_buy_on_account(
    pool: Option<&Pool>,
    data_store: Option<&DataStore>,
    p: &mut Account,
    set_id: i32,
) -> Vec<u8> {
    let mut err_code = 0u32;
    let mut bought = 0i32;
    let mut free_slot: Option<usize> = None;
    for i in 0..MISSION_SLOTS {
        let ms = &p.mission.slots[i];
        if ms.is_empty() {
            if free_slot.is_none() {
                free_slot = Some(i);
            }
        } else if ms.card_set_id > 0 && ms.card_set_id != 13 {
            bought += 1;
        }
    }
    let cost = mission_card_set_price(set_id);
    let min_rank = mission_card_set_min_rank(set_id);

    if set_id <= 1 || set_id == 13 || p.get_rank() < min_rank {
        err_code = 0x8000_104c;
    } else if p.mission.owns_card_set(set_id) {
        err_code = 0x8000_104d;
    } else if bought >= 3 || free_slot.is_none() {
        err_code = 0x8000_104e;
    } else if p.gold < cost {
        err_code = 0x8000_104c;
    } else if let Some(pool) = pool {
        if !pb_shared::add_money(pool, p, -cost, 0, 0).await {
            err_code = 0x8000_104c;
        }
    } else {
        p.gold -= cost;
    }

    if err_code == 0 {
        if let Some(slot_i) = free_slot {
            {
                let ms = &mut p.mission.slots[slot_i];
                ms.card_set_id = set_id;
                ms.current_card = 0;
                ms.progress = [0u8; MISSION_PROGRESS_SIZE];
            }
            p.mission.actual_mission = slot_i;
            if let Some(pool) = pool {
                let ms = &p.mission.slots[slot_i];
                update_player_mission_slot_progress(
                    pool,
                    p.player_id,
                    slot_i as i32,
                    &ms.progress,
                    0,
                    ms.card_set_id,
                )
                .await;
                update1(
                    pool,
                    "player_missions",
                    "current_mission",
                    SqlParam::I32(slot_i as i32),
                    "owner_id",
                    SqlParam::I64(p.player_id),
                )
                .await;
            }
        }
    }

    let q_block = questing_info(data_store, &p.mission);
    let mut w = Writer::new(108);
    w.write_h(2365).write_d(err_code);
    if err_code == 0 {
        w.write_d(p.gold as u32)
            .write_c(p.mission.actual_mission as u8)
            .write_b(&q_block)
            .write_d(p.cash as u32);
    }
    w.into_bytes()
}

pub async fn handle_mission_buy(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(card_set_id) = r.read_c() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let pool = mgr.db_pool();
    let mut acc = acc_arc.lock().clone();
    let pkt = mission_buy_on_account(pool, Some(&mgr.data), &mut acc, i32::from(card_set_id)).await;
    {
        let mut p = acc_arc.lock();
        p.gold = acc.gold;
        p.mission = acc.mission;
    }
    sess.send_packet(&pkt);
}

pub async fn mission_select_on_account(
    pool: Option<&Pool>,
    p: &mut Account,
    actual_idx: usize,
    card_idx: i32,
) {
    if actual_idx < MISSION_SLOTS && card_idx < 10 && !p.mission.slots[actual_idx].is_empty() {
        p.mission.actual_mission = actual_idx;
        p.mission.slots[actual_idx].current_card = card_idx;
        if let Some(pool) = pool {
            update1(
                pool,
                "player_missions",
                "current_mission",
                SqlParam::I32(actual_idx as i32),
                "owner_id",
                SqlParam::I64(p.player_id),
            )
            .await;
            let ms = &p.mission.slots[actual_idx];
            update_player_mission_slot_progress(
                pool,
                p.player_id,
                actual_idx as i32,
                &ms.progress,
                ms.current_card,
                ms.card_set_id,
            )
            .await;
        }
    }
}

pub async fn handle_mission_select(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(actual_idx) = r.read_c() else {
        return;
    };
    let Ok(card_idx) = r.read_c() else {
        return;
    };
    if r.remaining() >= 2 {
        let _ = r.read_h();
    }
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let pool = mgr.db_pool();
    let mut acc = acc_arc.lock().clone();
    mission_select_on_account(pool, &mut acc, usize::from(actual_idx), i32::from(card_idx)).await;
    acc_arc.lock().mission = acc.mission;
}

pub async fn mission_delete_on_account(
    pool: Option<&Pool>,
    data_store: Option<&DataStore>,
    p: &mut Account,
    slot_idx: usize,
) -> Vec<u8> {
    let mut err_code = 0u32;
    if slot_idx >= MISSION_SLOTS || p.mission.slots[slot_idx].is_empty() {
        err_code = 0x8000_1050;
    } else {
        p.mission.slots[slot_idx].card_set_id = 0;
        p.mission.slots[slot_idx].current_card = 0;
        p.mission.slots[slot_idx].progress = [0u8; MISSION_PROGRESS_SIZE];
        let next = p.mission.first_owned_slot();
        p.mission.actual_mission = if p.mission.slots.get(next).is_some_and(|s| !s.is_empty()) {
            next
        } else {
            0
        };
        if let Some(pool) = pool {
            let empty_prog = [0u8; MISSION_PROGRESS_SIZE];
            update_player_mission_slot_progress(pool, p.player_id, slot_idx as i32, &empty_prog, 0, 0)
                .await;
            update1(
                pool,
                "player_missions",
                "current_mission",
                SqlParam::I32(p.mission.actual_mission as i32),
                "owner_id",
                SqlParam::I64(p.player_id),
            )
            .await;
        }
    }
    let q_block = questing_info(data_store, &p.mission);
    let mut w = Writer::new(96);
    w.write_h(2367).write_d(err_code);
    if err_code == 0 {
        w.write_b(&q_block);
    }
    w.into_bytes()
}

pub async fn handle_mission_delete(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(slot_idx) = r.read_c() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let pool = mgr.db_pool();
    let mut acc = acc_arc.lock().clone();
    let pkt = mission_delete_on_account(pool, Some(&mgr.data), &mut acc, usize::from(slot_idx)).await;
    acc_arc.lock().mission = acc.mission;
    sess.send_packet(&pkt);
}

pub async fn handle_quest_list(mgr: &GameManager, sess: &Arc<GameSession>) {
    let packed = {
        let mut guard = QUEST_PACKED_DATA.lock();
        if guard.is_none() {
            let mut raw = Vec::new();
            if !mgr.cfg.data_dir.as_os_str().is_empty() {
                let p = mgr.cfg.data_dir.join("Quest.bin");
                if let Ok(b) = std::fs::read(p) {
                    if !b.is_empty() && b.len() % 16_224 == 0 {
                        raw = b;
                    }
                }
            }
            if raw.is_empty() {
                raw = vec![0u8; 16_224];
            }
            *guard = Some(zlib_compress(&raw));
        }
        guard.clone().unwrap_or_default()
    };

    let mut w = Writer::new(packed.len() + 64);
    w.write_h(8710).write_d(packed.len() as u32);
    let mut off = 0usize;
    while off < packed.len() {
        let end = (off + 8875).min(packed.len());
        let ch = &packed[off..end];
        w.write_d(off as u32).write_d(ch.len() as u32).write_b(ch);
        off = end;
    }
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_gift_list(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        let mut w = Writer::new(4);
        w.write_h(1044).write_h(0);
        sess.send_packet(&w.into_bytes());
        return;
    };
    let Some(pool) = mgr.db_pool() else {
        let mut w = Writer::new(4);
        w.write_h(1044).write_h(0);
        sess.send_packet(&w.into_bytes());
        return;
    };
    let player_id = acc_arc.lock().player_id;
    let rows = query_maps(
        pool,
        "SELECT object_id, sender_id, sender_name, text, expire_date FROM player_messages WHERE owner_id=$1 AND type=2 ORDER BY object_id DESC LIMIT 25",
        &[&player_id],
    )
    .await
    .unwrap_or_default();

    if rows.is_empty() {
        let mut w = Writer::new(4);
        w.write_h(1044).write_h(0);
        sess.send_packet(&w.into_bytes());
        return;
    }
    let now = config_now(Some(&mgr.cfg));
    let mut w = Writer::new(64 + rows.len() * 64);
    w.write_h(1044).write_h(rows.len() as u16);
    for r in &rows {
        w.write_d(as_int64(r.get("object_id")) as u32)
            .write_d(as_int64(r.get("sender_id")) as u32)
            .write_c(note_days_left(as_int64(r.get("expire_date")), &now) as u8);
        write_u16z(&mut w, &as_str(r.get("sender_name")));
        write_u16z(&mut w, &as_str(r.get("text")));
    }
    sess.send_packet(&w.into_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use pb_shared::MISSION_SLOTS;

    fn decode_u16(b: &[u8]) -> String {
        let mut u = Vec::with_capacity(b.len() / 2);
        for chunk in b.chunks_exact(2) {
            u.push(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        while u.last() == Some(&0) {
            u.pop();
        }
        String::from_utf16_lossy(&u)
    }

    #[tokio::test]
    async fn test_mission_buy_select_delete() {
        let mut p = Account::new(Utc::now());
        p.player_id = 102;
        p.gold = 20_000;
        p.cash = 5000;

        // 1. 2364: buy card set 5 (price 5000 Gold)
        let pkt = mission_buy_on_account(None, None, &mut p, 5).await;
        assert_eq!(p.gold, 15_000);
        assert_eq!(p.mission.slots[0].card_set_id, 5);
        assert_eq!(u16::from_le_bytes([pkt[0], pkt[1]]), 2365);
        // 2 (op) + 4 (err) + 4 (gold) + 1 (active) + 89 (questing) + 4 (cash) = 104 bytes
        assert_eq!(pkt.len(), 104);
        let mut r = Reader::new(&pkt, 2);
        let err_code = r.read_d().unwrap();
        let gold = r.read_d().unwrap();
        let _ = r.read_c().unwrap();
        r.skip(89).unwrap();
        let cash = r.read_d().unwrap();
        assert_eq!((err_code, gold, cash), (0, 15_000, 5000));

        // 2. 2360: select card 2 -> NO ACK must be sent
        mission_select_on_account(None, &mut p, 0, 2).await;
        assert_eq!(p.mission.slots[0].current_card, 2);

        // 3. 2366: delete slot 0 -> 2367 (2 + 4 + 89 = 95 bytes)
        let pkt = mission_delete_on_account(None, None, &mut p, 0).await;
        assert_eq!(p.mission.slots[0].card_set_id, 0);
        assert_eq!(pkt.len(), 95);
        assert_eq!(u16::from_le_bytes([pkt[0], pkt[1]]), 2367);
        let _ = MISSION_SLOTS;
    }

    struct MemFriends {
        accounts: HashMap<i64, Account>,
        outbox: HashMap<i64, Vec<Vec<u8>>>,
    }

    impl MemFriends {
        fn new() -> Self {
            Self {
                accounts: HashMap::new(),
                outbox: HashMap::new(),
            }
        }

        fn add_player(&mut self, pid: i64, nick: &str, rank: i32, is_bot: bool) {
            let mut a = Account::new(Utc::now() - chrono::Duration::seconds(10));
            a.player_id = pid;
            a.nickname = nick.to_string();
            a.rank = rank;
            a.is_online = true;
            a.is_bot_sim = is_bot;
            a.status.server_id = 1;
            a.status.channel_id = 0;
            a.status.room_id = 255;
            self.accounts.insert(pid, a);
        }

        fn info_of(&self, fid: i64) -> Option<FriendInfoData> {
            let a = self.accounts.get(&fid)?;
            if a.is_bot_sim {
                return None;
            }
            Some(FriendInfoData {
                nickname: a.nickname.clone(),
                rank: a.get_rank(),
                nick_color: a.nick_color,
                online: a.is_online,
                status: a.status.buffer(),
                clan_logo: a.clan.logo,
            })
        }

        fn find_real_by_nick(&self, nick: &str) -> Option<i64> {
            self.accounts
                .values()
                .find(|a| !a.is_bot_sim && a.nickname.eq_ignore_ascii_case(nick))
                .map(|a| a.player_id)
        }

        fn change_pkt(&self, cs: u8, idx: u8, f: Option<&FriendModel>) -> Vec<u8> {
            let info = f.and_then(|fr| if cs == 1 || cs == 4 { self.info_of(fr.player_id) } else { None });
            encode_friend_change_ack(cs, idx, f, info.as_ref(), 0, false)
        }

        fn list_pkt(&self, pid: i64) -> Vec<u8> {
            let list = self.accounts[&pid].friends.clone();
            let pairs: Vec<_> = list.iter().map(|f| (f.clone(), self.info_of(f.player_id))).collect();
            encode_friend_info_ack(&pairs, false)
        }

        fn invite(&mut self, self_id: i64, nick: &str) {
            let target_id_opt = self.find_real_by_nick(nick);
            let mut err_pkt = |code: u32| {
                let mut w = Writer::new(8);
                w.write_h(1812).write_d(code);
                self.outbox.entry(self_id).or_default().push(w.into_bytes());
            };
            let self_nick = self.accounts[&self_id].nickname.clone();
            if nick.is_empty() || nick.eq_ignore_ascii_case(&self_nick) {
                err_pkt(FRIEND_ERR_SELF);
                return;
            }
            if self.accounts[&self_id].friends.len() >= 50 {
                err_pkt(FRIEND_ERR_FULL);
                return;
            }
            let Some(target_id) = target_id_opt else {
                err_pkt(FRIEND_ERR_NOT_FOUND);
                return;
            };
            if friend_index(&self.accounts[&self_id].friends, target_id).is_some() {
                err_pkt(FRIEND_ERR_ALREADY);
                return;
            }
            self.accounts.get_mut(&target_id).unwrap().friends.push(FriendModel {
                player_id: self_id,
                state: FRIEND_STATE_RECEIVED,
                ..Default::default()
            });
            self.accounts.get_mut(&self_id).unwrap().friends.push(FriendModel {
                player_id: target_id,
                state: FRIEND_STATE_SENT,
                ..Default::default()
            });
            let ti = friend_index(&self.accounts[&target_id].friends, self_id).unwrap();
            let tf = self.accounts[&target_id].friends[ti].clone();
            let tpkt = self.change_pkt(1, ti as u8, Some(&tf));
            self.outbox.entry(target_id).or_default().push(tpkt);

            let mi = friend_index(&self.accounts[&self_id].friends, target_id).unwrap();
            let mf = self.accounts[&self_id].friends[mi].clone();
            let mpkt = self.change_pkt(1, mi as u8, Some(&mf));
            self.outbox.entry(self_id).or_default().push(mpkt);
        }

        fn accept(&mut self, self_id: i64, idx: usize) {
            let f = {
                let p = self.accounts.get_mut(&self_id).unwrap();
                p.friends[idx].state = 0;
                p.friends[idx].clone()
            };
            let p2 = self.change_pkt(2, idx as u8, None);
            let p4 = self.change_pkt(4, idx as u8, Some(&f));
            self.outbox.entry(self_id).or_default().extend([p2, p4]);

            let i2 = friend_index(&self.accounts[&f.player_id].friends, self_id).unwrap();
            self.accounts.get_mut(&f.player_id).unwrap().friends[i2].state = 0;
            let f2 = self.accounts[&f.player_id].friends[i2].clone();
            let fpkt = self.change_pkt(4, i2 as u8, Some(&f2));
            self.outbox.entry(f.player_id).or_default().push(fpkt);
        }

        fn remove(&mut self, self_id: i64, idx: usize) {
            let f = self.accounts.get_mut(&self_id).unwrap().friends.remove(idx);
            let i2 = friend_index(&self.accounts[&f.player_id].friends, self_id).unwrap();
            self.accounts.get_mut(&f.player_id).unwrap().friends[i2].removed = true;
            let f2 = self.accounts[&f.player_id].friends[i2].clone();
            let fpkt = self.change_pkt(4, i2 as u8, Some(&f2));
            self.outbox.entry(f.player_id).or_default().push(fpkt);

            let p3 = self.change_pkt(3, idx as u8, None);
            let mut w1821 = Writer::new(10);
            w1821.write_h(1821).write_d(0);
            let p_list = self.list_pkt(self_id);
            self.outbox
                .entry(self_id)
                .or_default()
                .extend([p3, w1821.into_bytes(), p_list]);
        }

        fn drain(&mut self, pid: i64) -> Vec<Vec<u8>> {
            std::mem::take(self.outbox.entry(pid).or_default())
        }
    }

    #[test]
    fn test_friend_invite_accept_remove_wire_flow() {
        let mut env = MemFriends::new();
        env.add_player(101, "AlicePro", 25, false);
        env.add_player(102, "BobPro", 18, false);
        env.add_player(9001, "BotShadow", 30, true);

        // 1. Inviting self returns 1812 with FRIEND_ERR_SELF
        env.invite(101, "AlicePro");
        let frames = env.drain(101);
        assert_eq!(frames.len(), 1);
        assert_eq!(u16::from_le_bytes([frames[0][0], frames[0][1]]), 1812);
        assert_eq!(
            u32::from_le_bytes(frames[0][2..6].try_into().unwrap()),
            FRIEND_ERR_SELF
        );

        // 2. Inviting BotSim or missing nick returns 1812 with FRIEND_ERR_NOT_FOUND
        env.invite(101, "BotShadow");
        let frames = env.drain(101);
        assert_eq!(frames.len(), 1);
        assert_eq!(u16::from_le_bytes([frames[0][0], frames[0][1]]), 1812);
        assert_eq!(
            u32::from_le_bytes(frames[0][2..6].try_into().unwrap()),
            FRIEND_ERR_NOT_FOUND
        );

        // 3. Alice invites Bob (case-insensitive) -> both receive 1815 INSERT with exact client byte layout
        env.invite(101, "bobpro");
        let a_frames = env.drain(101);
        let b_frames = env.drain(102);
        assert_eq!(a_frames.len(), 1);
        assert_eq!(b_frames.len(), 1);
        assert_eq!(u16::from_le_bytes([a_frames[0][0], a_frames[0][1]]), 1815);
        assert_eq!(u16::from_le_bytes([b_frames[0][0], b_frames[0][1]]), 1815);

        let af = &a_frames[0];
        assert_eq!((af[2], af[3]), (1, 0));
        let nlen = usize::from(af[4]);
        assert_eq!(nlen, "BobPro".len() + 1);
        let mut off = 5usize;
        let got_nick = decode_u16(&af[off..off + nlen * 2]);
        off += nlen * 2;
        let got_pid = i64::from_le_bytes(af[off..off + 8].try_into().unwrap());
        off += 8;
        let got_status = u32::from_le_bytes(af[off..off + 4].try_into().unwrap());
        off += 4;
        off += 4; // flag
        let got_rank = af[off];
        off += 1;
        off += 6; // tail
        assert_eq!(got_nick, "BobPro");
        assert_eq!(got_pid, 102);
        assert_eq!(got_rank, 18);
        assert_eq!((got_status >> 28) as i32, FRIEND_STATE_SENT);
        assert_eq!(off, af.len());

        // 4. Duplicate invite returns 1812 with FRIEND_ERR_ALREADY
        env.invite(101, "BobPro");
        let frames = env.drain(101);
        assert_eq!(frames.len(), 1);
        assert_eq!(u16::from_le_bytes([frames[0][0], frames[0][1]]), 1812);
        assert_eq!(
            u32::from_le_bytes(frames[0][2..6].try_into().unwrap()),
            FRIEND_ERR_ALREADY
        );

        // 5. Bob accepts Alice (1816 idx=0) -> Bob gets 1815 cs=2 (len 28) + cs=4, Alice gets 1815 cs=4
        env.accept(102, 0);
        let b_frames = env.drain(102);
        let a_frames = env.drain(101);
        assert_eq!(b_frames.len(), 2);
        assert_eq!(b_frames[0][2], 2);
        assert_eq!(b_frames[0].len(), 4 + 24);
        assert_eq!(b_frames[1][2], 4);
        assert_eq!(a_frames.len(), 1);
        assert_eq!(a_frames[0][2], 4);
        assert_eq!(env.accounts[&101].friends[0].state, 0);
        assert_eq!(env.accounts[&102].friends[0].state, 0);

        // 6. Alice removes Bob (1820 idx=0) -> Alice gets 1815 cs=3 + 1821(0) + 1810(0); Bob gets 1815 removed
        env.remove(101, 0);
        let a_frames = env.drain(101);
        let b_frames = env.drain(102);
        assert_eq!(a_frames.len(), 3);
        assert_eq!(u16::from_le_bytes([a_frames[0][0], a_frames[0][1]]), 1815);
        assert_eq!(a_frames[0][2], 3);
        assert_eq!(u16::from_le_bytes([a_frames[1][0], a_frames[1][1]]), 1821);
        assert_eq!(u32::from_le_bytes(a_frames[1][2..6].try_into().unwrap()), 0);
        assert_eq!(u16::from_le_bytes([a_frames[2][0], a_frames[2][1]]), 1810);
        assert_eq!(a_frames[2][2], 0);
        assert_eq!(b_frames.len(), 1);
        assert_eq!(u16::from_le_bytes([b_frames[0][0], b_frames[0][1]]), 1815);
        assert!(env.accounts[&102].friends[0].removed);
    }
}
