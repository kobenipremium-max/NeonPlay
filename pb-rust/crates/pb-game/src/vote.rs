use crate::db_worker::AccountHandle;
use crate::game_server::{room_of, GameManager, GameSession};
use crate::room_handlers::remove_player_locked;
use crate::room_model::{
    Room, SlotModel, TimerHandle, ROOM_STATE_BATTLE, SLOT_STATE_BATTLE, SLOT_STATE_EMPTY,
    SLOT_STATE_RENDEZVOUS,
};
use crate::room_packets::{err_ack, leave_p2p_ack};
use chrono::Utc;
use parking_lot::Mutex;
use pb_match_server::room_key_string;
use pb_proto_pb::packet::{Reader, Writer};
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::time::Duration;
use tracing::info;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoteKind {
    Kick,
    Leader,
}

impl VoteKind {
    pub fn as_str(self) -> &'static str {
        match self {
            VoteKind::Kick => "kick",
            VoteKind::Leader => "leader",
        }
    }
}

pub const VOTE_WINDOW: Duration = Duration::from_secs(20);
pub const VOTE_MIN_HUMANS: usize = 4;
pub const KICK_COOLDOWN_MS: i64 = 60_000;
pub const LEAD_COOLDOWN_MS: i64 = 120_000;
pub const MAX_LEADER_PING: i32 = 120;

pub const KICK_ERR_FAIL: u32 = 0x8000_0000;
pub const KICK_ERR_ACTIVE: u32 = 0x8000_1200;
pub const KICK_ERR_COOLDOWN: u32 = 0x8000_1201;
pub const KICK_ERR_RANK: u32 = 0x8000_1205;
pub const KICK_ERR_FEW_PLAYERS: u32 = 0x8000_1206;
pub const KICK_ERR_PROTECTED_TARGET: u32 = 0x8000_1207;
pub const KICK_ERR_VOTED: u32 = 0x8000_1211;

pub const KICK_RESULT_REJECTED: u32 = 2_147_488_000;
pub const KICK_RESULT_NO_ALLIES: u32 = 2_147_488_001;
pub const KICK_RESULT_NO_ENEMIES: u32 = 2_147_488_002;

pub const LEAD_ERR_BAD_TARGET: u32 = 0x8000_2101;
pub const LEAD_ERR_HIGH_PING: u32 = 0x8000_2102;
pub const LEAD_ERR_REJECTED: u32 = 0x8000_2100;

pub struct RoomVote {
    pub gen_id: u64,
    pub kind: VoteKind,
    pub creator: i32,
    pub victim: i32,
    pub motive: i32,
    pub accept: i32,
    pub deny: i32,
    pub allies: i32,
    pub enemies: i32,
    pub votes: HashMap<i32, bool>,
    pub total: [bool; 18],
    pub timer: Option<TimerHandle>,
}

fn vote_rank_ok(mgr: Option<&Arc<GameManager>>, rank: i32, is_gm: bool) -> bool {
    let min_rank = mgr.map(|m| m.cfg.vote_min_rank).unwrap_or(5);
    rank >= min_rank || is_gm
}

pub fn clear_vote_locked(r: &mut Room) {
    if let Some(mut v) = r.active_vote.take() {
        if let Some(mut t) = v.timer.take() {
            t.stop();
        }
    }
}

fn cooldown_left_locked(r: &Room, kind: VoteKind, slot: i32, now_ms: i64) -> i64 {
    let key = format!("{}:{slot}", kind.as_str());
    if let Some(&until) = r.cooldowns.get(&key) {
        if until > now_ms {
            return until - now_ms;
        }
    }
    0
}

fn set_cooldown_locked(r: &mut Room, kind: VoteKind, slot: i32, dur_ms: i64, now_ms: i64) {
    r.cooldowns
        .insert(format!("{}:{slot}", kind.as_str()), now_ms + dur_ms);
}

fn battle_human_slot_ids_locked(r: &Room) -> Vec<i32> {
    let mut out = Vec::new();
    for s in &r.slots {
        if s.player_id <= 0 || s.state != SLOT_STATE_BATTLE || s.spec_gm {
            continue;
        }
        if let Some(a) = r.svc.get_account(s.player_id) {
            if a.lock().slot_id == s.id {
                out.push(s.id);
            }
        }
    }
    out
}

