pub mod rtc;

use axum::{
    extract::{
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
        ConnectInfo, Query, State,
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use bytes::Bytes;
use dashmap::DashMap;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex as PlMutex;
use pb_match_core::{
    EngineOptions, GameSyncOut, MatchConfig, MatchData, MatchEngine, RespawnSyncIn, RoomKey,
    RoomModel, Sink,
};
use pb_proto_matchudp::datagram::read_header;
use pb_ticket::{is_valid_room_key, random_secret, read_signal_ticket, secret_from_env};
use serde::Deserialize;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;
use tokio::sync::{mpsc, Notify};

use crate::rtc::{PeerRtcState, RtcEngine};

const MAX_PAYLOAD_BYTES: usize = 64 * 1024;
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);
const BLOCK_DURATION_MS: i64 = 60_000;
const REL_QUEUE_CAP: usize = 64;
const UNREL_QUEUE_CAP: usize = 8;
const WRITE_WAIT: Duration = Duration::from_secs(5);
const PONG_WAIT: Duration = Duration::from_secs(60);
const PING_PERIOD: Duration = Duration::from_secs(25);

pub type AcCallback = Arc<dyn Fn(i64, &str, i32, &str) + Send + Sync>;

#[derive(Clone, Default)]
pub struct Config {
    pub ticket_secret_raw: String,
    pub web_origins: Vec<String>,
    pub trust_proxy: bool,
    pub udp_addr: String,
    pub public_ip: String,
    pub stun_urls: Vec<String>,
    pub match_config: Option<MatchConfig>,
    pub data: Option<MatchData>,
}

#[derive(Debug, Clone)]
enum OutMsg {
    Text(String),
    Binary(Bytes),
}

pub(crate) struct PeerHandle {
    pub id: String,
    pub room_key: String,
    pub room_id_key: RoomKey,
    pub slot: i32,
    pub rel_tx: mpsc::Sender<OutMsg>,
    pub unrel_tx: mpsc::Sender<Bytes>,
    pub pong_tx: mpsc::Sender<String>,
    pub closed: AtomicBool,
    pub close_notify: Notify,
    pub close_frame: PlMutex<Option<(u16, String)>>,
    pub rtc_active: AtomicBool,
    pub dc_open_mask: AtomicU8,
    pub rtc: PlMutex<PeerRtcState>,
}

impl PeerHandle {
    fn send_rtc(&self, data: &Bytes, reliable: bool) -> bool {
        if !self.rtc_active.load(Ordering::Acquire) {
            return false;
        }
        let channels = self.rtc.lock().channels.clone();
        let Some(ch) = channels else {
            self.rtc_active.store(false, Ordering::Release);
            return false;
        };
        if reliable {
            match ch.rel_tx.try_send(data.clone()) {
                Ok(()) => true,
                Err(_) => {
                    self.rtc_active.store(false, Ordering::Release);
                    false
                }
            }
        } else {
            match ch.unrel_tx.try_send(data.clone()) {
                Ok(()) => true,
                Err(mpsc::error::TrySendError::Full(_)) => true,
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    self.rtc_active.store(false, Ordering::Release);
                    false
                }
            }
        }
    }

    pub(crate) fn enqueue_control(&self, txt: String) {
        if self.closed.load(Ordering::Relaxed) {
            return;
        }
        if self.rel_tx.try_send(OutMsg::Text(txt)).is_err() {
            self.close_with_code(1001, "slow consumer");
        }
    }

    pub(crate) fn enqueue_binary(&self, data: Bytes, reliable: bool) {
        if self.closed.load(Ordering::Relaxed) {
            return;
        }
        if self.send_rtc(&data, reliable) {
            return;
        }
        if reliable {
            if self.rel_tx.try_send(OutMsg::Binary(data)).is_err() {
                self.close_with_code(1001, "slow consumer");
            }
            return;
        }
        // Drop stale unreliable state frame instead of stalling or evicting reliable events.
        let _ = self.unrel_tx.try_send(data);
    }

    pub(crate) fn close_with_code(&self, code: u16, reason: &str) {
        if self
            .closed
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            self.rtc_active.store(false, Ordering::SeqCst);
            *self.close_frame.lock() = Some((code, reason.to_string()));
            self.close_notify.notify_waiters();
        }
    }
}

struct PeerRegistry {
    peers: DashMap<String, Arc<PeerHandle>>,
    slot_peers: DashMap<String, Arc<PeerHandle>>,
    slot_player_id: DashMap<String, i64>,
    room_leader: DashMap<String, i32>,
    blocked: DashMap<String, i64>,
    warn_last: DashMap<String, i64>,
    ac_callback: PlMutex<Option<AcCallback>>,
}

impl PeerRegistry {
    fn new() -> Self {
        Self {
            peers: DashMap::new(),
            slot_peers: DashMap::new(),
            slot_player_id: DashMap::new(),
            room_leader: DashMap::new(),
            blocked: DashMap::new(),
            warn_last: DashMap::new(),
            ac_callback: PlMutex::new(None),
        }
    }

