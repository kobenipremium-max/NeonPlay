use crate::gateway::{client_ip, parse_json_body, Gateway, PeerAddr};
use crate::private::{
    builtin_redeem_codes, builtin_vip_catalog, cafe_benefit_name, count_unlocked_titles,
    effective_vip_catalog,
};
use crate::{WebError, WebResult};
use axum::{
    body::Bytes,
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{DateTime, Duration as ChronoDuration, NaiveDateTime, Utc};
use hmac::{Hmac, Mac};
use pb_db::{generate_token, hash_password, sanitize_device_id, verify_password};
use pb_shared::{
    convert_date, delete_player_vip, now_num, upsert_player_vip, ITEM_EQUIP_DURABLE,
    ITEM_EQUIP_PERMANENT, ITEM_EQUIP_TEMPORARY, PERMANENT_VIP_EXPIRATE,
};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use subtle::ConstantTimeEq;
use tokio_postgres::types::ToSql;

type HmacSha256 = Hmac<Sha256>;

pub const GM_LEVEL_MOD: i32 = 50;
pub const GM_LEVEL_ADMIN: i32 = 100;
const MONITOR_MAX_SAMPLES: usize = 8640; // 24h at 10s interval

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmActor {
    pub player_id: i64,
    pub username: String,
    pub nickname: String,
    pub access_level: i32,
    pub role_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GmTokenPayload {
    pid: i64,
    exp: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorServiceStatus {
    pub name: String,
    pub state: String,
    pub restarts: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorMatchSnapshot {
    pub up: bool,
    pub ms: f64,
    pub peers: usize,
    pub rooms: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorSample {
    pub time: f64,
    pub cpu_busy: f64,
    pub cpu_steal: f64,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disk_percent: f64,
    pub swap_used: u64,
    pub load: f64,
    pub cores: usize,
    pub https_sockets: u32,
    pub https_rtt_p95: f64,
    pub retransmits_delta: u64,
    pub listen_drops_delta: u64,
    pub rx_mbps: f64,
    pub tx_mbps: f64,
    pub match_info: MonitorMatchSnapshot,
    pub services: Vec<MonitorServiceStatus>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorHistoryPoint {
    pub time: f64,
    pub cpu: f64,
    pub steal: f64,
    pub retransmits: u64,
    pub listen_drops: u64,
    pub peers: usize,
    pub rooms: usize,
}

#[derive(Default)]
pub struct ServerMonitorState {
    last_cpu_total: u64,
    last_cpu_idle: u64,
    last_cpu_steal: u64,
    history: VecDeque<(MonitorSample, MonitorHistoryPoint)>,
}

impl ServerMonitorState {
    fn sample(&mut self, gw: &Gateway) -> MonitorSample {
        let now_sec = Utc::now().timestamp_millis() as f64 / 1000.0;
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);

        let (cpu_busy, cpu_steal) = self.read_proc_cpu();
        let (mem_total, mem_used, swap_used) = read_proc_mem();
        let load = read_proc_load();

        let (matches, online) = gw.live_matches();
        let rooms = matches.len();
        let peers = gw
            .match_srv
            .as_ref()
            .map(|_| online)
            .unwrap_or(online);

        let sample = MonitorSample {
            time: now_sec,
            cpu_busy,
            cpu_steal,
            mem_used,
            mem_total,
            disk_percent: 0.0,
            swap_used,
            load,
            cores,
            https_sockets: 0,
            https_rtt_p95: 0.0,
            retransmits_delta: 0,
            listen_drops_delta: 0,
            rx_mbps: 0.0,
            tx_mbps: 0.0,
            match_info: MonitorMatchSnapshot {
                up: true,
                ms: 0.5,
                peers,
                rooms,
            },
            services: vec![
                MonitorServiceStatus {
                    name: "pb-server".into(),
                    state: "active/running".into(),
                    restarts: 0,
                },
                MonitorServiceStatus {
                    name: "pb-match".into(),
                    state: if gw.match_srv.is_some() {
                        "active/running".into()
                    } else {
                        "external".into()
                    },
                    restarts: 0,
                },
                MonitorServiceStatus {
                    name: "postgresql@18-main".into(),
                    state: if gw.db.is_some() {
                        "active/running".into()
                    } else {
                        "unknown".into()
                    },
                    restarts: 0,
                },
            ],
        };

        let pt = MonitorHistoryPoint {
            time: now_sec,
            cpu: cpu_busy,
            steal: cpu_steal,
            retransmits: 0,
            listen_drops: 0,
            peers,
            rooms,
        };

        let should_push = self
            .history
            .back()
            .is_none_or(|(prev, _)| now_sec - prev.time >= 9.0);
        if should_push {
            self.history.push_back((sample.clone(), pt));
            while self.history.len() > MONITOR_MAX_SAMPLES {
                self.history.pop_front();
            }
        }
        sample
    }

    fn read_proc_cpu(&mut self) -> (f64, f64) {
        let Ok(raw) = std::fs::read_to_string("/proc/stat") else {
            return (0.0, 0.0);
        };
        let Some(first) = raw.lines().next() else {
            return (0.0, 0.0);
        };
        let vals: Vec<u64> = first
            .split_whitespace()
            .skip(1)
            .filter_map(|s| s.parse::<u64>().ok())
            .collect();
        if vals.len() < 4 {
            return (0.0, 0.0);
        }
        let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
        let steal = vals.get(7).copied().unwrap_or(0);
        let total: u64 = vals.iter().sum();

        let d_total = total.saturating_sub(self.last_cpu_total);
        let d_idle = idle.saturating_sub(self.last_cpu_idle);
        let d_steal = steal.saturating_sub(self.last_cpu_steal);

        self.last_cpu_total = total;
        self.last_cpu_idle = idle;
        self.last_cpu_steal = steal;

        if d_total == 0 {
            return (0.0, 0.0);
        }
        let busy = ((d_total.saturating_sub(d_idle)) as f64 / d_total as f64) * 100.0;
        let stl = (d_steal as f64 / d_total as f64) * 100.0;
        (busy.clamp(0.0, 100.0), stl.clamp(0.0, 100.0))
    }
}

fn read_proc_mem() -> (u64, u64, u64) {
    let Ok(raw) = std::fs::read_to_string("/proc/meminfo") else {
        return (0, 0, 0);
    };
    let mut mem_total = 0u64;
    let mut mem_avail = 0u64;
    let mut swap_total = 0u64;
    let mut swap_free = 0u64;
    for line in raw.lines() {
        let mut it = line.split_whitespace();
        let Some(key) = it.next() else { continue };
        let Some(val) = it.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        match key {
            "MemTotal:" => mem_total = val,
            "MemAvailable:" => mem_avail = val,
            "SwapTotal:" => swap_total = val,
            "SwapFree:" => swap_free = val,
            _ => {}
        }
    }
    (
        mem_total,
        mem_total.saturating_sub(mem_avail),
        swap_total.saturating_sub(swap_free),
    )
}

fn read_proc_load() -> f64 {
    let Ok(raw) = std::fs::read_to_string("/proc/loadavg") else {
        return 0.0;
    };
    raw.split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0)
}

pub fn gm_role_name(level: i32) -> &'static str {
    if level >= GM_LEVEL_ADMIN {
        "Admin / GameMaster"
    } else if level >= GM_LEVEL_MOD {
        "Moderator"
    } else {
        "Normal"
    }
}

pub fn issue_gm_token(secret: &[u8], pid: i64) -> Result<String, WebError> {
    let payload = GmTokenPayload {
        pid,
        exp: (Utc::now() + ChronoDuration::hours(24)).timestamp(),
    };
    let raw = serde_json::to_vec(&payload)
        .map_err(|_| WebError::internal("failed to serialize gm token"))?;
    let b64 = URL_SAFE_NO_PAD.encode(raw);
    let mut mac =
        HmacSha256::new_from_slice(secret).expect("HMAC-SHA256 accepts keys of any length");
    mac.update(b64.as_bytes());
    let sig = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(format!("gm.{b64}.{sig}"))
}

pub fn verify_gm_token(secret: &[u8], tok: &str) -> Option<i64> {
    let mut parts = tok.split('.');
    let prefix = parts.next()?;
    let b64 = parts.next()?;
    let sig_b64 = parts.next()?;
    if parts.next().is_some() || prefix != "gm" {
        return None;
    }

    let mut mac =
        HmacSha256::new_from_slice(secret).expect("HMAC-SHA256 accepts keys of any length");
    mac.update(b64.as_bytes());
    let expected = mac.finalize().into_bytes();
    let got_sig = URL_SAFE_NO_PAD.decode(sig_b64).ok()?;
    if got_sig.len() != expected.len() || got_sig.ct_eq(expected.as_slice()).unwrap_u8() != 1 {
        return None;
    }

    let raw = URL_SAFE_NO_PAD.decode(b64).ok()?;
    let payload: GmTokenPayload = serde_json::from_slice(&raw).ok()?;
    if payload.pid <= 0 || Utc::now().timestamp() > payload.exp {
        return None;
    }
    Some(payload.pid)
}

pub async fn auth_gm_account(
    gw: &Gateway,
    headers: &HeaderMap,
    min_level: i32,
) -> Result<GmActor, WebError> {
    let hdr = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let Some(raw_tok) = hdr.strip_prefix("Bearer ") else {
        return Err(WebError::unauthorized("Login GM diperlukan."));
    };
    let tok = raw_tok.trim();
    let Some(pid) = verify_gm_token(&gw.gm_secret, tok) else {
        return Err(WebError::unauthorized(
            "Sesi GM tidak valid atau sudah kedaluwarsa.",
        ));
    };
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let row = client
        .query_opt(
            "SELECT player_id, COALESCE(username,''), COALESCE(nickname,''), COALESCE(access_level,0)
               FROM accounts
              WHERE player_id = $1
              LIMIT 1",
            &[&pid],
        )
        .await?;
    let Some(r) = row else {
        return Err(WebError::unauthorized("Akun GM tidak ditemukan."));
    };
    let access_level: i32 = r.get(3);
    if access_level < GM_LEVEL_MOD {
        return Err(WebError::forbidden(
            "Akses ditolak: akun ini bukan Moderator/Admin.",
        ));
    }
    if access_level < min_level {
        return Err(WebError::forbidden(
            "Fitur ini khusus Admin / GameMaster (access_level 100).",
        ));
    }
    Ok(GmActor {
        player_id: r.get(0),
        username: r.get(1),
        nickname: r.get(2),
        access_level,
        role_name: gm_role_name(access_level).to_string(),
    })
}

async fn write_gm_audit(
    gw: &Gateway,
    actor: &GmActor,
    action: &str,
    target: &str,
    detail: &str,
) {
    let Some(db) = &gw.db else {
        return;
    };
    let Ok(client) = db.pool.get().await else {
        return;
    };
    let _ = client
        .execute(
            "INSERT INTO pb_gm_audit_log (actor_id, actor_nick, actor_level, action, target, detail)
             VALUES ($1, $2, $3, $4, $5, $6)",
            &[
                &actor.player_id,
                &actor.nickname,
                &actor.access_level,
                &action,
                &target,
                &detail,
            ],
        )
        .await;
}

fn fmt_naive_rfc3339(dt: NaiveDateTime) -> String {
    DateTime::<Utc>::from_naive_utc_and_offset(dt, Utc).to_rfc3339()
}

pub async fn handle_gm_login(
    State(gw): State<Arc<Gateway>>,
    PeerAddr(peer): PeerAddr,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let ip = client_ip(&gw.cfg, &headers, peer);
    if gw.is_rate_limited(&format!("gmlogin:{ip}")) {
        return Err(WebError::too_many_requests(
            "Terlalu banyak percobaan login. Tunggu 1 menit.",
        ));
    }
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        username: String,
        #[serde(default)]
        password: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let uname = body.username.trim();
    if uname.is_empty() || body.password.is_empty() {
        return Err(WebError::bad_request("Username dan password wajib diisi."));
    }
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let cred_row = client
        .query_opt(
            "SELECT password_hash FROM account_api_credentials WHERE username = $1",
            &[&uname],
        )
        .await?;
    let Some(cr) = cred_row else {
        return Err(WebError::unauthorized("Username atau password salah."));
    };
    let stored_hash: String = cr.get(0);
    if !verify_password(&body.password, &stored_hash) {
        return Err(WebError::unauthorized("Username atau password salah."));
    }

    let acc_row = client
        .query_opt(
            "SELECT player_id, COALESCE(username,''), COALESCE(nickname,''), COALESCE(access_level,0)
               FROM accounts
              WHERE username = $1
              LIMIT 1",
            &[&uname],
        )
        .await?;
    let Some(ar) = acc_row else {
        return Err(WebError::unauthorized("Akun tidak ditemukan."));
    };
    let access_level: i32 = ar.get(3);
    if access_level < GM_LEVEL_MOD {
        return Err(WebError::forbidden(
            "Akun ini tidak memiliki akses Moderator atau Admin.",
        ));
    }
    let actor = GmActor {
        player_id: ar.get(0),
        username: ar.get(1),
        nickname: ar.get(2),
        access_level,
        role_name: gm_role_name(access_level).to_string(),
    };
    let tok = issue_gm_token(&gw.gm_secret, actor.player_id)?;
    write_gm_audit(&gw, &actor, "gm.login", &actor.nickname, &format!("ip={ip}")).await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "token": tok,
            "actor": actor,
        })),
    )
        .into_response())
}

