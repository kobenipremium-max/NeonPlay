use crate::game_server::{GameManager, GameSession};
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use pb_proto_pb::packet::{Reader, Writer};
use pb_shared::Account;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tracing::warn;

pub const BUG_ERR_FAIL: u32 = 0x8000_0000;
pub const BUG_ERR_LIMIT: u32 = 0x8000_2001;

pub const BUG_MAX_TEXT: usize = 1000;
pub const BUG_MAX_META: usize = 4000;
pub const BUG_PER_HOUR: i32 = 3;
pub const BUG_GLOBAL_PER_HOUR: usize = 60;
pub const BUG_RETENTION_DAYS: i32 = 30;

static BUG_BUDGET: LazyLock<Mutex<BugBudgetState>> =
    LazyLock::new(|| Mutex::new(BugBudgetState::default()));

#[derive(Default)]
struct BugBudgetState {
    times: Vec<i64>,
    busy: HashSet<i64>,
}

fn is_known_meta_key(k: &str) -> bool {
    matches!(
        k,
        "roomId"
            | "room_id"
            | "map"
            | "mapName"
            | "mode"
            | "build"
            | "clientBuild"
            | "client_build"
            | "userAgent"
            | "user_agent"
            | "ua"
            | "ping"
            | "fps"
            | "p2pRole"
            | "p2p_role"
            | "role"
            | "lastErrors"
            | "last_errors"
            | "errors"
    )
}

#[derive(Debug, Clone)]
pub struct BugRowParsed {
    pub text: String,
    pub room_id: Option<i32>,
    pub map: Option<String>,
    pub mode: Option<String>,
    pub client_build: Option<String>,
    pub user_agent: Option<String>,
    pub ping: Option<i32>,
    pub fps: Option<i32>,
    pub p2p_role: Option<String>,
    pub last_errors: Vec<String>,
    pub extra: serde_json::Map<String, Value>,
}

pub fn clean_bug_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for r in s.chars() {
        let code = r as u32;
        if (0x00..=0x08).contains(&code)
            || (0x0b..=0x1f).contains(&code)
            || (0x7f..=0x9f).contains(&code)
            || (0x200b..=0x200f).contains(&code)
            || (0x202a..=0x202e).contains(&code)
            || (0x2066..=0x2069).contains(&code)
            || code == 0xfeff
        {
            continue;
        }
        out.push(r);
    }
    out.trim().to_string()
}

fn first_meta_val<'a>(
    m: &'a serde_json::Map<String, Value>,
    keys: &[&str],
) -> Option<&'a Value> {
    for &k in keys {
        if let Some(v) = m.get(k) {
            if !v.is_null() {
                return Some(v);
            }
        }
    }
    None
}

fn meta_str_ptr(v: Option<&Value>, max_len: usize) -> Option<String> {
    let v = v?;
    let raw = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => return None,
    };
    let clipped: String = raw.chars().take(max_len).collect();
    if clipped.is_empty() {
        None
    } else {
        Some(clipped)
    }
}

fn meta_int_ptr(v: Option<&Value>) -> Option<i32> {
    let v = v?;
    let f = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return None;
            }
            t.parse::<f64>().ok()?
        }
        _ => return None,
    };
    if f.is_nan() || f.is_infinite() {
        return None;
    }
    let rounded = f.round();
    if rounded >= f64::from(i32::MAX) {
        Some(i32::MAX)
    } else if rounded <= f64::from(i32::MIN) {
        Some(i32::MIN)
    } else {
        Some(rounded as i32)
    }
}