    fn is_blocked(&self, key: &str, slot: i32, now_ms: i64) -> bool {
        let sk = format!("{key}/{slot}");
        let mut remove = false;
        let blocked = if let Some(entry) = self.blocked.get(&sk) {
            if *entry.value() > now_ms {
                true
            } else {
                remove = true;
                false
            }
        } else {
            false
        };
        if remove {
            self.blocked.remove_if(&sk, |_, until| *until <= now_ms);
        }
        blocked
    }
}

struct RegistrySink {
    reg: Arc<PeerRegistry>,
}

impl Sink for RegistrySink {
    fn send(&self, peer: &str, data: &[u8], reliable: bool) {
        let handle = self.reg.peers.get(peer).map(|p| p.value().clone());
        if let Some(p) = handle {
            if !p.closed.load(Ordering::Relaxed) {
                p.enqueue_binary(Bytes::copy_from_slice(data), reliable);
            }
        }
    }

    fn game(&self, m: GameSyncOut) {
        if m.msg_type != "sabotage" {
            return;
        }
        let key = room_key_string(m.room.unique_room_id, m.room.room_seed);
        let leader = self.reg.room_leader.get(&key).map(|v| *v.value());
        let Some(leader_slot) = leader.filter(|&ls| ls >= 0) else {
            return;
        };
        let sk = format!("{key}/{leader_slot}");
        let handle = self.reg.slot_peers.get(&sk).map(|p| p.value().clone());
        if let Some(p) = handle {
            if !p.closed.load(Ordering::Relaxed) {
                if let Ok(txt) = serde_json::to_string(&serde_json::json!({
                    "t": "gameSync",
                    "msg": m,
                })) {
                    p.enqueue_control(txt);
                }
            }
        }
    }

    fn log(&self, line: &str) {
        tracing::info!("[match-core] {line}");
    }

    fn warn(&self, line: &str) {
        let now = now_ms();
        if self.reg.warn_last.len() > 512 {
            self.reg.warn_last.clear();
        }
        if let Some(last) = self.reg.warn_last.get(line).map(|v| *v.value()) {
            if now - last < 5000 {
                return;
            }
        }
        self.reg.warn_last.insert(line.to_string(), now);
        tracing::warn!("[match-ac] {line}");
    }

    fn kick(&self, peer: &str, reason: &str) {
        let handle = self.reg.peers.get(peer).map(|p| p.value().clone());
        let Some(p) = handle else { return };
        let sk = format!("{}/{}", p.room_key, p.slot);
        self.reg
            .blocked
            .insert(sk.clone(), now_ms() + BLOCK_DURATION_MS);
        let pid = self
            .reg
            .slot_player_id
            .get(&sk)
            .map(|v| *v.value())
            .unwrap_or(0);
        tracing::warn!("[match] kicking {} (pid={pid}): {reason}", p.id);
        let cb = self.reg.ac_callback.lock().clone();
        if let Some(callback) = cb {
            if pid > 0 && reason.contains("anti-cheat") {
                let rk = p.room_key.clone();
                let sl = p.slot;
                let rsn = reason.to_string();
                tokio::spawn(async move {
                    callback(pid, &rk, sl, &rsn);
                });
            }
        }
        p.close_with_code(4003, "KICKED");
    }
}

pub struct MatchServer {
    cfg: Config,
    ticket_secret: Vec<u8>,
    conn_seq: AtomicU64,
    pub(crate) engine: Arc<MatchEngine>,
    last_respawn: DashMap<String, RespawnSyncIn>,
    reg: Arc<PeerRegistry>,
    pub(crate) rtc: Option<Arc<RtcEngine>>,
}

pub fn room_key_string(uid: u32, seed: u32) -> String {
    format!("{uid:x}-{seed:x}")
}