pub async fn handle_gm_me(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "actor": actor })),
    )
        .into_response())
}

pub async fn handle_gm_overview(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    let client = db.pool.get().await?;

    let total_accounts: i64 = client
        .query_one("SELECT count(*) FROM accounts", &[])
        .await
        .map(|r| r.get(0))
        .unwrap_or(0);
    let total_clans: i64 = client
        .query_one("SELECT count(*) FROM system_clan", &[])
        .await
        .map(|r| r.get(0))
        .unwrap_or(0);
    let active_bans: i64 = client
        .query_one(
            "SELECT count(DISTINCT player_id) FROM base_ban_history WHERE expire_date > now() AND type <> 'MUTE'",
            &[],
        )
        .await
        .map(|r| r.get(0))
        .unwrap_or(0);
    let open_reports: i64 = client
        .query_one(
            "SELECT count(*) FROM pb_community_reports WHERE status = 'open'",
            &[],
        )
        .await
        .map(|r| r.get(0))
        .unwrap_or(0);
    let shop_items: i64 = client
        .query_one(
            "SELECT count(*) FROM system_shop WHERE item_visible = true",
            &[],
        )
        .await
        .map(|r| r.get(0))
        .unwrap_or(0);

    let (matches, online) = gw.live_matches();
    let active_rooms = matches.len();

    let mut audit_rows: Vec<serde_json::Value> = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT id, actor_id, actor_nick, actor_level, action, target, detail, created_at
               FROM pb_gm_audit_log
              ORDER BY id DESC
              LIMIT 12",
            &[],
        )
        .await
    {
        for r in rows {
            let ts: DateTime<Utc> = r.get(7);
            audit_rows.push(serde_json::json!({
                "id": r.get::<_, i64>(0),
                "actorId": r.get::<_, i64>(1),
                "actorNick": r.get::<_, String>(2),
                "actorLevel": r.get::<_, i32>(3),
                "action": r.get::<_, String>(4),
                "target": r.get::<_, String>(5),
                "detail": r.get::<_, String>(6),
                "createdAt": ts.to_rfc3339(),
            }));
        }
    }

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "stats": {
                "totalAccounts": total_accounts,
                "onlinePlayers": online,
                "activeRooms": active_rooms,
                "totalClans": total_clans,
                "activeBans": active_bans,
                "openReports": open_reports,
                "shopItems": shop_items,
            },
            "matches": matches,
            "audit": audit_rows,
        })),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct MonitorQuery {
    #[serde(default)]
    pub window: Option<f64>,
    #[serde(default)]
    pub after: Option<f64>,
}

pub async fn handle_gm_server_monitor(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Query(q): Query<MonitorQuery>,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let window = q.window.unwrap_or(900.0).clamp(60.0, 86400.0);
    let after = q.after.unwrap_or(0.0);

    let mut mon = gw.monitor.lock();
    let latest = mon.sample(&gw);
    let now = latest.time;
    let min_time = (now - window).max(after);
    let history: Vec<MonitorHistoryPoint> = mon
        .history
        .iter()
        .filter(|(_, pt)| pt.time > min_time)
        .map(|(_, pt)| pt.clone())
        .collect();

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "now": now,
            "latest": {
                "time": latest.time,
                "cpu_busy": latest.cpu_busy,
                "cpu_steal": latest.cpu_steal,
                "mem_used": latest.mem_used,
                "mem_total": latest.mem_total,
                "disk_percent": latest.disk_percent,
                "swap_used": latest.swap_used,
                "load": latest.load,
                "cores": latest.cores,
                "https_sockets": latest.https_sockets,
                "https_rtt_p95": latest.https_rtt_p95,
                "retransmits_delta": latest.retransmits_delta,
                "listen_drops_delta": latest.listen_drops_delta,
                "rx_mbps": latest.rx_mbps,
                "tx_mbps": latest.tx_mbps,
                "match": latest.match_info,
                "services": latest.services,
            },
            "history": history,
        })),
    )
        .into_response())
}

pub async fn handle_gm_broadcast(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        message: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let msg = body.message.trim();
    if msg.is_empty() || msg.len() > 220 {
        return Err(WebError::bad_request(
            "Pesan broadcast wajib 1–220 karakter.",
        ));
    }
    let sent = gw.hooks.broadcast_announcement(&format!("[GM] {msg}"));
    write_gm_audit(&gw, &actor, "server.broadcast", "all", msg).await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "sent": sent,
            "message": format!("Broadcast terkirim ke {sent} pemain online."),
        })),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct ListPlayersQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub page: Option<i64>,
    #[serde(default)]
    pub limit: Option<i64>,
}

pub async fn handle_gm_list_players(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Query(query): Query<ListPlayersQuery>,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;

    let q = query.q.trim();
    let role = query.role.trim();
    let status = query.status.trim();
    let page = query.page.unwrap_or(1).max(1);
    let limit = query.limit.unwrap_or(25).clamp(1, 100);
    let offset = (page - 1) * limit;

    let online_set = gw.hooks.online_players();

    let mut conds: Vec<String> = vec!["1=1".to_string()];
    let mut params: Vec<Box<dyn ToSql + Sync + Send>> = Vec::new();
    let mut idx = 1usize;

    if !q.is_empty() {
        conds.push(format!(
            "(CAST(a.player_id AS text) = ${idx} OR LOWER(a.username) LIKE ${} OR LOWER(a.nickname) LIKE ${})",
            idx + 1,
            idx + 1
        ));
        params.push(Box::new(q.to_string()));
        params.push(Box::new(format!("%{}%", q.to_ascii_lowercase())));
        idx += 2;
    }

    match role {
        "normal" => conds.push("COALESCE(a.access_level,0) = 0".into()),
        "mod" => {
            conds.push("COALESCE(a.access_level,0) >= 50 AND COALESCE(a.access_level,0) < 100".into())
        }
        "gm" | "admin" => conds.push("COALESCE(a.access_level,0) >= 100".into()),
        "staff" => conds.push("COALESCE(a.access_level,0) >= 50".into()),
        _ => {}
    }

    if status == "banned" {
        conds.push("EXISTS (SELECT 1 FROM base_ban_history b WHERE (b.owner_id=a.player_id OR b.player_id=a.player_id) AND b.expire_date > now() AND b.type <> 'MUTE')".into());
    } else if status == "online" {
        let ids: Vec<i64> = online_set.iter().copied().collect();
        if ids.is_empty() {
            return Ok((
                StatusCode::OK,
                Json(serde_json::json!({
                    "ok": true,
                    "total": 0,
                    "page": page,
                    "limit": limit,
                    "players": [],
                })),
            )
                .into_response());
        }
        conds.push(format!("(a.online = true OR a.player_id = ANY(${idx}))"));
        params.push(Box::new(ids));
        idx += 1;
    }

    let order_sql = match query.sort.trim() {
        "name-asc" => "LOWER(COALESCE(a.nickname,'')) ASC, a.player_id ASC",
        "name-desc" => "LOWER(COALESCE(a.nickname,'')) DESC, a.player_id ASC",
        "id-asc" => "a.player_id ASC",
        _ => "a.access_level DESC, LOWER(COALESCE(a.nickname,'')) ASC, a.player_id ASC",
    };

    let where_clause = conds.join(" AND ");
    let client = db.pool.get().await?;
    let param_refs: Vec<&(dyn ToSql + Sync)> = params
        .iter()
        .map(|p| p.as_ref() as &(dyn ToSql + Sync))
        .collect();

    let count_sql = format!("SELECT count(*) FROM accounts a WHERE {where_clause}");
    let total: i64 = client.query_one(&count_sql, &param_refs).await?.get(0);

    let list_sql = format!(
        "SELECT a.player_id, COALESCE(a.username,''), COALESCE(a.nickname,''), COALESCE(a.rank,0),
                COALESCE(a.experience,0), COALESCE(a.gold,0), COALESCE(a.cash,0),
                COALESCE(a.pc_cafe,0), COALESCE(a.access_level,0), COALESCE(a.online,false),
                COALESCE(a.clan_id,0), COALESCE(c.name,''),
                COALESCE((SELECT MAX(b.expire_date) FROM base_ban_history b WHERE (b.owner_id=a.player_id OR b.player_id=a.player_id) AND b.expire_date > now() AND b.type <> 'MUTE'), '1970-01-01'::timestamp) AS ban_until
           FROM accounts a
           LEFT JOIN system_clan c ON c.id = a.clan_id
          WHERE {where_clause}
          ORDER BY {order_sql}
          LIMIT ${idx} OFFSET ${}",
        idx + 1
    );
    let mut list_refs: Vec<&(dyn ToSql + Sync)> = param_refs;
    list_refs.push(&limit);
    list_refs.push(&offset);

    let rows = client.query(&list_sql, &list_refs).await?;
    let mut players = Vec::with_capacity(rows.len());
    for r in rows {
        let pid: i64 = r.get(0);
        let acc_lvl: i32 = r.get(8);
        let db_online: bool = r.get(9);
        let ban_until_naive: NaiveDateTime = r.get(12);
        let ban_until = DateTime::<Utc>::from_naive_utc_and_offset(ban_until_naive, Utc);
        let banned = ban_until_naive.format("%Y").to_string().parse::<i32>().unwrap_or(1970) > 1975;
        players.push(serde_json::json!({
            "playerId": pid,
            "username": r.get::<_, String>(1),
            "nickname": r.get::<_, String>(2),
            "rank": r.get::<_, i32>(3),
            "experience": r.get::<_, i32>(4),
            "gold": r.get::<_, i32>(5),
            "cash": r.get::<_, i32>(6),
            "vipTier": r.get::<_, i32>(7),
            "accessLevel": acc_lvl,
            "roleName": gm_role_name(acc_lvl),
            "online": online_set.contains(&pid) || db_online,
            "clanId": r.get::<_, i32>(10),
            "clanName": r.get::<_, String>(11),
            "banned": banned,
            "banUntil": ban_until.to_rfc3339(),
        }));
    }

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "total": total,
            "page": page,
            "limit": limit,
            "players": players,
        })),
    )
        .into_response())
}

