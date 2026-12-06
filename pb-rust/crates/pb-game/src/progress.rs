use crate::game_server::{GameManager, GameSession};
use crate::item_handlers::{create_item_model, create_item_model_mem, debit_or_credit_money};
use crate::packets::{inventory_get_info_ack, medal_info_ack, my_info_basic_ack};
use crate::room_model::Room;
use chrono::{Datelike, Offset, TimeZone, Timelike};
use parking_lot::Mutex;
use pb_auth::point_cash_ack;
use pb_proto_pb::packet::Writer;
use pb_shared::{
    config_now, discount_player_items, now_num, parse_tz, rank_items, try_create_item, update1,
    update_db, update_player_mission_slot_progress, Account, DataStore, ItemsModel, MissionSlot,
    SqlParam, MISSION_SLOTS,
};
use std::sync::Arc;

pub const MT_NONE: i32 = 0;
pub const MT_BOMBS: i32 = 1;
pub const MT_DEFUSE: i32 = 2;
pub const MT_ENTER: i32 = 12;
pub const MT_WIN: i32 = 13;
pub const MT_DEFEAT: i32 = 14;
pub const MT_KILL: i32 = 15;
pub const MT_DEATH: i32 = 16;
pub const MT_KILL_HEADSHOT: i32 = 27;
pub const MT_PIERCING: i32 = 28;
pub const MT_DOUBLE_KILL: i32 = 29;
pub const MT_TRIPLE_KILL: i32 = 30;
pub const MT_CHAIN_KILLS: i32 = 31;
pub const MT_KILL_WEAPON_CLASS: i32 = 40;
pub const MT_KILL_WEAPON: i32 = 41;
pub const MT_SPECIAL_WEAPON: i32 = 42;
pub const MT_HIT: i32 = 50;
pub const MT_DAMAGE: i32 = 51;
pub const MT_PLAYTIME: i32 = 52;

#[derive(Debug, Clone, Default)]
pub struct MissionKillInfo {
    pub weapon_id: i32,
    pub weapon_cls: i32,
    pub headshot: bool,
    pub piercing: bool,
    pub double_kill: bool,
    pub triple_kill: bool,
    pub chain_kills: bool,
    pub victim_slot: i32,
}

#[derive(Debug, Clone, Default)]
pub struct MissionBattleResult {
    pub win: bool,
    pub kills: i32,
    pub deaths: i32,
    pub headshots: i32,
    pub bomb_plant: i32,
    pub bomb_defuse: i32,
    pub damage: i32,
    pub hits: i32,
}

pub(crate) fn tz_name_for_offset(off_secs: i32) -> &'static str {
    match off_secs {
        0 => "UTC",
        25_200 => "Asia/Jakarta",
        28_800 => "Asia/Makassar",
        32_400 => "Asia/Jayapura",
        19_800 => "Asia/Kolkata",
        23_400 => "Asia/Yangon",
        20_700 => "Asia/Kathmandu",
        34_200 => "Australia/Adelaide",
        12_600 => "Asia/Tehran",
        16_200 => "Asia/Kabul",
        -12_600 => "America/St_Johns",
        _ if off_secs % 3600 == 0 => match off_secs / 3600 {
            -12 => "Etc/GMT+12",
            -11 => "Etc/GMT+11",
            -10 => "Etc/GMT+10",
            -9 => "Etc/GMT+9",
            -8 => "Etc/GMT+8",
            -7 => "Etc/GMT+7",
            -6 => "Etc/GMT+6",
            -5 => "Etc/GMT+5",
            -4 => "Etc/GMT+4",
            -3 => "Etc/GMT+3",
            -2 => "Etc/GMT+2",
            -1 => "Etc/GMT+1",
            1 => "Etc/GMT-1",
            2 => "Etc/GMT-2",
            3 => "Etc/GMT-3",
            4 => "Etc/GMT-4",
            5 => "Etc/GMT-5",
            6 => "Etc/GMT-6",
            7 => "Etc/GMT-7",
            8 => "Etc/GMT-8",
            9 => "Etc/GMT-9",
            10 => "Etc/GMT-10",
            11 => "Etc/GMT-11",
            12 => "Etc/GMT-12",
            13 => "Etc/GMT-13",
            14 => "Etc/GMT-14",
            _ => "UTC",
        },
        _ => "UTC",
    }
}