pub fn parse_room_key(s: &str) -> Option<RoomKey> {
    let (a, b) = s.split_once('-')?;
    let uid = u32::from_str_radix(a, 16).ok()?;
    let seed = u32::from_str_radix(b, 16).ok()?;
    Some(RoomKey {
        unique_room_id: uid,
        room_seed: seed,
    })
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl MatchServer {
    pub fn new(cfg: Config) -> Arc<Self> {
        let mut sec = secret_from_env(&cfg.ticket_secret_raw);
        if sec.is_empty() {
            sec = random_secret().to_vec();
        }
        let rtc = match RtcEngine::new(&cfg.udp_addr, &cfg.public_ip) {
            Ok(Some(engine)) => {
                tracing::info!(
                    "[pb-match] WebRTC UDP DataChannel listening on {}",
                    engine.local_addr()
                );
                Some(Arc::new(engine))
            }
            Ok(None) => None,
            Err(e) => {
                tracing::warn!("[pb-match] WebRTC UDP disabled ({e})");
                None
            }
        };
        let reg = Arc::new(PeerRegistry::new());
        let sink: Arc<dyn Sink> = Arc::new(RegistrySink { reg: reg.clone() });
        let engine = Arc::new(MatchEngine::new(
            Some(sink),
            EngineOptions {
                config: cfg.match_config.clone(),
                data: cfg.data.clone().map(Arc::new),
                host_peer: Some(Arc::new(|room: &RoomModel, peer: &str| {
                    room.get_player(room.leader_slot)
                        .is_some_and(|p| p.client == peer)
                })),
                ..Default::default()
            },
        ));
        Arc::new(Self {
            cfg,
            ticket_secret: sec,
            conn_seq: AtomicU64::new(0),
            engine,
            last_respawn: DashMap::new(),
            reg,
            rtc,
        })
    }

    pub fn udp_addr(&self) -> Option<SocketAddr> {
        self.rtc.as_ref().map(|r| r.local_addr())
    }

    pub async fn close(&self) {
        if let Some(rtc) = &self.rtc {
            rtc.close().await;
        }
    }

    pub fn set_ac_callback(&self, cb: AcCallback) {
        *self.reg.ac_callback.lock() = Some(cb);
    }

    pub fn router(self: Arc<Self>) -> Router {
        Router::new()
            .route("/health", get(handle_health))
            .route("/match", get(handle_match_ws))
            .route("/internal/respawn", post(handle_internal_respawn))
            .route("/internal/round", post(handle_internal_round))
            .route("/internal/end", post(handle_internal_end))
            .route("/internal/disconnect", post(handle_internal_disconnect))
            .route("/internal/kick", post(handle_internal_kick))
            .route("/internal/leader", post(handle_internal_leader))
            .with_state(self)
    }

    fn check_origin(&self, origin: &str) -> bool {
        if origin.is_empty() {
            return true;
        }
        if is_dev_origin(origin) {
            return true;
        }
        if self.cfg.web_origins.is_empty() {
            return true;
        }
        self.cfg.web_origins.iter().any(|o| o == origin)
    }

    fn is_trusted_node(&self, headers: &HeaderMap, remote_ip: IpAddr) -> bool {
        if !self.cfg.ticket_secret_raw.is_empty() {
            let got = headers
                .get("X-PB-Node")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            let want = self.cfg.ticket_secret_raw.as_bytes();
            return got.len() == want.len() && got.as_bytes().ct_eq(want).unwrap_u8() == 1;
        }
        if self.cfg.trust_proxy {
            if let Some(xff) = headers.get("X-Forwarded-For").and_then(|v| v.to_str().ok()) {
                if let Some(last) = xff.split(',').rev().map(str::trim).find(|s| !s.is_empty()) {
                    if let Ok(ip) = last.parse::<IpAddr>() {
                        return ip.is_loopback();
                    }
                }
            }
        }
        remote_ip.is_loopback()
    }

    pub fn respawn_sync_direct(&self, mut input: RespawnSyncIn) {
        let key = room_key_string(input.unique_room_id, input.room_seed);
        let sk = format!("{key}/{}", input.slot);
        if let Some(ls) = input.leader_slot {
            self.reg.room_leader.insert(key, ls);
        } else if let Some(ls) = self.reg.room_leader.get(&key).map(|v| *v.value()) {
            input.leader_slot = Some(ls);
        }
        if input.player_id > 0 {
            self.reg.slot_player_id.insert(sk.clone(), input.player_id);
        }
        self.last_respawn.insert(sk, input.clone());
        self.engine.respawn_sync(input);
    }

    pub fn round_sync_direct(
        &self,
        unique_room_id: u32,
        room_seed: u32,
        round: i32,
        team_swap: bool,
    ) {
        self.engine
            .round_sync(unique_room_id, room_seed, round, team_swap);
    }

    pub fn end_room_direct(&self, unique_room_id: u32, room_seed: u32) {
        let key = room_key_string(unique_room_id, room_seed);
        let peer_ids = self.engine.end_room(unique_room_id, room_seed);
        self.reg.room_leader.remove(&key);
        let prefix = format!("{key}/");
        self.reg.blocked.retain(|k, _| !k.starts_with(&prefix));
        self.reg
            .slot_player_id
            .retain(|k, _| !k.starts_with(&prefix));
        self.last_respawn.retain(|k, _| !k.starts_with(&prefix));
        for pid in peer_ids {
            if let Some(p) = self.reg.peers.get(&pid).map(|r| r.value().clone()) {
                p.close_with_code(1001, "ENDBATTLE");
            }
        }
    }

    pub fn disconnect_slot_direct(&self, key: &str, slot: i32) {
        let sk = format!("{key}/{slot}");
        if let Some(peer) = self.reg.slot_peers.get(&sk).map(|r| r.value().clone()) {
            peer.close_with_code(1001, "LEFT");
        }
    }

    pub fn kick_slot_direct(&self, key: &str, slot: i32) {
        let sk = format!("{key}/{slot}");
        self.reg
            .blocked
            .insert(sk.clone(), now_ms() + BLOCK_DURATION_MS);
        if let Some(peer) = self.reg.slot_peers.get(&sk).map(|r| r.value().clone()) {
            peer.close_with_code(4003, "KICKED");
        }
    }

    pub fn set_leader_slot_direct(&self, unique_room_id: u32, room_seed: u32, leader_slot: i32) {
        let key = room_key_string(unique_room_id, room_seed);
        self.reg.room_leader.insert(key, leader_slot);
        self.engine
            .set_leader_slot(unique_room_id, room_seed, leader_slot);
    }
}

fn is_dev_origin(origin: &str) -> bool {
    let rest = if let Some(s) = origin.strip_prefix("http://") {
        s
    } else if let Some(s) = origin.strip_prefix("https://") {
        s
    } else {
        return false;
    };
    !rest.contains('/') && (rest.ends_with(":8000") || rest.ends_with(":8001"))
}

async fn handle_health(State(srv): State<Arc<MatchServer>>) -> Response {
    let rooms = srv.engine.room_count();
    let stats = srv.engine.stats();
    let peers = srv.reg.peers.len();
    let body = serde_json::json!({
        "ok": true,
        "mode": "dedicated",
        "udpEnabled": srv.rtc.is_some(),
        "rooms": rooms,
        "peers": peers,
        "stats": stats,
    });
    (
        StatusCode::OK,
        [("Access-Control-Allow-Origin", "*")],
        Json(body),
    )
        .into_response()
}

#[derive(Deserialize)]
struct MatchQuery {
    #[serde(default)]
    room: String,
    #[serde(default)]
    slot: String,
}

async fn handle_match_ws(
    State(srv): State<Arc<MatchServer>>,
    headers: HeaderMap,
    Query(q): Query<MatchQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let origin = headers
        .get("Origin")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !srv.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "forbidden origin").into_response();
    }
    let Ok(slot) = q.slot.parse::<i32>() else {
        return (StatusCode::BAD_REQUEST, "bad room or slot").into_response();
    };
    if !is_valid_room_key(&q.room) || !(0..=17).contains(&slot) {
        return (StatusCode::BAD_REQUEST, "bad room or slot").into_response();
    }
    let Some(room_id_key) = parse_room_key(&q.room) else {
        return (StatusCode::BAD_REQUEST, "bad room or slot").into_response();
    };
    let room_key = q.room;
    ws.max_message_size(MAX_PAYLOAD_BYTES)
        .max_frame_size(MAX_PAYLOAD_BYTES)
        .on_upgrade(move |socket| run_match_socket(srv, socket, room_key, room_id_key, slot))
}