pub async fn handle_gm_create_player(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        username: String,
        #[serde(default)]
        password: String,
        #[serde(default)]
        nickname: String,
        #[serde(default)]
        access_level: i32,
        #[serde(default)]
        rank: i32,
        #[serde(default = "def_neg")]
        gold: i32,
        #[serde(default = "def_neg")]
        cash: i32,
        #[serde(default)]
        vip_tier: i32,
    }
    fn def_neg() -> i32 {
        -1
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let uname = body.username.trim();
    let nick = if body.nickname.trim().is_empty() {
        uname.to_string()
    } else {
        body.nickname.trim().to_string()
    };
    if uname.len() < 3 || uname.len() > 16 || body.password.len() < 6 {
        return Err(WebError::bad_request(
            "Username 3–16 karakter & password min. 6 karakter.",
        ));
    }
    let pw_hash =
        hash_password(&body.password).map_err(|_| WebError::internal("password hash error"))?;
    let gold = if body.gold < 0 { 25000 } else { body.gold };
    let cash = if body.cash < 0 { 5000 } else { body.cash };

    let mut client = db.pool.get().await?;
    let tx = client.transaction().await?;
    if tx
        .query_opt("SELECT 1 FROM accounts WHERE username=$1", &[&uname])
        .await?
        .is_some()
    {
        return Err(WebError::conflict("Username sudah terdaftar."));
    }
    tx.execute(
        "INSERT INTO account_api_credentials (username, password_hash) VALUES ($1, $2)
         ON CONFLICT (username) DO UPDATE SET password_hash=$2, updated_at=now()",
        &[&uname, &pw_hash],
    )
    .await?;

    let tok_full = generate_token();
    let acc_pw = &tok_full[..12];
    let email = format!("{uname}@webclient.local");
    let pid: i64 = tx
        .query_one(
            "INSERT INTO accounts (username, password, nickname, email, token, rank, gold, cash, pc_cafe, access_level)
             VALUES ($1, $2, $3, $4, '', $5, $6, $7, $8, $9)
             RETURNING player_id",
            &[&uname, &acc_pw, &nick, &email, &body.rank, &gold, &cash, &body.vip_tier, &body.access_level],
        )
        .await?
        .get(0);
    tx.commit().await?;

    if body.vip_tier > 0 {
        upsert_player_vip(
            &db.pool,
            pid,
            &cafe_benefit_name(body.vip_tier),
            PERMANENT_VIP_EXPIRATE,
        )
        .await;
    }
    write_gm_audit(
        &gw,
        &actor,
        "player.create",
        &format!("{pid}:{uname}"),
        &format!("role={} rank={}", body.access_level, body.rank),
    )
    .await;

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "ok": true,
            "playerId": pid,
            "message": format!("Akun {nick} (ID {pid}) berhasil dibuat."),
        })),
    )
        .into_response())
}

pub async fn handle_gm_get_player(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(pid): AxumPath<i64>,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    if pid <= 0 {
        return Err(WebError::bad_request("Player ID tidak valid."));
    }
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let row = client
        .query_opt(
            "SELECT COALESCE(a.username,''), COALESCE(a.nickname,''), COALESCE(a.email,''),
                    COALESCE(a.rank,0), COALESCE(a.experience,0), COALESCE(a.gold,0), COALESCE(a.cash,0),
                    COALESCE(a.pc_cafe,0), COALESCE(a.access_level,0), COALESCE(a.online,false),
                    COALESCE(a.clan_id,0), COALESCE(c.name,''),
                    COALESCE(a.ribbon,0), COALESCE(a.ensign,0), COALESCE(a.medal,0), COALESCE(a.master_medal,0)
               FROM accounts a
               LEFT JOIN system_clan c ON c.id = a.clan_id
              WHERE a.player_id = $1",
            &[&pid],
        )
        .await?;
    let Some(r) = row else {
        return Err(WebError::not_found("Pemain tidak ditemukan."));
    };

    let mut title_flags = 0i64;
    let mut title_slots = 1i32;
    if let Ok(Some(tr)) = client
        .query_opt(
            "SELECT COALESCE(flags,0), COALESCE(slots,1) FROM player_titles WHERE owner_id = $1",
            &[&pid],
        )
        .await
    {
        title_flags = tr.get(0);
        title_slots = tr.get(1);
    }

    let mut ban_reason = String::new();
    let mut ban_expire_str = "0001-01-01T00:00:00Z".to_string();
    let mut banned = false;
    if let Ok(Some(br)) = client
        .query_opt(
            "SELECT COALESCE(reason,''), expire_date
               FROM base_ban_history
              WHERE (owner_id=$1 OR player_id=$1) AND expire_date > now() AND type <> 'MUTE'
              ORDER BY object_id DESC LIMIT 1",
            &[&pid],
        )
        .await
    {
        banned = true;
        ban_reason = br.get(0);
        let exp: NaiveDateTime = br.get(1);
        ban_expire_str = fmt_naive_rfc3339(exp);
    }

    let mut mute_until_str = "0001-01-01T00:00:00Z".to_string();
    let mut muted = false;
    if let Ok(Some(mr)) = client
        .query_opt(
            "SELECT expire_date
               FROM base_ban_history
              WHERE (owner_id=$1 OR player_id=$1) AND expire_date > now() AND type = 'MUTE'
              ORDER BY object_id DESC LIMIT 1",
            &[&pid],
        )
        .await
    {
        muted = true;
        let exp: NaiveDateTime = mr.get(0);
        mute_until_str = fmt_naive_rfc3339(exp);
    }

    let online_set = gw.hooks.online_players();
    let mut items = Vec::new();
    if let Ok(item_rows) = client
        .query(
            "SELECT object_id, id, COALESCE(name,''), count, equip
               FROM player_items
              WHERE owner_id = $1
              ORDER BY object_id DESC
              LIMIT 300",
            &[&pid],
        )
        .await
    {
        for ir in item_rows {
            items.push(serde_json::json!({
                "objectId": ir.get::<_, i64>(0),
                "itemId": ir.get::<_, i32>(1),
                "name": ir.get::<_, String>(2),
                "count": ir.get::<_, i64>(3),
                "equip": ir.get::<_, i32>(4),
            }));
        }
    }

    let devices = db.player_devices(pid).await.unwrap_or_default();
    let acc_lvl: i32 = r.get(8);
    let db_online: bool = r.get(9);

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "player": {
                "playerId": pid,
                "username": r.get::<_, String>(0),
                "nickname": r.get::<_, String>(1),
                "email": r.get::<_, String>(2),
                "rank": r.get::<_, i32>(3),
                "experience": r.get::<_, i32>(4),
                "gold": r.get::<_, i32>(5),
                "cash": r.get::<_, i32>(6),
                "vipTier": r.get::<_, i32>(7),
                "accessLevel": acc_lvl,
                "roleName": gm_role_name(acc_lvl),
                "online": online_set.contains(&pid) || db_online,
                "clanId": r.get::<_, i32>(10),
                "clanName": r.get::<_, String>(11),
                "ribbon": r.get::<_, i32>(12),
                "ensign": r.get::<_, i32>(13),
                "medal": r.get::<_, i32>(14),
                "master": r.get::<_, i32>(15),
                "titleSlots": title_slots,
                "unlockedTitles": count_unlocked_titles(title_flags),
                "banned": banned,
                "banReason": ban_reason,
                "banUntil": ban_expire_str,
                "muted": muted,
                "muteUntil": mute_until_str,
            },
            "items": items,
            "devices": devices,
        })),
    )
        .into_response())
}

pub async fn handle_gm_update_player(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(pid): AxumPath<i64>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if pid <= 0 {
        return Err(WebError::bad_request("Player ID tidak valid."));
    }
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        nickname: String,
        #[serde(default)]
        rank: i32,
        #[serde(default)]
        experience: i32,
        #[serde(default)]
        gold: i32,
        #[serde(default)]
        cash: i32,
        #[serde(default)]
        vip_tier: i32,
        #[serde(default)]
        access_level: i32,
        #[serde(default)]
        ribbon: i32,
        #[serde(default)]
        ensign: i32,
        #[serde(default)]
        medal: i32,
        #[serde(default)]
        master: i32,
        #[serde(default)]
        unlock_all_titles: bool,
        #[serde(default)]
        new_password: Option<String>,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    if !(0..=59).contains(&body.rank) {
        return Err(WebError::bad_request("Rank harus antara 0–59."));
    }
    if !matches!(body.access_level, 0 | 50 | 100) {
        return Err(WebError::bad_request(
            "Role access_level harus 0 (Normal), 50 (Moderator), atau 100 (Admin/GM).",
        ));
    }
    if pid == actor.player_id && body.access_level < GM_LEVEL_ADMIN {
        return Err(WebError::bad_request(
            "Kamu tidak dapat menurunkan role Admin milikmu sendiri dari panel.",
        ));
    }
    let nick = body.nickname.trim();
    if nick.is_empty() {
        return Err(WebError::bad_request("Nickname tidak boleh kosong."));
    }

    let client = db.pool.get().await?;
    let row = client
        .query_opt(
            "UPDATE accounts
                SET nickname = $2, rank = $3, experience = $4, gold = $5, cash = $6,
                    pc_cafe = $7, access_level = $8, ribbon = $9, ensign = $10, medal = $11, master_medal = $12
              WHERE player_id = $1
              RETURNING COALESCE(username,'')",
            &[
                &pid,
                &nick,
                &body.rank,
                &body.experience,
                &body.gold,
                &body.cash,
                &body.vip_tier,
                &body.access_level,
                &body.ribbon,
                &body.ensign,
                &body.medal,
                &body.master,
            ],
        )
        .await?;
    let Some(r) = row else {
        return Err(WebError::not_found("Akun tidak ditemukan."));
    };
    let uname: String = r.get(0);

    if body.vip_tier > 0 {
        upsert_player_vip(
            &db.pool,
            pid,
            &cafe_benefit_name(body.vip_tier),
            PERMANENT_VIP_EXPIRATE,
        )
        .await;
    } else {
        delete_player_vip(&db.pool, pid).await;
    }

    if let Some(ref npw) = body.new_password {
        let pw = npw.trim();
        if !pw.is_empty() {
            if pw.len() < 6 {
                return Err(WebError::bad_request("Password baru minimal 6 karakter."));
            }
            if !uname.is_empty() {
                if let Ok(pw_hash) = hash_password(pw) {
                    let _ = client
                        .execute(
                            "INSERT INTO account_api_credentials (username, password_hash)
                             VALUES ($1, $2)
                             ON CONFLICT (username) DO UPDATE SET password_hash=$2, updated_at=now()",
                            &[&uname, &pw_hash],
                        )
                        .await;
                }
            }
        }
    }

    let mut title_flags_opt: Option<u64> = None;
    let mut title_slots_opt: Option<i32> = None;
    if body.unlock_all_titles {
        let all_flags: u64 = (1u64 << 45) - 2;
        let all_flags_i64 = all_flags as i64;
        let _ = client
            .execute(
                "INSERT INTO player_titles (owner_id, flags, slots)
                 VALUES ($1, $2, 3)
                 ON CONFLICT (owner_id) DO UPDATE SET flags = (player_titles.flags | $2), slots = GREATEST(player_titles.slots, 3)",
                &[&pid, &all_flags_i64],
            )
            .await;
        title_flags_opt = Some(all_flags);
        title_slots_opt = Some(3);
    }

    gw.hooks.sync_account_live(
        pid,
        Some(body.rank),
        Some(body.experience),
        Some(body.access_level),
        Some(nick),
    );
    gw.hooks
        .sync_wallet(pid, body.gold, body.cash, Some(body.vip_tier));
    gw.hooks.sync_profile(
        pid,
        body.gold,
        body.cash,
        body.ribbon,
        body.ensign,
        body.medal,
        body.master,
        title_flags_opt,
        title_slots_opt,
    );

    write_gm_audit(
        &gw,
        &actor,
        "player.update",
        &format!("{pid}:{nick}"),
        &format!(
            "role={} rank={} exp={} gold={} cash={} vip={}",
            body.access_level, body.rank, body.experience, body.gold, body.cash, body.vip_tier
        ),
    )
    .await;

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": format!("Data akun {nick} (ID {pid}) berhasil diperbarui."),
        })),
    )
        .into_response())
}