fn account_of_slot_locked(r: &Room, slot: i32) -> Option<AccountHandle> {
    let s = r.get_slot(slot)?;
    if s.player_id <= 0 {
        return None;
    }
    let a = r.svc.get_account(s.player_id)?;
    if a.lock().slot_id == slot {
        Some(a)
    } else {
        None
    }
}

fn send_battle_locked(r: &Room, pkt: &[u8], exc: &[i32]) {
    let list = r.get_all_players(SLOT_STATE_BATTLE, 0, exc);
    r.send_to_players(pkt, &list);
}

pub fn cancel_vote_locked(r: &mut Room) {
    let Some(mut v) = r.active_vote.take() else {
        return;
    };
    if let Some(mut t) = v.timer.take() {
        t.stop();
    }
    let op: u16 = if v.kind == VoteKind::Leader {
        9021
    } else {
        5199
    };
    let mut w = Writer::new(4);
    w.write_h(op);
    send_battle_locked(r, &w.into_bytes(), &[]);
}

fn spawn_vote_timer<F>(dur: Duration, f: F) -> Option<TimerHandle>
where
    F: FnOnce() + Send + 'static,
{
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        return None;
    };
    let jh = handle.spawn(async move {
        tokio::time::sleep(dur).await;
        f();
    });
    Some(TimerHandle::new(jh.abort_handle()))
}

pub fn start_kick_vote<F>(
    mgr: Option<&Arc<GameManager>>,
    p: &AccountHandle,
    target: i32,
    motive: i32,
    ack: F,
) -> u32
where
    F: FnOnce(),
{
    let (p_pid, p_slot, p_rank, p_is_gm) = {
        let g = p.lock();
        (g.player_id, g.slot_id, g.rank, g.is_gm())
    };
    let Some(rm_arc) = room_of(mgr, p) else {
        return KICK_ERR_FAIL;
    };
    let mut r = rm_arc.lock();
    if r.state != ROOM_STATE_BATTLE {
        return KICK_ERR_FAIL;
    }
    let (me_id, vs_id) = {
        let Some(me) = r.get_slot(p_slot) else {
            return KICK_ERR_FAIL;
        };
        let Some(vs) = r.get_slot(target) else {
            return KICK_ERR_FAIL;
        };
        if me.id == vs.id
            || me.player_id != p_pid
            || me.state != SLOT_STATE_BATTLE
            || vs.state != SLOT_STATE_BATTLE
            || me.spec_gm
            || vs.spec_gm
        {
            return KICK_ERR_FAIL;
        }
        (me.id, vs.id)
    };
    let Some(victim) = account_of_slot_locked(&r, vs_id) else {
        return KICK_ERR_FAIL;
    };
    if !vote_rank_ok(mgr, p_rank, p_is_gm) {
        return KICK_ERR_RANK;
    }
    if r.active_vote.is_some() {
        return KICK_ERR_ACTIVE;
    }
    let now_ms = Utc::now().timestamp_millis();
    if cooldown_left_locked(&r, VoteKind::Kick, me_id, now_ms) > 0 {
        return KICK_ERR_COOLDOWN;
    }
    let humans = battle_human_slot_ids_locked(&r);
    if humans.len() < VOTE_MIN_HUMANS {
        return KICK_ERR_FEW_PLAYERS;
    }
    let victim_protected = {
        let vg = victim.lock();
        vg.is_gm() || vg.anti_kick_gm
    };
    if victim_protected && !p_is_gm {
        return KICK_ERR_PROTECTED_TARGET;
    }
    set_cooldown_locked(&mut r, VoteKind::Kick, me_id, KICK_COOLDOWN_MS, now_ms);

    let gen_id = now_ms as u64 ^ ((me_id as u64) << 8) ^ ((vs_id as u64) << 16);
    let mut total = [false; 18];
    for sid in humans {
        if (0..18).contains(&sid) {
            total[sid as usize] = true;
        }
    }
    let mut votes = HashMap::new();
    votes.insert(me_id, true);
    votes.insert(vs_id, true);

    let rm_weak = Arc::downgrade(&rm_arc);
    let mgr_weak = mgr.map(Arc::downgrade).unwrap_or_default();
    let timer = spawn_vote_timer(VOTE_WINDOW, move || {
        let Some(rm_arc) = rm_weak.upgrade() else {
            return;
        };
        let mgr_arc = mgr_weak.upgrade();
        let mut r = rm_arc.lock();
        if r.active_vote.as_ref().map(|v| v.gen_id) == Some(gen_id) {
            kick_vote_result_locked(mgr_arc.as_ref(), &mut r);
        }
    });

    r.active_vote = Some(RoomVote {
        gen_id,
        kind: VoteKind::Kick,
        creator: me_id,
        victim: vs_id,
        motive: motive & 0xff,
        accept: 1,
        deny: 1,
        allies: 0,
        enemies: 0,
        votes,
        total,
        timer,
    });
    ack();
    let mut w = Writer::new(8);
    w.write_h(5193)
        .write_c(me_id as u8)
        .write_c(vs_id as u8)
        .write_c((motive & 0xff) as u8);
    send_battle_locked(&r, &w.into_bytes(), &[me_id, vs_id]);
    info!(
        "[vote-rs] room #{} vote kick: slot {} -> slot {} (motive {})",
        r.room_id,
        me_id,
        vs_id,
        motive & 0xff
    );
    0
}

