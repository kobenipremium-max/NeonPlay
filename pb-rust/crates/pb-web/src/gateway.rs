use crate::gm_api::{self, ServerMonitorState};
use crate::portal::{self, LiveMatchDTO};
use crate::private;
use crate::static_serve;
use crate::{GameWebHooks, NoopGameWebHooks, WebError, WebResult, WsAcceptor};
use axum::{
    body::Bytes,
    extract::{ws::WebSocketUpgrade, ConnectInfo, FromRequestParts, Query, Request, State},
    http::{header, request::Parts, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, get, patch, post},
    Json, Router,
};
use chrono::Utc;
use dashmap::DashMap;
use parking_lot::Mutex;
use pb_config::Config;
use pb_db::{
    parse_pid_string, sanitize_device_id, validate_credentials, DB,
};
use pb_match_server::MatchServer;
use rand::RngCore;
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tokio::sync::OnceCell;

pub type LiveMatchesFn = Arc<dyn Fn() -> (Vec<LiveMatchDTO>, usize) + Send + Sync>;
pub type SimStatsFn = Arc<dyn Fn() -> Option<serde_json::Value> + Send + Sync>;

/// Optional `ConnectInfo<SocketAddr>` extractor that never fails when running under
/// `tower::ServiceExt::oneshot` in unit tests without `MockConnectInfo`.
#[derive(Clone, Copy, Debug)]
pub struct PeerAddr(pub Option<SocketAddr>);

impl<S> FromRequestParts<S> for PeerAddr
where
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let addr = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0);
        Ok(Self(addr))
    }
}

pub struct Gateway {
    pub cfg: Arc<Config>,
    pub db: Option<Arc<DB>>,
    pub match_srv: Option<Arc<MatchServer>>,
    pub hooks: Arc<dyn GameWebHooks>,
    pub gm_secret: Vec<u8>,
    pub acceptors: DashMap<String, WsAcceptor>,
    pub live_tcp: AtomicI64,
    pub ip_conn: Mutex<HashMap<String, i32>>,
    pub rl_hits: Mutex<HashMap<String, Vec<Instant>>>,
    pub live_matches_fn: Mutex<Option<LiveMatchesFn>>,
    pub sim_stats_fn: Mutex<Option<SimStatsFn>>,
    pub report_last_at: Mutex<HashMap<i64, Instant>>,
    pub reports_table_once: OnceCell<()>,
    pub monitor: Mutex<ServerMonitorState>,
}

impl Gateway {
    pub fn new(
        cfg: Arc<Config>,
        db: Option<Arc<DB>>,
        match_srv: Option<Arc<MatchServer>>,
        hooks: Option<Arc<dyn GameWebHooks>>,
    ) -> Arc<Self> {
        let gm_secret = if !cfg.ticket_secret_raw.trim().is_empty() {
            format!("gm-panel:{}", cfg.ticket_secret_raw).into_bytes()
        } else {
            let mut rnd = [0u8; 32];
            rand::thread_rng().fill_bytes(&mut rnd);
            rnd.to_vec()
        };

        Arc::new(Self {
            cfg,
            db,
            match_srv,
            hooks: hooks.unwrap_or_else(|| Arc::new(NoopGameWebHooks)),
            gm_secret,
            acceptors: DashMap::new(),
            live_tcp: AtomicI64::new(0),
            ip_conn: Mutex::new(HashMap::new()),
            rl_hits: Mutex::new(HashMap::new()),
            live_matches_fn: Mutex::new(None),
            sim_stats_fn: Mutex::new(None),
            report_last_at: Mutex::new(HashMap::new()),
            reports_table_once: OnceCell::new(),
            monitor: Mutex::new(ServerMonitorState::default()),
        })
    }

    pub fn register_target(&self, name: impl Into<String>, acceptor: WsAcceptor) {
        self.acceptors.insert(name.into(), acceptor);
    }

    pub fn set_live_matches_fn(&self, fn_: LiveMatchesFn) {
        *self.live_matches_fn.lock() = Some(fn_);
    }

    pub fn set_sim_stats_fn(&self, fn_: SimStatsFn) {
        *self.sim_stats_fn.lock() = Some(fn_);
    }