pub async fn handle_gm_delete_player(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(pid): AxumPath<i64>,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if pid <= 0 {
        return Err(WebError::bad_request("Player ID tidak valid."));
    }
    if pid == actor.player_id {
        return Err(WebError::bad_request("Tidak dapat menghapus akun sendiri."));
    }
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let row = client
        .query_opt(
            "SELECT COALESCE(username,''), COALESCE(nickname,''), COALESCE(access_level,0)
               FROM accounts WHERE player_id=$1",
            &[&pid],
        )
        .await?;
    let Some(r) = row else {
        return Err(WebError::not_found("Pemain tidak ditemukan."));
    };
    let uname: String = r.get(0);
    let nick: String = r.get(1);
    let lvl: i32 = r.get(2);
    if lvl >= GM_LEVEL_ADMIN {
        return Err(WebError::forbidden(
            "Turunkan role Admin menjadi Normal dulu sebelum menghapus akun.",
        ));
    }
    gw.hooks.kick_player(pid);
    for stmt in [
        "DELETE FROM player_items WHERE owner_id=$1",
        "DELETE FROM player_characters WHERE owner_id=$1",
        "DELETE FROM player_titles WHERE owner_id=$1",
        "DELETE FROM player_equipments WHERE owner_id=$1",
        "DELETE FROM player_configs WHERE owner_id=$1",
        "DELETE FROM pb_private_claims WHERE player_id=$1",
        "DELETE FROM auth_tokens WHERE player_id=$1",
        "DELETE FROM anticheat_detections WHERE player_id=$1",
        "DELETE FROM accounts WHERE player_id=$1",
    ] {
        let _ = client.execute(stmt, &[&pid]).await;
    }
    if !uname.is_empty() {
        let _ = client
            .execute(
                "DELETE FROM account_api_credentials WHERE username=$1",
                &[&uname],
            )
            .await;
    }
    write_gm_audit(
        &gw,
        &actor,
        "player.delete",
        &format!("{pid}:{nick}"),
        &format!("username={uname}"),
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": format!("Akun {nick} (ID {pid}) dihapus."),
        })),
    )
        .into_response())
}

pub async fn handle_gm_kick_player(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(pid): AxumPath<i64>,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let row = client
        .query_opt(
            "SELECT COALESCE(nickname,''), COALESCE(access_level,0) FROM accounts WHERE player_id=$1",
            &[&pid],
        )
        .await?;
    let Some(r) = row else {
        return Err(WebError::not_found("Pemain tidak ditemukan."));
    };
    let nick: String = r.get(0);
    let target_lvl: i32 = r.get(1);
    if target_lvl >= actor.access_level && pid != actor.player_id {
        return Err(WebError::forbidden(
            "Tidak bisa kick staf dengan level setara atau lebih tinggi.",
        ));
    }
    let kicked = gw.hooks.kick_player(pid);
    write_gm_audit(
        &gw,
        &actor,
        "player.kick",
        &format!("{pid}:{nick}"),
        &format!("online={kicked}"),
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "kicked": kicked,
            "message": format!("Kick dikirim ke {nick}."),
        })),
    )
        .into_response())
}

pub async fn handle_gm_ban_player(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(pid): AxumPath<i64>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        days: i32,
        #[serde(default)]
        reason: String,
        #[serde(default)]
        ban_device: bool,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let client = db.pool.get().await?;
    let row = client
        .query_opt(
            "SELECT COALESCE(nickname,''), COALESCE(access_level,0) FROM accounts WHERE player_id=$1",
            &[&pid],
        )
        .await?;
    let Some(r) = row else {
        return Err(WebError::not_found("Pemain tidak ditemukan."));
    };
    let nick: String = r.get(0);
    let target_lvl: i32 = r.get(1);
    if pid == actor.player_id || target_lvl >= actor.access_level {
        return Err(WebError::forbidden(
            "Tidak dapat mem-ban akun sendiri atau staf dengan level setara/lebih tinggi.",
        ));
    }

    let now = Utc::now();
    let (ban_type, dur) = if body.days > 0 {
        ("NORMAL", ChronoDuration::days(i64::from(body.days)))
    } else {
        ("PERMANENT", ChronoDuration::days(36500))
    };
    let reason = if body.reason.trim().is_empty() {
        "GM Panel Action"
    } else {
        body.reason.trim()
    };
    let start_naive = now.naive_utc();
    let expire_naive = (now + dur).naive_utc();
    let pid_str = pid.to_string();

    let oid: i64 = client
        .query_one(
            "INSERT INTO base_ban_history(owner_id, player_id, type, value, reason, start_date, expire_date)
             VALUES($1, $1, $2, $3, $4, $5, $6)
             RETURNING object_id",
            &[&pid, &ban_type, &pid_str, &reason, &start_naive, &expire_naive],
        )
        .await?
        .get(0);
    let _ = client
        .execute(
            "UPDATE accounts SET ban_object_id=$1 WHERE player_id=$2",
            &[&oid, &pid],
        )
        .await;

    let banned_devices = if body.ban_device {
        db.ban_device(pid, "", reason, &actor.nickname, body.days)
            .await
            .unwrap_or(0)
    } else {
        0
    };
    gw.hooks.kick_player(pid);

    write_gm_audit(
        &gw,
        &actor,
        "player.ban",
        &format!("{pid}:{nick}"),
        &format!(
            "type={ban_type} days={} device={}({banned_devices}) reason={reason}",
            body.days, body.ban_device
        ),
    )
    .await;

    let msg = if body.ban_device {
        format!("{nick} telah di-ban ({ban_type}) + {banned_devices} device diblokir.")
    } else {
        format!("{nick} telah di-ban ({ban_type}).")
    };
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "bannedDevices": banned_devices,
            "message": msg,
        })),
    )
        .into_response())
}

pub async fn handle_gm_unban_player(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(pid): AxumPath<i64>,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let now_naive = Utc::now().naive_utc();
    let _ = client
        .execute(
            "UPDATE base_ban_history SET expire_date=$2 WHERE (owner_id=$1 OR player_id=$1) AND expire_date > $2 AND type <> 'MUTE'",
            &[&pid, &now_naive],
        )
        .await;
    let _ = client
        .execute("UPDATE accounts SET ban_object_id=0 WHERE player_id=$1", &[&pid])
        .await;
    let _ = db.unban_player_devices(pid).await;
    write_gm_audit(&gw, &actor, "player.unban", &format!("pid={pid}"), "").await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": "Status ban akun & device pemain berhasil dicabut.",
        })),
    )
        .into_response())
}

pub async fn handle_gm_mute_player(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(pid): AxumPath<i64>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        minutes: i32,
        #[serde(default)]
        reason: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let client = db.pool.get().await?;
    let now = Utc::now();
    let now_naive = now.naive_utc();

    if body.minutes <= 0 {
        let _ = client
            .execute(
                "UPDATE base_ban_history SET expire_date=$2 WHERE (owner_id=$1 OR player_id=$1) AND type='MUTE' AND expire_date > $2",
                &[&pid, &now_naive],
            )
            .await;
        write_gm_audit(&gw, &actor, "player.unmute", &format!("pid={pid}"), "").await;
        return Ok((
            StatusCode::OK,
            Json(serde_json::json!({ "ok": true, "message": "Mute chat pemain dicabut." })),
        )
            .into_response());
    }

    let reason = if body.reason.trim().is_empty() {
        "GM Chat Mute"
    } else {
        body.reason.trim()
    };
    let pid_str = pid.to_string();
    let exp_naive = (now + ChronoDuration::minutes(i64::from(body.minutes))).naive_utc();
    client
        .execute(
            "INSERT INTO base_ban_history(owner_id, player_id, type, value, reason, start_date, expire_date)
             VALUES($1, $1, 'MUTE', $2, $3, $4, $5)",
            &[&pid, &pid_str, &reason, &now_naive, &exp_naive],
        )
        .await?;
    write_gm_audit(
        &gw,
        &actor,
        "player.mute",
        &format!("pid={pid}"),
        &format!("minutes={}", body.minutes),
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": format!("Pemain di-mute selama {} menit.", body.minutes),
        })),
    )
        .into_response())
}

