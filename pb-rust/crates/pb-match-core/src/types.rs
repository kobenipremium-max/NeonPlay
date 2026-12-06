use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::data::EffectData;

pub const BAREFIST_ID: i32 = 323001;

pub const PART_RATE_MAX: f64 = 1.2;
pub const WEB_PART_RATE_MAX: f64 = 1.3;
pub const DAMAGE_UP_MAX: f64 = 0.1;
pub const HEAD_DAMAGE_MAX: i32 = 255;
pub const FIRE_SPEED_TITLE_MAX: f64 = 0.01;
pub const FIRE_DELAY_MIN: f64 = 0.06;
pub const FIRE_RATE_SLACK: f64 = 0.15;
pub const FIRE_WINDOW_MS: i64 = 1000;
pub const STRIKE_WINDOW_MS: i64 = 60000;
pub const WARN_EVERY_MS: i64 = 5000;

pub const HIT_PART_UNK: i32 = 0;
pub const HIT_PART_ALL: i32 = 1;
pub const HIT_PART_HEAD: i32 = 14;

pub const DEATH_UNK: i32 = 0;
pub const DEATH_DEFAULT: i32 = 1;
pub const DEATH_BOOM: i32 = 2;
pub const DEATH_HEADSHOT: i32 = 3;
pub const DEATH_FALLING: i32 = 4;
pub const DEATH_OBJECT_EXPLOSION: i32 = 5;
pub const DEATH_FAST_OBJECT: i32 = 6;
pub const DEATH_POISON: i32 = 7;
pub const DEATH_TRAMPLED: i32 = 8;
pub const DEATH_HOWL: i32 = 9;
pub const DEATH_MEDICAL_KIT: i32 = 10;

pub const HIT_TYPE_NORMAL: i32 = 0;
pub const HIT_TYPE_HEADSHOT_CRITICAL: i32 = 1;
pub const HIT_TYPE_HEADSHOT_PROTECTION: i32 = 2;
pub const HIT_TYPE_HELMET_PROTECTION: i32 = 3;
pub const HIT_TYPE_WEB_FINAL_DAMAGE: i32 = 4;

pub const OBJ_TYPE_NOTHING: i32 = 0;
pub const OBJ_TYPE_USER: i32 = 1;
pub const OBJ_TYPE_USER_OBJECT: i32 = 2;
pub const OBJ_TYPE_OBJECT: i32 = 3;

pub const ROOM_COND_DEATH_MATCH: i32 = 4;
pub const ROOM_COND_BOMB: i32 = 8;
pub const ROOM_COND_DESTROY: i32 = 12;
pub const ROOM_COND_DEFENSE: i32 = 20;
pub const ROOM_COND_BOSS: i32 = 28;

pub const MAP_RULE_HEAD_HUNTER: i32 = 32;
pub const MAP_RULE_CHAOS: i32 = 80;

pub const CLASS_DINO: i32 = 19;

pub const TEAM_FR: i32 = 0;
pub const TEAM_CT: i32 = 1;
pub const TEAM_DRAW: i32 = 2;

pub const WS_PRIMARY: u32 = 0;
pub const WS_SECONDARY: u32 = 16;
pub const WS_MELEE: u32 = 32;
pub const WS_EXPLOSIVE: u32 = 48;
pub const WS_SPECIAL: u32 = 64;
pub const WS_MISSION: u32 = 80;
pub const WS_DUAL: u32 = 128;
pub const WS_EXT: u32 = 144;

pub const ACTION_UNK_2048: u32 = 2048;
pub const ACTION_UNK_4096: u32 = 4096;

pub const HELI_IN_MOVE: u32 = 16;
pub const HELI_STOPPED: u32 = 128;

pub const BOMB_FLAG_START: i32 = 1;
pub const BOMB_FLAG_STOP: i32 = 2;
pub const BOMB_FLAG_DEFUSE: i32 = 4;