    pub fn require_db(&self) -> Result<&DB, WebError> {
        self.db
            .as_deref()
            .ok_or_else(|| WebError::internal("database not configured"))
    }

    pub fn live_matches(&self) -> (Vec<LiveMatchDTO>, usize) {
        if let Some(f) = self.live_matches_fn.lock().clone() {
            return f();
        }
        self.hooks.live_matches()
    }

    pub fn sim_stats(&self) -> Option<serde_json::Value> {
        if let Some(f) = self.sim_stats_fn.lock().clone() {
            return f();
        }
        self.hooks.sim_stats()
    }

    pub fn is_allowed_api_origin(&self, origin: &str) -> bool {
        if is_dev_origin(origin) {
            return true;
        }
        self.cfg.web_origins.iter().any(|o| o == origin)
    }

    pub fn is_allowed_ws_origin(&self, origin: &str) -> bool {
        if origin.is_empty() || self.cfg.web_origins.is_empty() {
            return true;
        }
        self.is_allowed_api_origin(origin)
    }

    pub fn is_trusted_node(&self, headers: &HeaderMap, peer: Option<SocketAddr>) -> bool {
        if !self.cfg.ticket_secret_raw.is_empty() {
            let got = headers
                .get("X-PB-Node")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            let want = self.cfg.ticket_secret_raw.as_bytes();
            return got.len() == want.len() && bool::from(got.as_bytes().ct_eq(want));
        }
        let ip_str = client_ip(&self.cfg, headers, peer);
        ip_str
            .parse::<IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
    }

    pub fn acquire_ip(&self, ip: &str) -> bool {
        if ip.is_empty() || ip == "127.0.0.1" || ip == "::1" || self.cfg.web_max_conn_per_ip <= 0 {
            return true;
        }
        let mut guard = self.ip_conn.lock();
        let cnt = guard.get(ip).copied().unwrap_or(0);
        if cnt >= self.cfg.web_max_conn_per_ip {
            return false;
        }
        guard.insert(ip.to_string(), cnt + 1);
        true
    }

    pub fn release_ip(&self, ip: &str) {
        if ip.is_empty() || ip == "127.0.0.1" || ip == "::1" || self.cfg.web_max_conn_per_ip <= 0 {
            return;
        }
        let mut guard = self.ip_conn.lock();
        match guard.get(ip).copied() {
            Some(c) if c > 1 => {
                guard.insert(ip.to_string(), c - 1);
            }
            Some(_) => {
                guard.remove(ip);
            }
            None => {}
        }
    }

    pub fn is_rate_limited(&self, key: &str) -> bool {
        let now = Instant::now();
        let cutoff = Duration::from_secs(60);
        let mut guard = self.rl_hits.lock();
        let hits = guard.entry(key.to_string()).or_default();
        hits.retain(|t| now.duration_since(*t) < cutoff);
        if hits.len() >= 20 {
            return true;
        }
        hits.push(now);
        false
    }

    fn resolve_acceptor(&self, target: &str) -> Option<WsAcceptor> {
        if let Some(acc) = self.acceptors.get(target) {
            return Some(Arc::clone(acc.value()));
        }
        self.hooks.ws_acceptor(target)
    }

    fn registered_targets(&self) -> Vec<String> {
        let mut set: BTreeSet<String> = self.acceptors.iter().map(|e| e.key().clone()).collect();
        for t in self.hooks.ws_targets() {
            set.insert(t);
        }
        set.into_iter().collect()
    }
}

/// Matches `^https?://[^/]+:800[01]$`.
pub fn is_dev_origin(origin: &str) -> bool {
    let rest = if let Some(s) = origin.strip_prefix("http://") {
        s
    } else if let Some(s) = origin.strip_prefix("https://") {
        s
    } else {
        return false;
    };
    !rest.is_empty() && !rest.contains('/') && (rest.ends_with(":8000") || rest.ends_with(":8001"))
}

