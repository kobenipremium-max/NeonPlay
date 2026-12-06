use crate::bot_sim::{sim_bot_counts_locked, sim_bot_ready_counts_locked, sim_bot_roster_locked};
use crate::channel::Channel;
use crate::db_worker::{AccountHandle, DbJob};
use crate::game_server::{room_of, GameManager, GameSession};
use crate::packets::{inventory_get_info_ack, my_info_basic_ack};
use crate::progress::{
    apply_rank_ups_sync, complete_mission_battle_sync, complete_mission_kills_sync,
    discount_battle_items_with_flag, finish_missions_with_flag, update_season_pass,
    MissionBattleResult, MissionKillInfo,
};
use crate::room_model::{
    enforce_room_weapons, BattleSlotSummary, MapMatch, Room, RoomServices, SlotModel, TimerHandle,
    DEAD_ALIVE, DEAD_DEAD, DEAD_USE_CHAT, KILLS, KNUCKLE_STAGE, ROOM_COND_ACE,
    ROOM_COND_ANNIHILATION, ROOM_COND_BOMB, ROOM_COND_DEFENSE, ROOM_COND_DESTROY,
    ROOM_COND_FREE_FOR_ALL, ROOM_COND_TUTORIAL, ROOM_STATE_BATTLE, ROOM_STATE_BATTLE_END,
    ROOM_STATE_COUNTDOWN, ROOM_STATE_LOADING, ROOM_STATE_PRE_BATTLE, ROOM_STATE_READY,
    ROOM_STATE_RENDEZVOUS, ROUNDS, SLOT_STATE_BATTLE, SLOT_STATE_BATTLE_READY, SLOT_STATE_CLOSE,
    SLOT_STATE_EMPTY, SLOT_STATE_LOAD, SLOT_STATE_NORMAL, SLOT_STATE_PRESTART, SLOT_STATE_READY,
    SLOT_STATE_RENDEZVOUS, STAGE_FLAG_RANDOM_MAP, SWAP_ROUNDS, TEAM_CT, TEAM_DRAW, TEAM_FR,
};
use crate::room_packets::{
    bomb_install_ack, bomb_uninstall_ack, change_room_info_ack, change_slot_ack, countdown_ack,
    create_room_ack, death_ack, end_battle_ack, err_ack, generator_info_ack, give_up_battle_ack,
    join_room_ack, kick_battle_player_ack, loading_start_ack, ping_ack, pre_start_battle_ack,
    ready_battle_ack, record_ack, respawn_ack, room_info_add_ack, room_option_info_ack,
    round_end_ack, round_pre_start_ack, round_start_ack, slot_info_ack, slot_one_info_ack,
    start_battle_ack, start_game_ack, start_game_trans_ack, team_balance_ack, user_equipment_ack,
    FragEntry, FragInfo, SlotChange,
};
use crate::vote::{handoff_leader_locked, pick_best_leader_locked};
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use parking_lot::Mutex;
use pb_auth::packets::point_cash_ack;
use pb_match_core::{RespawnSyncIn, WeaponsLoadout};
use pb_match_server::room_key_string;
use pb_proto_pb::packet::Reader;
use pb_shared::{
    check_equiped_items, compute_match_boost_pct, new_stat, now_num, now_num64, stat_table,
    Account, PlayerEquipment, SqlParam, StatKind, ACCESS_MODERATOR, ITEM_EQUIP_CAFE_PC,
    ITEM_EQUIP_PERMANENT, ITEM_EQUIP_TEMPORARY, MATCH_EXP_MULTIPLIER, MATCH_GOLD_MULTIPLIER,
};
use pb_ticket::mint_signal_ticket;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::time::Duration;
use tracing::info;

pub const BAREFIST_ID: i32 = 323_001;
pub const CHARA_DEATH_MAX: i32 = 10;
pub const KM_PIERCING: i32 = 1;
pub const KM_MASS_KILL: i32 = 2;
pub const KM_CHAIN_STOPPER: i32 = 4;
pub const KM_HEADSHOT: i32 = 8;
pub const KM_CHAIN_HEADSHOT: i32 = 16;
pub const KM_CHAIN_SLUGGER: i32 = 32;
pub const KM_SUICIDE: i32 = 64;
pub const KM_OBJECT_DEFENSE: i32 = 128;
pub const C4_TIME_SEC: i32 = 42;

fn kill_score(flag: i32) -> i32 {
    match flag {
        KM_PIERCING | KM_MASS_KILL => 6,
        KM_CHAIN_STOPPER => 8,
        KM_HEADSHOT => 10,
        KM_CHAIN_HEADSHOT => 14,
        KM_CHAIN_SLUGGER => 6,
        KM_SUICIDE => 0,
        KM_OBJECT_DEFENSE => 7,
        _ => 5,
    }
}

fn spawn_room_timer<F>(dur: Duration, f: F) -> Option<TimerHandle>
where
    F: FnOnce() + Send + 'static,
{
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return None;
    };
    let jh = rt.spawn(async move {
        tokio::time::sleep(dur).await;
        f();
    });
    Some(TimerHandle::new(jh.abort_handle()))
}

pub fn stop_count_down_locked(r: &mut Room, typ: i32, refresh: bool) {
    if r.state != ROOM_STATE_COUNTDOWN {
        return;
    }
    r.state = ROOM_STATE_READY;
    if refresh {
        r.update_room_info();
    }
    r.countdown_gen = r.countdown_gen.wrapping_add(1);
    if let Some(mut t) = r.countdown_timer.take() {
        t.stop();
    }
    let players = r.get_all_players(-1, -1, &[]);
    r.send_to_players(&countdown_ack(typ), &players);
}

pub fn stop_count_down_by_slot_locked(r: &mut Room, slot_id: i32) {
    if r.state != ROOM_STATE_COUNTDOWN {
        return;
    }
    if slot_id == r.leader {
        stop_count_down_locked(r, 255, true);
        return;
    }
    let Some(leader) = r.get_slot(r.leader) else {
        return;
    };
    let leader_team = leader.team;
    if r.room_type == ROOM_COND_FREE_FOR_ALL {
        if r.get_ready_players() < 2 {
            r.change_slot_state(r.leader, SLOT_STATE_NORMAL, false);
            stop_count_down_locked(r, 254, true);
        }
        return;
    }
    let other_team = if leader_team == TEAM_CT {
        TEAM_FR
    } else {
        TEAM_CT
    };
    if r.get_playing_players(other_team, SLOT_STATE_READY, 0, -1) == 0 {
        r.change_slot_state(r.leader, SLOT_STATE_NORMAL, false);
        stop_count_down_locked(r, 254, true);
    }
}

fn ready_counts_locked(r: &Room) -> (i32, i32, i32) {
    let mut fr = 0;
    let mut ct = 0;
    let mut ffa = 0;
    for s in &r.slots {
        if s.state != SLOT_STATE_READY {
            continue;
        }
        if s.player_id > 0 {
            if let Some(a) = r.svc.get_account(s.player_id) {
                if a.lock().is_bot_sim {
                    continue;
                }
            }
        }
        if r.room_type == ROOM_COND_FREE_FOR_ALL && s.id != r.leader {
            ffa += 1;
            continue;
        }
        if s.team == TEAM_FR {
            fr += 1;
        } else {
            ct += 1;
        }
    }
    let enemies = if r.room_type == ROOM_COND_FREE_FOR_ALL {
        ffa
    } else if r.leader % 2 == 0 {
        ct
    } else {
        fr
    };
    (fr, ct, enemies)
}

fn check_4vs4_locked(r: &mut Room, leader: bool, fr: i32, ct: i32) -> bool {
    if !leader {
        return fr + ct >= 8;
    }
    let mut excess = fr + ct + 1 - 8;
    if excess <= 0 {
        return false;
    }
    for i in (0..16).rev() {
        if excess <= 0 {
            break;
        }
        if i as i32 == r.leader {
            continue;
        }
        if r.slots[i].state == SLOT_STATE_READY {
            r.slots[i].state = SLOT_STATE_NORMAL;
            excess -= 1;
        }
    }
    r.update_slots_info();
    true
}

pub fn handle_create_room(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Some(p) = sess.player() else {
        sess.send_packet(&create_room_ack(0x8000_0000, None));
        return;
    };
    let p_nick_empty = p.lock().nickname.is_empty();
    if p_nick_empty {
        sess.send_packet(&create_room_ack(0x8000_0000, None));
        return;
    }
    let rem = r.remaining();
    let body = r.read_b(rem).unwrap_or_default();

    if let Some(rm_arc) = room_of(Some(&sess.mgr), &p) {
        let mut retry_pkts: Option<(Vec<u8>, Vec<u8>)> = None;
        {
            let mut rm = rm_arc.lock();
            let (p_pid, p_slot) = {
                let g = p.lock();
                (g.player_id, g.slot_id)
            };
            if sess.is_last_created_room(&rm_arc, &body)
                && !rm.destroyed
                && rm.state == ROOM_STATE_READY
                && rm.leader == 0
                && p_slot == 0
                && rm.slots[0].player_id == p_pid
            {
                let ack = create_room_ack(0, Some(&mut rm));
                let slots = slot_info_ack(&mut rm, false);
                retry_pkts = Some((ack, slots));
            }
        }
        if let Some((ack, slots)) = retry_pkts {
            sess.send_packet(&ack);
            sess.send_packet(&slots);
            return;
        }
        sess.send_packet(&create_room_ack(0x8000_0000, None));
        return;
    }

    let mut rd = Reader::new(&body, 0);
    let _ = rd.read_d();
    let name = rd.read_u(46).unwrap_or_default();
    let map_id = rd.read_c().unwrap_or(0) as i32;
    let rule = rd.read_c().unwrap_or(0) as i32;
    let stage = rd.read_c().unwrap_or(0) as i32;
    let room_type = rd.read_c().unwrap_or(0) as i32;
    let req_state = rd.read_c().unwrap_or(0) as i32;
    let count_players = rd.read_c().unwrap_or(0) as i32;
    let slot_count = rd.read_c().unwrap_or(0) as i32;
    let ping = rd.read_c().unwrap_or(0) as i32;
    let weapons_flag = rd.read_h().unwrap_or(0) as i32;
    let stage_flag = rd.read_d().unwrap_or(0) as i32;
    let _ = rd.read_h();
    let new_int = rd.read_d().unwrap_or(0) as i32;
    let _ = rd.read_h();
    let _ = rd.read_u(66);
    let kill_time = rd.read_d().unwrap_or(0) as i32;
    let limit = rd.read_c().unwrap_or(0) as i32;
    let watch_rule = rd.read_c().unwrap_or(0) as i32;
    let balance_type = rd.read_h().unwrap_or(0) as i32;
    let rnd_maps = rd.read_b(24).unwrap_or_default();
    let cd_byte = rd.read_c().unwrap_or(0);
    let cd = if cd_byte == 0 { 5 } else { 3 };
    let leader_addr = rd.read_b(4).unwrap_or_default();
    let kill_cam = rd.read_c().unwrap_or(0) as i32;
    let _ = rd.read_h();
    let password = rd.read_s(4).unwrap_or_default();
    let _ = rd.read_b(68);
    let ai_count = rd.read_c().unwrap_or(0) as i32;
    let ai_level = rd.read_c().unwrap_or(0) as i32;
    let ai_type = rd.read_c().unwrap_or(0) as i32;

    let now = sess.mgr.cfg.now();
    let now_utc = now.with_timezone(&Utc);
    let (p_srv, p_ch, p_nick, p_pid, too_soon) = {
        let mut g = p.lock();
        let dt = g.duration_since("createRoom", now_utc);
        if dt < 4.0 {
            (0, -1, String::new(), 0, true)
        } else {
            (
                g.server_id,
                g.channel_id,
                g.nickname.clone(),
                g.player_id,
                false,
            )
        }
    };
    if too_soon {
        return;
    }
    let Some(ch) = sess.mgr.get_channel(p_srv, p_ch) else {
        sess.send_packet(&create_room_ack(0x8000_0000, None));
        return;
    };
    p.lock().touch("createRoom", now_utc);

    let svc: Arc<dyn RoomServices> = Arc::clone(&sess.mgr) as Arc<dyn RoomServices>;
    let mut inner = ch.inner.lock();
    let room_id = Channel::next_free_room_id_locked(&inner, ch.max_rooms);
    if room_id < 0 {
        drop(inner);
        sess.send_packet(&create_room_ack(0x8000_0000, None));
        return;
    }

    let rm_arc = Room::new_shared(
        room_id,
        Arc::clone(&ch),
        svc,
        Some(Arc::downgrade(&sess.mgr)),
        Some(Arc::clone(&sess.mgr.maps)),
    );
    let (ack, slots_pkt) = {
        let mut rm = rm_arc.lock();
        let trimmed_name = name.trim();
        rm.name = if trimmed_name.is_empty() {
            "Room".to_string()
        } else {
            trimmed_name.to_string()
        };
        rm.map_id = map_id;
        rm.rule = rule;
        rm.stage = stage;
        rm.room_type = room_type;
        rm.generate_seed();
        rm.state = if req_state < ROOM_STATE_READY {
            ROOM_STATE_READY
        } else {
            req_state
        };
        rm.leader_name = p_nick;
        rm.ping = ping;
        rm.weapons_flag = weapons_flag;
        rm.flag = stage_flag;
        rm.new_int = new_int;
        let bot = rm.is_bot_mode();
        if bot && rm.channel_type == 4 {
            drop(rm);
            drop(inner);
            sess.send_packet(&create_room_ack(0x8000_107d, None));
            return;
        }
        rm.kill_time = kill_time;
        rm.limit = if ch.channel_type == 4 { 1 } else { limit };
        rm.watch_rule_flag = if rm.room_type == ROOM_COND_ACE {
            142
        } else {
            watch_rule
        };
        rm.balance_type = balance_type;
        if rnd_maps.len() >= 24 {
            rm.random_maps.copy_from_slice(&rnd_maps[..24]);
        }
        rm.countdown_ig = cd;
        if leader_addr.len() >= 4 {
            rm.leader_addr.copy_from_slice(&leader_addr[..4]);
        }
        rm.kill_cam = kill_cam;
        rm.password = password.trim().to_string();
        if bot {
            rm.ai_count = ai_count;
            rm.ai_level = ai_level;
            rm.ai_type = ai_type;
        }
        rm.set_slot_count(slot_count, true, false);
        rm.count_players = count_players;
        rm.count_max_slots = slot_count;

        if rm.add_player(&p, -1) < 0 {
            rm.destroyed = true;
            sess.mgr.clear_player_room(p_pid);
            drop(rm);
            drop(inner);
            sess.send_packet(&create_room_ack(0x8000_0000, None));
            return;
        }
        {
            let mut ag = p.lock();
            ag.last_room_page = 0;
            ag.last_player_page = 0;
        }
        let ack = create_room_ack(0, Some(&mut rm));
        let slots_pkt = if bot {
            Some(slot_info_ack(&mut rm, false))
        } else {
            None
        };
        (ack, slots_pkt)
    };
    Channel::add_room_locked(&mut inner, room_id, Arc::clone(&rm_arc));
    drop(inner);

    sess.set_last_created_room(rm_arc, body);
    sess.send_packet(&ack);
    if let Some(sp) = slots_pkt {
        sess.send_packet(&sp);
    }
}