pub fn mission_progress_ack(card_set_id: i32, array_idx: i32, progress: u8) -> Vec<u8> {
    let mut w = Writer::new(16);
    w.write_h(2359)
        .write_c(card_set_id as u8)
        .write_c(array_idx as u8)
        .write_c(progress);
    w.into_bytes()
}

pub fn rank_up_ack(rank: i32, prev_rank: i32, gold_up: i32) -> Vec<u8> {
    let mut w = Writer::new(24);
    w.write_h(2343)
        .write_d(rank as u32)
        .write_d(prev_rank as u32)
        .write_d(gold_up as u32)
        .zeros(6);
    w.into_bytes()
}

pub fn complete_mission_kills_locked(
    data: &DataStore,
    p: &mut Account,
    map_id: i32,
    info: &MissionKillInfo,
) -> Vec<Vec<u8>> {
    let mut pkts = Vec::new();
    let slot = p.mission.current_mut();
    if slot.is_empty() {
        return pkts;
    }
    let cards = data.get_mission_cards(slot.card_set_id, slot.current_card);
    if cards.is_empty() {
        return pkts;
    }
    for mc in cards {
        if mc.array_idx < 0 || (mc.array_idx as usize) >= slot.progress.len() {
            continue;
        }
        let idx = mc.array_idx as usize;
        if i32::from(slot.progress[idx]) >= mc.mission_limit {
            continue;
        }
        let matched = match mc.mission_type {
            MT_KILL => true,
            MT_KILL_WEAPON_CLASS => mc.weapon_req == 0 || mc.weapon_req == info.weapon_cls,
            MT_KILL_WEAPON => mc.weapon_req_id == 0 || mc.weapon_req_id == info.weapon_id,
            MT_KILL_HEADSHOT => {
                info.headshot && (mc.weapon_req == 0 || mc.weapon_req == info.weapon_cls)
            }
            MT_PIERCING => info.piercing,
            MT_DOUBLE_KILL => info.double_kill,
            MT_TRIPLE_KILL => info.triple_kill,
            MT_CHAIN_KILLS => info.chain_kills,
            MT_SPECIAL_WEAPON => {
                info.weapon_id == mc.weapon_req_id
                    || (mc.weapon_req != 0 && mc.weapon_req == info.weapon_cls)
            }
            _ => false,
        };
        if !matched {
            continue;
        }
        if mc.map_id > 0 && map_id > 0 && map_id != mc.map_id {
            continue;
        }
        slot.progress[idx] = slot.progress[idx].saturating_add(1);
        pkts.push(mission_progress_ack(
            slot.card_set_id,
            mc.array_idx,
            slot.progress[idx],
        ));
    }
    pkts
}

pub async fn complete_mission_kills(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    rm: Option<&Arc<Mutex<Room>>>,
    info: MissionKillInfo,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let map_id = rm.map(|r| r.lock().map_id).unwrap_or(0);
    let (pkts, slot_id) = {
        let mut p = acc_arc.lock();
        let pkts = complete_mission_kills_locked(&mgr.data, &mut p, map_id, &info);
        (pkts, p.slot_id)
    };
    if !pkts.is_empty() {
        if let Some(r) = rm {
            if slot_id >= 0 {
                let mut g = r.lock();
                if let Some(slot) = g.slots.get_mut(slot_id as usize) {
                    slot.missions_completed = true;
                }
            }
        }
        for pkt in pkts {
            sess.send_packet(&pkt);
        }
    }
}

