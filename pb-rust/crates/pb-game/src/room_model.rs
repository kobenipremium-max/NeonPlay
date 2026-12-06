use crate::channel::Channel;
use crate::clan_war_handlers::ClanTeam;
use crate::db_worker::AccountHandle;
use crate::game_server::GameManager;
use crate::room_packets::{change_room_info_ack, slot_info_ack};
use crate::vote::{cancel_vote_locked, RoomVote};
use chrono::Utc;
use deadpool_postgres::Pool;
use parking_lot::{Mutex, RwLock};
use pb_db::DbError;
use pb_shared::{as_int, as_str, query_maps, PlayerEquipment, PlayerMissions};
use rand::Rng;
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use tokio::task::AbortHandle;

pub const ROOM_STATE_UNK: i32 = 0;
pub const ROOM_STATE_READY: i32 = 1;
pub const ROOM_STATE_COUNTDOWN: i32 = 2;
pub const ROOM_STATE_LOADING: i32 = 3;
pub const ROOM_STATE_RENDEZVOUS: i32 = 4;
pub const ROOM_STATE_PRE_BATTLE: i32 = 5;
pub const ROOM_STATE_BATTLE_READY: i32 = 6;
pub const ROOM_STATE_BATTLE: i32 = 7;
pub const ROOM_STATE_BATTLE_END: i32 = 8;
pub const ROOM_STATE_EMPTY: i32 = 9;

pub const SLOT_STATE_EMPTY: i32 = 0;
pub const SLOT_STATE_CLOSE: i32 = 1;
pub const SLOT_STATE_UNKNOWN: i32 = 2;
pub const SLOT_STATE_SHOP: i32 = 3;
pub const SLOT_STATE_INFO: i32 = 4;
pub const SLOT_STATE_CLAN: i32 = 5;
pub const SLOT_STATE_INVENTORY: i32 = 6;
pub const SLOT_STATE_GACHA: i32 = 7;
pub const SLOT_STATE_GIFTSHOP: i32 = 8;
pub const SLOT_STATE_NORMAL: i32 = 9;
pub const SLOT_STATE_READY: i32 = 10;
pub const SLOT_STATE_LOAD: i32 = 11;
pub const SLOT_STATE_RENDEZVOUS: i32 = 12;
pub const SLOT_STATE_PRESTART: i32 = 13;
pub const SLOT_STATE_BATTLE_LOAD: i32 = 14;
pub const SLOT_STATE_BATTLE_READY: i32 = 15;
pub const SLOT_STATE_BATTLE: i32 = 16;
pub const SLOT_STATE_PLAYING: i32 = 18;

pub const TEAM_ALL: i32 = -1;
pub const TEAM_FR: i32 = 0;
pub const TEAM_CT: i32 = 1;
pub const TEAM_DRAW: i32 = 2;

pub const ROOM_COND_DEATH_MATCH: i32 = 4;
pub const ROOM_COND_BOMB: i32 = 8;
pub const ROOM_COND_BATTLE_ROYALE: i32 = 11;
pub const ROOM_COND_DESTROY: i32 = 12;
pub const ROOM_COND_ANNIHILATION: i32 = 16;
pub const ROOM_COND_DEFENSE: i32 = 20;
pub const ROOM_COND_FREE_FOR_ALL: i32 = 24;
pub const ROOM_COND_BOSS: i32 = 28;
pub const ROOM_COND_ACE: i32 = 32;
pub const ROOM_COND_STEP_UP: i32 = 36;
pub const ROOM_COND_TUTORIAL: i32 = 40;
pub const ROOM_COND_DOMINATION: i32 = 44;
pub const ROOM_COND_CROSS_COUNTER: i32 = 48;
pub const ROOM_COND_CONVOY: i32 = 52;
pub const ROOM_COND_RUNAWAY: i32 = 56;
pub const ROOM_COND_SEIZE: i32 = 65;
pub const ROOM_COND_GLASS: i32 = 68;

pub const STAGE_FLAG_TEAM_SWAP: i32 = 1;
pub const STAGE_FLAG_RANDOM_MAP: i32 = 2;
pub const STAGE_FLAG_PASSWORD: i32 = 4;
pub const STAGE_FLAG_OBSERVER_MODE: i32 = 8;
pub const STAGE_FLAG_REAL_IP: i32 = 16;
pub const STAGE_FLAG_TEAM_BALANCE: i32 = 32;
pub const STAGE_FLAG_OBSERVER: i32 = 64;
pub const STAGE_FLAG_INTER_ENTER: i32 = 128;

pub const DEAD_ALIVE: i32 = 1;
pub const DEAD_DEAD: i32 = 2;
pub const DEAD_USE_CHAT: i32 = 4;

pub const TIMES: [i32; 11] = [3, 3, 3, 5, 7, 5, 10, 15, 20, 25, 30];
pub const KILLS: [i32; 9] = [15, 30, 50, 60, 80, 100, 120, 140, 160];
pub const ROUNDS: [i32; 6] = [1, 2, 3, 5, 7, 9];
pub const SWAP_ROUNDS: [i32; 6] = [1, 2, 2, 4, 6, 8];

pub const KNUCKLE_STAGE: i32 = 224;
pub const BAREFIST_ID: i32 = 323001;

const BASIC_PRIMARY: [i32; 4] = [105003, 106001, 103004, 104003];
const SLOT_BITS: [i32; 5] = [8, 4, 2, 1, 0];