pub fn client_ip(cfg: &Config, headers: &HeaderMap, peer: Option<SocketAddr>) -> String {
    if cfg.trust_proxy {
        if let Some(xff) = headers
            .get("X-Forwarded-For")
            .and_then(|v| v.to_str().ok())
        {
            if let Some(last) = xff.split(',').rev().map(str::trim).find(|s| !s.is_empty()) {
                return last.trim_start_matches("::ffff:").to_string();
            }
        }
    }
    match peer {
        Some(sa) => sa.ip().to_string().trim_start_matches("::ffff:").to_string(),
        None => "unknown".to_string(),
    }
}

pub fn parse_json_body<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, WebError> {
    if bytes.len() > 65536 {
        return Err(WebError::bad_request("invalid body"));
    }
    let slice = if bytes.is_empty() { b"{}".as_slice() } else { bytes };
    serde_json::from_slice(slice).map_err(|_| WebError::bad_request("invalid JSON body"))
}

struct TcpConnGuard {
    gw: Arc<Gateway>,
    ip: String,
}

impl Drop for TcpConnGuard {
    fn drop(&mut self) {
        self.gw.release_ip(&self.ip);
        self.gw.live_tcp.fetch_sub(1, Ordering::Relaxed);
    }
}

pub fn router(gw: Arc<Gateway>) -> Router {
    let mut app = Router::new()
        .route("/health", get(handle_health))
        .route("/tcp", get(handle_tcp_upgrade))
        // Public & Auth REST API
        .route("/api/ping", get(handle_ping))
        .route("/api/register", post(handle_register))
        .route("/api/login", post(handle_login))
        .route("/api/nodes", get(handle_nodes))
        .route("/api/ranking", get(portal::handle_ranking))
        .route("/api/live-matches", get(portal::handle_live_matches))
        .route("/api/sim/stats", get(portal::handle_sim_stats))
        .route(
            "/api/reports",
            get(portal::handle_get_reports)
                .post(portal::handle_post_report)
                .fallback(portal::handle_reports_method_not_allowed),
        )
        .route("/api/internal/ac-report", post(handle_internal_ac_report))
        .route("/api/kick", post(handle_kick))
        // Private Player Hub API (both pb-go and pb-client route aliases)
        .route("/api/private/status", get(private::handle_status))
        .route(
            "/api/private/hud-config",
            get(private::handle_get_hud_config).post(private::handle_post_hud_config),
        )
        .route("/api/private/free-coin", post(private::handle_free_coin))
        .route("/api/private/daily", post(private::handle_daily_bonus))
        .route("/api/private/daily-bonus", post(private::handle_daily_bonus))
        .route(
            "/api/private/playtime",
            get(private::handle_get_playtime).post(private::handle_post_playtime),
        )
        .route("/api/private/vip/buy", post(private::handle_vip_upgrade))
        .route(
            "/api/private/vip-upgrade",
            post(private::handle_vip_upgrade),
        )
        .route("/api/private/vip-item/buy", post(private::handle_vip_buy))
        .route("/api/private/vip-buy", post(private::handle_vip_buy))
        .route("/api/private/medals/buy", post(private::handle_buy_medals))
        .route("/api/private/buy-medals", post(private::handle_buy_medals))
        .route("/api/private/redeem", post(private::handle_redeem))
        .route("/api/private/{*rest}", any(private::handle_private_not_found))
        // GM & Admin API
        .route("/api/gm/login", post(gm_api::handle_gm_login))
        .route("/api/gm/me", get(gm_api::handle_gm_me))
        .route("/api/gm/overview", get(gm_api::handle_gm_overview))
        .route(
            "/api/gm/server-monitor",
            get(gm_api::handle_gm_server_monitor),
        )
        .route("/api/gm/broadcast", post(gm_api::handle_gm_broadcast))
        .route(
            "/api/gm/players",
            get(gm_api::handle_gm_list_players).post(gm_api::handle_gm_create_player),
        )
        .route(
            "/api/gm/players/{pid}",
            get(gm_api::handle_gm_get_player)
                .put(gm_api::handle_gm_update_player)
                .delete(gm_api::handle_gm_delete_player),
        )
        .route(
            "/api/gm/players/{pid}/kick",
            post(gm_api::handle_gm_kick_player),
        )
        .route(
            "/api/gm/players/{pid}/ban",
            post(gm_api::handle_gm_ban_player),
        )
        .route(
            "/api/gm/players/{pid}/unban",
            post(gm_api::handle_gm_unban_player),
        )
        .route(
            "/api/gm/players/{pid}/mute",
            post(gm_api::handle_gm_mute_player),
        )
        .route(
            "/api/gm/players/{pid}/items",
            post(gm_api::handle_gm_grant_player_item),
        )
        .route(
            "/api/gm/players/{pid}/items/{oid}",
            axum::routing::put(gm_api::handle_gm_update_player_item)
                .delete(gm_api::handle_gm_delete_player_item),
        )
        .route(
            "/api/gm/shop/catalog",
            get(gm_api::handle_gm_list_shop_catalog),
        )
        .route(
            "/api/gm/shop/bulk-visibility",
            post(gm_api::handle_gm_bulk_shop_visibility),
        )
        .route("/api/gm/shop/reload", post(gm_api::handle_gm_reload_shop))
        .route(
            "/api/gm/shop",
            get(gm_api::handle_gm_list_shop).post(gm_api::handle_gm_create_shop_item),
        )
        .route(
            "/api/gm/shop/{item_id}/visibility",
            patch(gm_api::handle_gm_toggle_shop_visibility)
                .post(gm_api::handle_gm_toggle_shop_visibility),
        )
        .route(
            "/api/gm/shop/{item_id}",
            axum::routing::put(gm_api::handle_gm_update_shop_item)
                .delete(gm_api::handle_gm_delete_shop_item),
        )
        .route(
            "/api/gm/vip-catalog",
            get(gm_api::handle_gm_list_vip_catalog).post(gm_api::handle_gm_create_vip_item),
        )
        .route(
            "/api/gm/vip-catalog/seed",
            post(gm_api::handle_gm_seed_vip_catalog),
        )
        .route(
            "/api/gm/vip-catalog/{item_id}",
            axum::routing::put(gm_api::handle_gm_update_vip_item)
                .delete(gm_api::handle_gm_delete_vip_item),
        )
        .route(
            "/api/gm/redeem",
            get(gm_api::handle_gm_list_redeem).post(gm_api::handle_gm_create_redeem),
        )
        .route(
            "/api/gm/redeem/{code}",
            axum::routing::put(gm_api::handle_gm_update_redeem)
                .delete(gm_api::handle_gm_delete_redeem),
        )
        .route("/api/gm/clans", get(gm_api::handle_gm_list_clans))
        .route(
            "/api/gm/clans/{cid}",
            axum::routing::put(gm_api::handle_gm_update_clan)
                .delete(gm_api::handle_gm_delete_clan),
        )
        .route("/api/gm/reports", get(gm_api::handle_gm_list_reports))
        .route(
            "/api/gm/reports/{rid}",
            axum::routing::put(gm_api::handle_gm_update_report)
                .delete(gm_api::handle_gm_delete_report),
        )
        .route("/api/gm/audit", get(gm_api::handle_gm_list_audit))
        .route("/api/gm/anticheat", get(gm_api::handle_gm_list_anticheat))
        .route(
            "/api/gm/device-bans",
            post(gm_api::handle_gm_ban_device_manual),
        )
        .route(
            "/api/gm/device-bans/{id}",
            axum::routing::delete(gm_api::handle_gm_delete_device_ban),
        )
        .route("/api/gm/{*rest}", any(gm_api::handle_gm_not_found))
        .route("/api/{*rest}", any(handle_api_not_found))
        // Static file serving
        .route("/assets", get(static_serve::handle_assets_root))
        .route("/assets/", get(static_serve::handle_assets_root))
        .route("/assets/{*path}", get(static_serve::handle_assets))
        .route("/gm", get(static_serve::handle_gm_redirect))
        .route("/gm/", get(static_serve::handle_gm_index))
        .route("/gm/{*path}", get(static_serve::handle_gm_static))
        .fallback(static_serve::handle_web_fallback);

    if let Some(ms) = &gw.match_srv {
        app = app.route_service("/match", ms.clone().router());
    }

    app.layer(middleware::from_fn_with_state(
        gw.clone(),
        api_cors_middleware,
    ))
    .with_state(gw)
}

