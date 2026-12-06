use crate::meta::{BoxFuture, MetaHooks, SessionSink};
use crate::packets::{
    account_kick_ack, channel_list_ack, disconnection_success_ack, game_server_state_ack,
    login_ack, parse_enum, point_cash_ack, server_message_error_ack, user_leave_ack,
    ChannelEntry, ServerEntry, CHANNEL_TYPE, ERR_DISCONNECT_INVALID_AUTH,
    ERR_LOGIN_ALREADY_LOGIN, ERR_LOGIN_BLOCK_ACCOUNT, ERR_LOGIN_BLOCK_IP,
    ERR_LOGIN_ID_PASS_INCORRECT, ERR_LOGIN_TIMEOUT_2, ERR_SUCCESS, S_CHANNEL_TYPE,
};
use axum::extract::ws::{Message, WebSocket};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use chrono::Utc;
use dashmap::DashMap;
use parking_lot::Mutex;
use pb_config::Config;
use pb_db::{AccountRow, Db};
use pb_proto_pb::cmess::{build_server_frame, write_connect_ack};
use pb_proto_pb::packet::Reader;
use pb_proto_pb::session::{generate_session_keys, SessionCryptoState, CRYPTO0};
use pb_ticket::{mint_enter_ticket, ENTER_TTL_MS};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tracing::{info, warn};

const STATUS_AUTH: u32 = 0xff00_ffff;
const STATUS_NONE: u32 = 0xffff_ffff;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("db error: {0}")]
    Db(String),
    #[error("packet error: {0}")]
    Packet(#[from] crate::packets::AuthPacketError),
}

pub type KickLocalFn = Arc<dyn Fn(i64) -> bool + Send + Sync>;
pub type HostsGameFn = Arc<dyn Fn(i32) -> bool + Send + Sync>;
pub type BotAccountFn = Arc<dyn Fn(&str) -> bool + Send + Sync>;
pub type KickRemoteFn = Arc<dyn Fn(i64, String) -> BoxFuture<'static, bool> + Send + Sync>;

static BASE_RSA_PAIR: OnceLock<(Vec<u8>, Vec<u8>)> = OnceLock::new();

fn session_keys_for(session_id: u32) -> Option<(Vec<u8>, Vec<u8>)> {
    let (base_mod, base_exp) = BASE_RSA_PAIR.get_or_init(|| {
        generate_session_keys(0).expect("RSA-1360 base key generation must succeed")
    });
    let mut modulus = base_mod.clone();
    if modulus.len() >= 4 {
        let prefix = (session_id as i32).wrapping_add(CRYPTO0) as u32;
        modulus[0..4].copy_from_slice(&prefix.to_le_bytes());
    }
    Some((modulus, base_exp.clone()))
}

enum OutFrame {
    Binary(Vec<u8>),
    Text(String),
    Close(bool),
}

pub struct AuthSession {
    pub session_id: u32,
    pub ip: String,
    out_tx: mpsc::Sender<OutFrame>,
    closed: AtomicBool,
    destroy_flag: AtomicBool,
}

impl AuthSession {
    fn new(session_id: u32, ip: String, out_tx: mpsc::Sender<OutFrame>) -> Self {
        Self {
            session_id,
            ip,
            out_tx,
            closed: AtomicBool::new(false),
            destroy_flag: AtomicBool::new(true),
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }
}

impl SessionSink for AuthSession {
    fn session_id(&self) -> u32 {
        self.session_id
    }

    fn ip(&self) -> &str {
        &self.ip
    }

    fn send(&self, payload: &[u8]) {
        if self.is_closed() || payload.is_empty() {
            return;
        }
        let wire = build_server_frame(payload);
        let _ = self.out_tx.try_send(OutFrame::Binary(wire));
    }

    fn send_text_json(&self, value: &serde_json::Value) {
        if self.is_closed() {
            return;
        }
        if let Ok(txt) = serde_json::to_string(value) {
            let _ = self.out_tx.try_send(OutFrame::Text(txt));
        }
    }