pub fn handle_join_room(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(room_id) = r.read_d() else {
        return;
    };
    let pwd = r.read_s(4).unwrap_or_default().trim().to_string();
    let _ = r.read_c();
    let stealth = if r.remaining() >= 1 {
        r.read_c().unwrap_or(0) == 1
    } else {
        false
    };
    let Some(p) = sess.player() else {
        return;
    };
    let (p_pid, p_nick, p_srv, p_ch, p_rank, p_is_gm, p_is_bot_sim, has_room) = {
        let g = p.lock();
        (
            g.player_id,
            g.nickname.clone(),
            g.server_id,
            g.channel_id,
            g.rank,
            g.is_gm(),
            g.is_bot_sim,
            g.room_id.is_some(),
        )
    };
    let ch = sess.mgr.get_channel(p_srv, p_ch);
    if p_nick.is_empty() || has_room || ch.is_none() {
        sess.send_packet(&join_room_ack(0x8000_1004, None, None));
        return;
    }
    let ch = ch.unwrap();
    let Some(rm_arc) = ch.get_room(room_id as i32) else {
        sess.send_packet(&join_room_ack(0x8000_1004, None, None));
        return;
    };

    let mut rm = rm_arc.lock();
    if rm.get_leader().is_none() {
        drop(rm);
        sess.send_packet(&join_room_ack(0x8000_1004, None, None));
        return;
    }
    if rm.room_type == ROOM_COND_TUTORIAL {
        drop(rm);
        sess.send_packet(&join_room_ack(0x8000_107c, None, None));
        return;
    }
    if !rm.password.is_empty() && pwd != rm.password && p_rank != 53 && !p_is_gm {
        drop(rm);
        sess.send_packet(&join_room_ack(0x8000_1005, None, None));
        return;
    }
    if rm.limit == 1 && rm.state >= ROOM_STATE_COUNTDOWN && !p_is_gm {
        drop(rm);
        sess.send_packet(&join_room_ack(0x8000_1013, None, None));
        return;
    }
    if !p_is_gm && rm.kicked_players_vote.contains(&p_pid) {
        drop(rm);
        sess.send_packet(&join_room_ack(0x8000_100c, None, None));
        return;
    }
    if !p_is_gm {
        if let Some(&kicked_at) = rm.kicked_players_host.get(&p_pid) {
            let elapsed = (Utc::now().timestamp_millis() - kicked_at) / 1000;
            if elapsed < sess.mgr.cfg.interval_enter_room_after_kick_seconds as i64 {
                drop(rm);
                sess.send_packet(&join_room_ack(0x8000_100c, None, None));
                return;
            }
        }
    }

    let slot = if stealth && p_is_gm {
        rm.add_stealth_player(&p)
    } else {
        let mut join_team = -1;
        if rm.is_bot_mode() {
            join_team = TEAM_FR;
            if rm.leader >= 0 && (rm.leader as usize) < rm.slots.len() {
                let ldr_pid = rm.slots[rm.leader as usize].player_id;
                if ldr_pid > 0 {
                    if let Some(ldr) = rm.svc.get_account(ldr_pid) {
                        if !ldr.lock().is_bot_sim {
                            join_team = rm.slots[rm.leader as usize].team;
                        }
                    }
                }
            }
        } else if rm.balance_type > 0 {
            let (mut fr_cnt, mut ct_cnt) = (0, 0);
            for sl in &rm.slots[..16] {
                if sl.player_id > 0 {
                    if sl.team == TEAM_FR {
                        fr_cnt += 1;
                    } else {
                        ct_cnt += 1;
                    }
                }
            }
            join_team = if fr_cnt <= ct_cnt { TEAM_FR } else { TEAM_CT };
        }
        let mut s = rm.add_player(&p, join_team);
        if s < 0 && join_team >= 0 {
            s = rm.add_player(&p, -1);
        }
        if s < 0 {
            s = replace_external_bot_locked(&sess.mgr, &mut rm, &p, join_team);
        }
        s
    };

    if slot < 0 {
        drop(rm);
        sess.send_packet(&join_room_ack(0x8000_1003, None, None));
        return;
    }

    if !p_is_bot_sim {
        let my_team = rm.slots[slot as usize].team;
        let mut evicted = false;
        if rm.is_bot_mode() {
            let svc = Arc::clone(&rm.svc);
            let mut to_lobby = Vec::new();
            for sl in &mut rm.slots {
                if sl.player_id <= 0 || sl.player_id == p_pid || sl.team == my_team {
                    continue;
                }
                if let Some(b) = svc.get_account(sl.player_id) {
                    if b.lock().is_bot_sim {
                        let b_pid = sl.player_id;
                        sl.reset_slot();
                        sl.player_id = 0;
                        sl.equipment = None;
                        sl.state = SLOT_STATE_EMPTY;
                        {
                            let mut bg = b.lock();
                            bg.room_id = None;
                            bg.slot_id = -1;
                            bg.status.room_id = 255;
                        }
                        sess.mgr.clear_player_room(b_pid);
                        to_lobby.push(b);
                        evicted = true;
                    }
                }
            }
            for b in to_lobby {
                ch.add_to_lobby(&b);
            }
        }
        if rm.leader >= 0 && (rm.leader as usize) < rm.slots.len() {
            let ldr_pid = rm.slots[rm.leader as usize].player_id;
            let leader_is_bot = if ldr_pid > 0 {
                rm.svc
                    .get_account(ldr_pid)
                    .map(|l| l.lock().is_bot_sim)
                    .unwrap_or(true)
            } else {
                true
            };
            if leader_is_bot {
                let mut has_other_human_in_battle = false;
                for sl in &rm.slots {
                    if sl.player_id > 0 && sl.player_id != p_pid && sl.state >= SLOT_STATE_LOAD {
                        if let Some(a) = rm.svc.get_account(sl.player_id) {
                            if !a.lock().is_bot_sim {
                                has_other_human_in_battle = true;
                                break;
                            }
                        }
                    }
                }
                if !has_other_human_in_battle && rm.state >= ROOM_STATE_COUNTDOWN {
                    rm.state = ROOM_STATE_READY;
                    rm.fr_kills = 0;
                    rm.ct_kills = 0;
                    rm.fr_rounds = 0;
                    rm.ct_rounds = 0;
                    rm.start_tick = 0;
                    for sl in &mut rm.slots {
                        if sl.player_id > 0 && sl.player_id != p_pid {
                            sl.state = SLOT_STATE_READY;
                        }
                    }
                }
                rm.set_new_leader(slot, SLOT_STATE_EMPTY, -1, false);
                rm.leader_name = p_nick;
                evicted = true;
            }
        }
        if evicted {
            rm.update_slots_info();
        }
    }

    let p_snap = {
        let mut ag = p.lock();
        ag.last_room_page = 0;
        ag.last_player_page = 0;
        ag.clone()
    };
    ch.remove_from_lobby(&p);
    let one_pkt = slot_one_info_ack(&p_snap, &rm);
    let join_pkt = join_room_ack(0, Some(&p_snap), Some(&mut rm));
    let others = rm.get_all_players_except_pid(p_pid);
    rm.send_about_slot(p_snap.slot_id, &one_pkt, &others);
    drop(rm);

    sess.send_packet(&join_pkt);
    sess.mgr.sync_player_to_friends(&p);
}

fn replace_external_bot_locked(
    mgr: &Arc<GameManager>,
    rm: &mut Room,
    player: &AccountHandle,
    preferred_team: i32,
) -> i32 {
    let (is_sim, username) = {
        let g = player.lock();
        (g.is_bot_sim, g.username.clone())
    };
    if is_sim
        || mgr.is_external_bot_username(&username)
        || rm.is_bot_mode()
        || (rm.state != ROOM_STATE_READY && rm.state != ROOM_STATE_BATTLE)
    {
        return -1;
    }
    let mut best_bot: Option<(AccountHandle, i32, i32)> = None;
    let mut best_prio = 3;
    for slot in &rm.slots[..16] {
        if slot.player_id == 0 || slot.spec_gm {
            continue;
        }
        let Some(cand) = rm.svc.get_account(slot.player_id) else {
            continue;
        };
        let cand_user = cand.lock().username.clone();
        if !mgr.is_external_bot_username(&cand_user) {
            continue;
        }
        let mut prio = 0;
        if preferred_team >= 0 && slot.team != preferred_team {
            prio += 1;
        }
        if slot.id == rm.leader {
            prio += 2;
        }
        if best_bot.is_none() || prio < best_prio {
            best_prio = prio;
            best_bot = Some((cand, slot.id, slot.team));
        }
    }
    let Some((bot, seat_id, seat_team)) = best_bot else {
        return -1;
    };
    if seat_id == rm.leader && rm.state == ROOM_STATE_READY {
        let mut next_id = None;
        for slot in &rm.slots[..16] {
            if slot.player_id != 0 && slot.id != seat_id {
                next_id = Some(slot.id);
                break;
            }
        }
        if let Some(nid) = next_id {
            rm.set_new_leader(nid, SLOT_STATE_EMPTY, seat_id, false);
            let players = rm.get_all_players(-1, -1, &[-1]);
            rm.send_to_players(&err_ack(3616, nid as u32), &players);
        }
    }
    remove_player_locked(Some(mgr), rm, &bot, true, 0);
    rm.add_player(player, seat_team)
}

