use chrono::{Duration as ChronoDuration, Utc};
use pb_auth::{AuthServer, MetaHandler};
use pb_db::DB;
use pb_game::{GameManager, InProcessMatchBridge, MatchBridge, RemoteMatchClient};
use pb_match_core::load_match_data;
use pb_match_server::MatchServer;
use pb_shared::{DataStore, ShopStore, Translator};
use pb_ticket::{random_secret, secret_from_env};
use pb_web::{
    router as web_router, BoxFuture, GameWebHooks, Gateway, LiveMatchDTO, ReloadShopResult,
    WsAcceptor,
};
use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tracing::{error, info, warn};

#[derive(Clone)]
struct AcHandler {
    db: Arc<DB>,
    game_mgr: Arc<GameManager>,
}

impl AcHandler {
    async fn handle(&self, player_id: i64, room_key: String, slot: i32, reason: String) {
        if player_id <= 0 {
            return;
        }
        let Ok(client) = self.db.pool.get().await else {
            return;
        };
        let Ok(Some(row)) = client
            .query_opt(
                "SELECT COALESCE(access_level,0), COALESCE(nickname,'') FROM accounts WHERE player_id=$1",
                &[&player_id],
            )
            .await
        else {
            return;
        };
        let access_level: i32 = row.get(0);
        let nick: String = row.get(1);
        if access_level >= 50 {
            return;
        }

        let (dev_id, ip) = self.db.latest_player_device(player_id).await;
        let det_item = format!("room={room_key} slot={slot}");
        let det_id = self
            .db
            .record_ac_detection(player_id, &dev_id, &ip, "match_ac", &det_item, "KICK", &reason)
            .await
            .unwrap_or(0);
        self.game_mgr.kick_player(player_id);

        let cnt = self
            .db
            .recent_ac_kick_count(player_id, Duration::from_secs(24 * 3600))
            .await
            .unwrap_or(0);
        if cnt >= 2 {
            let ban_reason = format!("Auto Anti-Cheat: {reason}");
            if !dev_id.is_empty() {
                let _ = self
                    .db
                    .ban_device(player_id, &dev_id, &ban_reason, "ANTI-CHEAT", 0)
                    .await;
            }
            let now = Utc::now();
            let start_naive = now.naive_utc();
            let expire_naive = (now + ChronoDuration::days(36500)).naive_utc();
            let pid_str = player_id.to_string();
            if let Ok(ban_row) = client
                .query_one(
                    "INSERT INTO base_ban_history(owner_id, player_id, type, value, reason, start_date, expire_date)
                     VALUES($1, $1, 'PERMANENT', $2, $3, $4, $5)
                     RETURNING object_id",
                    &[&player_id, &pid_str, &ban_reason, &start_naive, &expire_naive],
                )
                .await
            {
                let oid: i64 = ban_row.get(0);
                let _ = client
                    .execute(
                        "UPDATE accounts SET ban_object_id=$1 WHERE player_id=$2",
                        &[&oid, &player_id],
                    )
                    .await;
            }
            if det_id > 0 {
                let det_id_i32 = det_id as i32;
                let _ = client
                    .execute(
                        "UPDATE anticheat_detections SET action_taken='DEVICE_BAN' WHERE id=$1",
                        &[&det_id_i32],
                    )
                    .await;
            }
            if !nick.is_empty() {
                self.game_mgr.broadcast_announcement(&format!(
                    "[Anti-Cheat] {nick} telah di-ban permanen (Device Ban)."
                ));
            }
        }
    }

    fn spawn(&self, player_id: i64, room_key: &str, slot: i32, reason: &str) {
        let this = self.clone();
        let rk = room_key.to_string();
        let rsn = reason.to_string();
        tokio::spawn(async move {
            this.handle(player_id, rk, slot, rsn).await;
        });
    }
}

struct ServerWebHooks {
    auth_srv: Arc<AuthServer>,
    game_mgr: Arc<GameManager>,
    ac: AcHandler,
}

impl GameWebHooks for ServerWebHooks {
    fn ws_acceptor(&self, target: &str) -> Option<WsAcceptor> {
        if target == "auth" {
            let auth = Arc::clone(&self.auth_srv);
            return Some(Arc::new(move |ws, ip| {
                let a = Arc::clone(&auth);
                Box::pin(async move { a.accept_web_socket(ws, ip).await })
            }));
        }
        if target == "auth-bot" {
            let auth = Arc::clone(&self.auth_srv);
            return Some(Arc::new(move |ws, ip| {
                let a = Arc::clone(&auth);
                Box::pin(async move { a.accept_bot_web_socket(ws, ip).await })
            }));
        }
        if let Some(sid_str) = target.strip_prefix("game") {
            if let Ok(sid) = sid_str.parse::<i32>() {
                if self.game_mgr.hosts_game_server(sid) {
                    return Some(self.game_mgr.accept_web_socket_for(sid));
                }
            }
        }
        None
    }

