use crate::bot_sim::{BotSim, SimChannelStat, SimStatsInfo};
use crate::channel::{load_channels, Channel, PlayerSession};
use crate::chat_guard::{ChatFilter, FloodState, GM_MARK};
use crate::clan_war_handlers::ClanTeam;
use crate::db_worker::{AccountHandle, DbWorker};
use crate::match_bridge::MatchBridge;
use crate::packets::{
    change_equip_ack, change_inventory_ack, full_catalog, inv_item_data_ack,
    inventory_get_info_ack, lobby_enter_ack, lobby_leave_ack, logout_ack, medal_info_ack,
    my_info_basic_ack, my_info_record_ack, quest_get_info_ack, room_info_enter_ack,
    room_info_leave_ack, room_list_ack, saillist_ack, select_channel_ack, shop_tag_info_ack,
    sync_u, title_info_ack, user_enter_ack, user_leave_ack,
};
use crate::progress::{apply_rank_ups_locked, apply_rank_ups_sync};
use crate::room_handlers::{
    handle_bomb_install, handle_bomb_uninstall, handle_change_leader, handle_change_room_info,
    handle_change_slot, handle_create_room, handle_death, handle_dev_bomb,
    handle_generator_info, handle_get_user_equipment, handle_give_up_battle, handle_join_room,
    handle_loading_start, handle_personal_team_change, handle_pre_start_battle, handle_ready_battle,
    handle_request_main, handle_respawn, handle_send_ping, handle_start_battle,
    handle_timer_sync, handle_total_team_change, remove_player,
};
use crate::room_model::{
    MapStore, Room, RoomServices, ROOM_COND_ANNIHILATION, ROOM_COND_BOMB, ROOM_COND_BOSS,
    ROOM_COND_CROSS_COUNTER, ROOM_COND_DEFENSE, ROOM_COND_DESTROY, ROOM_COND_DOMINATION,
    ROOM_COND_FREE_FOR_ALL, ROOM_COND_GLASS, ROOM_COND_STEP_UP, ROOM_COND_TUTORIAL,
    ROOM_STATE_BATTLE, ROOM_STATE_BATTLE_READY, ROOM_STATE_LOADING, ROOM_STATE_PRE_BATTLE,
    ROOM_STATE_RENDEZVOUS, SLOT_STATE_INFO, SLOT_STATE_LOAD, SLOT_STATE_NORMAL,
    STAGE_FLAG_PASSWORD,
};
use crate::room_packets::{err_ack, room_info_add_ack};
use crate::vote::{
    handle_kick_vote_cast, handle_kick_vote_start, handle_leader_vote_cast,
    handle_leader_vote_start,
};
use axum::extract::ws::{Message, WebSocket};
use chrono::{DateTime, Utc};
use dashmap::DashMap;
use deadpool_postgres::Pool;
use parking_lot::{Mutex, RwLock};
use pb_auth::meta::{BoxFuture, SocialCallbacks};
use pb_auth::meta_packets::{announce_ack, get_chara_info_ack, season_challenge_info_ack};
use pb_auth::packets::{
    account_kick_ack, channel_list_ack, game_server_state_ack, parse_enum, point_cash_ack,
    server_message_error_ack, ChannelEntry, ServerEntry, S_CHANNEL_TYPE,
};
use pb_config::Config;
use pb_db::{DbError, ServerRow, DB};
use pb_match_server::room_key_string;
use pb_proto_pb::packet::{Reader, Writer};
use pb_proto_pb::session::{
    run_tcp_session, run_ws_session, Session, SessionConfig, SessionHandler,
};
use pb_shared::shop::md5_hex_upper;
use pb_shared::{
    bc_kd_ratio, get_account_db, get_account_infos, get_clan_db, load_player_inventory,
    load_player_missions, update1, update_db, validate_auth_level,
    validate_player_inventory_status, Account, ClanModel, DataStore, ShopStore, SqlParam, StatKind,
    Translator, ITEM_EQUIP_DURABLE,
};
use pb_ticket::read_enter_ticket;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tracing::{info, warn};

const SESSION_EVENT_CAP: usize = 512;