pub async fn handle_gm_grant_player_item(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(pid): AxumPath<i64>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        item_id: i32,
        #[serde(default)]
        name: String,
        #[serde(default)]
        equip: i32,
        #[serde(default)]
        days: i32,
        #[serde(default)]
        count: i64,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    if body.item_id <= 0 {
        return Err(WebError::bad_request("Item ID wajib diisi (> 0)."));
    }
    let client = db.pool.get().await?;
    let mut name = body.name.trim().to_string();
    if name.is_empty() {
        if let Ok(Some(r)) = client
            .query_opt(
                "SELECT COALESCE(item_name,'') FROM system_shop WHERE item_id=$1 LIMIT 1",
                &[&body.item_id],
            )
            .await
        {
            name = r.get(0);
        }
        if name.is_empty() {
            name = format!("Item #{}", body.item_id);
        }
    }
    let equip = if body.equip == ITEM_EQUIP_PERMANENT {
        ITEM_EQUIP_PERMANENT
    } else {
        ITEM_EQUIP_DURABLE
    };
    let count: u32 = if equip == ITEM_EQUIP_PERMANENT {
        1
    } else if body.count > 0 {
        body.count as u32
    } else {
        (body.days.max(1) as u32).saturating_mul(86400)
    };

    let (handled, ok) = gw
        .hooks
        .grant_gm_item_live(pid, body.item_id, &name, equip, count);
    if handled {
        if !ok {
            return Err(WebError::internal(
                "Gagal memberikan item ke player online.",
            ));
        }
    } else {
        let existing = client
            .query_opt(
                "SELECT object_id, equip, count FROM player_items WHERE owner_id=$1 AND id=$2 LIMIT 1",
                &[&pid, &body.item_id],
            )
            .await?;
        match existing {
            None => {
                let cnt = i64::from(count);
                client
                    .execute(
                        "INSERT INTO player_items(owner_id, id, name, count, equip) VALUES($1, $2, $3, $4, $5)",
                        &[&pid, &body.item_id, &name, &cnt, &equip],
                    )
                    .await?;
            }
            Some(r) => {
                let oid: i64 = r.get(0);
                let ex_eq: i32 = r.get(1);
                let ex_cnt: i64 = r.get(2);
                if equip == ITEM_EQUIP_PERMANENT {
                    client
                        .execute(
                            "UPDATE player_items SET equip=3, count=1 WHERE object_id=$1",
                            &[&oid],
                        )
                        .await?;
                } else if ex_eq == ITEM_EQUIP_DURABLE {
                    let delta = i64::from(count);
                    client
                        .execute(
                            "UPDATE player_items SET count=count+$1 WHERE object_id=$2",
                            &[&delta, &oid],
                        )
                        .await?;
                } else if ex_eq == ITEM_EQUIP_TEMPORARY {
                    let now = gw.cfg.now();
                    let mut exact = convert_date(&ex_cnt.to_string(), now.timezone());
                    if exact < now {
                        exact = now;
                    }
                    let next_dt = exact + ChronoDuration::seconds(i64::from(count));
                    let next = i64::from(now_num(&next_dt, "yyMMddHHmm"));
                    client
                        .execute(
                            "UPDATE player_items SET count=$1 WHERE object_id=$2",
                            &[&next, &oid],
                        )
                        .await?;
                }
            }
        }
    }

    write_gm_audit(
        &gw,
        &actor,
        "player.grant_item",
        &format!("pid={pid}"),
        &format!(
            "item={} ({name}) equip={equip} count={count}",
            body.item_id
        ),
    )
    .await;

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": format!("{name} berhasil dikirim ke inventori pemain!"),
        })),
    )
        .into_response())
}

pub async fn handle_gm_update_player_item(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath((pid, oid)): AxumPath<(i64, i64)>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if pid <= 0 || oid <= 0 {
        return Err(WebError::bad_request("ID tidak valid."));
    }
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        equip: i32,
        #[serde(default)]
        count: i64,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    if !(1..=3).contains(&body.equip) {
        return Err(WebError::bad_request(
            "Equip harus 1 (Durable), 2 (Temporary), atau 3 (Permanent).",
        ));
    }
    let client = db.pool.get().await?;
    let affected = client
        .execute(
            "UPDATE player_items SET equip=$1, count=$2 WHERE owner_id=$3 AND object_id=$4",
            &[&body.equip, &body.count, &pid, &oid],
        )
        .await?;
    if affected == 0 {
        return Err(WebError::not_found("Item tidak ditemukan di inventori."));
    }
    write_gm_audit(
        &gw,
        &actor,
        "player.update_item",
        &format!("pid={pid} oid={oid}"),
        &format!("equip={} count={}", body.equip, body.count),
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": "Item inventori berhasil diperbarui.",
        })),
    )
        .into_response())
}

pub async fn handle_gm_delete_player_item(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath((pid, oid)): AxumPath<(i64, i64)>,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if pid <= 0 || oid <= 0 {
        return Err(WebError::bad_request("ID tidak valid."));
    }
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let affected = client
        .execute(
            "DELETE FROM player_items WHERE owner_id=$1 AND object_id=$2",
            &[&pid, &oid],
        )
        .await?;
    if affected == 0 {
        return Err(WebError::not_found("Item tidak ditemukan."));
    }
    gw.hooks.remove_item_live(pid, oid);
    write_gm_audit(
        &gw,
        &actor,
        "player.delete_item",
        &format!("pid={pid} oid={oid}"),
        "",
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": "Item dihapus dari inventori pemain.",
        })),
    )
        .into_response())
}

fn normalize_shop_source(raw: &str) -> &'static str {
    if raw.trim().eq_ignore_ascii_case("effect") {
        "effect"
    } else {
        "shop"
    }
}

pub fn normalize_shop_csv(raw: &str) -> Result<(Vec<String>, String), String> {
    let s = raw.trim().replace(';', ",");
    if s.is_empty() {
        return Err("daftar nilai tidak boleh kosong".to_string());
    }
    let mut out = Vec::new();
    for p in s.split(',') {
        let t = p.trim();
        if t.is_empty() {
            return Err(format!("terdapat elemen kosong di daftar ({raw:?})"));
        }
        let n = t
            .parse::<i32>()
            .map_err(|_| format!("nilai {t:?} harus berupa angka >= 0"))?;
        if n < 0 {
            return Err(format!("nilai {t:?} harus berupa angka >= 0"));
        }
        out.push(n.to_string());
    }
    let norm = out.join(",");
    Ok((out, norm))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GmShopBody {
    #[serde(default)]
    source: String,
    #[serde(default)]
    item_id: i32,
    #[serde(default)]
    item_name: String,
    #[serde(default)]
    item_consume: i32,
    #[serde(default)]
    item_count_list: String,
    #[serde(default)]
    price_cash_list: String,
    #[serde(default)]
    price_gold_list: String,
    #[serde(default)]
    title_requi: i32,
    #[serde(default)]
    shop_tag: i32,
    #[serde(default)]
    item_visible: bool,
    #[serde(default)]
    discount_percent: i32,
    #[serde(default)]
    sale_type: i32,
}

fn validate_shop_body_lists(b: &mut GmShopBody, src: &str) -> Result<(), WebError> {
    if b.item_count_list.trim().is_empty() {
        b.item_count_list = if src == "effect" {
            "1,3,7".to_string()
        } else {
            "86400,259200,604800".to_string()
        };
    }
    if b.price_cash_list.trim().is_empty() {
        b.price_cash_list = "1000,2500,5000".to_string();
    }
    if b.price_gold_list.trim().is_empty() {
        b.price_gold_list = "0,0,0".to_string();
    }
    let (cnts, cnt_norm) = normalize_shop_csv(&b.item_count_list)
        .map_err(|e| WebError::bad_request(format!("Format durasi/jumlah tidak valid: {e}")))?;
    let (cashes, cash_norm) = normalize_shop_csv(&b.price_cash_list)
        .map_err(|e| WebError::bad_request(format!("Format harga Cash tidak valid: {e}")))?;
    let (golds, gold_norm) = normalize_shop_csv(&b.price_gold_list)
        .map_err(|e| WebError::bad_request(format!("Format harga Gold tidak valid: {e}")))?;
    if cnts.len() != cashes.len() || cnts.len() != golds.len() {
        return Err(WebError::bad_request(format!(
            "Jumlah varian harus sama (durasi={}, cash={}, gold={}).",
            cnts.len(),
            cashes.len(),
            golds.len()
        )));
    }
    if src == "effect" {
        for c in &cnts {
            if c.parse::<i32>().unwrap_or(0) <= 0 {
                return Err(WebError::bad_request(
                    "Durasi kupon efek harus >= 1 hari.",
                ));
            }
        }
    }
    b.item_count_list = cnt_norm;
    b.price_cash_list = cash_norm;
    b.price_gold_list = gold_norm;
    Ok(())
}

#[derive(Deserialize)]
pub struct ListShopQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub visible: String,
    #[serde(default)]
    pub page: Option<i64>,
    #[serde(default)]
    pub limit: Option<i64>,
}

pub async fn handle_gm_list_shop(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Query(query): Query<ListShopQuery>,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    let q = query.q.trim();
    let vis = query.visible.trim();
    let page = query.page.unwrap_or(1).max(1);
    let limit = query.limit.unwrap_or(30).clamp(1, 100);
    let offset = (page - 1) * limit;

    let mut conds: Vec<String> = vec!["1=1".to_string()];
    let mut params: Vec<Box<dyn ToSql + Sync + Send>> = Vec::new();
    let mut idx = 1usize;

    if !q.is_empty() {
        conds.push(format!(
            "(CAST(item_id AS text) = ${idx} OR LOWER(item_name) LIKE ${})",
            idx + 1
        ));
        params.push(Box::new(q.to_string()));
        params.push(Box::new(format!("%{}%", q.to_ascii_lowercase())));
        idx += 2;
    }
    if vis == "true" {
        conds.push("item_visible = true".into());
    } else if vis == "false" {
        conds.push("item_visible = false".into());
    }

    let where_clause = conds.join(" AND ");
    let client = db.pool.get().await?;
    let param_refs: Vec<&(dyn ToSql + Sync)> = params
        .iter()
        .map(|p| p.as_ref() as &(dyn ToSql + Sync))
        .collect();

    let total: i64 = client
        .query_one(
            &format!("SELECT count(*) FROM system_shop WHERE {where_clause}"),
            &param_refs,
        )
        .await?
        .get(0);

    let sql = format!(
        "SELECT item_id, item_name, item_consume, \"Item_count_list\", price_cash_list, price_gold_list,
                title_requi, shop_tag, item_visible, discount_percent, sale_type
           FROM system_shop
          WHERE {where_clause}
          ORDER BY item_visible DESC, item_id ASC
          LIMIT ${idx} OFFSET ${}",
        idx + 1
    );
    let mut list_refs = param_refs;
    list_refs.push(&limit);
    list_refs.push(&offset);
    let rows = client.query(&sql, &list_refs).await?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "source": "shop",
                "itemId": r.get::<_, i32>(0),
                "itemName": r.get::<_, String>(1),
                "itemConsume": r.get::<_, i32>(2),
                "itemCountList": r.get::<_, String>(3),
                "priceCashList": r.get::<_, String>(4),
                "priceGoldList": r.get::<_, String>(5),
                "titleRequi": r.get::<_, i32>(6),
                "shopTag": r.get::<_, i32>(7),
                "itemVisible": r.get::<_, bool>(8),
                "discountPercent": r.get::<_, i32>(9),
                "saleType": r.get::<_, i32>(10),
            })
        })
        .collect();

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "total": total,
            "page": page,
            "limit": limit,
            "items": items,
        })),
    )
        .into_response())
}

pub async fn handle_gm_list_shop_catalog(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let mut items = Vec::new();

    let rows = client
        .query(
            "SELECT item_id, item_name, item_consume, \"Item_count_list\", price_cash_list, price_gold_list,
                    title_requi, shop_tag, item_visible, discount_percent, sale_type
               FROM system_shop
              ORDER BY item_id ASC",
            &[],
        )
        .await?;
    for r in rows {
        items.push(serde_json::json!({
            "source": "shop",
            "itemId": r.get::<_, i32>(0),
            "itemName": r.get::<_, String>(1),
            "itemConsume": r.get::<_, i32>(2),
            "itemCountList": r.get::<_, String>(3),
            "priceCashList": r.get::<_, String>(4),
            "priceGoldList": r.get::<_, String>(5),
            "titleRequi": r.get::<_, i32>(6),
            "shopTag": r.get::<_, i32>(7),
            "itemVisible": r.get::<_, bool>(8),
            "discountPercent": r.get::<_, i32>(9),
            "saleType": r.get::<_, i32>(10),
        }));
    }

    let eff_rows = client
        .query(
            "SELECT coupon_id, coupon_name, coupon_count_day_list, price_cash_list, price_gold_list,
                    shop_tag, coupon_visible, discount_percent
               FROM system_shop_effects
              ORDER BY coupon_id ASC",
            &[],
        )
        .await?;
    for r in eff_rows {
        items.push(serde_json::json!({
            "source": "effect",
            "itemId": r.get::<_, i32>(0),
            "itemName": r.get::<_, String>(1),
            "itemConsume": 2,
            "itemCountList": r.get::<_, String>(2),
            "priceCashList": r.get::<_, String>(3),
            "priceGoldList": r.get::<_, String>(4),
            "titleRequi": 0,
            "shopTag": r.get::<_, i32>(5),
            "itemVisible": r.get::<_, bool>(6),
            "discountPercent": r.get::<_, i32>(7),
            "saleType": 2,
        }));
    }

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "total": items.len(),
            "items": items,
        })),
    )
        .into_response())
}

