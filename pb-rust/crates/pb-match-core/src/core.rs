use dashmap::DashMap;
use parking_lot::Mutex as PlMutex;
use pb_proto_matchudp::actions::{
    EV_ACTION_FOR_OBJECT_SYNC, EV_ACTION_STATE, EV_ANIMATION, EV_CHARA_FIRE_N_HIT_DATA,
    EV_DROP_WEAPON, EV_FIRE_DATA, EV_FIRE_DATA_ON_OBJECT, EV_FIRE_N_HIT_DATA_ON_OBJECT,
    EV_GET_WEAPON_FOR_CLIENT, EV_GET_WEAPON_FOR_HOST, EV_GRENADE_HIT, EV_HIT_DATA, EV_HP_SYNC,
    EV_MISSION_DATA, EV_POS_ROTATION, EV_RADIO_CHAT, EV_SEIZE_DATA_FOR_CLIENT,
    EV_SOUND_POS_ROTATION, EV_SUICIDE, EV_USE_OBJECT, EV_WEAPON_RECOIL, EV_WEAPON_SYNC,
    SUB_DROPPED_WEAPON, SUB_GRENADE, SUB_OBJECT_ANIM, SUB_OBJECT_MOVE, SUB_OBJECT_STATIC,
    SUB_STAGE_INFO_CHARA, SUB_STAGE_INFO_OBJECT_ANIM, SUB_STAGE_INFO_OBJECT_CONTROL,
    SUB_STAGE_INFO_OBJECT_STATIC, SUB_USER,
};
use pb_proto_matchudp::bitwise::bitwise_encrypt_in_place;
use pb_proto_matchudp::cipher::{udp121_decrypt_c2s, udp121_encrypt_s2c_to, udp121_pad_len};
use pb_proto_matchudp::datagram::{OP_PING, OP_PVP, OP_REGISTER, OP_UNREGISTER};
use pb_proto_matchudp::half::{from_half, to_half};
use pb_proto_matchudp::packet::Writer;
use rand::RngCore;
use std::collections::HashMap;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::anticheat::{no_effect_object, AcState};
use crate::data::MatchData;
use crate::types::{
    AnimModel, AtomicStats, BombPoint, DeathEntry, Equipment, GameSyncOut, Half3, MapModel,
    MatchConfig, ObjectInfo, ObjectModel, PlayerModel, RespawnSyncIn, RoomKey, RoomModel, RoomRef,
    Sink, Stats, ACTION_UNK_2048, ACTION_UNK_4096, BAREFIST_ID, BOMB_FLAG_DEFUSE,
    BOMB_FLAG_START, BOMB_FLAG_STOP, CLASS_DINO, DEATH_BOOM, DEATH_DEFAULT, DEATH_HEADSHOT,
    DEATH_MEDICAL_KIT, DEATH_OBJECT_EXPLOSION, HELI_IN_MOVE, HELI_STOPPED, HIT_PART_ALL,
    HIT_PART_HEAD, HIT_TYPE_HEADSHOT_PROTECTION, HIT_TYPE_HELMET_PROTECTION, HIT_TYPE_NORMAL,
    MAP_RULE_CHAOS, MAP_RULE_HEAD_HUNTER, OBJ_TYPE_OBJECT, OBJ_TYPE_USER, OBJ_TYPE_USER_OBJECT,
    RELIABLE_EVENTS_MASK, ROOM_COND_BOMB, ROOM_COND_BOSS, ROOM_COND_DEATH_MATCH, ROOM_COND_DEFENSE,
    ROOM_COND_DESTROY, TEAM_CT, TEAM_FR, WS_DUAL, WS_EXPLOSIVE, WS_EXT, WS_MELEE, WS_MISSION,
    WS_PRIMARY, WS_SECONDARY, WS_SPECIAL,
};

fn protocol_connect() -> Vec<u8> {
    let mut w = Writer::new(14);
    w.write_c(66)
        .write_c(0)
        .write_t(0.0)
        .write_c(0)
        .write_h(14)
        .write_d(0)
        .write_c(8);
    w.into_bytes()
}

pub fn vec_of(h: Half3) -> [f32; 3] {
    [from_half(h.x), from_half(h.y), from_half(h.z)]
}

pub fn half3_of(x: f32, y: f32, z: f32) -> Half3 {
    Half3 {
        x: to_half(x),
        y: to_half(y),
        z: to_half(z),
    }
}

pub fn half_sub(a: Half3, b: Half3) -> Half3 {
    let p = vec_of(a);
    let q = vec_of(b);
    half3_of(p[0] - q[0], p[1] - q[1], p[2] - q[2])
}

pub fn dist3(a: [f32; 3], b: [f32; 3]) -> f64 {
    let dx = (a[0] - b[0]) as f64;
    let dy = (a[1] - b[1]) as f64;
    let dz = (a[2] - b[2]) as f64;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

#[inline]
pub fn has_flag(v: u32, f: u32) -> bool {
    (v & f) == f
}

/// Mirrors `ComDiv.GetIdStatics`.
pub fn id_statics(id: i32, typ: i32) -> i32 {
    match typ {
        1 => id / 100000,
        2 => (id % 100000) / 1000,
        3 => id % 1000,
        4 => (id % 10000000) / 100000,
        5 => id / 1000,
        _ => 0,
    }
}

pub fn item_classified(cls: i32) -> i32 {
    match cls {
        1 | 15 | 23 => 3,
        2 | 13 | 14 => 2,
        3 | 4 | 18 | 5 | 6 | 35 | 10 => 1,
        7 => 4,
        8 => 5,
        _ => 0,
    }
}

pub fn room_info(uid: u32, typ: i32) -> i32 {
    match typ {
        0 => (uid & 0xfff) as i32,
        1 => ((uid >> 12) & 0xff) as i32,
        2 => ((uid >> 20) & 0xfff) as i32,
        _ => 0,
    }
}

/// Mirrors Go `syncReader`: reads past the end return 0 / empty slice.
struct SyncReader<'a> {
    d: &'a [u8],
    pos: usize,
}

impl<'a> SyncReader<'a> {
    fn new(d: &'a [u8]) -> Self {
        Self { d, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.d.len().saturating_sub(self.pos)
    }

    fn can(&self, n: usize) -> bool {
        self.remaining() >= n
    }

    fn c(&mut self) -> u8 {
        if !self.can(1) {
            return 0;
        }
        let v = self.d[self.pos];
        self.pos += 1;
        v
    }

    fn h(&mut self) -> i16 {
        self.uh() as i16
    }

    fn uh(&mut self) -> u16 {
        if !self.can(2) {
            return 0;
        }
        let v = u16::from_le_bytes([self.d[self.pos], self.d[self.pos + 1]]);
        self.pos += 2;
        v
    }

    fn uh_ex(&mut self) -> Option<u16> {
        if !self.can(2) {
            return None;
        }
        Some(self.uh())
    }

    fn d32(&mut self) -> i32 {
        self.ud() as i32
    }

    fn ud(&mut self) -> u32 {
        if !self.can(4) {
            return 0;
        }
        let v = u32::from_le_bytes([
            self.d[self.pos],
            self.d[self.pos + 1],
            self.d[self.pos + 2],
            self.d[self.pos + 3],
        ]);
        self.pos += 4;
        v
    }

    fn t(&mut self) -> f32 {
        if !self.can(4) {
            return 0.0;
        }
        f32::from_bits(self.ud())
    }

    fn slice(&mut self, n: isize) -> &'a [u8] {
        if n <= 0 || !self.can(n as usize) {
            return &[];
        }
        let n = n as usize;
        let out = &self.d[self.pos..self.pos + n];
        self.pos += n;
        out
    }

    fn advance(&mut self, n: isize) {
        if n < 0 || !self.can(n as usize) {
            return;
        }
        self.pos += n as usize;
    }

    fn uhv(&mut self) -> Half3 {
        if !self.can(6) {
            return Half3::default();
        }
        Half3 {
            x: self.uh(),
            y: self.uh(),
            z: self.uh(),
        }
    }

    fn tv(&mut self) -> Half3 {
        if !self.can(12) {
            return Half3::default();
        }
        half3_of(self.t(), self.t(), self.t())
    }
}

fn write_hv(w: &mut Writer, h: Half3) {
    w.write_h(h.x).write_h(h.y).write_h(h.z);
}

fn write_tv(w: &mut Writer, h: Half3) {
    let p = vec_of(h);
    w.write_t(p[0]).write_t(p[1]).write_t(p[2]);
}

#[derive(Debug, Clone)]
pub struct ObjectHitInfo {
    pub typ: i32,
    pub obj_sync_id: i32,
    pub obj_id: i32,
    pub obj_life: i32,
    pub killer_slot: i32,
    pub anim_id1: i32,
    pub anim_id2: i32,
    pub destroy_state: i32,
    pub weapon_id: i32,
    pub accessory: i32,
    pub extensions: i32,
    pub special_use: f64,
    pub position: Half3,
    pub hit_part: i32,
    pub death_type: i32,
}