pub fn complete_mission_kills_sync(
    sess: &Arc<GameSession>,
    map_id: i32,
    info: MissionKillInfo,
) -> bool {
    let Some(acc_arc) = sess.player() else {
        return false;
    };
    let pkts = {
        let mut p = acc_arc.lock();
        complete_mission_kills_locked(&sess.mgr.data, &mut p, map_id, &info)
    };
    let progressed = !pkts.is_empty();
    for pkt in pkts {
        sess.send_packet(&pkt);
    }
    progressed
}

pub fn complete_mission_battle_locked(
    data: &DataStore,
    p: &mut Account,
    map_id: i32,
    res: &MissionBattleResult,
) -> Vec<Vec<u8>> {
    let mut pkts = Vec::new();
    let slot = p.mission.current_mut();
    if slot.is_empty() {
        return pkts;
    }
    let cards = data.get_mission_cards(slot.card_set_id, slot.current_card);
    for mc in cards {
        if mc.array_idx < 0 || (mc.array_idx as usize) >= slot.progress.len() {
            continue;
        }
        let idx = mc.array_idx as usize;
        if i32::from(slot.progress[idx]) >= mc.mission_limit {
            continue;
        }
        if mc.map_id > 0 && map_id > 0 && map_id != mc.map_id {
            continue;
        }
        let add = match mc.mission_type {
            MT_DEATH => res.deaths,
            MT_WIN => i32::from(res.win),
            MT_ENTER => 1,
            MT_BOMBS => res.bomb_plant,
            MT_DEFUSE => res.bomb_defuse,
            MT_HIT => res.hits,
            MT_DAMAGE => res.damage,
            _ => 0,
        };
        if add <= 0 {
            continue;
        }
        let cur = (i32::from(slot.progress[idx]) + add).min(mc.mission_limit).clamp(0, 255);
        slot.progress[idx] = cur as u8;
        pkts.push(mission_progress_ack(
            slot.card_set_id,
            mc.array_idx,
            slot.progress[idx],
        ));
    }
    pkts
}

pub async fn complete_mission_battle(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    rm: Option<&Arc<Mutex<Room>>>,
    res: MissionBattleResult,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let map_id = rm.map(|r| r.lock().map_id).unwrap_or(0);
    let (pkts, slot_id) = {
        let mut p = acc_arc.lock();
        let pkts = complete_mission_battle_locked(&mgr.data, &mut p, map_id, &res);
        (pkts, p.slot_id)
    };
    if !pkts.is_empty() {
        if let Some(r) = rm {
            if slot_id >= 0 {
                let mut g = r.lock();
                if let Some(slot) = g.slots.get_mut(slot_id as usize) {
                    slot.missions_completed = true;
                }
            }
        }
        for pkt in pkts {
            sess.send_packet(&pkt);
        }
    }
}

pub fn complete_mission_battle_sync(
    sess: &Arc<GameSession>,
    map_id: i32,
    res: MissionBattleResult,
) -> bool {
    let Some(acc_arc) = sess.player() else {
        return false;
    };
    let pkts = {
        let mut p = acc_arc.lock();
        complete_mission_battle_locked(&sess.mgr.data, &mut p, map_id, &res)
    };
    let progressed = !pkts.is_empty();
    for pkt in pkts {
        sess.send_packet(&pkt);
    }
    progressed
}

pub async fn finish_missions(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    rm: Option<&Arc<Mutex<Room>>>,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let slot_id = acc_arc.lock().slot_id;
    let completed = match rm {
        Some(r) => {
            let g = r.lock();
            slot_id >= 0
                && g.slots
                    .get(slot_id as usize)
                    .map(|s| s.missions_completed)
                    .unwrap_or(false)
        }
        None => true,
    };
    finish_missions_with_flag(mgr, sess, completed, rm).await;
}

