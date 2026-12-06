use crate::maps::{MapAssets, MapCatalog};
use crate::net::{
    auth_login, BotGameClient, MatchWsLink, ROOM_STATE_READY, WIRE_EMPTY, WIRE_LOAD, WIRE_NORMAL,
    WIRE_READY,
};
use crate::provision::BotProfile;
use crate::sim::{BotActor, RoomMatchSim};
use futures_util::future::join_all;
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};

#[derive(Debug, Clone, Copy)]
struct OwnedRoomSpec {
    name: &'static str,
    map_id: u8,
}

const OWNED_ROOMS: [OwnedRoomSpec; 3] = [
    OwnedRoomSpec {
        name: "Neon Arena | Pro",
        map_id: 4,
    },
    OwnedRoomSpec {
        name: "Redline | Expert",
        map_id: 7,
    },
    OwnedRoomSpec {
        name: "Red Rock | Scrim 8v8",
        map_id: 2,
    },
];

#[derive(Debug, Clone)]
pub struct FleetConfig {
    pub api_url: String,
    pub gw_ws: String,
    pub assets_origin: String,
    pub assets_dir: Option<PathBuf>,
    pub match_data_path: Option<PathBuf>,
    pub staging_dir: PathBuf,
    pub channels: Vec<u16>,
    pub tick_hz: u32,
    pub client_version: (u8, u8),
}

impl FleetConfig {
    pub fn from_env() -> Self {
        let api_url = env_first(&["PB_BOT_API", "PB_FLEET_API"])
            .unwrap_or_else(|| "http://127.0.0.1:8080".to_string());
        let gw_ws = env_first(&["PB_BOT_WS", "PB_FLEET_WS"])
            .unwrap_or_else(|| derive_ws_url(&api_url));
        let assets_origin =
            env_first(&["PB_BOT_ASSETS", "PB_FLEET_ASSETS"]).unwrap_or_else(|| api_url.clone());
        let assets_dir = env_first(&["PB_BOT_ASSETS_DIR", "PB_FLEET_ASSETS_DIR"]).map(PathBuf::from);
        let match_data_path = env_first(&["PB_BOT_MATCH_DATA", "PB_MATCH_DATA"])
            .map(PathBuf::from)
            .or_else(|| {
                let cfg = pb_config::load().ok()?;
                if cfg.match_data_path.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(cfg.match_data_path))
                }
            });
        let staging_dir = env_first(&["PB_BOT_STAGING_DIR", "PB_FLEET_STAGING_DIR"])
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("bot-fleet"));
        let channels = env_first(&["PB_BOT_CHANNELS", "PB_FLEET_CHANNELS"])
            .map(|s| parse_channels(&s))
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| (1..=11).collect());
        let tick_hz = env_first(&["PB_BOT_TICK_HZ", "PB_FLEET_TICK_HZ"])
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|&hz| (10..=120).contains(&hz))
            .unwrap_or(30);
        let client_version = env_first(&["PB_BOT_CLIENT_VERSION", "PB_FLEET_CLIENT_VERSION"])
            .map(|s| parse_client_version(&s))
            .unwrap_or((122, 0));

        Self {
            api_url,
            gw_ws,
            assets_origin,
            assets_dir,
            match_data_path,
            staging_dir,
            channels,
            tick_hz,
            client_version,
        }
    }
}

fn env_first(keys: &[&str]) -> Option<String> {
    for &k in keys {
        if let Ok(v) = std::env::var(k) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub fn derive_ws_url(api_url: &str) -> String {
    let trimmed = api_url.trim().trim_end_matches('/');
    if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if trimmed.starts_with("ws://") || trimmed.starts_with("wss://") {
        trimmed.to_string()
    } else {
        format!("ws://{trimmed}")
    }
}

pub fn parse_channels(raw: &str) -> Vec<u16> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for part in raw.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((a, b)) = p.split_once("..=").or_else(|| p.split_once('-')) {
            if let (Ok(start), Ok(end)) = (a.trim().parse::<u16>(), b.trim().parse::<u16>()) {
                for ch in start..=end {
                    if (1..=11).contains(&ch) && seen.insert(ch) {
                        out.push(ch);
                    }
                }
            }
        } else if let Ok(ch) = p.parse::<u16>() {
            if (1..=11).contains(&ch) && seen.insert(ch) {
                out.push(ch);
            }
        }
    }
    out
}

pub fn parse_client_version(raw: &str) -> (u8, u8) {
    let mut parts = raw.trim().split('.');
    let major = parts.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(122);
    let minor = parts.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
    (major, minor)
}

#[derive(Clone)]
struct BotSession {
    account_name: String,
    name: String,
    player_id: i64,
    game: Arc<BotGameClient>,
    profile: Option<BotProfile>,
}

struct ActiveRoomMeta {
    room_id: i32,
    owned: bool,
    number: u8,
}

#[derive(Default)]
struct ChannelShared {
    pool: HashMap<String, BotSession>,
    busy: HashSet<String>,
    rooms: HashMap<u64, ActiveRoomMeta>,
    next_task_id: u64,
    cooldown: HashMap<i32, Instant>,
    known_bots: HashSet<String>,
    idle_cursor: usize,
}

