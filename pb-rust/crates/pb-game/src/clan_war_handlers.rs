use crate::clan_handlers::update_clan_online_status;
use crate::db_worker::AccountHandle;
use crate::game_server::{GameManager, GameSession};
use crate::player_commands::write_utf16_raw;
use crate::room_model::{
    ClanMatchRef, Room, RoomServices, ROOM_COND_DEATH_MATCH, ROOM_STATE_READY, SLOT_STATE_BATTLE,
    TEAM_CT, TEAM_DRAW, TEAM_FR,
};
use crate::room_packets::{create_room_ack, join_room_ack, slot_info_ack};
use parking_lot::{Mutex, RwLock};
use pb_auth::packets::cs_write_u;
use pb_proto_pb::packet::{Reader, Writer};
use pb_shared::{as_int, query_maps, query_one_map, update1, Account, ClanModel, SqlParam};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

pub const CLAN_WAR_CHANNEL_TYPE: i32 = 4; // ChannelType::Clan

pub const TEAM_ERR_FAIL: u32 = 0x8000_0000;
pub const TEAM_ERR_NOT_IN_CLAN: u32 = 0x8000_105b;
pub const TEAM_ERR_ALREADY_IN_TEAM: u32 = 0x8000_1087;
pub const TEAM_ERR_NO_MATCH_ID: u32 = 0x8000_1088;
pub const TEAM_ERR_NO_SQUAD: u32 = 0x8000_1089;
pub const TEAM_ERR_NOT_READY: u32 = 0x8000_1090;
pub const TEAM_ERR_NOT_FULL: u32 = 0x8000_1091;
pub const TEAM_ERR_NOT_LEADER: u32 = 0x8000_1094;

pub const CLAN_MATCH_ERR_NO_TWO_CLANS: u32 = 0x8000_1071;
pub const CLAN_MATCH_ERR_NEED_MEMBERS: u32 = 0x8000_1072;

pub const TEAM_STATE_INVISIBLE: i32 = 0;
pub const TEAM_STATE_READY: i32 = 1;
pub const TEAM_STATE_PLAY: i32 = 2;

pub const TEAM_SLOT_EMPTY: i32 = 0;
pub const TEAM_SLOT_NORMAL: i32 = 1;
pub const TEAM_SLOT_READY: i32 = 2;
pub const TEAM_SLOT_PLAY: i32 = 3;

pub const CLAN_WAR_SEATS: usize = 9;
pub const CLAN_WAR_MAX_MEMBERS: i32 = 8;
pub const CLAN_WAR_MAX_TEAM_IDS: i32 = 250;
pub const CLAN_WAR_MAX_SQUADS: i32 = 25;
pub const CLAN_WAR_MAX_LIST: usize = 26;
pub const CLAN_WAR_PER_PAGE: usize = 13;
pub const CLAN_WAR_MAX_OP_CHARS: usize = 64;

#[derive(Clone, Default)]
pub struct TeamSlot {
    pub account: Option<AccountHandle>,
    pub player_id: i64,
    pub state: i32,
}

pub struct ClanTeam {
    pub match_id: i32,
    pub squad: i32,
    pub capacity: i32,
    pub leader: i32,
    pub state: i32,
    pub in_queue: bool,
    pub operation: String,
    pub slots: [TeamSlot; CLAN_WAR_SEATS],
    pub server_id: i32,
    pub channel_id: i32,
    pub clan: ClanModel,
    pub room: Option<Arc<Mutex<Room>>>,
}

impl ClanTeam {
    pub fn count(&self) -> i32 {
        self.slots.iter().filter(|s| s.player_id > 0).count() as i32
    }

    pub fn slot_of(&self, pid: i64) -> i32 {
        if pid <= 0 {
            return -1;
        }
        for (i, s) in self.slots.iter().enumerate() {
            if s.player_id == pid {
                return i as i32;
            }
        }
        -1
    }

    pub fn members(&self) -> Vec<AccountHandle> {
        let mut out = Vec::with_capacity(CLAN_WAR_MAX_MEMBERS as usize);
        for s in &self.slots {
            if s.player_id > 0 {
                if let Some(ref a) = s.account {
                    out.push(a.clone());
                }
            }
        }
        out
    }
}

static CLAN_RANK_NEED: LazyLock<RwLock<HashMap<i32, i32>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

pub fn clan_rank_bounds(rank: i32, cur_exp: i32) -> (u32, u32) {
    let (prev_val, mut next_val) = {
        let map = CLAN_RANK_NEED.read();
        let next_v = map.get(&rank).copied().unwrap_or(0);
        let prev_v = if rank > 0 {
            map.get(&(rank - 1)).copied().unwrap_or(0)
        } else {
            0
        };
        (prev_v, next_v)
    };
    if next_val <= 0 {
        next_val = (rank + 1) * 50_000;
        if cur_exp >= next_val {
            next_val = cur_exp + 10_000;
        }
    }
    let prev = if prev_val < 0 || prev_val >= next_val {
        0
    } else {
        prev_val
    };
    (prev as u32, next_val as u32)
}

pub async fn load_clan_ranks(mgr: &GameManager) {
    let Some(pool) = mgr.db_pool() else {
        return;
    };
    let Ok(rows) = query_maps(
        pool,
        "SELECT id, on_next_level, on_all_exp FROM system_clan_ranks",
        &[],
    )
    .await
    else {
        return;
    };
    let mut next = HashMap::with_capacity(rows.len());
    for r in rows {
        next.insert(
            as_int(r.get("id")),
            as_int(r.get("on_next_level")) + as_int(r.get("on_all_exp")),
        );
    }
    *CLAN_RANK_NEED.write() = next;
}

pub fn find_clan_team_by_player(mgr: &GameManager, pid: i64) -> Option<Arc<Mutex<ClanTeam>>> {
    if pid <= 0 {
        return None;
    }
    let list = mgr.clan_matches.lock();
    for mt in list.iter() {
        if mt.lock().slot_of(pid) >= 0 {
            return Some(mt.clone());
        }
    }
    None
}