#[derive(Debug, Error)]
pub enum GameError {
    #[error("database error: {0}")]
    Db(#[from] DbError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Default)]
pub struct PlayerRankInfo {
    pub id: i32,
    pub on_next_level: i32,
    pub on_gold_up: i32,
    pub on_all_exp: i32,
}

#[derive(Debug, Clone)]
pub struct GameServer {
    pub server_id: i32,
    pub row: ServerRow,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveMatchInfo {
    pub server_id: i32,
    pub channel_id: i32,
    pub room_id: i32,
    pub room_key: String,
    pub name: String,
    pub map_id: i32,
    pub map_name: String,
    pub mode: String,
    pub players: i32,
    pub max_players: i32,
    pub red_score: i32,
    pub blue_score: i32,
    pub state: String,
    pub is_bot: bool,
    pub has_password: bool,
}

pub fn room_mode_label(room_type: i32, is_bot: bool) -> &'static str {
    if is_bot {
        return "AI Training";
    }
    match room_type {
        ROOM_COND_BOMB => "Bomb Mission",
        ROOM_COND_DESTROY => "Destroy",
        ROOM_COND_ANNIHILATION => "Annihilation",
        ROOM_COND_DEFENSE => "Defense",
        ROOM_COND_FREE_FOR_ALL => "Free For All",
        ROOM_COND_BOSS => "Dino Escape",
        ROOM_COND_CROSS_COUNTER => "Cross Counter",
        ROOM_COND_STEP_UP => "Step Up",
        ROOM_COND_TUTORIAL => "Tutorial",
        ROOM_COND_DOMINATION => "Domination",
        ROOM_COND_GLASS => "Glass",
        _ => "Deathmatch",
    }
}

pub struct GameManager {
    pub cfg: Arc<Config>,
    pub db: Option<Arc<DB>>,
    pub db_worker: DbWorker,
    pub data: Arc<DataStore>,
    pub shop: Arc<ShopStore>,
    pub maps: Arc<MapStore>,
    pub tr: Option<Arc<Translator>>,
    pub chat_filter: Arc<ChatFilter>,
    pub match_srv: Option<Arc<dyn MatchBridge>>,
    pub ticket_secret: Vec<u8>,
    pub ranks: RwLock<HashMap<i32, PlayerRankInfo>>,

    pub(crate) servers: RwLock<HashMap<i32, GameServer>>,
    pub(crate) channels: RwLock<HashMap<i32, Vec<Arc<Channel>>>>,
    pub(crate) sessions: DashMap<i64, Arc<GameSession>>,
    pub(crate) accounts: DashMap<i64, AccountHandle>,
    pub(crate) player_rooms: DashMap<i64, Arc<Mutex<Room>>>,
    pub(crate) entering: DashMap<i64, ()>,
    pub(crate) mutes: DashMap<i64, i64>,
    pub(crate) bot_sim: Mutex<Option<Arc<BotSim>>>,
    pub(crate) external_bots: RwLock<HashSet<String>>,
    pub(crate) sess_seq: AtomicU32,
    pub(crate) shop_md5: RwLock<String>,

    pub(crate) clan_mu: Mutex<()>,
    pub(crate) clan_matches: Mutex<Vec<Arc<Mutex<ClanTeam>>>>,
    pub(crate) clan_match_seq: Mutex<i32>,
    pub(crate) clan_rank_need: Arc<RwLock<HashMap<i32, i32>>>,
    pub(crate) self_weak: std::sync::Weak<GameManager>,
}

impl GameManager {
    pub fn new(
        cfg: Arc<Config>,
        db: Option<Arc<DB>>,
        data: Option<Arc<DataStore>>,
        shop: Option<Arc<ShopStore>>,
        tr: Option<Arc<Translator>>,
        match_srv: Option<Arc<dyn MatchBridge>>,
        ticket_secret: Vec<u8>,
    ) -> Arc<Self> {
        let mut cf = ChatFilter::new();
        cf.load(&cfg.config_dir);
        let db_worker = DbWorker::new(db.clone());
        Arc::new_cyclic(|me| Self {
            cfg,
            db,
            db_worker,
            data: data.unwrap_or_else(|| Arc::new(DataStore::new())),
            shop: shop.unwrap_or_else(|| Arc::new(ShopStore::new())),
            maps: Arc::new(MapStore::new()),
            tr,
            chat_filter: Arc::new(cf),
            match_srv,
            ticket_secret,
            ranks: RwLock::new(HashMap::new()),
            servers: RwLock::new(HashMap::new()),
            channels: RwLock::new(HashMap::new()),
            sessions: DashMap::new(),
            accounts: DashMap::new(),
            player_rooms: DashMap::new(),
            entering: DashMap::new(),
            mutes: DashMap::new(),
            bot_sim: Mutex::new(None),
            external_bots: RwLock::new(HashSet::new()),
            sess_seq: AtomicU32::new(0),
            shop_md5: RwLock::new(String::new()),
            clan_mu: Mutex::new(()),
            clan_matches: Mutex::new(Vec::new()),
            clan_match_seq: Mutex::new(0),
            clan_rank_need: Arc::new(RwLock::new(HashMap::new())),
            self_weak: me.clone(),
        })
    }

    pub fn new_for_tests(cfg: Config) -> Arc<Self> {
        Self::new(Arc::new(cfg), None, None, None, None, None, Vec::new())
    }

    pub fn db_pool(&self) -> Option<&Pool> {
        self.db.as_ref().map(|d| &d.pool)
    }

    pub async fn start(self: &Arc<Self>) -> Result<(), GameError> {
        let bot_path = Path::new(&self.cfg.config_dir).join("external-bot-usernames.txt");
        let mut ext = HashSet::new();
        match tokio::fs::read_to_string(&bot_path).await {
            Ok(list) => {
                for username in list.split_whitespace() {
                    ext.insert(username.to_lowercase());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(GameError::Io(e)),
        }
        *self.external_bots.write() = ext;

        if let Some(pool) = self.db_pool() {
            self.maps.load_maps(pool).await?;
            self.load_player_ranks(pool).await;
            crate::profile_handlers::load_profile_data(self).await;
            crate::clan_war_handlers::load_clan_ranks(self).await;
            crate::gm_commands::load_permissions(self).await;

            let rows = self.db.as_ref().unwrap().system_servers().await?;
            for r in rows {
                if r.id < 1 {
                    continue;
                }
                let chs = load_channels(pool, r.id).await?;
                let ch_len = chs.len();
                let srv_id = r.id;
                let srv_name = r.name.clone();
                self.channels.write().insert(srv_id, chs);
                self.servers.write().insert(
                    srv_id,
                    GameServer {
                        server_id: srv_id,
                        row: r,
                    },
                );
                info!("[pb-game] loaded server #{srv_id} ({srv_name}) with {ch_len} channels");
            }
        }

        crate::bug_reports::start_bug_retention(Arc::clone(self));

        let mut pop = 1100usize;
        if let Ok(raw) = std::env::var("PB_BOT_POPULATION") {
            if let Ok(n) = raw.trim().parse::<usize>() {
                pop = n;
            }
        }
        pop = pop.min(3000);
        if pop > 0 {
            BotSim::start_new(Arc::clone(self), pop);
        }
        Ok(())
    }

    async fn load_player_ranks(&self, pool: &Pool) {
        let Ok(client) = pool.get().await else {
            return;
        };
        let rows = match client
            .query(
                "SELECT id, COALESCE(on_next_level,0), COALESCE(on_gold_up,0), COALESCE(on_all_exp,0) FROM system_player_ranks",
                &[],
            )
            .await
        {
            Ok(r) => r,
            Err(e) => {
                warn!("[pb-game] system_player_ranks unavailable: {e}");
                return;
            }
        };
        let mut ranks = HashMap::new();
        for row in rows {
            let id: i32 = row.try_get(0).unwrap_or(0);
            let info = PlayerRankInfo {
                id,
                on_next_level: row.try_get(1).unwrap_or(0),
                on_gold_up: row.try_get(2).unwrap_or(0),
                on_all_exp: row.try_get(3).unwrap_or(0),
            };
            ranks.insert(id, info);
        }
        if !ranks.is_empty() {
            let n = ranks.len();
            *self.ranks.write() = ranks;
            info!("[pb-game] loaded {n} player ranks");
        }
    }

    pub fn hosted_server_ids(&self) -> Vec<i32> {
        self.servers.read().keys().copied().collect()
    }

    pub fn hosts_game_server(&self, id: i32) -> bool {
        self.servers.read().contains_key(&id)
    }

    pub fn accept_web_socket_for(
        self: &Arc<Self>,
        server_id: i32,
    ) -> Arc<dyn Fn(WebSocket, String) -> BoxFuture<'static, ()> + Send + Sync> {
        let mgr = Arc::clone(self);
        Arc::new(move |ws: WebSocket, ip: String| {
            let mgr = Arc::clone(&mgr);
            Box::pin(async move {
                mgr.serve_ws(server_id, ws, ip).await;
            })
        })
    }

    pub async fn serve_ws(self: &Arc<Self>, server_id: i32, mut ws: WebSocket, ip: String) {
        if !self.hosts_game_server(server_id) {
            let _ = ws.send(Message::Close(None)).await;
            return;
        }
        let sess_id = self.sess_seq.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        let (client, actor_handle) = GameSession::new_with_actor(Arc::clone(self), server_id, sess_id, ip.clone());
        let cfg = SessionConfig {
            session_id: sess_id,
            remote_ip: ip,
            first_packet_ids: None,
            pkt_burst: self.cfg.pkt_burst,
            pkt_per_sec: self.cfg.pkt_per_sec,
            idle_kick_min: self.cfg.idle_kick_min,
        };
        let handler: Arc<dyn SessionHandler> = client;
        run_ws_session(ws, cfg, handler).await;
        let _ = actor_handle.await;
    }

    pub async fn serve_tcp(self: &Arc<Self>, server_id: i32, stream: TcpStream, ip: String) {
        if !self.hosts_game_server(server_id) {
            return;
        }
        let sess_id = self.sess_seq.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        let (client, actor_handle) = GameSession::new_with_actor(Arc::clone(self), server_id, sess_id, ip.clone());
        let cfg = SessionConfig {
            session_id: sess_id,
            remote_ip: ip,
            first_packet_ids: None,
            pkt_burst: self.cfg.pkt_burst,
            pkt_per_sec: self.cfg.pkt_per_sec,
            idle_kick_min: self.cfg.idle_kick_min,
        };
        let handler: Arc<dyn SessionHandler> = client;
        run_tcp_session(stream, cfg, handler).await;
        let _ = actor_handle.await;
    }

    pub fn is_external_bot_username(&self, username: &str) -> bool {
        self.external_bots
            .read()
            .contains(&username.to_lowercase())
    }

    pub(crate) fn insert_bot_account(&self, pid: i64, acc: AccountHandle) {
        self.accounts.insert(pid, acc);
    }

    pub(crate) fn set_bot_sim(&self, sim: Option<Arc<BotSim>>) {
        *self.bot_sim.lock() = sim;
    }

    pub(crate) fn set_player_room(&self, pid: i64, rm: Arc<Mutex<Room>>) {
        self.player_rooms.insert(pid, rm);
    }

    pub(crate) fn clear_player_room(&self, pid: i64) {
        self.player_rooms.remove(&pid);
    }

    pub(crate) fn room_of_pid(&self, pid: i64) -> Option<Arc<Mutex<Room>>> {
        self.player_rooms.get(&pid).map(|r| Arc::clone(r.value()))
    }

    pub(crate) fn get_account(&self, pid: i64) -> Option<AccountHandle> {
        self.accounts.get(&pid).map(|a| Arc::clone(a.value()))
    }

    pub(crate) fn get_session(&self, pid: i64) -> Option<Arc<GameSession>> {
        self.sessions.get(&pid).map(|s| Arc::clone(s.value()))
    }

    pub(crate) fn all_sessions(&self) -> Vec<Arc<GameSession>> {
        self.sessions.iter().map(|e| Arc::clone(e.value())).collect()
    }

    pub(crate) fn online_sessions(&self) -> Vec<Arc<GameSession>> {
        self.all_sessions()
    }

    pub(crate) fn is_real_online(&self, pid: i64) -> bool {
        self.get_session(pid)
            .and_then(|s| s.player())
            .is_some_and(|p| !p.lock().is_bot_sim)
    }

    pub(crate) fn room_of(&self, p: &Account) -> Option<Arc<Mutex<Room>>> {
        self.room_of_pid(p.player_id)
    }

    pub(crate) fn find_player_by_nick(&self, nick: &str) -> Option<AccountHandle> {
        for entry in self.accounts.iter() {
            let a = entry.value();
            if a.lock().nickname.eq_ignore_ascii_case(nick) {
                return Some(Arc::clone(a));
            }
        }
        None
    }

    pub(crate) fn find_real_online_by_nick(&self, nick: &str) -> Option<AccountHandle> {
        for entry in self.sessions.iter() {
            if let Some(p) = entry.value().player() {
                let g = p.lock();
                if !g.is_bot_sim && g.nickname.eq_ignore_ascii_case(nick) {
                    drop(g);
                    return Some(p);
                }
            }
        }
        None
    }

    pub(crate) async fn find_real_account_by_nick(&self, nick: &str) -> Option<AccountHandle> {
        let trimmed = nick.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(online) = self.find_real_online_by_nick(trimmed) {
            return Some(online);
        }
        let pool = self.db_pool()?;
        let a = get_account_db(
            pool,
            "nickname",
            SqlParam::Str(trimmed.to_string()),
            31,
            false,
            Utc::now(),
        )
        .await
        .ok()
        .flatten()?;
        if a.is_bot_sim {
            return None;
        }
        Some(Arc::new(Mutex::new(a)))
    }

    pub(crate) fn find_real_by_session_id(&self, sid: u32) -> Option<AccountHandle> {
        for entry in self.sessions.iter() {
            if entry.value().session_id == sid {
                if let Some(p) = entry.value().player() {
                    if !p.lock().is_bot_sim {
                        return Some(p);
                    }
                }
            }
        }
        None
    }

    pub(crate) fn send(&self, a: &AccountHandle, b: &[u8]) {
        if b.is_empty() {
            return;
        }
        let pid = a.lock().player_id;
        self.send_account_id(pid, b);
    }

    pub(crate) fn send_account(&self, a: &AccountHandle, b: &[u8]) {
        self.send(a, b);
    }

    pub(crate) fn send_account_id(&self, pid: i64, b: &[u8]) {
        if b.is_empty() {
            return;
        }
        if let Some(cl) = self.get_session(pid) {
            cl.send_packet(b);
        }
    }

    pub(crate) fn update_account_status(&self, a: &AccountHandle) {
        let (pid, status_buf, clan_id, is_bot_sim) = {
            let g = a.lock();
            (g.player_id, g.status.buffer() as i64, g.clan_id, g.is_bot_sim)
        };
        if is_bot_sim || self.db.is_none() {
            return;
        }
        self.db_worker.update1(
            "accounts",
            "status",
            SqlParam::I64(status_buf),
            "player_id",
            SqlParam::I64(pid),
        );
        self.sync_player_to_friends(a);
        if clan_id > 0 {
            self.update_clan_online_status(a, true);
        }
    }

    pub(crate) fn get_channel(&self, server_id: i32, channel_id: i32) -> Option<Arc<Channel>> {
        let map = self.channels.read();
        let chs = map.get(&server_id)?;
        chs.iter().find(|ch| ch.id == channel_id).cloned()
    }

    pub(crate) fn channels_for_server(&self, server_id: i32) -> Vec<Arc<Channel>> {
        self.channels
            .read()
            .get(&server_id)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn all_channels_flat(&self) -> Vec<Arc<Channel>> {
        let map = self.channels.read();
        let mut out = Vec::new();
        for list in map.values() {
            out.extend(list.iter().cloned());
        }
        out
    }

    pub(crate) fn all_channels_grouped(&self) -> Vec<(i32, Vec<Arc<Channel>>)> {
        self.channels
            .read()
            .iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect()
    }

    pub(crate) fn add_channel_for_test(&self, ch: Arc<Channel>) {
        self.channels
            .write()
            .entry(ch.server_id)
            .or_default()
            .push(ch);
    }

    pub(crate) async fn get_clan(&self, clan_id: i32) -> ClanModel {
        if clan_id <= 0 {
            return ClanModel::default();
        }
        let Some(pool) = self.db_pool() else {
            return ClanModel::default();
        };
        get_clan_db(pool, clan_id).await
    }

    pub(crate) fn clan_online_members(&self, clan_id: i32) -> Vec<AccountHandle> {
        if clan_id <= 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for entry in self.sessions.iter() {
            if let Some(p) = entry.value().player() {
                let g = p.lock();
                if !g.is_bot_sim && g.clan_id == clan_id {
                    drop(g);
                    out.push(p);
                }
            }
        }
        out
    }

    pub(crate) fn send_to_clan(&self, clan_id: i32, pkt: &[u8]) {
        for a in self.clan_online_members(clan_id) {
            self.send_account(&a, pkt);
        }
    }

    pub(crate) fn update_clan_online_status(&self, p: &AccountHandle, online: bool) {
        let g = p.lock().clone();
        self.update_clan_online_status_acc(&g, online);
    }

    pub(crate) fn update_clan_online_status_acc(&self, p: &Account, online: bool) {
        if p.is_bot_sim || p.clan_id <= 0 {
            return;
        }
        let st = crate::clan_handlers::clan_status_u64(p.status.buffer(), online);
        let mut w = Writer::new(20);
        w.write_h(851).write_i64(p.player_id).write_q(st);
        self.send_to_clan(p.clan_id, &w.into_bytes());
    }

    pub(crate) fn broadcast_lobby(&self, ch: &Channel, pkt: &[u8]) {
        if pkt.is_empty() {
            return;
        }
        for a in ch.lobby_snapshot() {
            self.send_account(&a, pkt);
        }
    }

    pub(crate) fn broadcast_all(&self, pkt: &[u8]) {
        if pkt.is_empty() {
            return;
        }
        for cl in self.all_sessions() {
            cl.send_packet(pkt);
        }
    }

    pub fn stats_snapshot(&self) -> (usize, usize) {
        let online = self.sessions.len();
        let mut rooms = 0usize;
        for ch in self.all_channels_flat() {
            rooms += ch.rooms_snapshot().len();
        }
        (online, rooms)
    }

    pub fn bot_sim_count(&self) -> usize {
        self.bot_sim
            .lock()
            .as_ref()
            .map(|s| s.bot_count())
            .unwrap_or(0)
    }

    pub fn sim_stats(&self) -> SimStatsInfo {
        let real_cnt = self.sessions.len() as i32;
        let bot_cnt = self.bot_sim_count() as i32;
        let sim_enabled = self.bot_sim.lock().is_some() && bot_cnt > 0;
        let mut chs = Vec::new();
        for sid in [1, 2, 3] {
            chs.extend(self.channels_for_server(sid));
        }
        let mut active_rooms = 0;
        let mut battle_rooms = 0;
        let mut waiting_rooms = 0;
        let mut ch_stats = Vec::with_capacity(chs.len());

        for ch in chs {
            let rms = ch.rooms_snapshot();
            let lb = ch.lobby_snapshot();
            let p_len = ch.players_len() as i32;
            for rm_arc in &rms {
                let rm = rm_arc.lock();
                if !rm.destroyed && rm.get_count_players() > 0 {
                    active_rooms += 1;
                    if rm.state == ROOM_STATE_BATTLE {
                        battle_rooms += 1;
                    } else {
                        waiting_rooms += 1;
                    }
                }
            }
            if p_len > 0 || !rms.is_empty() {
                ch_stats.push(SimChannelStat {
                    server_id: ch.server_id,
                    channel_id: ch.id,
                    players: p_len,
                    lobby: lb.len() as i32,
                    rooms: rms.len() as i32,
                });
            }
        }

        SimStatsInfo {
            enabled: sim_enabled,
            bot_players: bot_cnt,
            real_players: real_cnt,
            total_online: real_cnt + bot_cnt,
            active_rooms,
            battle_rooms,
            waiting_rooms,
            goroutines: 0,
            num_cpu: std::thread::available_parallelism()
                .map(|n| n.get() as i32)
                .unwrap_or(1),
            heap_alloc_mb: 0.0,
            sys_mem_mb: 0.0,
            num_gc: 0,
            channels: ch_stats,
        }
    }

    pub fn live_matches(&self) -> (Vec<LiveMatchInfo>, usize) {
        let real_online = self.sessions.len();
        let online = real_online + self.bot_sim_count();
        let chs = self.all_channels_flat();

        let mut rooms = Vec::new();
        for ch in chs {
            rooms.extend(ch.rooms_snapshot());
        }

        let mut out = Vec::with_capacity(rooms.len());
        for rm_arc in rooms {
            let rm = rm_arc.lock();
            if rm.destroyed {
                continue;
            }
            let players = rm.slots[..16]
                .iter()
                .filter(|s| s.player_id > 0)
                .count() as i32;
            if players == 0 {
                continue;
            }
            let state_str = match rm.state {
                ROOM_STATE_BATTLE => "playing",
                ROOM_STATE_LOADING
                | ROOM_STATE_RENDEZVOUS
                | ROOM_STATE_PRE_BATTLE
                | ROOM_STATE_BATTLE_READY => "loading",
                _ => "waiting",
            };
            let is_bot = rm.is_bot_mode();
            let (red_score, blue_score) = if matches!(
                rm.room_type,
                ROOM_COND_BOMB | ROOM_COND_ANNIHILATION | ROOM_COND_DESTROY | ROOM_COND_DEFENSE
            ) {
                (rm.fr_rounds, rm.ct_rounds)
            } else {
                (rm.fr_kills, rm.ct_kills)
            };
            let max_players = if rm.count_max_slots <= 0 {
                16
            } else {
                rm.count_max_slots
            };
            let room_key = if state_str == "playing" || state_str == "loading" {
                room_key_string(rm.unique_room_id, rm.seed)
            } else {
                String::new()
            };
            out.push(LiveMatchInfo {
                server_id: rm.server_id,
                channel_id: rm.channel_id,
                room_id: rm.room_id,
                room_key,
                name: rm.name.clone(),
                map_id: rm.map_id,
                map_name: rm.map_name.clone(),
                mode: room_mode_label(rm.room_type, is_bot).to_string(),
                players,
                max_players,
                red_score,
                blue_score,
                state: state_str.to_string(),
                is_bot,
                has_password: !rm.password.is_empty() || (rm.flag & STAGE_FLAG_PASSWORD) != 0,
            });
        }

        let rank_state = |s: &str| match s {
            "playing" => 0,
            "loading" => 1,
            _ => 2,
        };
        out.sort_by(|a, b| {
            rank_state(&a.state)
                .cmp(&rank_state(&b.state))
                .then_with(|| b.players.cmp(&a.players))
                .then_with(|| a.room_id.cmp(&b.room_id))
        });
        (out, online)
    }

    pub fn kick_player(&self, pid: i64) -> bool {
        let Some(cl) = self.get_session(pid) else {
            return false;
        };
        let Some(sess) = cl.session() else {
            return false;
        };
        if sess.is_closed() {
            return false;
        }
        sess.send(&account_kick_ack());
        sess.send(&server_message_error_ack(0x8000_1000));
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                tokio::time::sleep(Duration::from_secs(1)).await;
                sess.close(true);
            });
        } else {
            sess.close(true);
        }
        true
    }

    pub fn sync_wallet(&self, pid: i64, gold: i32, cash: i32, vip_tier: Option<i32>) {
        let Some(a) = self.get_account(pid) else {
            return;
        };
        let tags = {
            let mut ag = a.lock();
            ag.gold = gold;
            ag.cash = cash;
            if let Some(vt) = vip_tier {
                ag.cafe_pc = vt;
            }
            ag.tags
        };
        if let Some(cl) = self.get_session(pid) {
            cl.send_packet(&point_cash_ack(0, cash, gold, tags));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sync_profile(
        &self,
        pid: i64,
        gold: i32,
        cash: i32,
        ribbon: i32,
        ensign: i32,
        medal: i32,
        master: i32,
        title_flags: Option<u64>,
        title_slots: Option<i32>,
    ) {
        let Some(a) = self.get_account(pid) else {
            return;
        };
        let now = self.cfg.now();
        let (tags, medal_pkt, title_pkt, inv_pkt) = {
            let mut ag = a.lock();
            ag.gold = gold;
            ag.cash = cash;
            ag.ribbon = ribbon;
            ag.ensign = ensign;
            ag.medal = medal;
            ag.master_medal = master;
            if let Some(tf) = title_flags {
                ag.title.flags |= tf;
            }
            if let Some(ts) = title_slots {
                if ts > ag.title.slots {
                    ag.title.slots = ts;
                }
            }
            let tags = ag.tags;
            let medal_pkt = medal_info_ack(&ag);
            let title_pkt = title_info_ack(&ag);
            let granted = crate::profile_handlers::ensure_owned_title_awards_sync(self, &mut ag, &now);
            let inv_pkt = if !granted.is_empty() {
                inventory_get_info_ack(0, &ag, &granted)
            } else {
                Vec::new()
            };
            (tags, medal_pkt, title_pkt, inv_pkt)
        };
        if let Some(cl) = self.get_session(pid) {
            cl.send_packet(&point_cash_ack(0, cash, gold, tags));
            cl.send_packet(&medal_pkt);
            if !inv_pkt.is_empty() {
                cl.send_packet(&inv_pkt);
            }
            if !title_pkt.is_empty() {
                cl.send_packet(&title_pkt);
            }
        }
    }

    pub fn grant_item_live(
        self: &Arc<Self>,
        pid: i64,
        item_id: i32,
        name: &str,
        dur_sec: u32,
    ) -> (bool, bool) {
        self.grant_permanent_or_timed_item_live(pid, item_id, name, ITEM_EQUIP_DURABLE, dur_sec)
    }

    pub fn grant_permanent_or_timed_item_live(
        self: &Arc<Self>,
        pid: i64,
        item_id: i32,
        name: &str,
        equip: i32,
        count: u32,
    ) -> (bool, bool) {
        crate::item_handlers::grant_item_to_account_sync(self, pid, item_id, name, equip, count)
    }

    pub fn sync_account_live(
        &self,
        pid: i64,
        rank: Option<i32>,
        exp: Option<i32>,
        access_level: Option<i32>,
        nickname: Option<&str>,
    ) {
        let Some(a) = self.get_account(pid) else {
            return;
        };
        let (prev_rank, new_rank, basic_pkt) = {
            let mut ag = a.lock();
            let prev = ag.rank;
            if let Some(r) = rank {
                ag.rank = r;
            }
            if let Some(e) = exp {
                ag.exp = e;
            }
            if let Some(al) = access_level {
                ag.access = al;
            }
            if let Some(n) = nickname {
                if !n.is_empty() {
                    ag.nickname = n.to_string();
                }
            }
            let nr = ag.rank;
            let bp = my_info_basic_ack(&ag, &ag.clan);
            (prev, nr, bp)
        };
        if let Some(cl) = self.get_session(pid) {
            if rank.is_some() && new_rank != prev_rank {
                let mut w = Writer::new(24);
                w.write_h(2343)
                    .write_d(new_rank as u32)
                    .write_d(prev_rank as u32)
                    .write_d(0)
                    .zeros(6);
                cl.send_packet(&w.into_bytes());
            }
            if !basic_pkt.is_empty() {
                cl.send_packet(&basic_pkt);
            }
        }
    }

    pub fn remove_item_live(&self, pid: i64, object_id: i64) {
        let Some(a) = self.get_account(pid) else {
            return;
        };
        let removed = {
            let mut ag = a.lock();
            if let Some(pos) = ag
                .inventory
                .items
                .iter()
                .position(|it| it.object_id == object_id)
            {
                ag.inventory.items.remove(pos);
                true
            } else {
                false
            }
        };
        if removed {
            if let Some(cl) = self.get_session(pid) {
                let mut w = Writer::new(12);
                w.write_h(1059).write_d(1).write_d(object_id as u32);
                cl.send_packet(&w.into_bytes());
            }
        }
    }

    pub async fn reload_shop_live(&self) -> (usize, usize, usize) {
        let Some(pool) = self.db_pool() else {
            return (0, 0, 0);
        };
        self.shop.load_shop(pool, &self.cfg.now()).await;
        self.broadcast_shop_live()
    }

    pub fn broadcast_shop_live(&self) -> (usize, usize, usize) {
        let cat = self.shop.snapshot();
        let goods = cat.buyable.len();
        let items = cat.all.len();
        let ver = cat.catalog_version;
        drop(cat);

        let now = self.cfg.now();
        let tag_pkt = shop_tag_info_ack();
        let sail_pkt = saillist_ack(true, &now);

        let mut normal_acc = Account::default();
        normal_acc.cafe_pc = 0;
        let mut normal_pkts: Vec<Vec<u8>> = full_catalog(&self.shop, &normal_acc, true)
            .into_iter()
            .map(|b| b.to_vec())
            .collect();
        normal_pkts.push(tag_pkt.clone());
        normal_pkts.push(sail_pkt.clone());

        let mut cafe_acc = Account::default();
        cafe_acc.cafe_pc = 1;
        let mut cafe_pkts: Vec<Vec<u8>> = full_catalog(&self.shop, &cafe_acc, true)
            .into_iter()
            .map(|b| b.to_vec())
            .collect();
        cafe_pkts.push(tag_pkt);
        cafe_pkts.push(sail_pkt);

        let mut notified = 0usize;
        for cl in self.all_sessions() {
            let Some(p) = cl.player() else { continue };
            let is_cafe = {
                let mut pg = p.lock();
                if pg.is_bot_sim {
                    continue;
                }
                pg.loaded_shop = true;
                pg.shop_catalog_ver = ver;
                pg.cafe_pc != 0
            };
            let pkts = if is_cafe { &cafe_pkts } else { &normal_pkts };
            for pkt in pkts {
                cl.send_packet(pkt);
            }
            notified += 1;
        }
        (goods, items, notified)
    }

    pub fn broadcast_announcement(&self, msg: &str) -> usize {
        if msg.trim().is_empty() {
            return 0;
        }
        let cnt = self.sessions.len();
        self.broadcast_all(&announce_ack(msg));
        cnt
    }

    pub fn online_player_ids(&self) -> HashMap<i64, bool> {
        let mut out = HashMap::with_capacity(self.sessions.len());
        for entry in self.sessions.iter() {
            out.insert(*entry.key(), true);
        }
        out
    }

    pub(crate) fn sync_player_to_friends(&self, p: &AccountHandle) {
        let snap = p.lock().clone();
        self.sync_player_to_friends_acc(&snap);
    }

    pub(crate) fn sync_player_to_friends_acc(&self, p: &Account) {
        if p.is_bot_sim {
            return;
        }
        if let Some(mgr) = self.self_weak.upgrade() {
            let snap = p.clone();
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                rt.spawn(async move {
                    crate::social_handlers::sync_player_to_friends(&mgr, &snap).await;
                });
            }
        }
    }

    pub fn shop_dat_md5(&self) -> String {
        {
            let cur = self.shop_md5.read();
            if !cur.is_empty() {
                return cur.clone();
            }
        }
        let mut sum_hex = "D41D8CD98F00B204E9800998ECF8427E".to_string();
        let path = Path::new(&self.cfg.data_dir)
            .join("Raws")
            .join("Shop.dat");
        if let Ok(b) = std::fs::read(&path) {
            sum_hex = md5_hex_upper(&b);
        }
        *self.shop_md5.write() = sum_hex.clone();
        sum_hex
    }

    pub fn social_callbacks(self: &Arc<Self>) -> SocialCallbacks {
        let mgr1 = Arc::clone(self);
        let mgr2 = Arc::clone(self);
        let mgr3 = Arc::clone(self);
        let mgr4 = Arc::clone(self);
        SocialCallbacks {
            friend_info_ack: Some(Arc::new(move |friends, notify_online| {
                let m = Arc::clone(&mgr1);
                Box::pin(async move {
                    Ok(crate::social_handlers::build_friend_info_ack(
                        &m,
                        &friends,
                        notify_online,
                    )
                    .await)
                })
            })),
            note_list_ack: Some(Arc::new(move |player_id| {
                let m = Arc::clone(&mgr2);
                Box::pin(async move {
                    Ok(crate::social_handlers::build_note_list_ack(
                        m.db_pool(),
                        &m.cfg.now(),
                        player_id,
                    )
                    .await
                    .unwrap_or_default())
                })
            })),
            clan_member_info: Some(Arc::new(move |acc| {
                let m = Arc::clone(&mgr3);
                Box::pin(async move {
                    crate::clan_handlers::clan_member_info_ack_bytes(m.db_pool(), &acc).await
                })
            })),
            refresh_account: Some(Arc::new(move |acc, online| {
                let m = Arc::clone(&mgr4);
                Box::pin(async move {
                    if online {
                        m.sync_player_to_friends_acc(&acc);
                        m.update_clan_online_status_acc(&acc, true);
                    }
                })
            })),
        }
    }

    pub(crate) fn is_muted(&self, pid: i64, now_ms: i64) -> Option<i64> {
        if let Some(v) = self.mutes.get(&pid) {
            if *v.value() > now_ms {
                return Some(*v.value());
            }
        }
        None
    }

    pub(crate) fn set_mute(&self, pid: i64, until_ms: i64) {
        if until_ms <= 0 {
            self.mutes.remove(&pid);
        } else {
            self.mutes.insert(pid, until_ms);
        }
    }
}

impl RoomServices for GameManager {
    fn get_account(&self, pid: i64) -> Option<AccountHandle> {
        GameManager::get_account(self, pid)
    }

    fn send(&self, a: &AccountHandle, b: &[u8]) {
        GameManager::send(self, a, b);
    }

    fn send_pid(&self, pid: i64, b: &[u8]) {
        GameManager::send_account_id(self, pid, b);
    }

    fn update_status(&self, a: &AccountHandle) {
        GameManager::update_account_status(self, a);
    }
}

pub fn room_of(mgr: Option<&Arc<GameManager>>, p: &AccountHandle) -> Option<Arc<Mutex<Room>>> {
    let pid = p.lock().player_id;
    if let Some(m) = mgr {
        if let Some(rm) = m.room_of_pid(pid) {
            return Some(rm);
        }
    }
    None
}

pub fn room_id_of(mgr: Option<&Arc<GameManager>>, p: &AccountHandle) -> i32 {
    if let Some(rm) = room_of(mgr, p) {
        return rm.lock().room_id;
    }
    -1
}

enum SessionEvent {
    Packet { op: u16, raw: Vec<u8> },
    Text(Vec<u8>),
    Close(bool),
}

pub struct GameSession {
    pub mgr: Arc<GameManager>,
    pub server_id: i32,
    pub session_id: u32,
    pub ip: String,
    pub flood: FloodState,

    session: Mutex<Option<Arc<Session>>>,
    send_hook: Mutex<Option<Arc<dyn Fn(&[u8]) + Send + Sync>>>,
    player: Mutex<Option<AccountHandle>>,
    ticket_player_id: AtomicI64,
    last_whisper_from: Mutex<String>,
    is_loading: AtomicBool,
    inventory_open: AtomicBool,
    match_id: AtomicI32,
    match_slot: AtomicI32,
    last_created_room: Mutex<Option<(Arc<Mutex<Room>>, Vec<u8>)>>,
    event_tx: Mutex<Option<mpsc::Sender<SessionEvent>>>,
}

impl GameSession {
    pub fn new_for_test(mgr: Arc<GameManager>, server_id: i32, session_id: u32, ip: String) -> Arc<Self> {
        Arc::new(Self {
            mgr,
            server_id,
            session_id,
            ip,
            flood: FloodState::new(),
            session: Mutex::new(None),
            send_hook: Mutex::new(None),
            player: Mutex::new(None),
            ticket_player_id: AtomicI64::new(0),
            last_whisper_from: Mutex::new(String::new()),
            is_loading: AtomicBool::new(false),
            inventory_open: AtomicBool::new(false),
            match_id: AtomicI32::new(0),
            match_slot: AtomicI32::new(0),
            last_created_room: Mutex::new(None),
            event_tx: Mutex::new(None),
        })
    }

    pub fn new_with_actor(
        mgr: Arc<GameManager>,
        server_id: i32,
        session_id: u32,
        ip: String,
    ) -> (Arc<Self>, tokio::task::JoinHandle<()>) {
        let (tx, mut rx) = mpsc::channel::<SessionEvent>(SESSION_EVENT_CAP);
        let sess = Arc::new(Self {
            mgr,
            server_id,
            session_id,
            ip,
            flood: FloodState::new(),
            session: Mutex::new(None),
            send_hook: Mutex::new(None),
            player: Mutex::new(None),
            ticket_player_id: AtomicI64::new(0),
            last_whisper_from: Mutex::new(String::new()),
            is_loading: AtomicBool::new(false),
            inventory_open: AtomicBool::new(false),
            match_id: AtomicI32::new(0),
            match_slot: AtomicI32::new(0),
            last_created_room: Mutex::new(None),
            event_tx: Mutex::new(Some(tx)),
        });
        let sess_run = Arc::clone(&sess);
        let handle = tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                match ev {
                    SessionEvent::Packet { op, raw } => {
                        let offset = if raw.len() >= 4 { 4 } else { 0 };
                        let mut r = Reader::new(&raw, offset);
                        sess_run.dispatch_packet(op, &mut r, &raw).await;
                    }
                    SessionEvent::Text(data) => {
                        sess_run.handle_text_msg(&data);
                    }
                    SessionEvent::Close(destroy) => {
                        sess_run.handle_close(destroy).await;
                        break;
                    }
                }
            }
        });
        (sess, handle)
    }

    pub(crate) fn set_send_hook(&self, hook: Arc<dyn Fn(&[u8]) + Send + Sync>) {
        *self.send_hook.lock() = Some(hook);
    }

    pub(crate) fn set_player_for_test(&self, p: AccountHandle) {
        let pid = p.lock().player_id;
        *self.player.lock() = Some(Arc::clone(&p));
        self.mgr.accounts.insert(pid, p);
    }

    pub(crate) fn player(&self) -> Option<AccountHandle> {
        self.player.lock().clone()
    }

    pub(crate) fn account(&self) -> Option<AccountHandle> {
        self.player()
    }

    pub(crate) fn session(&self) -> Option<Arc<Session>> {
        self.session.lock().clone()
    }

    pub(crate) fn room(&self) -> Option<Arc<Mutex<Room>>> {
        let p = self.player()?;
        room_of(Some(&self.mgr), &p)
    }

    pub(crate) fn last_whisper_from(&self) -> String {
        self.last_whisper_from.lock().clone()
    }

    pub(crate) fn set_last_whisper_from(&self, s: String) {
        *self.last_whisper_from.lock() = s;
    }

    pub(crate) fn is_loading(&self) -> bool {
        self.is_loading.load(Ordering::Acquire)
    }

    pub(crate) fn set_is_loading(&self, v: bool) {
        self.is_loading.store(v, Ordering::Release);
    }

    pub(crate) fn inventory_open(&self) -> bool {
        self.inventory_open.load(Ordering::Acquire)
    }

    pub(crate) fn set_inventory_open(&self, v: bool) {
        self.inventory_open.store(v, Ordering::Release);
    }

    pub(crate) fn match_id(&self) -> i32 {
        self.match_id.load(Ordering::Acquire)
    }

    pub(crate) fn set_match_id(&self, v: i32) {
        self.match_id.store(v, Ordering::Release);
    }

    pub(crate) fn match_slot(&self) -> i32 {
        self.match_slot.load(Ordering::Acquire)
    }

    pub(crate) fn set_match_slot(&self, v: i32) {
        self.match_slot.store(v, Ordering::Release);
    }

    pub(crate) fn is_last_created_room(&self, rm: &Arc<Mutex<Room>>, body: &[u8]) -> bool {
        let guard = self.last_created_room.lock();
        if let Some((last_rm, last_body)) = guard.as_ref() {
            Arc::ptr_eq(last_rm, rm) && last_body.as_slice() == body
        } else {
            false
        }
    }

    pub(crate) fn set_last_created_room(&self, rm: Arc<Mutex<Room>>, body: Vec<u8>) {
        *self.last_created_room.lock() = Some((rm, body));
    }

    pub(crate) fn send_packet(&self, b: &[u8]) {
        if b.is_empty() {
            return;
        }
        if let Some(hook) = self.send_hook.lock().clone() {
            hook(b);
            return;
        }
        if let Some(s) = self.session() {
            s.send(b);
        }
    }

    pub(crate) fn send_json<T: Serialize>(&self, value: &T) {
        if let Some(s) = self.session() {
            s.send_json(value);
        }
    }

    pub(crate) fn send_text(&self, txt: &str) {
        if let Some(s) = self.session() {
            s.send_text(txt);
        }
    }

    pub(crate) fn close(&self, destroy: bool) {
        if let Some(s) = self.session() {
            s.close(destroy);
        }
    }

    fn ensure_session_ref(&self, s: &Arc<Session>) {
        let mut guard = self.session.lock();
        if guard.is_none() {
            *guard = Some(Arc::clone(s));
        }
    }

    fn handle_text_msg(&self, data: &[u8]) {
        #[derive(Deserialize)]
        struct TicketMsg {
            t: String,
            ticket: String,
        }
        let Ok(msg) = serde_json::from_slice::<TicketMsg>(data) else {
            return;
        };
        if (msg.t == "enter" || msg.t == "enterTicket") && !msg.ticket.is_empty() {
            if let Ok(pid) = read_enter_ticket(
                &self.mgr.ticket_secret,
                &msg.ticket,
                self.mgr.cfg.now().timestamp_millis(),
            ) {
                if pid > 0 {
                    self.ticket_player_id.store(pid, Ordering::Release);
                }
            }
        }
    }

    pub async fn dispatch_packet(self: &Arc<Self>, op: u16, r: &mut Reader<'_>, raw: &[u8]) {
        match op {
            2330 => self.handle_user_enter(r).await,
            2334 => self.handle_select_channel(r),
            2332 => self.handle_channel_list_req(),
            2399 => self.handle_game_server_state().await,
            2583 => self.handle_lobby_enter(),
            2561 => self.handle_lobby_leave().await,
            2587 => self.handle_get_room_list(),
            2567 => self.handle_room_info_add(r),
            2309 | 5145 => return,
            2328 => {
                self.send_packet(&user_leave_ack());
                self.close(false);
            }
            2307 => {
                self.send_packet(&logout_ack());
                if let Some(sess) = self.session() {
                    if let Ok(rt) = tokio::runtime::Handle::try_current() {
                        rt.spawn(async move {
                            tokio::time::sleep(Duration::from_secs(1)).await;
                            sess.close(true);
                        });
                    } else {
                        sess.close(true);
                    }
                }
            }
            3329 => crate::item_handlers::handle_inventory_enter(&self.mgr, self).await,
            3331 => crate::item_handlers::handle_inventory_leave(&self.mgr, self).await,
            3672 => self.handle_room_info_enter(),
            3674 => self.handle_room_info_leave(),
            6149 => self.handle_change_equip(raw).await,
            1025 => {
                let _ = r.read_s(32);
                crate::item_handlers::handle_shop_enter(&self.mgr, self).await;
            }
            1027 => crate::item_handlers::handle_shop_leave(&self.mgr, self).await,
            1029 => self.handle_sail_list(r),
            1045 => crate::item_handlers::handle_buy_goods(&self.mgr, self, r).await,
            1048 => crate::item_handlers::handle_goods_gift(&self.mgr, self, r).await,
            1056 => crate::item_handlers::handle_auth_gift(&self.mgr, self, r).await,
            3592 => handle_create_room(self, r),
            3585 => handle_join_room(self, r),
            3609 => handle_personal_team_change(self, r),
            5123 => handle_ready_battle(self, r),
            3657 | 3658 => handle_loading_start(self, r),
            3665 | 3666 => handle_get_user_equipment(self, r),
            5129 => handle_pre_start_battle(self, r),
            5131 => handle_start_battle(self),
            5146 => handle_send_ping(self, r),
            5137 => handle_respawn(self, r),
            5135 => handle_death(self, r),
            5168 => handle_timer_sync(self, r),
            5156 => handle_bomb_install(self, r),
            5158 => handle_bomb_uninstall(self, r),
            5166 => handle_generator_info(self, r),
            5199 => handle_dev_bomb(self, r),
            5133 => handle_give_up_battle(self),
            3604 => handle_change_slot(self, r),
            3640 => handle_change_room_info(self, r),
            3619 => handle_total_team_change(self),
            3615 => handle_change_leader(self, r),
            3611 => handle_request_main(self),
            3850 => crate::reports::handle_report_submit(&self.mgr, self, r).await,
            3852 => crate::reports::handle_report_ticket_req(&self.mgr, self).await,
            5190 => handle_kick_vote_start(self, r),
            5194 => handle_kick_vote_cast(self, r),
            9001 => crate::bug_reports::handle_bug_report(&self.mgr, self, r).await,
            9010 => handle_leader_vote_start(self, r),
            9014 => handle_leader_vote_cast(self, r),
            1060 => {
                if let Some(p) = self.player() {
                    let (cash, gold, tags) = {
                        let g = p.lock();
                        (g.cash, g.gold, g.tags)
                    };
                    self.send_packet(&point_cash_ack(0, cash, gold, tags));
                }
            }
            1050 => crate::item_handlers::handle_equip_item(&self.mgr, self, r).await,
            1047 => crate::item_handlers::handle_item_auth(&self.mgr, self, r).await,
            1052 => crate::item_handlers::handle_use_item(&self.mgr, self, r).await,
            1055 => crate::item_handlers::handle_delete_item(&self.mgr, self, r).await,
            3333 => crate::item_handlers::handle_inventory_upgrade(&self.mgr, self).await,
            1076 => crate::item_handlers::handle_repair_item(&self.mgr, self, r).await,
            6145 => crate::profile_handlers::handle_character_create(&self.mgr, self, r).await,
            6151 => crate::profile_handlers::handle_character_delete(&self.mgr, self, r).await,
            3596 => crate::profile_handlers::handle_room_player_info(&self.mgr, self, r).await,
            1061 | 1063 | 1064 => {
                crate::profile_handlers::handle_check_nick(&self.mgr, self, op, r).await
            }
            2326 => crate::profile_handlers::handle_create_nick(&self.mgr, self, r).await,
            2350 => crate::profile_handlers::handle_record_info_db(&self.mgr, self, r).await,
            2414 => crate::profile_handlers::handle_daily_record(self).await,
            2422 | 2424 | 2425 | 2426 => {
                crate::profile_handlers::handle_user_detail(&self.mgr, self, op, r).await
            }
            2447 => crate::profile_handlers::handle_user_subtask(&self.mgr, self, r).await,
            2376 => crate::profile_handlers::handle_title_change(&self.mgr, self, r).await,
            2378 => crate::profile_handlers::handle_title_equip(&self.mgr, self, r).await,
            2380 => crate::profile_handlers::handle_title_release(&self.mgr, self, r).await,
            1091 => crate::profile_handlers::handle_gift_voucher(&self.mgr, self, r).await,
            2384 => crate::social_handlers::handle_chat(&self.mgr, self, r).await,
            1826 | 1828 => crate::social_handlers::handle_whisper(&self.mgr, self, op, r).await,
            1811 | 1818 => {
                crate::social_handlers::handle_friend_invite(&self.mgr, self, op, r).await
            }
            1816 => crate::social_handlers::handle_friend_accept(&self.mgr, self, r).await,
            1820 => crate::social_handlers::handle_friend_remove(&self.mgr, self, r).await,
            1921 | 1930 => crate::social_handlers::handle_note_send(&self.mgr, self, op, r).await,
            1926 => crate::social_handlers::handle_note_read(&self.mgr, self, r).await,
            1928 => crate::social_handlers::handle_note_delete(&self.mgr, self, r).await,
            2360 => crate::social_handlers::handle_mission_select(&self.mgr, self, r).await,
            2364 => crate::social_handlers::handle_mission_buy(&self.mgr, self, r).await,
            2366 => crate::social_handlers::handle_mission_delete(&self.mgr, self, r).await,
            8709 => crate::social_handlers::handle_quest_list(&self.mgr, self).await,
            8705 | 8707 => {
                self.send_packet(&err_ack(op + 1, 0));
            }
            8449 => {
                if let Some(p) = self.player() {
                    let snap = p.lock().clone();
                    self.send_packet(&season_challenge_info_ack(
                        Some(&self.mgr.data),
                        Some(&snap),
                    ));
                }
            }
            8453 | 8454 => crate::item_handlers::handle_buy_season_pass_pkt(&self.mgr, self, r).await,
            2500 => crate::item_handlers::handle_random_box_list(&self.mgr, self, r).await,
            769 => crate::clan_handlers::handle_clan_enter(&self.mgr, self).await,
            771 => crate::clan_handlers::handle_clan_leave(&self.mgr, self).await,
            997 | 999 => crate::clan_handlers::handle_clan_list(&self.mgr, self, r).await,
            800 => crate::clan_handlers::handle_clan_detail(&self.mgr, self, r).await,
            1001 => crate::clan_handlers::handle_clan_simple_info(&self.mgr, self, r).await,
            802 => crate::clan_handlers::handle_clan_member_context(&self.mgr, self).await,
            804 => crate::clan_handlers::handle_clan_member_list(&self.mgr, self, r).await,
            806 => crate::clan_handlers::handle_clan_create(&self.mgr, self, r).await,
            808 => crate::clan_handlers::handle_close_clan(&self.mgr, self).await,
            810 => crate::clan_handlers::handle_check_join_authority(&self.mgr, self, r).await,
            812 => crate::clan_handlers::handle_clan_join_request(&self.mgr, self, r).await,
            814 => crate::clan_handlers::handle_clan_cancel_request(&self.mgr, self).await,
            816 => crate::clan_handlers::handle_request_context(&self.mgr, self).await,
            818 => crate::clan_handlers::handle_request_list(&self.mgr, self, r).await,
            820 => crate::clan_handlers::handle_request_info(&self.mgr, self, r).await,
            822 => crate::clan_handlers::handle_accept_request(&self.mgr, self, r).await,
            825 => crate::clan_handlers::handle_denial_request(&self.mgr, self, r).await,
            828 => crate::clan_handlers::handle_clan_secession(&self.mgr, self).await,
            830 => crate::clan_handlers::handle_deportation(&self.mgr, self, r).await,
            833 => crate::clan_handlers::handle_commission_master(&self.mgr, self, r).await,
            836 => {
                crate::clan_handlers::handle_commission_role(
                    &self.mgr,
                    self,
                    r,
                    3,
                    2,
                    837,
                    838,
                    crate::clan_handlers::CLAN_NOTE_STAFF,
                    true,
                )
                .await
            }
            839 => {
                crate::clan_handlers::handle_commission_role(
                    &self.mgr,
                    self,
                    r,
                    2,
                    3,
                    840,
                    841,
                    crate::clan_handlers::CLAN_NOTE_REGULAR,
                    false,
                )
                .await
            }
            854 => crate::clan_handlers::handle_clan_chat(&self.mgr, self, r).await,
            856 => crate::clan_handlers::handle_check_mark(&self.mgr, self, r).await,
            858 => {
                crate::clan_handlers::handle_replace_clan_text(
                    &self.mgr,
                    self,
                    r,
                    "news",
                    859,
                    0x8000_1073,
                )
                .await
            }
            860 => {
                crate::clan_handlers::handle_replace_clan_text(
                    &self.mgr,
                    self,
                    r,
                    "info",
                    861,
                    0x8000_1074,
                )
                .await
            }
            868 => crate::clan_handlers::handle_replace_management(&self.mgr, self, r).await,
            877 => crate::clan_handlers::handle_room_invited(&self.mgr, self, r).await,
            886 => crate::clan_handlers::handle_page_chat(&self.mgr, self, r).await,
            888 => crate::clan_handlers::handle_clan_invite(&self.mgr, self).await,
            890 => crate::clan_handlers::handle_clan_invite_accept(&self.mgr, self, r).await,
            892 => crate::clan_handlers::handle_clan_note(&self.mgr, self, r).await,
            916 => crate::clan_handlers::handle_create_clan_condition(&self.mgr, self).await,
            918 => self.send_packet(&err_ack(919, 0)),
            6916 => crate::clan_war_handlers::handle_clan_match_list(&self.mgr, self).await,
            6918 => crate::clan_war_handlers::handle_clan_match_create(&self.mgr, self, r).await,
            6920 => crate::clan_war_handlers::handle_clan_match_join(&self.mgr, self, r).await,
            6922 => crate::clan_war_handlers::handle_clan_match_leave(&self.mgr, self).await,
            6924 => crate::clan_war_handlers::handle_change_operation(&self.mgr, self, r).await,
            6926 => crate::clan_war_handlers::handle_change_max_per(&self.mgr, self, r).await,
            6932 => crate::clan_war_handlers::handle_matchmaking(&self.mgr, self).await,
            6934 => crate::clan_war_handlers::handle_cancel_matchmaking(&self.mgr, self).await,
            1954 => crate::clan_war_handlers::handle_clan_match_context(&self.mgr, self).await,
            1956 => crate::clan_war_handlers::handle_clan_match_result_list(&self.mgr, self, r).await,
            7699 => crate::clan_war_handlers::handle_clan_season(self).await,
            1041 | 1043 => crate::social_handlers::handle_gift_list(&self.mgr, self).await,
            _ => {}
        }
    }

    pub async fn handle_close(self: &Arc<Self>, _destroy: bool) {
        let Some(p) = self.player() else {
            return;
        };
        if let Some(rm) = room_of(Some(&self.mgr), &p) {
            remove_player(Some(&self.mgr), &rm, &p, false, 0);
        }
        let (pid, srv_id, ch_id) = {
            let g = p.lock();
            (g.player_id, g.server_id, g.channel_id)
        };
        if let Some(ch) = self.mgr.get_channel(srv_id, ch_id) {
            ch.remove_player(&p);
        }
        crate::clan_war_handlers::release_clan_match_player(&self.mgr, &p);
        self.mgr.update_clan_online_status(&p, false);
        let removed_cur = {
            if let Some(cur) = self.mgr.sessions.get(&pid) {
                Arc::ptr_eq(cur.value(), self)
            } else {
                false
            }
        };
        if removed_cur {
            self.mgr.sessions.remove(&pid);
            self.mgr.accounts.remove(&pid);
        }
        p.lock().is_online = false;
        self.mgr.db_worker.set_account_online(pid, false);
    }

    async fn handle_user_enter(self: &Arc<Self>, r: &mut Reader<'_>) {
        let Ok(u_len) = r.read_c() else { return };
        let username = r.read_s(u_len as usize).unwrap_or_default();
        let Ok(pid) = r.read_q() else {
            self.send_packet(&user_enter_ack(0x8000_0000));
            self.close(true);
            return;
        };
        if pid <= 0 || self.player().is_some() || self.ticket_player_id.load(Ordering::Acquire) != pid
        {
            self.send_packet(&user_enter_ack(0x8000_0000));
            self.close(true);
            return;
        }
        if self.mgr.entering.insert(pid, ()).is_some() {
            self.send_packet(&user_enter_ack(0x8000_0000));
            self.close(true);
            return;
        }
        struct EnteringGuard<'a> {
            map: &'a DashMap<i64, ()>,
            pid: i64,
        }
        impl Drop for EnteringGuard<'_> {
            fn drop(&mut self) {
                self.map.remove(&self.pid);
            }
        }
        let _guard = EnteringGuard {
            map: &self.mgr.entering,
            pid,
        };

        if self.mgr.kick_player(pid) {
            self.send_packet(&user_enter_ack(0x8000_0000));
            self.close(true);
            return;
        }
        let Some(pool) = self.mgr.db_pool() else {
            self.send_packet(&user_enter_ack(0x8000_0000));
            self.close(true);
            return;
        };

        let now = self.mgr.cfg.now();
        let mut acc = match get_account_db(
            pool,
            "player_id",
            SqlParam::I64(pid),
            31,
            false,
            now.with_timezone(&Utc),
        )
        .await
        {
            Ok(Some(a)) => a,
            _ => {
                self.send_packet(&user_enter_ack(0x8000_0000));
                self.close(true);
                return;
            }
        };
        if (!username.is_empty() && acc.username != username) || acc.status.server_id == 255 {
            self.send_packet(&user_enter_ack(0x8000_0000));
            self.close(true);
            return;
        }

        acc.server_id = self.server_id;
        acc.channel_id = -1;
        acc.room_id = None;
        acc.slot_id = -1;
        acc.session_id = self.session_id;
        acc.is_online = true;

        get_account_infos(pool, &mut acc, 7935).await;
        validate_auth_level(Some(pool), &mut acc).await;
        load_player_inventory(pool, &mut acc).await;
        load_player_missions(pool, Some(&self.mgr.data), &now, &mut acc).await;
        if acc.event.last_quest_finish == 0
            && self.mgr.data.running_quest_event(&now).is_some()
            && !acc.mission.owns_card_set(13)
        {
            if let Some(sl) = acc.mission.find_free_slot() {
                acc.mission.at_mut(sl).card_set_id = 13;
            }
        }
        validate_player_inventory_status(Some(pool), Some(&self.mgr.data), &now, &mut acc).await;
        acc.clan = self.mgr.get_clan(acc.clan_id).await;
        acc.status.server_id = (self.server_id & 0xff) as u8;

        let (_, _, rank_synced) = apply_rank_ups_locked(&self.mgr, &mut acc, &now).await;
        let _ =
            crate::profile_handlers::ensure_owned_title_awards_locked(&self.mgr, &mut acc, &now)
                .await;
        let rank_val = acc.rank;
        let gold_val = acc.gold;
        let rank_up_val = acc.last_rank_up_date as i64;
        let snap = acc.clone();

        let acc_handle = Arc::new(Mutex::new(acc));
        *self.player.lock() = Some(Arc::clone(&acc_handle));
        self.mgr.sessions.insert(pid, Arc::clone(self));
        self.mgr.accounts.insert(pid, Arc::clone(&acc_handle));

        self.mgr.db_worker.set_account_ip_and_online(pid, self.ip.clone());
        self.mgr.update_account_status(&acc_handle);
        if rank_synced {
            self.mgr.db_worker.update_db(
                "accounts",
                "player_id",
                SqlParam::I64(pid),
                vec!["rank", "gold", "last_rank_update"],
                vec![
                    SqlParam::I32(rank_val),
                    SqlParam::I32(gold_val),
                    SqlParam::I64(rank_up_val),
                ],
            );
        }

        self.send_packet(&user_enter_ack(0));
        self.send_packet(&my_info_basic_ack(&snap, &snap.clan));
        self.send_packet(&inv_item_data_ack(&snap));
        self.send_packet(&point_cash_ack(0, snap.cash, snap.gold, snap.tags));
        self.send_packet(&my_info_record_ack(&snap));
        self.send_packet(&get_chara_info_ack(&snap));
        self.send_packet(&change_inventory_ack(&snap));
        let tp = title_info_ack(&snap);
        if !tp.is_empty() {
            self.send_packet(&tp);
        }
        self.send_packet(&medal_info_ack(&snap));
        let qp = quest_get_info_ack(Some(&self.mgr.data), &snap.mission);
        if !qp.is_empty() {
            self.send_packet(&qp);
        }
    }

    fn handle_select_channel(&self, r: &mut Reader<'_>) {
        if r.skip(4).is_err() {
            return;
        }
        let Ok(raw_ch) = r.read_h() else { return };
        let ch_id = (raw_ch as i16) as i32;
        let Some(p) = self.player() else { return };
        let cur_ch = p.lock().channel_id;
        if cur_ch >= 0 {
            return;
        }
        let Some(ch) = self.mgr.get_channel(self.server_id, ch_id) else {
            self.send_packet(&select_channel_ack(0x8000_0000, self.server_id, 0));
            return;
        };
        {
            let pg = p.lock();
            if channel_blocked(&pg, &ch) {
                drop(pg);
                self.send_packet(&select_channel_ack(0x8000_0202, self.server_id, 0));
                return;
            }
        }
        let pid = {
            let mut pg = p.lock();
            pg.server_id = ch.server_id;
            pg.channel_id = ch.id;
            pg.player_id
        };
        ch.add_player(
            PlayerSession {
                session_id: self.session_id,
                player_id: pid,
            },
            &p,
        );
        self.send_packet(&select_channel_ack(0, ch.server_id, ch.id));
        p.lock().status.server_id = (ch.server_id & 0xff) as u8;
        self.mgr.update_account_status(&p);
        p.lock().status.channel_id = (ch.id & 0xff) as u8;
        self.mgr.update_account_status(&p);
    }

    fn handle_channel_list_req(&self) {
        let Some(gs) = self.mgr.servers.read().get(&self.server_id).cloned() else {
            return;
        };
        let chs = self.mgr.channels_for_server(self.server_id);
        let entries: Vec<ChannelEntry> = chs
            .into_iter()
            .map(|ch| ChannelEntry {
                server_id: ch.server_id,
                id: ch.id,
                r#type: ch.channel_type,
                total_players: ch.players_len() as i32,
            })
            .collect();
        let tp = parse_enum(S_CHANNEL_TYPE, &gs.row.server_type).unwrap_or(0);
        let srv_entry = ServerEntry {
            id: gs.row.id,
            state: gs.row.state,
            host: gs.row.host,
            port: gs.row.port,
            r#type: tp,
            max_players: gs.row.max_players,
            last_players: 0,
            channel_players: gs.row.channel_players,
            gateway: gs.row.gateway,
        };
        let pkt = channel_list_ack(&srv_entry, &entries);
        self.send_packet(&pkt);
    }

    async fn handle_game_server_state(&self) {
        let Some(db) = &self.mgr.db else { return };
        let Ok(rows) = db.system_servers().await else {
            return;
        };
        let mut srvs = Vec::with_capacity(rows.len());
        let mut chs = Vec::new();
        for r in rows {
            let tp = parse_enum(S_CHANNEL_TYPE, &r.server_type).unwrap_or(0);
            let r_id = r.id;
            srvs.push(ServerEntry {
                id: r_id,
                state: r.state,
                host: r.host,
                port: r.port,
                r#type: tp,
                max_players: r.max_players,
                last_players: 0,
                channel_players: r.channel_players,
                gateway: r.gateway,
            });
            for ch in self.mgr.channels_for_server(r_id) {
                chs.push(ChannelEntry {
                    server_id: ch.server_id,
                    id: ch.id,
                    r#type: ch.channel_type,
                    total_players: ch.players_len() as i32,
                });
            }
        }
        if let Ok(pkt) = game_server_state_ack(&srvs, &chs) {
            self.send_packet(&pkt);
        }
    }

    fn handle_lobby_enter(&self) {
        let Some(p) = self.player() else { return };
        let now = Utc::now();
        let (pid, srv_id, ch_id, slot_id) = {
            let mut pg = p.lock();
            pg.touch("lobbyEnter", now);
            (pg.player_id, pg.server_id, pg.channel_id, pg.slot_id)
        };
        if ch_id >= 0 {
            if let Some(ch) = self.mgr.get_channel(srv_id, ch_id) {
                ch.add_player(
                    PlayerSession {
                        session_id: self.session_id,
                        player_id: pid,
                    },
                    &p,
                );
            }
        }
        if let Some(rm_arc) = room_of(Some(&self.mgr), &p) {
            let in_battle_load = {
                let rm = rm_arc.lock();
                slot_id >= 0
                    && rm.state >= ROOM_STATE_LOADING
                    && rm
                        .get_slot(slot_id)
                        .map(|s| s.state >= SLOT_STATE_LOAD)
                        .unwrap_or(false)
            };
            if in_battle_load {
                self.send_packet(&lobby_enter_ack(0));
                return;
            }
            remove_player(Some(&self.mgr), &rm_arc, &p, false, 0);
        }
        self.mgr.sync_player_to_friends(&p);
        self.send_packet(&lobby_enter_ack(0));

        let (title_pkt, medal_pkt, mission_pkt) = {
            let pg = p.lock();
            (
                title_info_ack(&pg),
                medal_info_ack(&pg),
                quest_get_info_ack(Some(&self.mgr.data), &pg.mission),
            )
        };
        if !title_pkt.is_empty() {
            self.send_packet(&title_pkt);
        }
        self.send_packet(&medal_pkt);
        if !mission_pkt.is_empty() {
            self.send_packet(&mission_pkt);
        }
    }

    async fn handle_lobby_leave(&self) {
        let Some(p) = self.player() else { return };
        let (srv_id, ch_id, has_room) = {
            let pg = p.lock();
            (pg.server_id, pg.channel_id, pg.room_id.is_some())
        };
        if has_room {
            return;
        }
        let ch = self.mgr.get_channel(srv_id, ch_id);
        let err_code = if ch.map(|c| c.remove_player(&p)).unwrap_or(false) {
            0
        } else {
            0x8000_0000
        };
        self.send_packet(&lobby_leave_ack(err_code));
        if err_code == 0 {
            crate::clan_war_handlers::release_clan_match_player(&self.mgr, &p);
            {
                let mut pg = p.lock();
                pg.last_room_page = 0;
                pg.last_player_page = 0;
                pg.status.channel_id = 255;
            }
            self.mgr.update_account_status(&p);
        } else if let Some(sess) = self.session() {
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                rt.spawn(async move {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    sess.close(true);
                });
            } else {
                sess.close(true);
            }
        }
    }

    fn handle_get_room_list(&self) {
        let Some(p) = self.player() else { return };
        let now = self.mgr.cfg.now();
        let now_utc = now.with_timezone(&Utc);
        let (srv_id, ch_id, is_gm, too_soon) = {
            let pg = p.lock();
            if pg.duration_since("roomList", now_utc) < 1.0 {
                (0, -1, false, true)
            } else {
                (pg.server_id, pg.channel_id, pg.is_gm(), false)
            }
        };
        if too_soon {
            return;
        }
        let Some(ch) = self.mgr.get_channel(srv_id, ch_id) else {
            return;
        };

        let send_saillist = {
            let mut pg = p.lock();
            pg.touch("roomList", now_utc);
            if pg.mission_card_bootstrap < 5 {
                pg.mission_card_bootstrap += 1;
                true
            } else {
                false
            }
        };
        if is_gm {
            self.send_packet(&crate::social_handlers::lobby_chat_ack(
                0, "Server", 5, false, GM_MARK,
            ));
        }
        if send_saillist {
            self.send_packet(&saillist_ack(false, &now));
        }

        ch.remove_empty_rooms(Duration::from_secs(5));
        let rooms = ch.rooms_snapshot();
        let wait = ch.lobby_snapshot();

        let rpages = ((rooms.len() + 9) / 10) as i32;
        let ppages = ((wait.len() + 7) / 8) as i32;

        let (rp, pp) = {
            let mut pg = p.lock();
            if pg.last_room_page >= rpages {
                pg.last_room_page = 0;
            }
            if pg.last_player_page >= ppages {
                pg.last_player_page = 0;
            }
            let rp = pg.last_room_page;
            let pp = pg.last_player_page;
            pg.last_room_page += 1;
            pg.last_player_page += 1;
            (rp, pp)
        };

        let rs = if rp > 0 { rp as usize * 11 } else { 0 };
        let ps = if pp > 0 { pp as usize * 9 } else { 0 };

        let mut r_buf = Vec::new();
        let mut p_buf = Vec::new();
        let mut n_r = 0;
        let mut n_p = 0;
        for rm_arc in rooms.iter().skip(rs) {
            if n_r >= 10 {
                break;
            }
            let mut rm = rm_arc.lock();
            r_buf.extend_from_slice(&room_list_entry(&mut rm));
            n_r += 1;
        }
        for acc_h in wait.iter().skip(ps) {
            if n_p >= 8 {
                break;
            }
            let ag = acc_h.lock();
            p_buf.extend_from_slice(&lobby_player_entry(&ag));
            n_p += 1;
        }
        self.send_packet(&room_list_ack(
            rooms.len(),
            wait.len(),
            rp,
            pp,
            n_r,
            n_p,
            &r_buf,
            &p_buf,
        ));
    }

    fn handle_room_info_add(&self, r: &mut Reader<'_>) {
        let Ok(id) = r.read_signed_d() else { return };
        let Some(p) = self.player() else { return };
        let (srv_id, ch_id) = {
            let pg = p.lock();
            (pg.server_id, pg.channel_id)
        };
        let Some(ch) = self.mgr.get_channel(srv_id, ch_id) else {
            return;
        };
        if let Some(rm_arc) = ch.get_room(id) {
            let mut rm = rm_arc.lock();
            if rm.get_leader().is_some() {
                let pkt = room_info_add_ack(&rm);
                drop(rm);
                self.send_packet(&pkt);
            }
        }
    }

    fn handle_room_info_enter(&self) {
        let Some(p) = self.player() else { return };
        let now = self.mgr.cfg.now().with_timezone(&Utc);
        let (slot_id, too_soon) = {
            let pg = p.lock();
            if pg.duration_since("profileEnter", now) < 1.0 {
                (-1, true)
            } else {
                (pg.slot_id, false)
            }
        };
        if too_soon {
            return;
        }
        if let Some(rm_arc) = room_of(Some(&self.mgr), &p) {
            let mut rm = rm_arc.lock();
            rm.change_slot_state(slot_id, SLOT_STATE_INFO, false);
            crate::room_handlers::stop_count_down_by_slot_locked(&mut rm, slot_id);
            rm.update_slots_info();
        }
        self.send_packet(&room_info_enter_ack());
        p.lock().touch("profileEnter", now);
    }

    fn handle_room_info_leave(&self) {
        let Some(p) = self.player() else { return };
        let now = self.mgr.cfg.now().with_timezone(&Utc);
        let (slot_id, too_soon) = {
            let pg = p.lock();
            if pg.duration_since("profileLeave", now) < 1.0 {
                (-1, true)
            } else {
                (pg.slot_id, false)
            }
        };
        if too_soon {
            return;
        }
        if let Some(rm_arc) = room_of(Some(&self.mgr), &p) {
            let mut rm = rm_arc.lock();
            rm.change_slot_state(slot_id, SLOT_STATE_NORMAL, true);
        }
        self.send_packet(&room_info_leave_ack());
        p.lock().touch("profileLeave", now);
    }

    fn handle_sail_list(&self, r: &mut Reader<'_>) {
        let client_md5 = r.read_s(32).unwrap_or_default();
        let Some(p) = self.player() else { return };
        let ver = self.mgr.shop.snapshot().catalog_version;
        let pkts_to_send: Option<Vec<Vec<u8>>> = {
            let mut pg = p.lock();
            if !pg.loaded_shop || pg.shop_catalog_ver != ver {
                pg.loaded_shop = true;
                pg.shop_catalog_ver = ver;
                Some(
                    full_catalog(&self.mgr.shop, &pg, true)
                        .into_iter()
                        .map(|b| b.to_vec())
                        .collect(),
                )
            } else {
                None
            }
        };
        if let Some(pkts) = pkts_to_send {
            for pkt in pkts {
                self.send_packet(&pkt);
            }
        }
        self.send_packet(&shop_tag_info_ack());
        let changed = self.mgr.shop_dat_md5() != client_md5;
        self.send_packet(&saillist_ack(changed, &self.mgr.cfg.now()));
    }

    async fn handle_change_equip(&self, raw: &[u8]) {
        if raw.len() < 4 {
            return;
        }
        let b = &raw[4..];
        let mut o = 0usize;
        let read_c = |o: &mut usize| -> Option<i32> {
            if *o + 1 > b.len() {
                return None;
            }
            let v = b[*o] as i32;
            *o += 1;
            Some(v)
        };
        let read_h = |o: &mut usize| -> Option<i32> {
            if *o + 2 > b.len() {
                return None;
            }
            let v = u16::from_le_bytes([b[*o], b[*o + 1]]) as i32;
            *o += 2;
            Some(v)
        };
        let read_d = |o: &mut usize| -> Option<i32> {
            if *o + 4 > b.len() {
                return None;
            }
            let v = u32::from_le_bytes([b[*o], b[*o + 1], b[*o + 2], b[*o + 3]]);
            *o += 4;
            if v > i32::MAX as u32 {
                Some(0)
            } else {
                Some(v as i32)
            }
        };

        let Some(emo_n) = read_c(&mut o) else { return };
        if emo_n > 6 {
            return;
        }
        let mut emo = Vec::with_capacity(emo_n as usize);
        for _ in 0..emo_n {
            let Some(v) = read_d(&mut o) else { return };
            if read_d(&mut o).is_none() {
                return;
            }
            emo.push(v);
        }
        let Some(ch6) = read_c(&mut o) else { return };
        let changed6 = ch6 != 0;
        let Some(acc) = read_d(&mut o) else { return };
        if read_d(&mut o).is_none() {
            return;
        }
        let Some(ch_acc) = read_c(&mut o) else { return };
        let changed_acc = ch_acc != 0;

        let Some(dis_n) = read_c(&mut o) else { return };
        if dis_n > 39 {
            return;
        }
        for _ in 0..dis_n {
            if read_d(&mut o).is_none() {
                return;
            }
        }
        if read_h(&mut o).is_none() {
            return;
        }
        let Some(en_n) = read_c(&mut o) else { return };
        if en_n > 39 {
            return;
        }
        for _ in 0..en_n {
            if read_d(&mut o).is_none() {
                return;
            }
        }
        if read_h(&mut o).is_none() || read_c(&mut o).is_none() {
            return;
        }

        let mut pairs = [0i32; 18];
        for p_item in &mut pairs {
            let Some(v) = read_d(&mut o) else { return };
            if read_d(&mut o).is_none() {
                return;
            }
            *p_item = v;
        }
        let Some(ch_chr) = read_c(&mut o) else { return };
        let changed_char = ch_chr != 0;

        let Some(it_n) = read_c(&mut o) else { return };
        if it_n > 3 {
            return;
        }
        let mut items3 = Vec::with_capacity(it_n as usize);
        for _ in 0..it_n {
            let Some(v) = read_d(&mut o) else { return };
            if read_d(&mut o).is_none() {
                return;
            }
            items3.push(v);
        }
        let Some(ch_it) = read_c(&mut o) else { return };
        let changed_items = ch_it != 0;

        let Some(sl_n) = read_c(&mut o) else { return };
        if sl_n > 2 {
            return;
        }
        let mut slots_l = [0i32; 2];
        for i in 0..(sl_n as usize) {
            let Some(v) = read_c(&mut o) else { return };
            slots_l[i] = v;
        }

        let Some(p) = self.player() else { return };
        let mut db_updates: Vec<(Vec<&'static str>, Vec<SqlParam>)> = Vec::new();
        let (pid, slot_id, eq_copy) = {
            let mut pg = p.lock();
            let inv = pg.inventory.clone();
            let chars = pg.character.clone();
            let real_id = |id: i32| -> i32 { inv.get_item(id).map(|it| it.id).unwrap_or(0) };

            if !chars.characters.is_empty() {
                if changed_acc && pg.equipment.accessory_id != acc {
                    let v = real_id(acc);
                    pg.equipment.accessory_id = v;
                    db_updates.push((vec!["accesory_id"], vec![SqlParam::I32(v)]));
                }
                if changed_char {
                    let mut cols: Vec<&'static str> = Vec::new();
                    let mut vals: Vec<SqlParam> = Vec::new();
                    let chara = pairs[8];
                    let cls = chara / 100_000;
                    let side = (chara % 100_000) / 1000;
                    let sp = chara / 1000;
                    if let Some(ch) = chars.get_character(chara) {
                        if cls == 6 && (side == 1 || sp == 632) && slots_l[0] == ch.slot {
                            if pg.equipment.chara_red_id != chara {
                                pg.equipment.chara_red_id = chara;
                                cols.push("chara_red_side");
                                vals.push(SqlParam::I32(chara));
                            }
                        } else if cls == 6
                            && (side == 2 || sp == 664)
                            && slots_l[1] == ch.slot
                            && pg.equipment.chara_blue_id != chara
                        {
                            pg.equipment.chara_blue_id = chara;
                            cols.push("chara_blue_side");
                            vals.push(SqlParam::I32(chara));
                        }
                    }
                    if inv.get_item(pairs[0]).is_some() && pg.equipment.weapon_primary != pairs[0] {
                        pg.equipment.weapon_primary = pairs[0];
                        cols.push("weapon_primary");
                        vals.push(SqlParam::I32(pairs[0]));
                    }
                    if inv.get_item(pairs[1]).is_some()
                        && pg.equipment.weapon_secondary != pairs[1]
                    {
                        pg.equipment.weapon_secondary = pairs[1];
                        cols.push("weapon_secondary");
                        vals.push(SqlParam::I32(pairs[1]));
                    }
                    if inv.get_item(pairs[2]).is_some() && pg.equipment.weapon_melee != pairs[2] {
                        pg.equipment.weapon_melee = pairs[2];
                        cols.push("weapon_melee");
                        vals.push(SqlParam::I32(pairs[2]));
                    }
                    if inv.get_item(pairs[3]).is_some()
                        && pg.equipment.weapon_explosive != pairs[3]
                    {
                        pg.equipment.weapon_explosive = pairs[3];
                        cols.push("weapon_explosive");
                        vals.push(SqlParam::I32(pairs[3]));
                    }
                    if inv.get_item(pairs[4]).is_some() && pg.equipment.weapon_special != pairs[4] {
                        pg.equipment.weapon_special = pairs[4];
                        cols.push("weapon_special");
                        vals.push(SqlParam::I32(pairs[4]));
                    }
                    let p_cols = [
                        "part_head",
                        "part_face",
                        "part_jacket",
                        "part_pocket",
                        "part_glove",
                        "part_belt",
                        "part_holster",
                        "part_skin",
                    ];
                    for i in 0..8 {
                        let v = real_id(pairs[9 + i]);
                        let field = match i {
                            0 => &mut pg.equipment.part_head,
                            1 => &mut pg.equipment.part_face,
                            2 => &mut pg.equipment.part_jacket,
                            3 => &mut pg.equipment.part_pocket,
                            4 => &mut pg.equipment.part_glove,
                            5 => &mut pg.equipment.part_belt,
                            6 => &mut pg.equipment.part_holster,
                            _ => &mut pg.equipment.part_skin,
                        };
                        if *field != v {
                            *field = v;
                            cols.push(p_cols[i]);
                            vals.push(SqlParam::I32(v));
                        }
                    }
                    if pg.equipment.beret_item != pairs[17] {
                        let v = real_id(pairs[17]);
                        pg.equipment.beret_item = v;
                        cols.push("beret_item_part");
                        vals.push(SqlParam::I32(v));
                    }
                    if !cols.is_empty() {
                        db_updates.push((cols, vals));
                    }
                }
                if changed_items {
                    if let Some(&d0) = items3.first() {
                        if d0 != 0 && pg.equipment.dino_item != d0 {
                            let v = real_id(d0);
                            pg.equipment.dino_item = v;
                            db_updates.push((vec!["dino_item_chara"], vec![SqlParam::I32(v)]));
                        }
                    }
                    if let Some(&d1) = items3.get(1) {
                        if pg.equipment.spray_id != d1 {
                            let v = real_id(d1);
                            pg.equipment.spray_id = v;
                            db_updates.push((vec!["spray_id"], vec![SqlParam::I32(v)]));
                        }
                    }
                    if let Some(&d2) = items3.get(2) {
                        if pg.equipment.name_card_id != d2 {
                            let v = real_id(d2);
                            pg.equipment.name_card_id = v;
                            db_updates.push((vec!["namecard_id"], vec![SqlParam::I32(v)]));
                        }
                    }
                }
                if changed6 {
                    let emo_cols = [
                        "emoticon_0",
                        "emoticon_1",
                        "emoticon_2",
                        "emoticon_3",
                        "emoticon_4",
                        "emoticon_5",
                    ];
                    let mut cols = Vec::new();
                    let mut vals = Vec::new();
                    for (i, &col_name) in emo_cols.iter().enumerate() {
                        let raw_v = emo.get(i).copied().unwrap_or(0);
                        let v = if raw_v != 0 { real_id(raw_v) } else { 0 };
                        if pg.equipment.emoticons[i] != v {
                            pg.equipment.emoticons[i] = v;
                            cols.push(col_name);
                            vals.push(SqlParam::I32(v));
                        }
                    }
                    if !cols.is_empty() {
                        db_updates.push((cols, vals));
                    }
                }
                let mut sc_cols = Vec::new();
                let mut sc_vals = Vec::new();
                if let Some(red) = chars.get_character_slot(slots_l[0]) {
                    if red.id != pg.equipment.chara_red_id {
                        let v = real_id(red.id);
                        pg.equipment.chara_red_id = v;
                        sc_cols.push("chara_red_side");
                        sc_vals.push(SqlParam::I32(v));
                    }
                }
                if let Some(blue) = chars.get_character_slot(slots_l[1]) {
                    if blue.id != pg.equipment.chara_blue_id {
                        let v = real_id(blue.id);
                        pg.equipment.chara_blue_id = v;
                        sc_cols.push("chara_blue_side");
                        sc_vals.push(SqlParam::I32(v));
                    }
                }
                if !sc_cols.is_empty() {
                    db_updates.push((sc_cols, sc_vals));
                }
            }
            (pg.player_id, pg.slot_id, pg.equipment.clone())
        };

        if let Some(pool) = self.mgr.db_pool() {
            for (cols, vals) in db_updates {
                if cols.len() == 1 {
                    let v = vals.into_iter().next().unwrap();
                    let _ = update1(
                        pool,
                        "player_equipments",
                        cols[0],
                        v,
                        "owner_id",
                        SqlParam::I64(pid),
                    )
                    .await;
                } else {
                    let _ = update_db(
                        pool,
                        "player_equipments",
                        "owner_id",
                        SqlParam::I64(pid),
                        &cols,
                        &vals,
                    )
                    .await;
                }
            }
        }

        if let Some(rm_arc) = room_of(Some(&self.mgr), &p) {
            let mut rm = rm_arc.lock();
            if let Some(sl) = rm.get_slot_mut(slot_id) {
                sl.equipment = Some(eq_copy);
            }
            rm.update_slots_info();
        }
        self.send_packet(&change_equip_ack());
    }
}