pub async fn finish_missions_with_flag(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    completed: bool,
    rm: Option<&Arc<Mutex<Room>>>,
) {
    if !completed {
        return;
    }
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let slot_id = acc_arc.lock().slot_id;

    let now = config_now(Some(&mgr.cfg));
    let pool = mgr.db_pool();

    let (all_done, slot_snapshot, slot_idx, player_id) = {
        let p = acc_arc.lock();
        let slot = p.mission.current();
        if slot.is_empty() {
            return;
        }
        let cards = mgr.data.get_mission_cards(slot.card_set_id, slot.current_card);
        if cards.is_empty() {
            return;
        }
        let mut done = true;
        for mc in cards {
            if mc.array_idx < 0
                || (mc.array_idx as usize) >= slot.progress.len()
                || i32::from(slot.progress[mc.array_idx as usize]) < mc.mission_limit
            {
                done = false;
                break;
            }
        }
        let idx = if p.mission.actual_mission < MISSION_SLOTS {
            p.mission.actual_mission
        } else {
            0
        };
        (done, slot.clone(), idx, p.player_id)
    };

    if all_done {
        generate_mission_awards(mgr, sess, &slot_snapshot, &now).await;
    }

    if let Some(pool) = pool {
        update_player_mission_slot_progress(
            pool,
            player_id,
            slot_idx as i32,
            &slot_snapshot.progress,
            slot_snapshot.current_card,
            slot_snapshot.card_set_id,
        )
        .await;
    }

    if let Some(r) = rm {
        if slot_id >= 0 {
            let mut g = r.lock();
            if let Some(slot) = g.slots.get_mut(slot_id as usize) {
                slot.missions_completed = false;
            }
        }
    }
}

/// Advances `a.rank` while `a.exp` meets the next rank threshold in `mgr.ranks`.
/// Caller must hold `a`'s mutex lock. Never modifies bot accounts or staff ranks (> 50).
pub async fn apply_rank_ups_locked<Z: chrono::TimeZone>(
    mgr: &GameManager,
    a: &mut Account,
    now: &chrono::DateTime<Z>,
) -> (Vec<Vec<u8>>, Vec<ItemsModel>, bool) {
    if a.is_bot_sim || a.rank > 50 {
        return (Vec::new(), Vec::new(), false);
    }
    let mut rank_up_pkts = Vec::new();
    let mut added_items = Vec::new();
    let mut changed = false;

    while a.rank <= 50 {
        let (ranks_empty, found) = {
            let guard = mgr.ranks.read();
            let empty = guard.is_empty();
            let entry = guard
                .get(&a.rank)
                .map(|rk| (rk.on_next_level, rk.on_all_exp, rk.on_gold_up));
            (empty, entry)
        };
        let (need, gold_up) = if let Some((on_next, on_all, gold)) = found {
            if on_next + on_all > 0 {
                (on_next + on_all, gold)
            } else if ranks_empty {
                (rank_required_exp(a.rank + 1), 5000)
            } else {
                break;
            }
        } else if ranks_empty {
            (rank_required_exp(a.rank + 1), 5000)
        } else {
            break;
        };

        if need <= 0 || a.exp < need {
            break;
        }
        let prev_rank = a.rank;
        a.rank += 1;
        a.gold += gold_up;
        a.last_rank_up_date = now_num(now, "yyMMddHHmm");
        changed = true;
        rank_up_pkts.push(rank_up_ack(a.rank, prev_rank, gold_up));

        for mut item in rank_items(a.rank, a.is_gm()) {
            let created = create_item_model(mgr.db_pool(), Some(&mgr.shop), now, &mut item, a).await;
            if created {
                added_items.push(item);
            }
        }
    }

    (rank_up_pkts, added_items, changed)
}