async fn close_ws_raw(socket: &mut WebSocket, code: u16, reason: &str) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code,
            reason: reason.to_string().into(),
        })))
        .await;
    let _ = socket.close().await;
}

async fn run_match_socket(
    srv: Arc<MatchServer>,
    mut socket: WebSocket,
    room_key: String,
    room_id_key: RoomKey,
    slot: i32,
) {
    #[derive(Deserialize)]
    struct AuthMsg {
        t: String,
        ticket: String,
    }

    let auth_res = tokio::time::timeout(AUTH_TIMEOUT, socket.recv()).await;
    let Ok(Some(Ok(Message::Text(raw_auth)))) = auth_res else {
        close_ws_raw(&mut socket, 4005, "NO_TICKET").await;
        return;
    };
    let Ok(auth_msg) = serde_json::from_str::<AuthMsg>(&raw_auth) else {
        close_ws_raw(&mut socket, 4005, "BAD_TICKET").await;
        return;
    };
    if auth_msg.t != "auth" {
        close_ws_raw(&mut socket, 4005, "BAD_TICKET").await;
        return;
    }
    let Ok(st) = read_signal_ticket(&srv.ticket_secret, &auth_msg.ticket, now_ms()) else {
        close_ws_raw(&mut socket, 4005, "BAD_TICKET").await;
        return;
    };
    if st.key != room_key || st.slot != slot {
        close_ws_raw(&mut socket, 4005, "BAD_TICKET").await;
        return;
    }

    if srv.reg.is_blocked(&room_key, slot, now_ms()) {
        close_ws_raw(&mut socket, 4003, "KICKED").await;
        return;
    }

    let seq = srv.conn_seq.fetch_add(1, Ordering::Relaxed) + 1;
    let peer_id = format!("{room_key}#{slot}#{seq}");
    let sk = format!("{room_key}/{slot}");
    let (rel_tx, mut rel_rx) = mpsc::channel::<OutMsg>(REL_QUEUE_CAP);
    let (unrel_tx, mut unrel_rx) = mpsc::channel::<Bytes>(UNREL_QUEUE_CAP);
    let (pong_tx, mut pong_rx) = mpsc::channel::<String>(4);
    let handle = Arc::new(PeerHandle {
        id: peer_id.clone(),
        room_key: room_key.clone(),
        room_id_key,
        slot,
        rel_tx,
        unrel_tx,
        pong_tx,
        closed: AtomicBool::new(false),
        close_notify: Notify::new(),
        close_frame: PlMutex::new(None),
        rtc_active: AtomicBool::new(false),
        dc_open_mask: AtomicU8::new(0),
        rtc: PlMutex::new(PeerRtcState::default()),
    });

    let replaced = srv.reg.slot_peers.insert(sk.clone(), handle.clone());
    if let Some(ref old_p) = replaced {
        srv.reg.peers.remove(&old_p.id);
    }
    srv.reg.peers.insert(peer_id.clone(), handle.clone());

    if let Some(old_p) = replaced {
        srv.engine.peer_closed(&old_p.id);
        old_p.close_with_code(4001, "replaced");
    }

    if let Some(last) = srv.last_respawn.get(&sk).map(|r| r.value().clone()) {
        srv.engine.respawn_sync(last);
    }

    let mut ready_val = serde_json::json!({
        "t": "ready",
        "mode": "dedicated",
        "slot": slot,
        "rtc": srv.rtc.is_some(),
    });
    if srv.rtc.is_some() && !srv.cfg.stun_urls.is_empty() {
        ready_val["iceServers"] = serde_json::json!([{ "urls": srv.cfg.stun_urls }]);
    }
    handle.enqueue_control(ready_val.to_string());

    let (mut ws_tx, mut ws_rx) = socket.split();
    let writer_handle = handle.clone();
    let writer_task = tokio::spawn(async move {
        let mut ping_ticker = tokio::time::interval(PING_PERIOD);
        ping_ticker.tick().await;
        loop {
            tokio::select! {
                biased;
                _ = writer_handle.close_notify.notified() => {
                    let close_opt = { writer_handle.close_frame.lock().take() };
                    if let Some((code, reason)) = close_opt {
                        let _ = tokio::time::timeout(
                            Duration::from_secs(1),
                            ws_tx.send(Message::Close(Some(CloseFrame {
                                code,
                                reason: reason.into(),
                            }))),
                        ).await;
                    }
                    let _ = ws_tx.close().await;
                    break;
                }
                Some(pong) = pong_rx.recv() => {
                    if tokio::time::timeout(WRITE_WAIT, ws_tx.send(Message::Text(pong.into()))).await.is_err() {
                        break;
                    }
                }
                msg_opt = rel_rx.recv() => {
                    let Some(msg) = msg_opt else { break };
                    match msg {
                        OutMsg::Text(t) => {
                            if tokio::time::timeout(WRITE_WAIT, ws_tx.send(Message::Text(t.into()))).await.is_err() {
                                break;
                            }
                        }
                        OutMsg::Binary(data) => {
                            if tokio::time::timeout(WRITE_WAIT, ws_tx.send(Message::Binary(data))).await.is_err() {
                                break;
                            }
                        }
                    }
                }
                data_opt = unrel_rx.recv() => {
                    let Some(data) = data_opt else { break };
                    if tokio::time::timeout(WRITE_WAIT, ws_tx.send(Message::Binary(data))).await.is_err() {
                        break;
                    }
                }
                _ = ping_ticker.tick() => {
                    if writer_handle.closed.load(Ordering::Relaxed) {
                        break;
                    }
                    if tokio::time::timeout(WRITE_WAIT, ws_tx.send(Message::Ping(Bytes::new()))).await.is_err() {
                        break;
                    }
                }
            }
        }
        writer_handle.closed.store(true, Ordering::SeqCst);
    });

    #[derive(Deserialize)]
    struct TextMsg {
        t: String,
        #[serde(default)]
        t0: f64,
        #[serde(default)]
        sdp: String,
        #[serde(default)]
        candidate: Option<serde_json::Value>,
    }

    while !handle.closed.load(Ordering::Relaxed) {
        tokio::select! {
            biased;
            _ = handle.close_notify.notified() => break,
            recv = tokio::time::timeout(PONG_WAIT, ws_rx.next()) => {
                let Ok(Some(Ok(msg))) = recv else {
                    break;
                };
                match msg {
                    Message::Text(txt) => {
                        if let Ok(tm) = serde_json::from_str::<TextMsg>(&txt) {
                            match tm.t.as_str() {
                                "ping" => {
                                    let pong = format!("{{\"t\":\"pong\",\"t0\":{}}}", tm.t0);
                                    let _ = handle.pong_tx.try_send(pong);
                                }
                                "rtc_offer" => {
                                    if srv.rtc.is_some() && !tm.sdp.is_empty() {
                                        tokio::spawn(rtc::handle_rtc_offer(
                                            srv.clone(),
                                            handle.clone(),
                                            tm.sdp,
                                        ));
                                    }
                                }
                                "rtc_ice" => {
                                    if srv.rtc.is_some() {
                                        if let Some(cand) = tm.candidate {
                                            rtc::handle_rtc_ice(
                                                srv.clone(),
                                                handle.clone(),
                                                cand,
                                            )
                                            .await;
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    Message::Binary(data) => {
                        if data.len() < 22 {
                            continue;
                        }
                        if let Some(h) = read_header(&data) {
                            if h.slot as i32 == slot {
                                srv.engine.receive_in_room(room_id_key, &peer_id, &data);
                            }
                        }
                    }
                    Message::Pong(_) | Message::Ping(_) => {}
                    Message::Close(_) => break,
                }
            }
        }
    }

    handle.closed.store(true, Ordering::SeqCst);
    handle.rtc_active.store(false, Ordering::SeqCst);
    let _ = tokio::time::timeout(Duration::from_millis(200), writer_task).await;
    rtc::close_peer_rtc(handle.clone()).await;

    srv.reg
        .peers
        .remove_if(&peer_id, |_, p| Arc::ptr_eq(p, &handle));
    srv.reg
        .slot_peers
        .remove_if(&sk, |_, p| Arc::ptr_eq(p, &handle));
    srv.engine.peer_closed(&peer_id);
}

fn parse_internal_json<T: serde::de::DeserializeOwned>(
    srv: &MatchServer,
    headers: &HeaderMap,
    ip: IpAddr,
    body: &[u8],
) -> Result<T, Response> {
    if !srv.is_trusted_node(headers, ip) {
        return Err((StatusCode::FORBIDDEN, "forbidden").into_response());
    }
    serde_json::from_slice(body)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid json: {e}")).into_response())
}

async fn handle_internal_respawn(
    State(srv): State<Arc<MatchServer>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: bytes::Bytes,
) -> Response {
    let input: RespawnSyncIn = match parse_internal_json(&srv, &headers, addr.ip(), &body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    srv.respawn_sync_direct(input);
    (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EndReq {
    unique_room_id: u32,
    room_seed: u32,
}

async fn handle_internal_end(
    State(srv): State<Arc<MatchServer>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: bytes::Bytes,
) -> Response {
    let input: EndReq = match parse_internal_json(&srv, &headers, addr.ip(), &body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    srv.end_room_direct(input.unique_room_id, input.room_seed);
    (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response()
}

#[derive(Deserialize)]
struct SlotReq {
    key: String,
    slot: i32,
}

async fn handle_internal_kick(
    State(srv): State<Arc<MatchServer>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: bytes::Bytes,
) -> Response {
    let input: SlotReq = match parse_internal_json(&srv, &headers, addr.ip(), &body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    srv.kick_slot_direct(&input.key, input.slot);
    (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response()
}

async fn handle_internal_disconnect(
    State(srv): State<Arc<MatchServer>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: bytes::Bytes,
) -> Response {
    let input: SlotReq = match parse_internal_json(&srv, &headers, addr.ip(), &body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    srv.disconnect_slot_direct(&input.key, input.slot);
    (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LeaderReq {
    unique_room_id: u32,
    room_seed: u32,
    leader_slot: i32,
}

async fn handle_internal_leader(
    State(srv): State<Arc<MatchServer>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: bytes::Bytes,
) -> Response {
    let input: LeaderReq = match parse_internal_json(&srv, &headers, addr.ip(), &body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    srv.set_leader_slot_direct(input.unique_room_id, input.room_seed, input.leader_slot);
    (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoundReq {
    unique_room_id: u32,
    room_seed: u32,
    round: i32,
    team_swap: bool,
}

async fn handle_internal_round(
    State(srv): State<Arc<MatchServer>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: bytes::Bytes,
) -> Response {
    let input: RoundReq = match parse_internal_json(&srv, &headers, addr.ip(), &body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    srv.round_sync_direct(
        input.unique_room_id,
        input.room_seed,
        input.round,
        input.team_swap,
    );
    (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use futures_util::{SinkExt, StreamExt};
    use pb_match_core::{load_match_data, WeaponsLoadout};
    use pb_proto_matchudp::actions::{
        decode_actions, encode_user_action, ActionOut, HitInfo, PosRot,
    };
    use pb_proto_matchudp::datagram::{
        build_game_data, build_handshake, decode_server_game_data, MatchHeader,
        RoomKey as UdpRoomKey, OP_CONNECT, OP_PVE, OP_REGISTER,
    };
    use pb_ticket::{mint_signal_ticket, SIGNAL_TTL_MS};
    use std::path::PathBuf;
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::Message as TMsg;

    type WsClient = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;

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

    async fn spawn_test_server(srv: Arc<MatchServer>) -> (SocketAddr, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = srv
            .router()
            .into_make_service_with_connect_info::<SocketAddr>();
        let jh = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (addr, jh)
    }

    async fn dial_match_client(ws_base: &str, room_key: &str, slot: i32, tok: &str) -> WsClient {
        let url = format!("{ws_base}/match?room={room_key}&slot={slot}");
        let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
        let auth = serde_json::json!({ "t": "auth", "ticket": tok }).to_string();
        ws.send(TMsg::Text(auth.into())).await.unwrap();
        let msg = ws.next().await.unwrap().unwrap();
        let TMsg::Text(txt) = msg else {
            panic!("expected ready text frame, got {msg:?}");
        };
        let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
        assert_eq!(v["t"], "ready");
        assert_eq!(v["mode"], "dedicated");
        ws
    }

    async fn post_internal(app: &Router, secret: &str, path: &str, body: serde_json::Value) {
        use axum::extract::connect_info::MockConnectInfo;
        let mut req = Request::builder()
            .method("POST")
            .uri(path)
            .header("X-PB-Node", secret)
            .header("Content-Type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        req.extensions_mut()
            .insert(MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 9999))));
        let resp = tower::ServiceExt::oneshot(app.clone(), req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn dedicated_match_e2e() {
        let data = load_test_data();
        let secret_str = "00112233445566778899aabbccddeeff";
        let sec = secret_from_env(secret_str);
        let srv = MatchServer::new(Config {
            ticket_secret_raw: secret_str.to_string(),
            data: Some(data),
            ..Default::default()
        });
        let router = srv.clone().router();
        let (addr, jh) = spawn_test_server(srv.clone()).await;
        let ws_base = format!("ws://{addr}");

        let key = UdpRoomKey {
            unique_room_id: (1 << 20) | 7,
            room_seed: (36 << 20) | (1 << 12) | 4,
        };
        let room_key = room_key_string(key.unique_room_id, key.room_seed);
        let now = now_ms();
        let tok0 = mint_signal_ticket(&sec, &room_key, 0, 1001, SIGNAL_TTL_MS, now);
        let tok1 = mint_signal_ticket(&sec, &room_key, 1, 1002, SIGNAL_TTL_MS, now);

        // Bad ticket must be rejected with close 4005
        let (mut bad_ws, _) =
            tokio_tungstenite::connect_async(format!("{ws_base}/match?room={room_key}&slot=2"))
                .await
                .unwrap();
        bad_ws
            .send(TMsg::Text(r#"{"t":"auth","ticket":"bad.sig"}"#.into()))
            .await
            .unwrap();
        let bad_msg = bad_ws.next().await.unwrap().unwrap();
        match bad_msg {
            TMsg::Close(Some(cf)) => assert_eq!(u16::from(cf.code), 4005),
            other => panic!("expected close 4005, got {other:?}"),
        }

        let mut c0 = dial_match_client(&ws_base, &room_key, 0, &tok0).await;
        let mut c1 = dial_match_client(&ws_base, &room_key, 1, &tok1).await;

        // Ping/pong RTT telemetry frame
        c0.send(TMsg::Text(r#"{"t":"ping","t0":1234.5}"#.into()))
            .await
            .unwrap();
        let pong = c0.next().await.unwrap().unwrap();
        let TMsg::Text(pong_txt) = pong else {
            panic!("expected pong text frame");
        };
        assert!(pong_txt.contains("\"pong\""));

        let a0 = 1001 & 0xff;
        let a1 = 1002 & 0xff;
        let w = WeaponsLoadout {
            primary: 103004,
            secondary: 601002003,
            melee: 702001001,
            ..Default::default()
        };
        post_internal(
            &router,
            secret_str,
            "/internal/respawn",
            serde_json::to_value(RespawnSyncIn {
                unique_room_id: key.unique_room_id,
                room_seed: key.room_seed,
                start_tick: now_ms() - 1000,
                sync_type: 0,
                round: 1,
                slot: 0,
                respawn_count: 1,
                account_id: Some(a0),
                chara_id: Some(602002),
                weapons: Some(w.clone()),
                leader_slot: Some(0),
                ..Default::default()
            })
            .unwrap(),
        )
        .await;
        post_internal(
            &router,
            secret_str,
            "/internal/respawn",
            serde_json::to_value(RespawnSyncIn {
                unique_room_id: key.unique_room_id,
                room_seed: key.room_seed,
                start_tick: now_ms() - 1000,
                sync_type: 0,
                round: 1,
                slot: 1,
                respawn_count: 1,
                account_id: Some(a1),
                chara_id: Some(602002),
                weapons: Some(w),
                leader_slot: Some(0),
                ..Default::default()
            })
            .unwrap(),
        )
        .await;

        // Register 65 -> Connect 66
        c0.send(TMsg::Binary(
            build_handshake(OP_REGISTER, 0, a0 as u8, key, None).into(),
        ))
        .await
        .unwrap();
        c1.send(TMsg::Binary(
            build_handshake(OP_REGISTER, 1, a1 as u8, key, None).into(),
        ))
        .await
        .unwrap();

        for conn in [&mut c0, &mut c1] {
            let msg = conn.next().await.unwrap().unwrap();
            let TMsg::Binary(b) = msg else {
                panic!("expected binary CONNECT");
            };
            assert_eq!(b[0], OP_CONNECT);
        }

        // Client 0 sends movement + hit on slot 1 (damage 33) -> Client 1 receives PVE 4
        let act_bytes = encode_user_action(
            0,
            &ActionOut {
                pos_rot: Some(PosRot {
                    x: 12.5,
                    y: 1.75,
                    z: -30.25,
                    yaw: 1.2,
                    pitch: -0.3,
                    area: 0,
                }),
                hp: Some(100),
                hits: vec![HitInfo {
                    start: [0.0, 1.5, 0.0],
                    end: [1.0, 1.5, 0.0],
                    victim_slot: 1,
                    damage: 33,
                    part: 1,
                    object_type: 1,
                    weapon_id: 103004,
                }],
                ..Default::default()
            },
        );
        let pvp = build_game_data(
            MatchHeader {
                slot: 0,
                time: 1.25,
                respawn: 1,
                account_id: a0 as u8,
                ..Default::default()
            },
            &act_bytes,
            key,
            None,
        );
        c0.send(TMsg::Binary(pvp.into())).await.unwrap();

        let relayed = c1.next().await.unwrap().unwrap();
        let TMsg::Binary(relayed_bytes) = relayed else {
            panic!("expected binary PVE");
        };
        let (h, dec_acts) = decode_server_game_data(&relayed_bytes).unwrap();
        assert_eq!(h.opcode, OP_PVE);
        let acts = decode_actions(&dec_acts);
        assert!(acts.len() >= 2);
        assert_eq!(acts[0].pos_rot.unwrap().x, 12.5);
        let hp1 = acts
            .iter()
            .find(|a| a.slot == 1 && a.hp.is_some() && a.pos_rot.is_none())
            .and_then(|a| a.hp);
        assert_eq!(hp1, Some(67));

        // Internal kick closes slot 1 with 4003
        post_internal(
            &router,
            secret_str,
            "/internal/kick",
            serde_json::json!({"key": room_key, "slot": 1}),
        )
        .await;
        match c1.next().await.unwrap().unwrap() {
            TMsg::Close(Some(cf)) => assert_eq!(u16::from(cf.code), 4003),
            other => panic!("expected close 4003 after kick, got {other:?}"),
        }

        // Internal end closes slot 0 with 1001
        post_internal(
            &router,
            secret_str,
            "/internal/end",
            serde_json::json!({
                "uniqueRoomId": key.unique_room_id,
                "roomSeed": key.room_seed
            }),
        )
        .await;
        match c0.next().await.unwrap().unwrap() {
            TMsg::Close(Some(cf)) => assert_eq!(u16::from(cf.code), 1001),
            other => panic!("expected close 1001 after end, got {other:?}"),
        }

        jh.abort();
    }

    #[tokio::test]
    async fn disconnect_slot_does_not_block_reconnect() {
        let data = load_test_data();
        let secret_str = "00112233445566778899aabbccddeeff";
        let sec = secret_from_env(secret_str);
        let srv = MatchServer::new(Config {
            ticket_secret_raw: secret_str.to_string(),
            data: Some(data),
            ..Default::default()
        });
        let (addr, jh) = spawn_test_server(srv.clone()).await;
        let ws_base = format!("ws://{addr}");
        let key = UdpRoomKey {
            unique_room_id: (1 << 20) | 9,
            room_seed: (36 << 20) | (1 << 12) | 4,
        };
        let room_key = room_key_string(key.unique_room_id, key.room_seed);
        let tok = mint_signal_ticket(&sec, &room_key, 0, 1001, SIGNAL_TTL_MS, now_ms());

        let mut c0 = dial_match_client(&ws_base, &room_key, 0, &tok).await;
        srv.disconnect_slot_direct(&room_key, 0);
        match c0.next().await.unwrap().unwrap() {
            TMsg::Close(Some(cf)) => assert_eq!(u16::from(cf.code), 1001),
            other => panic!("expected close 1001, got {other:?}"),
        }
        let _ = c0.close(None).await;

        let mut c1 = dial_match_client(&ws_base, &room_key, 0, &tok).await;
        let _ = c1.close(None).await;
        jh.abort();
    }

    #[tokio::test]
    async fn end_room_clears_blocked_slots() {
        let data = load_test_data();
        let secret_str = "00112233445566778899aabbccddeeff";
        let sec = secret_from_env(secret_str);
        let srv = MatchServer::new(Config {
            ticket_secret_raw: secret_str.to_string(),
            data: Some(data),
            ..Default::default()
        });
        let (addr, jh) = spawn_test_server(srv.clone()).await;
        let ws_base = format!("ws://{addr}");
        let key = UdpRoomKey {
            unique_room_id: (1 << 20) | 10,
            room_seed: (36 << 20) | (1 << 12) | 4,
        };
        let room_key = room_key_string(key.unique_room_id, key.room_seed);
        let tok = mint_signal_ticket(&sec, &room_key, 0, 1001, SIGNAL_TTL_MS, now_ms());

        srv.kick_slot_direct(&room_key, 0);
        srv.end_room_direct(key.unique_room_id, key.room_seed);

        let mut c0 = dial_match_client(&ws_base, &room_key, 0, &tok).await;
        let _ = c0.close(None).await;
        jh.abort();
    }

    #[tokio::test]
    async fn rtc_engine_binds_udp_mux_and_advertises_ready() {
        let data = load_test_data();
        let secret_str = "00112233445566778899aabbccddeeff";
        let sec = secret_from_env(secret_str);
        let srv = MatchServer::new(Config {
            ticket_secret_raw: secret_str.to_string(),
            udp_addr: "127.0.0.1:0".to_string(),
            stun_urls: vec!["stun:stun.l.google.com:19302".to_string()],
            data: Some(data),
            ..Default::default()
        });
        assert!(srv.udp_addr().is_some());
        let (addr, jh) = spawn_test_server(srv.clone()).await;
        let ws_base = format!("ws://{addr}");
        let key = UdpRoomKey {
            unique_room_id: (1 << 20) | 11,
            room_seed: (36 << 20) | (1 << 12) | 4,
        };
        let room_key = room_key_string(key.unique_room_id, key.room_seed);
        let tok = mint_signal_ticket(&sec, &room_key, 0, 1001, SIGNAL_TTL_MS, now_ms());

        let url = format!("{ws_base}/match?room={room_key}&slot=0");
        let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
        let auth = serde_json::json!({ "t": "auth", "ticket": tok }).to_string();
        ws.send(TMsg::Text(auth.into())).await.unwrap();
        let msg = ws.next().await.unwrap().unwrap();
        let TMsg::Text(txt) = msg else {
            panic!("expected ready text frame");
        };
        let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
        assert_eq!(v["rtc"], true);
        assert!(v["iceServers"].is_array());
        let _ = ws.close(None).await;
        srv.close().await;
        jh.abort();
    }
}