async fn api_cors_middleware(
    State(gw): State<Arc<Gateway>>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    if !path.starts_with("/api/") {
        return next.run(req).await;
    }

    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .unwrap_or_default();
    let allow_origin = (!origin.is_empty() && gw.is_allowed_api_origin(&origin))
        .then(|| HeaderValue::from_str(&origin).ok())
        .flatten();

    if req.method() == Method::OPTIONS {
        let mut resp = Response::new(axum::body::Body::empty());
        *resp.status_mut() = StatusCode::NO_CONTENT;
        attach_cors_headers(resp.headers_mut(), allow_origin);
        return resp;
    }

    let mut resp = next.run(req).await;
    attach_cors_headers(resp.headers_mut(), allow_origin);
    resp
}

fn attach_cors_headers(headers: &mut HeaderMap, allow_origin: Option<HeaderValue>) {
    if let Some(val) = allow_origin {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
        headers.insert(header::VARY, HeaderValue::from_static("Origin"));
    }
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, DELETE, PATCH, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Authorization, X-Device-Id"),
    );
}

async fn handle_health(State(gw): State<Arc<Gateway>>) -> Response {
    let targets = gw.registered_targets();
    let live_tcp = gw.live_tcp.load(Ordering::Relaxed);
    let body = serde_json::json!({
        "ok": true,
        "mode": "rust-unified",
        "targets": targets,
        "live": { "tcp": live_tcp },
        "dedicatedMatch": gw.match_srv.is_some(),
    });
    let mut resp = (StatusCode::OK, Json(body)).into_response();
    resp.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    resp
}