pub fn apply_rank_ups_sync<Z: chrono::TimeZone>(
    mgr: &GameManager,
    a: &mut Account,
    now: &chrono::DateTime<Z>,
) -> (Vec<Vec<u8>>, Vec<ItemsModel>, bool) {
    if a.is_bot_sim || a.rank > 50 {
        return (Vec::new(), Vec::new(), false);
    }
    let mut rank_up_pkts = Vec::new();
    let mut added_items = Vec::new();
    let mut changed = false;

    while a.rank <= 50 {
        let (ranks_empty, found) = {
            let guard = mgr.ranks.read();
            let empty = guard.is_empty();
            let entry = guard
                .get(&a.rank)
                .map(|rk| (rk.on_next_level, rk.on_all_exp, rk.on_gold_up));
            (empty, entry)
        };
        let (need, gold_up) = if let Some((on_next, on_all, gold)) = found {
            if on_next + on_all > 0 {
                (on_next + on_all, gold)
            } else if ranks_empty {
                (rank_required_exp(a.rank + 1), 5000)
            } else {
                break;
            }
        } else if ranks_empty {
            (rank_required_exp(a.rank + 1), 5000)
        } else {
            break;
        };

        if need <= 0 || a.exp < need {
            break;
        }
        let prev_rank = a.rank;
        a.rank += 1;
        a.gold += gold_up;
        a.last_rank_up_date = now_num(now, "yyMMddHHmm");
        changed = true;
        rank_up_pkts.push(rank_up_ack(a.rank, prev_rank, gold_up));

        for mut item in rank_items(a.rank, a.is_gm()) {
            if create_item_model_mem(Some(&mgr.shop), now, &mut item, a) {
                added_items.push(item);
            }
        }
    }

    if !added_items.is_empty() {
        if let Some(pool) = mgr.db_pool().cloned() {
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                let shop_arc = Arc::clone(&mgr.shop);
                let mut acc_snap = a.clone();
                let to_persist = added_items.clone();
                let tz = parse_tz("UTC");
                let tz_now = tz.from_utc_datetime(&now.naive_utc());
                rt.spawn(async move {
                    for mut item in to_persist {
                        let _ = try_create_item(&pool, Some(&shop_arc), &tz_now, &mut item, &mut acc_snap).await;
                    }
                });
            }
        }
    }

    (rank_up_pkts, added_items, changed)
}

pub async fn generate_mission_awards<Z: chrono::TimeZone>(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    slot: &MissionSlot,
    now: &chrono::DateTime<Z>,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if slot.is_empty() {
        return;
    }
    let pool = mgr.db_pool();
    let mut p = acc_arc.lock().clone();
    if let Some(card_aw) = mgr.data.get_mission_card_award(slot.card_set_id, slot.current_card) {
        p.exp += card_aw.exp;
        p.gold += card_aw.gold;
        p.medal += card_aw.medal;
        p.ensign += card_aw.ensign;
        p.ribbon += card_aw.ribbon;
    }
    let flags = mgr.data.mission_card_flags(slot.card_set_id, &slot.progress);
    let mut set_done = true;
    for (i, &flag) in flags.iter().enumerate().take(10) {
        if !mgr.data.get_mission_cards(slot.card_set_id, i as i32).is_empty() && flag == 0 {
            set_done = false;
            break;
        }
    }
    let mut added: Vec<ItemsModel> = Vec::new();
    if set_done {
        if let Some(aw) = mgr.data.get_mission_award(slot.card_set_id) {
            p.exp += aw.exp;
            p.gold += aw.gold;
            p.master_medal += aw.master_medal;
        }
        for mut m in mgr.data.get_mission_items(slot.card_set_id) {
            if create_item_model(pool, Some(&mgr.shop), now, &mut m, &mut p).await {
                added.push(m);
            }
        }
    }
    let (rank_pkts, rank_items_added, _) = apply_rank_ups_locked(mgr, &mut p, now).await;
    if !rank_items_added.is_empty() {
        added.extend(rank_items_added);
    }
    if let Some(pool) = pool {
        update_db(
            pool,
            "accounts",
            "player_id",
            SqlParam::I64(p.player_id),
            &[
                "experience",
                "gold",
                "rank",
                "last_rank_update",
                "ribbon",
                "ensign",
                "medal",
                "master_medal",
            ],
            &[
                SqlParam::I32(p.exp),
                SqlParam::I32(p.gold),
                SqlParam::I32(p.rank),
                SqlParam::I64(i64::from(p.last_rank_up_date)),
                SqlParam::I32(p.ribbon),
                SqlParam::I32(p.ensign),
                SqlParam::I32(p.medal),
                SqlParam::I32(p.master_medal),
            ],
        )
        .await;
    }
    let inv_pkt = if added.is_empty() {
        Vec::new()
    } else {
        inventory_get_info_ack(0, &p, &added)
    };
    let basic_pkt = my_info_basic_ack(&p, &p.clan);
    let wallet_pkt = point_cash_ack(0, p.cash, p.gold, p.tags);
    let medal_pkt = medal_info_ack(&p);

    {
        let mut live = acc_arc.lock();
        live.exp = p.exp;
        live.gold = p.gold;
        live.rank = p.rank;
        live.last_rank_up_date = p.last_rank_up_date;
        live.ribbon = p.ribbon;
        live.ensign = p.ensign;
        live.medal = p.medal;
        live.master_medal = p.master_medal;
        live.inventory = p.inventory;
        live.character = p.character;
    }

    if !inv_pkt.is_empty() {
        sess.send_packet(&inv_pkt);
    }
    for rp in rank_pkts {
        sess.send_packet(&rp);
    }
    sess.send_packet(&basic_pkt);
    sess.send_packet(&wallet_pkt);
    sess.send_packet(&medal_pkt);
}