fn channel_teams_locked(
    list: &[Arc<Mutex<ClanTeam>>],
    server_id: i32,
    channel_id: i32,
) -> Vec<Arc<Mutex<ClanTeam>>> {
    list.iter()
        .filter(|mt| {
            let t = mt.lock();
            t.server_id == server_id && t.channel_id == channel_id
        })
        .cloned()
        .collect()
}

fn free_team_match_id(list: &[Arc<Mutex<ClanTeam>>]) -> i32 {
    for id in 0..CLAN_WAR_MAX_TEAM_IDS {
        let used = list.iter().any(|t| t.lock().match_id == id);
        if !used {
            return id;
        }
    }
    -1
}

fn free_team_squad(list: &[Arc<Mutex<ClanTeam>>], clan_id: i32) -> i32 {
    for s in 0..CLAN_WAR_MAX_SQUADS {
        let used = list.iter().any(|t| {
            let g = t.lock();
            g.clan.id == clan_id && g.squad == s
        });
        if !used {
            return s;
        }
    }
    -1
}

fn write_team_info(w: &mut Writer, team: &ClanTeam) {
    w.write_h(team.match_id as u16)
        .write_c(team.squad as u8)
        .write_c(team.state as u8)
        .write_c(team.capacity as u8)
        .write_c(team.count() as u8);
}

pub fn create_team_ack(result: u32, team: Option<&ClanTeam>) -> Vec<u8> {
    let mut w = Writer::new(16);
    w.write_h(6919).write_h(0).write_d(result);
    if let Some(t) = team {
        write_team_info(&mut w, t);
    } else {
        w.zeros(6);
    }
    w.into_bytes()
}

pub fn join_team_ack(result: u32, team: Option<&ClanTeam>, viewer: Option<&Account>) -> Vec<u8> {
    let mut w = Writer::new(256);
    w.write_h(6921).write_h(0).write_d(result);
    let Some(team) = team else {
        return w.into_bytes();
    };
    if result != 0 {
        return w.into_bytes();
    }
    let seats = (team.capacity.min(CLAN_WAR_MAX_MEMBERS)).max(0) as usize;
    let mut rows = Vec::new();
    for i in 0..seats.min(CLAN_WAR_SEATS) {
        if team.slots[i].player_id > 0 {
            rows.push(i);
        }
    }
    w.write_c(rows.len() as u8);
    for &i in &rows {
        let s = &team.slots[i];
        let (nick, rank) = match &s.account {
            Some(a_arc) => {
                let a = a_arc.lock();
                (a.nickname.clone(), a.get_rank())
            }
            None => (String::new(), 0),
        };
        w.write_i64(s.player_id)
            .write_c(rank as u8)
            .write_c(i as u8)
            .write_c(0)
            .write_c(0);
        let _ = cs_write_u(&mut w, &nick, 66);
        w.write_c(0).write_c(0).write_c(0);
    }
    w.write_h(team.match_id as u16)
        .write_c(team.channel_id as u8)
        .write_c(team.server_id as u8)
        .write_c(team.capacity as u8)
        .write_c(rows.len() as u8)
        .write_c(team.leader as u8);
    let _ = cs_write_u(&mut w, &team.clan.name, 128);
    for i in 0..(CLAN_WAR_MAX_MEMBERS as usize) {
        if i < seats && i < CLAN_WAR_SEATS && team.slots[i].player_id > 0 {
            w.write_c(1);
        } else {
            w.write_c(0);
        }
    }
    let local = viewer.map_or(-1, |v| team.slot_of(v.player_id));
    if local >= 0 {
        w.write_c(local as u8).write_c(1);
    } else {
        w.write_c(0).write_c(0);
    }
    w.into_bytes()
}

pub fn team_list_count_ack(total: usize) -> Vec<u8> {
    let pages = (total + CLAN_WAR_PER_PAGE - 1) / CLAN_WAR_PER_PAGE;
    let mut w = Writer::new(12);
    w.write_h(6915)
        .write_h(0)
        .write_d(total as u32)
        .write_d(pages as u32);
    w.into_bytes()
}

pub fn team_list_ack(result: u32, teams: &[Arc<Mutex<ClanTeam>>]) -> Vec<u8> {
    let mut w = Writer::new(64 + teams.len() * 8);
    w.write_h(6917).write_h(0).write_d(result);
    if result != 0 {
        return w.into_bytes();
    }
    let n = teams.len().min(CLAN_WAR_MAX_LIST);
    w.write_c(n as u8);
    for mt in teams.iter().take(n) {
        let t = mt.lock();
        write_team_info(&mut w, &t);
    }
    w.write_c(n as u8);
    w.into_bytes()
}

pub fn leave_team_ack(result: u32, disbanded: bool, left_slot: i32, leader_slot: i32) -> Vec<u8> {
    let mut w = Writer::new(16);
    w.write_h(6923)
        .write_h(0)
        .write_d(result)
        .write_c(u8::from(disbanded))
        .write_c(left_slot as u8)
        .write_c(leader_slot as u8);
    w.into_bytes()
}

pub fn team_operation_ack(result: u32, text: &str) -> Vec<u8> {
    if result != 0 {
        let mut w = Writer::new(8);
        w.write_h(6925).write_d(result);
        return w.into_bytes();
    }
    let char_len = text.chars().count();
    let mut w = Writer::new(16 + char_len * 2);
    w.write_h(6925).write_d(0).write_c(char_len as u8);
    write_utf16_raw(&mut w, text);
    w.into_bytes()
}

pub fn team_max_per_ack(result: u32, max: i32) -> Vec<u8> {
    let mut w = Writer::new(16);
    w.write_h(6927)
        .write_h(0)
        .write_d(result)
        .write_c(max as u8);
    w.into_bytes()
}