pub fn cast_kick_vote(mgr: Option<&Arc<GameManager>>, p: &AccountHandle, yes: bool) -> u32 {
    let (p_pid, p_slot) = {
        let g = p.lock();
        (g.player_id, g.slot_id)
    };
    let Some(rm_arc) = room_of(mgr, p) else {
        return KICK_ERR_FAIL;
    };
    let mut r = rm_arc.lock();
    if r.state != ROOM_STATE_BATTLE {
        return KICK_ERR_FAIL;
    }
    let (s_id, s_team) = {
        let Some(s) = r.get_slot(p_slot) else {
            return KICK_ERR_FAIL;
        };
        if s.state != SLOT_STATE_BATTLE || s.spec_gm || s.player_id != p_pid {
            return KICK_ERR_FAIL;
        }
        (s.id, s.team)
    };
    let victim_team = {
        let Some(v) = r.active_vote.as_ref() else {
            return KICK_ERR_FAIL;
        };
        if v.kind != VoteKind::Kick || !v.total[s_id as usize] {
            return KICK_ERR_FAIL;
        }
        if v.votes.get(&s_id).copied().unwrap_or(false) {
            return KICK_ERR_VOTED;
        }
        r.slots[v.victim as usize].team
    };

    let (accept, deny, all_voted) = {
        let in_game = battle_human_slot_ids_locked(&r)
            .into_iter()
            .filter(|&id| {
                r.active_vote
                    .as_ref()
                    .map(|v| v.total[id as usize])
                    .unwrap_or(false)
            })
            .count();
        let v = r.active_vote.as_mut().expect("active_vote checked");
        v.votes.insert(s_id, true);
        if yes {
            v.accept += 1;
            if s_team != victim_team {
                v.enemies += 1;
            } else {
                v.allies += 1;
            }
        } else {
            v.deny += 1;
        }
        let voted_in_game = v
            .votes
            .keys()
            .filter(|&&id| (0..18).contains(&id) && v.total[id as usize])
            .count();
        (v.accept, v.deny, voted_in_game >= in_game)
    };

    if all_voted {
        kick_vote_result_locked(mgr, &mut r);
    } else {
        let mut w = Writer::new(8);
        w.write_h(5201)
            .write_c(accept as u8)
            .write_c(deny as u8);
        send_battle_locked(&r, &w.into_bytes(), &[]);
    }
    0
}

