pub mod gateway;
pub mod glb_meshopt;
pub mod gm_api;
pub mod portal;
pub mod private;
pub mod static_serve;

pub use gateway::{router, Gateway, PeerAddr};
pub use portal::LiveMatchDTO;

use axum::{
    extract::ws::WebSocket,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use pb_db::{APIError, DbError};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type WsAcceptor = Arc<dyn Fn(WebSocket, String) -> BoxFuture<'static, ()> + Send + Sync>;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReloadShopResult {
    pub goods: usize,
    pub items: usize,
    pub notified: usize,
}

/// Hooks implemented by the game server (`pb-game` + `pb-auth`) and invoked by `pb-web`.
pub trait GameWebHooks: Send + Sync {
    /// Returns a WebSocket acceptor for `/tcp?target=<name>` (`auth`, `auth-bot`, `game1..gameN`).
    fn ws_acceptor(&self, _target: &str) -> Option<WsAcceptor> {
        None
    }

    /// Lists dynamically registered `/tcp` targets for `/health`.
    fn ws_targets(&self) -> Vec<String> {
        Vec::new()
    }

    /// Kicks an online player from the game server. Returns `true` if a live session was kicked.
    fn kick_player(&self, _player_id: i64) -> bool {
        false
    }

    /// Pushes updated wallet / VIP tier to an online player session.
    fn sync_wallet(&self, _player_id: i64, _gold: i32, _cash: i32, _vip_tier: Option<i32>) {}

    /// Pushes updated wallet, medals, and title flags/slots to an online player session.
    #[allow(clippy::too_many_arguments)]
    fn sync_profile(
        &self,
        _player_id: i64,
        _gold: i32,
        _cash: i32,
        _ribbon: i32,
        _ensign: i32,
        _medal: i32,
        _master: i32,
        _title_flags: Option<u64>,
        _title_slots: Option<i32>,
    ) {
    }

    /// Grants a timed item (in seconds) to an online player session. Returns `(handled, ok)`.
    fn grant_item_live(
        &self,
        _player_id: i64,
        _item_id: i32,
        _name: &str,
        _dur_sec: u32,
    ) -> (bool, bool) {
        (false, false)
    }

    /// Handles an anti-cheat detection report from dedicated match server or internal webhook.
    fn on_ac_report(&self, _player_id: i64, _room_key: &str, _slot: i32, _reason: &str) {}

    /// Returns `(matches, online_players_count)` for `/api/live-matches` and `/api/gm/overview`.
    fn live_matches(&self) -> (Vec<LiveMatchDTO>, usize) {
        (Vec::new(), 0)
    }

    /// Returns optional simulation / bot fleet statistics for `/api/sim/stats`.
    fn sim_stats(&self) -> Option<serde_json::Value> {
        None
    }

    /// Synchronizes live player account fields modified by the GM panel.
    fn sync_account_live(
        &self,
        _player_id: i64,
        _rank: Option<i32>,
        _exp: Option<i32>,
        _access_level: Option<i32>,
        _nickname: Option<&str>,
    ) {
    }

    /// Grants a permanent (`equip=3`) or durable (`equip=1`) item to an online player from GM panel.
    /// Returns `(handled, ok)`.
    fn grant_gm_item_live(
        &self,
        _player_id: i64,
        _item_id: i32,
        _name: &str,
        _equip: i32,
        _count: u32,
    ) -> (bool, bool) {
        (false, false)
    }

    /// Removes an inventory item from an online player session.
    fn remove_item_live(&self, _player_id: i64, _object_id: i64) {}

    /// Reloads the live `ShopStore` and pushes updated shop catalog packets to online players.
    fn reload_shop_live<'a>(&'a self) -> BoxFuture<'a, ReloadShopResult> {
        Box::pin(async { ReloadShopResult::default() })
    }

    /// Broadcasts a global GM announcement to all online players; returns recipient count.
    fn broadcast_announcement(&self, _msg: &str) -> usize {
        0
    }

    /// Returns the set of currently online player IDs.
    fn online_players(&self) -> HashSet<i64> {
        HashSet::new()
    }
}

/// Default no-op `GameWebHooks` used for standalone testing or portal-only mode.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopGameWebHooks;

impl GameWebHooks for NoopGameWebHooks {}

/// HTTP error response rendered as `{"error": "..."}`.
#[derive(Debug, Clone)]
pub struct WebError {
    pub status: StatusCode,
    pub message: String,
}

impl WebError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, message)
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, message)
    }

    pub fn too_many_requests(message: impl Into<String>) -> Self {
        Self::new(StatusCode::TOO_MANY_REQUESTS, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, message)
    }
}

impl IntoResponse for WebError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({ "error": self.message })),
        )
            .into_response()
    }
}

impl From<APIError> for WebError {
    fn from(e: APIError) -> Self {
        let status = StatusCode::from_u16(e.status).unwrap_or(StatusCode::BAD_REQUEST);
        Self {
            status,
            message: e.message,
        }
    }
}

impl From<DbError> for WebError {
    fn from(e: DbError) -> Self {
        match e {
            DbError::Api(ae) => ae.into(),
            other => {
                tracing::error!("[pb-web] database error: {other}");
                Self::internal("internal error")
            }
        }
    }
}

impl From<tokio_postgres::Error> for WebError {
    fn from(e: tokio_postgres::Error) -> Self {
        tracing::error!("[pb-web] postgres error: {e}");
        Self::internal("internal error")
    }
}

impl From<deadpool_postgres::PoolError> for WebError {
    fn from(e: deadpool_postgres::PoolError) -> Self {
        tracing::error!("[pb-web] pool error: {e}");
        Self::internal("internal error")
    }
}

pub type WebResult<T> = Result<T, WebError>;