pub async fn discount_battle_items(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    rm: Option<&Arc<Mutex<Room>>>,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let slot_id = acc_arc.lock().slot_id;
    let Some(r) = rm else {
        return;
    };
    let has_usages = {
        let g = r.lock();
        slot_id >= 0
            && g.slots
                .get(slot_id as usize)
                .map(|s| !s.item_usages.is_empty())
                .unwrap_or(false)
    };
    discount_battle_items_with_flag(mgr, sess, has_usages, rm).await;
}

pub async fn discount_battle_items_with_flag(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    has_usages: bool,
    rm: Option<&Arc<Mutex<Room>>>,
) {
    if !has_usages {
        return;
    }
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let slot_id = acc_arc.lock().slot_id;

    let now = config_now(Some(&mgr.cfg));
    let pool = mgr.db_pool();
    let mut p = acc_arc.lock().clone();
    discount_player_items(pool, Some(&mgr.data), &now, &mut p).await;
    {
        let mut live = acc_arc.lock();
        live.inventory = p.inventory;
        live.equipment = p.equipment;
        live.character = p.character;
        live.bonus = p.bonus;
        live.effects = p.effects;
        live.nick_color = p.nick_color;
        live.nickname = p.nickname;
    }

    if let Some(r) = rm {
        if slot_id >= 0 {
            let mut g = r.lock();
            if let Some(slot) = g.slots.get_mut(slot_id as usize) {
                slot.item_usages.clear();
            }
        }
    }
}