pub fn team_chat_ack(nick: &str, text: &str, chat_type: i32) -> Vec<u8> {
    let nr: String = nick.chars().take(33).collect();
    let nr_len = nr.chars().count();
    let tr_len = text.chars().count();
    let mut w = Writer::new(16 + (nr_len + tr_len) * 2);
    w.write_h(6929).write_d(0).write_c(nr_len as u8);
    write_utf16_raw(&mut w, &nr);
    w.write_c(chat_type as u8)
        .write_c(0)
        .write_c(tr_len as u8);
    write_utf16_raw(&mut w, text);
    w.into_bytes()
}

pub fn match_team_info_ack(teams: &[&Arc<Mutex<ClanTeam>>]) -> Vec<u8> {
    struct SeatRow {
        seat: usize,
        kills: i32,
        deaths: i32,
    }
    let mut rows = Vec::new();
    let mut clan_meta = Vec::new();
    for t_arc in teams.iter().take(2) {
        let t = t_arc.lock();
        clan_meta.push((t.clan.id, t.clan.name.clone(), t.clan.logo, t.squad));
        for (s, slot) in t.slots.iter().enumerate() {
            if rows.len() >= 18 {
                break;
            }
            if slot.player_id > 0 {
                let (k, d) = slot
                    .account
                    .as_ref()
                    .map(|a_arc| {
                        let a = a_arc.lock();
                        (
                            a.statistic.basic.get("killsCount").copied().unwrap_or(0),
                            a.statistic.basic.get("deathsCount").copied().unwrap_or(0),
                        )
                    })
                    .unwrap_or((0, 0));
                rows.push(SeatRow {
                    seat: s,
                    kills: k,
                    deaths: d,
                });
            }
        }
    }
    let mut w = Writer::new(256);
    w.write_h(6930).write_h(0).write_c(rows.len() as u8);
    for r in &rows {
        w.write_c(r.seat as u8)
            .write_d(0)
            .write_d(0)
            .write_d(r.kills as u32)
            .write_d(r.deaths as u32)
            .write_d(0);
    }
    w.write_c(clan_meta.len() as u8);
    for (cid, cname, logo, squad) in clan_meta {
        w.write_d(cid as u32);
        let _ = cs_write_u(&mut w, &cname, 34);
        w.write_h(0)
            .write_c(0)
            .write_d(0)
            .write_d(logo)
            .write_h(0)
            .write_d(0)
            .write_h(1)
            .write_h(squad as u16);
    }
    w.into_bytes()
}

fn broadcast_team_roster(mgr: &GameManager, team_arc: &Arc<Mutex<ClanTeam>>) {
    let pkts: Vec<(i64, Vec<u8>)> = {
        let team = team_arc.lock();
        team.members()
            .into_iter()
            .map(|a_arc| {
                let a = a_arc.lock();
                (a.player_id, join_team_ack(0, Some(&team), Some(&a)))
            })
            .collect()
    };
    for (pid, pkt) in pkts {
        mgr.send_account_id(pid, &pkt);
    }
}

async fn sync_team_player_clan_status(mgr: &GameManager, p_arc: &AccountHandle) {
    let snap = {
        let p = p_arc.lock();
        if p.is_bot_sim {
            return;
        }
        p.clone()
    };
    if let Some(pool) = mgr.db_pool() {
        update1(
            pool,
            "accounts",
            "status",
            SqlParam::I64(i64::from(snap.status.buffer())),
            "player_id",
            SqlParam::I64(snap.player_id),
        )
        .await;
    }
    let online = mgr.is_real_online(snap.player_id);
    update_clan_online_status(mgr, &snap, online).await;
}

fn unseat_clan_team(
    mgr: &GameManager,
    p_arc: &AccountHandle,
) -> Option<(Arc<Mutex<ClanTeam>>, i32, bool)> {
    let pid = p_arc.lock().player_id;
    let (found, seat, disbanded) = {
        let mut list = mgr.clan_matches.lock();
        let mut found_idx = None;
        let mut found_arc = None;
        let mut seat = -1i32;
        for (i, mt) in list.iter().enumerate() {
            let s = mt.lock().slot_of(pid);
            if s >= 0 {
                found_idx = Some(i);
                found_arc = Some(mt.clone());
                seat = s;
                break;
            }
        }
        let (Some(idx), Some(team_arc)) = (found_idx, found_arc) else {
            return None;
        };
        let disbanded = {
            let mut team = team_arc.lock();
            team.slots[seat as usize] = TeamSlot {
                account: None,
                player_id: 0,
                state: TEAM_SLOT_EMPTY,
            };
            team.in_queue = false;
            p_arc.lock().status.clan_match_id = 255;
            if team.count() == 0 {
                true
            } else {
                if seat == team.leader {
                    let cap = (team.capacity.max(0) as usize).min(CLAN_WAR_SEATS);
                    for i in 0..cap {
                        if team.slots[i].player_id > 0 {
                            team.leader = i as i32;
                            break;
                        }
                    }
                }
                false
            }
        };
        if disbanded {
            list.remove(idx);
        }
        (team_arc, seat, disbanded)
    };
    if !disbanded {
        broadcast_team_roster(mgr, &found);
    }
    Some((found, seat, disbanded))
}

pub fn release_clan_match_player(mgr: &GameManager, p_arc: &AccountHandle) {
    if unseat_clan_team(mgr, p_arc).is_some() {
        let snap = p_arc.lock().clone();
        if let Some(pool) = mgr.db_pool() {
            let pool = pool.clone();
            let pid = snap.player_id;
            let status = i64::from(snap.status.buffer());
            tokio::spawn(async move {
                update1(
                    &pool,
                    "accounts",
                    "status",
                    SqlParam::I64(status),
                    "player_id",
                    SqlParam::I64(pid),
                )
                .await;
            });
        }
        let online = mgr.is_real_online(snap.player_id);
        let st = crate::clan_handlers::clan_status_u64(snap.status.buffer(), online);
        if !snap.is_bot_sim && snap.clan_id > 0 {
            let mut w = Writer::new(20);
            w.write_h(851).write_i64(snap.player_id).write_q(st);
            mgr.send_to_clan(snap.clan_id, &w.into_bytes());
        }
    }
}