impl SessionHandler for GameSession {
    fn on_packet(&self, sess: &Arc<Session>, opcode: u16, _r: &mut Reader<'_>, raw: &[u8]) {
        self.ensure_session_ref(sess);
        let tx = self.event_tx.lock().clone();
        if let Some(tx) = tx {
            let _ = tx.try_send(SessionEvent::Packet {
                op: opcode,
                raw: raw.to_vec(),
            });
        }
    }

    fn on_text(&self, sess: &Arc<Session>, text: &[u8]) {
        self.ensure_session_ref(sess);
        let tx = self.event_tx.lock().clone();
        if let Some(tx) = tx {
            let _ = tx.try_send(SessionEvent::Text(text.to_vec()));
        } else {
            self.handle_text_msg(text);
        }
    }

    fn on_close(&self, sess: &Arc<Session>, destroy: bool) {
        self.ensure_session_ref(sess);
        let tx = self.event_tx.lock().take();
        if let Some(tx) = tx {
            let _ = tx.try_send(SessionEvent::Close(destroy));
        }
    }

    fn keep_idle(&self, _sess: &Arc<Session>) -> bool {
        let Some(p) = self.player() else {
            return false;
        };
        room_of(Some(&self.mgr), &p).is_some()
    }
}

fn channel_blocked(p: &Account, ch: &Channel) -> bool {
    if p.is_gm() {
        return false;
    }
    match ch.channel_type {
        4 => p.clan_id == 0,
        3 => {
            bc_kd_ratio(Some(p.statistic.by_kind(StatKind::Basic))) > 40
                && bc_kd_ratio(Some(p.statistic.by_kind(StatKind::Season))) > 40
        }
        2 => p.rank >= 4,
        5 => p.rank <= 25,
        -1 => true,
        _ => false,
    }
}