pub const RELIABLE_EVENTS_MASK: u32 = pb_proto_matchudp::actions::EV_HIT_DATA
    | pb_proto_matchudp::actions::EV_GRENADE_HIT
    | pb_proto_matchudp::actions::EV_SUICIDE
    | pb_proto_matchudp::actions::EV_DROP_WEAPON
    | pb_proto_matchudp::actions::EV_GET_WEAPON_FOR_CLIENT
    | pb_proto_matchudp::actions::EV_RADIO_CHAT
    | pb_proto_matchudp::actions::EV_MISSION_DATA
    | pb_proto_matchudp::actions::EV_USE_OBJECT
    | pb_proto_matchudp::actions::EV_CHARA_FIRE_N_HIT_DATA
    | pb_proto_matchudp::actions::EV_GET_WEAPON_FOR_HOST
    | pb_proto_matchudp::actions::EV_FIRE_DATA_ON_OBJECT
    | pb_proto_matchudp::actions::EV_FIRE_N_HIT_DATA_ON_OBJECT
    | pb_proto_matchudp::actions::EV_SEIZE_DATA_FOR_CLIENT
    | pb_proto_matchudp::actions::EV_WEAPON_SYNC;

#[derive(Debug, Clone)]
pub struct MatchConfig {
    pub udp_version: String,
    pub anti_script: bool,
    pub check_loadout: bool,
    pub fire_rate_cap: bool,
    pub strike_limit: usize,
    pub use_max_ammo_in_drop: bool,
    pub max_drop_wpn_count: i32,
    pub use_hit_marker: bool,
    pub send_ping_sync: bool,
    pub send_fail_msg: bool,
    pub plant_duration: f64,
    pub defuse_duration: f64,
    pub barefist_only: bool,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            udp_version: "-31247.1733".to_string(),
            anti_script: true,
            check_loadout: true,
            fire_rate_cap: true,
            strike_limit: 30,
            use_max_ammo_in_drop: false,
            max_drop_wpn_count: 25,
            use_hit_marker: false,
            send_ping_sync: true,
            send_fail_msg: true,
            plant_duration: 5.0,
            defuse_duration: 7.0,
            barefist_only: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Half3 {
    pub x: u16,
    pub y: u16,
    pub z: u16,
}

#[derive(Debug, Clone)]
pub struct AnimModel {
    pub id: i32,
    pub duration: f64,
    pub next_anim: i32,
    pub other_obj: i32,
    pub other_anim: i32,
}

#[derive(Debug, Clone)]
pub struct ObjectModel {
    pub id: i32,
    pub life: i32,
    pub animation: i32,
    pub ultra_sync: i32,
    pub update_id: i32,
    pub need_sync: bool,
    pub destroyable: bool,
    pub no_insta_sync: bool,
    pub animations: Vec<AnimModel>,
    pub effects: Vec<EffectData>,
}

impl ObjectModel {
    pub fn check_destroy_state(&self, life: i32) -> i32 {
        for eff in self.effects.iter().rev() {
            if eff.life >= life {
                return eff.id;
            }
        }
        0
    }
}

#[derive(Debug, Clone)]
pub struct ObjectInfo {
    pub id: i32,
    pub life: i32,
    pub destroy_state: i32,
    pub animation: Option<AnimModel>,
    pub use_date: i64,
    pub model: Option<Arc<ObjectModel>>,
}

#[derive(Debug, Clone)]
pub struct BombPoint {
    pub position: Half3,
    pub every_where: bool,
}

#[derive(Debug, Clone)]
pub struct MapModel {
    pub id: i32,
    pub objects: Vec<Arc<ObjectModel>>,
    pub bombs: Vec<BombPoint>,
}

#[derive(Debug, Clone, Default)]
pub struct Equipment {
    pub wpn_primary: i32,
    pub wpn_secondary: i32,
    pub wpn_melee: i32,
    pub wpn_explosive: i32,
    pub wpn_special: i32,
    pub accessory: i32,
}

#[derive(Debug, Clone)]
pub struct PlayerModel {
    pub slot: usize,
    pub team: i32,
    pub life: i32,
    pub max_life: i32,
    pub player_id_by_user: i32,
    pub player_id_by_srv: i32,
    pub respawn_by_user: i32,
    pub respawn_by_srv: i32,
    pub ping: i32,
    pub latency: i32,
    pub weapon_id: i32,
    pub accessory: i32,
    pub extensions: i32,
    pub plant_duration: f64,
    pub defuse_duration: f64,
    pub c4_time: f32,
    pub position: Half3,
    pub last_pos: Half3,
    pub last_pos_at: i64,
    pub respawn_grace_until: i64,
    pub client: String,
    pub player_id: i64,
    pub is_gm: bool,
    pub restore_keep: bool,
    pub start_time: i64,
    pub last_ping: i64,
    pub last_die: i64,
    pub c4_first: i64,
    pub equip: Option<Equipment>,
    pub loadout: Option<HashSet<i32>>,
    pub weapon_class: i32,
    pub dead: bool,
    pub never_respawn: bool,
    pub integrity: bool,
    pub immortal: bool,
}

impl PlayerModel {
    pub fn new(slot: usize) -> Self {
        Self {
            slot,
            team: (slot % 2) as i32,
            life: 100,
            max_life: 100,
            player_id_by_user: -2,
            player_id_by_srv: -1,
            respawn_by_user: -2,
            respawn_by_srv: -1,
            ping: 5,
            latency: 0,
            weapon_id: 0,
            accessory: 0,
            extensions: 0,
            plant_duration: 0.0,
            defuse_duration: 0.0,
            c4_time: 0.0,
            position: Half3::default(),
            last_pos: Half3::default(),
            last_pos_at: 0,
            respawn_grace_until: 0,
            client: String::new(),
            player_id: 0,
            is_gm: false,
            restore_keep: false,
            start_time: 0,
            last_ping: 0,
            last_die: 0,
            c4_first: 0,
            equip: None,
            loadout: None,
            weapon_class: 0,
            dead: true,
            never_respawn: true,
            integrity: true,
            immortal: false,
        }
    }