    fn ws_targets(&self) -> Vec<String> {
        let mut out = vec!["auth".to_string(), "auth-bot".to_string()];
        for sid in self.game_mgr.hosted_server_ids() {
            out.push(format!("game{sid}"));
        }
        out
    }

    fn kick_player(&self, player_id: i64) -> bool {
        self.game_mgr.kick_player(player_id)
    }

    fn sync_wallet(&self, player_id: i64, gold: i32, cash: i32, vip_tier: Option<i32>) {
        self.game_mgr.sync_wallet(player_id, gold, cash, vip_tier);
    }

    fn sync_profile(
        &self,
        player_id: i64,
        gold: i32,
        cash: i32,
        ribbon: i32,
        ensign: i32,
        medal: i32,
        master: i32,
        title_flags: Option<u64>,
        title_slots: Option<i32>,
    ) {
        self.game_mgr.sync_profile(
            player_id,
            gold,
            cash,
            ribbon,
            ensign,
            medal,
            master,
            title_flags,
            title_slots,
        );
    }

    fn grant_item_live(
        &self,
        player_id: i64,
        item_id: i32,
        name: &str,
        dur_sec: u32,
    ) -> (bool, bool) {
        self.game_mgr
            .grant_item_live(player_id, item_id, name, dur_sec)
    }

    fn on_ac_report(&self, player_id: i64, room_key: &str, slot: i32, reason: &str) {
        self.ac.spawn(player_id, room_key, slot, reason);
    }

    fn live_matches(&self) -> (Vec<LiveMatchDTO>, usize) {
        let (matches, online) = self.game_mgr.live_matches();
        let out = matches
            .into_iter()
            .map(|m| {
                LiveMatchDTO {
                    server_id: m.server_id,
                    channel_id: m.channel_id,
                    room_id: m.room_id,
                    room_key: m.room_key,
                    name: m.name.clone(),
                    title: m.name,
                    map_id: m.map_id,
                    map_name: m.map_name,
                    mode: m.mode.clone(),
                    mode_name: m.mode,
                    players: m.players,
                    max_players: m.max_players,
                    red_score: m.red_score,
                    blue_score: m.blue_score,
                    state: m.state,
                    is_bot: m.is_bot,
                    has_password: m.has_password,
                }
            })
            .collect();
        (out, online)
    }

    fn sim_stats(&self) -> Option<serde_json::Value> {
        serde_json::to_value(self.game_mgr.sim_stats()).ok()
    }

    fn sync_account_live(
        &self,
        player_id: i64,
        rank: Option<i32>,
        exp: Option<i32>,
        access_level: Option<i32>,
        nickname: Option<&str>,
    ) {
        self.game_mgr
            .sync_account_live(player_id, rank, exp, access_level, nickname);
    }

    fn grant_gm_item_live(
        &self,
        player_id: i64,
        item_id: i32,
        name: &str,
        equip: i32,
        count: u32,
    ) -> (bool, bool) {
        self.game_mgr
            .grant_permanent_or_timed_item_live(player_id, item_id, name, equip, count)
    }

    fn remove_item_live(&self, player_id: i64, object_id: i64) {
        self.game_mgr.remove_item_live(player_id, object_id);
    }

    fn reload_shop_live<'a>(&'a self) -> BoxFuture<'a, ReloadShopResult> {
        let gm = Arc::clone(&self.game_mgr);
        Box::pin(async move {
            let (goods, items, notified) = gm.reload_shop_live().await;
            ReloadShopResult {
                goods,
                items,
                notified,
            }
        })
    }

    fn broadcast_announcement(&self, msg: &str) -> usize {
        self.game_mgr.broadcast_announcement(msg)
    }

    fn online_players(&self) -> HashSet<i64> {
        self.game_mgr.online_player_ids().into_keys().collect()
    }
}