pub async fn handle_gm_reload_shop(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    let res = gw.hooks.reload_shop_live().await;
    write_gm_audit(
        &gw,
        &actor,
        "shop.reload",
        "system_shop",
        &format!(
            "goods={} items={} notified={}",
            res.goods, res.items, res.notified
        ),
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "goods": res.goods,
            "items": res.items,
            "notified": res.notified,
            "message": format!("Shop berhasil di-reload live ({} barang aktif, {} total entri, {} pemain online diperbarui).", res.goods, res.items, res.notified),
        })),
    )
        .into_response())
}

pub async fn handle_gm_create_shop_item(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    let db = gw.require_db()?;
    let mut b: GmShopBody = parse_json_body(&body_bytes)?;
    let src = normalize_shop_source(&b.source);
    let item_name = b.item_name.trim().to_string();
    if b.item_id <= 0 || item_name.is_empty() {
        return Err(WebError::bad_request("Item ID dan nama item wajib diisi."));
    }
    validate_shop_body_lists(&mut b, src)?;
    let client = db.pool.get().await?;
    if src == "effect" {
        client
            .execute(
                "INSERT INTO system_shop_effects (coupon_id, coupon_name, coupon_count_day_list, price_cash_list, price_gold_list, shop_tag, coupon_visible, discount_percent)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                &[&b.item_id, &item_name, &b.item_count_list, &b.price_cash_list, &b.price_gold_list, &b.shop_tag, &b.item_visible, &b.discount_percent],
            )
            .await?;
    } else {
        client
            .execute(
                "INSERT INTO system_shop (item_id, item_name, item_consume, \"Item_count_list\", price_cash_list, price_gold_list, title_requi, shop_tag, item_visible, discount_percent, sale_type)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
                &[&b.item_id, &item_name, &b.item_consume, &b.item_count_list, &b.price_cash_list, &b.price_gold_list, &b.title_requi, &b.shop_tag, &b.item_visible, &b.discount_percent, &b.sale_type],
            )
            .await?;
    }
    let res = gw.hooks.reload_shop_live().await;
    write_gm_audit(
        &gw,
        &actor,
        "shop.create",
        &format!("{src}={}", b.item_id),
        &item_name,
    )
    .await;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "ok": true,
            "goods": res.goods,
            "notified": res.notified,
            "message": format!("Item shop ditambahkan & langsung aktif ({} barang aktif, {} pemain online diperbarui).", res.goods, res.notified),
        })),
    )
        .into_response())
}

pub async fn handle_gm_update_shop_item(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(item_id): AxumPath<i32>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if item_id <= 0 {
        return Err(WebError::bad_request("itemId tidak valid."));
    }
    let db = gw.require_db()?;
    let mut b: GmShopBody = parse_json_body(&body_bytes)?;
    let src = normalize_shop_source(&b.source);
    let item_name = b.item_name.trim().to_string();
    if item_name.is_empty() {
        return Err(WebError::bad_request("Nama item wajib diisi."));
    }
    validate_shop_body_lists(&mut b, src)?;
    let client = db.pool.get().await?;
    let affected = if src == "effect" {
        client
            .execute(
                "UPDATE system_shop_effects
                    SET coupon_name=$2, coupon_count_day_list=$3, price_cash_list=$4, price_gold_list=$5,
                        shop_tag=$6, coupon_visible=$7, discount_percent=$8
                  WHERE coupon_id=$1",
                &[&item_id, &item_name, &b.item_count_list, &b.price_cash_list, &b.price_gold_list, &b.shop_tag, &b.item_visible, &b.discount_percent],
            )
            .await?
    } else {
        client
            .execute(
                "UPDATE system_shop
                    SET item_name=$2, item_consume=$3, \"Item_count_list\"=$4, price_cash_list=$5, price_gold_list=$6,
                        title_requi=$7, shop_tag=$8, item_visible=$9, discount_percent=$10, sale_type=$11
                  WHERE item_id=$1",
                &[&item_id, &item_name, &b.item_consume, &b.item_count_list, &b.price_cash_list, &b.price_gold_list, &b.title_requi, &b.shop_tag, &b.item_visible, &b.discount_percent, &b.sale_type],
            )
            .await?
    };
    if affected == 0 {
        return Err(WebError::not_found("Item shop tidak ditemukan."));
    }
    let res = gw.hooks.reload_shop_live().await;
    write_gm_audit(
        &gw,
        &actor,
        "shop.update",
        &format!("{src}={item_id}"),
        &format!(
            "visible={} cash={} gold={}",
            b.item_visible, b.price_cash_list, b.price_gold_list
        ),
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "goods": res.goods,
            "notified": res.notified,
            "message": format!("Item shop diperbarui & langsung diterapkan ({} barang aktif, {} pemain online diperbarui).", res.goods, res.notified),
        })),
    )
        .into_response())
}

pub async fn handle_gm_toggle_shop_visibility(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(item_id): AxumPath<i32>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if item_id <= 0 {
        return Err(WebError::bad_request("itemId tidak valid."));
    }
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        item_visible: bool,
        #[serde(default)]
        source: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let src = normalize_shop_source(&body.source);
    let client = db.pool.get().await?;
    let affected = if src == "effect" {
        client
            .execute(
                "UPDATE system_shop_effects SET coupon_visible=$2 WHERE coupon_id=$1",
                &[&item_id, &body.item_visible],
            )
            .await?
    } else {
        client
            .execute(
                "UPDATE system_shop SET item_visible=$2 WHERE item_id=$1",
                &[&item_id, &body.item_visible],
            )
            .await?
    };
    if affected == 0 {
        return Err(WebError::not_found("Item shop tidak ditemukan."));
    }
    let res = gw.hooks.reload_shop_live().await;
    write_gm_audit(
        &gw,
        &actor,
        "shop.toggle",
        &format!("{src}={item_id}"),
        &format!("visible={}", body.item_visible),
    )
    .await;
    let status_text = if body.item_visible {
        "DIAKTIFKAN (ON)"
    } else {
        "DINONAKTIFKAN (OFF)"
    };
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "itemId": item_id,
            "source": src,
            "itemVisible": body.item_visible,
            "goods": res.goods,
            "notified": res.notified,
            "message": format!("Item #{item_id} {status_text} ({} barang aktif, {} pemain online diperbarui).", res.goods, res.notified),
        })),
    )
        .into_response())
}

pub async fn handle_gm_bulk_shop_visibility(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct BulkItem {
        #[serde(default)]
        item_id: i32,
        #[serde(default)]
        source: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        items: Vec<BulkItem>,
        #[serde(default)]
        item_visible: bool,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    if body.items.is_empty() || body.items.len() > 200 {
        return Err(WebError::bad_request(
            "Pilih antara 1 sampai 200 item untuk aksi massal.",
        ));
    }
    let mut client = db.pool.get().await?;
    let tx = client.transaction().await?;
    let mut updated = 0u64;
    for it in &body.items {
        if it.item_id <= 0 {
            continue;
        }
        let src = normalize_shop_source(&it.source);
        let aff = if src == "effect" {
            tx.execute(
                "UPDATE system_shop_effects SET coupon_visible=$2 WHERE coupon_id=$1",
                &[&it.item_id, &body.item_visible],
            )
            .await?
        } else {
            tx.execute(
                "UPDATE system_shop SET item_visible=$2 WHERE item_id=$1",
                &[&it.item_id, &body.item_visible],
            )
            .await?
        };
        updated += aff;
    }
    tx.commit().await?;
    let res = gw.hooks.reload_shop_live().await;
    write_gm_audit(
        &gw,
        &actor,
        "shop.bulk_toggle",
        &format!("count={updated}"),
        &format!("visible={}", body.item_visible),
    )
    .await;
    let status_text = if body.item_visible {
        "diaktifkan (ON)"
    } else {
        "dimatikan (OFF)"
    };
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "updated": updated,
            "itemVisible": body.item_visible,
            "goods": res.goods,
            "notified": res.notified,
            "message": format!("{updated} item berhasil {status_text} ({} barang aktif, {} pemain online diperbarui).", res.goods, res.notified),
        })),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct DeleteShopQuery {
    #[serde(default)]
    pub source: String,
}

pub async fn handle_gm_delete_shop_item(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(item_id): AxumPath<i32>,
    Query(q): Query<DeleteShopQuery>,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if item_id <= 0 {
        return Err(WebError::bad_request("itemId tidak valid."));
    }
    let db = gw.require_db()?;
    let src = normalize_shop_source(&q.source);
    let client = db.pool.get().await?;
    let affected = if src == "effect" {
        client
            .execute("DELETE FROM system_shop_effects WHERE coupon_id=$1", &[&item_id])
            .await?
    } else {
        client
            .execute("DELETE FROM system_shop WHERE item_id=$1", &[&item_id])
            .await?
    };
    if affected == 0 {
        return Err(WebError::not_found("Item shop tidak ditemukan."));
    }
    let res = gw.hooks.reload_shop_live().await;
    write_gm_audit(
        &gw,
        &actor,
        "shop.delete",
        &format!("{src}={item_id}"),
        "",
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "goods": res.goods,
            "notified": res.notified,
            "message": format!("Item shop dihapus & katalog di-reload ({} barang aktif, {} pemain online diperbarui).", res.goods, res.notified),
        })),
    )
        .into_response())
}

pub async fn handle_gm_list_vip_catalog(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    let eff = effective_vip_catalog(&db.pool).await;
    let client = db.pool.get().await?;
    let db_count: i64 = client
        .query_one("SELECT count(*) FROM pb_gm_vip_items", &[])
        .await
        .map(|r| r.get(0))
        .unwrap_or(0);
    let mut custom = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT item_id, name, category, days, cash, min_vip, note, active, sort_order
               FROM pb_gm_vip_items
              ORDER BY sort_order ASC, item_id ASC",
            &[],
        )
        .await
    {
        for r in rows {
            custom.push(serde_json::json!({
                "itemId": r.get::<_, i32>(0),
                "name": r.get::<_, String>(1),
                "category": r.get::<_, String>(2),
                "days": r.get::<_, i32>(3),
                "cash": r.get::<_, i32>(4),
                "minVip": r.get::<_, i32>(5),
                "note": r.get::<_, String>(6),
                "active": r.get::<_, bool>(7),
                "sortOrder": r.get::<_, i32>(8),
            }));
        }
    }
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "effective": eff,
            "customRows": custom,
            "dbCount": db_count,
        })),
    )
        .into_response())
}