    pub fn compare_peer(&self, peer: &str) -> bool {
        !self.client.is_empty() && !peer.is_empty() && self.client == peer
    }

    pub fn respawn_is_valid(&self) -> bool {
        self.respawn_by_srv == self.respawn_by_user
    }

    pub fn account_id_is_valid(&self) -> bool {
        self.player_id_by_srv == self.player_id_by_user
    }

    pub fn check_life_value(&mut self) {
        if self.life > self.max_life {
            self.life = self.max_life;
        }
    }

    pub fn reset_life(&mut self) {
        self.life = self.max_life;
    }

    pub fn reset_all_infos(&mut self, cfg: &MatchConfig) {
        self.client.clear();
        self.start_time = 0;
        self.player_id_by_user = -2;
        self.player_id_by_srv = -1;
        self.integrity = true;
        self.reset_battle_infos(cfg);
    }

    pub fn reset_battle_infos(&mut self, cfg: &MatchConfig) {
        self.respawn_by_user = -2;
        self.respawn_by_srv = -1;
        self.immortal = false;
        self.dead = true;
        self.never_respawn = true;
        self.weapon_id = 0;
        self.accessory = 0;
        self.extensions = 0;
        self.weapon_class = 0;
        self.last_ping = 0;
        self.last_die = 0;
        self.c4_first = 0;
        self.c4_time = 0.0;
        self.position = Half3::default();
        self.last_pos = Half3::default();
        self.last_pos_at = 0;
        self.respawn_grace_until = 0;
        self.life = 100;
        self.max_life = 100;
        self.ping = 5;
        self.latency = 0;
        self.plant_duration = cfg.plant_duration;
        self.defuse_duration = cfg.defuse_duration;
    }
}

#[derive(Debug, Clone)]
pub struct RoomModel {
    pub players: Vec<PlayerModel>,
    pub objects: Vec<ObjectInfo>,
    pub last_start_tick: i64,
    pub unique_room_id: u32,
    pub room_seed: u32,
    pub objs_sync_round: i32,
    pub server_round: i32,
    pub source_to_map: i32,
    pub server_id: i32,
    pub room_id: i32,
    pub channel_id: i32,
    pub last_round: i32,
    pub bar1: i32,
    pub bar2: i32,
    pub default1: i32,
    pub default2: i32,
    pub slot_damage: [i32; 18],
    pub drop_counter: i32,
    pub bot_mode: bool,
    pub has_c4: bool,
    pub is_team_swap: bool,
    pub map_id: i32,
    pub rule: i32,
    pub room_type: i32,
    pub map: Option<Arc<MapModel>>,
    pub bomb_position: Half3,
    pub start_time: i64,
    pub last_objs_sync: i64,
    pub last_players_sync: i64,
    pub dropped: HashSet<i32>,
    pub kicked: HashSet<i32>,
    pub barefist_only: bool,
    pub leader_slot: i32,
}

impl RoomModel {
    pub fn new(uid: u32, seed: u32) -> Self {
        let players = (0..18).map(PlayerModel::new).collect();
        let objects = (0..200)
            .map(|id| ObjectInfo {
                id,
                life: 100,
                destroy_state: 0,
                animation: None,
                use_date: 0,
                model: None,
            })
            .collect();
        Self {
            players,
            objects,
            last_start_tick: 0,
            unique_room_id: uid,
            room_seed: seed,
            objs_sync_round: 0,
            server_round: 0,
            source_to_map: -1,
            server_id: 0,
            room_id: 0,
            channel_id: 0,
            last_round: 0,
            bar1: 6000,
            bar2: 6000,
            default1: 6000,
            default2: 6000,
            slot_damage: [0; 18],
            drop_counter: 0,
            bot_mode: false,
            has_c4: false,
            is_team_swap: false,
            map_id: 0,
            rule: 0,
            room_type: 0,
            map: None,
            bomb_position: Half3::default(),
            start_time: 0,
            last_objs_sync: 0,
            last_players_sync: 0,
            dropped: HashSet::new(),
            kicked: HashSet::new(),
            barefist_only: false,
            leader_slot: -1,
        }
    }