fn kick_vote_result_locked(mgr: Option<&Arc<GameManager>>, r: &mut Room) {
    let Some(mut v) = r.active_vote.take() else {
        return;
    };
    if let Some(mut t) = v.timer.take() {
        t.stop();
    }

    let in_game = battle_human_slot_ids_locked(r)
        .into_iter()
        .filter(|&id| v.total[id as usize])
        .count();
    let voted = v
        .votes
        .keys()
        .filter(|&&id| (0..18).contains(&id) && v.total[id as usize] && account_of_slot_locked(r, id).is_some())
        .count();

    let pass = v.accept > v.deny && v.enemies > 0 && v.allies > 0 && voted >= in_game / 2;
    let mut err_code = if !pass {
        if v.allies == 0 {
            KICK_RESULT_NO_ALLIES
        } else if v.enemies == 0 {
            KICK_RESULT_NO_ENEMIES
        } else {
            KICK_RESULT_REJECTED
        }
    } else {
        0
    };

    let victim = if pass {
        account_of_slot_locked(r, v.victim)
    } else {
        None
    };

    if let Some(victim) = victim {
        let (v_pid, v_nick) = {
            let vg = victim.lock();
            (vg.player_id, vg.nickname.clone())
        };
        info!(
            "[vote-rs] room #{} vote kick passed: slot {} ({}) {}/{}",
            r.room_id, v.victim, v_nick, v.accept, v.deny
        );
        let mut kick_pkt = Writer::new(4);
        kick_pkt.write_h(5203);
        r.svc.send(&victim, &kick_pkt.into_bytes());
        r.kicked_players_vote.push(v_pid);
        if r.leader == v.victim {
            let next_leader = pick_best_leader_locked(r, v.victim);
            if next_leader >= 0 {
                handoff_leader_locked(mgr, r, next_leader);
            }
        }
        if let Some(m) = mgr {
            if let Some(ms) = &m.match_srv {
                ms.kick_slot_direct(&room_key_string(r.unique_room_id, r.seed), v.victim);
            }
        }
        remove_player_locked(mgr, r, &victim, true, 2);
    } else if pass {
        err_code = KICK_RESULT_REJECTED;
    }

    let mut w = Writer::new(16);
    w.write_h(5197)
        .write_c(v.victim as u8)
        .write_c(v.accept as u8)
        .write_c(v.deny as u8)
        .write_d(err_code);
    send_battle_locked(r, &w.into_bytes(), &[]);
}

pub fn ping_of_locked(r: &Room, slot: i32) -> i32 {
    let mut sum = 0i32;
    let mut n = 0i32;
    for (&from, b) in &r.ping_reports {
        if from == slot || slot < 0 || (slot as usize) >= b.len() {
            continue;
        }
        let v = b[slot as usize] as i32;
        if v > 0 && v < 255 {
            sum += v;
            n += 1;
        }
    }
    if n > 0 {
        return (sum as f64 / n as f64).round() as i32;
    }
    if !r.ping_reports.is_empty() {
        return 255;
    }
    if let Some(s) = r.get_slot(slot) {
        if s.ping > 0 {
            return s.ping;
        }
    }
    255
}

pub fn pick_best_leader_locked(r: &Room, exclude: i32) -> i32 {
    let mut best = -1;
    let mut best_ping = i32::MAX;
    for sid in battle_human_slot_ids_locked(r) {
        if sid == exclude || sid == r.leader {
            continue;
        }
        let p = ping_of_locked(r, sid);
        if p < best_ping {
            best = sid;
            best_ping = p;
        }
    }
    best
}

pub fn handoff_leader_locked(mgr: Option<&Arc<GameManager>>, r: &mut Room, slot: i32) {
    r.set_new_leader(slot, SLOT_STATE_EMPTY, -1, false);
    r.update_slots_info();
    let list = r.get_all_players(SLOT_STATE_RENDEZVOUS, 1, &[]);
    r.send_to_players(&leave_p2p_ack(r.leader), &list);
    if let Some(m) = mgr {
        if let Some(ms) = &m.match_srv {
            ms.set_leader_slot_direct(r.unique_room_id, r.seed, slot);
        }
    }
}

fn majority_count(humans: usize) -> i32 {
    (humans / 2 + 1) as i32
}