pub async fn handle_gm_seed_vip_catalog(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let builtin = builtin_vip_catalog();
    for (idx, it) in builtin.iter().enumerate() {
        let sort_order = (idx + 1) as i32;
        let _ = client
            .execute(
                "INSERT INTO pb_gm_vip_items (item_id, name, category, days, cash, min_vip, note, active, sort_order)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, true, $8)
                 ON CONFLICT (item_id) DO NOTHING",
                &[&it.item_id, &it.name, &it.category, &it.days, &it.cash, &it.min_vip, &it.note, &sort_order],
            )
            .await;
    }
    write_gm_audit(
        &gw,
        &actor,
        "vip.seed",
        "pb_gm_vip_items",
        &format!("count={}", builtin.len()),
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": "Katalog VIP bawaan berhasil disinkronkan ke database.",
        })),
    )
        .into_response())
}

async fn gm_upsert_vip_inner(
    gw: &Gateway,
    headers: &HeaderMap,
    id_override: i32,
    body_bytes: &[u8],
) -> WebResult<Response> {
    let actor = auth_gm_account(gw, headers, GM_LEVEL_ADMIN).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        item_id: i32,
        #[serde(default)]
        name: String,
        #[serde(default)]
        category: String,
        #[serde(default)]
        days: i32,
        #[serde(default)]
        cash: i32,
        #[serde(default)]
        min_vip: i32,
        #[serde(default)]
        note: String,
        #[serde(default)]
        active: bool,
        #[serde(default)]
        sort_order: i32,
    }
    let mut b: Body = parse_json_body(body_bytes)?;
    if id_override > 0 {
        b.item_id = id_override;
    }
    let name = b.name.trim().to_string();
    if b.item_id <= 0 || name.is_empty() {
        return Err(WebError::bad_request(
            "Item ID dan nama VIP item wajib diisi.",
        ));
    }
    if b.days < 1 {
        b.days = 3;
    }
    if b.category.trim().is_empty() {
        b.category = "VIP Spesial".to_string();
    }
    let client = db.pool.get().await?;
    client
        .execute(
            "INSERT INTO pb_gm_vip_items (item_id, name, category, days, cash, min_vip, note, active, sort_order)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (item_id) DO UPDATE SET
               name=$2, category=$3, days=$4, cash=$5, min_vip=$6, note=$7, active=$8, sort_order=$9",
            &[&b.item_id, &name, &b.category, &b.days, &b.cash, &b.min_vip, &b.note, &b.active, &b.sort_order],
        )
        .await?;
    write_gm_audit(
        gw,
        &actor,
        "vip.upsert",
        &format!("item={}", b.item_id),
        &name,
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "message": "Item VIP berhasil disimpan." })),
    )
        .into_response())
}

pub async fn handle_gm_create_vip_item(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    gm_upsert_vip_inner(&gw, &headers, 0, &body_bytes).await
}

pub async fn handle_gm_update_vip_item(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(item_id): AxumPath<i32>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    if item_id <= 0 {
        return Err(WebError::bad_request("itemId tidak valid."));
    }
    gm_upsert_vip_inner(&gw, &headers, item_id, &body_bytes).await
}

pub async fn handle_gm_delete_vip_item(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(item_id): AxumPath<i32>,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if item_id <= 0 {
        return Err(WebError::bad_request("itemId tidak valid."));
    }
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let _ = client
        .execute("DELETE FROM pb_gm_vip_items WHERE item_id=$1", &[&item_id])
        .await;
    write_gm_audit(&gw, &actor, "vip.delete", &format!("item={item_id}"), "").await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "message": "Override VIP item dihapus." })),
    )
        .into_response())
}

pub async fn handle_gm_list_redeem(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    let builtins: Vec<serde_json::Value> = builtin_redeem_codes()
        .iter()
        .map(|(k, v)| {
            serde_json::json!({
                "code": k,
                "label": v.label,
                "gold": v.gold,
                "cash": v.cash,
                "vipTier": v.vip_tier,
                "itemId": v.item_id,
                "itemName": v.item_name,
                "itemDays": v.item_days,
                "builtin": true,
            })
        })
        .collect();

    let mut custom = Vec::new();
    let client = db.pool.get().await?;
    if let Ok(rows) = client
        .query(
            "SELECT code, label, gold, cash, vip_tier, item_id, item_name, item_days, active
               FROM pb_gm_redeem_codes
              ORDER BY created_at DESC",
            &[],
        )
        .await
    {
        for r in rows {
            custom.push(serde_json::json!({
                "code": r.get::<_, String>(0),
                "label": r.get::<_, String>(1),
                "gold": r.get::<_, i32>(2),
                "cash": r.get::<_, i32>(3),
                "vipTier": r.get::<_, i32>(4),
                "itemId": r.get::<_, i32>(5),
                "itemName": r.get::<_, String>(6),
                "itemDays": r.get::<_, i32>(7),
                "active": r.get::<_, bool>(8),
            }));
        }
    }
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "custom": custom,
            "builtin": builtins,
        })),
    )
        .into_response())
}

async fn gm_upsert_redeem_inner(
    gw: &Gateway,
    headers: &HeaderMap,
    code_override: &str,
    body_bytes: &[u8],
) -> WebResult<Response> {
    let actor = auth_gm_account(gw, headers, GM_LEVEL_ADMIN).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        code: String,
        #[serde(default)]
        label: String,
        #[serde(default)]
        gold: i32,
        #[serde(default)]
        cash: i32,
        #[serde(default)]
        vip_tier: i32,
        #[serde(default)]
        item_id: i32,
        #[serde(default)]
        item_name: String,
        #[serde(default)]
        item_days: i32,
        #[serde(default)]
        active: bool,
    }
    let mut b: Body = parse_json_body(body_bytes)?;
    let code = if !code_override.is_empty() {
        code_override.trim().to_ascii_uppercase()
    } else {
        b.code.trim().to_ascii_uppercase()
    };
    if code.is_empty() || code.len() > 32 {
        return Err(WebError::bad_request(
            "Kode redeem wajib 1–32 karakter.",
        ));
    }
    if b.label.trim().is_empty() {
        b.label = format!("Hadiah Kode Redeem {code}");
    }
    let client = db.pool.get().await?;
    client
        .execute(
            "INSERT INTO pb_gm_redeem_codes (code, label, gold, cash, vip_tier, item_id, item_name, item_days, active)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (code) DO UPDATE SET
               label=$2, gold=$3, cash=$4, vip_tier=$5, item_id=$6, item_name=$7, item_days=$8, active=$9",
            &[&code, &b.label, &b.gold, &b.cash, &b.vip_tier, &b.item_id, &b.item_name, &b.item_days, &b.active],
        )
        .await?;
    write_gm_audit(
        gw,
        &actor,
        "redeem.upsert",
        &code,
        &format!(
            "gold={} cash={} item={} active={}",
            b.gold, b.cash, b.item_id, b.active
        ),
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": format!("Kode {code} berhasil disimpan."),
        })),
    )
        .into_response())
}

pub async fn handle_gm_create_redeem(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    gm_upsert_redeem_inner(&gw, &headers, "", &body_bytes).await
}

pub async fn handle_gm_update_redeem(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let norm = code.trim().to_ascii_uppercase();
    if norm.is_empty() {
        return Err(WebError::bad_request("Kode tidak valid."));
    }
    gm_upsert_redeem_inner(&gw, &headers, &norm, &body_bytes).await
}

pub async fn handle_gm_delete_redeem(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    let norm = code.trim().to_ascii_uppercase();
    if norm.is_empty() {
        return Err(WebError::bad_request("Kode tidak valid."));
    }
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let _ = client
        .execute("DELETE FROM pb_gm_redeem_codes WHERE code=$1", &[&norm])
        .await;
    write_gm_audit(&gw, &actor, "redeem.delete", &norm, "").await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": format!("Kode {norm} dihapus."),
        })),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct ListClansQuery {
    #[serde(default)]
    pub q: String,
}

pub async fn handle_gm_list_clans(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Query(query): Query<ListClansQuery>,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    let q = query.q.trim();
    let client = db.pool.get().await?;
    let rows = if q.is_empty() {
        client
            .query(
                "SELECT c.id, COALESCE(c.name,''), c.rank, c.exp, c.point, c.owner_id, COALESCE(a.nickname,''),
                        c.max_players, COALESCE(c.info,''), COALESCE(c.news,''),
                        (SELECT count(*) FROM accounts m WHERE m.clan_id = c.id)::int AS members
                   FROM system_clan c
                   LEFT JOIN accounts a ON a.player_id = c.owner_id
                  ORDER BY LOWER(COALESCE(c.name,'')) ASC, c.id ASC
                  LIMIT 100",
                &[],
            )
            .await?
    } else {
        let pat = format!("%{}%", q.to_ascii_lowercase());
        client
            .query(
                "SELECT c.id, COALESCE(c.name,''), c.rank, c.exp, c.point, c.owner_id, COALESCE(a.nickname,''),
                        c.max_players, COALESCE(c.info,''), COALESCE(c.news,''),
                        (SELECT count(*) FROM accounts m WHERE m.clan_id = c.id)::int AS members
                   FROM system_clan c
                   LEFT JOIN accounts a ON a.player_id = c.owner_id
                  WHERE LOWER(c.name) LIKE $1
                  ORDER BY LOWER(COALESCE(c.name,'')) ASC, c.id ASC
                  LIMIT 100",
                &[&pat],
            )
            .await?
    };

    let clans: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.get::<_, i32>(0),
                "name": r.get::<_, String>(1),
                "rank": r.get::<_, i32>(2),
                "exp": r.get::<_, i32>(3),
                "points": r.get::<_, i32>(4),
                "ownerId": r.get::<_, i64>(5),
                "ownerNick": r.get::<_, String>(6),
                "maxPlayers": r.get::<_, i32>(7),
                "info": r.get::<_, String>(8),
                "news": r.get::<_, String>(9),
                "members": r.get::<_, i32>(10),
            })
        })
        .collect();
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "clans": clans })),
    )
        .into_response())
}

pub async fn handle_gm_update_clan(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(cid): AxumPath<i32>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if cid <= 0 {
        return Err(WebError::bad_request("Clan ID tidak valid."));
    }
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        name: String,
        #[serde(default)]
        rank: i32,
        #[serde(default)]
        exp: i32,
        #[serde(default)]
        points: i32,
        #[serde(default)]
        max_players: i32,
        #[serde(default)]
        info: String,
        #[serde(default)]
        news: String,
    }
    let b: Body = parse_json_body(&body_bytes)?;
    let name = b.name.trim().to_string();
    let client = db.pool.get().await?;
    let affected = client
        .execute(
            "UPDATE system_clan
                SET name=$2, rank=$3, exp=$4, point=$5, max_players=$6, info=$7, news=$8
              WHERE id=$1",
            &[&cid, &name, &b.rank, &b.exp, &b.points, &b.max_players, &b.info, &b.news],
        )
        .await?;
    if affected == 0 {
        return Err(WebError::not_found("Klan tidak ditemukan."));
    }
    write_gm_audit(&gw, &actor, "clan.update", &format!("clan={cid}"), &name).await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "message": "Data klan diperbarui." })),
    )
        .into_response())
}