pub async fn load_progress_data(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let pool = mgr.db_pool();
    let mut p = acc_arc.lock().clone();
    let (rank_pkts, added, changed) = apply_rank_ups_locked(mgr, &mut p, &now).await;
    if changed {
        if let Some(pool) = pool {
            update_db(
                pool,
                "accounts",
                "player_id",
                SqlParam::I64(p.player_id),
                &["rank", "gold", "last_rank_update"],
                &[
                    SqlParam::I32(p.rank),
                    SqlParam::I32(p.gold),
                    SqlParam::I64(i64::from(p.last_rank_up_date)),
                ],
            )
            .await;
        }
    }
    let inv_pkt = if added.is_empty() {
        Vec::new()
    } else {
        inventory_get_info_ack(0, &p, &added)
    };
    let (basic_pkt, wallet_pkt) = if changed {
        (
            my_info_basic_ack(&p, &p.clan),
            point_cash_ack(0, p.cash, p.gold, p.tags),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    if changed {
        let mut live = acc_arc.lock();
        live.rank = p.rank;
        live.gold = p.gold;
        live.last_rank_up_date = p.last_rank_up_date;
        live.inventory = p.inventory;
    }

    if !inv_pkt.is_empty() {
        sess.send_packet(&inv_pkt);
    }
    for rp in rank_pkts {
        sess.send_packet(&rp);
    }
    if !basic_pkt.is_empty() {
        sess.send_packet(&basic_pkt);
    }
    if !wallet_pkt.is_empty() {
        sess.send_packet(&wallet_pkt);
    }
}

pub fn rank_required_exp(rank: i32) -> i32 {
    if rank <= 0 {
        return 0;
    }
    const BASE: &[i32] = &[
        0, 2000, 5000, 9000, 14000, 21000, 30000, 41000, 54500, 70500, 89000, 110000, 134000,
        161000, 191000, 224000, 260000, 301000, 347000, 398000, 454000, 516000, 584000, 658000,
        738000, 824000, 917000, 1017000, 1124000, 1238000, 1359000, 1510000, 1691000, 1902000,
        2143000, 2414000, 2725000, 3076000, 3467000, 3898000, 4369000, 4890000, 5461000, 6082000,
        6753000, 7474000, 8255000, 9106000, 10037000, 11058000, 12179000,
    ];
    if (rank as usize) < BASE.len() {
        BASE[rank as usize]
    } else {
        12_179_000 + (rank - 50) * 500_000
    }
}

pub async fn update_season_pass(mgr: &GameManager, sess: &Arc<GameSession>, exp_earned: i32) {
    if exp_earned <= 0 {
        return;
    }
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let Some(season) = mgr.data.active_season_at(&now) else {
        return;
    };
    let pool = mgr.db_pool();
    let mut p = acc_arc.lock().clone();
    let (_, old_done) = mgr.data.bp_level_info(p.battlepass.earned_points);
    p.battlepass.earned_points += exp_earned;
    let (_, new_done) = mgr.data.bp_level_info(p.battlepass.earned_points);
    let mut added = Vec::new();
    if new_done > old_done {
        for lv in (old_done + 1)..=new_done {
            for card in &season.cards {
                if card.number == lv {
                    if card.normal_card > 0 {
                        if let Some(g) = mgr.shop.get_good(card.normal_card) {
                            let mut m = g.item.clone();
                            if create_item_model(pool, Some(&mgr.shop), &now, &mut m, &mut p).await {
                                added.push(m);
                            }
                        }
                    }
                    if p.battlepass.have_premium && card.premium_card_a > 0 {
                        if let Some(g) = mgr.shop.get_good(card.premium_card_a) {
                            let mut m = g.item.clone();
                            if create_item_model(pool, Some(&mgr.shop), &now, &mut m, &mut p).await {
                                added.push(m);
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(pool) = pool {
        update1(
            pool,
            "player_battlepass",
            "earned_points",
            SqlParam::I32(p.battlepass.earned_points),
            "owner_id",
            SqlParam::I64(p.player_id),
        )
        .await;
    }
    let inv_pkt = if added.is_empty() {
        Vec::new()
    } else {
        inventory_get_info_ack(0, &p, &added)
    };
    {
        let mut live = acc_arc.lock();
        live.battlepass.earned_points = p.battlepass.earned_points;
        live.inventory = p.inventory;
    }
    if !inv_pkt.is_empty() {
        sess.send_packet(&inv_pkt);
    }
}

pub(crate) async fn coupon_increase_bp_locked(
    mgr: &GameManager,
    p: &mut Account,
    exp: i32,
) -> bool {
    if exp <= 0 {
        return false;
    }
    let now = config_now(Some(&mgr.cfg));
    if mgr.data.active_season_at(&now).is_none() {
        return false;
    }
    p.battlepass.earned_points += exp;
    if let Some(pool) = mgr.db_pool() {
        update1(
            pool,
            "player_battlepass",
            "earned_points",
            SqlParam::I32(p.battlepass.earned_points),
            "owner_id",
            SqlParam::I64(p.player_id),
        )
        .await;
    }
    true
}

pub fn season_user_info_bytes(d: Option<&DataStore>, p: Option<&Account>) -> Vec<u8> {
    let mut u = vec![0u8; 21];
    let Some(p) = p else {
        return u;
    };
    let mut season_id = 1i32;
    let mut lvl = 0i32;
    if let Some(d) = d {
        let snap = d.snapshot();
        if let Some(s) = &snap.active_season {
            if let Ok(sid) = s.season_id.trim().parse::<i32>() {
                if sid > 0 {
                    season_id = sid;
                }
            }
        }
        lvl = d.bp_level_info(p.battlepass.earned_points).0;
    }
    u[0..4].copy_from_slice(&(season_id as u32).to_le_bytes());
    u[4] = lvl as u8;
    let ep = p.battlepass.earned_points as u32;
    u[5..9].copy_from_slice(&ep.to_le_bytes());
    u[9] = p.battlepass.battlepass_normal_level.clamp(0, 255) as u8;
    u[10] = p.battlepass.battlepass_premium_level.clamp(0, 255) as u8;
    u[11] = if p.battlepass.have_premium { 1 } else { 0 };
    u
}

pub fn buy_season_pass_ack(err_code: u32, d: Option<&DataStore>, p: Option<&Account>) -> Vec<u8> {
    let mut w = Writer::new(40);
    w.write_h(8455).write_h(0).write_d(err_code);
    if (err_code as i32) < 0 {
        return w.into_bytes();
    }
    w.write_b(&season_user_info_bytes(d, p)).write_d(0);
    w.into_bytes()
}

pub async fn handle_buy_season_pass(mgr: &GameManager, sess: &Arc<GameSession>) -> u32 {
    let Some(acc_arc) = sess.account() else {
        return 0x8000_0000;
    };
    let now = config_now(Some(&mgr.cfg));
    let Some(season) = mgr.data.active_season_at(&now) else {
        return 0x8000_10a6;
    };
    if season.season_enabled != 1 || !season.enabled_for_premium {
        return 0x8000_10a6;
    }
    let pool = mgr.db_pool();
    let mut p = acc_arc.lock().clone();
    if p.battlepass.have_premium {
        return 0x8000_10a7;
    }
    let price = season.price.trim().parse::<i32>().unwrap_or(0);
    if price <= 0 {
        return 0x8000_10a6;
    }
    if p.cash < price {
        return 0x8000_1018;
    }
    if !debit_or_credit_money(pool, &mut p, 0, -price, 0).await {
        return 0x8000_1019;
    }
    let bp_id = season.season_id.trim().parse::<i32>().unwrap_or(0);
    let target_prem = p
        .battlepass
        .battlepass_normal_level
        .min(season.cards.len() as i32)
        .max(p.battlepass.battlepass_premium_level);
    p.battlepass.have_premium = true;
    p.battlepass.battlepass_id = bp_id;
    let old_prem = p.battlepass.battlepass_premium_level;
    p.battlepass.battlepass_premium_level = target_prem;

    if let Some(pool) = pool {
        update_db(
            pool,
            "player_battlepass",
            "owner_id",
            SqlParam::I64(p.player_id),
            &[
                "battlepass_premium",
                "battlepass_id",
                "battlepass_premium_levels",
            ],
            &[
                SqlParam::Bool(true),
                SqlParam::I32(bp_id),
                SqlParam::I32(target_prem),
            ],
        )
        .await;
    }

    let mut added = Vec::new();
    let start = old_prem.max(0) as usize;
    let end = (target_prem.max(0) as usize).min(season.cards.len());
    for card in &season.cards[start..end] {
        for gid in [card.premium_card_a, card.premium_card_b] {
            if gid <= 0 {
                continue;
            }
            if let Some(g) = mgr.shop.get_good(gid) {
                let mut m = g.item.clone();
                if create_item_model(pool, Some(&mgr.shop), &now, &mut m, &mut p).await {
                    added.push(m);
                }
            }
        }
    }
    let inv_pkt = if added.is_empty() {
        Vec::new()
    } else {
        inventory_get_info_ack(0, &p, &added)
    };
    {
        let mut live = acc_arc.lock();
        live.cash = p.cash;
        live.gold = p.gold;
        live.tags = p.tags;
        live.battlepass = p.battlepass;
        live.inventory = p.inventory;
    }
    if !inv_pkt.is_empty() {
        sess.send_packet(&inv_pkt);
    }
    0
}