pub fn start_leader_vote<F>(
    mgr: Option<&Arc<GameManager>>,
    p: &AccountHandle,
    target: i32,
    ack: F,
) -> u32
where
    F: FnOnce(),
{
    let (p_pid, p_slot, p_rank, p_is_gm) = {
        let g = p.lock();
        (g.player_id, g.slot_id, g.rank, g.is_gm())
    };
    let Some(rm_arc) = room_of(mgr, p) else {
        return KICK_ERR_FAIL;
    };
    let mut r = rm_arc.lock();
    if r.state != ROOM_STATE_BATTLE {
        return KICK_ERR_FAIL;
    }
    let me_id = {
        let Some(me) = r.get_slot(p_slot) else {
            return KICK_ERR_FAIL;
        };
        if me.state != SLOT_STATE_BATTLE || me.spec_gm || me.player_id != p_pid {
            return KICK_ERR_FAIL;
        }
        me.id
    };
    if !vote_rank_ok(mgr, p_rank, p_is_gm) {
        return KICK_ERR_RANK;
    }
    let humans = battle_human_slot_ids_locked(&r);
    if humans.len() < VOTE_MIN_HUMANS {
        return KICK_ERR_FEW_PLAYERS;
    }
    if r.active_vote.is_some() {
        return KICK_ERR_ACTIVE;
    }
    let now_ms = Utc::now().timestamp_millis();
    if cooldown_left_locked(&r, VoteKind::Leader, me_id, now_ms) > 0 {
        return KICK_ERR_COOLDOWN;
    }
    let t = if target == 255 {
        pick_best_leader_locked(&r, -1)
    } else {
        if !humans.contains(&target) || target == r.leader {
            return LEAD_ERR_BAD_TARGET;
        }
        let pg = ping_of_locked(&r, target);
        if pg > MAX_LEADER_PING && pg != 255 {
            return LEAD_ERR_HIGH_PING;
        }
        target
    };
    if t < 0 {
        return LEAD_ERR_BAD_TARGET;
    }
    set_cooldown_locked(&mut r, VoteKind::Leader, me_id, LEAD_COOLDOWN_MS, now_ms);

    let gen_id = now_ms as u64 ^ ((me_id as u64) << 8) ^ ((t as u64) << 16) ^ 0x4c45_4144;
    let mut total = [false; 18];
    for &sid in &humans {
        if (0..18).contains(&sid) {
            total[sid as usize] = true;
        }
    }
    let mut votes = HashMap::new();
    votes.insert(me_id, true);

    let rm_weak = Arc::downgrade(&rm_arc);
    let mgr_weak = mgr.map(Arc::downgrade).unwrap_or_default();
    let timer = spawn_vote_timer(VOTE_WINDOW, move || {
        let Some(rm_arc) = rm_weak.upgrade() else {
            return;
        };
        let mgr_arc = mgr_weak.upgrade();
        let mut r = rm_arc.lock();
        if r.active_vote.as_ref().map(|v| v.gen_id) == Some(gen_id) {
            finish_leader_vote_locked(mgr_arc.as_ref(), &mut r);
        }
    });

    r.active_vote = Some(RoomVote {
        gen_id,
        kind: VoteKind::Leader,
        creator: me_id,
        victim: t,
        motive: 0,
        accept: 1,
        deny: 0,
        allies: 0,
        enemies: 0,
        votes,
        total,
        timer,
    });
    ack();
    let mut w = Writer::new(8);
    w.write_h(9013).write_c(me_id as u8).write_c(t as u8);
    send_battle_locked(&r, &w.into_bytes(), &[]);
    info!(
        "[vote-rs] room #{} leader vote: slot {} proposes slot {}",
        r.room_id, me_id, t
    );
    evaluate_leader_vote_locked(mgr, &mut r);
    0
}

pub fn cast_leader_vote(mgr: Option<&Arc<GameManager>>, p: &AccountHandle, yes: bool) -> u32 {
    let (p_pid, p_slot) = {
        let g = p.lock();
        (g.player_id, g.slot_id)
    };
    let Some(rm_arc) = room_of(mgr, p) else {
        return KICK_ERR_FAIL;
    };
    let mut r = rm_arc.lock();
    let s_id = {
        let Some(s) = r.get_slot(p_slot) else {
            return KICK_ERR_FAIL;
        };
        if s.state != SLOT_STATE_BATTLE || s.spec_gm || s.player_id != p_pid {
            return KICK_ERR_FAIL;
        }
        s.id
    };
    {
        let Some(v) = r.active_vote.as_mut() else {
            return KICK_ERR_FAIL;
        };
        if v.kind != VoteKind::Leader || !v.total[s_id as usize] {
            return KICK_ERR_FAIL;
        }
        if v.votes.get(&s_id).copied().unwrap_or(false) {
            return KICK_ERR_VOTED;
        }
        v.votes.insert(s_id, true);
        if yes {
            v.accept += 1;
        } else {
            v.deny += 1;
        }
    }
    evaluate_leader_vote_locked(mgr, &mut r);
    0
}

