use base64::Engine as _;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

use crate::net::asset_resolver::{
    load_local_storage, load_session_storage, remove_session_storage, save_local_storage,
    save_session_storage,
};
use crate::state::{
    CommunityReport, LiveMatchEntry, MobileHudLayout, PlaytimeRewardProgress, PrivateHubStatus,
    RankingEntry, RankingSort,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountApiResult {
    pub token: String,
    #[serde(default)]
    pub player_id: String,
    #[serde(default)]
    pub nickname: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeEntry {
    #[serde(default)]
    pub id: u16,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub gateway: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ApiErrorBody {
    #[serde(default)]
    error: String,
    #[serde(default)]
    message: String,
}

#[derive(Debug, Clone, Deserialize)]
struct PrivateActionResponse {
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    gold: Option<u32>,
    #[serde(default)]
    cash: Option<u32>,
    #[serde(default)]
    vip_tier: Option<u8>,
}

#[derive(Debug, Clone)]
pub enum RestOutcome {
    AuthOk {
        username: String,
        result: AccountApiResult,
    },
    AuthErr(String),
    Nodes(Vec<NodeEntry>),
    Ranking(Vec<RankingEntry>),
    LiveMatches(Vec<LiveMatchEntry>),
    Reports(Vec<CommunityReport>),
    ReportSubmitted(String),
    PrivateStatus(PrivateHubStatus),
    PrivateActionOk {
        message: String,
        gold: Option<u32>,
        cash: Option<u32>,
        vip_tier: Option<u8>,
    },
    PrivateActionErr(String),
    Playtime(PlaytimeRewardProgress),
    HudConfigLoaded(MobileHudLayout),
    HudConfigSaved,
    HttpPingMs(u32),
}

#[derive(Resource, Clone)]
pub struct RestClient {
    pub base_url: String,
    pub device_id: String,
    pub inbox: Arc<Mutex<Vec<RestOutcome>>>,
}

impl Default for RestClient {
    fn default() -> Self {
        Self {
            base_url: default_http_base(),
            device_id: get_or_create_device_id(),
            inbox: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

pub fn default_http_base() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(win) = web_sys::window() {
            let loc = win.location();
            let search = loc.search().unwrap_or_default();
            if let Some(gw) = query_param(&search, "gw") {
                return gw
                    .replace("wss://", "https://")
                    .replace("ws://", "http://")
                    .trim_end_matches('/')
                    .to_string();
            }
            let proto = loc.protocol().unwrap_or_else(|_| "http:".to_string());
            let host = loc.hostname().unwrap_or_else(|_| "127.0.0.1".to_string());
            let port = loc.port().unwrap_or_default();
            if proto == "https:" {
                return format!("https://{host}");
            }
            if port.is_empty() || port == "80" {
                return format!("http://{host}:8090");
            }
            return format!("http://{host}:8090");
        }
        "http://127.0.0.1:8090".to_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Ok(v) = std::env::var("PB_API_URL") {
            let t = v.trim().trim_end_matches('/');
            if !t.is_empty() {
                return t.to_string();
            }
        }
        "http://127.0.0.1:8090".to_string()
    }
}

pub fn default_ws_base(http_base: &str) -> String {
    if let Some(rest) = http_base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = http_base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        http_base.to_string()
    }
}

#[cfg(target_arch = "wasm32")]
fn query_param(search: &str, key: &str) -> Option<String> {
    let q = search.strip_prefix('?').unwrap_or(search);
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn fnv1a_hex(input: &str) -> String {
    let mut h: u32 = 0x811c9dc5;
    for b in input.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    format!("{h:08x}")
}

pub fn get_or_create_device_id() -> String {
    if let Some(saved) = load_local_storage("pb.deviceId") {
        let trimmed = saved.trim();
        if trimmed.starts_with("web-") || trimmed.starts_with("native-") {
            return trimmed.to_string();
        }
    }
    let mut rnd = [0u8; 8];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut rnd);
    let mut hex = String::with_capacity(16);
    for b in rnd {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    #[cfg(target_arch = "wasm32")]
    let trait_src = web_sys::window()
        .and_then(|w| w.navigator().user_agent().ok())
        .unwrap_or_else(|| "wasm-client".to_string());
    #[cfg(not(target_arch = "wasm32"))]
    let trait_src = format!(
        "native-{}-{}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );

    #[cfg(target_arch = "wasm32")]
    let id = format!("web-{hex}-{}", fnv1a_hex(&trait_src));
    #[cfg(not(target_arch = "wasm32"))]
    let id = format!("native-{hex}-{}", fnv1a_hex(&trait_src));

    save_local_storage("pb.deviceId", &id);
    id
}

pub fn remember_username(username: &str) {
    save_local_storage("pb.lastUsername", username);
}

pub fn remembered_username() -> String {
    load_local_storage("pb.lastUsername").unwrap_or_default()
}

pub fn save_session(res: &AccountApiResult, username: &str) {
    if let Ok(json) = serde_json::to_string(res) {
        save_session_storage("pb.session", &json);
    }
    save_session_storage("pb.sessionUser", username);
}

pub fn load_saved_session() -> Option<(String, AccountApiResult)> {
    let raw = load_session_storage("pb.session")?;
    let res: AccountApiResult = serde_json::from_str(&raw).ok()?;
    if res.token.is_empty() {
        return None;
    }
    let user = load_session_storage("pb.sessionUser").unwrap_or_else(|| res.nickname.clone());
    Some((user, res))
}

pub fn clear_saved_session() {
    remove_session_storage("pb.session");
    remove_session_storage("pb.sessionUser");
}

pub fn decode_token_b64(token_b64: &str) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(token_b64.trim())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
fn spawn_async<F>(fut: F)
where
    F: std::future::Future<Output = ()> + 'static,
{
    wasm_bindgen_futures::spawn_local(fut);
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_async<F>(fut: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    let rt = RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime")
    });
    rt.spawn(fut);
}

fn push_outcome(inbox: &Arc<Mutex<Vec<RestOutcome>>>, item: RestOutcome) {
    if let Ok(mut g) = inbox.lock() {
        g.push(item);
    }
}

impl RestClient {
    pub fn drain(&self) -> Vec<RestOutcome> {
        if let Ok(mut g) = self.inbox.lock() {
            std::mem::take(&mut *g)
        } else {
            Vec::new()
        }
    }

    pub fn login(&self, username: String, password: String) {
        let url = format!("{}/api/login", self.base_url);
        let did = self.device_id.clone();
        let inbox = self.inbox.clone();
        spawn_async(async move {
            let client = reqwest::Client::new();
            let body = serde_json::json!({
                "username": username,
                "password": password,
                "deviceId": did,
            });
            match client
                .post(&url)
                .header("X-Device-Id", &did)
                .json(&body)
                .send()
                .await
            {
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    if status.is_success() {
                        match serde_json::from_str::<AccountApiResult>(&text) {
                            Ok(parsed) => {
                                save_session(&parsed, &username);
                                remember_username(&username);
                                push_outcome(&inbox, RestOutcome::AuthOk { username, result: parsed });
                            }
                            Err(e) => push_outcome(
                                &inbox,
                                RestOutcome::AuthErr(format!("Respons login tidak valid: {e}")),
                            ),
                        }
                    } else {
                        let msg = serde_json::from_str::<ApiErrorBody>(&text)
                            .ok()
                            .map(|b| if !b.error.is_empty() { b.error } else { b.message })
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| format!("Login gagal (HTTP {})", status.as_u16()));
                        push_outcome(&inbox, RestOutcome::AuthErr(msg));
                    }
                }
                Err(e) => push_outcome(
                    &inbox,
                    RestOutcome::AuthErr(format!("Tidak dapat terhubung ke server: {e}")),
                ),
            }
        });
    }

    pub fn register(&self, username: String, password: String, email: String) {
        let url = format!("{}/api/register", self.base_url);
        let did = self.device_id.clone();
        let inbox = self.inbox.clone();
        spawn_async(async move {
            let client = reqwest::Client::new();
            let body = serde_json::json!({
                "username": username,
                "password": password,
                "email": email,
                "deviceId": did,
            });
            match client
                .post(&url)
                .header("X-Device-Id", &did)
                .json(&body)
                .send()
                .await
            {
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    if status.is_success() {
                        match serde_json::from_str::<AccountApiResult>(&text) {
                            Ok(parsed) => {
                                save_session(&parsed, &username);
                                remember_username(&username);
                                push_outcome(&inbox, RestOutcome::AuthOk { username, result: parsed });
                            }
                            Err(e) => push_outcome(
                                &inbox,
                                RestOutcome::AuthErr(format!("Respons daftar tidak valid: {e}")),
                            ),
                        }
                    } else {
                        let msg = serde_json::from_str::<ApiErrorBody>(&text)
                            .ok()
                            .map(|b| if !b.error.is_empty() { b.error } else { b.message })
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| format!("Pendaftaran gagal (HTTP {})", status.as_u16()));
                        push_outcome(&inbox, RestOutcome::AuthErr(msg));
                    }
                }
                Err(e) => push_outcome(
                    &inbox,
                    RestOutcome::AuthErr(format!("Tidak dapat terhubung ke server: {e}")),
                ),
            }
        });
    }

    pub fn fetch_nodes(&self) {
        let url = format!("{}/api/nodes", self.base_url);
        let inbox = self.inbox.clone();
        spawn_async(async move {
            if let Ok(resp) = reqwest::get(&url).await {
                if resp.status().is_success() {
                    if let Ok(v) = resp.json::<serde_json::Value>().await {
                        let nodes = v
                            .get("nodes")
                            .and_then(|n| serde_json::from_value::<Vec<NodeEntry>>(n.clone()).ok())
                            .or_else(|| serde_json::from_value::<Vec<NodeEntry>>(v).ok())
                            .unwrap_or_default();
                        push_outcome(&inbox, RestOutcome::Nodes(nodes));
                    }
                }
            }
        });
    }

    pub fn fetch_ranking(&self, sort: RankingSort) {
        let sort_key = match sort {
            RankingSort::Exp => "exp",
            RankingSort::Kills => "kills",
            RankingSort::Wins => "wins",
            RankingSort::Headshots => "hs",
        };
        let url = format!("{}/api/ranking?sort={sort_key}&limit=50", self.base_url);
        let inbox = self.inbox.clone();
        spawn_async(async move {
            if let Ok(resp) = reqwest::get(&url).await {
                if resp.status().is_success() {
                    if let Ok(v) = resp.json::<serde_json::Value>().await {
                        let rows = v
                            .get("players")
                            .and_then(|p| serde_json::from_value::<Vec<RankingEntry>>(p.clone()).ok())
                            .unwrap_or_default();
                        push_outcome(&inbox, RestOutcome::Ranking(rows));
                    }
                }
            }
        });
    }

    pub fn fetch_live_matches(&self) {
        let url = format!("{}/api/live-matches", self.base_url);
        let inbox = self.inbox.clone();
        spawn_async(async move {
            if let Ok(resp) = reqwest::get(&url).await {
                if resp.status().is_success() {
                    if let Ok(v) = resp.json::<serde_json::Value>().await {
                        let rows = v
                            .get("matches")
                            .or_else(|| v.get("rooms"))
                            .and_then(|m| serde_json::from_value::<Vec<LiveMatchEntry>>(m.clone()).ok())
                            .unwrap_or_default();
                        push_outcome(&inbox, RestOutcome::LiveMatches(rows));
                    }
                }
            }
        });
    }

    pub fn fetch_reports(&self, token_b64: &str) {
        let url = format!("{}/api/reports", self.base_url);
        let tok = token_b64.to_string();
        let inbox = self.inbox.clone();
        spawn_async(async move {
            let client = reqwest::Client::new();
            let mut req = client.get(&url);
            if !tok.is_empty() {
                req = req.bearer_auth(&tok);
            }
            if let Ok(resp) = req.send().await {
                if resp.status().is_success() {
                    if let Ok(v) = resp.json::<serde_json::Value>().await {
                        let rows = v
                            .get("reports")
                            .and_then(|r| serde_json::from_value::<Vec<CommunityReport>>(r.clone()).ok())
                            .unwrap_or_default();
                        push_outcome(&inbox, RestOutcome::Reports(rows));
                    }
                }
            }
        });
    }

    pub fn submit_report(
        &self,
        token_b64: &str,
        category: String,
        target_nick: String,
        map_name: String,
        description: String,
    ) {
        let url = format!("{}/api/reports", self.base_url);
        let tok = token_b64.to_string();
        let inbox = self.inbox.clone();
        spawn_async(async move {
            let client = reqwest::Client::new();
            let body = serde_json::json!({
                "category": category,
                "targetNick": target_nick,
                "mapName": map_name,
                "description": description,
            });
            let mut req = client.post(&url).json(&body);
            if !tok.is_empty() {
                req = req.bearer_auth(&tok);
            }
            match req.send().await {
                Ok(resp) if resp.status().is_success() => {
                    let msg = resp
                        .json::<PrivateActionResponse>()
                        .await
                        .ok()
                        .and_then(|r| r.message)
                        .unwrap_or_else(|| "Laporan berhasil dikirim.".to_string());
                    push_outcome(&inbox, RestOutcome::ReportSubmitted(msg));
                }
                Ok(resp) => {
                    let err = format!("Gagal mengirim laporan (HTTP {})", resp.status().as_u16());
                    push_outcome(&inbox, RestOutcome::PrivateActionErr(err));
                }
                Err(e) => {
                    push_outcome(&inbox, RestOutcome::PrivateActionErr(format!("Error jaringan: {e}")));
                }
            }
        });
    }

    pub fn fetch_private_status(&self, token_b64: &str) {
        let url = format!("{}/api/private/status", self.base_url);
        let tok = token_b64.to_string();
        let inbox = self.inbox.clone();
        spawn_async(async move {
            if tok.is_empty() {
                return;
            }
            let client = reqwest::Client::new();
            if let Ok(resp) = client.get(&url).bearer_auth(&tok).send().await {
                if resp.status().is_success() {
                    if let Ok(st) = resp.json::<PrivateHubStatus>().await {
                        push_outcome(&inbox, RestOutcome::PrivateStatus(st));
                    }
                }
            }
        });
    }

    pub fn claim_daily_bonus(&self, token_b64: &str) {
        self.post_private_action(token_b64, "/api/private/daily", serde_json::json!({}));
    }

    pub fn claim_free_coin(&self, token_b64: &str) {
        self.post_private_action(token_b64, "/api/private/free-coin", serde_json::json!({}));
    }

    pub fn fetch_or_claim_playtime(&self, token_b64: &str, claim: bool) {
        let url = format!("{}/api/private/playtime", self.base_url);
        let tok = token_b64.to_string();
        let inbox = self.inbox.clone();
        spawn_async(async move {
            if tok.is_empty() {
                return;
            }
            let client = reqwest::Client::new();
            let req = if claim {
                client.post(&url).bearer_auth(&tok).json(&serde_json::json!({}))
            } else {
                client.get(&url).bearer_auth(&tok)
            };
            if let Ok(resp) = req.send().await {
                if resp.status().is_success() {
                    if let Ok(v) = resp.json::<serde_json::Value>().await {
                        let prog = PlaytimeRewardProgress {
                            minutes_played: v.get("minutesPlayed").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                            target_minutes: v.get("targetMinutes").and_then(|x| x.as_u64()).unwrap_or(30) as u32,
                            reward_label: v
                                .get("rewardLabel")
                                .and_then(|x| x.as_str())
                                .unwrap_or("Hadiah Playtime")
                                .to_string(),
                            claimable: v.get("claimable").and_then(|x| x.as_bool()).unwrap_or(false),
                            claimed: v.get("claimed").and_then(|x| x.as_bool()).unwrap_or(false),
                        };
                        push_outcome(&inbox, RestOutcome::Playtime(prog));
                    }
                }
            }
        });
    }

    pub fn buy_vip_tier(&self, token_b64: &str, tier: u8) {
        self.post_private_action(
            token_b64,
            "/api/private/vip/buy",
            serde_json::json!({ "tier": tier }),
        );
    }

    pub fn buy_vip_item(&self, token_b64: &str, item_id: u32) {
        self.post_private_action(
            token_b64,
            "/api/private/vip-item/buy",
            serde_json::json!({ "itemId": item_id }),
        );
    }

    pub fn buy_medals(&self, token_b64: &str, pack_id: String) {
        self.post_private_action(
            token_b64,
            "/api/private/medals/buy",
            serde_json::json!({ "packId": pack_id }),
        );
    }

    pub fn redeem_code(&self, token_b64: &str, code: String) {
        self.post_private_action(
            token_b64,
            "/api/private/redeem",
            serde_json::json!({ "code": code.trim().to_ascii_uppercase() }),
        );
    }

    pub fn load_hud_config(&self, token_b64: &str) {
        let url = format!("{}/api/private/hud-config", self.base_url);
        let tok = token_b64.to_string();
        let inbox = self.inbox.clone();
        spawn_async(async move {
            if tok.is_empty() {
                return;
            }
            let client = reqwest::Client::new();
            if let Ok(resp) = client.get(&url).bearer_auth(&tok).send().await {
                if resp.status().is_success() {
                    if let Ok(v) = resp.json::<serde_json::Value>().await {
                        let cfg_val = v.get("config").cloned().unwrap_or(v);
                        if let Ok(cfg) = serde_json::from_value::<MobileHudLayout>(cfg_val) {
                            push_outcome(&inbox, RestOutcome::HudConfigLoaded(cfg));
                        }
                    }
                }
            }
        });
    }

    pub fn save_hud_config(&self, token_b64: &str, layout: MobileHudLayout) {
        if let Ok(json) = serde_json::to_string(&layout) {
            save_local_storage("pb.vkm.hud.v1", &json);
        }
        let url = format!("{}/api/private/hud-config", self.base_url);
        let tok = token_b64.to_string();
        let inbox = self.inbox.clone();
        spawn_async(async move {
            if tok.is_empty() {
                push_outcome(&inbox, RestOutcome::HudConfigSaved);
                return;
            }
            let client = reqwest::Client::new();
            let body = serde_json::json!({ "config": layout });
            if let Ok(resp) = client.post(&url).bearer_auth(&tok).json(&body).send().await {
                if resp.status().is_success() {
                    push_outcome(&inbox, RestOutcome::HudConfigSaved);
                }
            }
        });
    }

    pub fn sample_http_ping(&self) {
        let url = format!("{}/api/ping", self.base_url);
        let inbox = self.inbox.clone();
        spawn_async(async move {
            let t0 = web_time::Instant::now();
            if let Ok(resp) = reqwest::get(&url).await {
                if resp.status().is_success() {
                    let rtt = t0.elapsed().as_millis().max(1) as u32;
                    push_outcome(&inbox, RestOutcome::HttpPingMs(rtt));
                }
            }
        });
    }

    fn post_private_action(&self, token_b64: &str, path: &str, body: serde_json::Value) {
        let url = format!("{}{path}", self.base_url);
        let tok = token_b64.to_string();
        let inbox = self.inbox.clone();
        spawn_async(async move {
            if tok.is_empty() {
                push_outcome(
                    &inbox,
                    RestOutcome::PrivateActionErr("Sesi login belum aktif.".to_string()),
                );
                return;
            }
            let client = reqwest::Client::new();
            match client.post(&url).bearer_auth(&tok).json(&body).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    if status.is_success() {
                        let parsed = serde_json::from_str::<PrivateActionResponse>(&text).ok();
                        push_outcome(
                            &inbox,
                            RestOutcome::PrivateActionOk {
                                message: parsed
                                    .as_ref()
                                    .and_then(|p| p.message.clone())
                                    .unwrap_or_else(|| "Berhasil diproses.".to_string()),
                                gold: parsed.as_ref().and_then(|p| p.gold),
                                cash: parsed.as_ref().and_then(|p| p.cash),
                                vip_tier: parsed.as_ref().and_then(|p| p.vip_tier),
                            },
                        );
                    } else {
                        let err = serde_json::from_str::<ApiErrorBody>(&text)
                            .ok()
                            .map(|b| if !b.error.is_empty() { b.error } else { b.message })
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| format!("Permintaan gagal (HTTP {})", status.as_u16()));
                        push_outcome(&inbox, RestOutcome::PrivateActionErr(err));
                    }
                }
                Err(e) => push_outcome(
                    &inbox,
                    RestOutcome::PrivateActionErr(format!("Kesalahan jaringan: {e}")),
                ),
            }
        });
    }
}