    pub fn get_player(&self, slot: i32) -> Option<&PlayerModel> {
        if !(0..18).contains(&slot) {
            return None;
        }
        self.players.get(slot as usize)
    }

    pub fn get_player_mut(&mut self, slot: i32) -> Option<&mut PlayerModel> {
        if !(0..18).contains(&slot) {
            return None;
        }
        self.players.get_mut(slot as usize)
    }

    pub fn get_active(&self, slot: i32) -> Option<&PlayerModel> {
        self.get_player(slot).filter(|p| !p.client.is_empty())
    }

    pub fn get_active_mut(&mut self, slot: i32) -> Option<&mut PlayerModel> {
        self.get_player_mut(slot).filter(|p| !p.client.is_empty())
    }

    pub fn get_by_peer(&self, slot: i32, peer: &str) -> Option<&PlayerModel> {
        self.get_player(slot).filter(|p| p.compare_peer(peer))
    }

    pub fn get_object(&self, id: i32) -> Option<&ObjectInfo> {
        if !(0..200).contains(&id) {
            return None;
        }
        self.objects.get(id as usize)
    }

    pub fn get_object_mut(&mut self, id: i32) -> Option<&mut ObjectInfo> {
        if !(0..200).contains(&id) {
            return None;
        }
        self.objects.get_mut(id as usize)
    }