pub async fn handle_gm_delete_clan(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(cid): AxumPath<i32>,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if cid <= 0 {
        return Err(WebError::bad_request("Clan ID tidak valid."));
    }
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let _ = client
        .execute(
            "UPDATE accounts SET clan_id=0, clan_access=0, clan_date=0 WHERE clan_id=$1",
            &[&cid],
        )
        .await;
    let _ = client
        .execute("DELETE FROM system_clan_invites WHERE clan_id=$1", &[&cid])
        .await;
    let affected = client
        .execute("DELETE FROM system_clan WHERE id=$1", &[&cid])
        .await?;
    if affected == 0 {
        return Err(WebError::not_found("Klan tidak ditemukan."));
    }
    write_gm_audit(&gw, &actor, "clan.delete", &format!("clan={cid}"), "").await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": "Klan dibubarkan & anggota direset.",
        })),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct ListReportsQuery {
    #[serde(default)]
    pub status: String,
}

pub async fn handle_gm_list_reports(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Query(q): Query<ListReportsQuery>,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    crate::portal::ensure_reports_table(&gw).await;
    let st = q.status.trim();
    let client = db.pool.get().await?;
    let rows = if st.is_empty() || st == "all" {
        client
            .query(
                "SELECT id, reporter_id, reporter_nick, category, target_nick, map_name, description, status, created_at
                   FROM pb_community_reports
                  ORDER BY id DESC
                  LIMIT 100",
                &[],
            )
            .await?
    } else {
        client
            .query(
                "SELECT id, reporter_id, reporter_nick, category, target_nick, map_name, description, status, created_at
                   FROM pb_community_reports
                  WHERE status = $1
                  ORDER BY id DESC
                  LIMIT 100",
                &[&st],
            )
            .await?
    };

    let reports: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            let ts: DateTime<Utc> = r.get(8);
            serde_json::json!({
                "id": r.get::<_, i32>(0),
                "reporterId": r.get::<_, i64>(1),
                "reporterNick": r.get::<_, String>(2),
                "category": r.get::<_, String>(3),
                "targetNick": r.get::<_, String>(4),
                "mapName": r.get::<_, String>(5),
                "description": r.get::<_, String>(6),
                "status": r.get::<_, String>(7),
                "createdAt": ts.to_rfc3339(),
            })
        })
        .collect();
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "reports": reports })),
    )
        .into_response())
}

pub async fn handle_gm_update_report(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(rid): AxumPath<i32>,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    if rid <= 0 {
        return Err(WebError::bad_request("Report ID tidak valid."));
    }
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        status: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let st = body.status.trim();
    if !matches!(st, "open" | "resolved" | "dismissed") {
        return Err(WebError::bad_request(
            "Status harus open, resolved, atau dismissed.",
        ));
    }
    let client = db.pool.get().await?;
    let affected = client
        .execute(
            "UPDATE pb_community_reports SET status=$2 WHERE id=$1",
            &[&rid, &st],
        )
        .await?;
    if affected == 0 {
        return Err(WebError::not_found("Laporan tidak ditemukan."));
    }
    write_gm_audit(
        &gw,
        &actor,
        "report.update",
        &format!("report={rid}"),
        &format!("status={st}"),
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "message": "Status laporan diperbarui." })),
    )
        .into_response())
}

pub async fn handle_gm_delete_report(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(rid): AxumPath<i32>,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    if actor.access_level < GM_LEVEL_ADMIN {
        return Err(WebError::forbidden("Hapus laporan khusus Admin."));
    }
    if rid <= 0 {
        return Err(WebError::bad_request("Report ID tidak valid."));
    }
    let db = gw.require_db()?;
    let client = db.pool.get().await?;
    let affected = client
        .execute("DELETE FROM pb_community_reports WHERE id=$1", &[&rid])
        .await?;
    if affected == 0 {
        return Err(WebError::not_found("Laporan tidak ditemukan."));
    }
    write_gm_audit(&gw, &actor, "report.delete", &format!("report={rid}"), "").await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "message": "Laporan dihapus." })),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct AuditQuery {
    #[serde(default)]
    pub limit: Option<i64>,
}

pub async fn handle_gm_list_audit(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Query(q): Query<AuditQuery>,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    let limit = q.limit.unwrap_or(60).clamp(1, 200);
    let client = db.pool.get().await?;
    let rows = client
        .query(
            "SELECT id, actor_id, actor_nick, actor_level, action, target, detail, created_at
               FROM pb_gm_audit_log
              ORDER BY id DESC
              LIMIT $1",
            &[&limit],
        )
        .await?;
    let logs: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            let ts: DateTime<Utc> = r.get(7);
            serde_json::json!({
                "id": r.get::<_, i64>(0),
                "actorId": r.get::<_, i64>(1),
                "actorNick": r.get::<_, String>(2),
                "actorLevel": r.get::<_, i32>(3),
                "action": r.get::<_, String>(4),
                "target": r.get::<_, String>(5),
                "detail": r.get::<_, String>(6),
                "createdAt": ts.to_rfc3339(),
            })
        })
        .collect();
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "logs": logs })),
    )
        .into_response())
}

pub async fn handle_gm_list_anticheat(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> WebResult<Response> {
    let _actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    let client = db.pool.get().await?;

    let mut detections = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT d.id, COALESCE(d.player_id,0)::bigint, COALESCE(a.nickname,''), COALESCE(d.hwid,''), COALESCE(d.ip_address,''),
                    d.detection_type, d.detected_item, d.action_taken, d.detected_at, COALESCE(d.details,'')
               FROM anticheat_detections d
               LEFT JOIN accounts a ON a.player_id = d.player_id
              ORDER BY d.id DESC
              LIMIT 100",
            &[],
        )
        .await
    {
        for r in rows {
            let ts: NaiveDateTime = r.get(8);
            detections.push(serde_json::json!({
                "id": r.get::<_, i32>(0),
                "playerId": r.get::<_, i64>(1),
                "nickname": r.get::<_, String>(2),
                "hwid": r.get::<_, String>(3),
                "ipAddress": r.get::<_, String>(4),
                "detectionType": r.get::<_, String>(5),
                "detectedItem": r.get::<_, String>(6),
                "actionTaken": r.get::<_, String>(7),
                "detectedAt": fmt_naive_rfc3339(ts),
                "details": r.get::<_, String>(9),
            }));
        }
    }

    let mut bans = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT id, hwid, COALESCE(reason,''), COALESCE(banned_by,''), banned_at, expires_at
               FROM banned_hwid
              WHERE expires_at IS NULL OR expires_at > now()
              ORDER BY id DESC
              LIMIT 100",
            &[],
        )
        .await
    {
        for r in rows {
            let at: NaiveDateTime = r.get(4);
            let exp: Option<NaiveDateTime> = r.get(5);
            bans.push(serde_json::json!({
                "id": r.get::<_, i32>(0),
                "hwid": r.get::<_, String>(1),
                "reason": r.get::<_, String>(2),
                "bannedBy": r.get::<_, String>(3),
                "bannedAt": fmt_naive_rfc3339(at),
                "expiresAt": exp.map(fmt_naive_rfc3339).unwrap_or_default(),
            }));
        }
    }

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "detections": detections,
            "deviceBans": bans,
        })),
    )
        .into_response())
}

pub async fn handle_gm_ban_device_manual(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_MOD).await?;
    let db = gw.require_db()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        #[serde(default)]
        player_id: i64,
        #[serde(default)]
        hwid: String,
        #[serde(default)]
        days: i32,
        #[serde(default)]
        reason: String,
    }
    let body: Body = parse_json_body(&body_bytes)?;
    let hwid = sanitize_device_id(&body.hwid);
    if hwid.is_empty() && body.player_id <= 0 {
        return Err(WebError::bad_request(
            "Isi Device ID (HWID) atau Player ID.",
        ));
    }
    let reason = if body.reason.trim().is_empty() {
        "GM Device Ban"
    } else {
        body.reason.trim()
    };
    let cnt = db
        .ban_device(body.player_id, &hwid, reason, &actor.nickname, body.days)
        .await?;
    if cnt == 0 {
        return Err(WebError::bad_request(
            "Tidak ditemukan Device ID untuk pemain tersebut.",
        ));
    }
    if body.player_id > 0 {
        gw.hooks.kick_player(body.player_id);
    }
    write_gm_audit(
        &gw,
        &actor,
        "device.ban",
        &format!("pid={} hwid={hwid}", body.player_id),
        &format!("count={cnt} days={} reason={reason}", body.days),
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "count": cnt,
            "message": format!("{cnt} device berhasil di-ban."),
        })),
    )
        .into_response())
}

pub async fn handle_gm_delete_device_ban(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    AxumPath(ban_id): AxumPath<i64>,
) -> WebResult<Response> {
    let actor = auth_gm_account(&gw, &headers, GM_LEVEL_ADMIN).await?;
    if ban_id <= 0 {
        return Err(WebError::bad_request("ID ban tidak valid."));
    }
    let db = gw.require_db()?;
    db.unban_hwid_by_id(ban_id).await?;
    write_gm_audit(
        &gw,
        &actor,
        "device.unban",
        &format!("ban_id={ban_id}"),
        "",
    )
    .await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "message": "Device ban berhasil dicabut.",
        })),
    )
        .into_response())
}

pub async fn handle_gm_not_found() -> WebError {
    WebError::not_found("endpoint GM tidak ditemukan")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::router;
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use pb_config::Config;
    use tower::ServiceExt;

    #[test]
    fn gm_token_sign_and_verify() {
        let cfg = Arc::new(Config {
            ticket_secret_raw: "test-secret-123".to_string(),
            ..Default::default()
        });
        let gw = Gateway::new(cfg, None, None, None);
        let tok = issue_gm_token(&gw.gm_secret, 42).expect("issue_gm_token");
        assert_eq!(verify_gm_token(&gw.gm_secret, &tok), Some(42));
        assert_eq!(
            verify_gm_token(&gw.gm_secret, &format!("{tok}tamper")),
            None
        );
    }

    #[tokio::test]
    async fn gm_routes_require_auth() {
        let cfg = Arc::new(Config {
            ticket_secret_raw: "test-secret-123".to_string(),
            ..Default::default()
        });
        let gw = Gateway::new(cfg, None, None, None);
        let app = router(gw);

        for (method, path) in [
            ("GET", "/api/gm/overview"),
            ("GET", "/api/gm/server-monitor"),
            ("GET", "/api/gm/anticheat"),
            ("POST", "/api/gm/device-bans"),
            ("DELETE", "/api/gm/device-bans/1"),
            ("GET", "/api/gm/shop/catalog"),
            ("POST", "/api/gm/shop/bulk-visibility"),
            ("PATCH", "/api/gm/shop/103001/visibility"),
        ] {
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(path)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                resp.status(),
                StatusCode::UNAUTHORIZED,
                "{method} {path} should return 401 without bearer token"
            );
            let raw = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
            let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
            assert!(v.get("error").is_some());
        }
    }

    #[test]
    fn gm_role_names_and_shop_csv_parity() {
        assert_eq!(gm_role_name(0), "Normal");
        assert_eq!(gm_role_name(50), "Moderator");
        assert_eq!(gm_role_name(100), "Admin / GameMaster");

        let (parts, norm) = normalize_shop_csv("86400; 259200;604800").unwrap();
        assert_eq!(parts, vec!["86400", "259200", "604800"]);
        assert_eq!(norm, "86400,259200,604800");
        assert!(normalize_shop_csv("100,-5").is_err());
        assert!(normalize_shop_csv(" ").is_err());
    }
}