impl ChannelShared {
    fn pick_idle(&mut self, count: usize) -> Vec<BotSession> {
        let mut avail: Vec<BotSession> = self
            .pool
            .values()
            .filter(|s| {
                !self.busy.contains(&s.account_name)
                    && s.game.conn.is_open()
                    && s.game.state.lock().my_slot < 0
            })
            .cloned()
            .collect();
        avail.sort_by(|a, b| a.account_name.cmp(&b.account_name));
        if avail.is_empty() || count == 0 {
            return Vec::new();
        }
        let n = avail.len();
        let start = self.idle_cursor % n;
        let mut picked = Vec::with_capacity(count.min(n));
        for offset in 0..count.min(n) {
            let sess = avail[(start + offset) % n].clone();
            self.busy.insert(sess.account_name.clone());
            picked.push(sess);
        }
        self.idle_cursor = (self.idle_cursor + picked.len()) % n.max(1);
        picked
    }

    fn online_count(&self) -> usize {
        self.pool
            .values()
            .filter(|s| s.game.conn.is_open())
            .count()
    }

    fn idle_count(&self) -> usize {
        self.pool
            .values()
            .filter(|s| {
                !self.busy.contains(&s.account_name)
                    && s.game.conn.is_open()
                    && s.game.state.lock().my_slot < 0
            })
            .count()
    }

    fn owned_count(&self) -> usize {
        self.rooms.values().filter(|r| r.owned).count()
    }

    fn next_owned_number(&self) -> u8 {
        for n in 1..=3 {
            if !self.rooms.values().any(|r| r.owned && r.number == n) {
                return n;
            }
        }
        1
    }

    fn tracks_room_id(&self, room_id: i32) -> bool {
        self.rooms.values().any(|r| r.room_id == room_id)
    }
}

struct RoomContext {
    cfg: Arc<FleetConfig>,
    catalog: Arc<MapCatalog>,
    shared: Arc<Mutex<ChannelShared>>,
    task_id: u64,
    shutdown_rx: watch::Receiver<bool>,
}

fn log_tag(message: &str, details: serde_json::Value) {
    let line = serde_json::json!({
        "message": message,
        "details": details,
    });
    println!("{line}");
}

pub async fn run_fleet(cfg: FleetConfig) -> Result<(), String> {
    let cfg = Arc::new(cfg);
    let catalog = Arc::new(
        MapCatalog::load(
            &cfg.assets_origin,
            cfg.assets_dir.clone(),
            cfg.match_data_path.as_deref(),
        )
        .await,
    );

    if catalog.slug_for_map_id(4).is_none() {
        return Err("Public bot map catalog missing nstation (map 4)".to_string());
    }

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    log_tag(
        "FLEET_START",
        serde_json::json!({
            "ws": cfg.gw_ws,
            "assets": cfg.assets_origin,
            "stagingDir": cfg.staging_dir.display().to_string(),
            "channels": cfg.channels,
            "tickHz": cfg.tick_hz,
        }),
    );

    let mut handles = Vec::with_capacity(cfg.channels.len());
    for &channel in &cfg.channels {
        let ch_cfg = Arc::clone(&cfg);
        let ch_cat = Arc::clone(&catalog);
        let ch_rx = shutdown_rx.clone();
        handles.push(tokio::spawn(async move {
            serve_channel(ch_cfg, ch_cat, channel, ch_rx).await;
        }));
    }

    wait_for_shutdown_signal().await;
    let _ = shutdown_tx.send(true);
    log_tag("FLEET_STOPPING", serde_json::json!({}));

    let _ = tokio::time::timeout(Duration::from_secs(12), join_all(handles)).await;
    Ok(())
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut sigterm) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = sigterm.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

async fn enter_bot(
    gw_ws: &str,
    account_name: &str,
    profile: &BotProfile,
    channel: u16,
    client_version: (u8, u8),
) -> Result<BotSession, String> {
    if profile.token.is_empty() {
        return Err(format!("{account_name}: empty token"));
    }
    let auth = auth_login(gw_ws, &profile.token, client_version).await?;
    let game = BotGameClient::enter(gw_ws, &auth, channel.saturating_sub(1)).await?;
    let display_name = if profile.nickname.trim().is_empty() {
        account_name.to_string()
    } else {
        profile.nickname.clone()
    };
    Ok(BotSession {
        account_name: account_name.to_string(),
        name: display_name,
        player_id: auth.player_id,
        game,
        profile: Some(profile.clone()),
    })
}