#[derive(Deserialize)]
struct TcpQuery {
    #[serde(default)]
    target: String,
}

async fn handle_tcp_upgrade(
    State(gw): State<Arc<Gateway>>,
    PeerAddr(peer): PeerAddr,
    Query(q): Query<TcpQuery>,
    req: Request,
) -> Response {
    let target = q.target.trim().to_string();
    let (mut parts, _body) = req.into_parts();

    if target == "auth-bot" {
        let is_loopback = peer.is_some_and(|sa| sa.ip().is_loopback());
        let has_xff = parts
            .headers
            .get("X-Forwarded-For")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|s| !s.is_empty());
        if !is_loopback || has_xff {
            return (StatusCode::NOT_FOUND, "Not Found").into_response();
        }
    }

    let origin = parts
        .headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !gw.is_allowed_ws_origin(origin) {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }

    let Some(acceptor) = gw.resolve_acceptor(&target) else {
        return (StatusCode::NOT_FOUND, "Not Found").into_response();
    };

    let ip = client_ip(&gw.cfg, &parts.headers, peer);
    if !gw.acquire_ip(&ip) {
        return (StatusCode::TOO_MANY_REQUESTS, "Too Many Requests").into_response();
    }

    let ws = match WebSocketUpgrade::from_request_parts(&mut parts, &gw).await {
        Ok(ws) => ws,
        Err(rej) => {
            gw.release_ip(&ip);
            return rej.into_response();
        }
    };

    gw.live_tcp.fetch_add(1, Ordering::Relaxed);
    let gw_clone = gw.clone();
    let ip_clone = ip.clone();
    ws.max_message_size(64 * 1024)
        .max_frame_size(64 * 1024)
        .on_upgrade(move |socket| async move {
            let _guard = TcpConnGuard {
                gw: gw_clone,
                ip: ip_clone.clone(),
            };
            acceptor(socket, ip_clone).await;
        })
}

async fn handle_ping() -> Response {
    let mut resp = (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "t": Utc::now().timestamp_millis(),
        })),
    )
        .into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