fn evaluate_leader_vote_locked(mgr: Option<&Arc<GameManager>>, r: &mut Room) {
    let humans_in_vote = battle_human_slot_ids_locked(r)
        .into_iter()
        .filter(|&id| {
            r.active_vote
                .as_ref()
                .map(|v| v.total[id as usize])
                .unwrap_or(false)
        })
        .count();
    let need = majority_count(humans_in_vote);
    let (accept, deny, votes_len) = {
        let Some(v) = r.active_vote.as_ref() else {
            return;
        };
        (v.accept, v.deny, v.votes.len())
    };
    if accept >= need || deny > (humans_in_vote as i32 - need) || votes_len >= humans_in_vote {
        finish_leader_vote_locked(mgr, r);
        return;
    }
    let mut w = Writer::new(8);
    w.write_h(9017).write_c(accept as u8).write_c(deny as u8);
    send_battle_locked(r, &w.into_bytes(), &[]);
}

fn finish_leader_vote_locked(mgr: Option<&Arc<GameManager>>, r: &mut Room) {
    let Some(mut v) = r.active_vote.take() else {
        return;
    };
    if let Some(mut t) = v.timer.take() {
        t.stop();
    }

    let mut humans = 0usize;
    let mut victim_present = false;
    for sid in battle_human_slot_ids_locked(r) {
        if v.total[sid as usize] {
            humans += 1;
            if sid == v.victim {
                victim_present = true;
            }
        }
    }
    let approved = v.accept >= majority_count(humans)
        && v.accept > v.deny
        && victim_present
        && v.victim != r.leader;
    let err_code = if approved { 0 } else { LEAD_ERR_REJECTED };
    let mut w = Writer::new(16);
    w.write_h(9019)
        .write_c(v.victim as u8)
        .write_c(v.accept as u8)
        .write_c(v.deny as u8)
        .write_d(err_code);
    send_battle_locked(r, &w.into_bytes(), &[]);
    if approved {
        handoff_leader_locked(mgr, r, v.victim);
    }
}

pub fn handle_kick_vote_start(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(target) = r.read_c() else {
        return;
    };
    let Ok(motive) = r.read_c() else {
        return;
    };
    let Some(p) = sess.player() else {
        return;
    };
    let mut acked = false;
    let code = start_kick_vote(Some(&sess.mgr), &p, target as i32, motive as i32, || {
        acked = true;
        sess.send_packet(&err_ack(5191, 0));
    });
    if !acked {
        sess.send_packet(&err_ack(5191, code));
    }
}

pub fn handle_kick_vote_cast(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(vote) = r.read_c() else {
        return;
    };
    let Some(p) = sess.player() else {
        return;
    };
    let code = cast_kick_vote(Some(&sess.mgr), &p, vote == 0);
    if code == KICK_ERR_VOTED {
        sess.send_packet(&err_ack(5195, code));
    }
}

pub fn handle_leader_vote_start(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(target) = r.read_c() else {
        return;
    };
    let Some(p) = sess.player() else {
        return;
    };
    let mut acked = false;
    let code = start_leader_vote(Some(&sess.mgr), &p, target as i32, || {
        acked = true;
        sess.send_packet(&err_ack(9011, 0));
    });
    if !acked {
        sess.send_packet(&err_ack(9011, code));
    }
}

pub fn handle_leader_vote_cast(sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(vote) = r.read_c() else {
        return;
    };
    let Some(p) = sess.player() else {
        return;
    };
    let code = cast_leader_vote(Some(&sess.mgr), &p, vote == 0);
    sess.send_packet(&err_ack(9015, code));
}