async fn serve_channel(
    cfg: Arc<FleetConfig>,
    catalog: Arc<MapCatalog>,
    channel: u16,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let accounts_path = cfg.staging_dir.join(format!("channel-{channel:02}.json"));
    let shared = Arc::new(Mutex::new(ChannelShared::default()));
    let mut credentials: HashMap<String, BotProfile> = HashMap::new();
    let mut next_login: HashMap<String, Instant> = HashMap::new();
    let mut connecting: HashSet<String> = HashSet::new();
    let (login_tx, mut login_rx) = mpsc::unbounded_channel::<(String, Result<BotSession, String>)>();
    let mut room_handles: HashMap<u64, tokio::task::JoinHandle<()>> = HashMap::new();

    let mut last_count: isize = -1;
    let mut provision_at = Instant::now();
    let mut room_scan_at = Instant::now();

    while !*shutdown_rx.borrow() {
        // Drain completed background logins.
        while let Ok((acct, res)) = login_rx.try_recv() {
            connecting.remove(&acct);
            match res {
                Ok(sess) => {
                    let mut st = shared.lock();
                    st.known_bots.insert(sess.account_name.clone());
                    st.known_bots.insert(sess.name.clone());
                    st.pool.insert(acct, sess);
                }
                Err(err) => {
                    next_login.insert(acct.clone(), Instant::now() + Duration::from_secs(30));
                    log_tag(
                        "LOGIN_RETRY",
                        serde_json::json!({ "channel": channel, "name": acct, "error": err }),
                    );
                }
            }
        }

        // Reap finished room tasks and drop dead idle pool connections.
        room_handles.retain(|_, h| !h.is_finished());
        {
            let mut st = shared.lock();
            let dead: Vec<String> = st
                .pool
                .iter()
                .filter(|(k, s)| !s.game.conn.is_open() && !st.busy.contains(*k))
                .map(|(k, _)| k.clone())
                .collect();
            for k in dead {
                if let Some(s) = st.pool.remove(&k) {
                    s.game.conn.close();
                }
            }
        }

        // Reload channel-XX.json periodically.
        let now = Instant::now();
        if now >= provision_at {
            if let Ok(raw) = tokio::fs::read(&accounts_path).await {
                if let Ok(parsed) = serde_json::from_slice::<HashMap<String, BotProfile>>(&raw) {
                    let mut st = shared.lock();
                    for (name, prof) in &parsed {
                        st.known_bots.insert(name.clone());
                        if !prof.nickname.is_empty() {
                            st.known_bots.insert(prof.nickname.clone());
                        }
                    }
                    credentials = parsed;
                }
            }
            provision_at = now + Duration::from_millis(2500);
        }

        // Maintain up to 6 concurrent logins.
        if connecting.len() < 6 {
            let mut candidates: Vec<(String, BotProfile)> = {
                let st = shared.lock();
                credentials
                    .iter()
                    .filter(|(name, prof)| {
                        !prof.token.is_empty()
                            && !st.pool.contains_key(*name)
                            && !connecting.contains(*name)
                            && now >= next_login.get(*name).copied().unwrap_or(now)
                    })
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            };
            candidates.sort_by(|a, b| a.0.cmp(&b.0));

            for (name, prof) in candidates {
                if connecting.len() >= 6 {
                    break;
                }
                connecting.insert(name.clone());
                let tx = login_tx.clone();
                let ws = cfg.gw_ws.clone();
                let ver = cfg.client_version;
                tokio::spawn(async move {
                    let res = enter_bot(&ws, &name, &prof, channel, ver).await;
                    let _ = tx.send((name, res));
                });
            }
        }

        // Status log when online count changes.
        let (online, busy_count, idle_count, owned_count, room_count, pool_len) = {
            let st = shared.lock();
            (
                st.online_count(),
                st.busy.len(),
                st.idle_count(),
                st.owned_count(),
                st.rooms.len(),
                st.pool.len(),
            )
        };
        if online as isize != last_count {
            last_count = online as isize;
            log_tag(
                "CHANNEL_AI",
                serde_json::json!({
                    "target": credentials.len(),
                    "online": online,
                    "channel": channel,
                    "inAssignedRooms": busy_count,
                }),
            );
        }

        // Launch owned bot showcase rooms when enough idle bots are available.
        let max_owned = if pool_len < 85 { 2 } else { 3 };
        let needed_idle = if owned_count + 1 == max_owned && max_owned == 3 {
            16
        } else {
            5
        };
        if owned_count < max_owned && idle_count >= needed_idle {
            let mut st = shared.lock();
            let picked = st.pick_idle(4);
            if !picked.is_empty() {
                st.next_task_id += 1;
                let task_id = st.next_task_id;
                let number = st.next_owned_number();
                st.rooms.insert(
                    task_id,
                    ActiveRoomMeta {
                        room_id: -1,
                        owned: true,
                        number,
                    },
                );
                drop(st);
                let ctx = RoomContext {
                    cfg: Arc::clone(&cfg),
                    catalog: Arc::clone(&catalog),
                    shared: Arc::clone(&shared),
                    task_id,
                    shutdown_rx: shutdown_rx.clone(),
                };
                room_handles.insert(
                    task_id,
                    tokio::spawn(async move {
                        run_public_room_wrapper(ctx, picked, None, number).await;
                    }),
                );
            }
        }

        // Scan lobby rooms to auto-join human rooms needing bots.
        if now >= room_scan_at && room_count < 7 {
            let scanner = shared.lock().pick_idle(1).into_iter().next();
            if let Some(scanner_sess) = scanner {
                room_scan_at = now + Duration::from_millis(3000);
                let list_res = scanner_sess.game.get_room_list().await;
                let picked_room = list_res.ok().and_then(|rooms| {
                    let st = shared.lock();
                    let now_check = Instant::now();
                    rooms.into_iter().find(|r| {
                        catalog
                            .supports_bot_room(r.map_id as i32, r.room_type, r.stage, r.flag)
                            .is_some()
                            && r.state == ROOM_STATE_READY
                            && (r.flag & 4) == 0
                            && r.players > 0
                            && r.slots > r.players
                            && !OWNED_ROOMS.iter().any(|o| o.name == r.name)
                            && !st.tracks_room_id(r.room_id)
                            && now_check >= st.cooldown.get(&r.room_id).copied().unwrap_or(now_check)
                    })
                });
                if let Some(target) = picked_room {
                    let mut st = shared.lock();
                    st.next_task_id += 1;
                    let task_id = st.next_task_id;
                    let number = st.next_owned_number();
                    st.rooms.insert(
                        task_id,
                        ActiveRoomMeta {
                            room_id: target.room_id,
                            owned: false,
                            number,
                        },
                    );
                    drop(st);
                    let ctx = RoomContext {
                        cfg: Arc::clone(&cfg),
                        catalog: Arc::clone(&catalog),
                        shared: Arc::clone(&shared),
                        task_id,
                        shutdown_rx: shutdown_rx.clone(),
                    };
                    room_handles.insert(
                        task_id,
                        tokio::spawn(async move {
                            run_public_room_wrapper(
                                ctx,
                                vec![scanner_sess],
                                Some(target.room_id),
                                number,
                            )
                            .await;
                        }),
                    );
                } else {
                    shared.lock().busy.remove(&scanner_sess.account_name);
                }
            }
        }

        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(1150)) => {}
        }
    }

    // Wait briefly for room tasks to give up & leave cleanly.
    let handles: Vec<_> = room_handles.into_values().collect();
    let _ = tokio::time::timeout(Duration::from_secs(8), join_all(handles)).await;
    let sessions: Vec<BotSession> = shared.lock().pool.values().cloned().collect();
    for s in sessions {
        s.game.conn.close();
    }
}