async fn handle_register(
    State(gw): State<Arc<Gateway>>,
    PeerAddr(peer): PeerAddr,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let ip = client_ip(&gw.cfg, &headers, peer);
    if gw.is_rate_limited(&format!("register:{ip}")) {
        return Err(WebError::too_many_requests("too many requests, slow down"));
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        username: String,
        #[serde(default)]
        password: String,
        #[serde(default)]
        email: String,
        #[serde(default)]
        device_id: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let mut dev_id = sanitize_device_id(&body.device_id);
    if dev_id.is_empty() {
        let hdr_dev = headers
            .get("X-Device-Id")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        dev_id = sanitize_device_id(hdr_dev);
    }

    let db = gw.require_db()?;
    if let Ok((true, reason)) = db.is_device_banned(&dev_id, &ip).await {
        return Err(WebError::forbidden(format!(
            "Perangkat ini telah di-ban dari server: {reason}"
        )));
    }
    validate_credentials(&body.username, &body.password, &body.email)?;
    let res = db
        .register_account(&body.username, &body.password, &body.email)
        .await?;
    let pid = parse_pid_string(&res.player_id);
    if pid > 0 {
        let ua = headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let _ = db.record_player_device(pid, &dev_id, &ip, ua).await;
    }
    Ok((StatusCode::CREATED, Json(res)).into_response())
}

async fn handle_login(
    State(gw): State<Arc<Gateway>>,
    PeerAddr(peer): PeerAddr,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let ip = client_ip(&gw.cfg, &headers, peer);
    if gw.is_rate_limited(&format!("login:{ip}")) {
        return Err(WebError::too_many_requests("too many requests, slow down"));
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        username: String,
        #[serde(default)]
        password: String,
        #[serde(default)]
        device_id: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let mut dev_id = sanitize_device_id(&body.device_id);
    if dev_id.is_empty() {
        let hdr_dev = headers
            .get("X-Device-Id")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        dev_id = sanitize_device_id(hdr_dev);
    }

    let db = gw.require_db()?;
    if let Ok((true, reason)) = db.is_device_banned(&dev_id, &ip).await {
        return Err(WebError::forbidden(format!(
            "Perangkat ini telah di-ban dari server: {reason}"
        )));
    }
    validate_credentials(&body.username, &body.password, "")?;
    let res = db.login_account(&body.username, &body.password).await?;
    let pid = parse_pid_string(&res.player_id);
    if pid > 0 {
        if let Ok(Some(ban)) = db.active_ban_for_player(pid).await {
            if ban.expire > Utc::now() {
                return Err(WebError::forbidden("Akun ini sedang di-ban."));
            }
        }
        let ua = headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let _ = db.record_player_device(pid, &dev_id, &ip, ua).await;
    }
    Ok((StatusCode::OK, Json(res)).into_response())
}

async fn handle_nodes(State(gw): State<Arc<Gateway>>) -> WebResult<Response> {
    let db = gw.require_db()?;
    let srvs = db.system_servers().await?;
    let chs = db.system_channels().await?;
    let (srv_cnt, ch_cnt) = db.online_counts().await?;

    let mut nodes = Vec::with_capacity(srvs.len());
    for s in srvs {
        let host = if gw.cfg.advertise_host.is_empty() {
            s.host
        } else {
            gw.cfg.advertise_host.clone()
        };
        let ch_list: Vec<serde_json::Value> = chs
            .iter()
            .filter(|c| c.server_id == s.id)
            .map(|c| {
                let players = ch_cnt
                    .get(&format!("{}:{}", c.server_id, c.id))
                    .copied()
                    .unwrap_or(0);
                serde_json::json!({
                    "id": c.id,
                    "type": c.channel_type,
                    "maxRooms": c.max_rooms,
                    "players": players,
                })
            })
            .collect();
        let srv_players = srv_cnt.get(&s.id).copied().unwrap_or(0);
        nodes.push(serde_json::json!({
            "id": s.id,
            "serverId": s.id,
            "host": host,
            "port": s.port,
            "type": s.server_type,
            "state": s.state,
            "gateway": s.gateway,
            "name": s.name,
            "category": s.category,
            "maxPlayers": s.max_players,
            "channelPlayers": s.channel_players,
            "players": srv_players,
            "channels": ch_list,
        }));
    }

    let node_val = if gw.cfg.node_id.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::Value::String(gw.cfg.node_id.clone())
    };
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "node": node_val,
            "nodes": nodes,
        })),
    )
        .into_response())
}