#[tokio::main]
async fn main() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let cfg = Arc::new(match pb_config::load() {
        Ok(c) => c,
        Err(e) => {
            error!("[pb-server] config load failed: {e}");
            std::process::exit(1);
        }
    });

    let mut sec = secret_from_env(&cfg.ticket_secret_raw);
    if sec.is_empty() {
        warn!("[pb-server] PB_TICKET_SECRET not set; using ephemeral secret");
        sec = random_secret().to_vec();
    }

    let database = Arc::new(match DB::open(&cfg).await {
        Ok(d) => d,
        Err(e) => {
            error!("[pb-server] postgres connect failed: {e}");
            std::process::exit(1);
        }
    });
    if let Err(e) = database.ensure_schemas().await {
        error!("[pb-server] schema ensure failed: {e}");
        database.close();
        std::process::exit(1);
    }

    let tr = Arc::new(Translator::load(&cfg.config_dir));
    let data = Arc::new(DataStore::new());
    if let Err(e) = data.load_static_data(&database.pool, &cfg).await {
        error!("[pb-server] load static data failed: {e}");
        database.close();
        std::process::exit(1);
    }
    let shop = Arc::new(ShopStore::new());
    shop.load_shop_with_data_dir(&database.pool, Some(&cfg.data_dir), &cfg.now())
        .await;

    let m_data = match load_match_data(&cfg.match_data_path) {
        Ok(d) => d,
        Err(e) => {
            error!(
                "[pb-server] load matchData ({}) failed: {e}",
                cfg.match_data_path.display()
            );
            database.close();
            std::process::exit(1);
        }
    };

    let m_srv = MatchServer::new(pb_match_server::Config {
        ticket_secret_raw: cfg.ticket_secret_raw.clone(),
        web_origins: cfg.web_origins.clone(),
        trust_proxy: cfg.trust_proxy,
        udp_addr: cfg.match_udp_addr.clone(),
        public_ip: cfg.match_public_ip.clone(),
        stun_urls: cfg.stun_urls.clone(),
        data: Some(m_data),
        ..Default::default()
    });

    let match_bridge: Arc<dyn MatchBridge> = match std::env::var("PB_MATCH_INTERNAL_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        Some(remote_url) => {
            info!("[pb-server] remote pb-match bridge enabled -> {remote_url}");
            RemoteMatchClient::new(&remote_url, &cfg.ticket_secret_raw)
        }
        None => Arc::new(InProcessMatchBridge::new(Arc::clone(&m_srv))),
    };

    let game_mgr = GameManager::new(
        Arc::clone(&cfg),
        Some(Arc::clone(&database)),
        Some(Arc::clone(&data)),
        Some(Arc::clone(&shop)),
        Some(Arc::clone(&tr)),
        Some(match_bridge),
        sec.clone(),
    );
    if let Err(e) = game_mgr.start().await {
        error!("[pb-server] game manager start failed: {e}");
        m_srv.close().await;
        database.close();
        std::process::exit(1);
    }

    let ac_handler = AcHandler {
        db: Arc::clone(&database),
        game_mgr: Arc::clone(&game_mgr),
    };
    {
        let ac = ac_handler.clone();
        m_srv.set_ac_callback(Arc::new(move |player_id, room_key, slot, reason| {
            ac.spawn(player_id, room_key, slot, reason);
        }));
    }

    let auth_srv = Arc::new(AuthServer::new(
        Arc::clone(&cfg),
        Arc::clone(&database),
        sec.clone(),
    ));
    let meta_handler: Arc<dyn pb_auth::MetaHooks> = Arc::new(MetaHandler::new(
        Arc::clone(&cfg),
        Arc::clone(&database),
        Arc::clone(&data),
        Arc::clone(&shop),
        Some(Arc::clone(&tr)),
        game_mgr.social_callbacks(),
    ));

    let kick_local = {
        let gm = Arc::clone(&game_mgr);
        Arc::new(move |pid: i64| gm.kick_player(pid))
    };
    let hosts_game = {
        let gm = Arc::clone(&game_mgr);
        Arc::new(move |sid: i32| gm.hosts_game_server(sid))
    };
    let bot_accounts = {
        let gm = Arc::clone(&game_mgr);
        Arc::new(move |username: &str| gm.is_external_bot_username(username))
    };

    auth_srv.set_game_hooks(Some(kick_local), Some(hosts_game), Some(meta_handler));
    auth_srv.set_bot_accounts(Some(bot_accounts));
    if let Err(e) = auth_srv.start().await {
        error!("[pb-server] auth start failed: {e}");
        m_srv.close().await;
        database.close();
        std::process::exit(1);
    }

    let hooks = Arc::new(ServerWebHooks {
        auth_srv: Arc::clone(&auth_srv),
        game_mgr: Arc::clone(&game_mgr),
        ac: ac_handler,
    });
    let gw = Gateway::new(
        Arc::clone(&cfg),
        Some(Arc::clone(&database)),
        Some(Arc::clone(&m_srv)),
        Some(hooks.clone()),
    );

    // Explicitly register targets in Gateway map as well for /health visibility.
    if let Some(acc) = hooks.ws_acceptor("auth") {
        gw.register_target("auth", acc);
    }
    if let Some(acc) = hooks.ws_acceptor("auth-bot") {
        gw.register_target("auth-bot", acc);
    }
    for sid in game_mgr.hosted_server_ids() {
        let target = format!("game{sid}");
        if let Some(acc) = hooks.ws_acceptor(&target) {
            gw.register_target(target, acc);
        }
    }

    let addr = format!("{}:{}", cfg.web_host, cfg.web_port);
    let listener = match TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            error!("[pb-server] bind {addr} failed: {e}");
            m_srv.close().await;
            database.close();
            std::process::exit(1);
        }
    };
    info!("[pb-server] pure Rust server listening on {addr} (auth + game + match + api)");

    let app = web_router(gw).into_make_service_with_connect_info::<SocketAddr>();
    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        error!("[pb-server] listen error: {e}");
    }

    m_srv.close().await;
    database.close();
    info!("[pb-server] stopped");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