    fn close(&self, destroy: bool) {
        self.destroy_flag.store(destroy, Ordering::Release);
        if !self.closed.swap(true, Ordering::AcqRel) {
            let _ = self.out_tx.try_send(OutFrame::Close(destroy));
        }
    }
}

struct AuthState {
    sess: Arc<AuthSession>,
    player: Mutex<Option<AccountRow>>,
    last_channel_list: Mutex<Instant>,
    bot_login: bool,
}

pub struct AuthServer {
    cfg: Arc<Config>,
    db: Arc<Db>,
    ticket_secret: Vec<u8>,
    kick_local: Mutex<Option<KickLocalFn>>,
    hosts_game: Mutex<Option<HostsGameFn>>,
    is_bot_account: Mutex<Option<BotAccountFn>>,
    kick_remote: Mutex<Option<KickRemoteFn>>,
    meta: Mutex<Option<Arc<dyn MetaHooks>>>,
    sessions: DashMap<u32, Arc<AuthState>>,
    last_conn_by_ip: Mutex<HashMap<String, Instant>>,
    last_login_by_ip: Mutex<HashMap<String, Instant>>,
    servers: Mutex<Vec<ServerEntry>>,
    channels: Mutex<Vec<ChannelEntry>>,
    last_reload: Mutex<Option<Instant>>,
}

impl AuthServer {
    pub fn new(cfg: Arc<Config>, db: Arc<Db>, ticket_secret: Vec<u8>) -> Self {
        Self {
            cfg,
            db,
            ticket_secret,
            kick_local: Mutex::new(None),
            hosts_game: Mutex::new(None),
            is_bot_account: Mutex::new(None),
            kick_remote: Mutex::new(None),
            meta: Mutex::new(None),
            sessions: DashMap::new(),
            last_conn_by_ip: Mutex::new(HashMap::new()),
            last_login_by_ip: Mutex::new(HashMap::new()),
            servers: Mutex::new(Vec::new()),
            channels: Mutex::new(Vec::new()),
            last_reload: Mutex::new(None),
        }
    }

    pub fn set_game_hooks(
        &self,
        kick_local: Option<KickLocalFn>,
        hosts_game: Option<HostsGameFn>,
        meta: Option<Arc<dyn MetaHooks>>,
    ) {
        *self.kick_local.lock() = kick_local;
        *self.hosts_game.lock() = hosts_game;
        *self.meta.lock() = meta;
    }

    pub fn set_bot_accounts(&self, allow: Option<BotAccountFn>) {
        *self.is_bot_account.lock() = allow;
    }

    pub fn set_kick_remote(&self, kick_remote: Option<KickRemoteFn>) {
        *self.kick_remote.lock() = kick_remote;
    }

    pub async fn load_server_data(&self) -> Result<(), AuthError> {
        let srvs = self
            .db
            .system_servers()
            .await
            .map_err(|e| AuthError::Db(e.to_string()))?;
        let chs = self
            .db
            .system_channels()
            .await
            .map_err(|e| AuthError::Db(e.to_string()))?;

        let mut entries = Vec::with_capacity(srvs.len());
        for r in srvs {
            let host = if self.cfg.advertise_host.is_empty() {
                r.host.clone()
            } else {
                self.cfg.advertise_host.clone()
            };
            let typ = parse_enum(S_CHANNEL_TYPE, &r.server_type)?;
            entries.push(ServerEntry {
                id: r.id,
                state: r.state,
                host,
                port: r.port,
                r#type: typ,
                max_players: r.max_players,
                last_players: 0,
                channel_players: r.channel_players,
                gateway: r.gateway,
            });
        }
        let mut ch_entries = Vec::with_capacity(chs.len());
        for c in chs {
            let typ = parse_enum(CHANNEL_TYPE, &c.channel_type)?;
            ch_entries.push(ChannelEntry {
                server_id: c.server_id,
                id: c.id,
                r#type: typ,
                total_players: 0,
            });
        }

        *self.servers.lock() = entries;
        *self.channels.lock() = ch_entries;
        Ok(())
    }

    async fn reload_server_data_throttled(&self) {
        let due = {
            let mut guard = self.last_reload.lock();
            let should = guard.is_none_or(|t| t.elapsed() >= Duration::from_secs(1));
            if should {
                *guard = Some(Instant::now());
            }
            should
        };
        if due {
            if let Err(e) = self.load_server_data().await {
                warn!("[auth-rs] server list reload failed: {}", e);
            }
        }
    }