async fn handle_internal_ac_report(
    State(gw): State<Arc<Gateway>>,
    PeerAddr(peer): PeerAddr,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    if !gw.is_trusted_node(&headers, peer) {
        return Err(WebError::forbidden("forbidden"));
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        player_id: i64,
        #[serde(default)]
        room_key: String,
        #[serde(default)]
        slot: i32,
        #[serde(default)]
        reason: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    if body.player_id > 0 {
        gw.hooks
            .on_ac_report(body.player_id, &body.room_key, body.slot, &body.reason);
    }
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true })),
    )
        .into_response())
}

async fn handle_kick(
    State(gw): State<Arc<Gateway>>,
    PeerAddr(peer): PeerAddr,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    if !gw.is_trusted_node(&headers, peer) {
        return Err(WebError::forbidden("forbidden"));
    }
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        pid: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let pid_str = body.pid.trim();
    if pid_str.is_empty()
        || pid_str.len() > 20
        || !pid_str.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(WebError::bad_request("pid required"));
    }
    let pid: i64 = pid_str
        .parse()
        .map_err(|_| WebError::bad_request("pid required"))?;
    let kicked = gw.hooks.kick_player(pid);
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "kicked": kicked })),
    )
        .into_response())
}

async fn handle_api_not_found() -> WebError {
    WebError::not_found("not found")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::extract::connect_info::MockConnectInfo;
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_ping_and_cors() {
        let cfg = Arc::new(Config {
            web_origins: vec!["https://example.com".to_string()],
            web_max_conn_per_ip: 32,
            ..Default::default()
        });
        let gw = Gateway::new(cfg, None, None, None);
        gw.register_target("auth", Arc::new(|_, _| Box::pin(async {})));
        let app = router(gw);

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .unwrap(),
            "*"
        );
        let raw = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let h: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(h["ok"], true);
        assert_eq!(h["mode"], "rust-unified");

        let resp2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/ping")
                    .header("Origin", "https://example.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp2.status(), StatusCode::OK);
        assert_eq!(
            resp2
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .unwrap(),
            "https://example.com"
        );

        let resp_dev = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/api/login")
                    .header("Origin", "http://127.0.0.1:8000")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_dev.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            resp_dev
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .unwrap(),
            "http://127.0.0.1:8000"
        );

        let resp_disallowed = app
            .oneshot(
                Request::builder()
                    .uri("/api/ping")
                    .header("Origin", "https://evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(resp_disallowed
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none());
    }

    #[tokio::test]
    async fn bot_auth_requires_direct_loopback() {
        let cfg = Arc::new(Config {
            trust_proxy: true,
            ..Default::default()
        });
        let gw = Gateway::new(cfg, None, None, None);
        gw.register_target("auth-bot", Arc::new(|_, _| Box::pin(async {})));
        let app = router(gw);

        let cases = [
            ("192.0.2.4:5000", "", StatusCode::NOT_FOUND),
            ("192.0.2.4:5000", "127.0.0.1", StatusCode::NOT_FOUND),
            ("127.0.0.1:5000", "192.0.2.4", StatusCode::NOT_FOUND),
            ("127.0.0.1:5000", "", StatusCode::BAD_REQUEST),
        ];

        for (peer_str, xff, want) in cases {
            let sa: SocketAddr = peer_str.parse().unwrap();
            let mut req = Request::builder().uri("/tcp?target=auth-bot");
            if !xff.is_empty() {
                req = req.header("X-Forwarded-For", xff);
            }
            let mut req = req.body(Body::empty()).unwrap();
            req.extensions_mut().insert(ConnectInfo(sa));
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), want, "peer={peer_str} xff={xff}");
        }
    }

    #[tokio::test]
    async fn assets_strict_404_never_spa_fallback() {
        let cfg = Arc::new(Config {
            assets_dir: "nonexistent-assets-dir-12345".to_string(),
            ..Default::default()
        });
        let gw = Gateway::new(cfg, None, None, None);
        let app = router(gw);
        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/assets/missing.png")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }
}