pub fn parse_bug_report(text_raw: &str, meta_json: &str) -> Option<BugRowParsed> {
    let text = clean_bug_text(text_raw);
    if text.is_empty()
        || text.chars().count() > BUG_MAX_TEXT
        || meta_json.chars().count() > BUG_MAX_META
    {
        return None;
    }
    let meta: serde_json::Map<String, Value> = if meta_json.trim().is_empty() {
        serde_json::Map::new()
    } else {
        match serde_json::from_str::<Value>(meta_json) {
            Ok(Value::Object(map)) => map,
            _ => return None,
        }
    };

    let mut extra = serde_json::Map::new();
    for (k, v) in &meta {
        if !is_known_meta_key(k) {
            extra.insert(k.clone(), v.clone());
        }
    }

    let mut last_errors = Vec::new();
    if let Some(Value::Array(raw_errs)) =
        first_meta_val(&meta, &["lastErrors", "last_errors", "errors"])
    {
        let start = raw_errs.len().saturating_sub(20);
        for item in &raw_errs[start..] {
            let s = match item {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            last_errors.push(s.chars().take(500).collect());
        }
    }

    Some(BugRowParsed {
        text,
        room_id: meta_int_ptr(first_meta_val(&meta, &["roomId", "room_id"])),
        map: meta_str_ptr(first_meta_val(&meta, &["map", "mapName"]), 100),
        mode: meta_str_ptr(meta.get("mode"), 100),
        client_build: meta_str_ptr(
            first_meta_val(&meta, &["build", "clientBuild", "client_build"]),
            100,
        ),
        user_agent: meta_str_ptr(
            first_meta_val(&meta, &["userAgent", "user_agent", "ua"]),
            300,
        ),
        ping: meta_int_ptr(meta.get("ping")),
        fps: meta_int_ptr(meta.get("fps")),
        p2p_role: meta_str_ptr(
            first_meta_val(&meta, &["p2pRole", "p2p_role", "role"]),
            16,
        ),
        last_errors,
        extra,
    })
}

struct BudgetGuard {
    pid: i64,
    now_ms: i64,
    stored: bool,
}

impl Drop for BudgetGuard {
    fn drop(&mut self) {
        let mut guard = BUG_BUDGET.lock();
        guard.busy.remove(&self.pid);
        if !self.stored {
            if let Some(pos) = guard.times.iter().rposition(|&ts| ts == self.now_ms) {
                guard.times.remove(pos);
            }
        }
    }
}

pub async fn save_bug_report_wire(
    mgr: &GameManager,
    p: &Account,
    text_raw: &str,
    meta_json: &str,
) -> (u32, i32) {
    let Some(row) = parse_bug_report(text_raw, meta_json) else {
        return (BUG_ERR_FAIL, 0);
    };
    let now_ms = Utc::now().timestamp_millis();
    {
        let mut guard = BUG_BUDGET.lock();
        let cut = now_ms - 3_600 * 1_000;
        guard.times.retain(|&ts| ts > cut);
        if guard.busy.contains(&p.player_id) || guard.times.len() >= BUG_GLOBAL_PER_HOUR {
            return (BUG_ERR_LIMIT, 0);
        }
        guard.times.push(now_ms);
        guard.busy.insert(p.player_id);
    }
    let mut bguard = BudgetGuard {
        pid: p.player_id,
        now_ms,
        stored: false,
    };

    let Some(pool) = mgr.db_pool() else {
        bguard.stored = true;
        return (0, 1);
    };
    let Ok(client) = pool.get().await else {
        return (BUG_ERR_FAIL, 0);
    };
    if let Ok(cnt_row) = client
        .query_one(
            "SELECT count(*) AS n FROM bug_reports WHERE account_id=$1 AND created_at > now() - interval '1 hour'",
            &[&p.player_id],
        )
        .await
    {
        let n: i64 = cnt_row.get(0);
        if n >= i64::from(BUG_PER_HOUR) {
            return (BUG_ERR_LIMIT, 0);
        }
    }

    let mut room_id_arg = row.room_id;
    let mut map_arg = row.map.clone();
    let mut mode_arg = row.mode.clone();
    if let Some(rm) = mgr.room_of(p) {
        let g = rm.lock();
        room_id_arg = Some(g.room_id);
        if map_arg.is_none() {
            map_arg = Some(g.map_id.to_string());
        }
        if mode_arg.is_none() {
            mode_arg = Some(g.room_type.to_string());
        }
    }

    let last_errs_json = if row.last_errors.is_empty() {
        None
    } else {
        serde_json::to_string(&row.last_errors).ok()
    };
    let extra_json = if row.extra.is_empty() {
        None
    } else {
        serde_json::to_string(&row.extra).ok()
    };

    match client
        .query_one(
            "INSERT INTO bug_reports(account_id, nick, text, room_id, map, mode, client_build, user_agent, ping, fps, p2p_role, last_errors, extra)
             VALUES($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::text::jsonb, $13::text::jsonb) RETURNING id",
            &[
                &p.player_id,
                &p.nickname,
                &row.text,
                &room_id_arg,
                &map_arg,
                &mode_arg,
                &row.client_build,
                &row.user_agent,
                &row.ping,
                &row.fps,
                &row.p2p_role,
                &last_errs_json,
                &extra_json,
            ],
        )
        .await
    {
        Ok(r) => {
            let new_id: i64 = r.get(0);
            bguard.stored = true;
            (0, new_id as i32)
        }
        Err(e) => {
            warn!("[bugReport] insert failed: {e}");
            (BUG_ERR_FAIL, 0)
        }
    }
}

pub async fn save_bug_report(
    mgr: &GameManager,
    p: &Account,
    category: &str,
    message: &str,
) -> (bool, String) {
    let meta = if !category.is_empty() {
        let mut m = HashMap::new();
        m.insert("source", category);
        serde_json::to_string(&m).unwrap_or_else(|_| "{}".to_string())
    } else {
        "{}".to_string()
    };
    let (err_code, id) = save_bug_report_wire(mgr, p, message, &meta).await;
    if err_code == BUG_ERR_LIMIT {
        return (false, "Limite de reportes de bug por hora atingido.".to_string());
    }
    if err_code != 0 {
        return (false, "Falha ao salvar reporte de bug.".to_string());
    }
    (true, format!("Bug #{id} registrado. Obrigado!"))
}

pub async fn handle_bug_report(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let ack = |err_code: u32, id: i32| {
        let mut w = Writer::new(16);
        w.write_h(9002).write_d(err_code).write_d(id as u32);
        sess.send_packet(&w.into_bytes());
    };
    let Ok(t_len) = r.read_h() else {
        ack(BUG_ERR_FAIL, 0);
        return;
    };
    if usize::from(t_len) > BUG_MAX_TEXT {
        ack(BUG_ERR_FAIL, 0);
        return;
    }
    let Ok(text) = r.read_u(usize::from(t_len) * 2) else {
        ack(BUG_ERR_FAIL, 0);
        return;
    };
    let mut meta = "{}".to_string();
    if r.remaining() >= 2 {
        let Ok(m_len) = r.read_h() else {
            ack(BUG_ERR_FAIL, 0);
            return;
        };
        if usize::from(m_len) > BUG_MAX_META {
            ack(BUG_ERR_FAIL, 0);
            return;
        }
        let Ok(m) = r.read_u(usize::from(m_len) * 2) else {
            ack(BUG_ERR_FAIL, 0);
            return;
        };
        meta = m;
    }
    let p_snap = acc_arc.lock().clone();
    let (err_code, id) = save_bug_report_wire(mgr, &p_snap, &text, &meta).await;
    ack(err_code, id);
}

pub async fn bugs_summary(mgr: &GameManager, limit: i64) -> Vec<String> {
    let lim = limit.clamp(1, 20);
    let Some(pool) = mgr.db_pool() else {
        return vec!["No bug reports.".to_string()];
    };
    let Ok(client) = pool.get().await else {
        return vec!["No bug reports.".to_string()];
    };
    let Ok(rows) = client
        .query(
            "SELECT id, created_at, COALESCE(nick,''), text, room_id, map, client_build, ping, fps, p2p_role
             FROM bug_reports ORDER BY id DESC LIMIT $1",
            &[&lim],
        )
        .await
    else {
        return vec!["No bug reports.".to_string()];
    };
    if rows.is_empty() {
        return vec!["No bug reports.".to_string()];
    }
    let mut out = vec![format!("Bug reports (last {}):", rows.len())];
    for r in rows {
        let id: i64 = r.get(0);
        let created_at: DateTime<Utc> = r.get(1);
        let ts = created_at.format("%d/%m %H:%M").to_string();
        let nick: String = r.get(2);
        let raw_text: String = r.get(3);
        let room_id: Option<i32> = r.get(4);
        let map: Option<String> = r.get(5);
        let client_build: Option<String> = r.get(6);
        let ping: Option<i32> = r.get(7);
        let fps: Option<i32> = r.get(8);
        let p2p_role: Option<String> = r.get(9);

        let mut meta_parts = Vec::new();
        if let Some(m) = map.filter(|s| !s.is_empty()) {
            meta_parts.push(format!("map {m}"));
        }
        if let Some(rid) = room_id {
            meta_parts.push(format!("room {rid}"));
        }
        if let Some(b) = client_build.filter(|s| !s.is_empty()) {
            meta_parts.push(format!("build {b}"));
        }
        if let Some(pg) = ping {
            meta_parts.push(format!("ping {pg}"));
        }
        if let Some(fp) = fps {
            meta_parts.push(format!("fps {fp}"));
        }
        if let Some(pr) = p2p_role.filter(|s| !s.is_empty()) {
            meta_parts.push(pr);
        }
        let meta_str = if meta_parts.is_empty() {
            String::new()
        } else {
            format!(" [{}]", meta_parts.join(" "))
        };
        let joined = raw_text.split_whitespace().collect::<Vec<_>>().join(" ");
        let txt: String = joined.chars().take(160).collect();
        out.push(format!("#{id} {ts} {nick}{meta_str}: {txt}"));
    }
    out
}

pub async fn purge_old_bug_reports(mgr: &GameManager) {
    let Some(pool) = mgr.db_pool() else {
        return;
    };
    if let Ok(client) = pool.get().await {
        let _ = client
            .execute(
                "DELETE FROM bug_reports WHERE created_at < now() - make_interval(days => $1)",
                &[&BUG_RETENTION_DAYS],
            )
            .await;
    }
}

pub fn start_bug_retention(mgr: Arc<GameManager>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        purge_old_bug_reports(&mgr).await;
        let mut tk = tokio::time::interval(Duration::from_secs(24 * 3600));
        tk.tick().await;
        loop {
            tk.tick().await;
            purge_old_bug_reports(&mgr).await;
        }
    })
}