pub fn handle_change_room_info(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Some(p) = sess.player() else {
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let _ = r.read_d();
    let name = r.read_u(46).unwrap_or_default();
    let map_id = r.read_c().unwrap_or(0) as i32;
    let rule = r.read_c().unwrap_or(0) as i32;
    let stage = r.read_c().unwrap_or(0) as i32;
    let room_type = r.read_c().unwrap_or(0) as i32;
    let _ = r.read_c();
    let _ = r.read_c();
    let slot_count = r.read_c().unwrap_or(0) as i32;
    let _ = r.read_c();
    let weapons_flag = r.read_h().unwrap_or(0) as i32;
    let flag = r.read_d().unwrap_or(0) as i32;
    let _ = r.read_h();
    let _ = r.read_d();
    let _ = r.read_h();
    let _ = r.read_u(66);
    let kill_time = r.read_d().unwrap_or(0) as i32;
    let limit = r.read_c().unwrap_or(0) as i32;
    let watch_rule = r.read_c().unwrap_or(0) as i32;
    let balance_type = r.read_h().unwrap_or(0) as i32;

    let mut rnd_maps = Vec::new();
    let mut countdown = 0u8;
    let mut leader_addr = Vec::new();
    let mut kill_cam = 0u8;
    if r.remaining() >= 24 + 1 + 4 + 1 + 2 {
        rnd_maps = r.read_b(24).unwrap_or_default();
        countdown = r.read_c().unwrap_or(0);
        leader_addr = r.read_b(4).unwrap_or_default();
        kill_cam = r.read_c().unwrap_or(0);
        let _ = r.read_h();
    }
    let mut ai_count = 0u8;
    let mut ai_level = 0u8;
    if r.remaining() >= 2 {
        ai_count = r.read_c().unwrap_or(0);
        ai_level = r.read_c().unwrap_or(0);
    }
    let mut apply_pwd = false;
    let mut new_pwd = String::new();
    if r.remaining() >= 5 {
        if let Ok(1) = r.read_c() {
            apply_pwd = true;
            new_pwd = r.read_s(4).unwrap_or_default();
        }
    }

    let (p_slot, p_is_gm) = {
        let g = p.lock();
        (g.slot_id, g.is_gm())
    };
    let mut rm = rm_arc.lock();
    if rm.leader != p_slot && !p_is_gm {
        return;
    }
    let map_or_mode_changed = rm.map_id != map_id
        || rm.rule != rule
        || rm.stage != stage
        || rm.room_type != room_type
        || rm.weapons_flag != weapons_flag;
    if !name.trim().is_empty() {
        rm.name = name.trim().to_string();
    }
    rm.map_id = map_id;
    rm.rule = rule;
    rm.stage = stage;
    rm.room_type = room_type;
    rm.weapons_flag = weapons_flag;
    rm.flag = flag;
    rm.kill_time = kill_time;
    rm.limit = limit;
    rm.watch_rule_flag = watch_rule;
    rm.balance_type = balance_type;
    if rnd_maps.len() == 24 {
        rm.random_maps.copy_from_slice(&rnd_maps);
    }
    if countdown > 0 {
        rm.countdown_ig = countdown as i32;
    }
    if leader_addr.len() == 4 {
        rm.leader_addr.copy_from_slice(&leader_addr);
    }
    rm.kill_cam = kill_cam as i32;
    if apply_pwd {
        rm.password = new_pwd.trim().to_string();
    }
    if rm.is_bot_mode() {
        if ai_count > 0 {
            rm.ai_count = ai_count as i32;
        }
        if ai_level > 0 {
            rm.ai_level = ai_level as i32;
        }
    }
    if (1..=16).contains(&slot_count) {
        rm.set_slot_count(slot_count, false, true);
    }
    if map_or_mode_changed {
        let leader = rm.leader;
        for sl in &mut rm.slots {
            if sl.id != leader && sl.player_id != 0 && sl.state == SLOT_STATE_READY {
                sl.state = SLOT_STATE_NORMAL;
            }
        }
    }
    rm.update_room_info();
    let opt = room_option_info_ack(&rm);
    let players = rm.get_all_players(-1, 0, &[]);
    rm.send_to_players(&opt, &players);
    rm.update_slots_info();
}

pub fn handle_personal_team_change(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(team_req) = r.read_signed_d() else {
        return;
    };
    let Ok(target) = r.read_c() else {
        return;
    };
    let Some(p) = sess.player() else {
        return;
    };
    if team_req == -1 {
        return;
    }
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let (p_pid, p_slot, p_nick, p_is_gm, p_eq) = {
        let g = p.lock();
        (
            g.player_id,
            g.slot_id,
            g.nickname.clone(),
            g.is_gm(),
            g.equipment.clone(),
        )
    };
    let mut rm = rm_arc.lock();
    if rm.changing_slots {
        return;
    }
    let target = target as i32;
    if !(0..18).contains(&p_slot) || !(0..18).contains(&target) {
        return;
    }
    if rm.slots[p_slot as usize].state != SLOT_STATE_NORMAL {
        return;
    }
    rm.changing_slots = true;

    let ns = &rm.slots[target as usize];
    let can_move = ns.team == team_req
        && ns.player_id == 0
        && ns.state == SLOT_STATE_EMPTY
        && (ns.id < 16 || p_is_gm)
        && !(rm.slots[p_slot as usize].stealth && ns.id < 16);
    if !can_move {
        rm.changing_slots = false;
        return;
    }

    let old_id = rm.slots[p_slot as usize].id;
    let stealth = rm.slots[p_slot as usize].stealth;
    {
        let ns_mut = &mut rm.slots[target as usize];
        ns_mut.reset_slot();
        ns_mut.state = SLOT_STATE_NORMAL;
        ns_mut.player_id = p_pid;
        ns_mut.equipment = Some(p_eq);
        ns_mut.stealth = stealth;
        if ns_mut.id == 16 || ns_mut.id == 17 {
            ns_mut.spec_gm = true;
            ns_mut.view_type = 2;
        }
    }
    let ns_id = rm.slots[target as usize].id;
    let ns_cs = rm.slots[target as usize].client_state();
    let cur_cs = {
        let cur = &mut rm.slots[p_slot as usize];
        cur.reset_slot();
        cur.stealth = false;
        cur.state = SLOT_STATE_EMPTY;
        cur.player_id = 0;
        cur.equipment = None;
        cur.spec_gm = false;
        cur.view_type = 0;
        cur.client_state()
    };
    if rm.leader == old_id {
        rm.leader_name = p_nick;
        rm.leader = ns_id;
    }
    p.lock().slot_id = ns_id;
    let pkt = team_balance_ack(
        &[SlotChange {
            old_id,
            new_id: ns_id,
            old_state: cur_cs,
            new_state: ns_cs,
        }],
        rm.leader,
        0,
    );
    let players = rm.get_all_players(-1, -1, &[]);
    rm.send_to_players(&pkt, &players);
    rm.update_slots_info();
    rm.changing_slots = false;
}

pub fn handle_total_team_change(sess: &Arc<GameSession>) {
    let Some(p) = sess.player() else {
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let (p_slot, p_is_gm) = {
        let g = p.lock();
        (g.slot_id, g.is_gm())
    };
    let mut rm = rm_arc.lock();
    if rm.leader != p_slot && !p_is_gm {
        return;
    }
    let mut changes = Vec::new();
    for i in (0..16).step_by(2) {
        let s0_pid = rm.slots[i].player_id;
        let s1_pid = rm.slots[i + 1].player_id;
        if s0_pid == 0 && s1_pid == 0 {
            continue;
        }
        let s0_state = rm.slots[i].state;
        let s0_eq = rm.slots[i].equipment.take();
        let s1_state = rm.slots[i + 1].state;
        let s1_eq = rm.slots[i + 1].equipment.take();

        rm.slots[i].player_id = s1_pid;
        rm.slots[i].state = s1_state;
        rm.slots[i].equipment = s1_eq;

        rm.slots[i + 1].player_id = s0_pid;
        rm.slots[i + 1].state = s0_state;
        rm.slots[i + 1].equipment = s0_eq;

        let s0_id = rm.slots[i].id;
        let s1_id = rm.slots[i + 1].id;
        if rm.slots[i].player_id > 0 {
            if let Some(a) = sess.mgr.get_account(rm.slots[i].player_id) {
                a.lock().slot_id = s0_id;
            }
        }
        if rm.slots[i + 1].player_id > 0 {
            if let Some(a) = sess.mgr.get_account(rm.slots[i + 1].player_id) {
                a.lock().slot_id = s1_id;
            }
        }
        if rm.leader == s0_id {
            rm.leader = s1_id;
        } else if rm.leader == s1_id {
            rm.leader = s0_id;
        }
        changes.push(SlotChange {
            old_id: s1_id,
            new_id: s0_id,
            old_state: rm.slots[i + 1].client_state(),
            new_state: rm.slots[i].client_state(),
        });
    }
    let pkt = team_balance_ack(&changes, rm.leader, 2);
    let players = rm.get_all_players(-1, -1, &[]);
    rm.send_to_players(&pkt, &players);
    rm.update_slots_info();
}

pub fn handle_change_slot(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(raw_slot) = r.read_d() else {
        return;
    };
    let slot_idx = (raw_slot & 0x0fff_ffff) as i32;
    let Some(p) = sess.player() else {
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let (p_pid, p_slot, p_is_gm) = {
        let g = p.lock();
        (g.player_id, g.slot_id, g.is_gm())
    };
    let mut rm = rm_arc.lock();
    if rm.leader != p_slot && !p_is_gm {
        drop(rm);
        sess.send_packet(&change_slot_ack(0x8000_10a6));
        return;
    }
    let Some((s_pid, s_state)) = rm.get_slot(slot_idx).map(|s| (s.player_id, s.state)) else {
        return;
    };
    if s_pid > 0 && s_pid != p_pid {
        if let Some(target) = sess.mgr.get_account(s_pid) {
            remove_player_locked(Some(&sess.mgr), &mut rm, &target, true, 1);
        }
    } else if s_state == SLOT_STATE_EMPTY {
        rm.slots[slot_idx as usize].state = SLOT_STATE_CLOSE;
    } else if s_state == SLOT_STATE_CLOSE {
        rm.slots[slot_idx as usize].state = SLOT_STATE_EMPTY;
    }
    rm.update_slots_info();
    drop(rm);
    sess.send_packet(&change_slot_ack(0));
}

pub fn handle_change_leader(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(slot_idx) = r.read_d() else {
        return;
    };
    let slot_idx = slot_idx as i32;
    let Some(p) = sess.player() else {
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let (p_slot, p_is_gm) = {
        let g = p.lock();
        (g.slot_id, g.is_gm())
    };
    let mut rm = rm_arc.lock();
    if rm.leader != p_slot && !p_is_gm {
        return;
    }
    let valid_target = rm.get_slot(slot_idx).map(|s| s.player_id != 0).unwrap_or(false);
    if !valid_target {
        return;
    }
    if rm.state >= ROOM_STATE_LOADING {
        handoff_leader_locked(Some(&sess.mgr), &mut rm, slot_idx);
        return;
    }
    rm.set_new_leader(slot_idx, SLOT_STATE_EMPTY, -1, false);
    let players = rm.get_all_players(-1, -1, &[]);
    rm.send_to_players(&err_ack(3616, slot_idx as u32), &players);
    rm.update_slots_info();
}

pub fn handle_request_main(sess: &Arc<GameSession>) {
    let Some(p) = sess.player() else {
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        sess.send_packet(&err_ack(3612, 0x8000_0000));
        return;
    };
    let (p_pid, p_slot, gm) = {
        let g = p.lock();
        (g.player_id, g.slot_id, g.is_gm())
    };
    let mut rm = rm_arc.lock();
    if (rm.state != ROOM_STATE_READY && !gm) || rm.leader == p_slot || rm.get_slot(p_slot).is_none()
    {
        return;
    }
    let all = rm.get_all_players(-1, -1, &[-1]);
    if all.is_empty() {
        return;
    }
    let mut take = |rm: &mut Room| {
        if rm.state >= ROOM_STATE_LOADING {
            handoff_leader_locked(Some(&sess.mgr), rm, p_slot);
            rm.request_room_master.clear();
            return;
        }
        rm.set_new_leader(p_slot, SLOT_STATE_EMPTY, -1, false);
        rm.send_to_players(&err_ack(3616, p_slot as u32), &all);
        rm.update_slots_info();
        rm.request_room_master.clear();
    };
    if gm {
        take(&mut rm);
        return;
    }
    let need = all.len() / 2 + 1;
    if !rm.request_room_master.contains(&p_pid) {
        rm.request_room_master.push(p_pid);
        if rm.request_room_master.len() < need {
            rm.send_to_players(&err_ack(3612, p_slot as u32), &all);
        }
    }
    if rm.request_room_master.len() >= need {
        take(&mut rm);
    }
}

pub fn start_battle_locked(mgr: Option<&Arc<GameManager>>, r: &mut Room, upd_info: bool) {
    if (r.flag & STAGE_FLAG_RANDOM_MAP) != 0 && !r.is_bot_mode() {
        if let Some(ms) = r.map_store() {
            let id = ms.pick_random_map(&r.random_maps, r.rule);
            if id >= 0 && id != r.map_id {
                r.map_id = id;
                r.update_room_info();
            }
        }
    }
    r.state = ROOM_STATE_LOADING;
    r.request_room_master.clear();
    if r.is_bot_mode() {
        r.ingame_ai_level = r.ai_level;
        let lvl = r.ingame_ai_level;
        for s in &mut r.slots {
            s.ai_level = lvl;
        }
    }
    r.start_tick = Utc::now().timestamp_millis() * 10_000 + 621_355_968_000_000_000;
    let now_dt = mgr
        .map(|m| m.cfg.now())
        .unwrap_or_else(|| Utc::now().with_timezone(&Tz::UTC));
    r.start_date = now_num(&now_dt, "yyMMddHHmm");

    let bytes_normal = start_game_ack(r, false);
    let bytes_gm = start_game_ack(r, true);
    let ready_players = r.get_all_players(SLOT_STATE_READY, 0, &[-1]);
    for a in ready_players {
        let (is_bot, slot_id, is_gm, mission_clone) = {
            let g = a.lock();
            (g.is_bot_sim, g.slot_id, g.is_gm(), g.mission.clone())
        };
        if is_bot {
            continue;
        }
        if let Some(s) = r.get_slot_mut(slot_id) {
            s.with_host = true;
            s.state = SLOT_STATE_LOAD;
            s.missions = Some(mission_clone);
        }
        if is_gm {
            r.svc.send(&a, &bytes_gm);
        } else {
            r.svc.send(&a, &bytes_normal);
        }
    }
    if upd_info {
        r.update_slots_info();
    }
    r.update_room_info();
}

pub fn start_countdown_locked(mgr: Option<&Arc<GameManager>>, r: &mut Room) {
    let players = r.get_all_players(-1, -1, &[]);
    r.send_to_players(&countdown_ack(5), &players);

    r.countdown_gen = r.countdown_gen.wrapping_add(1);
    if let Some(mut t) = r.countdown_timer.take() {
        t.stop();
    }
    let cd_gen = r.countdown_gen;
    r.countdown_end = Utc::now().timestamp_millis() + 5250;

    let Some(rm_arc) = r.room_arc() else {
        return;
    };
    let rm_weak = Arc::downgrade(&rm_arc);
    let mgr_weak = mgr.map(Arc::downgrade).unwrap_or_default();
    r.countdown_timer = spawn_room_timer(Duration::from_millis(5250), move || {
        let Some(rm_arc) = rm_weak.upgrade() else {
            return;
        };
        let mgr_arc = mgr_weak.upgrade();
        let mut r = rm_arc.lock();
        if r.countdown_gen != cd_gen || r.state != ROOM_STATE_COUNTDOWN || r.destroyed {
            return;
        }
        r.countdown_timer = None;
        let leader_ready = r
            .get_slot(r.leader)
            .map(|s| s.state == SLOT_STATE_READY)
            .unwrap_or(false);
        if !leader_ready {
            stop_count_down_locked(&mut r, 255, true);
            return;
        }
        let mut enemy_humans = 0;
        let leader_team = r.get_slot(r.leader).map(|s| s.team).unwrap_or(TEAM_FR);
        for x in &r.slots {
            if x.player_id <= 0 || x.id == r.leader || x.spec_gm {
                continue;
            }
            if let Some(a) = r.svc.get_account(x.player_id) {
                if a.lock().is_bot_sim {
                    continue;
                }
            }
            if r.room_type == ROOM_COND_FREE_FOR_ALL || x.team != leader_team {
                enemy_humans += 1;
            }
        }
        if enemy_humans > 0 {
            if r.get_count_players() < 2 || r.get_ready_players() < 2 {
                stop_count_down_locked(&mut r, 254, true);
                return;
            }
            if r.room_type != ROOM_COND_FREE_FOR_ALL
                && (r.get_playing_players(TEAM_FR, SLOT_STATE_READY, 0, -1) == 0
                    || r.get_playing_players(TEAM_CT, SLOT_STATE_READY, 0, -1) == 0)
            {
                stop_count_down_locked(&mut r, 254, true);
                return;
            }
        }
        start_battle_locked(mgr_arc.as_ref(), &mut r, true);
    });
}

pub fn handle_ready_battle(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let mode = r.read_c().unwrap_or(0);
    let Some(p) = sess.player() else {
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let now = sess.mgr.cfg.now();
    let now_utc = now.with_timezone(&Utc);
    let (p_pid, p_slot, p_is_gm, p_missions, too_soon) = {
        let g = p.lock();
        if g.duration_since("readyBattle", now_utc) < 0.7 {
            (0, -1, false, g.mission.clone(), true)
        } else {
            (
                g.player_id,
                g.slot_id,
                g.is_gm(),
                g.mission.clone(),
                false,
            )
        }
    };
    if too_soon {
        return;
    }

    let mut rm = rm_arc.lock();
    if rm.get_leader().is_none() {
        return;
    }
    let room_type = rm.room_type;
    let (s_id, s_team, s_state, has_eq) = {
        let Some(s) = rm.get_slot_mut(p_slot) else {
            return;
        };
        s.spec_gm = s.stealth
            || (mode == 2 && p_is_gm)
            || (room_type == ROOM_COND_ACE && !(0..=1).contains(&s.id));
        (s.id, s.team, s.state, s.equipment.is_some())
    };
    if !has_eq {
        drop(rm);
        sess.send_packet(&ready_battle_ack(0x8000_10ab));
        return;
    }
    let ml: Option<MapMatch> = sess.mgr.maps.get_map_limit(rm.map_id, rm.rule);
    let bot = rm.is_bot_mode();
    let (fr, ct, enemies) = ready_counts_locked(&rm);

    if rm.leader != p_slot {
        let leader_state = rm
            .get_slot(rm.leader)
            .map(|s| s.state)
            .unwrap_or(SLOT_STATE_EMPTY);
        if leader_state >= SLOT_STATE_LOAD && rm.is_preparing() {
            if s_state == SLOT_STATE_NORMAL {
                if ml.as_ref().map(|m| m.limit == 8).unwrap_or(false)
                    && check_4vs4_locked(&mut rm, false, fr, ct)
                {
                    drop(rm);
                    sess.send_packet(&err_ack(3624, 0));
                    return;
                }
                rm.change_slot_state(s_id, SLOT_STATE_LOAD, true);
                rm.slots[s_id as usize].missions = Some(p_missions);
                let new_state = rm.slots[s_id as usize].state;
                let rb_pkt = ready_battle_ack(new_state as u32);
                let sg_pkt = start_game_ack(&rm, p_is_gm);
                let p_snap = p.lock().clone();
                let tr_pkt = start_game_trans_ack(&rm, &rm.slots[s_id as usize], &p_snap);
                let others = rm.get_all_players(SLOT_STATE_READY, 1, &[s_id]);
                rm.send_about_slot(s_id, &tr_pkt, &others);
                drop(rm);
                p.lock().touch("readyBattle", now_utc);
                sess.send_packet(&rb_pkt);
                sess.send_packet(&sg_pkt);
                return;
            }
        } else if s_state == SLOT_STATE_NORMAL {
            rm.change_slot_state(s_id, SLOT_STATE_READY, true);
        } else if s_state == SLOT_STATE_READY {
            rm.change_slot_state(s_id, SLOT_STATE_NORMAL, false);
            let other_team = if rm.leader % 2 == 0 {
                TEAM_CT
            } else {
                TEAM_FR
            };
            if rm.state == ROOM_STATE_COUNTDOWN
                && rm.get_playing_players(other_team, SLOT_STATE_READY, 0, -1) == 0
            {
                let ldr = rm.leader;
                rm.change_slot_state(ldr, SLOT_STATE_NORMAL, false);
                stop_count_down_locked(&mut rm, 254, true);
            }
            rm.update_slots_info();
        }
        drop(rm);
        p.lock().touch("readyBattle", now_utc);
        return;
    }

    // Leader clicked Start/Ready
    if rm.state != ROOM_STATE_READY && rm.state != ROOM_STATE_COUNTDOWN {
        return;
    }
    if ml.as_ref().map(|m| m.limit == 8).unwrap_or(false)
        && check_4vs4_locked(&mut rm, true, fr, ct)
    {
        drop(rm);
        sess.send_packet(&err_ack(3624, 0));
        return;
    }
    let mut human_ready_other = 0;
    let (_, sim_enemies) = sim_bot_ready_counts_locked(&rm, s_team);
    let mut other_team_humans = 0;
    for x in &rm.slots {
        if x.player_id <= 0 || x.id == s_id || x.spec_gm {
            continue;
        }
        if let Some(a) = rm.svc.get_account(x.player_id) {
            if a.lock().is_bot_sim {
                continue;
            }
        }
        if x.state == SLOT_STATE_READY {
            human_ready_other += 1;
        }
        if rm.room_type == ROOM_COND_FREE_FOR_ALL || x.team != s_team {
            other_team_humans += 1;
        }
    }
    let solo_or_same_team = !bot
        && enemies == 0
        && sim_enemies == 0
        && other_team_humans == 0
        && rm.room_type != ROOM_COND_ACE
        && rm.channel.channel_type != 4;

    if (enemies == 0 && (bot || rm.room_type == ROOM_COND_TUTORIAL))
        || (!bot && enemies == 0 && sim_enemies > 0)
        || solo_or_same_team
    {
        rm.change_slot_state(s_id, SLOT_STATE_READY, false);
        start_battle_locked(Some(&sess.mgr), &mut rm, false);
        rm.update_slots_info();
    } else if !bot && enemies > 0 {
        rm.change_slot_state(s_id, SLOT_STATE_READY, false);
        let human_ready_total = human_ready_other + 1;
        if human_ready_total == 2 && rm.room_type != ROOM_COND_ACE {
            start_battle_locked(Some(&sess.mgr), &mut rm, false);
        } else if !rm.this_mode_have_cd() {
            start_battle_locked(Some(&sess.mgr), &mut rm, false);
        } else if rm.state == ROOM_STATE_READY {
            if rm.room_type == ROOM_COND_ACE
                && (rm.slots[0].state != SLOT_STATE_READY || rm.slots[1].state != SLOT_STATE_READY)
            {
                let ldr = rm.leader;
                rm.change_slot_state(ldr, SLOT_STATE_NORMAL, false);
                stop_count_down_locked(&mut rm, 255, true);
                rm.update_slots_info();
                drop(rm);
                sess.send_packet(&ready_battle_ack(0x8000_1009));
                p.lock().touch("readyBattle", now_utc);
                return;
            }
            rm.state = ROOM_STATE_COUNTDOWN;
            rm.update_room_info();
            start_countdown_locked(Some(&sess.mgr), &mut rm);
        } else if rm.state == ROOM_STATE_COUNTDOWN {
            let ldr = rm.leader;
            rm.change_slot_state(ldr, SLOT_STATE_NORMAL, false);
            stop_count_down_locked(&mut rm, 255, true);
        }
        rm.update_slots_info();
    } else if enemies == 0 && !bot {
        drop(rm);
        sess.send_packet(&ready_battle_ack(0x8000_1009));
        p.lock().touch("readyBattle", now_utc);
        return;
    }
    let _ = p_pid;
    drop(rm);
    p.lock().touch("readyBattle", now_utc);
}

pub fn handle_loading_start(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let name_len = r.read_c().unwrap_or(0) as usize;
    let name = r.read_s(name_len).unwrap_or_default();
    let Some(p) = sess.player() else {
        sess.send_packet(&loading_start_ack());
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        sess.send_packet(&loading_start_ack());
        return;
    };
    let (p_slot, p_is_gm) = {
        let g = p.lock();
        (g.slot_id, g.is_gm())
    };
    let mut rm = rm_arc.lock();
    if rm.is_preparing() {
        let s_state = rm.get_slot(p_slot).map(|s| s.state).unwrap_or(0);
        if s_state == SLOT_STATE_LOAD {
            rm.slots[p_slot as usize].pre_load_date = Utc::now().timestamp_millis();
            rm.change_slot_state(p_slot, SLOT_STATE_RENDEZVOUS, true);
            rm.map_name = name;
            if p_slot == rm.leader {
                rm.state = ROOM_STATE_RENDEZVOUS;
                rm.update_room_info();
            }
        }
    }
    let mut equip_pkts = Vec::new();
    for o in &rm.slots {
        if o.id != p_slot
            && (!o.stealth || p_is_gm)
            && o.equipment.is_some()
            && o.player_id > 0
            && rm.svc.get_account(o.player_id).is_some()
        {
            equip_pkts.push(user_equipment_ack(&rm, Some(o)));
        }
    }
    drop(rm);

    sess.send_packet(&loading_start_ack());
    for ep in equip_pkts {
        sess.send_packet(&ep);
    }
}

pub fn handle_get_user_equipment(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(slot_idx) = r.read_c() else {
        return;
    };
    let slot_idx = slot_idx as i32;
    let Some(p) = sess.player() else {
        return;
    };
    let (p_slot, p_is_gm) = {
        let g = p.lock();
        (g.slot_id, g.is_gm())
    };
    if slot_idx == p_slot {
        return;
    }
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let rm = rm_arc.lock();
    let pkt = rm
        .get_slot(slot_idx)
        .filter(|o| !o.stealth || p_is_gm)
        .map(|o| user_equipment_ack(&rm, Some(o)));
    drop(rm);
    if let Some(pkt) = pkt {
        sess.send_packet(&pkt);
    }
}

pub fn sim_bot_skill_for_level(level: i32) -> f64 {
    if (9..=10).contains(&level) {
        level as f64 / 10.0
    } else {
        0.95
    }
}

#[derive(Serialize)]
struct SimBotsJson {
    enemies: i32,
    allies: i32,
    skill: f64,
    roster: Vec<crate::bot_sim::SimBotRosterEntry>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SignalTicketJson {
    t: &'static str,
    ticket: String,
    match_mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    sim_bots: Option<SimBotsJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    match_url: Option<String>,
}

pub fn handle_pre_start_battle(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(map_id) = r.read_c() else { return };
    let Ok(rule) = r.read_c() else { return };
    let Ok(stage) = r.read_c() else { return };
    let Ok(rt) = r.read_c() else { return };

    let Some(p) = sess.player() else {
        info!("[preStart] rejected: player=false");
        sess.send_packet(&pre_start_battle_ack(None, None, "", 0, 0, true));
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        info!("[preStart] rejected: room=false");
        sess.send_packet(&pre_start_battle_ack(None, None, "", 0, 0, true));
        return;
    };
    let now = sess.mgr.cfg.now();
    let (p_pid, p_slot) = {
        let g = p.lock();
        (g.player_id, g.slot_id)
    };

    let mut rm = rm_arc.lock();
    if rm.stage != stage as i32
        || rm.room_type != rt as i32
        || rm.map_id != map_id as i32
        || rm.rule != rule as i32
    {
        info!(
            "[preStart] rejected mismatch room={} slot={} got=({},{},{},{}) want=({},{},{},{})",
            rm.room_id, p_slot, map_id, rule, stage, rt, rm.map_id, rm.rule, rm.stage, rm.room_type
        );
        rm.change_slot_state(p_slot, SLOT_STATE_NORMAL, true);
        drop(rm);
        sess.send_packet(&kick_battle_player_ack(0x8000_100a));
        sess.send_packet(&pre_start_battle_ack(None, None, "", 0, 0, true));
        return;
    }

    let leader_acc = rm.get_leader();
    let is_prep = rm.is_preparing();
    if is_prep
        && rm
            .get_slot(p_slot)
            .map(|s| s.state == SLOT_STATE_READY)
            .unwrap_or(false)
    {
        rm.slots[p_slot as usize].pre_load_date = Utc::now().timestamp_millis();
        rm.change_slot_state(p_slot, SLOT_STATE_RENDEZVOUS, true);
    }

    let slot_state = rm.get_slot(p_slot).map(|s| s.state).unwrap_or(-1);
    if rm.get_slot(p_slot).is_none() || !is_prep || slot_state < SLOT_STATE_LOAD || leader_acc.is_none()
    {
        info!(
            "[preStart] rejected room={} slot={} rmState={} slotState={} hasLeader={}",
            rm.room_id,
            p_slot,
            rm.state,
            slot_state,
            leader_acc.is_some()
        );
        if let Some(s) = rm.get_slot_mut(p_slot) {
            s.stop_timing();
            rm.change_slot_state(p_slot, SLOT_STATE_NORMAL, true);
        }
        drop(rm);
        let p_snap = p.lock().clone();
        sess.send_packet(&kick_battle_player_ack(0x8000_100b));
        sess.send_packet(&give_up_battle_ack(&p_snap, 0));
        sess.send_packet(&pre_start_battle_ack(None, None, "", 0, 0, true));
        return;
    }

    let leader_acc = leader_acc.unwrap();
    let s_team = {
        let s = &mut rm.slots[p_slot as usize];
        s.pre_start_date = Utc::now().timestamp_millis();
        s.team
    };
    if p_slot == rm.leader {
        rm.state = ROOM_STATE_PRE_BATTLE;
        rm.update_room_info();
    }
    rm.change_slot_state(p_slot, SLOT_STATE_PRESTART, true);

    let key = room_key_string(rm.unique_room_id, rm.seed);
    let tok = mint_signal_ticket(
        &sess.mgr.ticket_secret,
        &key,
        p_slot,
        p_pid,
        0,
        now.timestamp_millis(),
    );
    let adv_host = if sess.mgr.cfg.advertise_host.is_empty() {
        "127.0.0.1"
    } else {
        sess.mgr.cfg.advertise_host.as_str()
    };
    let p_snap = p.lock().clone();
    let pre_self = pre_start_battle_ack(
        Some(&p_snap),
        Some(&rm),
        adv_host,
        1,
        sess.mgr.cfg.match_port as i32,
        true,
    );
    let pre_leader = if p_slot != rm.leader {
        Some(pre_start_battle_ack(
            Some(&p_snap),
            Some(&rm),
            adv_host,
            1,
            sess.mgr.cfg.match_port as i32,
            false,
        ))
    } else {
        None
    };

    let sim_bots = if !rm.is_bot_mode() {
        let (ally_bots, enemy_bots, roster) = sim_bot_roster_locked(&rm, s_team);
        if ally_bots + enemy_bots > 0 {
            Some(SimBotsJson {
                enemies: enemy_bots,
                allies: ally_bots,
                skill: sim_bot_skill_for_level(rm.ai_level),
                roster,
            })
        } else {
            None
        }
    } else {
        None
    };
    drop(rm);

    let match_url = std::env::var("PB_MATCH_PUBLIC_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    sess.send_json(&SignalTicketJson {
        t: "signalTicket",
        ticket: tok,
        match_mode: "dedicated",
        sim_bots,
        match_url,
    });
    sess.send_packet(&pre_self);
    if let Some(pl) = pre_leader {
        sess.mgr.send(&leader_acc, &pl);
    }
}

pub fn handle_start_battle(sess: &Arc<GameSession>) {
    let Some(p) = sess.player() else {
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let p_slot = p.lock().slot_id;
    let mut rm = rm_arc.lock();
    if rm.get_leader().is_none() {
        return;
    }
    if !rm.is_preparing() {
        rm.change_slot_state(p_slot, SLOT_STATE_NORMAL, true);
        drop(rm);
        sess.send_packet(&kick_battle_player_ack(0x8000_100b));
        return;
    }
    let s_state = rm.get_slot(p_slot).map(|s| s.state).unwrap_or(-1);
    if s_state != SLOT_STATE_PRESTART {
        if rm.get_slot(p_slot).is_some() {
            rm.change_slot_state(p_slot, SLOT_STATE_NORMAL, true);
        }
        drop(rm);
        let p_snap = p.lock().clone();
        sess.send_packet(&kick_battle_player_ack(0x8000_100b));
        sess.send_packet(&give_up_battle_ack(&p_snap, 0));
        return;
    }
    rm.change_slot_state(p_slot, SLOT_STATE_BATTLE_READY, true);
    rm.slots[p_slot as usize].stop_timing();
    let room_pkt = change_room_info_ack(&mut rm);

    let (mut total, mut fr, mut ctn, mut rdy, mut r_fr, mut r_ct) = (0, 0, 0, 0, 0, 0);
    for x in &rm.slots {
        if x.state < SLOT_STATE_LOAD || x.spec_gm {
            continue;
        }
        total += 1;
        if x.team == TEAM_FR {
            fr += 1;
        } else {
            ctn += 1;
        }
        if x.state >= SLOT_STATE_BATTLE_READY {
            rdy += 1;
            if x.team == TEAM_FR {
                r_fr += 1;
            } else {
                r_ct += 1;
            }
        }
    }
    let l_slot = rm.get_slot(rm.leader);
    let l_ready = l_slot
        .map(|l| l.state >= SLOT_STATE_BATTLE_READY)
        .unwrap_or(false);
    let l_fr = l_slot.map(|l| l.team == TEAM_FR).unwrap_or(false);
    let in_battle = rm.state == ROOM_STATE_BATTLE;
    let bot = rm.is_bot_mode();
    let single_side = ctn == 0 || fr == 0;
    let f2 = l_ready
        && (bot || single_side)
        && (total <= 1 || (l_fr && r_fr > fr / 2) || (!l_fr && r_ct > ctn / 2));
    let f3 = l_ready && r_ct > ctn / 2 && r_fr > fr / 2;
    let f4 = l_ready && rm.room_type == ROOM_COND_FREE_FOR_ALL && rdy >= 2 && total >= 2;
    let f5 = rm.channel.channel_type == 4 && rdy == total;

    if in_battle || f2 || f3 || f4 || f5 {
        execute_spawn_ready_players_locked(Some(&sess.mgr), &mut rm);
    }
    let map_id = rm.map_id;
    drop(rm);

    sess.send_packet(&room_pkt);
    let progressed = complete_mission_battle_sync(sess, map_id, MissionBattleResult::default());
    if progressed {
        let mut rm = rm_arc.lock();
        if let Some(s) = rm.get_slot_mut(p_slot) {
            s.missions_completed = true;
        }
    }
}

pub fn execute_spawn_ready_players_locked(mgr: Option<&Arc<GameManager>>, r: &mut Room) {
    let now_ms = Utc::now().timestamp_millis();
    for s in &mut r.slots {
        if s.state == SLOT_STATE_BATTLE_READY && s.is_playing == 0 && s.player_id > 0 {
            s.is_playing = 1;
            s.start_time = now_ms;
            s.state = SLOT_STATE_BATTLE;
        }
    }
    r.update_slots_info();
    if r.state == ROOM_STATE_PRE_BATTLE {
        r.battle_start = now_ms;
        r.match_start = now_ms;
        r.start_tick = now_ms * 10_000 + 621_355_968_000_000_000;
        if r.spawns_count == 0 {
            r.spawns_count = 1;
        }
        set_game_mode_specific_bars_locked(r);
    }
    let b1 = round_pre_start_ack(r, &[]);
    let b2 = round_start_ack(r);
    let b3 = record_ack(r);
    let all_ready = r.get_all_players(SLOT_STATE_READY, 1, &[-1]);

    for idx in 0..18 {
        let pid = r.slots[idx].player_id;
        let active = r.slots[idx].state == SLOT_STATE_BATTLE && r.slots[idx].is_playing == 1;
        if !active || pid <= 0 {
            continue;
        }
        let Some(p_acc) = r.svc.get_account(pid) else {
            continue;
        };
        r.slots[idx].is_playing = 2;
        r.slots[idx].first_respawn = true;
        r.actors.insert(pid, true);
        let sb_pkt = start_battle_ack(r, &r.slots[idx], &[]);
        let sid = r.slots[idx].id;
        r.send_about_slot(sid, &sb_pkt, &all_ready);
        r.svc.send(&p_acc, &b1);
        r.svc.send(&p_acc, &b2);
        if r.state == ROOM_STATE_BATTLE {
            r.svc.send(&p_acc, &b3);
        }
        let now_tz = mgr
            .map(|m| m.cfg.now())
            .unwrap_or_else(|| Utc::now().with_timezone(&Tz::UTC));
        sync_match_respawn(mgr, r, idx as i32, &p_acc, true, &now_tz);
    }
    if r.state == ROOM_STATE_PRE_BATTLE {
        r.state = ROOM_STATE_BATTLE;
        r.update_room_info();
    }
    r.update_slots_info();
}

pub fn handle_send_ping(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let b = match r.read_b(16) {
        Ok(b) => b,
        Err(_) => {
            let rem = r.remaining();
            let Ok(b) = r.read_b(rem) else {
                return;
            };
            b
        }
    };
    let Some(p) = sess.player() else {
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let p_slot = p.lock().slot_id;
    let mut rm = rm_arc.lock();
    let valid = rm
        .get_slot(p_slot)
        .map(|s| s.state >= SLOT_STATE_BATTLE_READY)
        .unwrap_or(false);
    if !valid {
        return;
    }
    if rm.state == ROOM_STATE_BATTLE && rm.leader >= 0 && (rm.leader as usize) < b.len() {
        rm.ping = b[rm.leader as usize] as i32;
    }
    rm.ping_reports.insert(p_slot, b.clone());
    let pkt = ping_ack(&b);
    let all = rm.get_all_players(SLOT_STATE_READY, 1, &[-1]);
    let mut not_ready = 0;
    for a in &all {
        let sid = a.lock().slot_id;
        let ready = rm
            .get_slot(sid)
            .map(|x| x.state >= SLOT_STATE_BATTLE_READY)
            .unwrap_or(false);
        if ready {
            rm.svc.send(a, &pkt);
        } else {
            not_ready += 1;
        }
    }
    if !all.is_empty() && not_ready == 0 {
        execute_spawn_ready_players_locked(Some(&sess.mgr), &mut rm);
    }
}

pub fn handle_respawn(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let mut f = Vec::with_capacity(16);
    for i in 0..7 {
        let Ok(id) = r.read_d() else { return };
        if r.read_d().is_err() {
            return;
        }
        if i < 5 {
            f.push(id as i32);
        }
    }
    if r.read_d().is_err() || r.read_d().is_err() {
        return;
    }
    for _ in 0..10 {
        let Ok(id) = r.read_d() else { return };
        if r.read_d().is_err() {
            return;
        }
        f.push(id as i32);
    }
    let Ok(wflags) = r.read_h() else { return };
    let Ok(last_id) = r.read_d() else { return };
    if r.read_d().is_err() {
        return;
    }
    f.push(last_id as i32);

    let Some(p) = sess.player() else {
        return;
    };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let mut rm = rm_arc.lock();
    let (p_room_id, p_slot) = {
        let g = p.lock();
        (g.room_id, g.slot_id)
    };
    if p_room_id != Some(rm.unique_room_id)
        || (rm.state != ROOM_STATE_BATTLE && rm.state != ROOM_STATE_PRE_BATTLE)
    {
        return;
    }
    let valid_battle = rm
        .get_slot(p_slot)
        .map(|s| s.state == SLOT_STATE_BATTLE)
        .unwrap_or(false);
    if !valid_battle {
        return;
    }

    let mut eq = validate_respawn_eq(rm.slots[p_slot as usize].equipment.as_ref(), &f);
    let owned: Vec<i32> = {
        let ag = p.lock();
        check_equiped_items(&mut eq, &ag.inventory.items, true);
        ag.inventory
            .items
            .iter()
            .filter(|it| it.count > 0)
            .map(|it| it.id)
            .collect()
    };
    let enforced = enforce_room_weapons(
        [
            eq.weapon_primary,
            eq.weapon_secondary,
            eq.weapon_melee,
            eq.weapon_explosive,
            eq.weapon_special,
        ],
        &owned,
        rm.weapons_flag,
        rm.stage,
    );
    eq.weapon_primary = enforced[0];
    eq.weapon_secondary = enforced[1];
    eq.weapon_melee = enforced[2];
    eq.weapon_explosive = enforced[3];
    eq.weapon_special = enforced[4];

    let (is_first, is_spec_gm) = {
        let s = &mut rm.slots[p_slot as usize];
        s.death_state = DEAD_ALIVE;
        s.kills_on_life = 0;
        s.last_kill_state = 0;
        s.repeat_last_state = false;
        s.spawns_count += 1;
        if (wflags & 8) != 0 {
            s.item_usages.push(eq.weapon_primary);
        }
        if (wflags & 4) != 0 {
            s.item_usages.push(eq.weapon_secondary);
        }
        if (wflags & 2) != 0 {
            s.item_usages.push(eq.weapon_melee);
        }
        if (wflags & 1) != 0 {
            s.item_usages.push(eq.weapon_explosive);
        }
        s.item_usages.extend([
            eq.weapon_special,
            eq.part_head,
            eq.part_face,
            eq.beret_item,
            eq.accessory_id,
        ]);
        s.equipment = Some(eq);
        (s.first_respawn, s.spec_gm)
    };
    rm.spawns_count += 1;

    let pkt = respawn_ack(&mut rm, p_slot);
    if is_spec_gm {
        if is_first {
            sess.send_packet(&pkt);
        }
    } else {
        let list = rm.get_all_players(SLOT_STATE_BATTLE, 0, &[-1]);
        rm.send_to_players(&pkt, &list);
    }
    let now_tz = sess.mgr.cfg.now();
    sync_match_respawn(Some(&sess.mgr), &rm, p_slot, &p, is_first, &now_tz);
    rm.slots[p_slot as usize].first_respawn = false;
}

fn validate_respawn_eq(cur: Option<&PlayerEquipment>, f: &[i32]) -> PlayerEquipment {
    let mut e = cur.cloned().unwrap_or_default();
    e.weapon_primary = f[0];
    e.weapon_secondary = f[1];
    e.weapon_melee = f[2];
    e.weapon_explosive = f[3];
    e.weapon_special = f[4];
    let id = f[5];
    let cls = id / 100_000;
    let side = (id % 100_000) / 1000;
    let sp = id / 1000;
    if cls == 6 {
        if side == 1 || sp == 632 {
            e.chara_red_id = id;
        } else if side == 2 || sp == 664 {
            e.chara_blue_id = id;
        }
    } else if cls == 15 {
        e.dino_item = id;
    }
    e.part_head = f[6];
    e.part_face = f[7];
    e.part_jacket = f[8];
    e.part_pocket = f[9];
    e.part_glove = f[10];
    e.part_belt = f[11];
    e.part_holster = f[12];
    e.part_skin = f[13];
    e.beret_item = f[14];
    e.accessory_id = f[15];
    e
}

pub fn handle_death(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(killing_type) = r.read_c() else { return };
    let Ok(kills_count) = r.read_c() else { return };
    let Ok(killer_idx) = r.read_c() else { return };
    let Ok(weapon) = r.read_d() else { return };
    let Ok(x) = r.read_t() else { return };
    let Ok(y) = r.read_t() else { return };
    let Ok(z) = r.read_t() else { return };
    let Ok(flag) = r.read_c() else { return };
    let Ok(unk) = r.read_c() else { return };

    let mut k = FragInfo {
        killing_type: killing_type as i32,
        kills_count: kills_count as i32,
        killer_idx: killer_idx as i32,
        weapon: weapon as i32,
        x,
        y,
        z,
        flag: flag as i32,
        unk: unk as i32,
        frags: Vec::with_capacity(kills_count as usize),
        score: 0,
    };
    for _ in 0..k.kills_count {
        let Ok(vic) = r.read_c() else { return };
        let Ok(wc) = r.read_c() else { return };
        let Ok(hs) = r.read_c() else { return };
        let Ok(kf) = r.read_h() else { return };
        let Ok(u1) = r.read_c() else { return };
        let Ok(fx) = r.read_t() else { return };
        let Ok(fy) = r.read_t() else { return };
        let Ok(fz) = r.read_t() else { return };
        let Ok(as_slot) = r.read_c() else { return };
        let Ok(unks) = r.read_b(4) else { return };
        k.frags.push(FragEntry {
            victim: vic as i32,
            weapon_class: wc as i32,
            hitspot_info: hs as i32,
            kill_flag: kf as i32,
            unk: u1 as i32,
            x: fx,
            y: fy,
            z: fz,
            assist: as_slot as i32,
            unks,
        });
    }

    let Some(p) = sess.player() else { return };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };

    let mut rm = rm_arc.lock();
    if rm.round_timer.is_some() || rm.state < ROOM_STATE_BATTLE {
        return;
    }
    if !(0..18).contains(&k.killer_idx) {
        return;
    }
    let killer_slot_idx = k.killer_idx as usize;
    let suicide = k.frags.iter().any(|fr| fr.victim == k.killer_idx);
    let mut score = 0;
    let w_cls = k.weapon / 100_000;
    let mut killer_missions = Vec::new();
    let now_ms = Utc::now().timestamp_millis();

    for fr in &mut k.frags {
        if (fr.hitspot_info >> 4) > CHARA_DEATH_MAX {
            fr.hitspot_info = 0x10 | (fr.hitspot_info & 15);
        }
        let dt = fr.hitspot_info >> 4;
        let mut non_suic = k.kills_count;
        if suicide {
            non_suic -= 1;
        }
        if non_suic <= 1 {
            let mut typ = 0;
            if dt == 1 && w_cls == 3 {
                typ = 6;
            } else if dt == 3 {
                typ = 4;
            }
            if typ == 4 || typ == 6 {
                let (chain, single) = if typ == 6 {
                    (KM_CHAIN_SLUGGER, 0)
                } else {
                    (KM_CHAIN_HEADSHOT, KM_HEADSHOT)
                };
                let prev_type = rm.slots[killer_slot_idx].last_kill_state >> 12;
                rm.slots[killer_slot_idx].last_kill_state =
                    (typ << 12) | (rm.slots[killer_slot_idx].kills_on_life + 1);
                if rm.slots[killer_slot_idx].repeat_last_state && prev_type == typ {
                    if (rm.slots[killer_slot_idx].last_kill_state & 0x3fff) > 1 {
                        fr.kill_flag |= chain;
                    } else if single != 0 {
                        fr.kill_flag |= single;
                    }
                } else {
                    if single != 0 {
                        fr.kill_flag |= single;
                    }
                    rm.slots[killer_slot_idx].repeat_last_state = true;
                }
            } else {
                rm.slots[killer_slot_idx].last_kill_state = 0;
                rm.slots[killer_slot_idx].repeat_last_state = false;
            }
        } else if matches!(dt, 2 | 5 | 7 | 8 | 9) || w_cls == 6 {
            fr.kill_flag |= KM_MASS_KILL;
        } else {
            fr.kill_flag |= KM_PIERCING;
        }

        if !(0..18).contains(&fr.victim) {
            continue;
        }
        let v_idx = fr.victim as usize;
        if (rm.slots[v_idx].death_state & DEAD_DEAD) != 0 {
            continue;
        }
        if rm.slots[v_idx].kills_on_life > 3 {
            fr.kill_flag |= KM_CHAIN_STOPPER;
        }
        rm.slots[v_idx].all_deaths += 1;
        if fr.assist != k.killer_idx && (0..18).contains(&fr.assist) {
            rm.slots[fr.assist as usize].all_assists += 1;
        }

        let killer_team = rm.slots[killer_slot_idx].team;
        let victim_team = rm.slots[v_idx].team;
        if rm.room_type != ROOM_COND_FREE_FOR_ALL {
            if killer_team != victim_team {
                score += kill_score(fr.kill_flag);
                rm.slots[killer_slot_idx].all_kills += 1;
                if rm.slots[killer_slot_idx].death_state == DEAD_ALIVE {
                    rm.slots[killer_slot_idx].kills_on_life += 1;
                }
                if victim_team == TEAM_FR {
                    rm.fr_deaths += 1;
                    rm.ct_kills += 1;
                } else {
                    rm.ct_deaths += 1;
                    rm.fr_kills += 1;
                }
                if rm.is_dino_mode("DE") {
                    if killer_team == TEAM_FR {
                        rm.fr_dino += 4;
                    } else {
                        rm.ct_dino += 4;
                    }
                }
            }
        } else {
            rm.slots[killer_slot_idx].all_kills += 1;
            if rm.slots[killer_slot_idx].death_state == DEAD_ALIVE {
                rm.slots[killer_slot_idx].kills_on_life += 1;
            }
        }

        let ks_pid = rm.slots[killer_slot_idx].player_id;
        let vs_pid = rm.slots[v_idx].player_id;
        {
            let v = &mut rm.slots[v_idx];
            v.last_kill_state = 0;
            v.kills_on_life = 0;
            v.pass_sequence = 0;
            v.repeat_last_state = false;
            v.death_state = DEAD_DEAD;
            v.death_at = now_ms;
        }
        rm.actors.insert(ks_pid, true);
        rm.actors.insert(vs_pid, true);
        let is_hs = (fr.kill_flag & (KM_HEADSHOT | KM_CHAIN_HEADSHOT)) != 0;
        if is_hs && (rm.room_type == ROOM_COND_FREE_FOR_ALL || killer_team != victim_team) {
            rm.slots[killer_slot_idx].all_headshots += 1;
        }
        killer_missions.push(MissionKillInfo {
            weapon_id: k.weapon,
            weapon_cls: w_cls,
            headshot: is_hs,
            piercing: (fr.kill_flag & KM_PIERCING) != 0,
            double_kill: false,
            triple_kill: false,
            chain_kills: false,
            victim_slot: fr.victim,
        });
    }

    k.score = score;
    rm.slots[killer_slot_idx].score += score;
    let killer_pid = rm.slots[killer_slot_idx].player_id;
    let map_id = rm.map_id;
    let death_pkt = death_ack(&rm, &k, &rm.slots[killer_slot_idx]);
    let players = rm.get_all_players(SLOT_STATE_BATTLE, 0, &[-1]);
    rm.send_to_players(&death_pkt, &players);

    let killer_sess = sess.mgr.get_session(killer_pid);
    let end_match = should_end_match_locked(&rm);
    let (round_end_match, round_match_winner) = if end_match < 0 {
        check_round_wipe_locked(Some(&sess.mgr), &mut rm)
    } else {
        (false, -1)
    };
    drop(rm);

    if let Some(ks_sess) = killer_sess {
        let mut any_progressed = false;
        for km in killer_missions {
            if complete_mission_kills_sync(&ks_sess, map_id, km) {
                any_progressed = true;
            }
        }
        if any_progressed {
            let mut rm = rm_arc.lock();
            if let Some(s) = rm.get_slot_mut(k.killer_idx) {
                if s.player_id == killer_pid {
                    s.missions_completed = true;
                }
            }
        }
    }
    if end_match >= 0 {
        end_battle_with_winner(Some(&sess.mgr), &rm_arc, end_match);
    } else if round_end_match && round_match_winner >= 0 {
        end_battle_with_winner_opts(Some(&sess.mgr), &rm_arc, round_match_winner, false);
    }
}

fn should_end_match_locked(r: &Room) -> i32 {
    if r.this_mode_have_rounds() {
        return -1;
    }
    let idx = (r.kill_time & 15) as usize;
    let kill_limit = KILLS.get(idx).copied().unwrap_or(60);
    if r.fr_kills >= kill_limit {
        return TEAM_FR;
    }
    if r.ct_kills >= kill_limit {
        return TEAM_CT;
    }
    if r.get_in_battle_time_left() <= 0 {
        return if r.fr_kills >= r.ct_kills {
            TEAM_FR
        } else {
            TEAM_CT
        };
    }
    -1
}

pub fn handle_timer_sync(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Some(p) = sess.player() else { return };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let e1 = r.read_d();
    let _ = r.read_t();
    let e_round = r.read_c();
    let e4 = r.read_c();
    let _ = r.read_c();
    let e6 = r.read_h();
    let p_slot = p.lock().slot_id;

    let mut rm = rm_arc.lock();
    if !rm.is_bot_mode() {
        if let (Ok(ping), Ok(latency)) = (e4, e6) {
            if let Some(s) = rm.get_slot_mut(p_slot) {
                s.ping = ping as i32;
                s.latency = latency as i32;
            }
        }
    }
    let mut end_winner = -1;
    let mut send_round_end_on_match = true;
    if rm.state == ROOM_STATE_BATTLE {
        let (ally_sim, enemy_sim) = sim_bot_counts_locked(&rm, TEAM_FR);
        let is_bot_or_sim = rm.is_bot_mode() || (ally_sim + enemy_sim) > 0;
        let time_out = rm.get_in_battle_time_left() <= 0;
        let leader_end = match e1 {
            Ok(tl) => {
                p_slot == rm.leader
                    && (tl == 0 || tl > 0x8000_0000)
                    && (is_bot_or_sim || rm.get_in_battle_time_left() <= 15)
            }
            Err(_) => false,
        };
        if rm.this_mode_have_rounds() {
            let round_matches = match e_round {
                Ok(rb) => rb as i32 == rm.rounds,
                Err(_) => true,
            };
            if !rm.active_c4
                && rm.round_timer.is_none()
                && !rm.round_ending
                && (time_out || (leader_end && round_matches))
            {
                rm.round_ending = true;
                let mut w = if rm.is_team_swap() && rm.swap_round {
                    TEAM_FR
                } else {
                    TEAM_CT
                };
                if rm.room_type == ROOM_COND_DESTROY {
                    w = if rm.bar1 > rm.bar2 {
                        TEAM_FR
                    } else if rm.bar1 < rm.bar2 {
                        TEAM_CT
                    } else {
                        TEAM_DRAW
                    };
                }
                if w == TEAM_FR {
                    rm.fr_rounds += 1;
                } else if w == TEAM_CT {
                    rm.ct_rounds += 1;
                }
                let (end_match, match_winner) =
                    battle_end_round_locked(Some(&sess.mgr), &mut rm, w, 1);
                if end_match {
                    end_winner = match_winner;
                    send_round_end_on_match = false;
                }
            }
        } else if time_out || leader_end {
            end_winner = if rm.fr_kills > rm.ct_kills {
                TEAM_FR
            } else if rm.ct_kills > rm.fr_kills {
                TEAM_CT
            } else if is_bot_or_sim {
                rm.leader % 2
            } else {
                TEAM_DRAW
            };
        }
    }
    drop(rm);

    if end_winner >= 0 {
        end_battle_with_winner_opts(
            Some(&sess.mgr),
            &rm_arc,
            end_winner,
            send_round_end_on_match,
        );
    }
}

fn is_sim_bot_slot_locked(rm: &Room, s: Option<&SlotModel>) -> bool {
    let Some(s) = s else { return false };
    if s.player_id <= 0 {
        return false;
    }
    rm.svc
        .get_account(s.player_id)
        .map(|a| a.lock().is_bot_sim)
        .unwrap_or(false)
}

fn set_game_mode_specific_bars_locked(rm: &mut Room) {
    if rm.room_type == ROOM_COND_DEFENSE {
        if rm.map_id == 52 {
            rm.bar1 = 6000;
            rm.bar2 = 9000;
        }
        return;
    }
    if rm.room_type != ROOM_COND_DESTROY {
        return;
    }
    match rm.map_id {
        17 => {
            rm.bar1 = 6000;
            rm.bar2 = 6000;
        }
        44 | 51 => {
            rm.bar1 = 12000;
            rm.bar2 = 12000;
        }
        _ => {}
    }
}

pub fn check_round_wipe_locked(mgr: Option<&Arc<GameManager>>, rm: &mut Room) -> (bool, i32) {
    if rm.state != ROOM_STATE_BATTLE || rm.round_ending || rm.round_timer.is_some() {
        return (false, -1);
    }
    let (ally_sim, enemy_sim) = sim_bot_counts_locked(rm, TEAM_FR);
    if rm.is_bot_mode() || ally_sim + enemy_sim > 0 {
        return (false, -1);
    }
    match rm.room_type {
        ROOM_COND_BOMB | ROOM_COND_ANNIHILATION => {
            let mut alive = [0i32; 2];
            for s in &rm.slots {
                if s.state != SLOT_STATE_BATTLE || s.player_id <= 0 || s.spectator || s.spec_gm {
                    continue;
                }
                if (s.death_state & DEAD_DEAD) == 0 && (s.team == TEAM_FR || s.team == TEAM_CT) {
                    alive[s.team as usize] += 1;
                }
            }
            let att = if rm.is_team_swap() && rm.swap_round {
                TEAM_CT
            } else {
                TEAM_FR
            };
            let def = if att == TEAM_CT { TEAM_FR } else { TEAM_CT };
            let winner = if alive[def as usize] == 0 {
                att
            } else if alive[att as usize] == 0 && !rm.active_c4 {
                def
            } else {
                -1
            };
            if winner < 0 {
                return (false, -1);
            }
            rm.round_ending = true;
            if winner == TEAM_FR {
                rm.fr_rounds += 1;
            } else {
                rm.ct_rounds += 1;
            }
            battle_end_round_locked(mgr, rm, winner, 4)
        }
        ROOM_COND_ACE => {
            let out0 = rm
                .get_slot(0)
                .map(|s| s.state != SLOT_STATE_BATTLE || (s.death_state & DEAD_DEAD) != 0)
                .unwrap_or(true);
            let out1 = rm
                .get_slot(1)
                .map(|s| s.state != SLOT_STATE_BATTLE || (s.death_state & DEAD_DEAD) != 0)
                .unwrap_or(true);
            if !out0 && !out1 {
                return (false, -1);
            }
            rm.round_ending = true;
            if out0 && out1 {
                return (true, TEAM_DRAW);
            }
            let winner = if out0 { TEAM_CT } else { TEAM_FR };
            if winner == TEAM_FR {
                rm.fr_rounds += 1;
            } else {
                rm.ct_rounds += 1;
            }
            battle_end_round_locked(mgr, rm, winner, 4)
        }
        _ => (false, -1),
    }
}

fn round_restart_locked(mgr: Option<&Arc<GameManager>>, rm: &mut Room) {
    for s in &mut rm.slots {
        if s.state == SLOT_STATE_BATTLE && s.player_id > 0 {
            s.death_state |= DEAD_USE_CHAT;
            s.spectator = false;
            s.kills_on_life = 0;
            s.last_kill_state = 0;
            s.pass_sequence = 0;
            s.repeat_last_state = false;
            s.damage_bar1 = 0;
            s.damage_bar2 = 0;
        }
    }
    rm.round_timer_gen = rm.round_timer_gen.wrapping_add(1);
    if let Some(mut t) = rm.round_timer.take() {
        t.stop();
    }
    let gen_id = rm.round_timer_gen;
    let delay = Duration::from_millis(rm.round_restart_ms);
    let Some(rm_arc) = rm.room_arc() else {
        return;
    };
    let rm_weak = Arc::downgrade(&rm_arc);
    let mgr_weak = mgr.map(Arc::downgrade).unwrap_or_default();

    rm.round_timer = spawn_room_timer(delay, move || {
        let Some(rm_arc) = rm_weak.upgrade() else {
            return;
        };
        let mgr_arc = mgr_weak.upgrade();
        let mut rm = rm_arc.lock();
        if rm.round_timer_gen != gen_id || rm.destroyed || rm.state != ROOM_STATE_BATTLE {
            return;
        }
        rm.round_timer = None;
        rm.round_ending = false;
        rm.battle_start = Utc::now().timestamp_millis();
        set_game_mode_specific_bars_locked(&mut rm);
        for s in &mut rm.slots {
            if s.player_id > 0 {
                s.death_state |= DEAD_USE_CHAT;
                s.spectator = false;
            }
        }
        let list = rm.get_all_players(SLOT_STATE_BATTLE, 0, &[-1]);
        let pre_pkt = round_pre_start_ack(&rm, &[]);
        rm.send_to_players(&pre_pkt, &list);

        let idx = (rm.kill_time & 15) as usize;
        let swap_at = SWAP_ROUNDS.get(idx).copied().unwrap_or(2);
        if rm.is_team_swap() && !rm.swap_round && rm.fr_rounds + rm.ct_rounds == swap_at {
            rm.swap_round = true;
            if let Some(m) = mgr_arc.as_ref() {
                if let Some(ms) = &m.match_srv {
                    ms.round_sync_direct(rm.unique_room_id, rm.seed, rm.rounds, rm.swap_round);
                }
            }
            rm.round_timer_gen = rm.round_timer_gen.wrapping_add(1);
            let gen2 = rm.round_timer_gen;
            let swap_delay = Duration::from_millis(rm.team_swap_start_ms);
            let rm_weak2 = Arc::downgrade(&rm_arc);
            rm.round_timer = spawn_room_timer(swap_delay, move || {
                let Some(rm_arc2) = rm_weak2.upgrade() else {
                    return;
                };
                let mut rm2 = rm_arc2.lock();
                if rm2.round_timer_gen != gen2 || rm2.destroyed || rm2.state != ROOM_STATE_BATTLE
                {
                    return;
                }
                rm2.round_timer = None;
                let rs_pkt = round_start_ack(&rm2);
                let plist = rm2.get_all_players(SLOT_STATE_BATTLE, 0, &[-1]);
                rm2.send_to_players(&rs_pkt, &plist);
            });
        } else {
            if let Some(m) = mgr_arc.as_ref() {
                if let Some(ms) = &m.match_srv {
                    ms.round_sync_direct(rm.unique_room_id, rm.seed, rm.rounds, rm.swap_round);
                }
            }
            let rs_pkt = round_start_ack(&rm);
            rm.send_to_players(&rs_pkt, &list);
        }
    });
}

fn battle_end_round_locked(
    mgr: Option<&Arc<GameManager>>,
    rm: &mut Room,
    winner: i32,
    motive: i32,
) -> (bool, i32) {
    rm.stop_bomb();
    let pkt = round_end_ack(rm, winner, motive);
    let list = rm.get_all_players(SLOT_STATE_BATTLE, 0, &[-1]);
    rm.send_to_players(&pkt, &list);

    let idx = (rm.kill_time & 15) as usize;
    let lim = ROUNDS.get(idx).copied().unwrap_or(3);
    if rm.fr_rounds < lim && rm.ct_rounds < lim {
        rm.rounds += 1;
        round_restart_locked(mgr, rm);
        return (false, -1);
    }
    (true, winner)
}

pub fn bomb_fire(mgr: Option<&Arc<GameManager>>, rm_arc: &Arc<Mutex<Room>>, gen_id: Option<u64>) {
    let (end_match, match_winner) = {
        let mut rm = rm_arc.lock();
        if let Some(g) = gen_id {
            if rm.bomb_gen != g {
                return;
            }
        }
        if rm.destroyed || rm.state != ROOM_STATE_BATTLE || !rm.active_c4 || rm.round_ending {
            return;
        }
        rm.round_ending = true;
        let winner = if rm.is_team_swap() && rm.swap_round {
            TEAM_CT
        } else {
            TEAM_FR
        };
        if winner == TEAM_CT {
            rm.ct_rounds += 1;
        } else {
            rm.fr_rounds += 1;
        }
        battle_end_round_locked(mgr, &mut rm, winner, 2)
    };
    if end_match {
        end_battle_with_winner_opts(mgr, rm_arc, match_winner, false);
    }
}

pub fn handle_bomb_install(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(slot) = r.read_d() else { return };
    let Ok(zone) = r.read_c() else { return };
    let Ok(flag) = r.read_d() else { return };
    let Ok(x) = r.read_t() else { return };
    let Ok(y) = r.read_t() else { return };
    let Ok(z) = r.read_t() else { return };

    let Some(p) = sess.player() else { return };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let p_slot = p.lock().slot_id;
    let mut rm = rm_arc.lock();
    if rm.state != ROOM_STATE_BATTLE
        || rm.round_timer.is_some()
        || rm.round_ending
        || rm.active_c4
        || !rm.this_mode_have_cd()
    {
        return;
    }
    let slot_i = slot as i32;
    let human_battle = rm
        .get_slot(slot_i)
        .map(|s| s.state == SLOT_STATE_BATTLE)
        .unwrap_or(false);
    let slot_empty_or_sim = rm
        .get_slot(slot_i)
        .map(|s| s.player_id == 0 || is_sim_bot_slot_locked(&rm, Some(s)))
        .unwrap_or(true);
    let bot_proxy = p_slot == rm.leader && (rm.is_bot_mode() || slot_empty_or_sim);
    if !human_battle && !bot_proxy {
        return;
    }

    rm.stop_bomb();
    rm.active_c4 = true;
    rm.bomb_slot = slot_i;
    rm.bomb_site = zone as i32;
    rm.bomb_pos = [x, y, z];
    let fuse_ms = rm.bomb_fuse_ms;
    let sync_ms = rm.bomb_sync_ms;
    rm.bomb_end_at = Utc::now().timestamp_millis() + fuse_ms as i64;

    if let Some(s) = rm.get_slot(slot_i) {
        let s_pid = s.player_id;
        if s_pid > 0 && !is_sim_bot_slot_locked(&rm, Some(s)) {
            rm.slots[slot_i as usize].objects += 1;
            rm.actors.insert(s_pid, true);
        }
    }
    let ack_unk = if flag == 0 { C4_TIME_SEC } else { 0 };
    let pkt = bomb_install_ack(slot_i, zone as i32, ack_unk, x, y, z);
    let list = rm.get_all_players(SLOT_STATE_BATTLE, 0, &[-1]);
    rm.send_to_players(&pkt, &list);

    if rm.room_type != ROOM_COND_TUTORIAL {
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rm.bomb_sync_gen = rm.bomb_sync_gen.wrapping_add(1);
            let sync_gen = rm.bomb_sync_gen;
            let rm_weak = Arc::downgrade(&rm_arc);
            let jh_sync = rt.spawn(async move {
                let mut tk = tokio::time::interval(Duration::from_millis(sync_ms.max(1)));
                tk.tick().await;
                loop {
                    tk.tick().await;
                    let Some(rm_arc) = rm_weak.upgrade() else {
                        return;
                    };
                    let rm = rm_arc.lock();
                    if rm.bomb_sync_gen != sync_gen
                        || !rm.active_c4
                        || rm.destroyed
                        || rm.state != ROOM_STATE_BATTLE
                    {
                        return;
                    }
                    let mut left_ms = rm.bomb_end_at - Utc::now().timestamp_millis();
                    if left_ms < 0 {
                        left_ms = 0;
                    }
                    let mut tenths = ((left_ms + 50) / 100) as i32;
                    if tenths > 0x7fff {
                        tenths = 0x7fff;
                    }
                    let sync_pkt = bomb_install_ack(
                        rm.bomb_slot,
                        rm.bomb_site,
                        0x8000 | tenths,
                        rm.bomb_pos[0],
                        rm.bomb_pos[1],
                        rm.bomb_pos[2],
                    );
                    let plist = rm.get_all_players(SLOT_STATE_BATTLE, 0, &[-1]);
                    rm.send_to_players(&sync_pkt, &plist);
                }
            });
            rm.bomb_sync_task = Some(TimerHandle::new(jh_sync.abort_handle()));

            rm.bomb_gen = rm.bomb_gen.wrapping_add(1);
            let bomb_gen = rm.bomb_gen;
            let rm_weak2 = Arc::downgrade(&rm_arc);
            let mgr_weak = Arc::downgrade(&sess.mgr);
            rm.bomb_timer = spawn_room_timer(Duration::from_millis(fuse_ms), move || {
                let Some(rm_arc) = rm_weak2.upgrade() else {
                    return;
                };
                let mgr_arc = mgr_weak.upgrade();
                bomb_fire(mgr_arc.as_ref(), &rm_arc, Some(bomb_gen));
            });
        }
    }
}

pub fn handle_bomb_uninstall(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(slot) = r.read_d() else { return };
    let slot_i = slot as i32;
    let Some(p) = sess.player() else { return };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let p_slot = p.lock().slot_id;
    let (end_match, match_winner) = {
        let mut rm = rm_arc.lock();
        if rm.state != ROOM_STATE_BATTLE
            || rm.round_timer.is_some()
            || rm.round_ending
            || !rm.active_c4
        {
            return;
        }
        let human_battle = rm
            .get_slot(slot_i)
            .map(|s| s.state == SLOT_STATE_BATTLE)
            .unwrap_or(false);
        let slot_empty_or_sim = rm
            .get_slot(slot_i)
            .map(|s| s.player_id == 0 || is_sim_bot_slot_locked(&rm, Some(s)))
            .unwrap_or(true);
        let bot_proxy = p_slot == rm.leader && (rm.is_bot_mode() || slot_empty_or_sim);
        if !human_battle && !bot_proxy {
            return;
        }
        let list = rm.get_all_players(SLOT_STATE_BATTLE, 0, &[-1]);
        rm.send_to_players(&bomb_uninstall_ack(slot_i), &list);
        if rm.room_type == ROOM_COND_TUTORIAL {
            rm.stop_bomb();
            return;
        }
        if let Some(s) = rm.get_slot(slot_i) {
            let s_pid = s.player_id;
            if s_pid > 0 && !is_sim_bot_slot_locked(&rm, Some(s)) {
                rm.slots[slot_i as usize].objects += 1;
                rm.actors.insert(s_pid, true);
            }
        }
        rm.round_ending = true;
        let winner = if rm.is_team_swap() && rm.swap_round {
            TEAM_FR
        } else {
            TEAM_CT
        };
        if winner == TEAM_FR {
            rm.fr_rounds += 1;
        } else {
            rm.ct_rounds += 1;
        }
        battle_end_round_locked(Some(&sess.mgr), &mut rm, winner, 3)
    };
    if end_match {
        end_battle_with_winner_opts(Some(&sess.mgr), &rm_arc, match_winner, false);
    }
}

pub fn handle_generator_info(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(b1) = r.read_h() else { return };
    let Ok(b2) = r.read_h() else { return };
    let mut dmg = [0i32; 18];
    let mut has_dmg = r.remaining() >= 36;
    if has_dmg {
        for slot_dmg in &mut dmg {
            match r.read_h() {
                Ok(d) => *slot_dmg = d as i32,
                Err(_) => {
                    has_dmg = false;
                    break;
                }
            }
        }
    }
    let Some(p) = sess.player() else { return };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let (end_match, match_winner) = {
        let mut rm = rm_arc.lock();
        if rm.state != ROOM_STATE_BATTLE
            || rm.round_timer.is_some()
            || rm.round_ending
            || (rm.room_type != ROOM_COND_DESTROY && rm.room_type != ROOM_COND_DEFENSE)
        {
            return;
        }
        rm.bar1 = b1 as i32;
        rm.bar2 = b2 as i32;
        if has_dmg {
            for (i, sl) in rm.slots.iter_mut().enumerate() {
                if sl.player_id > 0 && sl.state == SLOT_STATE_BATTLE {
                    sl.damage_bar1 = dmg[i];
                    sl.earned_exp = sl.damage_bar1 / 600;
                }
            }
        }
        let pkt = generator_info_ack(&rm);
        let list = rm.get_all_players(SLOT_STATE_BATTLE, 0, &[-1]);
        rm.send_to_players(&pkt, &list);

        let mut winner = -1;
        if rm.room_type == ROOM_COND_DEFENSE {
            if rm.bar1 == 0 && rm.bar2 == 0 {
                winner = if rm.is_team_swap() && rm.swap_round {
                    TEAM_CT
                } else {
                    TEAM_FR
                };
            }
        } else if rm.bar1 == 0 {
            winner = TEAM_CT;
        } else if rm.bar2 == 0 {
            winner = TEAM_FR;
        }
        if winner >= 0 {
            rm.round_ending = true;
            if winner == TEAM_FR {
                rm.fr_rounds += 1;
            } else {
                rm.ct_rounds += 1;
            }
            battle_end_round_locked(Some(&sess.mgr), &mut rm, winner, 5)
        } else {
            (false, -1)
        }
    };
    if end_match && match_winner >= 0 {
        end_battle_with_winner_opts(Some(&sess.mgr), &rm_arc, match_winner, false);
    }
}

pub fn handle_dev_bomb(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    if !sess.mgr.cfg.dev_ops {
        return;
    }
    let Ok(action) = r.read_c() else { return };
    let Some(p) = sess.player() else { return };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    if action == 1 {
        bomb_fire(Some(&sess.mgr), &rm_arc, None);
        return;
    }
    if action == 2 {
        let (end_match, match_winner) = {
            let mut rm = rm_arc.lock();
            if rm.state != ROOM_STATE_BATTLE
                || rm.room_type != ROOM_COND_BOMB
                || rm.round_timer.is_some()
                || rm.round_ending
            {
                return;
            }
            rm.round_ending = true;
            let winner = if rm.is_team_swap() && rm.swap_round {
                TEAM_FR
            } else {
                TEAM_CT
            };
            if winner == TEAM_FR {
                rm.fr_rounds += 1;
            } else {
                rm.ct_rounds += 1;
            }
            battle_end_round_locked(Some(&sess.mgr), &mut rm, winner, 1)
        };
        if end_match {
            end_battle_with_winner_opts(Some(&sess.mgr), &rm_arc, match_winner, false);
        }
    }
}

pub fn handle_give_up_battle(sess: &Arc<GameSession>) {
    let Some(p) = sess.player() else { return };
    let Some(rm_arc) = room_of(Some(&sess.mgr), &p) else {
        return;
    };
    let p_slot = p.lock().slot_id;
    let (round_end_match, round_match_winner) = {
        let mut rm = rm_arc.lock();
        let Some(s) = rm.get_slot_mut(p_slot) else {
            return;
        };
        let old_state = s.state;
        s.reset_slot();
        s.state = SLOT_STATE_NORMAL;
        rm.run_slot_left_hooks(p_slot);

        let p_snap = p.lock().clone();
        let pkt = give_up_battle_ack(&p_snap, 0);
        let players = rm.get_all_players(-1, -1, &[-1]);
        rm.send_to_players(&pkt, &players);
        if rm.leader == p_slot {
            let next = pick_best_leader_locked(&rm, p_slot);
            if next >= 0 {
                if rm.state >= ROOM_STATE_LOADING {
                    handoff_leader_locked(Some(&sess.mgr), &mut rm, next);
                } else {
                    rm.set_new_leader(next, SLOT_STATE_EMPTY, p_slot, false);
                    rm.send_to_players(&err_ack(3616, next as u32), &players);
                }
            }
        }
        rm.update_slots_info();

        let in_battle = rm.get_playing_players(-1, SLOT_STATE_BATTLE, -1, p_slot);
        let end_battle = old_state >= SLOT_STATE_LOAD && in_battle == 0;
        if end_battle {
            rm.stop_timers();
            rm.state = ROOM_STATE_READY;
            rm.run_battle_end_hooks();
            rm.update_room_info();
        }
        if let Some(ms) = &sess.mgr.match_srv {
            let key = room_key_string(rm.unique_room_id, rm.seed);
            ms.disconnect_slot_direct(&key, p_slot);
            if end_battle {
                ms.end_room_direct(rm.unique_room_id, rm.seed);
            }
        }
        if !end_battle && old_state == SLOT_STATE_BATTLE {
            check_round_wipe_locked(Some(&sess.mgr), &mut rm)
        } else {
            (false, -1)
        }
    };

    if sess.mgr.db.is_some() {
        sess.mgr.db_worker.enqueue(DbJob::DiscountPlayerItems {
            player: p,
            data: Some(Arc::clone(&sess.mgr.data)),
            now: sess.mgr.cfg.now(),
        });
    }
    if round_end_match && round_match_winner >= 0 {
        end_battle_with_winner_opts(Some(&sess.mgr), &rm_arc, round_match_winner, false);
    }
}

pub fn remove_player(
    mgr: Option<&Arc<GameManager>>,
    rm_arc: &Arc<Mutex<Room>>,
    p: &AccountHandle,
    warn_all: bool,
    motive: i32,
) {
    let mut rm = rm_arc.lock();
    remove_player_locked(mgr, &mut rm, p, warn_all, motive);
}

pub fn remove_player_locked(
    mgr: Option<&Arc<GameManager>>,
    rm: &mut Room,
    p: &AccountHandle,
    warn_all: bool,
    motive: i32,
) {
    let (p_pid, slot_id) = {
        let mut ag = p.lock();
        let slot_id = ag.slot_id;
        let pid = ag.player_id;
        ag.room_id = None;
        ag.slot_id = -1;
        ag.status.room_id = 255;
        (pid, slot_id)
    };
    if let Some(s) = rm.get_slot_mut(slot_id) {
        s.reset_slot();
        s.player_id = 0;
        s.equipment = None;
        s.state = SLOT_STATE_EMPTY;
        s.stealth = false;
        s.spec_gm = false;
    }
    if let Some(m) = mgr {
        m.clear_player_room(p_pid);
    }
    rm.svc.update_status(p);

    if rm.leader == slot_id {
        let next = pick_best_leader_locked(rm, slot_id);
        if next >= 0 {
            rm.set_new_leader(next, SLOT_STATE_EMPTY, slot_id, false);
            let list = rm.get_all_players(-1, -1, &[-1]);
            rm.send_to_players(&err_ack(3616, next as u32), &list);
            if let Some(m) = mgr {
                if let Some(ms) = &m.match_srv {
                    ms.set_leader_slot_direct(rm.unique_room_id, rm.seed, next);
                }
            }
        }
    }
    rm.run_slot_left_hooks(slot_id);
    if let Some(m) = mgr {
        if let Some(ms) = &m.match_srv {
            let key = room_key_string(rm.unique_room_id, rm.seed);
            if motive == 0 {
                ms.disconnect_slot_direct(&key, slot_id);
            } else {
                ms.kick_slot_direct(&key, slot_id);
            }
        }
    }

    if warn_all {
        rm.svc.send(p, &kick_battle_player_ack(motive as u32));
    }
    let remaining = rm.get_all_players(-1, -1, &[-1]);
    if remaining.is_empty() {
        rm.stop_timers();
        rm.destroyed = true;
        if let Some(m) = mgr {
            if let Some(ms) = &m.match_srv {
                ms.end_room_direct(rm.unique_room_id, rm.seed);
            }
        }
        rm.channel.remove_room(rm.room_id);
    } else {
        rm.update_slots_info();
        rm.update_room_info();
        if rm.state == ROOM_STATE_BATTLE {
            let (end_match, match_winner) = check_round_wipe_locked(mgr, rm);
            if end_match && match_winner >= 0 {
                if let (Ok(rt), Some(rm_arc)) =
                    (tokio::runtime::Handle::try_current(), rm.room_arc())
                {
                    let mgr_cl = mgr.cloned();
                    rt.spawn(async move {
                        end_battle_with_winner_opts(
                            mgr_cl.as_ref(),
                            &rm_arc,
                            match_winner,
                            false,
                        );
                    });
                }
            }
        }
    }
    rm.channel.add_to_lobby(p);
    if let Some(m) = mgr {
        m.broadcast_lobby(&rm.channel, &room_info_add_ack(rm));
    }
}

pub fn end_battle_forced(mgr: Option<&Arc<GameManager>>, rm_arc: &Arc<Mutex<Room>>) {
    end_battle_with_winner(mgr, rm_arc, TEAM_FR);
}

pub fn end_battle_with_winner(
    mgr: Option<&Arc<GameManager>>,
    rm_arc: &Arc<Mutex<Room>>,
    winner: i32,
) {
    end_battle_with_winner_opts(mgr, rm_arc, winner, true);
}

struct PostMatchSync {
    acc: AccountHandle,
    rank_pkts: Vec<Vec<u8>>,
    inv_pkt: Option<Vec<u8>>,
    basic_pkt: Vec<u8>,
    wallet_pkt: Vec<u8>,
}

struct PostMatchClientWork {
    pid: i64,
    slot_copy: BattleSlotSummary,
    win: bool,
    exp_gain: i32,
}

struct PostMatchStatWrite {
    table: &'static str,
    owner_id: i64,
    vals: Vec<SqlParam>,
}

struct PostMatchAccWrite {
    owner_id: i64,
    exp: i32,
    gold: i32,
    rank: i32,
    rank_up: i64,
}

pub fn end_battle_with_winner_opts(
    mgr: Option<&Arc<GameManager>>,
    rm_arc: &Arc<Mutex<Room>>,
    winner: i32,
    send_round_end: bool,
) {
    let mut stat_writes: Vec<PostMatchStatWrite> = Vec::new();
    let mut acc_writes: Vec<PostMatchAccWrite> = Vec::new();
    let mut post_work: Vec<PostMatchClientWork> = Vec::new();
    let mut public_clan_exp: HashMap<i32, i32> = HashMap::new();
    let mut public_clan_members: HashMap<i32, Vec<AccountHandle>> = HashMap::new();
    let map_id;

    {
        let mut rm = rm_arc.lock();
        if rm.state < ROOM_STATE_BATTLE {
            return;
        }
        rm.stop_timers();
        rm.state = ROOM_STATE_BATTLE_END;
        map_id = rm.map_id;
        if rm.clan_match.is_some() {
            if let Some(m) = mgr {
                crate::clan_war_handlers::apply_clan_match_result_locked(m, &mut rm, winner);
            }
        }
        let players = rm.get_all_players(SLOT_STATE_READY, 1, &[-1]);
        let bot = rm.is_bot_mode();
        let slot_flag = rm.get_slots_flag(true, false);
        let mut result_buf = [0u8; 378];
        let mut was_battle: HashMap<i64, bool> = HashMap::with_capacity(players.len());
        let mut syncs: Vec<PostMatchSync> = Vec::new();
        let now = mgr
            .map(|m| m.cfg.now())
            .unwrap_or_else(|| Utc::now().with_timezone(&Tz::UTC));
        let has_db = mgr.map(|m| m.db.is_some()).unwrap_or(false);

        for a in &players {
            let (pid, slot_id, is_bot_sim, cafe_pc) = {
                let g = a.lock();
                (g.player_id, g.slot_id, g.is_bot_sim, g.cafe_pc)
            };
            if is_bot_sim {
                continue;
            }
            let Some(s) = rm.get_slot_mut(slot_id) else {
                continue;
            };
            if s.state == SLOT_STATE_BATTLE {
                was_battle.insert(pid, true);
            }
            s.stop_timing();
            let base_exp = 150 + s.all_kills * 20 + s.earned_exp;
            let mut base_gold = 200 + s.all_kills * 25;
            if s.team == winner {
                // Keep exact base_exp (+100) and base_gold (+150)
                base_gold += 150;
            }
            let base_exp = if s.team == winner {
                base_exp + 100
            } else {
                base_exp
            };
            let exp_gain = base_exp * MATCH_EXP_MULTIPLIER;
            s.earned_exp = exp_gain;
            let mut gp_gain = base_gold * MATCH_GOLD_MULTIPLIER;
            if cafe_pc == 1 {
                gp_gain += 200;
            } else if cafe_pc >= 2 {
                gp_gain += 500;
            }
            let (_, gp_boost_pct) = {
                let ag = a.lock();
                compute_match_boost_pct(&ag, &now)
            };
            if gp_boost_pct > 0 {
                gp_gain += gp_gain * gp_boost_pct / 100;
            }
            if (0..18).contains(&s.id) {
                let disp_exp = (exp_gain.min(65_535).max(0)) as u16;
                let disp_gold = (gp_gain.min(65_535).max(0)) as u16;
                let off = s.id as usize * 2;
                result_buf[off..off + 2].copy_from_slice(&disp_exp.to_le_bytes());
                result_buf[36 + off..36 + off + 2].copy_from_slice(&disp_gold.to_le_bytes());
            }

            let s_team = s.team;
            let s_kills = s.all_kills;
            let s_deaths = s.all_deaths;
            let s_hs = s.all_headshots;
            let s_assists = s.all_assists;
            let slot_copy = s.battle_summary();

            let (r_pkts, r_items, inv_pkt, basic_pkt, wallet_pkt, clan_id) = {
                let mut ag = a.lock();
                ag.exp = (ag.exp + exp_gain).min(2_000_000_000);
                ag.gold += gp_gain;
                if was_battle.get(&pid).copied().unwrap_or(false) {
                    for kind in [StatKind::Basic, StatKind::Season] {
                        if ag.statistic.by_kind(kind).is_empty() {
                            ag.statistic.set_by_kind(kind, new_stat(kind));
                        }
                        let st = ag.statistic.by_kind_mut(kind);
                        *st.entry("matches".to_string()).or_insert(0) += 1;
                        *st.entry("totalMatchesCount".to_string()).or_insert(0) += 1;
                        if winner == TEAM_DRAW {
                            *st.entry("matchDraws".to_string()).or_insert(0) += 1;
                        } else if s_team == winner {
                            *st.entry("matchWins".to_string()).or_insert(0) += 1;
                        } else {
                            *st.entry("matchLoses".to_string()).or_insert(0) += 1;
                        }
                        *st.entry("killsCount".to_string()).or_insert(0) += s_kills;
                        *st.entry("totalKillsCount".to_string()).or_insert(0) += s_kills;
                        *st.entry("deathsCount".to_string()).or_insert(0) += s_deaths;
                        *st.entry("headshotsCount".to_string()).or_insert(0) += s_hs;
                        *st.entry("assistsCount".to_string()).or_insert(0) += s_assists;
                        if has_db {
                            stat_writes.push(PostMatchStatWrite {
                                table: stat_table(kind),
                                owner_id: pid,
                                vals: vec![
                                    SqlParam::I32(st.get("matches").copied().unwrap_or(0)),
                                    SqlParam::I32(
                                        st.get("totalMatchesCount").copied().unwrap_or(0),
                                    ),
                                    SqlParam::I32(st.get("matchWins").copied().unwrap_or(0)),
                                    SqlParam::I32(st.get("matchLoses").copied().unwrap_or(0)),
                                    SqlParam::I32(st.get("matchDraws").copied().unwrap_or(0)),
                                    SqlParam::I32(st.get("killsCount").copied().unwrap_or(0)),
                                    SqlParam::I32(st.get("totalKillsCount").copied().unwrap_or(0)),
                                    SqlParam::I32(st.get("deathsCount").copied().unwrap_or(0)),
                                    SqlParam::I32(st.get("headshotsCount").copied().unwrap_or(0)),
                                    SqlParam::I32(st.get("assistsCount").copied().unwrap_or(0)),
                                ],
                            });
                        }
                    }
                }
                let (r_pkts, r_items, _) = if let Some(m) = mgr {
                    apply_rank_ups_sync(m, &mut ag, &now)
                } else {
                    (Vec::new(), Vec::new(), false)
                };
                if has_db {
                    acc_writes.push(PostMatchAccWrite {
                        owner_id: pid,
                        exp: ag.exp,
                        gold: ag.gold,
                        rank: ag.rank,
                        rank_up: ag.last_rank_up_date as i64,
                    });
                }
                let inv_pkt = if !r_items.is_empty() {
                    Some(inventory_get_info_ack(0, &ag, &r_items))
                } else {
                    None
                };
                let basic_pkt = my_info_basic_ack(&ag, &ag.clan);
                let wallet_pkt = point_cash_ack(0, ag.cash, ag.gold, ag.tags);
                (r_pkts, r_items, inv_pkt, basic_pkt, wallet_pkt, ag.clan_id)
            };
            let _ = r_items;

            if was_battle.get(&pid).copied().unwrap_or(false) {
                if rm.clan_match.is_none() && clan_id > 0 {
                    let clan_exp_gain = (base_exp * 5).max(500);
                    *public_clan_exp.entry(clan_id).or_insert(0) += clan_exp_gain;
                    public_clan_members
                        .entry(clan_id)
                        .or_default()
                        .push(Arc::clone(a));
                }
                post_work.push(PostMatchClientWork {
                    pid,
                    slot_copy,
                    win: s_team == winner,
                    exp_gain,
                });
            }
            syncs.push(PostMatchSync {
                acc: Arc::clone(a),
                rank_pkts: r_pkts,
                inv_pkt,
                basic_pkt,
                wallet_pkt,
            });
        }

        let round_end_pkt = round_end_ack(&mut rm, winner, 1);
        for a in &players {
            let (pid, is_bot_sim, a_snap) = {
                let g = a.lock();
                (g.player_id, g.is_bot_sim, g.clone())
            };
            if is_bot_sim {
                continue;
            }
            if send_round_end && was_battle.get(&pid).copied().unwrap_or(false) {
                rm.svc.send(a, &round_end_pkt);
            }
            let eb_pkt = end_battle_ack(&a_snap, &rm, winner, slot_flag, 0, bot, &result_buf);
            rm.svc.send(a, &eb_pkt);
        }
        for sy in syncs {
            for pkt in &sy.rank_pkts {
                rm.svc.send(&sy.acc, pkt);
            }
            if let Some(ip) = &sy.inv_pkt {
                rm.svc.send(&sy.acc, ip);
            }
            rm.svc.send(&sy.acc, &sy.basic_pkt);
            rm.svc.send(&sy.acc, &sy.wallet_pkt);
        }
        for a in &players {
            let slot_id = a.lock().slot_id;
            if let Some(s) = rm.get_slot_mut(slot_id) {
                s.reset_slot();
                s.state = SLOT_STATE_NORMAL;
            }
        }
        rm.state = ROOM_STATE_READY;
        rm.fr_kills = 0;
        rm.ct_kills = 0;
        rm.fr_deaths = 0;
        rm.ct_deaths = 0;
        rm.fr_rounds = 0;
        rm.ct_rounds = 0;
        rm.rounds = 1;
        rm.swap_round = false;
        rm.round_ending = false;
        rm.update_slots_info();
        rm.update_room_info();
        rm.run_battle_end_hooks();
        if let Some(m) = mgr {
            if let Some(ms) = &m.match_srv {
                ms.end_room_direct(rm.unique_room_id, rm.seed);
            }
        }
    }

    if let Some(m) = mgr {
        if m.db.is_some() {
            let stat_cols = vec![
                "matches",
                "total_matches",
                "match_wins",
                "match_loses",
                "match_draws",
                "kills_count",
                "total_kills",
                "deaths_count",
                "headshots_count",
                "assists_count",
            ];
            for sw in stat_writes {
                m.db_worker.update_db(
                    sw.table,
                    "owner_id",
                    SqlParam::I64(sw.owner_id),
                    stat_cols.clone(),
                    sw.vals,
                );
            }
            let acc_cols = vec!["experience", "gold", "rank", "last_rank_update"];
            for aw in acc_writes {
                m.db_worker.update_db(
                    "accounts",
                    "player_id",
                    SqlParam::I64(aw.owner_id),
                    acc_cols.clone(),
                    vec![
                        SqlParam::I32(aw.exp),
                        SqlParam::I32(aw.gold),
                        SqlParam::I32(aw.rank),
                        SqlParam::I64(aw.rank_up),
                    ],
                );
            }
            for (cid, add_exp) in public_clan_exp {
                if add_exp <= 0 {
                    continue;
                }
                let members = public_clan_members.remove(&cid).unwrap_or_default();
                m.db_worker.enqueue(DbJob::PostMatchClanExp {
                    clan_id: cid,
                    add_exp,
                    clan_rank_need: Arc::clone(&m.clan_rank_need),
                    members,
                });
            }
        }
        for pw in &post_work {
            if let Some(cl) = m.get_session(pw.pid) {
                let progressed = complete_mission_battle_sync(
                    &cl,
                    map_id,
                    MissionBattleResult {
                        win: pw.win,
                        kills: pw.slot_copy.all_kills,
                        deaths: pw.slot_copy.all_deaths,
                        headshots: pw.slot_copy.all_headshots,
                        ..Default::default()
                    },
                );
                let completed = pw.slot_copy.missions_completed || progressed;
                let has_usages = !pw.slot_copy.item_usages.is_empty();
                let exp_gain = pw.exp_gain;
                let m_arc = Arc::clone(m);
                let rm_c = Arc::clone(rm_arc);
                if let Ok(rt) = tokio::runtime::Handle::try_current() {
                    rt.spawn(async move {
                        finish_missions_with_flag(&m_arc, &cl, completed, Some(&rm_c)).await;
                        update_season_pass(&m_arc, &cl, exp_gain).await;
                        discount_battle_items_with_flag(&m_arc, &cl, has_usages, Some(&rm_c)).await;
                    });
                }
            }
        }
    }
}

fn has_active_inventory_item(p: &AccountHandle, item_id: i32, now: &DateTime<Tz>) -> bool {
    let expiry_cutoff = now_num64(now, "yyMMddHHmm");
    let guard = p.lock();
    for it in &guard.inventory.items {
        if it.id != item_id || it.count == 0 {
            continue;
        }
        match it.equip {
            ITEM_EQUIP_PERMANENT | ITEM_EQUIP_CAFE_PC => return true,
            ITEM_EQUIP_TEMPORARY => {
                if (it.count as i64) > expiry_cutoff {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

pub fn sync_match_respawn(
    mgr: Option<&Arc<GameManager>>,
    r: &Room,
    slot_idx: i32,
    p: &AccountHandle,
    is_first: bool,
    now: &DateTime<Tz>,
) {
    let Some(m) = mgr else { return };
    let Some(ms) = &m.match_srv else { return };
    let Some(s) = r.get_slot(slot_idx) else {
        return;
    };
    let (p_pid, p_access, p_eq) = {
        let g = p.lock();
        (g.player_id, g.access, g.equipment.clone())
    };
    let eq = s.equipment.clone().unwrap_or(p_eq);
    let cid = if s.team == TEAM_CT {
        eq.chara_blue_id
    } else {
        eq.chara_red_id
    };
    let pid = (p_pid & 0xff) as i32;
    let leader = r.leader;
    let barefist = r.stage == KNUCKLE_STAGE;
    let start_tick = if r.battle_start <= 0 {
        Utc::now().timestamp_millis()
    } else {
        r.battle_start
    };
    let sync_type = if is_first { 0 } else { 2 };
    let round = if r.rounds <= 0 { 1 } else { r.rounds };
    let c4_speed_kit = has_active_inventory_item(p, 1600034, now);

    let input = RespawnSyncIn {
        unique_room_id: r.unique_room_id,
        room_seed: r.seed,
        start_tick,
        sync_type,
        round,
        slot: s.id,
        respawn_count: s.spawns_count & 0xff,
        account_id: Some(pid),
        player_id: p_pid,
        is_gm: p_access >= ACCESS_MODERATOR,
        chara_id: Some(cid),
        hp_bonus: 0,
        accessory: eq.accessory_id,
        barefist_only: Some(barefist),
        c4_speed_kit,
        leader_slot: Some(leader),
        weapons: Some(WeaponsLoadout {
            primary: eq.weapon_primary,
            secondary: eq.weapon_secondary,
            melee: eq.weapon_melee,
            explosive: eq.weapon_explosive,
            special: eq.weapon_special,
        }),
    };
    ms.respawn_sync_direct(input);
}

#[allow(dead_code)]
fn _ensure_slot_type(_: &SlotModel, _: &Account) {}