    pub fn objects_is_valid(&self) -> bool {
        self.server_round == self.objs_sync_round
    }

    pub fn get_players_count(&self) -> usize {
        self.players.iter().filter(|p| !p.client.is_empty()).count()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RoomRef {
    pub room_id: i32,
    pub channel_id: i32,
    pub server_id: i32,
    pub unique_room_id: u32,
    pub room_seed: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeathEntry {
    pub slot: i32,
    pub weapon_class: i32,
    pub death_type: i32,
    pub pos: [f32; 3],
    pub assist_slot: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameSyncOut {
    #[serde(rename = "t")]
    pub msg_type: String,
    pub room: RoomRef,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub slot: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub killer_slot: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub object_id: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub weapon_id: i32,
    #[serde(skip_serializing_if = "is_zero_vec3", default)]
    pub killer_pos: [f32; 3],
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub deaths: Vec<DeathEntry>,
    #[serde(rename = "type", skip_serializing_if = "is_zero_i32", default)]
    pub bomb_type: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub bomb_area: i32,
    #[serde(skip_serializing_if = "is_zero_vec3", default)]
    pub pos: [f32; 3],
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub death_type: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub hit_enum: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub damage: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub bar1: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub bar2: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub ultra_sync: i32,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub slot_damage: Vec<i32>,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub ping: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub latency: i32,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub portal: i32,
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

fn is_zero_vec3(v: &[f32; 3]) -> bool {
    v[0] == 0.0 && v[1] == 0.0 && v[2] == 0.0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WeaponsLoadout {
    #[serde(default)]
    pub primary: i32,
    #[serde(default)]
    pub secondary: i32,
    #[serde(default)]
    pub melee: i32,
    #[serde(default)]
    pub explosive: i32,
    #[serde(default)]
    pub special: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RespawnSyncIn {
    pub unique_room_id: u32,
    pub room_seed: u32,
    pub start_tick: i64,
    #[serde(rename = "type")]
    pub sync_type: i32,
    pub round: i32,
    pub slot: i32,
    pub respawn_count: i32,
    #[serde(default)]
    pub account_id: Option<i32>,
    #[serde(default)]
    pub player_id: i64,
    #[serde(default)]
    pub is_gm: bool,
    #[serde(default)]
    pub chara_id: Option<i32>,
    #[serde(default)]
    pub hp_bonus: i32,
    #[serde(default)]
    pub c4_speed_kit: bool,
    #[serde(default)]
    pub weapons: Option<WeaponsLoadout>,
    #[serde(default)]
    pub accessory: i32,
    #[serde(default)]
    pub barefist_only: Option<bool>,
    #[serde(default)]
    pub leader_slot: Option<i32>,
}

pub trait Sink: Send + Sync {
    fn send(&self, peer: &str, data: &[u8], reliable: bool);
    fn game(&self, m: GameSyncOut);
    fn log(&self, line: &str);
    fn warn(&self, line: &str);
    fn kick(&self, peer: &str, reason: &str);
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomKey {
    pub unique_room_id: u32,
    pub room_seed: u32,
}

#[derive(Debug, Default)]
pub struct AtomicStats {
    pub rx: AtomicU64,
    pub tx: AtomicU64,
    pub relayed: AtomicU64,
    pub dropped: AtomicU64,
    pub rejected: AtomicU64,
}

impl AtomicStats {
    pub fn snapshot(&self) -> Stats {
        Stats {
            rx: self.rx.load(Ordering::Relaxed),
            tx: self.tx.load(Ordering::Relaxed),
            relayed: self.relayed.load(Ordering::Relaxed),
            dropped: self.dropped.load(Ordering::Relaxed),
            rejected: self.rejected.load(Ordering::Relaxed),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stats {
    pub rx: u64,
    pub tx: u64,
    pub relayed: u64,
    pub dropped: u64,
    pub rejected: u64,
}