#[inline]
fn class_bit(cls: i32) -> Option<i32> {
    match cls {
        3 => Some(16),
        4 | 18 => Some(32),
        5 => Some(64),
        6 => Some(128),
        10 => Some(256),
        16 => Some(1024),
        _ => None,
    }
}

pub fn id_allowed(item_id: i32, flag: i32) -> bool {
    let slot_idx = (item_id / 100_000) - 1;
    if !(0..5).contains(&slot_idx) {
        return false;
    }
    if slot_idx != 4 && (flag & SLOT_BITS[slot_idx as usize]) == 0 {
        return false;
    }
    if slot_idx != 0 {
        return true;
    }
    let cls = (item_id / 1000) % 100;
    if let Some(bit) = class_bit(cls) {
        return (flag & bit) != 0;
    }
    (flag & 0x1f0) == 0x1f0
}

pub fn enforce_room_weapons(pairs: [i32; 5], owned: &[i32], flag: i32, stage: i32) -> [i32; 5] {
    if stage == KNUCKLE_STAGE {
        return [0, 0, BAREFIST_ID, 0, pairs[4]];
    }
    if (flag & 0x1ff) == 0x1ff {
        return pairs;
    }
    let mut out = pairs;
    for (i, item) in out.iter_mut().enumerate() {
        if *item == 0 || id_allowed(*item, flag) {
            continue;
        }
        let mut found = 0;
        for &o in owned {
            if (o / 100_000) == (i as i32 + 1) && id_allowed(o, flag) {
                found = o;
                break;
            }
        }
        if found != 0 {
            *item = found;
            continue;
        }
        if i == 0 {
            for &b in &BASIC_PRIMARY {
                if id_allowed(b, flag) {
                    found = b;
                    break;
                }
            }
        }
        *item = found;
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct ChatLine {
    pub t: i64,
    pub slot: i32,
    pub nick: String,
    pub msg_type: i32,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct MapMatch {
    pub id: i32,
    pub mode: i32,
    pub limit: i32,
    pub tag: i32,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct MapRule {
    pub id: i32,
    pub rule: i32,
    pub stage_options: i32,
    pub conditions: i32,
    pub name: String,
}

#[derive(Default)]
pub struct MapStoreInner {
    pub matches: Vec<MapMatch>,
    pub rules: Vec<MapRule>,
}

#[derive(Default)]
pub struct MapStore {
    pub inner: RwLock<MapStoreInner>,
}

impl MapStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn load_maps(&self, pool: &Pool) -> Result<(), DbError> {
        let m_rows = query_maps(
            pool,
            "SELECT map_id, mode_id, map_limit, tag, name FROM system_map_matches ORDER BY seq ASC",
            &[],
        )
        .await?;
        let mut matches = Vec::with_capacity(m_rows.len());
        for row in m_rows {
            matches.push(MapMatch {
                id: as_int(row.get("map_id")),
                mode: as_int(row.get("mode_id")),
                limit: as_int(row.get("map_limit")),
                tag: as_int(row.get("tag")),
                name: as_str(row.get("name")),
            });
        }

        let r_rows = query_maps(
            pool,
            "SELECT mode_id, rule, stage_options, conditions, name FROM system_map_rules ORDER BY seq ASC",
            &[],
        )
        .await?;
        let mut rules = Vec::with_capacity(r_rows.len());
        for row in r_rows {
            rules.push(MapRule {
                id: as_int(row.get("mode_id")),
                rule: as_int(row.get("rule")),
                stage_options: as_int(row.get("stage_options")),
                conditions: as_int(row.get("conditions")),
                name: as_str(row.get("name")),
            });
        }

        let mut inner = self.inner.write();
        inner.matches = matches;
        inner.rules = rules;
        Ok(())
    }

    pub fn get_map_limit(&self, map_id: i32, rule: i32) -> Option<MapMatch> {
        let inner = self.inner.read();
        for m in &inner.matches {
            if m.id != map_id {
                continue;
            }
            if inner.rules.iter().any(|r| r.id == m.mode && r.rule == rule) {
                return Some(m.clone());
            }
        }
        None
    }

    pub fn pick_random_map(&self, random_maps: &[u8], rule: i32) -> i32 {
        let mut ids = Vec::new();
        let total_bits = random_maps.len() * 8;
        for id in 0..total_bits {
            if ((random_maps[id >> 3] >> (id & 7)) & 1) != 0
                && self.get_map_limit(id as i32, rule).is_some()
            {
                ids.push(id as i32);
            }
        }
        if ids.is_empty() {
            return -1;
        }
        let idx = rand::thread_rng().gen_range(0..ids.len());
        ids[idx]
    }
}

#[derive(Debug)]
pub struct TimerHandle {
    abort: AbortHandle,
}

impl TimerHandle {
    pub fn new(abort: AbortHandle) -> Self {
        Self { abort }
    }

    pub fn stop(&mut self) {
        self.abort.abort();
    }
}

impl Drop for TimerHandle {
    fn drop(&mut self) {
        self.abort.abort();
    }
}

pub struct SlotModel {
    pub id: i32,
    pub team: i32,
    pub state: i32,
    pub player_id: i64,
    pub equipment: Option<PlayerEquipment>,
    pub death_state: i32,
    pub first_respawn: bool,
    pub ping: i32,
    pub latency: i32,
    pub fail_latency_times: i32,
    pub is_playing: i32,
    pub spec_gm: bool,
    pub stealth: bool,
    pub view_type: i32,
    pub spectator: bool,
    pub with_host: bool,
    pub check: bool,
    pub is_mercenary: bool,
    pub missions_completed: bool,
    pub missions: Option<PlayerMissions>,
    pub ai_level: i32,
    pub score: i32,
    pub all_kills: i32,
    pub all_deaths: i32,
    pub all_assists: i32,
    pub all_headshots: i32,
    pub kills_on_life: i32,
    pub last_kill_state: i32,
    pub repeat_last_state: bool,
    pub pass_sequence: i32,
    pub spawns_count: i32,
    pub objects: i32,
    pub earned_exp: i32,
    pub damage_bar1: i32,
    pub damage_bar2: i32,
    pub exp: i32,
    pub gold: i32,
    pub cash: i32,
    pub season_point: i32,
    pub bonus_season_point: i32,
    pub bonus_flags: i32,
    pub bonus_cafe_exp: i32,
    pub bonus_item_exp: i32,
    pub bonus_event_exp: i32,
    pub bonus_cafe_point: i32,
    pub bonus_item_point: i32,
    pub bonus_event_point: i32,
    pub bonus_battle_pass: i32,
    pub ar: [i32; 2],
    pub smg: [i32; 2],
    pub sr: [i32; 2],
    pub sg: [i32; 2],
    pub mg: [i32; 2],
    pub shd: [i32; 2],
    pub item_usages: Vec<i32>,
    pub start_time: i64,
    pub pre_load_date: i64,
    pub pre_start_date: i64,
    pub timing: Option<TimerHandle>,
    pub timing_gen: u64,
    pub death_at: i64,
    pub respawn_timer: Option<TimerHandle>,
    pub respawn_gen: u64,
    pub strikes: i32,
    pub guard_log_at: i64,
}

impl SlotModel {
    pub fn new(id: i32) -> Self {
        Self {
            id,
            team: id % 2,
            state: SLOT_STATE_EMPTY,
            player_id: 0,
            equipment: None,
            death_state: DEAD_ALIVE,
            first_respawn: true,
            ping: 5,
            latency: 0,
            fail_latency_times: 0,
            is_playing: 0,
            spec_gm: false,
            stealth: false,
            view_type: 0,
            spectator: false,
            with_host: false,
            check: false,
            is_mercenary: false,
            missions_completed: false,
            missions: None,
            ai_level: 0,
            score: 0,
            all_kills: 0,
            all_deaths: 0,
            all_assists: 0,
            all_headshots: 0,
            kills_on_life: 0,
            last_kill_state: 0,
            repeat_last_state: false,
            pass_sequence: 0,
            spawns_count: 0,
            objects: 0,
            earned_exp: 0,
            damage_bar1: 0,
            damage_bar2: 0,
            exp: 0,
            gold: 0,
            cash: 0,
            season_point: 0,
            bonus_season_point: 0,
            bonus_flags: 0,
            bonus_cafe_exp: 0,
            bonus_item_exp: 0,
            bonus_event_exp: 0,
            bonus_cafe_point: 0,
            bonus_item_point: 0,
            bonus_event_point: 0,
            bonus_battle_pass: 0,
            ar: [0; 2],
            smg: [0; 2],
            sr: [0; 2],
            sg: [0; 2],
            mg: [0; 2],
            shd: [0; 2],
            item_usages: Vec::new(),
            start_time: 0,
            pre_load_date: 0,
            pre_start_date: 0,
            timing: None,
            timing_gen: 0,
            death_at: 0,
            respawn_timer: None,
            respawn_gen: 0,
            strikes: 0,
            guard_log_at: 0,
        }
    }

    pub fn flag(&self) -> u32 {
        1u32 << (self.id as u32)
    }

    pub fn client_state(&self) -> i32 {
        if self.state == SLOT_STATE_PLAYING {
            return SLOT_STATE_PLAYING;
        }
        if self.state == SLOT_STATE_BATTLE {
            if self.is_playing == 2 {
                return 19;
            }
            return 16;
        }
        if self.state >= 9 {
            return self.state + 3;
        }
        self.state
    }

    pub fn stop_timing(&mut self) {
        self.timing_gen = self.timing_gen.wrapping_add(1);
        if let Some(mut t) = self.timing.take() {
            t.stop();
        }
    }

    pub fn stop_respawn_timer(&mut self) {
        self.respawn_gen = self.respawn_gen.wrapping_add(1);
        if let Some(mut t) = self.respawn_timer.take() {
            t.stop();
        }
    }

    pub fn reset_slot(&mut self) {
        self.stop_timing();
        self.death_state = DEAD_ALIVE;
        self.ping = 5;
        self.latency = 0;
        self.fail_latency_times = 0;
        self.score = 0;
        self.all_kills = 0;
        self.all_deaths = 0;
        self.all_assists = 0;
        self.all_headshots = 0;
        self.kills_on_life = 0;
        self.last_kill_state = 0;
        self.pass_sequence = 0;
        self.spawns_count = 0;
        self.objects = 0;
        self.earned_exp = 0;
        self.damage_bar1 = 0;
        self.damage_bar2 = 0;
        self.exp = 0;
        self.gold = 0;
        self.cash = 0;
        self.season_point = 0;
        self.bonus_season_point = 0;
        self.bonus_flags = 0;
        self.bonus_cafe_exp = 0;
        self.bonus_item_exp = 0;
        self.bonus_event_exp = 0;
        self.bonus_cafe_point = 0;
        self.bonus_item_point = 0;
        self.bonus_event_point = 0;
        self.bonus_battle_pass = 0;
        self.is_playing = 0;
        self.ai_level = 0;
        self.check = false;
        self.spec_gm = self.stealth;
        self.with_host = false;
        self.spectator = false;
        self.repeat_last_state = false;
        self.missions_completed = false;
        self.first_respawn = true;
        self.missions = None;
        self.item_usages.clear();
        self.stop_respawn_timer();
        self.death_at = 0;
        self.strikes = 0;
        self.ar = [0; 2];
        self.smg = [0; 2];
        self.sr = [0; 2];
        self.sg = [0; 2];
        self.mg = [0; 2];
        self.shd = [0; 2];
    }

    pub fn in_battle_time(&self, now_ms: i64) -> f64 {
        if self.start_time == 0 {
            return 0.0;
        }
        (now_ms - self.start_time) as f64 / 1000.0
    }
}

pub trait RoomServices: Send + Sync {
    fn get_account(&self, pid: i64) -> Option<AccountHandle>;
    fn send(&self, a: &AccountHandle, b: &[u8]);
    fn send_pid(&self, pid: i64, b: &[u8]) {
        if let Some(a) = self.get_account(pid) {
            self.send(&a, b);
        }
    }
    fn update_status(&self, a: &AccountHandle);
}

pub struct ClanMatchRef {
    pub teams: [Option<Arc<Mutex<ClanTeam>>>; 2],
}

#[derive(Debug, Clone, Default)]
pub struct RoomSlotRewards {
    pub slots: [i32; 5],
    pub items: [i32; 5],
}

#[derive(Debug, Clone, Default)]
pub struct BattleSlotSummary {
    pub id: i32,
    pub team: i32,
    pub missions_completed: bool,
    pub item_usages: Vec<i32>,
    pub all_kills: i32,
    pub all_deaths: i32,
    pub all_headshots: i32,
}

impl SlotModel {
    pub fn battle_summary(&self) -> BattleSlotSummary {
        BattleSlotSummary {
            id: self.id,
            team: self.team,
            missions_completed: self.missions_completed,
            item_usages: self.item_usages.clone(),
            all_kills: self.all_kills,
            all_deaths: self.all_deaths,
            all_headshots: self.all_headshots,
        }
    }
}

pub struct Room {
    pub room_id: i32,
    pub channel: Arc<Channel>,
    pub svc: Arc<dyn RoomServices>,
    pub mgr: Option<Weak<GameManager>>,
    pub maps: Option<Arc<MapStore>>,
    pub(crate) self_ref: Option<Weak<Mutex<Room>>>,

    pub slots: [SlotModel; 18],
    pub channel_id: i32,
    pub channel_type: i32,
    pub server_id: i32,
    pub name: String,
    pub password: String,
    pub map_name: String,
    pub leader_name: String,
    pub map_id: i32,
    pub rule: i32,
    pub stage: i32,
    pub room_type: i32,
    pub state: i32,
    pub leader: i32,
    pub leader_addr: [u8; 4],
    pub ping: i32,
    pub weapons_flag: i32,
    pub flag: i32,
    pub new_int: i32,
    pub kill_time: i32,
    pub limit: i32,
    pub watch_rule_flag: i32,
    pub balance_type: i32,
    pub random_maps: [u8; 24],
    pub countdown_ig: i32,
    pub kill_cam: i32,
    pub ai_count: i32,
    pub ai_level: i32,
    pub ai_type: i32,
    pub ingame_ai_level: i32,
    pub count_players: i32,
    pub count_max_slots: i32,
    pub rounds: i32,
    pub t_rex: i32,
    pub seed: u32,
    pub unique_room_id: u32,
    pub fr_kills: i32,
    pub fr_deaths: i32,
    pub fr_assists: i32,
    pub ct_kills: i32,
    pub ct_deaths: i32,
    pub ct_assists: i32,
    pub fr_rounds: i32,
    pub ct_rounds: i32,
    pub fr_dino: i32,
    pub ct_dino: i32,
    pub spawns_count: i32,
    pub bar1: i32,
    pub bar2: i32,
    pub time_room: i32,
    pub battle_start: i64,
    pub match_start: i64,
    pub actors: HashMap<i64, bool>,
    pub start_tick: i64,
    pub start_date: u32,
    pub swap_round: bool,
    pub pre_match_cd: bool,
    pub blocked_clan: bool,
    pub changing_slots: bool,
    pub competitive: bool,
    pub round_ending: bool,
    pub active_c4: bool,
    pub clan_match: Option<ClanMatchRef>,
    pub last_change_team: i64,
    pub last_ping_sync: i64,
    pub kicked_players_host: HashMap<i64, i64>,
    pub kicked_players_vote: Vec<i64>,
    pub ping_reports: HashMap<i32, Vec<u8>>,
    pub request_room_master: Vec<i64>,
    pub last_seat: HashMap<i64, i32>,
    pub slot_rewards: Option<RoomSlotRewards>,

    pub countdown_timer: Option<TimerHandle>,
    pub countdown_gen: u64,
    pub countdown_end: i64,
    pub pre_match_timer: Option<TimerHandle>,
    pub pre_match_gen: u64,
    pub round_timer: Option<TimerHandle>,
    pub round_timer_gen: u64,
    pub bomb_timer: Option<TimerHandle>,
    pub bomb_gen: u64,
    pub bomb_end_at: i64,
    pub bomb_site: i32,
    pub bomb_pos: [f32; 3],
    pub bomb_slot: i32,
    pub bomb_sync_task: Option<TimerHandle>,
    pub bomb_sync_gen: u64,
    pub bomb_fuse_ms: u64,
    pub bomb_sync_ms: u64,
    pub round_restart_ms: u64,
    pub team_swap_start_ms: u64,

    pub active_vote: Option<RoomVote>,
    pub cooldowns: HashMap<String, i64>,
    pub chat_ring: Vec<ChatLine>,
    pub reported: HashMap<String, bool>,
    pub destroyed: bool,
}

pub type RoomModel = Room;

impl Room {
    pub fn new(
        room_id: i32,
        channel: Arc<Channel>,
        svc: Arc<dyn RoomServices>,
        mgr: Option<Weak<GameManager>>,
        maps: Option<Arc<MapStore>>,
    ) -> Self {
        let now_ms = Utc::now().timestamp_millis();
        let ch_id = channel.id;
        let ch_type = channel.channel_type;
        let srv_id = channel.server_id;
        let unique_room_id = (((srv_id & 0xff) << 20) | ((ch_id & 0xff) << 12) | (room_id & 0xfff)) as u32;
        Self {
            room_id,
            channel,
            svc,
            mgr,
            maps,
            self_ref: None,
            slots: std::array::from_fn(|i| SlotModel::new(i as i32)),
            channel_id: ch_id,
            channel_type: ch_type,
            server_id: srv_id,
            name: String::new(),
            password: String::new(),
            map_name: String::new(),
            leader_name: String::new(),
            map_id: 0,
            rule: 0,
            stage: 0,
            room_type: 0,
            state: ROOM_STATE_READY,
            leader: 0,
            leader_addr: [0; 4],
            ping: 5,
            weapons_flag: 0,
            flag: 0,
            new_int: 0,
            kill_time: 0,
            limit: 0,
            watch_rule_flag: 0,
            balance_type: 0,
            random_maps: [0; 24],
            countdown_ig: 5,
            kill_cam: 0,
            ai_count: 1,
            ai_level: 9,
            ai_type: 0,
            ingame_ai_level: 0,
            count_players: 0,
            count_max_slots: 0,
            rounds: 1,
            t_rex: -1,
            seed: 0,
            unique_room_id,
            fr_kills: 0,
            fr_deaths: 0,
            fr_assists: 0,
            ct_kills: 0,
            ct_deaths: 0,
            ct_assists: 0,
            fr_rounds: 0,
            ct_rounds: 0,
            fr_dino: 0,
            ct_dino: 0,
            spawns_count: 0,
            bar1: 0,
            bar2: 0,
            time_room: 0,
            battle_start: 0,
            match_start: 0,
            actors: HashMap::new(),
            start_tick: 0,
            start_date: 0,
            swap_round: false,
            pre_match_cd: false,
            blocked_clan: false,
            changing_slots: false,
            competitive: false,
            round_ending: false,
            active_c4: false,
            clan_match: None,
            last_change_team: now_ms,
            last_ping_sync: now_ms,
            kicked_players_host: HashMap::new(),
            kicked_players_vote: Vec::new(),
            ping_reports: HashMap::new(),
            request_room_master: Vec::new(),
            last_seat: HashMap::new(),
            slot_rewards: None,
            countdown_timer: None,
            countdown_gen: 0,
            countdown_end: 0,
            pre_match_timer: None,
            pre_match_gen: 0,
            round_timer: None,
            round_timer_gen: 0,
            bomb_timer: None,
            bomb_gen: 0,
            bomb_end_at: 0,
            bomb_site: 0,
            bomb_pos: [0.0; 3],
            bomb_slot: 0,
            bomb_sync_task: None,
            bomb_sync_gen: 0,
            bomb_fuse_ms: 42_000,
            bomb_sync_ms: 1_000,
            round_restart_ms: 8_000,
            team_swap_start_ms: 5_250,
            active_vote: None,
            cooldowns: HashMap::new(),
            chat_ring: Vec::new(),
            reported: HashMap::new(),
            destroyed: false,
        }
    }

    pub fn new_shared(
        room_id: i32,
        channel: Arc<Channel>,
        svc: Arc<dyn RoomServices>,
        mgr: Option<Weak<GameManager>>,
        maps: Option<Arc<MapStore>>,
    ) -> Arc<Mutex<Self>> {
        let rm = Arc::new(Mutex::new(Self::new(room_id, channel, svc, mgr, maps)));
        let weak = Arc::downgrade(&rm);
        rm.lock().self_ref = Some(weak);
        rm
    }

    pub fn room_arc(&self) -> Option<Arc<Mutex<Self>>> {
        self.self_ref.as_ref().and_then(Weak::upgrade)
    }

    pub fn mgr_arc(&self) -> Option<Arc<GameManager>> {
        self.mgr.as_ref().and_then(Weak::upgrade)
    }

    pub fn generate_seed(&mut self) {
        self.seed = (((self.map_id & 0xff) << 20)
            | ((self.rule & 0xff) << 12)
            | (self.room_type & 0xfff)) as u32;
    }

    pub fn get_flag(&mut self) -> i32 {
        let mut f = 0;
        if (self.flag & STAGE_FLAG_TEAM_SWAP) != 0 {
            f += 1;
        }
        if (self.flag & STAGE_FLAG_RANDOM_MAP) != 0 {
            f += 2;
        }
        if (self.flag & STAGE_FLAG_PASSWORD) != 0 || !self.password.is_empty() {
            f += 4;
        }
        if (self.flag & STAGE_FLAG_OBSERVER_MODE) != 0 {
            f += 8;
        }
        if (self.flag & STAGE_FLAG_REAL_IP) != 0 {
            f += 16;
        }
        if (self.flag & STAGE_FLAG_OBSERVER) != 0 {
            f += 64;
        }
        if (self.flag & STAGE_FLAG_INTER_ENTER) != 0
            || (self.limit > 0 && self.state > ROOM_STATE_READY)
        {
            f += 128;
        }
        self.flag = f;
        f
    }

    pub fn is_bot_mode(&self) -> bool {
        self.stage == 2 || self.stage == 4 || self.stage == 6
    }

    pub fn is_dino_mode(&self, t: &str) -> bool {
        match t {
            "DE" => self.room_type == ROOM_COND_BOSS,
            "CC" => self.room_type == ROOM_COND_CROSS_COUNTER,
            _ => {
                self.room_type == ROOM_COND_BOSS
                    || self.room_type == ROOM_COND_CROSS_COUNTER
            }
        }
    }

    pub fn is_preparing(&self) -> bool {
        self.state >= ROOM_STATE_LOADING
    }

    pub fn is_starting_match(&self) -> bool {
        self.state > ROOM_STATE_READY
    }

    pub fn this_mode_have_cd(&self) -> bool {
        matches!(
            self.room_type,
            ROOM_COND_BOMB
                | ROOM_COND_ANNIHILATION
                | ROOM_COND_BOSS
                | ROOM_COND_CROSS_COUNTER
                | ROOM_COND_CONVOY
                | ROOM_COND_ACE
        )
    }

    pub fn this_mode_have_rounds(&self) -> bool {
        matches!(
            self.room_type,
            ROOM_COND_BOMB
                | ROOM_COND_DESTROY
                | ROOM_COND_ANNIHILATION
                | ROOM_COND_DEFENSE
                | ROOM_COND_CONVOY
                | ROOM_COND_ACE
        )
    }

    pub fn is_team_swap(&self) -> bool {
        (self.flag & STAGE_FLAG_TEAM_SWAP) != 0
    }

    pub fn validate_team(&self, team: i32, costume: i32) -> i32 {
        if self.room_type == ROOM_COND_FREE_FOR_ALL {
            return costume;
        }
        if self.swap_round && self.is_team_swap() {
            return if team == 0 { 1 } else { 0 };
        }
        team
    }

    pub fn map_store(&self) -> Option<Arc<MapStore>> {
        if let Some(m) = &self.maps {
            return Some(Arc::clone(m));
        }
        self.mgr_arc().map(|m| Arc::clone(&m.maps))
    }

    pub fn set_slot_count(&mut self, mut count: i32, is_create: bool, is_update: bool) {
        let Some(ms) = self.map_store() else {
            return;
        };
        let Some(ml) = ms.get_map_limit(self.map_id, self.rule) else {
            return;
        };
        if count > ml.limit {
            count = ml.limit;
        }
        if self.room_type == ROOM_COND_TUTORIAL {
            count = 1;
        }
        if self.is_bot_mode() {
            count = 8;
        }
        if count <= 0 {
            count = 1;
        }
        if is_create {
            for s in &mut self.slots {
                if s.id >= count && s.id != 16 && s.id != 17 {
                    s.state = SLOT_STATE_CLOSE;
                }
            }
        } else if is_update && !self.is_bot_mode() {
            for s in &mut self.slots {
                if s.id >= 16 {
                    continue;
                }
                if s.id >= count && s.state == SLOT_STATE_EMPTY && s.player_id == 0 {
                    s.state = SLOT_STATE_CLOSE;
                } else if s.id < count && s.state == SLOT_STATE_CLOSE {
                    s.state = SLOT_STATE_EMPTY;
                }
            }
        }
        if is_update {
            self.update_slots_info();
        }
    }

    pub fn get_slot_count(&self) -> i32 {
        self.slots
            .iter()
            .filter(|s| s.id < 16 && s.state != SLOT_STATE_CLOSE)
            .count() as i32
    }

    pub fn get_slot(&self, i: i32) -> Option<&SlotModel> {
        if (0..18).contains(&i) {
            Some(&self.slots[i as usize])
        } else {
            None
        }
    }

    pub fn get_slot_mut(&mut self, i: i32) -> Option<&mut SlotModel> {
        if (0..18).contains(&i) {
            Some(&mut self.slots[i as usize])
        } else {
            None
        }
    }

    pub fn get_count_players(&self) -> i32 {
        let mut n = 0;
        for s in &self.slots {
            if s.player_id > 0 {
                if let Some(a) = self.svc.get_account(s.player_id) {
                    if a.lock().slot_id != -1 {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    pub fn get_visible_players(&self) -> i32 {
        let mut n = 0;
        for s in &self.slots {
            if s.player_id > 0 && !s.stealth {
                if let Some(a) = self.svc.get_account(s.player_id) {
                    if a.lock().slot_id != -1 {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    pub fn get_all_players(&self, state: i32, typ: i32, exc: &[i32]) -> Vec<AccountHandle> {
        let mut out = Vec::new();
        for s in &self.slots {
            if s.player_id <= 0 {
                continue;
            }
            if exc.contains(&s.id) {
                continue;
            }
            if state >= 0 {
                if typ == 0 && s.state != state {
                    continue;
                }
                if typ != 0 && s.state <= state {
                    continue;
                }
            }
            if let Some(a) = self.svc.get_account(s.player_id) {
                if a.lock().slot_id != -1 {
                    out.push(a);
                }
            }
        }
        out
    }

    pub fn get_all_players_except_pid(&self, pid: i64) -> Vec<AccountHandle> {
        self.get_all_players(-1, 0, &[])
            .into_iter()
            .filter(|a| a.lock().player_id != pid)
            .collect()
    }

    pub fn get_playing_players(&self, team: i32, state: i32, typ: i32, exc: i32) -> i32 {
        let mut n = 0;
        for s in &self.slots {
            if s.player_id <= 0 || s.id == exc || s.spec_gm {
                continue;
            }
            if typ == 0 && s.state != state {
                continue;
            }
            if typ != 0 && s.state <= state {
                continue;
            }
            if team != TEAM_DRAW && s.team != team {
                continue;
            }
            if let Some(a) = self.svc.get_account(s.player_id) {
                if a.lock().slot_id != -1 {
                    n += 1;
                }
            }
        }
        n
    }

    pub fn get_ready_players(&self) -> i32 {
        let mut n = 0;
        for s in &self.slots {
            if s.state < SLOT_STATE_READY || s.equipment.is_none() {
                continue;
            }
            if let Some(a) = self.svc.get_account(s.player_id) {
                if a.lock().slot_id == s.id {
                    n += 1;
                }
            }
        }
        n
    }

    pub fn get_leader(&mut self) -> Option<AccountHandle> {
        if self.get_all_players(-1, 0, &[]).is_empty() {
            return None;
        }
        if self.leader == -1 {
            self.set_new_leader(-1, SLOT_STATE_EMPTY, -1, false);
        }
        if self.leader < 0 || self.leader >= 18 {
            return None;
        }
        let pid = self.slots[self.leader as usize].player_id;
        self.svc.get_account(pid)
    }

    pub fn set_new_leader(&mut self, slot: i32, floor: i32, old: i32, update: bool) {
        if slot != -1 {
            self.leader = slot;
        } else {
            for x in &self.slots {
                if x.id != old && x.player_id > 0 && x.state > floor && !x.spec_gm {
                    self.leader = x.id;
                    break;
                }
            }
        }
        if self.leader >= 0
            && self.leader < 18
            && self.slots[self.leader as usize].state == SLOT_STATE_READY
        {
            self.slots[self.leader as usize].state = SLOT_STATE_NORMAL;
        }
        if update {
            self.update_slots_info();
        }
    }

    pub fn change_slot_state(&mut self, slot_idx: i32, st: i32, send: bool) {
        let Some(s) = self.get_slot_mut(slot_idx) else {
            return;
        };
        if s.state == st {
            return;
        }
        s.state = st;
        if st == SLOT_STATE_EMPTY || st == SLOT_STATE_CLOSE {
            s.player_id = 0;
        }
        if send {
            self.update_slots_info();
        }
    }

    pub fn add_player(&mut self, p: &AccountHandle, team: i32) -> i32 {
        let pid = p.lock().player_id;
        let is_free = |x: &SlotModel| x.id < 16 && x.player_id == 0 && x.state == SLOT_STATE_EMPTY;

        let mut picked_idx: Option<usize> = None;
        if let Some(was) = self.last_seat.remove(&pid) {
            if self.state >= ROOM_STATE_LOADING {
                if (0..16).contains(&was) && is_free(&self.slots[was as usize]) {
                    picked_idx = Some(was as usize);
                } else {
                    for (idx, x) in self.slots.iter().enumerate() {
                        if is_free(x) && x.team == was % 2 {
                            picked_idx = Some(idx);
                            break;
                        }
                    }
                }
            }
        }
        if picked_idx.is_none() {
            for (idx, x) in self.slots.iter().enumerate() {
                if is_free(x) && (team < 0 || x.team == team) {
                    picked_idx = Some(idx);
                    break;
                }
            }
        }
        let Some(idx) = picked_idx else {
            return -1;
        };

        let eq = {
            let mut acc = p.lock();
            acc.room_id = Some(self.unique_room_id);
            acc.slot_id = self.slots[idx].id;
            acc.status.room_id = (self.room_id & 0xff) as u8;
            acc.equipment.clone()
        };

        self.slots[idx].player_id = pid;
        self.slots[idx].state = SLOT_STATE_NORMAL;
        self.slots[idx].equipment = Some(eq);

        if let (Some(mgr), Some(rm_arc)) = (self.mgr_arc(), self.room_arc()) {
            mgr.set_player_room(pid, rm_arc);
        }
        self.svc.update_status(p);
        self.channel.remove_from_lobby(p);
        self.slots[idx].id
    }

    pub fn add_stealth_player(&mut self, p: &AccountHandle) -> i32 {
        let mut picked_idx: Option<usize> = None;
        for (idx, x) in self.slots.iter().enumerate() {
            if x.id >= 16 && x.player_id == 0 && x.state == SLOT_STATE_EMPTY {
                picked_idx = Some(idx);
                break;
            }
        }
        let Some(idx) = picked_idx else {
            return -1;
        };

        let (pid, eq) = {
            let mut acc = p.lock();
            acc.room_id = Some(self.unique_room_id);
            acc.slot_id = self.slots[idx].id;
            acc.status.room_id = (self.room_id & 0xff) as u8;
            (acc.player_id, acc.equipment.clone())
        };

        self.slots[idx].player_id = pid;
        self.slots[idx].state = SLOT_STATE_NORMAL;
        self.slots[idx].spec_gm = true;
        self.slots[idx].stealth = true;
        self.slots[idx].view_type = 2;
        self.slots[idx].equipment = Some(eq);

        if let (Some(mgr), Some(rm_arc)) = (self.mgr_arc(), self.room_arc()) {
            mgr.set_player_room(pid, rm_arc);
        }
        self.svc.update_status(p);
        self.channel.remove_from_lobby(p);
        self.slots[idx].id
    }

    pub fn may_signal(&self, role: &str, slot: i32, player_id: i64) -> bool {
        if self.state < ROOM_STATE_LOADING || self.state > ROOM_STATE_BATTLE_END {
            return false;
        }
        let Some(s) = self.get_slot(slot) else {
            return false;
        };
        if s.player_id <= 0 || s.player_id != player_id || s.state < SLOT_STATE_LOAD {
            return false;
        }
        let Some(a) = self.svc.get_account(s.player_id) else {
            return false;
        };
        let (a_room_id, a_slot) = {
            let guard = a.lock();
            (guard.room_id, guard.slot_id)
        };
        if a_room_id != Some(self.unique_room_id) || a_slot != slot {
            return false;
        }
        role == "guest" || self.leader == slot
    }

    pub fn send_to_players(&self, b: &[u8], list: &[AccountHandle]) {
        if b.is_empty() {
            return;
        }
        for a in list {
            self.svc.send(a, b);
        }
    }

    pub fn update_slots_info(&mut self) {
        let all = self.get_all_players(-1, 0, &[]);
        let has_stealth = self.slots.iter().any(|s| s.stealth);
        if !has_stealth {
            let pkt = slot_info_ack(self, false);
            self.send_to_players(&pkt, &all);
            return;
        }
        let mut gm_list = Vec::new();
        let mut norm_list = Vec::new();
        for a in all {
            if a.lock().is_gm() {
                gm_list.push(a);
            } else {
                norm_list.push(a);
            }
        }
        if !gm_list.is_empty() {
            let pkt = slot_info_ack(self, false);
            self.send_to_players(&pkt, &gm_list);
        }
        if !norm_list.is_empty() {
            let pkt = slot_info_ack(self, true);
            self.send_to_players(&pkt, &norm_list);
        }
    }

    pub fn send_about_slot(&self, slot_id: i32, b: &[u8], list: &[AccountHandle]) {
        if let Some(s) = self.get_slot(slot_id) {
            if s.stealth {
                let gm_list: Vec<AccountHandle> = list
                    .iter()
                    .filter(|a| a.lock().is_gm())
                    .cloned()
                    .collect();
                self.send_to_players(b, &gm_list);
                return;
            }
        }
        self.send_to_players(b, list);
    }

    pub fn update_room_info(&mut self) {
        self.generate_seed();
        let pkt = change_room_info_ack(self);
        let players = self.get_all_players(-1, 0, &[]);
        self.send_to_players(&pkt, &players);
    }

    pub fn get_in_battle_time(&self) -> i32 {
        if self.battle_start == 0
            || (self.state != ROOM_STATE_BATTLE && self.state != ROOM_STATE_PRE_BATTLE)
        {
            return 0;
        }
        let sec = ((Utc::now().timestamp_millis() - self.battle_start) / 1000) as i32;
        sec.max(0)
    }

    pub fn get_in_battle_time_left(&self) -> i32 {
        let idx = ((self.kill_time >> 4) & 15) as usize;
        let mins = TIMES.get(idx).copied().unwrap_or(10);
        mins * 60 - self.get_in_battle_time()
    }

    pub fn countdown_time_left(&self) -> i32 {
        if self.countdown_timer.is_none() {
            return 0;
        }
        let sec = ((self.countdown_end - Utc::now().timestamp_millis()) / 1000) as i32;
        sec.max(0)
    }

    pub fn get_slots_flag(&self, no_spectators: bool, missions: bool) -> u32 {
        let mut f = 0u32;
        for s in &self.slots {
            if s.state < SLOT_STATE_LOAD {
                continue;
            }
            if no_spectators && s.spectator {
                continue;
            }
            if missions && !s.missions_completed {
                continue;
            }
            f += s.flag();
        }
        f
    }

    pub fn stop_bomb(&mut self) {
        self.bomb_gen = self.bomb_gen.wrapping_add(1);
        if let Some(mut t) = self.bomb_timer.take() {
            t.stop();
        }
        self.bomb_sync_gen = self.bomb_sync_gen.wrapping_add(1);
        if let Some(mut t) = self.bomb_sync_task.take() {
            t.stop();
        }
        self.active_c4 = false;
    }

    pub fn stop_timers(&mut self) {
        self.countdown_gen = self.countdown_gen.wrapping_add(1);
        if let Some(mut t) = self.countdown_timer.take() {
            t.stop();
        }
        self.pre_match_gen = self.pre_match_gen.wrapping_add(1);
        if let Some(mut t) = self.pre_match_timer.take() {
            t.stop();
        }
        self.round_timer_gen = self.round_timer_gen.wrapping_add(1);
        if let Some(mut t) = self.round_timer.take() {
            t.stop();
        }
        self.stop_bomb();
    }

    pub fn run_battle_end_hooks(&mut self) {
        self.chat_ring.clear();
        if let Some(mut v) = self.active_vote.take() {
            if let Some(mut t) = v.timer.take() {
                t.stop();
            }
        }
        self.cooldowns.clear();
        self.ping_reports.clear();
        self.reported.clear();
    }

    pub fn run_slot_left_hooks(&mut self, slot_id: i32) {
        let should_cancel = if let Some(v) = &self.active_vote {
            (slot_id == v.creator || slot_id == v.victim) && self.state == ROOM_STATE_BATTLE
        } else {
            false
        };
        if should_cancel {
            cancel_vote_locked(self);
        }
    }
}