impl Default for ObjectHitInfo {
    fn default() -> Self {
        Self {
            typ: 0,
            obj_sync_id: 0,
            obj_id: 0,
            obj_life: 0,
            killer_slot: 0,
            anim_id1: 0,
            anim_id2: 0,
            destroy_state: 0,
            weapon_id: 0,
            accessory: 0,
            extensions: 0,
            special_use: 0.0,
            position: Half3::default(),
            hit_part: 0,
            death_type: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeathServerData {
    pub slot: usize,
    pub pos: Half3,
    pub death_type: i32,
    pub assist_slot: i32,
}

#[derive(Debug, Clone)]
pub struct AssistServerData {
    pub room_id: i32,
    pub killer: usize,
    pub victim: usize,
    pub is_killer: bool,
    pub victim_dead: bool,
    pub is_assist: bool,
}

#[derive(Debug, Clone)]
pub struct PacketMeta {
    pub peer: String,
    pub receive_date: i64,
    pub opcode: u8,
    pub slot: u8,
    pub time: f32,
    pub round: u8,
    pub length: u16,
    pub respawn: u8,
    pub round_number: u8,
    pub account_id: u8,
    pub unk1: u8,
    pub unk2: u32,
}

struct DecodedPacket<'a> {
    data: &'a [u8],
    meta: PacketMeta,
    with_end: Vec<u8>,
    without_end: Vec<u8>,
}

struct ActionModel<'a> {
    length: u16,
    slot: u16,
    sub_head: u8,
    flag: u32,
    data: &'a [u8],
}

#[derive(Debug, Clone)]
pub struct HitDataInfo {
    pub start_bullet: Half3,
    pub end_bullet: Half3,
    pub bullet_pos: Half3,
    pub boom_info: u16,
    pub object_id: u16,
    pub hit_index: u32,
    pub weapon_id: i32,
    pub accessory: u8,
    pub extensions: u8,
    pub hit_enum: i32,
    pub boom_players: Vec<usize>,
    pub weapon_class: i32,
}

#[derive(Debug, Clone)]
pub struct GrenadeHitInfo {
    pub weapon_id: i32,
    pub accessory: u8,
    pub extensions: u8,
    pub boom_info: u16,
    pub object_id: u16,
    pub hit_info: u32,
    pub player_pos: Half3,
    pub fire_pos: Half3,
    pub hit_pos: Half3,
    pub grenades_count: u16,
    pub death_type: u8,
    pub hit_enum: i32,
    pub boom_players: Vec<usize>,
    pub weapon_class: i32,
}

#[derive(Debug, Clone, Copy)]
struct DropInfo {
    ammo_prin: u16,
    ammo_dual: u16,
    ammo_total: u16,
    unk1: u16,
    unk2: u16,
    unk3: u16,
    flags: u8,
    weapon_id: i32,
    accessory: u8,
    extensions: u8,
}

pub type NowFn = Box<dyn Fn() -> i64 + Send + Sync>;
pub type RandomFn = Box<dyn FnMut() -> f64 + Send + Sync>;
pub type AllowRoomFn = Box<dyn Fn(u32, u32) -> bool + Send + Sync>;
pub type CipherBytesFn = Box<dyn FnMut() -> [u8; 7] + Send + Sync>;
pub type HostPeerFn = Box<dyn Fn(&RoomModel, &str) -> bool + Send + Sync>;

pub type SharedNowFn = Arc<dyn Fn() -> i64 + Send + Sync>;
pub type SharedAllowRoomFn = Arc<dyn Fn(u32, u32) -> bool + Send + Sync>;
pub type SharedHostPeerFn = Arc<dyn Fn(&RoomModel, &str) -> bool + Send + Sync>;

#[derive(Default)]
pub struct Options {
    pub config: Option<MatchConfig>,
    pub data: Option<MatchData>,
    pub now: Option<NowFn>,
    pub random: Option<RandomFn>,
    pub allow_room: Option<AllowRoomFn>,
    pub cipher_bytes: Option<CipherBytesFn>,
    pub host_peer: Option<HostPeerFn>,
}

#[derive(Clone, Default)]
pub struct EngineOptions {
    pub config: Option<MatchConfig>,
    pub data: Option<Arc<MatchData>>,
    pub now: Option<SharedNowFn>,
    pub allow_room: Option<SharedAllowRoomFn>,
    pub host_peer: Option<SharedHostPeerFn>,
}

impl From<Options> for EngineOptions {
    fn from(o: Options) -> Self {
        Self {
            config: o.config,
            data: o.data.map(Arc::new),
            now: o.now.map(|f| Arc::new(move || f()) as SharedNowFn),
            allow_room: o.allow_room.map(|f| Arc::new(move |u, s| f(u, s)) as SharedAllowRoomFn),
            host_peer: o.host_peer.map(|f| Arc::new(move |r: &RoomModel, p: &str| f(r, p)) as SharedHostPeerFn),
        }
    }
}

pub struct Core {
    pub cfg: MatchConfig,
    pub rooms: Vec<RoomModel>,
    assists: Vec<AssistServerData>,
    data: Arc<MatchData>,
    now_fn: SharedNowFn,
    random_fn: RandomFn,
    out: Option<Arc<dyn Sink>>,
    allow_room_fn: SharedAllowRoomFn,
    cipher_bytes_fn: Option<CipherBytesFn>,
    pending_respawn: HashMap<String, RespawnSyncIn>,
    host_peer_fn: Option<SharedHostPeerFn>,
    ac: AcState,
    maps: HashMap<i32, Option<Arc<MapModel>>>,
}

fn default_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl Core {
    pub fn new(out: Option<Arc<dyn Sink>>, opts: Options) -> Self {
        let mut cfg = opts.config.unwrap_or_default();
        if cfg.udp_version.is_empty() {
            cfg.udp_version = MatchConfig::default().udp_version;
        }
        let data = Arc::new(opts.data.unwrap_or_else(MatchData::with_builtin_stats));
        let now_fn: SharedNowFn = match opts.now {
            Some(f) => Arc::new(move || f()),
            None => Arc::new(default_now_ms),
        };
        let random_fn = opts.random.unwrap_or_else(|| {
            Box::new(|| {
                let mut b = [0u8; 4];
                rand::thread_rng().fill_bytes(&mut b);
                (u32::from_le_bytes(b) as f64) / 4294967296.0
            })
        });
        let allow_room_fn: SharedAllowRoomFn = match opts.allow_room {
            Some(f) => Arc::new(move |u, s| f(u, s)),
            None => Arc::new(|_, _| true),
        };
        let host_peer_fn = opts
            .host_peer
            .map(|f| Arc::new(move |r: &RoomModel, p: &str| f(r, p)) as SharedHostPeerFn);
        Self {
            cfg,
            rooms: Vec::new(),
            assists: Vec::new(),
            data,
            now_fn,
            random_fn,
            out,
            allow_room_fn,
            cipher_bytes_fn: opts.cipher_bytes,
            pending_respawn: HashMap::new(),
            host_peer_fn,
            ac: AcState::default(),
            maps: HashMap::new(),
        }
    }

    fn new_shared(
        out: Option<Arc<dyn Sink>>,
        cfg: MatchConfig,
        data: Arc<MatchData>,
        now_fn: SharedNowFn,
        allow_room_fn: SharedAllowRoomFn,
        host_peer_fn: Option<SharedHostPeerFn>,
        shared_stats: Arc<AtomicStats>,
    ) -> Self {
        let random_fn: RandomFn = Box::new(|| {
            let mut b = [0u8; 4];
            rand::thread_rng().fill_bytes(&mut b);
            (u32::from_le_bytes(b) as f64) / 4294967296.0
        });
        Self {
            cfg,
            rooms: Vec::new(),
            assists: Vec::new(),
            data,
            now_fn,
            random_fn,
            out,
            allow_room_fn,
            cipher_bytes_fn: None,
            pending_respawn: HashMap::new(),
            host_peer_fn,
            ac: AcState {
                shared_stats: Some(shared_stats),
                ..Default::default()
            },
            maps: HashMap::new(),
        }
    }

    #[inline]
    fn inc_rx(&mut self) {
        self.ac.stats.rx += 1;
        if let Some(s) = &self.ac.shared_stats {
            s.rx.fetch_add(1, AtomicOrdering::Relaxed);
        }
    }

    #[inline]
    fn inc_tx(&mut self) {
        self.ac.stats.tx += 1;
        if let Some(s) = &self.ac.shared_stats {
            s.tx.fetch_add(1, AtomicOrdering::Relaxed);
        }
    }

    #[inline]
    fn inc_relayed(&mut self) {
        self.ac.stats.relayed += 1;
        if let Some(s) = &self.ac.shared_stats {
            s.relayed.fetch_add(1, AtomicOrdering::Relaxed);
        }
    }

    #[inline]
    fn inc_dropped(&mut self) {
        self.ac.stats.dropped += 1;
        if let Some(s) = &self.ac.shared_stats {
            s.dropped.fetch_add(1, AtomicOrdering::Relaxed);
        }
    }

    pub fn stats(&self) -> &Stats {
        &self.ac.stats
    }

    pub fn stats_of(&self, id: i32) -> Option<crate::data::ItemStat> {
        self.ac.stats_of(&self.data, id)
    }

    pub fn add_to_loadout(&self, lo: &mut std::collections::HashSet<i32>, id: i32) {
        self.ac.add_to_loadout(&self.data, lo, id);
    }

    pub fn validate_hit_data(
        &self,
        raw: i32,
        hit: &HitDataInfo,
        st: crate::data::ItemStat,
        w: i32,
        blast: f64,
    ) -> Option<i32> {
        self.ac.validate_hit_data(raw, hit, st, w, blast)
    }

    fn now(&self) -> i64 {
        (self.now_fn)()
    }

    fn duration(&self, ms: i64) -> f64 {
        ((self.now() - ms) as f64) / 1000.0
    }

    fn log(&self, line: &str) {
        if let Some(sink) = &self.out {
            sink.log(line);
        }
    }

    fn send(&mut self, peer: &str, data: &[u8], reliable: bool) {
        if peer.is_empty() || data.is_empty() {
            return;
        }
        if let Some(sink) = self.out.clone() {
            self.inc_tx();
            sink.send(peer, data, reliable);
        }
    }

    fn ref_of(r: &RoomModel) -> RoomRef {
        RoomRef {
            room_id: r.room_id,
            channel_id: r.channel_id,
            server_id: r.server_id,
            unique_room_id: r.unique_room_id,
            room_seed: r.room_seed,
        }
    }

    pub fn get_room(&self, uid: u32, seed: u32) -> Option<&RoomModel> {
        self.rooms
            .iter()
            .find(|r| r.unique_room_id == uid && r.room_seed == seed)
    }

    fn find_room_idx(&self, uid: u32, seed: u32) -> Option<usize> {
        self.rooms
            .iter()
            .position(|r| r.unique_room_id == uid && r.room_seed == seed)
    }

    fn create_or_get_room_idx(&mut self, uid: u32, seed: u32) -> Option<usize> {
        if let Some(idx) = self.find_room_idx(uid, seed) {
            return Some(idx);
        }
        if !(self.allow_room_fn)(uid, seed) {
            self.log(&format!(
                "register for a room this host does not serve (uid 0x{uid:x} seed 0x{seed:x})"
            ));
            return None;
        }
        let mut room = RoomModel::new(uid, seed);
        room.server_id = room_info(uid, 2);
        room.channel_id = room_info(uid, 1);
        room.room_id = room_info(uid, 0);
        room.map_id = room_info(seed, 2);
        room.room_type = room_info(seed, 0);
        room.rule = room_info(seed, 1);
        self.rooms.push(room);
        Some(self.rooms.len() - 1)
    }

    fn is_host_peer(&self, room: &RoomModel, peer: &str) -> bool {
        self.host_peer_fn.as_ref().is_some_and(|f| f(room, peer))
    }

    pub fn end_room(&mut self, uid: u32, seed: u32) -> Vec<String> {
        let Some(idx) = self.find_room_idx(uid, seed) else {
            return Vec::new();
        };
        let room_id = self.rooms[idx].room_id;
        let peers: Vec<String> = self.rooms[idx]
            .players
            .iter()
            .filter(|p| !p.client.is_empty())
            .map(|p| p.client.clone())
            .collect();
        let prefix = format!("{uid}:{seed}:");
        self.pending_respawn.retain(|k, _| !k.starts_with(&prefix));
        let uid_prefix = format!("{uid}:");
        self.ac.fire_log.retain(|k, _| !k.starts_with(&uid_prefix));
        self.ac
            .rate_strikes
            .retain(|k, _| !k.starts_with(&uid_prefix));
        self.ac
            .speed_strikes
            .retain(|k, _| !k.starts_with(&uid_prefix));
        self.ac.strikes.retain(|k, _| !k.starts_with(&uid_prefix));
        self.assists.retain(|a| a.room_id != room_id);
        if self.ac.warned.len() > 256 {
            self.ac.warned.clear();
        }
        self.rooms.remove(idx);
        peers
    }

    pub fn set_leader_slot(&mut self, uid: u32, seed: u32, leader_slot: i32) {
        if let Some(idx) = self.find_room_idx(uid, seed) {
            self.rooms[idx].leader_slot = leader_slot;
        }
    }

    pub fn receive(&mut self, peer: &str, buf: &[u8]) {
        if buf.len() < 22 || buf.len() > 8096 {
            return;
        }
        self.inc_rx();
        let mut r = SyncReader::new(buf);
        let meta = PacketMeta {
            peer: peer.to_string(),
            receive_date: self.now(),
            opcode: r.c(),
            slot: r.c(),
            time: r.t(),
            round: r.c(),
            length: r.uh(),
            respawn: r.c(),
            round_number: r.c(),
            account_id: r.c(),
            unk1: r.c(),
            unk2: r.ud(),
        };
        if meta.length == 0 || (meta.length as usize) > buf.len() {
            return;
        }
        let mut p = DecodedPacket {
            data: buf,
            meta,
            with_end: Vec::new(),
            without_end: Vec::new(),
        };
        Self::get_decrypted_data(&mut p);
        if p.with_end.len() < 4 {
            return;
        }
        match p.meta.opcode {
            OP_PVP => {
                let basic_len = p.without_end.len();
                let with_end = std::mem::take(&mut p.with_end);
                let mut sr = SyncReader::new(&with_end);
                self.process_pvp(peer, &mut sr, &p.meta, &p.without_end, basic_len);
            }
            OP_REGISTER => {
                let with_end = std::mem::take(&mut p.with_end);
                let mut sr = SyncReader::new(&with_end);
                self.process_register(peer, &mut sr, &p.meta, p.without_end.len());
            }
            OP_UNREGISTER => {
                let with_end = std::mem::take(&mut p.with_end);
                let mut sr = SyncReader::new(&with_end);
                self.process_unregister(peer, &mut sr, &p.meta, p.without_end.len());
            }
            OP_PING => {
                let with_end = std::mem::take(&mut p.with_end);
                let mut sr = SyncReader::new(&with_end);
                self.process_ping(peer, &mut sr, &p.meta, buf);
            }
            4 | 131 | 132 => {
                self.inc_dropped();
                self.log(&format!(
                    "opcode {} (AI / bot mode) is not ported",
                    p.meta.opcode
                ));
            }
            other => {
                self.log(&format!("MATCH Opcode Not Found: [{other}]"));
            }
        }
    }

    fn is_udp121_handshake(p: &DecodedPacket<'_>) -> bool {
        (p.meta.opcode == OP_REGISTER || p.meta.opcode == OP_UNREGISTER)
            && p.meta.length == 38
            && p.data.len() >= 38
            && u32::from_le_bytes(p.data[17..21].try_into().unwrap_or([0; 4])) == 0x34282e8c
            && u32::from_le_bytes(p.data[21..25].try_into().unwrap_or([0; 4])) == 0x2b3c3014
            && u32::from_le_bytes(p.data[25..29].try_into().unwrap_or([0; 4])) == 0x000705e4
    }

    fn try_decrypt_udp121(p: &mut DecodedPacket<'_>) -> bool {
        let len = p.meta.length as usize;
        if p.data.len() < len || len < 38 {
            return false;
        }
        let region_len = len - 25;
        if region_len < 13 {
            return false;
        }
        let unrot = pb_proto_matchudp::bitwise::bitwise_decrypt(
            &p.data[25..25 + region_len],
            (len % 6) + 1,
        );
        let blob_len = region_len - 9;
        if !(blob_len >= 4 && unrot[0] < 32 && unrot[1] < 32 && unrot[3] >= 2 && unrot[3] <= 9) {
            return false;
        }
        let key1: [u8; 4] = p.data[2..6].try_into().unwrap_or([0; 4]);
        let key2: [u8; 4] = p.data[13..17].try_into().unwrap_or([0; 4]);
        let Some(plain) = udp121_decrypt_c2s(&unrot, blob_len, &key1, &key2) else {
            return false;
        };
        let mut with_end = Vec::with_capacity(plain.len() + 9);
        with_end.extend_from_slice(&plain);
        with_end.extend_from_slice(&unrot[blob_len..blob_len + 9]);
        p.with_end = with_end;
        p.without_end = plain;
        true
    }

    fn get_decrypted_data(p: &mut DecodedPacket<'_>) {
        if Self::is_udp121_handshake(p) {
            let mut w = Writer::new(13);
            w.write_i16(-31247)
                .write_i16(1733)
                .write_b(&p.data[29..37])
                .write_c(p.data[37]);
            p.with_end = w.into_bytes();
            p.without_end = Vec::new();
            return;
        }
        if matches!(p.meta.opcode, 3 | 4 | 131 | 132) && Self::try_decrypt_udp121(p) {
            return;
        }
        let len = p.meta.length as usize;
        if p.data.len() >= len && len >= 17 {
            let src = pb_proto_matchudp::bitwise::bitwise_decrypt(&p.data[17..len], (len % 6) + 1);
            if src.len() < 9 {
                return;
            }
            let wo_len = src.len() - 9;
            p.without_end = src[..wo_len].to_vec();
            p.with_end = src;
        }
    }

    fn process_register(
        &mut self,
        peer: &str,
        sr: &mut SyncReader<'_>,
        p: &PacketMeta,
        without_end_len: usize,
    ) {
        let version = format!("{}.{}", sr.h(), sr.h());
        sr.advance((without_end_len as isize) - 4);
        let uid = sr.ud();
        let seed = sr.ud();
        let _ = sr.c();
        let Some(room_idx) = self.create_or_get_room_idx(uid, seed) else {
            return;
        };
        let added = self.add_player(room_idx, peer, p, &version);
        if !added {
            let resend = self.rooms[room_idx]
                .get_player(p.slot as i32)
                .is_some_and(|ex| ex.compare_peer(peer) && self.cfg.udp_version == version);
            if resend {
                let target = self.rooms[room_idx]
                    .get_player(p.slot as i32)
                    .map(|ex| ex.client.clone())
                    .unwrap_or_default();
                let conn_pkt = protocol_connect();
                self.send(&target, &conn_pkt, true);
            }
            return;
        }
        let cfg_clone = self.cfg.clone();
        let client_str = {
            let pl = self.rooms[room_idx]
                .get_player_mut(p.slot as i32)
                .expect("add_player returned true for valid slot");
            if !pl.integrity && !pl.restore_keep {
                pl.reset_battle_infos(&cfg_clone);
            }
            pl.restore_keep = false;
            pl.client.clone()
        };
        let conn_pkt = protocol_connect();
        self.send(&client_str, &conn_pkt, true);
        self.log(&format!("Player Connected. [{peer}] slot {}", p.slot));
        let pkey = format!(
            "{}:{}:{}",
            self.rooms[room_idx].unique_room_id, self.rooms[room_idx].room_seed, p.slot
        );
        if let Some(pend) = self.pending_respawn.remove(&pkey) {
            self.respawn_sync(pend);
        }
    }

    fn process_unregister(
        &mut self,
        peer: &str,
        sr: &mut SyncReader<'_>,
        p: &PacketMeta,
        without_end_len: usize,
    ) {
        let version = format!("{}.{}", sr.h(), sr.h());
        sr.advance((without_end_len as isize) - 4);
        let uid = sr.ud();
        let seed = sr.ud();
        let _ = sr.c();
        let Some(room_idx) = self.find_room_idx(uid, seed) else {
            return;
        };
        if self.remove_player(room_idx, peer, p.slot as i32, &version) {
            self.log(&format!("Player Disconnected. [{peer}] slot {}", p.slot));
        }
        if self.rooms[room_idx].get_players_count() == 0 {
            self.rooms.remove(room_idx);
        }
    }

    fn add_player(&mut self, room_idx: usize, peer: &str, p: &PacketMeta, udp: &str) -> bool {
        if self.cfg.udp_version != udp {
            self.log(&format!(
                "Wrong UDP Version ({udp}); Player can't be connected into it!"
            ));
            return false;
        }
        let room = &mut self.rooms[room_idx];
        if room.get_player(p.slot as i32).is_none() {
            return false;
        }
        if room.kicked.contains(&(p.slot as i32)) {
            self.log(&format!(
                "slot {} was dropped by the anti-cheat: register refused",
                p.slot
            ));
            return false;
        }
        let pl = room.get_player_mut(p.slot as i32).unwrap();
        if !pl.compare_peer(peer) {
            pl.client = peer.to_string();
            pl.start_time = p.receive_date;
            pl.player_id_by_user = p.account_id as i32;
            return true;
        }
        false
    }

    fn remove_player(&mut self, room_idx: usize, peer: &str, slot: i32, udp: &str) -> bool {
        if self.cfg.udp_version != udp {
            return false;
        }
        let cfg = &self.cfg;
        if let Some(pl) = self.rooms[room_idx].get_player_mut(slot) {
            if pl.compare_peer(peer) {
                pl.reset_all_infos(cfg);
                return true;
            }
        }
        false
    }

    pub fn peer_closed(&mut self, peer: &str) {
        let cfg = &self.cfg;
        for room in &mut self.rooms {
            for pl in &mut room.players {
                if pl.client == peer {
                    pl.reset_all_infos(cfg);
                }
            }
        }
        self.rooms.retain(|r| r.get_players_count() > 0);
    }

    fn process_ping(
        &mut self,
        peer: &str,
        sr: &mut SyncReader<'_>,
        p: &PacketMeta,
        raw_buf: &[u8],
    ) {
        let uid = sr.ud();
        let _ = sr.c();
        let seed = sr.ud();
        let Some(room_idx) = self.find_room_idx(uid, seed) else {
            return;
        };
        let room_ref = {
            let room = &mut self.rooms[room_idx];
            let Some(pl) = room.get_player_mut(p.slot as i32) else {
                return;
            };
            if !pl.compare_peer(peer) {
                return;
            }
            pl.last_ping = p.receive_date;
            pl.latency = 0;
            pl.ping = 5;
            Self::ref_of(room)
        };
        self.send(peer, raw_buf, false);
        if self.cfg.send_ping_sync {
            if let Some(sink) = &self.out {
                sink.game(GameSyncOut {
                    msg_type: "ping".to_string(),
                    room: room_ref,
                    slot: p.slot as i32,
                    ping: 5,
                    latency: 0,
                    ..Default::default()
                });
            }
        }
    }

    fn process_pvp(
        &mut self,
        peer: &str,
        sr: &mut SyncReader<'_>,
        p: &PacketMeta,
        without_end: &[u8],
        basic_len: usize,
    ) {
        sr.advance(basic_len as isize);
        let uid = sr.ud();
        let ded = sr.c();
        let seed = sr.ud();
        let Some(room_idx) = self.find_room_idx(uid, seed) else {
            return;
        };
        {
            let room = &mut self.rooms[room_idx];
            let Some(p1) = room.get_player_mut(p.slot as i32) else {
                self.inc_dropped();
                return;
            };
            if !p1.compare_peer(peer) || p1.player_id_by_srv != p.account_id as i32 {
                self.inc_dropped();
                return;
            }
            p1.respawn_by_user = p.respawn as i32;
            if room.start_time == 0 {
                self.inc_dropped();
                return;
            }
        }
        let (actions, reliable) = self.write_player_action_data(without_end, room_idx, p.time, p);
        let room = &self.rooms[room_idx];
        let sender_slot = if room.bot_mode { p.slot } else { 255 };
        let start_time = room.start_time;
        let bot_mode = room.bot_mode;
        let account_valid = room
            .get_player(p.slot as i32)
            .is_some_and(|pl| pl.account_id_is_valid());
        let targets: Vec<String> = if account_valid {
            let flag1 = !bot_mode && ded != 255;
            room.players
                .iter()
                .filter(|pl2| {
                    let flag2 = pl2.slot != p.slot as usize;
                    !pl2.client.is_empty()
                        && ((ded == 255 && flag2) || (bot_mode && flag2) || flag1)
                })
                .map(|pl2| pl2.client.clone())
                .collect()
        } else {
            Vec::new()
        };
        let pkt_t = self.duration(start_time) as f32;
        let code = self.base_write_code(
            4,
            &actions,
            sender_slot,
            pkt_t,
            p.round,
            p.respawn,
            p.round_number,
            p.account_id,
        );
        for target in targets {
            self.inc_relayed();
            self.send(&target, &code, reliable);
        }
    }

    pub fn write_player_action_data(
        &mut self,
        data: &[u8],
        room_idx: usize,
        pkt_time: f32,
        packet: &PacketMeta,
    ) -> (Vec<u8>, bool) {
        let mut c = SyncReader::new(data);
        let mut objs: Vec<ObjectHitInfo> = Vec::new();
        let mut s = Writer::new(data.len() + 64);
        let mut reliable = false;
        for _ in 0..18 {
            let mut stop = false;
            let Some(length) = c.uh_ex() else { break };
            let slot = c.uh();
            let sub_head = c.c();
            if sub_head == 255 {
                break;
            }
            s.write_h(length).write_h(slot).write_c(sub_head);
            match sub_head {
                SUB_USER | SUB_STAGE_INFO_CHARA => {
                    let mut a = ActionModel {
                        length,
                        slot,
                        sub_head,
                        flag: c.ud(),
                        data: c.slice((length as isize) - 9),
                    };
                    let is_host = self.is_host_peer(&self.rooms[room_idx], &packet.peer);
                    if (slot as i32) != (packet.slot as i32)
                        && self.host_peer_fn.is_some()
                        && !is_host
                    {
                        s.truncate(s.len() - 5);
                        self.ac.reject(
                            &self.cfg,
                            self.out.as_deref(),
                            is_host,
                            Some(&mut self.rooms[room_idx]),
                            packet,
                            "record",
                            &format!("a record for slot {slot}"),
                            true,
                        );
                        if a.data.is_empty() && (a.length as isize) - 9 != 0 {
                            stop = true;
                        }
                        if stop {
                            break;
                        }
                        continue;
                    }
                    if has_flag(a.flag, EV_WEAPON_SYNC)
                        && packet.opcode != 4
                        && (a.flag & (EV_DROP_WEAPON | EV_GET_WEAPON_FOR_CLIENT)) != 0
                    {
                        a.flag &= !EV_WEAPON_SYNC;
                    }
                    let (m_objs, m_out) = self.method0(&mut a, room_idx, pkt_time, packet);
                    objs.extend(m_objs);
                    if (a.flag & RELIABLE_EVENTS_MASK) != 0 {
                        reliable = true;
                    }
                    s.truncate(s.len() - 5);
                    s.write_h((m_out.len() + 9) as u16)
                        .write_h(a.slot)
                        .write_c(a.sub_head)
                        .write_d(a.flag)
                        .write_b(&m_out);
                    if a.data.is_empty() && (a.length as isize) - 9 != 0 {
                        stop = true;
                    }
                }
                SUB_GRENADE => {
                    s.write_b(c.slice(4))
                        .write_h(c.uh())
                        .write_i32(c.d32())
                        .write_c(c.c())
                        .write_c(c.c())
                        .write_h(c.uh())
                        .write_h(c.uh())
                        .write_h(c.uh())
                        .write_i32(c.d32())
                        .write_i32(c.d32())
                        .write_i32(c.d32());
                    reliable = true;
                }
                SUB_DROPPED_WEAPON => {
                    write_hv(&mut s, c.uhv());
                    s.write_h(c.uh())
                        .write_h(c.uh())
                        .write_h(c.uh())
                        .write_h(c.uh())
                        .write_c(c.c())
                        .write_b(c.slice(16));
                    reliable = true;
                }
                SUB_OBJECT_STATIC => {
                    s.write_h(c.uh()).write_h(c.uh()).write_c(c.c());
                    reliable = true;
                }
                SUB_OBJECT_MOVE => {
                    s.write_b(c.slice(16));
                }
                SUB_OBJECT_ANIM => {
                    s.write_h(c.uh())
                        .write_c(c.c())
                        .write_c(c.c())
                        .write_t(c.t());
                    reliable = true;
                }
                SUB_STAGE_INFO_OBJECT_STATIC => {
                    s.write_c(c.c());
                    reliable = true;
                }
                SUB_STAGE_INFO_OBJECT_ANIM => {
                    s.write_c(c.c())
                        .write_h(c.uh())
                        .write_t(c.t())
                        .write_c(c.c())
                        .write_c(c.c());
                    reliable = true;
                }
                SUB_STAGE_INFO_OBJECT_CONTROL => {
                    s.write_b(c.slice(9));
                    reliable = true;
                }
                other => {
                    self.log(&format!("PVP Sub Head: '{other}'"));
                }
            }
            if stop {
                break;
            }
        }
        if !objs.is_empty() {
            write_events_action_code(&mut s, &objs);
            reliable = true;
        }
        (s.into_bytes(), reliable)
    }

    fn method0(
        &mut self,
        a: &mut ActionModel<'_>,
        room_idx: usize,
        pkt_time: f32,
        packet: &PacketMeta,
    ) -> (Vec<ObjectHitInfo>, Vec<u8>) {
        let mut objs = Vec::new();
        let mut s = Writer::new(a.data.len() + 16);
        if a.data.is_empty() {
            return (objs, s.into_bytes());
        }
        let mut c = SyncReader::new(a.data);
        let mut num1 = 0u32;
        let slot = a.slot as usize;

        if has_flag(a.flag, EV_ACTION_STATE) {
            num1 += EV_ACTION_STATE;
            let (action, value, flag) = (c.uh(), c.c(), c.c());
            let room = &self.rooms[room_idx];
            if !room.bot_mode {
                if let Some(player) = room.get_player(slot as i32) {
                    if let Some(equip) = &player.equip {
                        let (mut num2, mut num3, mut num4) = (0, 0, 0);
                        if has_flag(flag as u32, WS_PRIMARY) {
                            num2 = equip.wpn_primary;
                            if id_statics(equip.accessory, 1) == 30 {
                                num3 = id_statics(equip.accessory, 3) & 0xff;
                            }
                        }
                        if has_flag(flag as u32, WS_SECONDARY) {
                            num2 = equip.wpn_secondary;
                        }
                        if has_flag(flag as u32, WS_MELEE) {
                            num2 = equip.wpn_melee;
                        }
                        if has_flag(flag as u32, WS_EXPLOSIVE) {
                            num2 = equip.wpn_explosive;
                        }
                        if has_flag(flag as u32, WS_SPECIAL) {
                            num2 = equip.wpn_special;
                        }
                        if has_flag(flag as u32, WS_MISSION) && room.room_type == ROOM_COND_BOMB {
                            num2 = 5009001;
                        }
                        if has_flag(flag as u32, WS_DUAL) {
                            num4 = 16;
                            if has_flag(action as u32, ACTION_UNK_2048)
                                || has_flag(action as u32, ACTION_UNK_4096)
                            {
                                num2 = equip.wpn_primary;
                            }
                        }
                        if has_flag(flag as u32, WS_EXT) {
                            num4 = 16;
                            if has_flag(action as u32, ACTION_UNK_2048)
                                || has_flag(action as u32, ACTION_UNK_4096)
                            {
                                num2 = equip.wpn_secondary;
                            }
                        }
                        objs.push(ObjectHitInfo {
                            typ: 6,
                            obj_id: player.slot as i32,
                            weapon_id: num2,
                            accessory: num3,
                            extensions: num4,
                            ..Default::default()
                        });
                    }
                }
            }
            s.write_h(action).write_c(value).write_c(flag);
        }

        if has_flag(a.flag, EV_ANIMATION) {
            num1 += EV_ANIMATION;
            s.write_h(c.uh())
                .write_h(c.uh())
                .write_h(c.uh())
                .write_h(c.uh());
        }

        if has_flag(a.flag, EV_POS_ROTATION) {
            num1 += EV_POS_ROTATION;
            let (cam_x, cam_y, area, rz, rx, ry) = (c.uh(), c.uh(), c.uh(), c.uh(), c.uh(), c.uh());
            if slot < 18 {
                let new_pos = Half3 {
                    x: rx,
                    y: ry,
                    z: rz,
                };
                if slot == packet.slot as usize {
                    let is_host = self.is_host_peer(&self.rooms[room_idx], &packet.peer);
                    let fallback_now = self.now();
                    self.ac.check_move_speed(
                        &self.cfg,
                        self.out.as_deref(),
                        is_host,
                        &mut self.rooms[room_idx],
                        slot,
                        packet,
                        new_pos,
                        fallback_now,
                    );
                }
                if let Some(pl) = self.rooms[room_idx].get_player_mut(slot as i32) {
                    pl.position = new_pos;
                }
            }
            a.flag |= EV_SOUND_POS_ROTATION;
            s.write_h(cam_x)
                .write_h(cam_y)
                .write_h(area)
                .write_h(rz)
                .write_h(rx)
                .write_h(ry);
        }

        if has_flag(a.flag, EV_SOUND_POS_ROTATION) {
            num1 += EV_SOUND_POS_ROTATION;
            s.write_t(pkt_time);
        }

        if has_flag(a.flag, EV_USE_OBJECT) {
            num1 += EV_USE_OBJECT;
            let n = c.c() as usize;
            struct UseObjInfo {
                object_id: u16,
                use_val: u8,
                space_flags: u8,
            }
            let mut infos = Vec::with_capacity(n);
            for _ in 0..n {
                infos.push(UseObjInfo {
                    object_id: c.uh(),
                    use_val: c.c(),
                    space_flags: c.c(),
                });
            }
            let now_ms = self.now();
            let bot_mode = self.rooms[room_idx].bot_mode;
            let mut kept = Vec::with_capacity(n);
            for u in infos {
                if !bot_mode && u.object_id != 0xffff {
                    if let Some(oi) = self.rooms[room_idx].get_object_mut(u.object_id as i32) {
                        let skip_obj =
                            has_flag(u.space_flags as u32, HELI_IN_MOVE) && oi.use_date == 0;
                        if has_flag(u.space_flags as u32, HELI_STOPPED) {
                            if let (Some(anim), Some(model)) =
                                (oi.animation.clone(), oi.model.clone())
                            {
                                if anim.id == 0 {
                                    get_anim_into(
                                        model.as_ref(),
                                        anim.next_anim,
                                        0.0,
                                        0.0,
                                        oi,
                                        now_ms,
                                    );
                                }
                            }
                        }
                        if !skip_obj {
                            let anim2 = oi.animation.as_ref().map(|an| an.id).unwrap_or(255);
                            let special_use = ((now_ms - oi.use_date) as f64) / 1000.0;
                            objs.push(ObjectHitInfo {
                                typ: 3,
                                obj_sync_id: 1,
                                obj_id: oi.id,
                                obj_life: oi.life,
                                anim_id1: 255,
                                anim_id2: anim2,
                                special_use,
                                ..Default::default()
                            });
                        }
                    }
                    kept.push(u);
                }
            }
            s.write_c(kept.len() as u8);
            for u in kept {
                s.write_h(u.object_id)
                    .write_c(u.use_val)
                    .write_c(u.space_flags);
            }
        }

        if has_flag(a.flag, EV_ACTION_FOR_OBJECT_SYNC) {
            num1 += EV_ACTION_FOR_OBJECT_SYNC;
            let (u1, u2) = (c.c(), c.c());
            if self.rooms[room_idx].get_player(slot as i32).is_some() {
                self.sync_info(room_idx, &mut objs, 1);
            }
            s.write_c(u1).write_c(u2);
        }

        if has_flag(a.flag, EV_RADIO_CHAT) {
            num1 += EV_RADIO_CHAT;
            s.write_c(c.c()).write_c(c.c());
        }

        if has_flag(a.flag, EV_WEAPON_SYNC) {
            let wid = c.d32();
            let (acc, ext) = (c.c(), c.c());
            let st = self.ac.stats_of(&self.data, wid);
            let player_exists = self.rooms[room_idx].get_player(slot as i32).is_some();
            let mission = st.is_some_and(|st_v| st_v.mission);
            let has_lo = self
                .ac
                .has_loadout_weapon(
                    &self.cfg,
                    &self.data,
                    self.rooms[room_idx].get_player(slot as i32),
                    wid,
                )
                .is_some();
            if player_exists && !mission && !has_lo {
                a.flag &= !EV_WEAPON_SYNC;
            } else {
                num1 += EV_WEAPON_SYNC;
                if let Some(pl) = self.rooms[room_idx].get_player_mut(slot as i32) {
                    pl.weapon_id = wid;
                    pl.accessory = acc as i32;
                    pl.extensions = ext as i32;
                    pl.weapon_class = id_statics(wid, 2);
                    self.sync_info(room_idx, &mut objs, 2);
                }
                s.write_i32(wid).write_c(acc).write_c(ext);
            }
        }

        if has_flag(a.flag, EV_WEAPON_RECOIL) {
            num1 += EV_WEAPON_RECOIL;
            s.write_t(c.t())
                .write_t(c.t())
                .write_t(c.t())
                .write_t(c.t())
                .write_t(c.t())
                .write_c(c.c())
                .write_i32(c.d32())
                .write_c(c.c())
                .write_c(c.c());
        }

        if has_flag(a.flag, EV_HP_SYNC) {
            num1 += EV_HP_SYNC;
            s.write_h(c.uh());
        }

        if has_flag(a.flag, EV_SUICIDE) {
            num1 += EV_SUICIDE;
            let n = c.c() as usize;
            struct SuicideHit {
                pos: Half3,
                weapon_id: i32,
                accessory: u8,
                ext: u8,
                hit_info: u32,
            }
            let mut hits = Vec::with_capacity(n);
            for _ in 0..n {
                hits.push(SuicideHit {
                    pos: c.uhv(),
                    weapon_id: c.d32(),
                    accessory: c.c(),
                    ext: c.c(),
                    hit_info: c.ud(),
                });
            }
            let mut deaths = Vec::new();
            let mut kept = Vec::new();
            if self.rooms[room_idx].get_player(slot as i32).is_some() {
                let mut object_id = -1i32;
                let mut weapon_id = 0i32;
                for su in hits {
                    let alive = self.rooms[room_idx]
                        .get_player(slot as i32)
                        .is_some_and(|p| !p.dead && p.life > 0);
                    if alive {
                        let dmg = (su.hit_info >> 20) as i32;
                        let killer_id = ((su.hit_info >> 11) & 511) as i32;
                        let ot = ((su.hit_info >> 10) & 1) as i32;
                        let part = ((su.hit_info >> 4) & 63) as i32;
                        let death = (su.hit_info & 15) as i32;
                        if ot == 1 || ot == 0 {
                            object_id = killer_id;
                        }
                        weapon_id = su.weapon_id;
                        self.simple_death(
                            room_idx,
                            &mut deaths,
                            &mut objs,
                            slot,
                            slot,
                            dmg,
                            death,
                            part,
                        );
                        if dmg > 0 {
                            if self.cfg.use_hit_marker {
                                self.hit_marker(room_idx, slot, death, HIT_TYPE_NORMAL, dmg);
                            }
                            let life_after = self.rooms[room_idx]
                                .get_player(slot as i32)
                                .map(|p| p.life)
                                .unwrap_or(0);
                            objs.push(ObjectHitInfo {
                                typ: 2,
                                obj_id: slot as i32,
                                obj_life: life_after,
                                hit_part: part,
                                killer_slot: object_id,
                                position: su.pos,
                                death_type: death,
                                weapon_id,
                                ..Default::default()
                            });
                        }
                        kept.push(su);
                    }
                }
                if !deaths.is_empty() {
                    self.death_sync(room_idx, slot, object_id, weapon_id, &deaths);
                }
            }
            s.write_c(kept.len() as u8);
            for su in kept {
                write_hv(&mut s, su.pos);
                s.write_i32(su.weapon_id)
                    .write_c(su.accessory)
                    .write_c(su.ext)
                    .write_d(su.hit_info);
            }
        }

        if has_flag(a.flag, EV_MISSION_DATA) {
            num1 += EV_MISSION_DATA;
            let plant_time = c.t();
            let mut bomb = c.c();
            let bomb_enum = (bomb & 15) as i32;
            let bomb_id = (bomb >> 4) as usize;
            let maybe_bomb = {
                let rm = &self.rooms[room_idx];
                rm.map.as_ref().and_then(|m| m.bombs.get(bomb_id).cloned())
            };
            if let Some(bp) = maybe_bomb {
                let (dead, pos, c4_time, c4_first, plant_dur, defuse_dur, team, has_c4, bomb_pos) = {
                    let rm = &self.rooms[room_idx];
                    if let Some(pl) = rm.get_player(slot as i32) {
                        (
                            pl.dead,
                            pl.position,
                            pl.c4_time,
                            pl.c4_first,
                            pl.plant_duration,
                            pl.defuse_duration,
                            swapped_team(pl, rm),
                            rm.has_c4,
                            rm.bomb_position,
                        )
                    } else {
                        (
                            true,
                            Half3::default(),
                            0.0,
                            0,
                            0.0,
                            0.0,
                            -1,
                            false,
                            Half3::default(),
                        )
                    }
                };
                if !dead && plant_time > 0.0 && (bomb_enum & BOMB_FLAG_STOP) == 0 {
                    let is_defuse = (bomb_enum & BOMB_FLAG_DEFUSE) != 0;
                    let target = if is_defuse {
                        bomb_pos
                    } else if (bomb_enum & BOMB_FLAG_START) != 0 {
                        bp.position
                    } else {
                        Half3::default()
                    };
                    let d5 = dist3(vec_of(pos), vec_of(target));
                    if (bp.every_where || d5 <= 2.0)
                        && ((team == TEAM_CT && is_defuse) || (team == TEAM_FR && !is_defuse))
                    {
                        let now_ms = self.now();
                        let mut eff_c4_first = c4_first;
                        if (c4_time - plant_time).abs() > f32::EPSILON {
                            eff_c4_first = now_ms;
                            if let Some(pl) = self.rooms[room_idx].get_player_mut(slot as i32) {
                                pl.c4_first = now_ms;
                                pl.c4_time = plant_time;
                            }
                        }
                        let dur = self.duration(eff_c4_first);
                        let need = if is_defuse { defuse_dur } else { plant_dur };
                        if ((pkt_time as f64) >= (plant_time as f64) + need || dur >= need)
                            && ((!has_c4 && (bomb_enum & BOMB_FLAG_START) != 0)
                                || (has_c4 && is_defuse))
                        {
                            self.rooms[room_idx].has_c4 = !has_c4;
                            bomb |= 2;
                            let t = if is_defuse { 1 } else { 0 };
                            self.bomb_sync(room_idx, slot, t, bomb_id as i32);
                        }
                    }
                }
            }
            s.write_t(plant_time).write_c(bomb);
        }

        if has_flag(a.flag, EV_DROP_WEAPON) {
            num1 += EV_DROP_WEAPON;
            let d = read_drop_info(&mut c);
            let grp = self.ac.group_of(&self.data, d.weapon_id);
            let rm = &mut self.rooms[room_idx];
            rm.dropped.insert(grp);
            let mut counter = 0u8;
            if !rm.bot_mode {
                rm.drop_counter = (rm.drop_counter + 1) & 0xff;
                if rm.drop_counter > self.cfg.max_drop_wpn_count {
                    rm.drop_counter = 0;
                }
                counter = rm.drop_counter as u8;
                if let Some(pl) = rm.get_player_mut(slot as i32) {
                    if let Some(eq) = &mut pl.equip {
                        let st_cat = id_statics(d.weapon_id, 1);
                        if st_cat == 1 {
                            eq.wpn_primary = 0;
                        } else if st_cat == 2 {
                            eq.wpn_secondary = 0;
                        }
                    }
                }
            }
            write_drop_info(&mut s, d, &self.cfg, d.flags.wrapping_add(counter));
        }

        if has_flag(a.flag, EV_GET_WEAPON_FOR_CLIENT) {
            num1 += EV_GET_WEAPON_FOR_CLIENT;
            let d = read_drop_info(&mut c);
            let grp = self.ac.group_of(&self.data, d.weapon_id);
            let dropped_has = self.rooms[room_idx].dropped.contains(&grp);
            if dropped_has {
                let mut alt_to_add = None;
                if let Some(st) = self.ac.stats_of(&self.data, d.weapon_id) {
                    if st.alt > 0 {
                        alt_to_add = Some(st.alt);
                    }
                }
                if let Some(pl) = self.rooms[room_idx].get_player_mut(slot as i32) {
                    if let Some(lo) = &mut pl.loadout {
                        lo.insert(d.weapon_id);
                        if let Some(alt) = alt_to_add {
                            lo.insert(alt);
                        }
                    }
                }
            }
            let bot_mode = self.rooms[room_idx].bot_mode;
            if !bot_mode {
                if let Some(pl) = self.rooms[room_idx].get_player_mut(slot as i32) {
                    if let Some(eq) = &mut pl.equip {
                        let st_cat = id_statics(d.weapon_id, 1);
                        if st_cat == 1 {
                            eq.wpn_primary = d.weapon_id;
                        } else if st_cat == 2 {
                            eq.wpn_secondary = d.weapon_id;
                        }
                    }
                }
            }
            write_drop_info(&mut s, d, &self.cfg, d.flags);
        }

        if has_flag(a.flag, EV_FIRE_DATA) {
            num1 += EV_FIRE_DATA;
            s.write_c(c.c())
                .write_c(c.c())
                .write_i16(c.h())
                .write_i32(c.d32())
                .write_c(c.c())
                .write_c(c.c())
                .write_h(c.uh())
                .write_h(c.uh())
                .write_h(c.uh());
        }

        if has_flag(a.flag, EV_CHARA_FIRE_N_HIT_DATA) {
            num1 += EV_CHARA_FIRE_N_HIT_DATA;
            let n = c.c() as usize;
            s.write_c(n as u8);
            for _ in 0..n {
                s.write_i32(c.d32())
                    .write_c(c.c())
                    .write_c(c.c())
                    .write_d(c.ud())
                    .write_i16(c.h())
                    .write_h(c.uh())
                    .write_h(c.uh())
                    .write_h(c.uh());
            }
        }

        if has_flag(a.flag, EV_HIT_DATA) {
            num1 += EV_HIT_DATA;
            let n = c.c() as usize;
            let mut hits = Vec::with_capacity(n);
            for _ in 0..n {
                let start_bullet = c.tv();
                let end_bullet = c.tv();
                let bullet_pos = c.tv();
                let boom_info = c.uh();
                let object_id = c.uh();
                let hit_index = c.ud();
                let weapon_id = c.d32();
                let accessory = c.c();
                let extensions = c.c();
                let hit_enum = ((hit_index >> 17) & 7) as i32;
                let mut boom_players = Vec::new();
                if boom_info > 0 {
                    for k in 0..18 {
                        if (boom_info & (1u16 << k)) != 0 {
                            boom_players.push(k);
                        }
                    }
                }
                let weapon_class = id_statics(weapon_id, 2);
                hits.push(HitDataInfo {
                    start_bullet,
                    end_bullet,
                    bullet_pos,
                    boom_info,
                    object_id,
                    hit_index,
                    weapon_id,
                    accessory,
                    extensions,
                    hit_enum,
                    boom_players,
                    weapon_class,
                });
            }

            let mut deaths = Vec::new();
            let mut kept = Vec::new();
            if self.rooms[room_idx].get_player(slot as i32).is_some() {
                let mut weapon_id = 0i32;
                let prop_break = hits.iter().any(|h| {
                    no_effect_object(&self.rooms[room_idx], h.hit_index, h.object_id as i32)
                });
                let single_hit = hits.len() == 1;
                let is_host = self.is_host_peer(&self.rooms[room_idx], &packet.peer);
                for hit in hits {
                    if !self.ac.screen_hit(
                        &self.cfg,
                        &self.data,
                        self.out.as_deref(),
                        is_host,
                        &mut self.rooms[room_idx],
                        slot,
                        packet,
                        &hit,
                        prop_break,
                        single_hit,
                    ) {
                        continue;
                    }
                    let mut keep_this = true;
                    if hit.hit_enum != HIT_TYPE_HELMET_PROTECTION
                        && hit.hit_enum != HIT_TYPE_HEADSHOT_PROTECTION
                    {
                        let mut damage = (hit.hit_index >> 21) as i32;
                        let object_id = hit.object_id as i32;
                        let part = ((hit.hit_index >> 11) & 63) as i32;
                        let mut death_type = DEATH_DEFAULT;
                        weapon_id = hit.weapon_id;
                        let ht = (hit.hit_index & 3) as i32;
                        match ht {
                            OBJ_TYPE_USER => {
                                let valid = {
                                    let rm = &self.rooms[room_idx];
                                    let attacker_ok = rm
                                        .get_player(slot as i32)
                                        .is_some_and(|p| p.respawn_is_valid() && !p.dead);
                                    let victim_ok = rm
                                        .get_player(object_id)
                                        .is_some_and(|v| !v.dead && !v.immortal);
                                    attacker_ok && victim_ok
                                };
                                if valid {
                                    if part == HIT_PART_HEAD {
                                        death_type = DEATH_HEADSHOT;
                                    }
                                    let rm = &self.rooms[room_idx];
                                    let v_team =
                                        rm.get_player(object_id).map(|v| v.team).unwrap_or(TEAM_FR);
                                    if rm.room_type == ROOM_COND_DEATH_MATCH
                                        && rm.rule == MAP_RULE_HEAD_HUNTER
                                        && death_type != DEATH_HEADSHOT
                                    {
                                        damage = 1;
                                    } else if rm.room_type != ROOM_COND_BOSS
                                        || death_type != DEATH_HEADSHOT
                                    {
                                        if rm.room_type == ROOM_COND_DEATH_MATCH
                                            && rm.rule == MAP_RULE_CHAOS
                                        {
                                            damage = 200;
                                        }
                                    } else if (rm.last_round == 1 && v_team == TEAM_FR)
                                        || (rm.last_round == 2 && v_team == TEAM_CT)
                                    {
                                        damage /= 10;
                                    }
                                    let v_slot = object_id as usize;
                                    self.simple_death(
                                        room_idx,
                                        &mut deaths,
                                        &mut objs,
                                        slot,
                                        v_slot,
                                        damage,
                                        death_type,
                                        part,
                                    );
                                    if damage > 0 {
                                        if self.cfg.use_hit_marker {
                                            self.hit_marker(
                                                room_idx,
                                                slot,
                                                death_type,
                                                hit.hit_enum,
                                                damage,
                                            );
                                        }
                                        let rm = &self.rooms[room_idx];
                                        let v_life =
                                            rm.get_player(object_id).map(|v| v.life).unwrap_or(0);
                                        let v_pos = rm
                                            .get_player(object_id)
                                            .map(|v| v.position)
                                            .unwrap_or_default();
                                        let a_pos = rm
                                            .get_player(slot as i32)
                                            .map(|p| p.position)
                                            .unwrap_or_default();
                                        objs.push(ObjectHitInfo {
                                            typ: 2,
                                            obj_id: object_id,
                                            obj_life: v_life,
                                            hit_part: part,
                                            killer_slot: slot as i32,
                                            position: half_sub(v_pos, a_pos),
                                            death_type,
                                            weapon_id,
                                            ..Default::default()
                                        });
                                    }
                                } else {
                                    keep_this = false;
                                }
                            }
                            OBJ_TYPE_USER_OBJECT => {}
                            OBJ_TYPE_OBJECT => {
                                let now_ms = self.now();
                                let model_opt = self.rooms[room_idx]
                                    .get_object(object_id)
                                    .and_then(|oi| oi.model.clone());
                                if let Some(model) = model_opt {
                                    if model.destroyable {
                                        let life_before = self.rooms[room_idx]
                                            .get_object(object_id)
                                            .map(|oi| oi.life)
                                            .unwrap_or(0);
                                        if life_before > 0 {
                                            let new_life = (life_before - damage).max(0);
                                            let destroy_state = model.check_destroy_state(new_life);
                                            if let Some(oi) =
                                                self.rooms[room_idx].get_object_mut(object_id)
                                            {
                                                oi.life = new_life;
                                                oi.destroy_state = destroy_state;
                                            }
                                            if new_life == 0 {
                                                self.boom_death(
                                                    room_idx,
                                                    slot,
                                                    damage,
                                                    weapon_id,
                                                    &mut deaths,
                                                    &mut objs,
                                                    &hit.boom_players,
                                                    HIT_PART_ALL,
                                                    DEATH_OBJECT_EXPLOSION,
                                                );
                                            }
                                            self.sabotage_destroy(
                                                room_idx, slot, &model, new_life, damage,
                                            );
                                            let (dur, anim2) = {
                                                let oi = self.rooms[room_idx]
                                                    .get_object_mut(object_id)
                                                    .unwrap();
                                                let dur = ((now_ms - oi.use_date) as f64) / 1000.0;
                                                if let Some(anim) = oi.animation.clone() {
                                                    if anim.duration > 0.0 && dur >= anim.duration {
                                                        get_anim_into(
                                                            &model,
                                                            anim.next_anim,
                                                            dur,
                                                            anim.duration,
                                                            oi,
                                                            now_ms,
                                                        );
                                                    }
                                                }
                                                let anim2 = oi
                                                    .animation
                                                    .as_ref()
                                                    .map(|x| x.id)
                                                    .unwrap_or(255);
                                                (dur, anim2)
                                            };
                                            let sync_id = if model.need_sync { 1 } else { 0 };
                                            objs.push(ObjectHitInfo {
                                                typ: model.update_id,
                                                obj_id: object_id,
                                                obj_life: new_life,
                                                killer_slot: slot as i32,
                                                obj_sync_id: sync_id,
                                                special_use: dur,
                                                anim_id1: model.animation,
                                                anim_id2: anim2,
                                                destroy_state,
                                                ..Default::default()
                                            });
                                        }
                                    } else if self.cfg.send_fail_msg && object_id < 0x8000 {
                                        self.log(&format!(
                                            "Fire Obj: {object_id} Map: {} Invalid Object.",
                                            self.rooms[room_idx].map_id
                                        ));
                                    }
                                } else if self.cfg.send_fail_msg && object_id < 0x8000 {
                                    self.log(&format!(
                                        "Fire Obj: {object_id} Map: {} Invalid Object.",
                                        self.rooms[room_idx].map_id
                                    ));
                                }
                            }
                            other => {
                                self.log(&format!("HitType: ({other}) Slot: {slot}"));
                            }
                        }
                    }
                    if keep_this {
                        kept.push(hit);
                    }
                }
                if !deaths.is_empty() {
                    self.death_sync(room_idx, slot, 255, weapon_id, &deaths);
                }
            }
            s.write_c(kept.len() as u8);
            for h in kept {
                write_tv(&mut s, h.start_bullet);
                write_tv(&mut s, h.end_bullet);
                write_tv(&mut s, h.bullet_pos);
                s.write_h(h.boom_info)
                    .write_h(h.object_id)
                    .write_d(h.hit_index)
                    .write_i32(h.weapon_id)
                    .write_c(h.accessory)
                    .write_c(h.extensions);
            }
        }

        if has_flag(a.flag, EV_GRENADE_HIT) {
            num1 += EV_GRENADE_HIT;
            let n = c.c() as usize;
            let mut hits = Vec::with_capacity(n);
            for _ in 0..n {
                let weapon_id = c.d32();
                let accessory = c.c();
                let extensions = c.c();
                let boom_info = c.uh();
                let object_id = c.uh();
                let hit_info = c.ud();
                let player_pos = c.uhv();
                let fire_pos = c.uhv();
                let hit_pos = c.uhv();
                let grenades_count = c.uh();
                let death_type = c.c();
                let hit_enum = ((hit_info >> 17) & 7) as i32;
                let mut boom_players = Vec::new();
                if boom_info > 0 {
                    for k in 0..18 {
                        if (boom_info & (1u16 << k)) != 0 {
                            boom_players.push(k);
                        }
                    }
                }
                let weapon_class = id_statics(weapon_id, 2);
                hits.push(GrenadeHitInfo {
                    weapon_id,
                    accessory,
                    extensions,
                    boom_info,
                    object_id,
                    hit_info,
                    player_pos,
                    fire_pos,
                    hit_pos,
                    grenades_count,
                    death_type,
                    hit_enum,
                    boom_players,
                    weapon_class,
                });
            }

            let mut deaths = Vec::new();
            let mut kept = Vec::new();
            if self.rooms[room_idx].get_player(slot as i32).is_some() {
                let mut num7 = -1i32;
                let mut weapon_id = 0i32;
                let is_host = self.is_host_peer(&self.rooms[room_idx], &packet.peer);
                for hit in hits {
                    let Some(v) = self.ac.screen_grenade_hit(
                        &self.cfg,
                        &self.data,
                        self.out.as_deref(),
                        is_host,
                        &mut self.rooms[room_idx],
                        slot,
                        packet,
                        &hit,
                    ) else {
                        continue;
                    };
                    let mut damage = v;
                    let object_id = hit.object_id as i32;
                    let part = ((hit.hit_info >> 11) & 63) as i32;
                    weapon_id = hit.weapon_id;
                    let ht = (hit.hit_info & 3) as i32;
                    let mut keep_this = true;
                    match ht {
                        OBJ_TYPE_USER => {
                            num7 += 1;
                            let ok = {
                                let rm = &self.rooms[room_idx];
                                let p_ok = rm
                                    .get_player(slot as i32)
                                    .is_some_and(|p| p.respawn_is_valid());
                                let v_ok = rm
                                    .get_player(object_id)
                                    .is_some_and(|v| !v.dead && !v.immortal);
                                damage > 0 && p_ok && v_ok
                            };
                            if ok {
                                let team = if num7 % 2 == 0 { TEAM_FR } else { TEAM_CT };
                                if hit.death_type as i32 == DEATH_MEDICAL_KIT {
                                    if let Some(vic) =
                                        self.rooms[room_idx].get_player_mut(object_id)
                                    {
                                        vic.life += damage;
                                        vic.check_life_value();
                                    }
                                } else {
                                    if hit.death_type as i32 == DEATH_BOOM
                                        && hit.weapon_class != CLASS_DINO
                                        && (team == TEAM_FR || team == TEAM_CT)
                                    {
                                        damage = ((damage as f64) / 2.7).ceil() as i32;
                                    }
                                    self.simple_death(
                                        room_idx,
                                        &mut deaths,
                                        &mut objs,
                                        slot,
                                        object_id as usize,
                                        damage,
                                        hit.death_type as i32,
                                        part,
                                    );
                                }
                                if damage > 0 {
                                    if self.cfg.use_hit_marker {
                                        self.hit_marker(
                                            room_idx,
                                            slot,
                                            hit.death_type as i32,
                                            hit.hit_enum,
                                            damage,
                                        );
                                    }
                                    let rm = &self.rooms[room_idx];
                                    let v_life =
                                        rm.get_player(object_id).map(|v| v.life).unwrap_or(0);
                                    let v_pos = rm
                                        .get_player(object_id)
                                        .map(|v| v.position)
                                        .unwrap_or_default();
                                    let a_pos = rm
                                        .get_player(slot as i32)
                                        .map(|p| p.position)
                                        .unwrap_or_default();
                                    objs.push(ObjectHitInfo {
                                        typ: 2,
                                        obj_id: object_id,
                                        obj_life: v_life,
                                        hit_part: part,
                                        killer_slot: slot as i32,
                                        position: half_sub(v_pos, a_pos),
                                        death_type: hit.death_type as i32,
                                        weapon_id,
                                        ..Default::default()
                                    });
                                }
                            } else {
                                keep_this = false;
                            }
                        }
                        OBJ_TYPE_USER_OBJECT => {}
                        OBJ_TYPE_OBJECT => {
                            let model_opt = self.rooms[room_idx]
                                .get_object(object_id)
                                .and_then(|oi| oi.model.clone());
                            if let Some(model) = model_opt {
                                if model.destroyable {
                                    let life_before = self.rooms[room_idx]
                                        .get_object(object_id)
                                        .map(|oi| oi.life)
                                        .unwrap_or(0);
                                    if life_before > 0 {
                                        let new_life = (life_before - damage).max(0);
                                        let destroy_state = model.check_destroy_state(new_life);
                                        if let Some(oi) =
                                            self.rooms[room_idx].get_object_mut(object_id)
                                        {
                                            oi.life = new_life;
                                            oi.destroy_state = destroy_state;
                                        }
                                        if new_life == 0 {
                                            self.boom_death(
                                                room_idx,
                                                slot,
                                                damage,
                                                weapon_id,
                                                &mut deaths,
                                                &mut objs,
                                                &hit.boom_players,
                                                HIT_PART_ALL,
                                                DEATH_OBJECT_EXPLOSION,
                                            );
                                        }
                                        self.sabotage_destroy(
                                            room_idx, slot, &model, new_life, damage,
                                        );
                                        if damage > 0 {
                                            let oi =
                                                self.rooms[room_idx].get_object(object_id).unwrap();
                                            let anim2 =
                                                oi.animation.as_ref().map(|x| x.id).unwrap_or(255);
                                            let sync_id = if model.need_sync { 1 } else { 0 };
                                            let dur = self.duration(oi.use_date);
                                            objs.push(ObjectHitInfo {
                                                typ: model.update_id,
                                                obj_id: oi.id,
                                                obj_life: oi.life,
                                                killer_slot: slot as i32,
                                                obj_sync_id: sync_id,
                                                anim_id1: model.animation,
                                                anim_id2: anim2,
                                                destroy_state: oi.destroy_state,
                                                special_use: dur,
                                                ..Default::default()
                                            });
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    if keep_this {
                        kept.push(hit);
                    }
                }
                if !deaths.is_empty() {
                    self.death_sync(room_idx, slot, 255, weapon_id, &deaths);
                }
            }
            s.write_c(kept.len() as u8);
            for h in kept {
                s.write_i32(h.weapon_id)
                    .write_c(h.accessory)
                    .write_c(h.extensions)
                    .write_h(h.boom_info)
                    .write_h(h.object_id)
                    .write_d(h.hit_info);
                write_hv(&mut s, h.player_pos);
                write_hv(&mut s, h.fire_pos);
                write_hv(&mut s, h.hit_pos);
                s.write_h(h.grenades_count).write_c(h.death_type);
            }
        }

        if has_flag(a.flag, EV_GET_WEAPON_FOR_HOST) {
            num1 += EV_GET_WEAPON_FOR_HOST;
            s.write_c(c.c())
                .write_h(c.uh())
                .write_h(c.uh())
                .write_h(c.uh())
                .write_c(c.c())
                .write_i32(c.d32())
                .write_c(c.c());
        }
        if has_flag(a.flag, EV_FIRE_DATA_ON_OBJECT) {
            num1 += EV_FIRE_DATA_ON_OBJECT;
            s.write_c(c.c()).write_c(c.c()).write_c(c.c());
        }
        if has_flag(a.flag, EV_FIRE_N_HIT_DATA_ON_OBJECT) {
            num1 += EV_FIRE_N_HIT_DATA_ON_OBJECT;
            let portal = c.uh();
            if self.rooms[room_idx]
                .get_player(slot as i32)
                .is_some_and(|p| !p.dead)
            {
                self.portal_pass(room_idx, slot, portal as i32);
            }
            s.write_h(portal);
        }
        if has_flag(a.flag, EV_SEIZE_DATA_FOR_CLIENT) {
            num1 += EV_SEIZE_DATA_FOR_CLIENT;
            s.write_t(c.t()).write_c(c.c());
        }
        if num1 != a.flag {
            self.log(&format!(
                "PVP - Missing Flag Events: '{}' | '{}'",
                a.flag,
                a.flag.wrapping_sub(num1)
            ));
        }
        (objs, s.into_bytes())
    }

    fn sync_info(&mut self, room_idx: usize, objs: &mut Vec<ObjectHitInfo>, typ: i32) {
        let now_ms = self.now();
        let (bot_mode, objs_valid, last_objs_sync, last_players_sync) = {
            let rm = &self.rooms[room_idx];
            (
                rm.bot_mode,
                rm.objects_is_valid(),
                rm.last_objs_sync,
                rm.last_players_sync,
            )
        };
        if bot_mode || !objs_valid {
            return;
        }
        let d1 = ((now_ms - last_objs_sync) as f64) / 1000.0;
        let d2 = ((now_ms - last_players_sync) as f64) / 1000.0;
        if d1 >= 0.5 && (typ & 1) == 1 {
            let rm = &mut self.rooms[room_idx];
            rm.last_objs_sync = now_ms;
            for oi in &mut rm.objects {
                if let Some(model) = oi.model.clone() {
                    if (model.destroyable && oi.life != model.life) || model.need_sync {
                        let d3 = ((now_ms - oi.use_date) as f64) / 1000.0;
                        if let Some(anim) = oi.animation.clone() {
                            if anim.duration > 0.0 && d3 >= anim.duration {
                                get_anim_into(
                                    &model,
                                    anim.next_anim,
                                    d3,
                                    anim.duration,
                                    oi,
                                    now_ms,
                                );
                            }
                        }
                        let sync_id = if model.need_sync { 1 } else { 0 };
                        let anim2 = oi.animation.as_ref().map(|a| a.id).unwrap_or(255);
                        objs.push(ObjectHitInfo {
                            typ: model.update_id,
                            obj_sync_id: sync_id,
                            anim_id1: model.animation,
                            anim_id2: anim2,
                            destroy_state: oi.destroy_state,
                            obj_id: model.id,
                            obj_life: oi.life,
                            special_use: d3,
                            ..Default::default()
                        });
                    }
                }
            }
        }
        if d2 < 0.5 || (typ & 2) != 2 {
            return;
        }
        let rm = &mut self.rooms[room_idx];
        rm.last_players_sync = now_ms;
        for p in &rm.players {
            if !p.immortal && (p.max_life != p.life || p.dead) {
                objs.push(ObjectHitInfo {
                    typ: 4,
                    obj_id: p.slot as i32,
                    obj_life: p.life,
                    ..Default::default()
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn simple_death(
        &mut self,
        room_idx: usize,
        deaths: &mut Vec<DeathServerData>,
        objs: &mut Vec<ObjectHitInfo>,
        killer_slot: usize,
        victim_slot: usize,
        damage: i32,
        death_type: i32,
        part: i32,
    ) {
        let now_ms = self.now();
        let (room_id, v_life, v_pos) = {
            let rm = &mut self.rooms[room_idx];
            let room_id = rm.room_id;
            let Some(v) = rm.get_player_mut(victim_slot as i32) else {
                return;
            };
            v.life -= damage;
            if v.life <= 0 {
                v.life = 0;
                v.dead = true;
                v.last_die = now_ms;
            }
            (room_id, v.life, v.position)
        };
        self.add_assist(room_id, victim_slot, killer_slot, v_life);
        if v_life > 0 {
            if let Some(v) = self.rooms[room_idx].get_player_mut(victim_slot as i32) {
                v.dead = false;
            }
            objs.push(ObjectHitInfo {
                typ: 5,
                obj_id: victim_slot as i32,
                killer_slot: killer_slot as i32,
                death_type,
                obj_life: v_life,
                hit_part: part,
                ..Default::default()
            });
        } else {
            self.kill_slot(
                room_idx,
                deaths,
                victim_slot,
                killer_slot,
                death_type,
                v_pos,
            );
        }
    }

    fn kill_slot(
        &mut self,
        room_idx: usize,
        deaths: &mut Vec<DeathServerData>,
        victim_slot: usize,
        killer_slot: usize,
        death_type: i32,
        v_pos: Half3,
    ) {
        let now_ms = self.now();
        let room_id = {
            let rm = &mut self.rooms[room_idx];
            if let Some(v) = rm.get_player_mut(victim_slot as i32) {
                v.life = 0;
                v.dead = true;
                v.last_die = now_ms;
            }
            rm.room_id
        };
        let mut assist_slot = killer_slot as i32;
        if let Some(idx) = self
            .assists
            .iter()
            .position(|a| a.victim == victim_slot && a.room_id == room_id)
        {
            if self.assists[idx].is_assist {
                assist_slot = self.assists[idx].killer as i32;
            }
            self.assists.remove(idx);
        }
        deaths.push(DeathServerData {
            slot: victim_slot,
            pos: v_pos,
            death_type,
            assist_slot,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn boom_death(
        &mut self,
        room_idx: usize,
        killer_slot: usize,
        damage: i32,
        weapon_id: i32,
        deaths: &mut Vec<DeathServerData>,
        objs: &mut Vec<ObjectHitInfo>,
        boom_players: &[usize],
        part: i32,
        death_type: i32,
    ) {
        for &b in boom_players {
            let info = self.rooms[room_idx]
                .get_player(b as i32)
                .filter(|p| !p.dead)
                .map(|p| (p.position, p.life));
            if let Some((b_pos, _)) = info {
                self.kill_slot(room_idx, deaths, b, killer_slot, death_type, b_pos);
                if damage > 0 {
                    if self.cfg.use_hit_marker {
                        self.hit_marker(room_idx, killer_slot, death_type, HIT_TYPE_NORMAL, damage);
                    }
                    let k_pos = self.rooms[room_idx]
                        .get_player(killer_slot as i32)
                        .map(|p| p.position)
                        .unwrap_or_default();
                    objs.push(ObjectHitInfo {
                        typ: 2,
                        obj_id: b as i32,
                        obj_life: 0,
                        hit_part: part,
                        killer_slot: killer_slot as i32,
                        position: half_sub(b_pos, k_pos),
                        death_type,
                        weapon_id,
                        ..Default::default()
                    });
                }
            }
        }
    }

    fn sabotage_destroy(
        &mut self,
        room_idx: usize,
        slot: usize,
        model: &ObjectModel,
        oi_life: i32,
        damage: i32,
    ) {
        let rm = &mut self.rooms[room_idx];
        if model.ultra_sync <= 0
            || (rm.room_type != ROOM_COND_DESTROY && rm.room_type != ROOM_COND_DEFENSE)
        {
            return;
        }
        if model.ultra_sync == 1 || model.ultra_sync == 3 {
            rm.bar1 = oi_life;
        } else if model.ultra_sync == 2 || model.ultra_sync == 4 {
            rm.bar2 = oi_life;
        }
        if slot < 18 {
            rm.slot_damage[slot] += damage;
        }
        if let Some(sink) = &self.out {
            let us = if model.ultra_sync == 4 { 2 } else { 1 };
            sink.game(GameSyncOut {
                msg_type: "sabotage".to_string(),
                room: Self::ref_of(rm),
                slot: slot as i32,
                bar1: rm.bar1,
                bar2: rm.bar2,
                ultra_sync: us,
                damage,
                slot_damage: rm.slot_damage.to_vec(),
                ..Default::default()
            });
        }
    }

    fn add_assist(&mut self, room_id: i32, victim: usize, killer: usize, life: i32) {
        if killer == victim {
            return;
        }
        self.assists.push(AssistServerData {
            room_id,
            killer,
            victim,
            is_killer: life <= 0,
            victim_dead: life <= 0,
            is_assist: life > 0,
        });
    }

    fn death_sync(
        &self,
        room_idx: usize,
        killer_slot: usize,
        object_id: i32,
        weapon_id: i32,
        deaths: &[DeathServerData],
    ) {
        let Some(sink) = &self.out else { return };
        let rm = &self.rooms[room_idx];
        let k_pos = rm
            .get_player(killer_slot as i32)
            .map(|k| vec_of(k.position))
            .unwrap_or([0.0; 3]);
        let ds: Vec<DeathEntry> = deaths
            .iter()
            .map(|d| DeathEntry {
                slot: d.slot as i32,
                weapon_class: id_statics(weapon_id, 2) & 0xff,
                death_type: d.death_type,
                pos: vec_of(d.pos),
                assist_slot: d.assist_slot & 0xff,
            })
            .collect();
        sink.game(GameSyncOut {
            msg_type: "death".to_string(),
            room: Self::ref_of(rm),
            killer_slot: killer_slot as i32,
            object_id: object_id & 0xff,
            weapon_id,
            killer_pos: k_pos,
            deaths: ds,
            ..Default::default()
        });
    }

    fn bomb_sync(&mut self, room_idx: usize, slot: usize, typ: i32, bomb_area: i32) {
        let rm = &mut self.rooms[room_idx];
        let pos = rm
            .get_player(slot as i32)
            .map(|p| p.position)
            .unwrap_or_default();
        if typ == 0 {
            rm.bomb_position = pos;
        }
        if let Some(sink) = &self.out {
            sink.game(GameSyncOut {
                msg_type: "bomb".to_string(),
                room: Self::ref_of(rm),
                bomb_type: typ,
                slot: slot as i32,
                bomb_area,
                pos: vec_of(pos),
                ..Default::default()
            });
        }
    }

    fn hit_marker(
        &self,
        room_idx: usize,
        slot: usize,
        death_type: i32,
        hit_enum: i32,
        damage: i32,
    ) {
        if let Some(sink) = &self.out {
            sink.game(GameSyncOut {
                msg_type: "hitMarker".to_string(),
                room: Self::ref_of(&self.rooms[room_idx]),
                slot: slot as i32,
                death_type,
                hit_enum,
                damage,
                ..Default::default()
            });
        }
    }

    fn portal_pass(&mut self, room_idx: usize, slot: usize, portal: i32) {
        let rm = &mut self.rooms[room_idx];
        if rm.room_type != ROOM_COND_BOSS {
            return;
        }
        if let Some(pl) = rm.get_player_mut(slot as i32) {
            pl.life = pl.max_life;
        }
        if let Some(sink) = &self.out {
            sink.game(GameSyncOut {
                msg_type: "portal".to_string(),
                room: Self::ref_of(rm),
                slot: slot as i32,
                portal: portal & 0xff,
                ..Default::default()
            });
        }
    }

    pub fn respawn_sync(&mut self, s: RespawnSyncIn) {
        let Some(room_idx) = self.create_or_get_room_idx(s.unique_room_id, s.room_seed) else {
            return;
        };
        if let Some(b) = s.barefist_only {
            self.rooms[room_idx].barefist_only = b;
        }
        if let Some(ls) = s.leader_slot {
            self.rooms[room_idx].leader_slot = ls;
        }
        self.resync_tick(room_idx, s.start_tick, s.room_seed);

        let user_aid = self.rooms[room_idx]
            .get_active(s.slot)
            .map(|p| p.player_id_by_user);
        let account_id = match s.account_id {
            Some(a) => a,
            None => user_aid.unwrap_or(-1),
        };
        if user_aid != Some(account_id) {
            if user_aid.is_none() {
                let pkey = format!(
                    "{}:{}:{}",
                    self.rooms[room_idx].unique_room_id, self.rooms[room_idx].room_seed, s.slot
                );
                self.pending_respawn.insert(pkey, s);
            }
            return;
        }

        let now_ms = self.now();
        {
            let rm = &mut self.rooms[room_idx];
            if s.round > rm.server_round {
                rm.server_round = s.round;
            }
            let pl = rm.get_player_mut(s.slot).unwrap();
            pl.player_id_by_srv = account_id;
            if s.player_id > 0 {
                pl.player_id = s.player_id;
            }
            pl.is_gm = s.is_gm;
            pl.last_pos = Half3::default();
            pl.last_pos_at = 0;
            pl.respawn_grace_until = now_ms + 2500;
            pl.respawn_by_srv = s.respawn_count;
            pl.integrity = false;
            pl.dead = false;
        }

        let full = s.sync_type == 0 || s.sync_type == 2;
        if full {
            let room_id = self.rooms[room_idx].room_id;
            self.assists
                .retain(|a| !(a.victim == s.slot as usize && a.room_id == room_id));

            let w = s.weapons.unwrap_or_default();
            let equip = Equipment {
                wpn_primary: w.primary,
                wpn_secondary: w.secondary,
                wpn_melee: w.melee,
                wpn_explosive: w.explosive,
                wpn_special: w.special,
                accessory: s.accessory,
            };
            let barefist_room = self.rooms[room_idx].barefist_only;
            let lo = self.loadout_of(barefist_room, &equip);
            let chara_id = s.chara_id.unwrap_or(0);
            let chara_hp = self.data.chara_hp.get(&chara_id).copied().unwrap_or(100);
            let plant_dur = self.cfg.plant_duration - if s.c4_speed_kit { 2.0 } else { 0.0 };
            let defuse_dur = self.cfg.defuse_duration - if s.c4_speed_kit { 2.0 } else { 0.0 };

            let (bot_mode, source_to_map) = {
                let rm = &mut self.rooms[room_idx];
                let pl = rm.get_player_mut(s.slot).unwrap();
                pl.plant_duration = plant_dur;
                pl.defuse_duration = defuse_dur;
                pl.equip = Some(equip);
                pl.loadout = Some(lo);
                if chara_id == -1 {
                    pl.immortal = true;
                } else {
                    pl.immortal = false;
                    pl.max_life = chara_hp + (chara_hp * s.hp_bonus) / 100;
                    pl.reset_life();
                }
                (rm.bot_mode, rm.source_to_map)
            };

            if !bot_mode {
                if source_to_map == -1 {
                    self.round_reset_room_f1(room_idx, s.round);
                } else {
                    self.round_reset_room_s1(room_idx, s.round);
                }
            }
        }

        let rm = &self.rooms[room_idx];
        if rm.bot_mode || s.sync_type == 2 || !rm.objects_is_valid() {
            return;
        }

        let mut objs = Vec::new();
        for oi in &rm.objects {
            if let Some(model) = &oi.model {
                if (s.sync_type != 2 && model.destroyable && oi.life != model.life)
                    || model.need_sync
                {
                    let sync_id = if model.need_sync { 1 } else { 0 };
                    let anim2 = oi.animation.as_ref().map(|a| a.id).unwrap_or(255);
                    objs.push(ObjectHitInfo {
                        typ: 3,
                        obj_sync_id: sync_id,
                        anim_id1: model.animation,
                        anim_id2: anim2,
                        destroy_state: oi.destroy_state,
                        obj_id: model.id,
                        obj_life: oi.life,
                        special_use: self.duration(oi.use_date),
                        ..Default::default()
                    });
                }
            }
        }
        for o in &rm.players {
            if o.slot as i32 != s.slot
                && o.account_id_is_valid()
                && !o.immortal
                && o.start_time != 0
                && (o.max_life != o.life || o.dead)
            {
                objs.push(ObjectHitInfo {
                    typ: 4,
                    obj_id: o.slot as i32,
                    obj_life: o.life,
                    ..Default::default()
                });
            }
        }
        if !objs.is_empty() {
            let start_time = rm.start_time;
            let client = rm
                .get_player(s.slot)
                .map(|p| p.client.clone())
                .unwrap_or_default();
            let pkt_t = self.duration(start_time) as f32;
            let ev_bytes = events_action_code(&objs);
            let code = self.base_write_code(
                4,
                &ev_bytes,
                255,
                pkt_t,
                s.round as u8,
                s.respawn_count as u8,
                0,
                account_id as u8,
            );
            self.send(&client, &code, true);
        }
    }

    fn loadout_of(&self, room_barefist: bool, e: &Equipment) -> std::collections::HashSet<i32> {
        let mut lo = std::collections::HashSet::new();
        if self.cfg.barefist_only || room_barefist {
            lo.insert(BAREFIST_ID);
            if e.wpn_special > 0 {
                lo.insert(e.wpn_special);
            }
            return lo;
        }
        let def = self.data.default_loadout.unwrap_or_default();
        let pairs = [
            (e.wpn_primary, def.primary),
            (e.wpn_secondary, def.secondary),
            (e.wpn_melee, def.melee),
            (e.wpn_explosive, def.explosive),
            (e.wpn_special, 0),
        ];
        for (a, b) in pairs {
            let id = if a <= 0 { b } else { a };
            self.ac.add_to_loadout(&self.data, &mut lo, id);
        }
        self.ac.add_to_loadout(&self.data, &mut lo, def.melee);
        lo
    }

    pub fn remove_player_sync(&mut self, uid: u32, seed: u32, slot: i32, typ: i32) {
        let Some(idx) = self.find_room_idx(uid, seed) else {
            return;
        };
        if typ == 0 {
            self.rooms.remove(idx);
        } else {
            let cfg = &self.cfg;
            if let Some(p) = self.rooms[idx].get_player_mut(slot) {
                p.reset_all_infos(cfg);
            }
        }
    }

    pub fn round_sync(&mut self, uid: u32, seed: u32, round: i32, team_swap: bool) {
        if let Some(idx) = self.find_room_idx(uid, seed) {
            self.rooms[idx].server_round = round;
            self.rooms[idx].is_team_swap = team_swap;
        }
    }

    fn resync_tick(&mut self, room_idx: usize, start_tick: i64, seed: u32) {
        let rm = &mut self.rooms[room_idx];
        if start_tick <= rm.last_start_tick {
            return;
        }
        rm.start_time = start_tick;
        if rm.last_start_tick > 0 {
            Self::reset_room_info(rm, seed);
        }
        rm.last_start_tick = start_tick;
    }

    fn reset_room_info(rm: &mut RoomModel, seed: u32) {
        for (i, oi) in rm.objects.iter_mut().enumerate() {
            *oi = ObjectInfo {
                id: i as i32,
                life: 100,
                destroy_state: 0,
                animation: None,
                use_date: 0,
                model: None,
            };
        }
        rm.map_id = room_info(seed, 2);
        rm.room_type = room_info(seed, 0);
        rm.rule = room_info(seed, 1);
        rm.source_to_map = -1;
        rm.map = None;
        rm.last_round = 0;
        rm.drop_counter = 0;
        rm.bot_mode = false;
        rm.has_c4 = false;
        rm.is_team_swap = false;
        rm.server_round = 0;
        rm.objs_sync_round = 0;
        rm.last_objs_sync = 0;
        rm.last_players_sync = 0;
        rm.bomb_position = Half3::default();
        rm.dropped.clear();
    }

    fn round_reset_room_f1(&mut self, room_idx: usize, round: i32) -> bool {
        if self.rooms[room_idx].last_round == round {
            return false;
        }
        let now_ms = self.now();
        let map_id = self.rooms[room_idx].map_id;
        let bot_mode = self.rooms[room_idx].bot_mode;
        let map_opt = if !bot_mode {
            self.get_map(map_id)
        } else {
            None
        };
        let rm = &mut self.rooms[room_idx];
        rm.last_round = round;
        rm.has_c4 = false;
        rm.bomb_position = Half3::default();
        rm.drop_counter = 0;
        rm.objs_sync_round = 0;
        rm.source_to_map = map_id;
        if !bot_mode {
            for p in &mut rm.players {
                p.life = p.max_life;
            }
            rm.last_players_sync = now_ms;
            rm.map = map_opt.clone();
            if let Some(m) = &map_opt {
                for om in &m.objects {
                    if om.id < 0 || (om.id as usize) >= rm.objects.len() {
                        continue;
                    }
                    let om_id = om.id as usize;
                    if om.no_insta_sync {
                        rm.objects[om_id].life = om.life;
                        rm.objects[om_id].animation = Some(AnimModel {
                            id: 0,
                            duration: 0.0,
                            next_anim: 1,
                            other_obj: 0,
                            other_anim: 0,
                        });
                        rm.objects[om_id].use_date = now_ms;
                    } else {
                        rm.objects[om_id].life = om.life;
                        let r = (self.random_fn)();
                        apply_random_animation(om, rm, om_id, r, now_ms);
                    }
                    rm.objects[om_id].model = Some(om.clone());
                    rm.objects[om_id].destroy_state = 0;
                    if om.ultra_sync == 1 || om.ultra_sync == 3 {
                        rm.bar1 = om.life;
                        rm.default1 = rm.bar1;
                    } else if om.ultra_sync == 2 || om.ultra_sync == 4 {
                        rm.bar2 = om.life;
                        rm.default2 = rm.bar2;
                    }
                }
            }
            rm.last_objs_sync = now_ms;
            rm.objs_sync_round = round;
        }
        true
    }

    fn round_reset_room_s1(&mut self, room_idx: usize, round: i32) -> bool {
        if self.rooms[room_idx].last_round == round {
            return false;
        }
        let now_ms = self.now();
        let rm = &mut self.rooms[room_idx];
        rm.last_round = round;
        rm.slot_damage = [0; 18];
        rm.has_c4 = false;
        rm.drop_counter = 0;
        rm.bomb_position = Half3::default();
        if !rm.bot_mode {
            for p in &mut rm.players {
                p.life = p.max_life;
            }
            rm.last_players_sync = now_ms;
            let obj_len = rm.objects.len();
            for idx in 0..obj_len {
                let Some(model) = rm.objects[idx].model.clone() else {
                    continue;
                };
                rm.objects[idx].life = model.life;
                if !model.no_insta_sync {
                    let r = (self.random_fn)();
                    apply_random_animation(&model, rm, idx, r, now_ms);
                } else {
                    rm.objects[idx].animation = Some(AnimModel {
                        id: 0,
                        duration: 0.0,
                        next_anim: 1,
                        other_obj: 0,
                        other_anim: 0,
                    });
                    rm.objects[idx].use_date = now_ms;
                }
                rm.objects[idx].destroy_state = 0;
            }
            rm.last_objs_sync = now_ms;
            rm.objs_sync_round = round;
            if rm.room_type == ROOM_COND_DESTROY || rm.room_type == ROOM_COND_DEFENSE {
                rm.bar1 = rm.default1;
                rm.bar2 = rm.default2;
            }
        }
        true
    }

    fn get_map(&mut self, id: i32) -> Option<Arc<MapModel>> {
        if let Some(cached) = self.maps.get(&id) {
            return cached.clone();
        }
        let built = self.data.maps.get(&id).map(|d| {
            let bombs = d
                .bombs
                .iter()
                .map(|b| BombPoint {
                    position: half3_of(b[0] as f32, b[1] as f32, b[2] as f32),
                    every_where: b[0] == 0.0 && b[1] == 0.0 && b[2] == 0.0,
                })
                .collect();
            let objects = d
                .objects
                .iter()
                .map(|o| {
                    let mut animation = o.animation;
                    let mut ultra_sync = 0;
                    if animation > 255 {
                        ultra_sync = match animation {
                            256 => 1,
                            257 => 2,
                            258 => 3,
                            259 => 4,
                            _ => 0,
                        };
                        animation = 255;
                    }
                    let mut no_insta_sync = false;
                    let mut update_id = 1;
                    let mut animations = Vec::with_capacity(o.anims.len());
                    for a in &o.anims {
                        if a.id == 0 {
                            no_insta_sync = true;
                        }
                        if a.id != 255 {
                            update_id = 3;
                        }
                        animations.push(AnimModel {
                            id: a.id,
                            duration: a.duration,
                            next_anim: a.next,
                            other_obj: a.other_obj,
                            other_anim: a.other_anim,
                        });
                    }
                    Arc::new(ObjectModel {
                        id: o.id,
                        life: o.life,
                        animation,
                        ultra_sync,
                        update_id,
                        need_sync: o.need_sync,
                        destroyable: o.life > -1,
                        no_insta_sync,
                        animations,
                        effects: o.effects.clone(),
                    })
                })
                .collect();
            Arc::new(MapModel { id, objects, bombs })
        });
        self.maps.insert(id, built.clone());
        built
    }

    #[allow(clippy::too_many_arguments)]
    pub fn base_write_code(
        &mut self,
        opcode: u8,
        actions: &[u8],
        slot: u8,
        pkt_time: f32,
        round: u8,
        respawn: u8,
        round_number: u8,
        account_id: u8,
    ) -> Vec<u8> {
        if actions.is_empty() {
            return Vec::new();
        }
        let key1 = pkt_time.to_bits().to_le_bytes();
        let rand7 = if let Some(cb) = self.cipher_bytes_fn.as_deref_mut() {
            cb()
        } else {
            let mut b7 = [0u8; 7];
            rand::thread_rng().fill_bytes(&mut b7);
            b7
        };
        let pad_len = udp121_pad_len(actions.len());
        let blob_len = 4 + actions.len() + pad_len;
        let length = (25 + blob_len) as u16;
        let mut out = vec![0u8; length as usize];
        let key2 = udp121_encrypt_s2c_to(&mut out[25..], actions, key1, rand7);
        bitwise_encrypt_in_place(&mut out[25..], (length as usize % 6) + 1);
        out[0] = opcode;
        out[1] = slot;
        out[2..6].copy_from_slice(&key1);
        out[6] = round;
        out[7..9].copy_from_slice(&length.to_le_bytes());
        out[9] = respawn;
        out[10] = round_number;
        out[11] = account_id;
        out[12] = 0;
        out[13..17].copy_from_slice(&key2.to_le_bytes());
        out[17..25].fill(0);
        out
    }
}

/// A single isolated match room backed by its own `Core` instance (zero cross-room lock contention).
pub struct Room {
    pub core: Core,
}

impl Room {
    pub fn model(&self) -> Option<&RoomModel> {
        self.core.rooms.first()
    }

    pub fn is_empty(&self) -> bool {
        self.core.rooms.is_empty() || self.core.rooms.iter().all(|r| r.get_players_count() == 0)
    }
}

/// Lock-free sharded room engine using `DashMap<RoomKey, Arc<parking_lot::Mutex<Room>>>`.
/// Different matches execute in parallel with zero lock contention.
pub struct MatchEngine {
    pub rooms: DashMap<RoomKey, Arc<PlMutex<Room>>>,
    peer_rooms: DashMap<String, RoomKey>,
    cfg: MatchConfig,
    data: Arc<MatchData>,
    out: Option<Arc<dyn Sink>>,
    now_fn: SharedNowFn,
    allow_room_fn: SharedAllowRoomFn,
    host_peer_fn: Option<SharedHostPeerFn>,
    stats: Arc<AtomicStats>,
}

impl MatchEngine {
    pub fn new(out: Option<Arc<dyn Sink>>, opts: EngineOptions) -> Self {
        let mut cfg = opts.config.unwrap_or_default();
        if cfg.udp_version.is_empty() {
            cfg.udp_version = MatchConfig::default().udp_version;
        }
        let data = opts
            .data
            .unwrap_or_else(|| Arc::new(MatchData::with_builtin_stats()));
        let now_fn = opts.now.unwrap_or_else(|| Arc::new(default_now_ms));
        let allow_room_fn = opts.allow_room.unwrap_or_else(|| Arc::new(|_, _| true));
        Self {
            rooms: DashMap::new(),
            peer_rooms: DashMap::new(),
            cfg,
            data,
            out,
            now_fn,
            allow_room_fn,
            host_peer_fn: opts.host_peer,
            stats: Arc::new(AtomicStats::default()),
        }
    }

    pub fn room_count(&self) -> usize {
        self.rooms.len()
    }

    pub fn stats(&self) -> Stats {
        self.stats.snapshot()
    }

    pub fn stats_of(&self, id: i32) -> Option<crate::data::ItemStat> {
        AcState::default().stats_of(&self.data, id)
    }

    pub fn get_room(&self, uid: u32, seed: u32) -> Option<Arc<PlMutex<Room>>> {
        let key = RoomKey {
            unique_room_id: uid,
            room_seed: seed,
        };
        self.rooms.get(&key).map(|r| r.value().clone())
    }

    fn new_room(&self) -> Room {
        Room {
            core: Core::new_shared(
                self.out.clone(),
                self.cfg.clone(),
                Arc::clone(&self.data),
                Arc::clone(&self.now_fn),
                Arc::clone(&self.allow_room_fn),
                self.host_peer_fn.clone(),
                Arc::clone(&self.stats),
            ),
        }
    }

    fn get_or_create_room(&self, key: RoomKey) -> Option<Arc<PlMutex<Room>>> {
        if let Some(existing) = self.rooms.get(&key) {
            return Some(existing.value().clone());
        }
        if !(self.allow_room_fn)(key.unique_room_id, key.room_seed) {
            if let Some(sink) = &self.out {
                sink.log(&format!(
                    "register for a room this host does not serve (uid 0x{:x} seed 0x{:x})",
                    key.unique_room_id, key.room_seed
                ));
            }
            return None;
        }
        let room_arc = self
            .rooms
            .entry(key)
            .or_insert_with(|| Arc::new(PlMutex::new(self.new_room())))
            .value()
            .clone();
        Some(room_arc)
    }

    pub fn receive_in_room(&self, key: RoomKey, peer: &str, buf: &[u8]) {
        if buf.len() < 22 || buf.len() > 8096 {
            return;
        }
        let opcode = buf[0];
        if opcode == OP_REGISTER {
            let Some(room_arc) = self.get_or_create_room(key) else {
                return;
            };
            let connected = {
                let mut room = room_arc.lock();
                room.core.receive(peer, buf);
                room.core
                    .get_room(key.unique_room_id, key.room_seed)
                    .is_some_and(|rm| rm.players.iter().any(|p| p.compare_peer(peer)))
            };
            if connected {
                self.peer_rooms.insert(peer.to_string(), key);
            }
            return;
        }
        if opcode == OP_UNREGISTER {
            let Some(room_arc) = self.rooms.get(&key).map(|r| r.value().clone()) else {
                return;
            };
            let (still_in_room, room_gone) = {
                let mut room = room_arc.lock();
                room.core.receive(peer, buf);
                let rm_opt = room.core.get_room(key.unique_room_id, key.room_seed);
                let present =
                    rm_opt.is_some_and(|rm| rm.players.iter().any(|p| p.compare_peer(peer)));
                (present, rm_opt.is_none())
            };
            if !still_in_room {
                self.peer_rooms.remove_if(peer, |_, k| *k == key);
            }
            if room_gone {
                self.rooms
                    .remove_if(&key, |_, r| r.lock().core.rooms.is_empty());
            }
            return;
        }
        let Some(room_arc) = self.rooms.get(&key).map(|r| r.value().clone()) else {
            return;
        };
        let mut room = room_arc.lock();
        room.core.receive(peer, buf);
    }

    pub fn receive(&self, peer: &str, buf: &[u8]) {
        if buf.len() < 22 || buf.len() > 8096 {
            return;
        }
        let opcode = buf[0];
        if opcode != OP_REGISTER && opcode != OP_UNREGISTER {
            if let Some(key) = self.peer_rooms.get(peer).map(|r| *r.value()) {
                self.receive_in_room(key, peer, buf);
                return;
            }
        }
        if let Some(key) = extract_room_key_from_packet(buf) {
            self.receive_in_room(key, peer, buf);
        }
    }

    pub fn respawn_sync(&self, s: RespawnSyncIn) {
        let key = RoomKey {
            unique_room_id: s.unique_room_id,
            room_seed: s.room_seed,
        };
        if let Some(room_arc) = self.get_or_create_room(key) {
            room_arc.lock().core.respawn_sync(s);
        }
    }

    pub fn round_sync(&self, uid: u32, seed: u32, round: i32, team_swap: bool) {
        let key = RoomKey {
            unique_room_id: uid,
            room_seed: seed,
        };
        if let Some(room_arc) = self.rooms.get(&key).map(|r| r.value().clone()) {
            room_arc
                .lock()
                .core
                .round_sync(uid, seed, round, team_swap);
        }
    }

    pub fn set_leader_slot(&self, uid: u32, seed: u32, leader_slot: i32) {
        let key = RoomKey {
            unique_room_id: uid,
            room_seed: seed,
        };
        if let Some(room_arc) = self.rooms.get(&key).map(|r| r.value().clone()) {
            room_arc
                .lock()
                .core
                .set_leader_slot(uid, seed, leader_slot);
        }
    }

    pub fn end_room(&self, uid: u32, seed: u32) -> Vec<String> {
        let key = RoomKey {
            unique_room_id: uid,
            room_seed: seed,
        };
        let Some((_, room_arc)) = self.rooms.remove(&key) else {
            return Vec::new();
        };
        let peers = room_arc.lock().core.end_room(uid, seed);
        for p in &peers {
            self.peer_rooms.remove_if(p, |_, k| *k == key);
        }
        peers
    }

    pub fn peer_closed(&self, peer: &str) {
        let Some((_, key)) = self.peer_rooms.remove(peer) else {
            return;
        };
        if let Some(room_arc) = self.rooms.get(&key).map(|r| r.value().clone()) {
            let room_gone = {
                let mut room = room_arc.lock();
                room.core.peer_closed(peer);
                room.core.rooms.is_empty()
            };
            if room_gone {
                self.rooms
                    .remove_if(&key, |_, r| r.lock().core.rooms.is_empty());
            }
        }
    }

    pub fn remove_player_sync(&self, uid: u32, seed: u32, slot: i32, typ: i32) {
        let key = RoomKey {
            unique_room_id: uid,
            room_seed: seed,
        };
        if let Some(room_arc) = self.rooms.get(&key).map(|r| r.value().clone()) {
            let room_gone = {
                let mut room = room_arc.lock();
                room.core.remove_player_sync(uid, seed, slot, typ);
                room.core.rooms.is_empty()
            };
            if room_gone {
                self.rooms
                    .remove_if(&key, |_, r| r.lock().core.rooms.is_empty());
            }
        }
    }
}

fn extract_room_key_from_packet(buf: &[u8]) -> Option<RoomKey> {
    if buf.len() < 22 || buf.len() > 8096 {
        return None;
    }
    let opcode = buf[0];
    let length = u16::from_le_bytes([buf[7], buf[8]]) as usize;
    if length == 0 || length > buf.len() {
        return None;
    }
    if (opcode == OP_REGISTER || opcode == OP_UNREGISTER)
        && length == 38
        && buf.len() >= 38
        && u32::from_le_bytes(buf[17..21].try_into().ok()?) == 0x34282e8c
        && u32::from_le_bytes(buf[21..25].try_into().ok()?) == 0x2b3c3014
        && u32::from_le_bytes(buf[25..29].try_into().ok()?) == 0x000705e4
    {
        return Some(RoomKey {
            unique_room_id: u32::from_le_bytes(buf[29..33].try_into().ok()?),
            room_seed: u32::from_le_bytes(buf[33..37].try_into().ok()?),
        });
    }
    let mut pkt = DecodedPacket {
        data: buf,
        meta: PacketMeta {
            peer: String::new(),
            receive_date: 0,
            opcode,
            slot: buf[1],
            time: 0.0,
            round: buf[6],
            length: length as u16,
            respawn: buf[9],
            round_number: buf[10],
            account_id: buf[11],
            unk1: buf[12],
            unk2: 0,
        },
        with_end: Vec::new(),
        without_end: Vec::new(),
    };
    Core::get_decrypted_data(&mut pkt);
    if pkt.with_end.len() < 9 {
        return None;
    }
    let (uid, seed) = match opcode {
        OP_PING => (
            u32::from_le_bytes(pkt.with_end[0..4].try_into().ok()?),
            u32::from_le_bytes(pkt.with_end[5..9].try_into().ok()?),
        ),
        OP_REGISTER | OP_UNREGISTER => {
            let tail = pkt.with_end.get(pkt.without_end.len()..)?;
            if tail.len() < 8 {
                return None;
            }
            (
                u32::from_le_bytes(tail[0..4].try_into().ok()?),
                u32::from_le_bytes(tail[4..8].try_into().ok()?),
            )
        }
        OP_PVP => {
            let tail = pkt.with_end.get(pkt.without_end.len()..)?;
            if tail.len() < 9 {
                return None;
            }
            (
                u32::from_le_bytes(tail[0..4].try_into().ok()?),
                u32::from_le_bytes(tail[5..9].try_into().ok()?),
            )
        }
        _ => return None,
    };
    Some(RoomKey {
        unique_room_id: uid,
        room_seed: seed,
    })
}

fn apply_random_animation(
    om: &ObjectModel,
    rm: &mut RoomModel,
    obj_idx: usize,
    rand_01: f64,
    now_ms: i64,
) {
    if om.need_sync && !om.animations.is_empty() {
        let idx = ((rand_01 * (om.animations.len() as f64)).floor() as usize)
            .min(om.animations.len() - 1);
        let a = om.animations[idx].clone();
        rm.objects[obj_idx].animation = Some(a.clone());
        rm.objects[obj_idx].use_date = now_ms;
        if a.other_obj > 0 && (a.other_obj as usize) < rm.objects.len() {
            if let Some(other_model) = rm.objects[a.other_obj as usize].model.clone() {
                get_anim_into(
                    &other_model,
                    a.other_anim,
                    0.0,
                    0.0,
                    &mut rm.objects[a.other_obj as usize],
                    now_ms,
                );
            }
        }
    } else {
        rm.objects[obj_idx].animation = None;
    }
}

fn get_anim_into(
    model: &ObjectModel,
    anim_id: i32,
    mut t: f64,
    duration: f64,
    obj: &mut ObjectInfo,
    now_ms: i64,
) {
    if anim_id == 255 || model.animations.is_empty() {
        return;
    }
    for a in &model.animations {
        if a.id == anim_id {
            obj.animation = Some(a.clone());
            t -= duration;
            obj.use_date = now_ms - ((t * 1000.0) as i64);
            break;
        }
    }
}

fn read_drop_info(c: &mut SyncReader<'_>) -> DropInfo {
    DropInfo {
        ammo_prin: c.uh(),
        ammo_dual: c.uh(),
        ammo_total: c.uh(),
        unk1: c.uh(),
        unk2: c.uh(),
        unk3: c.uh(),
        flags: c.c(),
        weapon_id: c.d32(),
        accessory: c.c(),
        extensions: c.c(),
    }
}

fn write_drop_info(s: &mut Writer, d: DropInfo, cfg: &MatchConfig, flags: u8) {
    if cfg.use_max_ammo_in_drop {
        s.write_h(0xffff).write_h(d.ammo_dual).write_h(10000);
    } else {
        s.write_h(d.ammo_prin)
            .write_h(d.ammo_dual)
            .write_h(d.ammo_total);
    }
    s.write_h(d.unk1)
        .write_h(d.unk2)
        .write_h(d.unk3)
        .write_c(flags)
        .write_i32(d.weapon_id)
        .write_c(d.accessory)
        .write_c(d.extensions);
}

fn swapped_team(p: &PlayerModel, room: &RoomModel) -> i32 {
    if room.is_team_swap {
        if p.team == TEAM_FR {
            TEAM_CT
        } else {
            TEAM_FR
        }
    } else {
        p.team
    }
}

pub fn events_action_code(objs: &[ObjectHitInfo]) -> Vec<u8> {
    let mut w = Writer::new(objs.len() * 20);
    write_events_action_code(&mut w, objs);
    w.into_bytes()
}

pub fn write_events_action_code(w: &mut Writer, objs: &[ObjectHitInfo]) {
    for o in objs {
        if o.typ != 1 {
            match o.typ {
                2 => {
                    let mut length = 11u16;
                    let mut ev = EV_HP_SYNC;
                    if o.obj_life == 0 {
                        length += 13;
                        ev |= EV_GET_WEAPON_FOR_HOST;
                    }
                    w.write_h(length)
                        .write_h(o.obj_id as u16)
                        .write_c(0)
                        .write_d(ev)
                        .write_h(o.obj_life as u16);
                    if has_flag(ev, EV_GET_WEAPON_FOR_HOST) {
                        w.write_c(o.death_type as u8).write_c(o.killer_slot as u8);
                        write_hv(w, o.position);
                        w.write_d(0).write_c(o.hit_part as u8);
                    }
                }
                3 => {
                    if o.obj_sync_id != 0 {
                        w.write_h(14)
                            .write_h(o.obj_id as u16)
                            .write_c(12)
                            .write_c(o.destroy_state as u8)
                            .write_h(o.obj_life as u16)
                            .write_t(o.special_use as f32)
                            .write_c(o.anim_id1 as u8)
                            .write_c(o.anim_id2 as u8);
                    } else {
                        let dead = if o.obj_life == 0 { 1 } else { 0 };
                        w.write_h(8)
                            .write_h(o.obj_id as u16)
                            .write_c(9)
                            .write_h(1)
                            .write_c(dead);
                    }
                }
                4 => {
                    w.write_h(11)
                        .write_h(o.obj_id as u16)
                        .write_c(8)
                        .write_d(8)
                        .write_h(o.obj_life as u16);
                }
                5 => {
                    w.write_h(12)
                        .write_h(o.obj_id as u16)
                        .write_c(0)
                        .write_d(0x40000000)
                        .write_c((o.death_type * 16) as u8)
                        .write_c(o.hit_part as u8)
                        .write_c(o.killer_slot as u8);
                }
                6 => {
                    w.write_h(15)
                        .write_h(o.obj_id as u16)
                        .write_c(0)
                        .write_d(0x04000000)
                        .write_i32(o.weapon_id)
                        .write_c(o.accessory as u8)
                        .write_c(o.extensions as u8);
                }
                _ => {}
            }
        } else if o.obj_sync_id != 0 {
            w.write_h(13)
                .write_h(o.obj_id as u16)
                .write_c(6)
                .write_h(o.obj_life as u16)
                .write_c(o.anim_id1 as u8)
                .write_c(o.anim_id2 as u8)
                .write_t(o.special_use as f32);
        } else {
            w.write_h(10)
                .write_h(o.obj_id as u16)
                .write_c(3)
                .write_h(6)
                .write_h(o.obj_life as u16)
                .write_c(o.killer_slot as u8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{inject_glacier_match_stats, load_match_data, ItemStat};
    use crate::types::WeaponsLoadout;
    use pb_proto_matchudp::actions::{
        decode_actions, encode_user_action, ActionOut, HitInfo, PosRot, EV_SOUND_POS_ROTATION,
    };
    use pb_proto_matchudp::bitwise::bitwise_decrypt;
    use pb_proto_matchudp::datagram::{
        build_game_data, build_handshake, decode_server_game_data, read_header, MatchHeader,
        RoomKey, OP_CONNECT,
    };
    use serde::Deserialize;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Mutex;

    #[derive(Clone)]
    struct SentPkt {
        peer: String,
        data: Vec<u8>,
        rel: bool,
    }

    #[derive(Default)]
    struct RecSink {
        sent: Mutex<Vec<SentPkt>>,
        games: Mutex<Vec<GameSyncOut>>,
        kicks: Mutex<Vec<String>>,
        warns: Mutex<Vec<String>>,
        logs: Mutex<Vec<String>>,
    }

    impl Sink for RecSink {
        fn send(&self, peer: &str, data: &[u8], reliable: bool) {
            self.sent.lock().unwrap().push(SentPkt {
                peer: peer.to_string(),
                data: data.to_vec(),
                rel: reliable,
            });
        }
        fn game(&self, m: GameSyncOut) {
            self.games.lock().unwrap().push(m);
        }
        fn log(&self, line: &str) {
            self.logs.lock().unwrap().push(line.to_string());
        }
        fn warn(&self, line: &str) {
            self.warns.lock().unwrap().push(line.to_string());
        }
        fn kick(&self, peer: &str, _reason: &str) {
            self.kicks.lock().unwrap().push(peer.to_string());
        }
    }

    fn load_test_data() -> MatchData {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("PBLabs")
            .join("src")
            .join("host")
            .join("data")
            .join("matchData.json");
        load_match_data(&p).expect("load matchData.json")
    }

    fn from_hex(s: &str) -> Vec<u8> {
        s.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
            .collect()
    }

    fn to_hex(b: &[u8]) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut s = String::with_capacity(b.len() * 2);
        for &byte in b {
            s.push(HEX[(byte >> 4) as usize] as char);
            s.push(HEX[(byte & 0xf) as usize] as char);
        }
        s
    }

    fn load_vectors() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct VecDoc {
            actions: String,
            c2s_datagram: String,
            s2c_datagram: String,
        }
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("PBLabs")
            .join("src")
            .join("net")
            .join("test")
            .join("match-vectors.json");
        let raw = std::fs::read_to_string(&p).expect("read match-vectors.json");
        let v: VecDoc = serde_json::from_str(&raw).expect("parse vectors");
        (
            from_hex(&v.actions),
            from_hex(&v.c2s_datagram),
            from_hex(&v.s2c_datagram),
        )
    }

    fn server_match_cfg() -> MatchConfig {
        MatchConfig {
            anti_script: false,
            check_loadout: false,
            fire_rate_cap: false,
            ..Default::default()
        }
    }

    #[test]
    fn base_write_code_vector_parity() {
        let (actions, _, s2c) = load_vectors();
        let h = read_header(&s2c).expect("bad s2c header");
        let blob = bitwise_decrypt(&s2c[25..h.length as usize], (h.length as usize % 6) + 1);
        let mut rnd = [0u8; 7];
        rnd[0..4].copy_from_slice(&s2c[13..17]);
        rnd[4..7].copy_from_slice(&blob[0..3]);

        let sink = Arc::new(RecSink::default());
        let mut c = Core::new(
            Some(sink),
            Options {
                cipher_bytes: Some(Box::new(move || rnd)),
                ..Default::default()
            },
        );
        let out = c.base_write_code(
            s2c[0], &actions, s2c[1], h.time, s2c[6], s2c[9], s2c[10], s2c[11],
        );
        assert_eq!(to_hex(&out), to_hex(&s2c));
    }

    #[test]
    fn c2s_datagram_register_respawn_damage_relay() {
        let (_, c2s, _) = load_vectors();
        let key = RoomKey {
            unique_room_id: 0x00101005,
            room_seed: 0x02401004,
        };
        let sink = Arc::new(RecSink::default());
        let now = Arc::new(AtomicI64::new(1_000_000));
        let now_c = now.clone();
        let mut c = Core::new(
            Some(sink.clone()),
            Options {
                now: Some(Box::new(move || now_c.load(Ordering::Relaxed))),
                config: Some(server_match_cfg()),
                ..Default::default()
            },
        );
        c.receive("pA", &build_handshake(OP_REGISTER, 3, 42, key, None));
        c.receive("pB", &build_handshake(OP_REGISTER, 2, 7, key, None));
        assert_eq!(sink.sent.lock().unwrap().len(), 2);
        assert_eq!(sink.sent.lock().unwrap()[0].data[0], 66);
        assert_eq!(sink.sent.lock().unwrap()[1].data[0], 66);

        c.receive("pA", &c2s);
        assert_eq!(sink.sent.lock().unwrap().len(), 2);

        c.respawn_sync(RespawnSyncIn {
            unique_room_id: key.unique_room_id,
            room_seed: key.room_seed,
            start_tick: now.load(Ordering::Relaxed) - 5000,
            round: 1,
            slot: 3,
            respawn_count: 1,
            account_id: Some(42),
            chara_id: Some(602002),
            ..Default::default()
        });
        c.respawn_sync(RespawnSyncIn {
            unique_room_id: key.unique_room_id,
            room_seed: key.room_seed,
            start_tick: now.load(Ordering::Relaxed) - 5000,
            round: 1,
            slot: 2,
            respawn_count: 1,
            account_id: Some(7),
            chara_id: Some(602002),
            ..Default::default()
        });

        sink.sent.lock().unwrap().clear();
        now.fetch_add(10, Ordering::Relaxed);
        c.receive("pA", &c2s);
        let sent = sink.sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].peer, "pB");
        assert!(sent[0].rel);
        let (_, dec_acts) = decode_server_game_data(&sent[0].data).expect("decode s2c");
        let acts = decode_actions(&dec_acts);
        let rec3 = acts.iter().rfind(|a| a.slot == 3).expect("slot 3");
        let rec2 = acts.iter().rfind(|a| a.slot == 2).expect("slot 2");
        assert_ne!(rec3.flags & EV_SOUND_POS_ROTATION, 0);
        assert_eq!(rec3.pos_rot.unwrap().x, 12.5);
        assert_eq!(rec3.hits[0].damage, 33);
        assert_eq!(rec2.hp, Some(67));
    }

    #[test]
    fn pending_respawn_before_register_and_cross_rules() {
        let data = load_test_data();
        let key = RoomKey {
            unique_room_id: (1 << 20) | 7,
            room_seed: (36 << 20) | (32 << 12) | 4,
        };
        let sink = Arc::new(RecSink::default());
        let now = Arc::new(AtomicI64::new(1_000_000));
        let now_c = now.clone();
        let mut c = Core::new(
            Some(sink.clone()),
            Options {
                now: Some(Box::new(move || now_c.load(Ordering::Relaxed))),
                data: Some(data),
                config: Some(server_match_cfg()),
                ..Default::default()
            },
        );
        let w = WeaponsLoadout {
            primary: 100003001,
            secondary: 601002003,
            melee: 702001001,
            ..Default::default()
        };
        c.respawn_sync(RespawnSyncIn {
            unique_room_id: key.unique_room_id,
            room_seed: key.room_seed,
            start_tick: now.load(Ordering::Relaxed) - 1000,
            round: 1,
            slot: 0,
            respawn_count: 4,
            account_id: Some(1),
            chara_id: Some(602002),
            weapons: Some(w.clone()),
            ..Default::default()
        });
        c.respawn_sync(RespawnSyncIn {
            unique_room_id: key.unique_room_id,
            room_seed: key.room_seed,
            start_tick: now.load(Ordering::Relaxed) - 1000,
            round: 1,
            slot: 1,
            respawn_count: 4,
            account_id: Some(2),
            chara_id: Some(602002),
            weapons: Some(w),
            ..Default::default()
        });

        c.receive("p0", &build_handshake(OP_REGISTER, 0, 1, key, None));
        c.receive("p1", &build_handshake(OP_REGISTER, 1, 2, key, None));
        sink.sent.lock().unwrap().clear();
        now.fetch_add(10, Ordering::Relaxed);

        let body = encode_user_action(
            0,
            &ActionOut {
                hits: vec![HitInfo {
                    start: [0.0, 1.5, 0.0],
                    end: [1.0, 1.5, 0.0],
                    victim_slot: 1,
                    damage: 33,
                    part: 1,
                    object_type: 1,
                    weapon_id: 100003001,
                }],
                ..Default::default()
            },
        );
        c.receive(
            "p0",
            &build_game_data(
                MatchHeader {
                    slot: 0,
                    time: 1.0,
                    respawn: 4,
                    account_id: 1,
                    ..Default::default()
                },
                &body,
                key,
                None,
            ),
        );
        let sent = sink.sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        let (_, dec) = decode_server_game_data(&sent[0].data).unwrap();
        let acts = decode_actions(&dec);
        let hp1 = acts
            .iter()
            .find(|a| a.slot == 1 && a.hp.is_some() && a.pos_rot.is_none())
            .and_then(|a| a.hp);
        assert_eq!(hp1, Some(99));
    }

    #[test]
    fn anti_cheat_and_bot_host_rules() {
        let data = load_test_data();
        let key = RoomKey {
            unique_room_id: (1 << 20) | 7,
            room_seed: (36 << 20) | (1 << 12) | 4,
        };
        const K2: i32 = 103004;
        const CHEYTAC: i32 = 105030;
        const M7: i32 = 301001;

        let sink = Arc::new(RecSink::default());
        let now = Arc::new(AtomicI64::new(20_000_000));
        let now_c = now.clone();
        let cfg = MatchConfig {
            strike_limit: 3,
            ..Default::default()
        };
        let mut c = Core::new(
            Some(sink.clone()),
            Options {
                now: Some(Box::new(move || now_c.load(Ordering::Relaxed))),
                data: Some(data),
                config: Some(cfg),
                host_peer: Some(Box::new(|room, peer| {
                    room.get_player(room.leader_slot)
                        .is_some_and(|p| p.client == peer)
                })),
                ..Default::default()
            },
        );

        let peer = |s: usize| format!("p{s}");
        let mut join = |s: usize, w: WeaponsLoadout| {
            let acc = (s + 1) as i32;
            c.receive(
                &peer(s),
                &build_handshake(OP_REGISTER, s as u8, acc as u8, key, None),
            );
            c.respawn_sync(RespawnSyncIn {
                unique_room_id: key.unique_room_id,
                room_seed: key.room_seed,
                start_tick: 15_000_000,
                round: 1,
                slot: s as i32,
                respawn_count: 1,
                account_id: Some(acc),
                chara_id: Some(602002),
                weapons: Some(w),
                leader_slot: Some(0),
                ..Default::default()
            });
        };
        join(
            0,
            WeaponsLoadout {
                primary: K2,
                ..Default::default()
            },
        );
        join(
            1,
            WeaponsLoadout {
                primary: CHEYTAC,
                melee: M7,
                ..Default::default()
            },
        );
        join(
            2,
            WeaponsLoadout {
                primary: K2,
                ..Default::default()
            },
        );

        let send_hits = |c: &mut Core, from: usize, hits: Vec<HitInfo>| -> Vec<HitInfo> {
            sink.sent.lock().unwrap().clear();
            let body = encode_user_action(
                from as u16,
                &ActionOut {
                    hits,
                    ..Default::default()
                },
            );
            c.receive(
                &peer(from),
                &build_game_data(
                    MatchHeader {
                        slot: from as u8,
                        time: 1.0,
                        respawn: 1,
                        account_id: (from + 1) as u8,
                        ..Default::default()
                    },
                    &body,
                    key,
                    None,
                ),
            );
            let sent = sink.sent.lock().unwrap().clone();
            if sent.is_empty() {
                return Vec::new();
            }
            let (_, dec) = decode_server_game_data(&sent[0].data).unwrap();
            for a in decode_actions(&dec) {
                if a.slot as usize == from {
                    return a.hits;
                }
            }
            Vec::new()
        };

        assert_eq!(
            send_hits(
                &mut c,
                0,
                vec![HitInfo {
                    victim_slot: 1,
                    damage: 36,
                    part: 1,
                    object_type: 2,
                    weapon_id: K2 as u32,
                    ..Default::default()
                }]
            )
            .len(),
            1
        );
        assert_eq!(
            send_hits(
                &mut c,
                0,
                vec![HitInfo {
                    victim_slot: 1,
                    damage: 37,
                    part: 1,
                    object_type: 2,
                    weapon_id: K2 as u32,
                    ..Default::default()
                }]
            )
            .len(),
            0
        );
        assert_eq!(
            send_hits(
                &mut c,
                1,
                vec![HitInfo {
                    victim_slot: 0,
                    damage: 30,
                    part: 1,
                    object_type: 2,
                    weapon_id: K2 as u32,
                    ..Default::default()
                }]
            )
            .len(),
            0
        );

        // Leader (slot 0) can send AI bot slot 5 record
        sink.sent.lock().unwrap().clear();
        let mut bot_body = encode_user_action(
            0,
            &ActionOut {
                hp: Some(100),
                ..Default::default()
            },
        );
        bot_body.extend_from_slice(&encode_user_action(
            5,
            &ActionOut {
                hits: vec![HitInfo {
                    victim_slot: 1,
                    damage: 27,
                    part: 1,
                    object_type: 2,
                    weapon_id: 100003001,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ));
        c.receive(
            &peer(0),
            &build_game_data(
                MatchHeader {
                    slot: 0,
                    time: 1.0,
                    respawn: 1,
                    account_id: 1,
                    ..Default::default()
                },
                &bot_body,
                key,
                None,
            ),
        );
        let (_, dec) = decode_server_game_data(&sink.sent.lock().unwrap()[0].data).unwrap();
        let acts = decode_actions(&dec);
        assert_eq!(acts.len(), 2);
        assert_eq!(acts[1].slot, 5);
        assert_eq!(acts[1].hits.len(), 1);

        // Guest (slot 1) forged slot 2 record dropped + strike
        sink.sent.lock().unwrap().clear();
        let mut forged = encode_user_action(
            1,
            &ActionOut {
                hp: Some(100),
                ..Default::default()
            },
        );
        forged.extend_from_slice(&encode_user_action(
            2,
            &ActionOut {
                hits: vec![HitInfo {
                    victim_slot: 0,
                    damage: 30,
                    part: 1,
                    object_type: 2,
                    weapon_id: K2 as u32,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ));
        c.receive(
            &peer(1),
            &build_game_data(
                MatchHeader {
                    slot: 1,
                    time: 1.0,
                    respawn: 1,
                    account_id: 2,
                    ..Default::default()
                },
                &forged,
                key,
                None,
            ),
        );
        let (_, dec2) = decode_server_game_data(&sink.sent.lock().unwrap()[0].data).unwrap();
        assert_eq!(decode_actions(&dec2).len(), 1);

        // 2 more hard strikes on slot 1 triggers kick (strike_limit = 3)
        send_hits(
            &mut c,
            1,
            vec![HitInfo {
                victim_slot: 0,
                damage: 500,
                part: 1,
                object_type: 2,
                weapon_id: CHEYTAC as u32,
                ..Default::default()
            }],
        );
        send_hits(
            &mut c,
            1,
            vec![HitInfo {
                victim_slot: 0,
                damage: 500,
                part: 1,
                object_type: 2,
                weapon_id: CHEYTAC as u32,
                ..Default::default()
            }],
        );
        assert_eq!(sink.kicks.lock().unwrap().as_slice(), &["p1"]);
        assert!(sink.warns.lock().unwrap().join("\n").contains("slot 0"));

        // Fire-rate cap test on K-2
        now.fetch_add(2000, Ordering::Relaxed);
        let mut relayed = 0usize;
        for _ in 0..80 {
            now.fetch_add(38, Ordering::Relaxed);
            relayed += send_hits(
                &mut c,
                0,
                vec![HitInfo {
                    victim_slot: 2,
                    damage: 27,
                    part: 1,
                    object_type: 2,
                    weapon_id: K2 as u32,
                    ..Default::default()
                }],
            )
            .len();
        }
        assert!(
            (40..70).contains(&relayed),
            "expected fire-rate cap between 40..69 hits, got {relayed}"
        );
    }

    #[test]
    fn idempotent_register_resends_connect() {
        let key = RoomKey {
            unique_room_id: 0x100000,
            room_seed: 0x400004,
        };
        let sink = Arc::new(RecSink::default());
        let mut c = Core::new(
            Some(sink.clone()),
            Options {
                config: Some(server_match_cfg()),
                ..Default::default()
            },
        );
        let reg = build_handshake(OP_REGISTER, 0, 5, key, None);
        c.receive("p0", &reg);
        c.receive("p0", &reg);
        let sent = sink.sent.lock().unwrap();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].data[0], OP_CONNECT);
        assert_eq!(sent[1].data[0], OP_CONNECT);
    }

    #[test]
    fn validate_web_hits_preserves_head_zone_and_reinforced_damage() {
        let c = Core::new(None, Options::default());
        let stats = ItemStat {
            damage: 40.0,
            range: 100.0,
            ..Default::default()
        };
        let cases = [
            ((HIT_PART_HEAD | 32) as u32, 0, true),
            ((HIT_PART_HEAD | 32) as u32, 200, true),
            ((HIT_PART_HEAD | 32) as u32, 256, false),
            (1u32, 57, true),
            (1u32, 58, false),
        ];
        for (part, damage, want) in cases {
            let h = HitDataInfo {
                start_bullet: Half3::default(),
                end_bullet: Half3::default(),
                bullet_pos: Half3::default(),
                boom_info: 0,
                object_id: 0,
                hit_index: ((damage as u32) << 21)
                    | (4 << 17)
                    | (part << 11)
                    | (OBJ_TYPE_USER_OBJECT as u32),
                weapon_id: 103004,
                accessory: 0,
                extensions: 0,
                hit_enum: 4,
                boom_players: Vec::new(),
                weapon_class: 3,
            };
            assert_eq!(
                c.validate_hit_data(damage, &h, stats, 103004, 0.0)
                    .is_some(),
                want,
                "part {part} damage {damage}"
            );
        }
    }

    #[test]
    fn leader_not_immune_and_speedhack_detected() {
        let data = load_test_data();
        let key = RoomKey {
            unique_room_id: 77,
            room_seed: 1,
        };
        let sink = Arc::new(RecSink::default());
        let now = Arc::new(AtomicI64::new(10_000_000));
        let now_c = now.clone();
        let cfg = MatchConfig {
            strike_limit: 3,
            ..Default::default()
        };
        let mut c = Core::new(
            Some(sink.clone()),
            Options {
                now: Some(Box::new(move || now_c.load(Ordering::Relaxed))),
                data: Some(data),
                config: Some(cfg),
                host_peer: Some(Box::new(|room, peer| {
                    room.get_player(room.leader_slot)
                        .is_some_and(|p| p.client == peer)
                })),
                ..Default::default()
            },
        );
        c.receive("p0", &build_handshake(OP_REGISTER, 0, 1, key, None));
        c.receive("p1", &build_handshake(OP_REGISTER, 1, 2, key, None));
        let w = WeaponsLoadout {
            primary: 103004,
            ..Default::default()
        };
        c.respawn_sync(RespawnSyncIn {
            unique_room_id: key.unique_room_id,
            room_seed: key.room_seed,
            start_tick: now.load(Ordering::Relaxed) - 5000,
            round: 1,
            slot: 0,
            respawn_count: 1,
            account_id: Some(1),
            player_id: 100,
            is_gm: false,
            chara_id: Some(602002),
            weapons: Some(w.clone()),
            leader_slot: Some(0),
            ..Default::default()
        });
        c.respawn_sync(RespawnSyncIn {
            unique_room_id: key.unique_room_id,
            room_seed: key.room_seed,
            start_tick: now.load(Ordering::Relaxed) - 5000,
            round: 1,
            slot: 1,
            respawn_count: 1,
            account_id: Some(2),
            player_id: 200,
            is_gm: false,
            chara_id: Some(602002),
            weapons: Some(w),
            leader_slot: Some(0),
            ..Default::default()
        });

        for _ in 0..3 {
            now.fetch_add(100, Ordering::Relaxed);
            let body = encode_user_action(
                0,
                &ActionOut {
                    hits: vec![HitInfo {
                        victim_slot: 1,
                        damage: 250,
                        part: 1,
                        object_type: 2,
                        weapon_id: 103004,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            );
            c.receive(
                "p0",
                &build_game_data(
                    MatchHeader {
                        slot: 0,
                        time: 1.0,
                        respawn: 1,
                        account_id: 1,
                        ..Default::default()
                    },
                    &body,
                    key,
                    None,
                ),
            );
        }
        assert_eq!(sink.kicks.lock().unwrap().as_slice(), &["p0"]);

        now.fetch_add(3000, Ordering::Relaxed);
        let send_pos = |c: &mut Core, x: f32| {
            let body = encode_user_action(
                1,
                &ActionOut {
                    pos_rot: Some(PosRot {
                        x,
                        y: 0.0,
                        z: 0.0,
                        yaw: 0.0,
                        pitch: 0.0,
                        area: 0,
                    }),
                    ..Default::default()
                },
            );
            c.receive(
                "p1",
                &build_game_data(
                    MatchHeader {
                        slot: 1,
                        time: 2.0,
                        respawn: 1,
                        account_id: 2,
                        ..Default::default()
                    },
                    &body,
                    key,
                    None,
                ),
            );
        };
        send_pos(&mut c, 0.0);
        for step in 1..=12 {
            now.fetch_add(200, Ordering::Relaxed);
            send_pos(&mut c, (step * 15) as f32);
        }
        assert_eq!(sink.kicks.lock().unwrap().as_slice(), &["p0", "p1"]);
    }

    #[test]
    fn inject_glacier_match_stats_test() {
        let mut d = MatchData::default();
        inject_glacier_match_stats(&mut d);
        let c = Core::new(
            None,
            Options {
                data: Some(d),
                ..Default::default()
            },
        );
        for id in [
            105991, 103913, 104744, 118974, 103914, 104120, 105992, 301991, 106991,
        ] {
            assert!(c.stats_of(id).is_some(), "missing glacier stat {id}");
        }
        let mut lo = std::collections::HashSet::new();
        c.add_to_loadout(&mut lo, 104744);
        assert!(lo.contains(&104744));
        assert!(lo.contains(&118974));
        assert_eq!(c.stats_of(104744).unwrap().hits, 2);
        assert_eq!(c.stats_of(118974).unwrap().hits, 1);
    }

    #[test]
    fn v2_13_2_neon_ported_balance_and_fallback_stats() {
        use crate::data::{
            apply_authentic_pb_match_balance, inject_neon_series_match_stats,
            inject_ported_weapon_and_chara_support,
        };
        let mut d = MatchData::default();
        d.item_stats.insert(
            103001,
            ItemStat {
                damage: 27.0,
                damage_max: 29.0,
                range: 90.0,
                fire_delay: 0.08,
                hits: 1,
                ..Default::default()
            },
        );
        inject_glacier_match_stats(&mut d);
        inject_neon_series_match_stats(&mut d);
        inject_ported_weapon_and_chara_support(&mut d);
        apply_authentic_pb_match_balance(&mut d);

        let c = Core::new(
            None,
            Options {
                data: Some(d),
                ..Default::default()
            },
        );
        for id in [103699, 105995, 301995, 104055, 301040, 315005] {
            assert!(c.stats_of(id).is_some(), "missing v2.13.2 stat {id}");
        }
        for (s_id, d_id) in [
            (104744, 118974),
            (104054, 118016),
            (104079, 118019),
            (104005, 118078),
            (104134, 118033),
        ] {
            let mut lo = std::collections::HashSet::new();
            c.add_to_loadout(&mut lo, s_id);
            assert!(lo.contains(&s_id) && lo.contains(&d_id));
            assert_eq!(c.stats_of(s_id).unwrap().alt, d_id);
            assert_eq!(c.stats_of(d_id).unwrap().alt, s_id);
        }
        // Balance applied to AR 103001: damage 27 -> 30, range 90 -> 115
        let ar = c.stats_of(103001).unwrap();
        assert_eq!(ar.damage, 30.0);
        assert_eq!(ar.range, 115.0);
        // Fallback weapon stat for post-2017 AR absent from matchData
        assert!(c.stats_of(103777).is_some());
    }

    #[test]
    fn sharded_match_engine_parallel_rooms() {
        let sink = Arc::new(RecSink::default());
        let engine = MatchEngine::new(
            Some(sink.clone()),
            EngineOptions {
                config: Some(server_match_cfg()),
                ..Default::default()
            },
        );
        let k1 = pb_proto_matchudp::datagram::RoomKey {
            unique_room_id: 0x100001,
            room_seed: 0x400001,
        };
        let k2 = pb_proto_matchudp::datagram::RoomKey {
            unique_room_id: 0x100002,
            room_seed: 0x400002,
        };
        engine.receive("r1_p0", &build_handshake(OP_REGISTER, 0, 1, k1, None));
        engine.receive("r2_p0", &build_handshake(OP_REGISTER, 0, 2, k2, None));
        assert_eq!(engine.room_count(), 2);
        assert_eq!(engine.stats().rx, 2);

        let closed_r1 = engine.end_room(k1.unique_room_id, k1.room_seed);
        assert_eq!(closed_r1, vec!["r1_p0".to_string()]);
        assert_eq!(engine.room_count(), 1);

        engine.peer_closed("r2_p0");
        assert_eq!(engine.room_count(), 0);
    }
}
