use crate::gateway::Gateway;
use crate::private::auth_private_account;
use crate::{WebError, WebResult};
use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pb_shared::{MATCH_EXP_MULTIPLIER, MATCH_GOLD_MULTIPLIER};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LiveMatchDTO {
    pub server_id: i32,
    pub channel_id: i32,
    pub room_id: i32,
    pub room_key: String,
    pub name: String,
    #[serde(default)]
    pub title: String,
    pub map_id: i32,
    pub map_name: String,
    pub mode: String,
    #[serde(default)]
    pub mode_name: String,
    pub players: i32,
    pub max_players: i32,
    pub red_score: i32,
    pub blue_score: i32,
    pub state: String,
    pub is_bot: bool,
    pub has_password: bool,
}

impl LiveMatchDTO {
    pub fn normalized(mut self) -> Self {
        if self.title.is_empty() && !self.name.is_empty() {
            self.title = self.name.clone();
        } else if self.name.is_empty() && !self.title.is_empty() {
            self.name = self.title.clone();
        }
        if self.mode_name.is_empty() && !self.mode.is_empty() {
            self.mode_name = self.mode.clone();
        } else if self.mode.is_empty() && !self.mode_name.is_empty() {
            self.mode = self.mode_name.clone();
        }
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingRow {
    pub position: usize,
    pub player_id: i64,
    pub nickname: String,
    pub rank: i32,
    pub exp: i32,
    pub kills: i32,
    pub deaths: i32,
    pub headshots: i32,
    pub matches: i32,
    pub wins: i32,
    pub vip_tier: i32,
    pub kd_ratio: i32,
    pub hs_rate: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportRow {
    pub id: i32,
    pub reporter_nick: String,
    pub category: String,
    pub target_nick: String,
    pub map_name: String,
    pub description: String,
    pub status: String,
    pub created_at: String,
}

pub fn active_portal_event() -> serde_json::Value {
    serde_json::json!({
        "active": true,
        "label": format!(
            "EXP x{} · Gold x{} · VIP Shop 3 Hari",
            MATCH_EXP_MULTIPLIER, MATCH_GOLD_MULTIPLIER
        ),
        "expMultiplier": MATCH_EXP_MULTIPLIER,
        "goldMultiplier": MATCH_GOLD_MULTIPLIER,
    })
}

fn no_store_json(status: StatusCode, body: serde_json::Value) -> Response {
    let mut resp = (status, Json(body)).into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

#[derive(Deserialize)]
pub struct RankingQuery {
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub limit: Option<i64>,
}

pub async fn handle_ranking(
    State(gw): State<Arc<Gateway>>,
    Query(q): Query<RankingQuery>,
) -> WebResult<Response> {
    let db = gw.require_db()?;
    let (sort_by, order_clause) = match q.sort.trim().to_ascii_lowercase().as_str() {
        "kills" => (
            "kills",
            "COALESCE(s.kills_count,0) DESC, a.experience DESC, a.player_id ASC",
        ),
        "hs" => (
            "hs",
            "CASE WHEN COALESCE(s.kills_count,0) > 0 THEN (COALESCE(s.headshots_count,0)::float / s.kills_count) ELSE 0 END DESC, COALESCE(s.headshots_count,0) DESC, a.experience DESC",
        ),
        _ => (
            "exp",
            "a.experience DESC, COALESCE(s.kills_count,0) DESC, a.player_id ASC",
        ),
    };

    let limit = q.limit.unwrap_or(50).clamp(1, 100);
    let sql = format!(
        "SELECT a.player_id,
                COALESCE(a.nickname,''),
                COALESCE(a.rank,0),
                COALESCE(a.experience,0),
                COALESCE(a.pc_cafe,0),
                COALESCE(s.matches,0),
                COALESCE(s.match_wins,0),
                COALESCE(s.kills_count,0),
                COALESCE(s.deaths_count,0),
                COALESCE(s.headshots_count,0)
           FROM accounts a
           LEFT JOIN player_stat_basics s ON s.owner_id = a.player_id
          WHERE TRIM(COALESCE(a.nickname,'')) <> ''
          ORDER BY {order_clause}
          LIMIT $1"
    );

    let client = db.pool.get().await?;
    let rows = client.query(&sql, &[&limit]).await?;

    let mut players = Vec::with_capacity(rows.len());
    for (idx, r) in rows.iter().enumerate() {
        let kills: i32 = r.get(7);
        let deaths: i32 = r.get(8);
        let headshots: i32 = r.get(9);
        let kd_ratio = if kills + deaths > 0 {
            (kills.saturating_mul(100)) / (kills + deaths)
        } else {
            0
        };
        let hs_rate = if kills > 0 {
            (headshots.saturating_mul(100)) / kills
        } else {
            0
        };
        players.push(RankingRow {
            position: idx + 1,
            player_id: r.get(0),
            nickname: r.get(1),
            rank: r.get(2),
            exp: r.get(3),
            vip_tier: r.get(4),
            matches: r.get(5),
            wins: r.get(6),
            kills,
            deaths,
            headshots,
            kd_ratio,
            hs_rate,
        });
    }

    Ok(no_store_json(
        StatusCode::OK,
        serde_json::json!({
            "ok": true,
            "sort": sort_by,
            "event": active_portal_event(),
            "players": players,
        }),
    ))
}

pub async fn handle_live_matches(State(gw): State<Arc<Gateway>>) -> Response {
    let (matches, online) = gw.live_matches();
    let norm: Vec<LiveMatchDTO> = matches.into_iter().map(LiveMatchDTO::normalized).collect();
    no_store_json(
        StatusCode::OK,
        serde_json::json!({
            "ok": true,
            "onlinePlayers": online,
            "event": active_portal_event(),
            "matches": norm,
        }),
    )
}

pub async fn handle_sim_stats(State(gw): State<Arc<Gateway>>) -> Response {
    match gw.sim_stats() {
        None => no_store_json(
            StatusCode::OK,
            serde_json::json!({ "ok": true, "enabled": false }),
        ),
        Some(stats) => no_store_json(
            StatusCode::OK,
            serde_json::json!({ "ok": true, "stats": stats }),
        ),
    }
}

pub async fn ensure_reports_table(gw: &Gateway) {
    let Some(db) = &gw.db else {
        return;
    };
    gw.reports_table_once
        .get_or_init(|| async {
            if let Ok(client) = db.pool.get().await {
                if let Err(e) = client
                    .batch_execute(
                        "CREATE TABLE IF NOT EXISTS pb_community_reports (
                            id SERIAL PRIMARY KEY,
                            reporter_id BIGINT NOT NULL,
                            reporter_nick TEXT NOT NULL,
                            category TEXT NOT NULL,
                            target_nick TEXT NOT NULL DEFAULT '',
                            map_name TEXT NOT NULL DEFAULT '',
                            description TEXT NOT NULL,
                            status TEXT NOT NULL DEFAULT 'open',
                            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
                        )",
                    )
                    .await
                {
                    tracing::warn!("[pb-web] ensure pb_community_reports failed: {e}");
                }
            }
        })
        .await;
}

fn truncate_chars(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

pub fn validate_report_input(
    category: &str,
    target_nick: &str,
    map_name: &str,
    description: &str,
) -> Result<(String, String, String, String), WebError> {
    let cat = category.trim().to_ascii_lowercase();
    if !matches!(cat.as_str(), "bug" | "cheat" | "suggestion") {
        return Err(WebError::bad_request(
            "Kategori laporan harus bug, cheat, atau suggestion.",
        ));
    }
    let target = truncate_chars(target_nick.trim(), 32);
    let m_name = truncate_chars(map_name.trim(), 48);
    let desc = description.trim();
    if desc.len() < 5 || desc.len() > 500 {
        return Err(WebError::bad_request(
            "Deskripsi laporan minimal 5 karakter dan maksimal 500 karakter.",
        ));
    }
    Ok((cat, target, m_name, desc.to_string()))
}

pub async fn handle_get_reports(State(gw): State<Arc<Gateway>>) -> WebResult<Response> {
    let db = gw.require_db()?;
    ensure_reports_table(&gw).await;
    let client = db.pool.get().await?;
    let rows = client
        .query(
            "SELECT id, COALESCE(reporter_nick,''), COALESCE(category,'bug'), COALESCE(target_nick,''),
                    COALESCE(map_name,''), COALESCE(description,''), COALESCE(status,'open'),
                    to_char(created_at AT TIME ZONE 'Asia/Jakarta', 'YYYY-MM-DD HH24:MI')
               FROM pb_community_reports
              ORDER BY id DESC
              LIMIT 30",
            &[],
        )
        .await?;
    let reports: Vec<ReportRow> = rows
        .into_iter()
        .map(|r| ReportRow {
            id: r.get(0),
            reporter_nick: r.get(1),
            category: r.get(2),
            target_nick: r.get(3),
            map_name: r.get(4),
            description: r.get(5),
            status: r.get(6),
            created_at: r.get(7),
        })
        .collect();
    Ok(no_store_json(
        StatusCode::OK,
        serde_json::json!({ "ok": true, "reports": reports }),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitReportBody {
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub target_nick: String,
    #[serde(default)]
    pub map_name: String,
    #[serde(default)]
    pub description: String,
}

pub async fn handle_post_report(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    body_bytes: axum::body::Bytes,
) -> WebResult<Response> {
    let db = gw.require_db()?;
    ensure_reports_table(&gw).await;
    let acc = auth_private_account(&gw, &headers).await?;
    let body: SubmitReportBody = crate::gateway::parse_json_body(&body_bytes)?;
    let (cat, target, m_name, desc) = validate_report_input(
        &body.category,
        &body.target_nick,
        &body.map_name,
        &body.description,
    )?;

    let now = Instant::now();
    {
        let mut guard = gw.report_last_at.lock();
        if let Some(last) = guard.get(&acc.player_id) {
            let elapsed = now.duration_since(*last);
            if elapsed < Duration::from_secs(30) {
                let wait = (30 - elapsed.as_secs()).max(1);
                return Err(WebError::too_many_requests(format!(
                    "Tunggu {wait} detik sebelum mengirim laporan lagi."
                )));
            }
        }
        guard.insert(acc.player_id, now);
    }

    let client = db.pool.get().await?;
    let row = client
        .query_one(
            "INSERT INTO pb_community_reports (reporter_id, reporter_nick, category, target_nick, map_name, description)
             VALUES ($1, $2, $3, $4, $5, $6)
             RETURNING id, reporter_nick, category, target_nick, map_name, description, status,
                       to_char(created_at AT TIME ZONE 'Asia/Jakarta', 'YYYY-MM-DD HH24:MI')",
            &[&acc.player_id, &acc.nickname, &cat, &target, &m_name, &desc],
        )
        .await?;

    let created = ReportRow {
        id: row.get(0),
        reporter_nick: row.get(1),
        category: row.get(2),
        target_nick: row.get(3),
        map_name: row.get(4),
        description: row.get(5),
        status: row.get(6),
        created_at: row.get(7),
    };

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "ok": true,
            "message": "Laporan berhasil dikirim. Terima kasih atas laporannya!",
            "report": created,
        })),
    )
        .into_response())
}

pub async fn handle_reports_method_not_allowed() -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        Json(serde_json::json!({ "error": "method not allowed" })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::router;
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use pb_config::Config;
    use tower::ServiceExt;

    #[tokio::test]
    async fn live_matches_and_report_validation() {
        let cfg = Arc::new(Config::default());
        let gw = Gateway::new(cfg, None, None, None);
        gw.set_live_matches_fn(Arc::new(|| {
            (
                vec![LiveMatchDTO {
                    server_id: 1,
                    channel_id: 0,
                    room_id: 1,
                    room_key: "1048576".to_string(),
                    name: "Mabar".to_string(),
                    map_id: 5,
                    mode: "Deathmatch".to_string(),
                    players: 4,
                    max_players: 16,
                    red_score: 10,
                    blue_score: 8,
                    state: "playing".to_string(),
                    ..Default::default()
                }],
                12,
            )
        }));

        let app = router(gw);
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/live-matches")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let raw = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["onlinePlayers"], 12);
        assert_eq!(v["matches"][0]["name"], "Mabar");
        assert_eq!(v["matches"][0]["title"], "Mabar");

        let resp_sim = app
            .oneshot(
                Request::builder()
                    .uri("/api/sim/stats")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_sim.status(), StatusCode::OK);
        let sim_raw = to_bytes(resp_sim.into_body(), usize::MAX).await.unwrap();
        let sim_v: serde_json::Value = serde_json::from_slice(&sim_raw).unwrap();
        assert_eq!(sim_v["enabled"], false);

        assert!(validate_report_input("invalid", "", "", "abcde").is_err());
        assert!(validate_report_input("bug", "", "", "hey").is_err());
        let (cat, target, m_name, desc) =
            validate_report_input("CHEAT", " hacker ", "M. Station", " Wallhack di mid ").unwrap();
        assert_eq!(cat, "cheat");
        assert_eq!(target, "hacker");
        assert_eq!(m_name, "M. Station");
        assert_eq!(desc, "Wallhack di mid");
    }
}