async fn run_public_room_wrapper(
    ctx: RoomContext,
    initial_members: Vec<BotSession>,
    join_id: Option<i32>,
    number: u8,
) {
    let tracked_accounts: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(
        initial_members
            .iter()
            .map(|m| m.account_name.clone())
            .collect(),
    ));
    let res = run_public_room(&ctx, initial_members, join_id, number, &tracked_accounts).await;
    let mut st = ctx.shared.lock();
    let meta = st.rooms.remove(&ctx.task_id);
    if let Some(m) = meta {
        if !m.owned && m.room_id >= 0 {
            st.cooldown
                .insert(m.room_id, Instant::now() + Duration::from_secs(8));
        }
        if let Err(err) = res {
            if !*ctx.shutdown_rx.borrow() {
                log_tag(
                    "ROOM_RETRY",
                    serde_json::json!({ "id": m.room_id, "error": err }),
                );
            }
        }
    }
    for acct in tracked_accounts.lock().iter() {
        st.busy.remove(acct);
    }
}

fn is_attached(sess: &BotSession, detached: &HashSet<String>) -> bool {
    !detached.contains(&sess.account_name)
        && sess.game.conn.is_open()
        && sess.game.state.lock().my_slot >= 0
        && !sess.game.state.lock().kicked
}

fn has_human(reference: &BotSession, known_bots: &HashSet<String>) -> bool {
    let st = reference.game.state.lock();
    st.slots.iter().any(|s| {
        !s.nick.is_empty() && !known_bots.contains(&s.nick) && !is_bot_label(&s.nick)
    })
}

fn humans_ready(reference: &BotSession, known_bots: &HashSet<String>) -> bool {
    let st = reference.game.state.lock();
    let any_human = st
        .slots
        .iter()
        .any(|s| !s.nick.is_empty() && !known_bots.contains(&s.nick) && !is_bot_label(&s.nick));
    if !any_human {
        return false;
    }
    st.slots.iter().all(|s| {
        s.nick.is_empty()
            || known_bots.contains(&s.nick)
            || is_bot_label(&s.nick)
            || s.slot >= 16
            || s.state == WIRE_READY
    })
}

fn is_bot_label(nick: &str) -> bool {
    let Some((prefix, _)) = nick.split_once('_') else {
        return nick.ends_with("_AI");
    };
    matches!(prefix, "VOLT" | "ONYX" | "RIFT" | "NOVA" | "FANG") || nick.ends_with("_AI")
}