    pub async fn start(self: &Arc<Self>) -> Result<(), AuthError> {
        self.load_server_data().await?;
        if let Ok(reset) = self.db.reset_stale_online().await {
            if reset > 0 {
                info!("[auth-rs] reset {} stale online=true account(s)", reset);
            }
        }
        let srv_count = self.servers.lock().len();
        let ch_count = self.channels.lock().len();
        if self.cfg.no_tcp {
            info!(
                "[auth-rs] WS /tcp only (PB_NO_TCP, {} servers, {} channels, features 0x{:x})",
                srv_count,
                ch_count,
                self.features()
            );
            return Ok(());
        }
        let addr = format!("{}:{}", self.cfg.auth_host, self.cfg.auth_port);
        let listener = TcpListener::bind(&addr).await?;
        info!(
            "[auth-rs] TCP listening on {} ({} servers, {} channels)",
            addr, srv_count, ch_count
        );
        let srv = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let s = Arc::clone(&srv);
                        tokio::spawn(async move {
                            s.accept_tcp(stream).await;
                        });
                    }
                    Err(e) => {
                        warn!("[auth-rs] TCP accept error: {}", e);
                        break;
                    }
                }
            }
        });
        Ok(())
    }

    fn features(&self) -> u32 {
        let mut f: u32 = 0x87fd_776e;
        let sv = &self.cfg.server;
        if !sv.enable_clan {
            f -= 0x1000;
        }
        if !sv.enable_ticket {
            f -= 0x4000;
        }
        if !sv.enable_tags {
            f -= 0x0400_0000;
        }
        if !sv.enable_playtime || !self.running_playtime_event() {
            f -= 0x100;
        }
        f
    }

    fn running_playtime_event(&self) -> bool {
        let now_num: i32 = Utc::now().format("%y%m%d%H%M").to_string().parse().unwrap_or(0);
        self.cfg
            .playtime_events
            .iter()
            .any(|e| e.begin <= now_num && now_num <= e.ended)
    }

    fn alloc_session(
        &self,
        ip: String,
        bot_login: bool,
    ) -> Option<(u32, Arc<AuthState>, mpsc::Receiver<OutFrame>)> {
        if self.cfg.throttle_seconds > 0 && ip != "::1" && !ip.starts_with("127.") {
            let mut by_ip = self.last_conn_by_ip.lock();
            if let Some(prev) = by_ip.get(&ip) {
                if prev.elapsed().as_secs_f64() < self.cfg.throttle_seconds as f64 {
                    return None;
                }
            }
            by_ip.insert(ip.clone(), Instant::now());
        }

        for id in 1..100_000u32 {
            if !self.sessions.contains_key(&id) {
                let (tx, rx) = mpsc::channel(128);
                let sess = Arc::new(AuthSession::new(id, ip, tx));
                let state = Arc::new(AuthState {
                    sess,
                    player: Mutex::new(None),
                    last_channel_list: Mutex::new(
                        Instant::now()
                            .checked_sub(Duration::from_secs(5))
                            .unwrap_or_else(Instant::now),
                    ),
                    bot_login,
                });
                self.sessions.insert(id, Arc::clone(&state));
                return Some((id, state, rx));
            }
        }
        None
    }

    pub async fn accept_web_socket(self: &Arc<Self>, ws: WebSocket, ip: String) {
        self.accept_ws_inner(ws, ip, false).await;
    }

    pub async fn accept_bot_web_socket(self: &Arc<Self>, ws: WebSocket, ip: String) {
        self.accept_ws_inner(ws, ip, true).await;
    }

    async fn accept_ws_inner(self: &Arc<Self>, mut ws: WebSocket, ip: String, bot_login: bool) {
        let Some((id, st, mut rx)) = self.alloc_session(ip, bot_login) else {
            let _ = ws.send(Message::Close(None)).await;
            return;
        };
        let Some((modulus, exponent)) = session_keys_for(id) else {
            self.finish_session(&st, true).await;
            return;
        };
        let seed = {
            let sid = id as i32;
            let span = (0x7fff - sid).max(1);
            sid + rand::thread_rng().gen_range(0..span)
        };
        let now_ms = Utc::now().timestamp_millis();
        let mut crypto = SessionCryptoState::new(
            id,
            seed,
            &modulus,
            self.cfg.pkt_burst,
            self.cfg.pkt_per_sec,
            now_ms,
        );
        let ack = build_server_frame(&write_connect_ack(id, seed, &modulus, &exponent));
        if ws.send(Message::Binary(ack.into())).await.is_err() {
            self.finish_session(&st, true).await;
            return;
        }

        let mut last_activity_ms = now_ms;
        let mut last_input_ms = now_ms;
        let first_deadline = tokio::time::sleep(Duration::from_secs(10));
        tokio::pin!(first_deadline);
        let mut idle_tick = tokio::time::interval(Duration::from_secs(10));

        loop {
            tokio::select! {
                _ = &mut first_deadline, if crypto.first_pkt_id == 0 => {
                    st.sess.close(true);
                    break;
                }
                _ = idle_tick.tick() => {
                    let cur_ms = Utc::now().timestamp_millis();
                    if self.cfg.idle_kick_min > 0 && cur_ms - last_input_ms >= (self.cfg.idle_kick_min as i64) * 60_000 {
                        st.sess.close(true);
                        break;
                    }
                    if cur_ms - last_activity_ms >= 600_000 {
                        st.sess.close(true);
                        break;
                    }
                }
                out = rx.recv() => {
                    match out {
                        Some(OutFrame::Binary(bytes)) => {
                            if ws.send(Message::Binary(bytes.into())).await.is_err() {
                                break;
                            }
                        }
                        Some(OutFrame::Text(txt)) => {
                            if ws.send(Message::Text(txt.into())).await.is_err() {
                                break;
                            }
                        }
                        Some(OutFrame::Close(_)) | None => {
                            let _ = ws.send(Message::Close(None)).await;
                            break;
                        }
                    }
                }
                incoming = ws.recv() => {
                    match incoming {
                        Some(Ok(Message::Text(txt))) => {
                            if let Some(pong) = handle_fast_text_ping(txt.as_str()) {
                                last_activity_ms = Utc::now().timestamp_millis();
                                if ws.send(Message::Text(pong.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                        Some(Ok(Message::Binary(chunk))) => {
                            let cur_ms = Utc::now().timestamp_millis();
                            match crypto.decrypt_chunk(&chunk, cur_ms, Some(&[1281, 2309])) {
                                Ok(packets) => {
                                    for (opcode, plain) in packets {
                                        last_activity_ms = cur_ms;
                                        if opcode != 2309 && opcode != 2587 {
                                            last_input_ms = cur_ms;
                                        }
                                        let mut reader = Reader::new(&plain, 4);
                                        self.on_packet(Arc::clone(&st.sess), &st, opcode, &mut reader, &plain).await;
                                        if st.sess.is_closed() {
                                            break;
                                        }
                                    }
                                    if st.sess.is_closed() {
                                        while let Ok(out) = rx.try_recv() {
                                            match out {
                                                OutFrame::Binary(bytes) => {
                                                    if ws.send(Message::Binary(bytes.into())).await.is_err() {
                                                        break;
                                                    }
                                                }
                                                OutFrame::Text(txt) => {
                                                    if ws.send(Message::Text(txt.into())).await.is_err() {
                                                        break;
                                                    }
                                                }
                                                OutFrame::Close(_) => {
                                                    let _ = ws.send(Message::Close(None)).await;
                                                    break;
                                                }
                                            }
                                        }
                                        break;
                                    }
                                }
                                Err(why) => {
                                    warn!("[auth-rs] session {}: {}", id, why);
                                    st.sess.close(true);
                                    break;
                                }
                            }
                        }
                        Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                        _ => {}
                    }
                }
            }
        }

        let destroy = st.sess.destroy_flag.load(Ordering::Acquire);
        self.finish_session(&st, destroy).await;
    }

    pub async fn accept_tcp(self: &Arc<Self>, mut stream: TcpStream) {
        let ip = stream
            .peer_addr()
            .map(|a| a.ip().to_string())
            .unwrap_or_default()
            .trim_start_matches("::ffff:")
            .to_string();
        let _ = stream.set_nodelay(true);
        let Some((id, st, mut rx)) = self.alloc_session(ip, false) else {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let _ = stream.shutdown().await;
            return;
        };
        let Some((modulus, exponent)) = session_keys_for(id) else {
            self.finish_session(&st, true).await;
            return;
        };
        let seed = {
            let sid = id as i32;
            let span = (0x7fff - sid).max(1);
            sid + rand::thread_rng().gen_range(0..span)
        };
        let now_ms = Utc::now().timestamp_millis();
        let mut crypto = SessionCryptoState::new(
            id,
            seed,
            &modulus,
            self.cfg.pkt_burst,
            self.cfg.pkt_per_sec,
            now_ms,
        );
        let ack = build_server_frame(&write_connect_ack(id, seed, &modulus, &exponent));
        if stream.write_all(&ack).await.is_err() {
            self.finish_session(&st, true).await;
            return;
        }

        let mut last_activity_ms = now_ms;
        let mut last_input_ms = now_ms;
        let first_deadline = tokio::time::sleep(Duration::from_secs(10));
        tokio::pin!(first_deadline);
        let mut idle_tick = tokio::time::interval(Duration::from_secs(10));
        let mut buf = [0u8; 8192];

        loop {
            tokio::select! {
                _ = &mut first_deadline, if crypto.first_pkt_id == 0 => {
                    st.sess.close(true);
                    break;
                }
                _ = idle_tick.tick() => {
                    let cur_ms = Utc::now().timestamp_millis();
                    if self.cfg.idle_kick_min > 0 && cur_ms - last_input_ms >= (self.cfg.idle_kick_min as i64) * 60_000 {
                        st.sess.close(true);
                        break;
                    }
                    if cur_ms - last_activity_ms >= 600_000 {
                        st.sess.close(true);
                        break;
                    }
                }
                out = rx.recv() => {
                    match out {
                        Some(OutFrame::Binary(bytes)) => {
                            if stream.write_all(&bytes).await.is_err() {
                                break;
                            }
                        }
                        Some(OutFrame::Text(_)) => {}
                        Some(OutFrame::Close(_)) | None => break,
                    }
                }
                rd = stream.read(&mut buf) => {
                    match rd {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let cur_ms = Utc::now().timestamp_millis();
                            match crypto.decrypt_chunk(&buf[..n], cur_ms, Some(&[1281, 2309])) {
                                Ok(packets) => {
                                    for (opcode, plain) in packets {
                                        last_activity_ms = cur_ms;
                                        if opcode != 2309 && opcode != 2587 {
                                            last_input_ms = cur_ms;
                                        }
                                        let mut reader = Reader::new(&plain, 4);
                                        self.on_packet(Arc::clone(&st.sess), &st, opcode, &mut reader, &plain).await;
                                        if st.sess.is_closed() {
                                            break;
                                        }
                                    }
                                    if st.sess.is_closed() {
                                        while let Ok(out) = rx.try_recv() {
                                            match out {
                                                OutFrame::Binary(bytes) => {
                                                    if stream.write_all(&bytes).await.is_err() {
                                                        break;
                                                    }
                                                }
                                                OutFrame::Text(_) => {}
                                                OutFrame::Close(_) => {
                                                    let _ = stream.shutdown().await;
                                                    break;
                                                }
                                            }
                                        }
                                        break;
                                    }
                                }
                                Err(why) => {
                                    warn!("[auth-rs] tcp session {}: {}", id, why);
                                    st.sess.close(true);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        let destroy = st.sess.destroy_flag.load(Ordering::Acquire);
        self.finish_session(&st, destroy).await;
    }

    async fn finish_session(&self, st: &AuthState, destroy: bool) {
        self.sessions.remove(&st.sess.session_id);
        let player = st.player.lock().take();
        if let Some(meta) = self.meta.lock().clone() {
            meta.on_session_close(st.sess.session_id);
        }
        if destroy {
            if let Some(p) = player {
                if p.online {
                    let _ = self.db.set_account_online(p.player_id, false).await;
                    info!(
                        "[auth-rs] Account User: {}, Player UID: {}, Disconnected",
                        p.username, p.player_id
                    );
                }
                if p.status != STATUS_NONE {
                    let _ = self
                        .db
                        .set_account_status(p.player_id, STATUS_NONE as i64)
                        .await;
                }
            }
        }
    }

    async fn kick_game_anywhere(&self, pid: i64, srv_id: i32) -> bool {
        if let Some(kl) = self.kick_local.lock().clone() {
            if kl(pid) {
                return true;
            }
        }
        if let Some(hg) = self.hosts_game.lock().clone() {
            if hg(srv_id) {
                return false;
            }
        }
        let gw = {
            let srvs = self.servers.lock();
            srvs.iter()
                .find(|sv| sv.id == srv_id)
                .map(|sv| sv.gateway.clone())
                .unwrap_or_default()
        };
        if gw.is_empty() {
            return false;
        }
        let kick_remote = self.kick_remote.lock().clone();
        if let Some(cb) = kick_remote {
            return cb(pid, gw).await;
        }
        false
    }

    async fn handle_login(
        &self,
        sess: Arc<AuthSession>,
        st: &AuthState,
        req: LoginReq,
    ) {
        if !st.bot_login {
            let too_fast = {
                let mut map = self.last_login_by_ip.lock();
                let fast = map
                    .get(&sess.ip)
                    .is_some_and(|prev| prev.elapsed() < Duration::from_secs(1));
                map.insert(sess.ip.clone(), Instant::now());
                fast
            };
            if too_fast {
                sess.close(false);
                return;
            }
        }

        let player_res = self.db.account_by_token(&req.token).await;
        let player_opt = player_res.ok().flatten();
        let bot_disallowed = st.bot_login
            && player_opt.as_ref().is_some_and(|p| {
                let guard = self.is_bot_account.lock();
                !guard.as_ref().is_some_and(|f| f(&p.username))
            });

        let Some(mut player) = player_opt.filter(|_| !bot_disallowed) else {
            sess.send(&login_ack(
                ERR_LOGIN_ID_PASS_INCORRECT,
                0,
                self.features(),
                0,
                "",
                false,
            ));
            sess.close(false);
            return;
        };

        *st.last_channel_list.lock() = Instant::now()
            .checked_sub(Duration::from_secs(5))
            .unwrap_or_else(Instant::now);

        let sv = &self.cfg.server;
        let mac_non_zero = req.mac.iter().any(|&b| b != 0);
        let min_user = (self.cfg.min_user_size.min(3)).max(0) as usize;
        let valid = player.username.len() >= min_user
            && player.username.len() <= self.cfg.max_user_size as usize
            && (self.cfg.test_mode || player.password.len() >= self.cfg.min_pass_size as usize)
            && mac_non_zero
            && req.client_version == sv.client_version
            && (!sv.access_ufl || req.user_file_list == sv.user_file_list)
            && req.resolution != "0x0";

        if !valid {
            sess.send(&disconnection_success_ack(ERR_DISCONNECT_INVALID_AUTH));
            warn!(
                "[auth-rs] login validation failed [{}] ver={} res={}",
                player.username, req.client_version, req.resolution
            );
            sess.close(true);
            return;
        }

        let deny = |code: u32, why: &str, p: &AccountRow| {
            sess.send(&login_ack(
                code,
                0,
                self.features(),
                p.player_id,
                &p.username,
                true,
            ));
            warn!("[auth-rs] {} [{}]", why, p.username);
            sess.close(false);
        };

        if let Ok(Some(ban)) = self.db.active_ban_for_player(player.player_id).await {
            if ban.expire > Utc::now() {
                if player.ban_object_id != ban.object_id {
                    player.ban_object_id = ban.object_id;
                    let _ = self
                        .db
                        .set_account_ban_object_id(player.player_id, ban.object_id)
                        .await;
                }
                deny(ERR_LOGIN_BLOCK_ACCOUNT, "account banned", &player);
                return;
            }
        }
        if matches!(self.db.is_banned(&player).await, Ok(true)) {
            deny(ERR_LOGIN_BLOCK_ACCOUNT, "permanently banned", &player);
            return;
        }

        let _ = self
            .db
            .set_account_mac(player.player_id, &mac_string(&req.mac, ":", false))
            .await;

        if let Ok((mac_b, ip_b)) = self
            .db
            .ban_status(&mac_string(&req.mac, "", true), &sess.ip)
            .await
        {
            if mac_b || ip_b {
                let (code, why) = if ip_b {
                    (ERR_LOGIN_BLOCK_IP, "IP blocked")
                } else {
                    (ERR_LOGIN_BLOCK_ACCOUNT, "MAC blocked")
                };
                deny(code, why, &player);
                return;
            }
        }

        let (dev_id, _) = self.db.latest_player_device(player.player_id).await;
        if !dev_id.is_empty() {
            if let Ok((true, why)) = self.db.is_device_banned(&dev_id, &sess.ip).await {
                deny(
                    ERR_LOGIN_BLOCK_ACCOUNT,
                    &format!("device banned: {why}"),
                    &player,
                );
                return;
            }
        }

        let lvl = auth_level(&player);
        let has_access = (lvl > 0 && sv.channel_only_gm) || (lvl >= 0 && !sv.channel_only_gm);
        if !has_access {
            deny(ERR_LOGIN_TIMEOUT_2, "invalid access level", &player);
            return;
        }

        if player.online {
            sess.send(&login_ack(
                ERR_LOGIN_ALREADY_LOGIN,
                0,
                self.features(),
                player.player_id,
                &player.username,
                true,
            ));
            let other = self.sessions.iter().find_map(|entry| {
                let x = entry.value();
                if x.sess.session_id != sess.session_id {
                    let guard = x.player.lock();
                    if guard
                        .as_ref()
                        .is_some_and(|xp| xp.player_id == player.player_id)
                    {
                        return Some(Arc::clone(&x.sess));
                    }
                }
                None
            });
            if let Some(other_sess) = other {
                other_sess.send(&account_kick_ack());
                other_sess.send(&server_message_error_ack(0x8000_1000));
                other_sess.close(true);
            } else {
                let srv = ((player.status >> 16) & 0xff) as i32;
                if srv == 0 || srv == 0xff {
                    let _ = self.db.set_account_online(player.player_id, false).await;
                } else {
                    let _ = self.kick_game_anywhere(player.player_id, srv).await;
                }
            }
            sess.close(false);
            return;
        }

        if player.ban_object_id > 0 {
            if let Ok(Some(exp)) = self.db.account_ban_expire(player.ban_object_id).await {
                if exp > Utc::now() {
                    deny(ERR_LOGIN_BLOCK_ACCOUNT, "account with active ban", &player);
                    return;
                }
            }
        }

        let now_ms = Utc::now().timestamp_millis();
        let enter_tok =
            mint_enter_ticket(&self.ticket_secret, player.player_id, ENTER_TTL_MS, now_ms);
        sess.send_text_json(&serde_json::json!({
            "t": "enterTicket",
            "pid": player.player_id.to_string(),
            "ticket": enter_tok,
        }));
        sess.send(&login_ack(
            ERR_SUCCESS,
            crate::packets::validate_key(player.player_id, sess.session_id, req.hw_spec0),
            self.features(),
            player.player_id,
            &player.username,
            true,
        ));
        sess.send(&point_cash_ack(0, player.cash, player.gold, player.tags));

        if player.clan_id > 0 {
            let meta = self.meta.lock().clone();
            if let Some(m) = meta {
                let sink: Arc<dyn SessionSink> = sess.clone();
                m.on_clan_member_info(sink, player.player_id, player.clan_id)
                    .await;
            }
        }

        player.status = STATUS_AUTH;
        player.online = true;
        let pid = player.player_id;
        let uname = player.username.clone();
        *st.player.lock() = Some(player);

        let _ = self.db.set_account_status(pid, STATUS_AUTH as i64).await;
        let _ = self.db.set_account_online(pid, true).await;
        info!("[auth-rs] Account User: {}, Player UID: {}, Connected", uname, pid);
    }

    async fn on_packet(
        &self,
        sess: Arc<AuthSession>,
        st: &AuthState,
        opcode: u16,
        r: &mut Reader<'_>,
        raw: &[u8],
    ) {
        match opcode {
            1281 => match read_login_req(r, raw) {
                Ok(req) => self.handle_login(sess, st, req).await,
                Err(_) => sess.close(true),
            },
            1060 => {
                if let Some(p) = st.player.lock().as_ref() {
                    sess.send(&point_cash_ack(0, p.cash, p.gold, p.tags));
                }
            }
            1059 | 2399 => {
                self.reload_server_data_throttled().await;
                let (srv_counts, _) = self.db.online_counts().await.unwrap_or_default();
                let mut srvs = self.servers.lock().clone();
                let chs = self.channels.lock().clone();
                let sess_cnt = self.sessions.len() as i32;
                for sv in &mut srvs {
                    if sv.id == 0 {
                        sv.last_players = sess_cnt;
                    } else {
                        sv.last_players = srv_counts.get(&sv.id).copied().unwrap_or(0);
                    }
                }
                if let Ok(pkt) = game_server_state_ack(&srvs, &chs) {
                    sess.send(&pkt);
                }
            }
            2332 => {
                let Ok(sid) = r.read_signed_d() else {
                    return;
                };
                if sid <= 0 || st.player.lock().is_none() {
                    return;
                }
                if st.last_channel_list.lock().elapsed() < Duration::from_millis(250) {
                    return;
                }
                let (_, ch_counts) = self.db.online_counts().await.unwrap_or_default();
                let found_srv = self.servers.lock().iter().find(|sv| sv.id == sid).cloned();
                let mut list = Vec::new();
                for ch in self.channels.lock().iter() {
                    if ch.server_id == sid {
                        let mut c = *ch;
                        c.total_players = ch_counts
                            .get(&format!("{}:{}", c.server_id, c.id))
                            .copied()
                            .unwrap_or(0);
                        list.push(c);
                    }
                }
                if let Some(srv) = found_srv {
                    if list.len() == 11 {
                        sess.send(&channel_list_ack(&srv, &list));
                    }
                }
                *st.last_channel_list.lock() = Instant::now();
            }
            2328 => {
                sess.send(&user_leave_ack(0));
                sess.close(false);
            }
            2309 => {
                // keep-alive
            }
            2316 => {
                let pid = st.player.lock().as_ref().map(|p| p.player_id);
                let meta = self.meta.lock().clone();
                if let (Some(player_id), Some(m)) = (pid, meta) {
                    let sink: Arc<dyn SessionSink> = sess;
                    m.on_get_user_info(sink, player_id).await;
                }
            }
            2318 => {
                let pid = st.player.lock().as_ref().map(|p| p.player_id);
                let meta = self.meta.lock().clone();
                if let (Some(player_id), Some(m)) = (pid, meta) {
                    let sink: Arc<dyn SessionSink> = sess;
                    m.on_get_inven_info(sink, player_id).await;
                }
            }
            2320 => {
                let pid = st.player.lock().as_ref().map(|p| p.player_id);
                let meta = self.meta.lock().clone();
                if let (Some(player_id), Some(m)) = (pid, meta) {
                    let sink: Arc<dyn SessionSink> = sess;
                    m.on_get_option(sink, player_id).await;
                }
            }
            _ => {
                warn!(
                    "[auth-rs] unhandled opcode {} ({}b) session {}",
                    opcode,
                    raw.len(),
                    sess.session_id
                );
            }
        }
    }
}

#[derive(Deserialize)]
struct PingText {
    t: String,
    t0: serde_json::Value,
}

#[derive(Serialize)]
struct PongText {
    t: &'static str,
    t0: serde_json::Value,
}

fn handle_fast_text_ping(data: &str) -> Option<String> {
    if !data.contains("\"ping\"") {
        return None;
    }
    let msg: PingText = serde_json::from_str(data).ok()?;
    if msg.t != "ping" {
        return None;
    }
    serde_json::to_string(&PongText {
        t: "pong",
        t0: msg.t0,
    })
    .ok()
}

struct LoginReq {
    hw_spec0: u32,
    mac: Vec<u8>,
    resolution: String,
    user_file_list: String,
    client_version: String,
    token: String,
}

fn read_login_req(r: &mut Reader<'_>, raw: &[u8]) -> Result<LoginReq, pb_proto_pb::packet::PacketError> {
    let hw_spec0 = if raw.len() >= 9 {
        u32::from_le_bytes([raw[5], raw[6], raw[7], raw[8]])
    } else {
        0
    };
    r.skip(4)?;
    let mac = r.read_b(6)?;
    r.skip(21)?;
    let w = r.read_h()?;
    let h = r.read_h()?;
    let resolution = format!("{w}x{h}");
    r.skip(10)?;
    let ufl_len = r.read_c()? as usize;
    let user_file_list = r.read_s(ufl_len)?;
    r.skip(16)?;
    let _locale = r.read_c()?;
    let v1 = r.read_c()?;
    let v2 = r.read_c()?;
    let client_version = format!("{v1}.{v2}");
    r.skip(1)?;
    let t_len = r.read_h()? as usize;
    let tb = r.read_b(t_len)?;
    let token = B64.encode(tb);
    Ok(LoginReq {
        hw_spec0,
        mac,
        resolution,
        user_file_list,
        client_version,
        token,
    })
}

fn mac_string(mac: &[u8], sep: &str, upper: bool) -> String {
    let parts: Vec<String> = mac
        .iter()
        .map(|b| {
            if upper {
                format!("{b:02X}")
            } else {
                format!("{b:02x}")
            }
        })
        .collect();
    parts.join(sep)
}

fn auth_level(a: &AccountRow) -> i32 {
    if a.access == -1 {
        return -1;
    }
    if a.access >= 100 {
        return 100;
    }
    if a.access >= 50 {
        return 50;
    }
    if a.rank == 58 {
        return 100;
    }
    if a.rank == 59 {
        return 50;
    }
    0
}