pub async fn handle_clan_match_list(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (pid, server_id, channel_id) = {
        let p = acc_arc.lock();
        (p.player_id, p.server_id, p.channel_id)
    };
    let Some(ch) = mgr.get_channel(server_id, channel_id) else {
        sess.send_packet(&team_list_ack(TEAM_ERR_FAIL, &[]));
        return;
    };
    if ch.channel_type != CLAN_WAR_CHANNEL_TYPE {
        sess.send_packet(&team_list_ack(TEAM_ERR_FAIL, &[]));
        return;
    }
    let teams = {
        let list = mgr.clan_matches.lock();
        channel_teams_locked(&list, server_id, channel_id)
    };
    sess.send_packet(&team_list_count_ack(teams.len()));
    sess.send_packet(&team_list_ack(0, &teams));
    if let Some(mine_arc) = find_clan_team_by_player(mgr, pid) {
        let pkt = {
            let mine = mine_arc.lock();
            let p = acc_arc.lock();
            join_team_ack(0, Some(&mine), Some(&p))
        };
        sess.send_packet(&pkt);
    }
}

pub async fn handle_clan_match_create(
    mgr: &Arc<GameManager>,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(cap_byte) = r.read_c() else {
        return;
    };
    let capacity = i32::from(cap_byte);
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (pid, clan_id, server_id, channel_id, in_room) = {
        let p = acc_arc.lock();
        (
            p.player_id,
            p.clan_id,
            p.server_id,
            p.channel_id,
            mgr.room_of(&p).is_some(),
        )
    };
    let Some(ch) = mgr.get_channel(server_id, channel_id) else {
        sess.send_packet(&create_team_ack(TEAM_ERR_FAIL, None));
        return;
    };
    if ch.channel_type != CLAN_WAR_CHANNEL_TYPE || in_room {
        sess.send_packet(&create_team_ack(TEAM_ERR_FAIL, None));
        return;
    }
    if clan_id == 0 {
        sess.send_packet(&create_team_ack(TEAM_ERR_NOT_IN_CLAN, None));
        return;
    }
    if !(1..=CLAN_WAR_MAX_MEMBERS).contains(&capacity) {
        sess.send_packet(&create_team_ack(TEAM_ERR_FAIL, None));
        return;
    }
    let clan = mgr.get_clan(clan_id).await;

    let (mt_arc, create_pkt, mt_id) = {
        let mut list = mgr.clan_matches.lock();
        if list.iter().any(|ex| ex.lock().slot_of(pid) >= 0) {
            drop(list);
            sess.send_packet(&create_team_ack(TEAM_ERR_ALREADY_IN_TEAM, None));
            return;
        }
        let ch_teams = channel_teams_locked(&list, server_id, channel_id);
        let match_id = free_team_match_id(&ch_teams);
        if match_id < 0 {
            drop(list);
            sess.send_packet(&create_team_ack(TEAM_ERR_NO_MATCH_ID, None));
            return;
        }
        let squad = free_team_squad(&ch_teams, clan_id);
        if squad < 0 {
            drop(list);
            sess.send_packet(&create_team_ack(TEAM_ERR_NO_SQUAD, None));
            return;
        }
        let mut slots: [TeamSlot; CLAN_WAR_SEATS] = std::array::from_fn(|_| TeamSlot::default());
        slots[0] = TeamSlot {
            account: Some(acc_arc.clone()),
            player_id: pid,
            state: TEAM_SLOT_NORMAL,
        };
        acc_arc.lock().status.clan_match_id = squad as u8;
        let mt = ClanTeam {
            match_id,
            squad,
            capacity,
            leader: 0,
            state: TEAM_STATE_READY,
            in_queue: false,
            operation: String::new(),
            slots,
            server_id,
            channel_id,
            clan,
            room: None,
        };
        let pkt = create_team_ack(0, Some(&mt));
        let arc = Arc::new(Mutex::new(mt));
        list.push(arc.clone());
        (arc, pkt, match_id)
    };

    sess.set_match_id(mt_id);
    sess.set_match_slot(0);
    sess.send_packet(&create_pkt);
    broadcast_team_roster(mgr, &mt_arc);
    sync_team_player_clan_status(mgr, &acc_arc).await;
}