async fn join_and_ready(
    sess: &BotSession,
    room_id: i32,
    is_owner: bool,
    catalog: &MapCatalog,
) -> Result<(), String> {
    if !is_owner {
        if let Err(err) = sess.game.join_room(room_id).await {
            if err.contains("0x80001004") {
                sess.game.conn.close();
            }
            return Err(err);
        }
        let info = sess
            .game
            .state
            .lock()
            .room
            .clone()
            .ok_or_else(|| "missing room info after join".to_string())?;
        if catalog
            .supports_bot_room(info.map_id as i32, info.room_type, info.stage, info.flag)
            .is_none()
        {
            return Err("Room settings no longer support server bots".to_string());
        }

        // Wait until slot nickname becomes visible.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            {
                let st = sess.game.state.lock();
                if st.started || st.kicked || !sess.game.conn.is_open() {
                    break;
                }
                if let Ok(slot_idx) = usize::try_from(st.my_slot) {
                    if st.slots.get(slot_idx).is_some_and(|s| s.nick == sess.name || !s.nick.is_empty()) {
                        break;
                    }
                }
            }
            if Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        // Rebalance team if manual balance is off and one side has >1 more player.
        let rebalance_to = {
            let st = sess.game.state.lock();
            let balance_type = st.room.as_ref().map_or(1, |r| r.balance_type);
            let my_slot = st.my_slot;
            if balance_type == 0 {
                if let Ok(idx) = usize::try_from(my_slot) {
                    if let Some(slot_info) = st.slots.get(idx) {
                        let mut counts = [0i32; 2];
                        for s in &st.slots {
                            if !s.nick.is_empty() && s.slot < 16 {
                                counts[(s.team as usize).min(1)] += 1;
                            }
                        }
                        let my_t = (slot_info.team as usize).min(1);
                        if counts[my_t] - counts[1 - my_t] > 1 {
                            Some((1 - my_t) as u8)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some(other_team) = rebalance_to {
            if sess.game.change_team(other_team) {
                let wait_until = Instant::now() + Duration::from_millis(1500);
                while Instant::now() < wait_until {
                    let done = {
                        let st = sess.game.state.lock();
                        st.started || st.kicked || (st.my_slot >= 0 && (st.my_slot % 2) as u8 == other_team)
                    };
                    if done {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        }

        // Send READY if sitting in WIRE_NORMAL.
        let need_ready = {
            let st = sess.game.state.lock();
            usize::try_from(st.my_slot)
                .ok()
                .and_then(|idx| st.slots.get(idx))
                .is_some_and(|s| s.state == WIRE_NORMAL)
        };
        if need_ready {
            sess.game.ready();
        }
        let ready_deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < ready_deadline {
            let done = {
                let st = sess.game.state.lock();
                let is_ready = usize::try_from(st.my_slot)
                    .ok()
                    .and_then(|idx| st.slots.get(idx))
                    .is_some_and(|s| s.state == WIRE_READY);
                st.started || st.kicked || is_ready
            };
            if done {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    Ok(())
}

async fn run_public_room(
    ctx: &RoomContext,
    mut members: Vec<BotSession>,
    join_id: Option<i32>,
    number: u8,
    tracked_accounts: &Mutex<Vec<String>>,
) -> Result<(), String> {
    let mut shutdown_rx = ctx.shutdown_rx.clone();
    let owner_acct = if join_id.is_none() {
        members.first().map(|m| m.account_name.clone())
    } else {
        None
    };

    let mut room_id = join_id.unwrap_or(-1);
    let mut detached: HashSet<String> = HashSet::new();
    let mut match_links: HashMap<String, Arc<MatchWsLink>> = HashMap::new();
    let mut detach_tasks: Vec<tokio::task::JoinHandle<()>> = Vec::new();
    let mut ended = false;

    if owner_acct.is_some() {
        let owner = &members[0];
        let spec = OWNED_ROOMS
            .get(number.saturating_sub(1) as usize)
            .copied()
            .unwrap_or(OWNED_ROOMS[0]);
        let created = owner
            .game
            .create_room(spec.name, spec.map_id, 0, 0, 4, 16)
            .await?;
        room_id = created.room_id;
        owner.game.set_balance_count();
        let wait_bal = Instant::now() + Duration::from_secs(5);
        while Instant::now() < wait_bal {
            if owner
                .game
                .state
                .lock()
                .room
                .as_ref()
                .is_some_and(|r| r.balance_type == 1)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    if room_id < 0 {
        return Err("missing room_id".to_string());
    }
    if let Some(meta) = ctx.shared.lock().rooms.get_mut(&ctx.task_id) {
        meta.room_id = room_id;
    }

    // Initial join & ready for initial members.
    for m in &members {
        if members.iter().any(|x| x.game.state.lock().started) {
            break;
        }
        let is_owner = owner_acct.as_deref() == Some(m.account_name.as_str());
        if let Err(err) = join_and_ready(m, room_id, is_owner, &ctx.catalog).await {
            detached.insert(m.account_name.clone());
            if !is_owner {
                let g = Arc::clone(&m.game);
                detach_tasks.push(tokio::spawn(async move {
                    if g.conn.is_open() && g.state.lock().my_slot >= 0 {
                        g.leave_room().await;
                    }
                }));
            } else {
                cleanup_room(members, match_links, detach_tasks, true).await;
                return Err(err);
            }
        }
    }

    let known_snapshot = || ctx.shared.lock().known_bots.clone();
    let attached_indices = |members: &[BotSession], detached: &HashSet<String>| -> Vec<usize> {
        members
            .iter()
            .enumerate()
            .filter(|(_, s)| is_attached(s, detached))
            .map(|(i, _)| i)
            .collect()
    };

    if let Some(first_idx) = attached_indices(&members, &detached).first().copied() {
        let room_name = members[first_idx]
            .game
            .state
            .lock()
            .room
            .as_ref()
            .map(|r| r.name.clone())
            .unwrap_or_default();
        log_tag(
            "PUBLIC_ROOM",
            serde_json::json!({
                "id": room_id,
                "name": room_name,
                "owned": owner_acct.is_some(),
                "bots": attached_indices(&members, &detached).len(),
                "locked": false,
            }),
        );
    }

    // Wait lobby phase: dynamically fill open seats & start when ready.
    let mut full_reported = false;
    let wait_deadline = Instant::now() + Duration::from_secs(7200);
    while Instant::now() < wait_deadline && !*shutdown_rx.borrow() {
        // Detach kicked bots.
        for m in &members {
            if (m.game.state.lock().kicked || !m.game.conn.is_open())
                && !detached.contains(&m.account_name)
            {
                detached.insert(m.account_name.clone());
                let g = Arc::clone(&m.game);
                detach_tasks.push(tokio::spawn(async move {
                    if g.conn.is_open() && g.state.lock().my_slot >= 0 {
                        g.leave_room().await;
                    }
                }));
            }
        }

        if members
            .iter()
            .any(|m| is_attached(m, &detached) && m.game.state.lock().started)
        {
            break;
        }

        let att = attached_indices(&members, &detached);
        let Some(&ref_idx) = att.first() else {
            cleanup_room(members, match_links, detach_tasks, true).await;
            return Ok(());
        };
        if let Some(ref owner_name) = owner_acct {
            if detached.contains(owner_name) {
                cleanup_room(members, match_links, detach_tasks, true).await;
                return Ok(());
            }
        } else if !has_human(&members[ref_idx], &known_snapshot()) {
            cleanup_room(members, match_links, detach_tasks, true).await;
            return Ok(());
        }

        let (room_opt, seats_len, open_seat, team_reds, team_blues) = {
            let st = members[ref_idx].game.state.lock();
            let seats: Vec<_> = st
                .slots
                .iter()
                .filter(|s| s.slot < 16 && !s.nick.is_empty())
                .collect();
            let open = st
                .slots
                .iter()
                .any(|s| s.slot < 16 && s.state == WIRE_EMPTY && s.nick.is_empty());
            let red = seats.iter().filter(|s| s.team == 0).count();
            let blue = seats.iter().filter(|s| s.team == 1).count();
            (st.room.clone(), seats.len(), open, red, blue)
        };
        let Some(info) = room_opt else {
            cleanup_room(members, match_links, detach_tasks, true).await;
            return Ok(());
        };
        if ctx
            .catalog
            .supports_bot_room(info.map_id as i32, info.room_type, info.stage, info.flag)
            .is_none()
        {
            cleanup_room(members, match_links, detach_tasks, true).await;
            return Ok(());
        }

        if open_seat && info.state == ROOM_STATE_READY {
            let next_bot_opt = { ctx.shared.lock().pick_idle(1).into_iter().next() };
            if let Some(next_bot) = next_bot_opt {
                tracked_accounts
                    .lock()
                    .push(next_bot.account_name.clone());
                let res = join_and_ready(&next_bot, room_id, false, &ctx.catalog).await;
                if let Err(err) = res {
                    detached.insert(next_bot.account_name.clone());
                    let g = Arc::clone(&next_bot.game);
                    detach_tasks.push(tokio::spawn(async move {
                        if g.conn.is_open() && g.state.lock().my_slot >= 0 {
                            g.leave_room().await;
                        }
                    }));
                    log_tag(
                        "BOT_SEAT_RETRY",
                        serde_json::json!({ "id": room_id, "error": err }),
                    );
                }
                members.push(next_bot);
                continue;
            }
        }

        if seats_len == 16 && !full_reported {
            full_reported = true;
            log_tag(
                "ROOM_FULL",
                serde_json::json!({
                    "id": room_id,
                    "map": info.map_id,
                    "bots": att.len(),
                    "red": team_reds,
                    "blue": team_blues,
                }),
            );
        }

        // If owned and leader and humans ready -> start match!
        let mut started_now = false;
        if owner_acct.is_some() {
            let owner = &members[0];
            let is_leader = {
                let st = owner.game.state.lock();
                st.my_slot >= 0 && st.my_slot == st.leader_slot
            };
            if is_leader && humans_ready(owner, &known_snapshot()) {
                owner.game.ready();
                let start_wait = Instant::now() + Duration::from_secs(20);
                while Instant::now() < start_wait && !*shutdown_rx.borrow() {
                    if owner.game.state.lock().started || owner.game.state.lock().kicked {
                        started_now = true;
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        }
        if !started_now {
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
            }
        }
    }

    if *shutdown_rx.borrow()
        || !members
            .iter()
            .any(|m| is_attached(m, &detached) && m.game.state.lock().started)
    {
        cleanup_room(members, match_links, detach_tasks, true).await;
        return Ok(());
    }

    // Wait up to 6s for all attached bots to receive START_GAME.
    let start_sync = Instant::now() + Duration::from_secs(6);
    while Instant::now() < start_sync {
        let all_started = members
            .iter()
            .filter(|m| is_attached(m, &detached))
            .all(|m| m.game.state.lock().started);
        if all_started {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    for m in &members {
        if is_attached(m, &detached) && !m.game.state.lock().started {
            detached.insert(m.account_name.clone());
            let g = Arc::clone(&m.game);
            detach_tasks.push(tokio::spawn(async move {
                if g.conn.is_open() && g.state.lock().my_slot >= 0 {
                    g.leave_room().await;
                }
            }));
        }
    }

    let playing: Vec<usize> = members
        .iter()
        .enumerate()
        .filter(|(_, m)| is_attached(m, &detached) && m.game.state.lock().started)
        .map(|(i, _)| i)
        .collect();
    if playing.is_empty() {
        cleanup_room(members, match_links, detach_tasks, true).await;
        return Ok(());
    }

    // Leader (if owned) sends loading_start first, then others.
    let owner_playing_idx = owner_acct
        .as_deref()
        .and_then(|oa| playing.iter().copied().find(|&i| members[i].account_name == oa));
    if let Some(oi) = owner_playing_idx {
        if members[oi].game.loading_start().await.is_err() {
            detached.insert(members[oi].account_name.clone());
        }
    }

    let other_load_futs: Vec<_> = playing
        .iter()
        .copied()
        .filter(|&i| Some(i) != owner_playing_idx)
        .map(|i| {
            let g = Arc::clone(&members[i].game);
            let acct = members[i].account_name.clone();
            async move { (i, acct, g.loading_start().await) }
        })
        .collect();
    for (i, acct, res) in join_all(other_load_futs).await {
        if res.is_err() {
            detached.insert(acct);
            let g = Arc::clone(&members[i].game);
            detach_tasks.push(tokio::spawn(async move {
                if g.conn.is_open() && g.state.lock().my_slot >= 0 {
                    g.leave_room().await;
                }
            }));
        }
    }

    // If unowned, wait until room leader moves past WIRE_LOAD.
    if owner_playing_idx.is_none() {
        let ref_idx_opt = playing
            .iter()
            .copied()
            .find(|&i| !detached.contains(&members[i].account_name));
        if let Some(ri) = ref_idx_opt {
            let load_wait = Instant::now() + Duration::from_secs(15);
            while Instant::now() < load_wait && !*shutdown_rx.borrow() {
                let (leader_state, ended, kicked) = {
                    let st = members[ri].game.state.lock();
                    let ls = usize::try_from(st.leader_slot)
                        .ok()
                        .and_then(|ls| st.slots.get(ls))
                        .map_or(0, |s| s.state);
                    (ls, st.ended, st.kicked)
                };
                if leader_state > WIRE_LOAD || ended || kicked {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }

    let active_for_pre: Vec<usize> = playing
        .iter()
        .copied()
        .filter(|&i| is_attached(&members[i], &detached))
        .collect();
    if active_for_pre.is_empty() {
        cleanup_room(members, match_links, detach_tasks, false).await;
        return Ok(());
    }

    // pre_start -> MatchWsLink::connect in parallel
    let connect_futs: Vec<_> = active_for_pre
        .iter()
        .copied()
        .map(|i| {
            let g = Arc::clone(&members[i].game);
            let acct = members[i].account_name.clone();
            let pid = (members[i].player_id & 0xff) as u8;
            let gw = ctx.cfg.gw_ws.clone();
            async move {
                let ep = match g.pre_start().await {
                    Ok(ep) => ep,
                    Err(e) => return (i, acct, Err(e)),
                };
                if ep.signal_ticket.is_empty() {
                    return (i, acct, Err("missing signal_ticket".to_string()));
                }
                match MatchWsLink::connect(&gw, &ep, pid).await {
                    Ok(link) => (i, acct, Ok(link)),
                    Err(e) => (i, acct, Err(e)),
                }
            }
        })
        .collect();

    for (i, acct, res) in join_all(connect_futs).await {
        match res {
            Ok(link) => {
                match_links.insert(acct, link);
            }
            Err(_) => {
                detached.insert(acct);
                let g = Arc::clone(&members[i].game);
                detach_tasks.push(tokio::spawn(async move {
                    if g.conn.is_open() {
                        g.give_up();
                        tokio::time::sleep(Duration::from_millis(120)).await;
                        g.leave_room().await;
                    }
                }));
            }
        }
    }

    let active_connected: Vec<usize> = active_for_pre
        .iter()
        .copied()
        .filter(|&i| {
            !detached.contains(&members[i].account_name)
                && match_links.contains_key(&members[i].account_name)
        })
        .collect();
    if active_connected.is_empty() {
        cleanup_room(members, match_links, detach_tasks, false).await;
        return Ok(());
    }

    let room_summary = members[active_connected[0]]
        .game
        .state
        .lock()
        .room
        .clone()
        .ok_or_else(|| "missing room summary before map load".to_string())?;
    let slug = ctx
        .catalog
        .supports_bot_room(
            room_summary.map_id as i32,
            room_summary.room_type,
            room_summary.stage,
            room_summary.flag,
        )
        .ok_or_else(|| "Room map or mode changed before battle".to_string())?;
    let map: MapAssets = ctx.catalog.load_map(room_summary.map_id as i32).await?;

    // start_battle & await BATTLE_STARTBATTLE_ACK (5132)
    for &i in &active_connected {
        members[i].game.start_battle();
    }
    let battle_wait = Instant::now() + Duration::from_secs(if owner_acct.is_some() { 35 } else { 65 });
    while Instant::now() < battle_wait && !*shutdown_rx.borrow() {
        let all_battle = active_connected
            .iter()
            .all(|&i| members[i].game.state.lock().battle_started);
        if all_battle {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let mut ready_bots: Vec<BotActor> = Vec::new();
    for (idx_pos, &i) in active_connected.iter().enumerate() {
        let m = &members[i];
        let started_ok = m.game.state.lock().battle_started;
        if !started_ok {
            detached.insert(m.account_name.clone());
            if let Some(link) = match_links.remove(&m.account_name) {
                link.close();
            }
            let g = Arc::clone(&m.game);
            detach_tasks.push(tokio::spawn(async move {
                if g.conn.is_open() {
                    g.give_up();
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    g.leave_room().await;
                }
            }));
            continue;
        }
        let my_slot = m.game.state.lock().my_slot.max(0) as u8;
        let team = my_slot % 2;
        if let Some(link) = match_links.get(&m.account_name) {
            let actor = BotActor::new(
                idx_pos,
                my_slot,
                team,
                m.name.clone(),
                Arc::clone(&m.game),
                Arc::clone(link),
                m.profile.as_ref(),
                room_summary.stage,
            );
            m.game.send_respawn(&actor.equip_ids, room_summary.weapons_flag);
            ready_bots.push(actor);
        }
    }

    if ready_bots.is_empty() {
        cleanup_room(members, match_links, detach_tasks, false).await;
        return Ok(());
    }

    let bot_count = ready_bots.len();
    let mut sim = RoomMatchSim::new(map, ready_bots, room_summary.room_type, room_summary.rule);
    let match_deadline = Instant::now()
        + Duration::from_secs(if owner_acct.is_some() { 190 } else { 31 * 60 });

    log_tag(
        "PUBLIC_BATTLE",
        serde_json::json!({
            "id": room_id,
            "map": slug,
            "bots": bot_count,
            "host": "rust-fleet",
        }),
    );

    let dt = 1.0f32 / (ctx.cfg.tick_hz.max(10) as f32);
    let mut tick_iv = tokio::time::interval(Duration::from_secs_f32(dt));
    tick_iv.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut next_check_at = Instant::now() + Duration::from_secs(1);

    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            _ = tick_iv.tick() => {
                sim.tick(dt);
                let now = Instant::now();
                if now >= next_check_at {
                    next_check_at = now + Duration::from_secs(1);
                    if now >= match_deadline {
                        break;
                    }
                    let mut any_alive_link = false;
                    let mut any_human = false;
                    let known = known_snapshot();
                    for b in &sim.bots {
                        let st = b.game.state.lock();
                        if st.ended {
                            ended = true;
                        }
                        if b.game.conn.is_open() && !st.kicked {
                            any_alive_link = true;
                            if st.slots.iter().any(|s| {
                                !s.nick.is_empty()
                                    && !known.contains(&s.nick)
                                    && !is_bot_label(&s.nick)
                            }) {
                                any_human = true;
                            }
                        }
                    }
                    if ended || !any_alive_link || !any_human {
                        break;
                    }
                    if let Some(oa) = owner_acct.as_deref() {
                        if let Some(owner_bot) = sim.bots.iter().find(|b| {
                            members.iter().any(|m| {
                                m.account_name == oa && Arc::ptr_eq(&m.game, &b.game)
                            })
                        }) {
                            let is_leader = {
                                let st = owner_bot.game.state.lock();
                                st.my_slot >= 0 && st.my_slot == st.leader_slot
                            };
                            if is_leader {
                                let rem = match_deadline
                                    .saturating_duration_since(now)
                                    .as_secs()
                                    .saturating_sub(10) as i32;
                                owner_bot.game.timer_sync(rem);
                            }
                        }
                    }
                }
            }
        }
    }

    log_tag(
        "PUBLIC_MATCH_RESULT",
        serde_json::json!({ "id": room_id, "ended": ended, "bots": sim.bots.len() }),
    );
    drop(sim);
    cleanup_room(members, match_links, detach_tasks, ended).await;
    Ok(())
}

async fn cleanup_room(
    members: Vec<BotSession>,
    match_links: HashMap<String, Arc<MatchWsLink>>,
    detach_tasks: Vec<tokio::task::JoinHandle<()>>,
    ended: bool,
) {
    for (_, link) in match_links {
        link.close();
    }
    let mut sent_give_up = false;
    for m in &members {
        let should_give_up = {
            let st = m.game.state.lock();
            (st.started || st.battle_started) && !ended && m.game.conn.is_open()
        };
        if should_give_up {
            m.game.give_up();
            sent_give_up = true;
        }
    }
    if sent_give_up {
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    for h in detach_tasks {
        let _ = h.await;
    }
    let leave_futs: Vec<_> = members
        .into_iter()
        .map(|m| async move {
            if m.game.conn.is_open() && m.game.state.lock().my_slot >= 0 {
                m.game.leave_room().await;
            }
        })
        .collect();
    join_all(leave_futs).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fleet_config_helpers() {
        assert_eq!(
            derive_ws_url("http://127.0.0.1:8080/"),
            "ws://127.0.0.1:8080"
        );
        assert_eq!(
            derive_ws_url("https://pb.example.com"),
            "wss://pb.example.com"
        );
        assert_eq!(parse_channels("1, 3-5, 11, 99"), vec![1, 3, 4, 5, 11]);
        assert_eq!(parse_channels("1..=3"), vec![1, 2, 3]);
        assert_eq!(parse_client_version("122.4"), (122, 4));
    }
}