fn lobby_player_entry(a: &Account) -> Vec<u8> {
    let mut w = Writer::new(128);
    w.write_d(a.session_id)
        .write_d(a.clan.logo)
        .write_c(a.clan.effect as u8);
    sync_u(&mut w, &a.clan.name, 34);
    w.write_c(a.get_rank() as u8)
        .write_c(0)
        .write_c(a.nick_color as u8);
    sync_u(&mut w, &a.nickname, 66);
    w.write_c(a.config.nations as u8)
        .write_c(0)
        .write_d(a.equipment.name_card_id as u32)
        .write_c(a.bonus.nick_border_color as u8)
        .write_c(0);
    w.into_bytes()
}

fn room_list_entry(r: &mut Room) -> Vec<u8> {
    let visible = r.get_visible_players() as u8;
    let slot_count = r.get_slot_count() as u8;
    let flag = r.get_flag() as u32;

    let mut w = Writer::new(80);
    w.write_d(r.room_id as u32);
    sync_u(&mut w, &r.name, 46);
    w.write_c(r.map_id as u8)
        .write_c(r.rule as u8)
        .write_c(r.stage as u8)
        .write_c(r.room_type as u8)
        .write_c(r.state as u8)
        .write_c(visible)
        .write_c(slot_count)
        .write_c(r.ping as u8)
        .write_h(r.weapons_flag as u16)
        .write_d(flag)
        .write_h(0)
        .write_b(&r.leader_addr)
        .write_c(0);
    w.into_bytes()
}