pub async fn handle_clan_match_join(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(match_id) = r.read_h() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (pid, clan_id, server_id, channel_id, in_room) = {
        let p = acc_arc.lock();
        (
            p.player_id,
            p.clan_id,
            p.server_id,
            p.channel_id,
            mgr.room_of(&p).is_some(),
        )
    };
    if find_clan_team_by_player(mgr, pid).is_some() || in_room {
        sess.send_packet(&join_team_ack(TEAM_ERR_FAIL, None, None));
        return;
    }
    if clan_id == 0 {
        sess.send_packet(&join_team_ack(TEAM_ERR_NOT_IN_CLAN, None, None));
        return;
    }
    let Some(ch) = mgr.get_channel(server_id, channel_id) else {
        sess.send_packet(&join_team_ack(TEAM_ERR_FAIL, None, None));
        return;
    };
    if ch.channel_type != CLAN_WAR_CHANNEL_TYPE {
        sess.send_packet(&join_team_ack(TEAM_ERR_FAIL, None, None));
        return;
    }

    let joined = {
        let list = mgr.clan_matches.lock();
        let target_opt = list
            .iter()
            .find(|mt| {
                let g = mt.lock();
                g.server_id == server_id && g.channel_id == channel_id && g.match_id == i32::from(match_id)
            })
            .cloned();
        drop(list);

        if let Some(target_arc) = target_opt {
            let mut target = target_arc.lock();
            if target.clan.id != clan_id {
                None
            } else {
                let cap = (target.capacity.max(0) as usize).min(CLAN_WAR_SEATS);
                let mut seat = -1i32;
                for i in 0..cap {
                    if target.slots[i].player_id == 0 && target.slots[i].state == TEAM_SLOT_EMPTY {
                        target.slots[i] = TeamSlot {
                            account: Some(acc_arc.clone()),
                            player_id: pid,
                            state: TEAM_SLOT_NORMAL,
                        };
                        acc_arc.lock().status.clan_match_id = target.squad as u8;
                        seat = i as i32;
                        break;
                    }
                }
                if seat >= 0 {
                    Some((target.match_id, seat, target_arc.clone()))
                } else {
                    None
                }
            }
        } else {
            None
        }
    };

    let Some((t_match_id, seat, target_arc)) = joined else {
        sess.send_packet(&join_team_ack(TEAM_ERR_FAIL, None, None));
        return;
    };
    sess.set_match_id(t_match_id);
    sess.set_match_slot(seat);
    broadcast_team_roster(mgr, &target_arc);
    sync_team_player_clan_status(mgr, &acc_arc).await;
}

pub async fn handle_clan_match_leave(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let Some((team_arc, seat, disbanded)) = unseat_clan_team(mgr, &acc_arc) else {
        sess.send_packet(&leave_team_ack(TEAM_ERR_FAIL, false, 0xff, 0xff));
        return;
    };
    let leader = if !disbanded {
        team_arc.lock().leader
    } else {
        -1
    };
    sess.send_packet(&leave_team_ack(0, disbanded, seat, leader));
    sync_team_player_clan_status(mgr, &acc_arc).await;
}

pub async fn handle_change_operation(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(n_byte) = r.read_c() else {
        return;
    };
    let n = usize::from(n_byte).min(CLAN_WAR_MAX_OP_CHARS);
    let text = if n > 0 {
        r.read_u(n * 2).unwrap_or_default()
    } else {
        String::new()
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let pid = acc_arc.lock().player_id;
    let Some(team_arc) = find_clan_team_by_player(mgr, pid) else {
        sess.send_packet(&team_operation_ack(TEAM_ERR_FAIL, ""));
        return;
    };
    let member_pids: Vec<i64> = {
        let mut team = team_arc.lock();
        if team.slot_of(pid) != team.leader {
            drop(team);
            sess.send_packet(&team_operation_ack(TEAM_ERR_FAIL, ""));
            return;
        }
        team.operation = text.clone();
        team.members()
            .into_iter()
            .map(|a| a.lock().player_id)
            .collect()
    };
    let pkt = team_operation_ack(0, &text);
    for mpid in member_pids {
        mgr.send_account_id(mpid, &pkt);
    }
}

pub async fn handle_change_max_per(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(max_b) = r.read_c() else {
        return;
    };
    let max = i32::from(max_b);
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let pid = acc_arc.lock().player_id;
    let Some(team_arc) = find_clan_team_by_player(mgr, pid) else {
        sess.send_packet(&team_max_per_ack(TEAM_ERR_FAIL, 0));
        return;
    };
    let member_pids: Vec<i64> = {
        let mut team = team_arc.lock();
        if team.slot_of(pid) != team.leader
            || team.state != TEAM_STATE_READY
            || team.in_queue
            || !(1..=CLAN_WAR_MAX_MEMBERS).contains(&max)
            || max < team.count()
            || team.slots[(max as usize)..CLAN_WAR_SEATS]
                .iter()
                .any(|s| s.player_id > 0)
        {
            drop(team);
            sess.send_packet(&team_max_per_ack(TEAM_ERR_FAIL, 0));
            return;
        }
        team.capacity = max;
        team.members()
            .into_iter()
            .map(|a| a.lock().player_id)
            .collect()
    };
    let pkt = team_max_per_ack(0, max);
    for mpid in member_pids {
        mgr.send_account_id(mpid, &pkt);
    }
    broadcast_team_roster(mgr, &team_arc);
}

pub async fn handle_cancel_matchmaking(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let pid = acc_arc.lock().player_id;
    let err = if let Some(team_arc) = find_clan_team_by_player(mgr, pid) {
        let mut team = team_arc.lock();
        if team.slot_of(pid) != team.leader || !team.in_queue {
            TEAM_ERR_FAIL
        } else {
            team.in_queue = false;
            0
        }
    } else {
        TEAM_ERR_FAIL
    };
    let mut w = Writer::new(8);
    w.write_h(6935).write_d(err);
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_matchmaking(mgr: &Arc<GameManager>, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (pid, server_id, channel_id, in_room) = {
        let p = acc_arc.lock();
        (p.player_id, p.server_id, p.channel_id, mgr.room_of(&p).is_some())
    };
    let ch = mgr.get_channel(server_id, channel_id);
    let team_opt = find_clan_team_by_player(mgr, pid);
    let Some(ch) = ch else {
        let mut w = Writer::new(8);
        w.write_h(6933).write_d(TEAM_ERR_FAIL);
        sess.send_packet(&w.into_bytes());
        return;
    };
    let Some(team_arc) = team_opt else {
        let mut w = Writer::new(8);
        w.write_h(6933).write_d(TEAM_ERR_FAIL);
        sess.send_packet(&w.into_bytes());
        return;
    };
    if ch.channel_type != CLAN_WAR_CHANNEL_TYPE || in_room {
        let mut w = Writer::new(8);
        w.write_h(6933).write_d(TEAM_ERR_FAIL);
        sess.send_packet(&w.into_bytes());
        return;
    }

    let err_opt = {
        let mut team = team_arc.lock();
        if team.slot_of(pid) != team.leader {
            Some(TEAM_ERR_NOT_LEADER)
        } else if team.state != TEAM_STATE_READY {
            Some(TEAM_ERR_NOT_READY)
        } else if team.count() != team.capacity {
            Some(TEAM_ERR_NOT_FULL)
        } else if team.in_queue {
            Some(TEAM_ERR_FAIL)
        } else {
            team.in_queue = true;
            None
        }
    };
    let mut w = Writer::new(8);
    w.write_h(6933).write_d(err_opt.unwrap_or(0));
    sess.send_packet(&w.into_bytes());
    if err_opt.is_none() {
        try_pair_clan_matches(mgr, server_id, channel_id);
    }
}

fn team_ready_for_room(mgr: &GameManager, t: &ClanTeam) -> bool {
    if !t.in_queue || t.room.is_some() || t.count() != t.capacity {
        return false;
    }
    let members = t.members();
    if members.len() as i32 != t.capacity {
        return false;
    }
    for a_arc in members {
        let a = a_arc.lock();
        if mgr.room_of(&a).is_some() {
            return false;
        }
    }
    true
}

pub fn try_pair_clan_matches(mgr: &Arc<GameManager>, server_id: i32, channel_id: i32) {
    let Some(ch) = mgr.get_channel(server_id, channel_id) else {
        return;
    };
    let pair = {
        let list = mgr.clan_matches.lock();
        let mut q = Vec::new();
        for mt in list.iter() {
            let g = mt.lock();
            if g.server_id == server_id && g.channel_id == channel_id && team_ready_for_room(mgr, &g)
            {
                q.push((mt.clone(), g.capacity, g.clan.id));
            }
        }
        let mut chosen = None;
        for i in 0..q.len() {
            for j in (i + 1)..q.len() {
                if q[i].1 == q[j].1 && q[i].2 != q[j].2 {
                    chosen = Some((q[i].0.clone(), q[j].0.clone()));
                    break;
                }
            }
            if chosen.is_some() {
                break;
            }
        }
        if let Some((ref red, ref blue)) = chosen {
            red.lock().in_queue = false;
            blue.lock().in_queue = false;
        }
        chosen
    };

    let Some((red_arc, blue_arc)) = pair else {
        return;
    };

    let room_id = ch.next_free_room_id();
    if room_id < 0 {
        red_arc.lock().in_queue = true;
        blue_arc.lock().in_queue = true;
        return;
    }

    let (red_members, blue_members, red_cap, red_clan_name, leader_pid) = {
        let red = red_arc.lock();
        let blue = blue_arc.lock();
        let lpid = red.slots[red.leader as usize].player_id;
        (
            red.members(),
            blue.members(),
            red.capacity,
            red.clan.name.clone(),
            lpid,
        )
    };
    let blue_clan_name = blue_arc.lock().clan.name.clone();

    let svc: Arc<dyn RoomServices> = mgr.clone();
    let rm = Room::new_shared(
        room_id,
        ch.clone(),
        svc,
        Some(Arc::downgrade(mgr)),
        Some(mgr.maps.clone()),
    );
    {
        let mut g = rm.lock();
        g.name = format!("{red_clan_name} vs {blue_clan_name}");
        g.map_id = 1;
        g.rule = 0;
        g.stage = 1;
        g.room_type = ROOM_COND_DEATH_MATCH;
        g.generate_seed();
        g.state = ROOM_STATE_READY;
        g.leader_name = red_clan_name;
        g.password.clear();
        g.kill_time = 3;
        g.limit = 1;
        g.balance_type = 0;
        g.set_slot_count(red_cap * 2, true, false);

        for a in &red_members {
            ch.remove_from_lobby(a);
            g.add_player(a, TEAM_FR);
        }
        for a in &blue_members {
            ch.remove_from_lobby(a);
            g.add_player(a, TEAM_CT);
        }
        for i in 0..16 {
            if g.slots[i].player_id > 0 && g.slots[i].player_id == leader_pid {
                g.leader = i as i32;
                break;
            }
        }
        g.clan_match = Some(ClanMatchRef {
            teams: [Some(red_arc.clone()), Some(blue_arc.clone())],
        });
    }
    {
        let mut inner = ch.inner.lock();
        crate::channel::Channel::add_room_locked(&mut inner, room_id, rm.clone());
    }

    for t_arc in [&red_arc, &blue_arc] {
        let mut t = t_arc.lock();
        t.state = TEAM_STATE_PLAY;
        t.room = Some(rm.clone());
        for s in &mut t.slots {
            if s.player_id > 0 {
                s.state = TEAM_SLOT_READY;
            }
        }
    }

    let info = match_team_info_ack(&[&red_arc, &blue_arc]);
    let (created, slots) = {
        let mut g = rm.lock();
        (create_room_ack(0, Some(&mut g)), slot_info_ack(&mut g, false))
    };

    for a_arc in red_members.iter().chain(blue_members.iter()) {
        let (pid, join_pkt) = {
            let a = a_arc.lock();
            let mut g = rm.lock();
            (a.player_id, join_room_ack(0, Some(&a), Some(&mut g)))
        };
        mgr.send_account_id(pid, &info);
        mgr.send_account_id(pid, &created);
        mgr.send_account_id(pid, &slots);
        mgr.send_account_id(pid, &join_pkt);
    }
}

pub fn apply_clan_match_result_locked(mgr: &GameManager, g: &mut Room, win_team: i32) {
    if g.clan_match.is_none() {
        return;
    }
    let fr_kills = g.fr_kills;
    let fr_rounds = g.fr_rounds;
    let ct_kills = g.ct_kills;
    let ct_rounds = g.ct_rounds;
    let room_type = g.room_type;

    struct ClanAgg {
        team: i32,
        exp: i32,
        members: Vec<AccountHandle>,
    }

    let mut clans: HashMap<i32, ClanAgg> = HashMap::new();
    for s in g.slots.iter().take(16) {
        if s.state == SLOT_STATE_BATTLE && s.player_id != 0 {
            let Some(a_arc) = mgr.get_account(s.player_id) else {
                continue;
            };
            let (clan_id, bonuses) = {
                let a = a_arc.lock();
                (a.clan_id, a.bonus.bonuses)
            };
            if clan_id == 0 {
                continue;
            }
            let exp = if (bonuses & 256) == 256 {
                (s.exp * 3) / 2
            } else {
                s.exp
            };
            let ag = clans.entry(clan_id).or_insert_with(|| ClanAgg {
                team: s.team,
                exp: 0,
                members: Vec::new(),
            });
            ag.exp += exp;
            ag.members.push(a_arc);
        }
    }

    let draw = win_team == TEAM_DRAW;
    let mut db_updates: Vec<(i32, i32, i32, i32, bool, i32)> = Vec::with_capacity(clans.len());

    for (cid, ag) in &clans {
        let won = !draw && ag.team == win_team;
        let (kills, rounds) = if ag.team == TEAM_CT {
            (ct_kills, ct_rounds)
        } else {
            (fr_kills, fr_rounds)
        };
        let k = if room_type == ROOM_COND_DEATH_MATCH {
            kills / 20
        } else {
            rounds
        };
        let delta = if draw {
            0
        } else if won {
            25 + k
        } else {
            -(40 - k)
        };

        if let Some(first) = ag.members.first() {
            let mut cl = first.lock().clan.clone();
            cl.exp += ag.exp;
            let need_opt = CLAN_RANK_NEED.read().get(&cl.rank).copied();
            if let Some(need) = need_opt {
                if cl.exp >= need {
                    cl.rank = (cl.rank + 1) & 0xff;
                }
            }
            for a_arc in &ag.members {
                a_arc.lock().clan = cl.clone();
            }
        }

        let win_inc = if won { 1i32 } else { 0i32 };
        let lose_inc = if !draw && !won { 1i32 } else { 0i32 };
        let lost_flag = !draw && !won;
        db_updates.push((*cid, ag.exp, win_inc, lose_inc, lost_flag, delta));
    }

    if let Some(cm) = g.clan_match.take() {
        for mt_opt in cm.teams {
            if let Some(mt_arc) = mt_opt {
                let mut mt = mt_arc.lock();
                mt.state = TEAM_STATE_READY;
                mt.room = None;
                for s in &mut mt.slots {
                    if s.player_id > 0 {
                        s.state = TEAM_SLOT_NORMAL;
                    }
                }
            }
        }
    }

    if !db_updates.is_empty() {
        if let Some(pool) = mgr.db_pool().cloned() {
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                rt.spawn(async move {
                    let Ok(client) = pool.get().await else {
                        return;
                    };
                    for (cid, add_exp, win_inc, lose_inc, lost_flag, delta) in db_updates {
                        if let Ok(row) = client
                            .query_one(
                                "UPDATE system_clan SET exp = exp + $1, matches = matches + 1, match_wins = match_wins + $2, match_loses = match_loses + $3,
                                 point = CASE WHEN $4::boolean AND point = 0 THEN point ELSE point + $5::int END
                                 WHERE id = $6 RETURNING exp, rank",
                                &[&add_exp, &win_inc, &lose_inc, &lost_flag, &delta, &cid],
                            )
                            .await
                        {
                            let new_exp: i32 = row.get(0);
                            let cur_rank: i32 = row.get(1);
                            if let Ok(Some(rk_row)) = query_one_map(
                                &pool,
                                "SELECT on_next_level, on_all_exp FROM system_clan_ranks WHERE id = $1",
                                &[&cur_rank],
                            )
                            .await
                            {
                                let need = as_int(rk_row.get("on_next_level"))
                                    + as_int(rk_row.get("on_all_exp"));
                                if new_exp >= need {
                                    let _ = client
                                        .execute(
                                            "UPDATE system_clan SET rank = rank + 1 WHERE id = $1",
                                            &[&cid],
                                        )
                                        .await;
                                }
                            }
                        }
                    }
                });
            }
        }
    }
}

pub async fn apply_clan_match_result(
    mgr: &GameManager,
    rm_arc: &Arc<Mutex<Room>>,
    win_team: i32,
) {
    struct ClanAgg {
        team: i32,
        exp: i32,
        members: Vec<AccountHandle>,
    }

    let (has_match, fr_kills, fr_rounds, ct_kills, ct_rounds, room_type, slot_entries) = {
        let g = rm_arc.lock();
        if g.clan_match.is_none() {
            return;
        }
        let mut entries = Vec::new();
        for s in g.slots.iter().take(16) {
            if s.state == SLOT_STATE_BATTLE && s.player_id != 0 {
                entries.push((s.player_id, s.team, s.exp));
            }
        }
        (
            true,
            g.fr_kills,
            g.fr_rounds,
            g.ct_kills,
            g.ct_rounds,
            g.room_type,
            entries,
        )
    };
    if !has_match {
        return;
    }

    let mut clans: HashMap<i32, ClanAgg> = HashMap::new();
    for (pid, team, s_exp) in slot_entries {
        let Some(a_arc) = mgr.get_account(pid) else {
            continue;
        };
        let (clan_id, bonuses) = {
            let a = a_arc.lock();
            (a.clan_id, a.bonus.bonuses)
        };
        if clan_id == 0 {
            continue;
        }
        let exp = if (bonuses & 256) == 256 {
            (s_exp * 3) / 2
        } else {
            s_exp
        };
        let ag = clans.entry(clan_id).or_insert_with(|| ClanAgg {
            team,
            exp: 0,
            members: Vec::new(),
        });
        ag.exp += exp;
        ag.members.push(a_arc);
    }

    let draw = win_team == TEAM_DRAW;
    let pool = mgr.db_pool();

    for (cid, ag) in &clans {
        let won = !draw && ag.team == win_team;
        let (kills, rounds) = if ag.team == TEAM_CT {
            (ct_kills, ct_rounds)
        } else {
            (fr_kills, fr_rounds)
        };
        let k = if room_type == ROOM_COND_DEATH_MATCH {
            kills / 20
        } else {
            rounds
        };
        let delta = if draw {
            0
        } else if won {
            25 + k
        } else {
            -(40 - k)
        };

        if let Some(first) = ag.members.first() {
            let mut cl = first.lock().clan.clone();
            cl.exp += ag.exp;
            let need_opt = CLAN_RANK_NEED.read().get(&cl.rank).copied();
            if let Some(need) = need_opt {
                if cl.exp >= need {
                    cl.rank = (cl.rank + 1) & 0xff;
                }
            }
            for a_arc in &ag.members {
                a_arc.lock().clan = cl.clone();
            }
        }

        if let Some(pool) = pool {
            let win_inc = if won { 1i32 } else { 0i32 };
            let lose_inc = if !draw && !won { 1i32 } else { 0i32 };
            let lost_flag = !draw && !won;
            if let Ok(client) = pool.get().await {
                if let Ok(row) = client
                    .query_one(
                        "UPDATE system_clan SET exp = exp + $1, matches = matches + 1, match_wins = match_wins + $2, match_loses = match_loses + $3,
                         point = CASE WHEN $4::boolean AND point = 0 THEN point ELSE point + $5::int END
                         WHERE id = $6 RETURNING exp, rank",
                        &[&ag.exp, &win_inc, &lose_inc, &lost_flag, &delta, cid],
                    )
                    .await
                {
                    let new_exp: i32 = row.get(0);
                    let cur_rank: i32 = row.get(1);
                    if let Ok(Some(rk_row)) = query_one_map(
                        pool,
                        "SELECT on_next_level, on_all_exp FROM system_clan_ranks WHERE id = $1",
                        &[&cur_rank],
                    )
                    .await
                    {
                        let need =
                            as_int(rk_row.get("on_next_level")) + as_int(rk_row.get("on_all_exp"));
                        if new_exp >= need {
                            let _ = client
                                .execute(
                                    "UPDATE system_clan SET rank = rank + 1 WHERE id = $1",
                                    &[cid],
                                )
                                .await;
                        }
                    }
                }
            }
        }
    }

    let mut g = rm_arc.lock();
    if let Some(cm) = g.clan_match.take() {
        for mt_opt in cm.teams {
            if let Some(mt_arc) = mt_opt {
                let mut mt = mt_arc.lock();
                mt.state = TEAM_STATE_READY;
                mt.room = None;
                for s in &mut mt.slots {
                    if s.player_id > 0 {
                        s.state = TEAM_SLOT_NORMAL;
                    }
                }
            }
        }
    }
}

pub async fn handle_clan_match_context(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (clan_id, server_id, channel_id) = {
        let p = acc_arc.lock();
        (p.clan_id, p.server_id, p.channel_id)
    };
    let ch = mgr.get_channel(server_id, channel_id);
    let mut n = 0usize;
    if let Some(ch) = ch {
        if clan_id > 0 && ch.channel_type == CLAN_WAR_CHANNEL_TYPE {
            let list = mgr.clan_matches.lock();
            for mt in channel_teams_locked(&list, server_id, channel_id) {
                if mt.lock().clan.id == clan_id {
                    n += 1;
                }
            }
        }
    }
    let pages = (n + 12) / 13;
    let mut w = Writer::new(8);
    w.write_h(1955)
        .write_c(n as u8)
        .write_c(13)
        .write_c(pages as u8);
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_clan_match_result_list(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let _ = r.read_c();
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (clan_id, server_id, channel_id) = {
        let p = acc_arc.lock();
        (p.clan_id, p.server_id, p.channel_id)
    };
    if clan_id == 0 {
        let mut w = Writer::new(8);
        w.write_h(1957).write_c(91);
        sess.send_packet(&w.into_bytes());
        return;
    }
    let ch = mgr.get_channel(server_id, channel_id);
    let mut teams = Vec::new();
    if let Some(ch) = ch {
        if ch.channel_type == CLAN_WAR_CHANNEL_TYPE {
            let list = mgr.clan_matches.lock();
            for mt in channel_teams_locked(&list, server_id, channel_id) {
                if mt.lock().clan.id == clan_id {
                    teams.push(mt);
                }
            }
        }
    }
    let mut w = Writer::new(64 + teams.len() * 96);
    w.write_h(1957).write_c(teams.len() as u8);
    if !teams.is_empty() {
        w.write_c(1).write_c(0).write_c(teams.len() as u8);
        for t_arc in &teams {
            let t = t_arc.lock();
            let info = (t.channel_id + t.server_id * 10) as u16;
            w.write_h(t.match_id as u16)
                .write_h(info)
                .write_h(info)
                .write_c(t.state as u8)
                .write_c(t.squad as u8)
                .write_c(t.capacity as u8)
                .write_c(t.count() as u8)
                .write_c(0)
                .write_d(t.leader as u32);
            let leader = &t.slots[t.leader as usize];
            if let Some(ref la_arc) = leader.account {
                let la = la_arc.lock();
                w.write_c(la.get_rank() as u8);
                let _ = cs_write_u(&mut w, &la.nickname, 66);
                w.write_i64(la.player_id).write_c(leader.state as u8);
            } else {
                w.zeros(76);
            }
        }
    }
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_clan_season(sess: &Arc<GameSession>) {
    let mut w1 = Writer::new(256);
    w1.write_h(7702).zeros(242);
    sess.send_packet(&w1.into_bytes());

    let mut w2 = Writer::new(96);
    w2.write_h(3086).write_h(0).zeros(83).write_d(0);
    sess.send_packet(&w2.into_bytes());
}
