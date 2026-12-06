use crate::chat_guard::{clean_chat_text, ring_lines};
use crate::db_worker::AccountHandle;
use crate::game_server::{GameManager, GameSession};
use crate::room_model::Room;
use crate::social_handlers::lobby_chat_ack;
use chrono::{DateTime, Duration, NaiveDateTime, TimeZone, Utc};
use parking_lot::Mutex;
use pb_proto_pb::packet::{Reader, Writer};
use pb_shared::{
    as_int, as_int64, as_str, convert_date, now_num64, query_maps, query_one_map, Account,
};
use std::sync::Arc;

pub const REPORT_ERR_NO_TICKETS: u32 = 0x8000_1e68;
pub const REPORT_ERR_RANK: u32 = 0x8000_1e69;
pub const REPORT_ERR_FAIL: u32 = 0x8000_0000;
pub const REPORT_ERR_DUPLICATE: u32 = 0x8000_1e6a;

pub const REPORT_TYPE_HACK: i32 = 2;
pub const REPORT_TYPE_CHAT: i32 = 4;

pub const AUTO_MUTE_REPORTERS: i32 = 3;
pub const AUTO_MUTE_MINUTES: i32 = 30;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReportKinds {
    pub chat: bool,
    pub hack: bool,
}

pub fn kinds_of_wire(w: i32) -> Option<ReportKinds> {
    match w {
        0 => Some(ReportKinds {
            chat: true,
            hack: false,
        }),
        1 => Some(ReportKinds {
            chat: false,
            hack: true,
        }),
        2 | 4 | 6 => Some(ReportKinds {
            chat: (w & 4) != 0,
            hack: (w & 2) != 0,
        }),
        _ => None,
    }
}

pub fn db_report_type(k: ReportKinds) -> i32 {
    let mut out = 0;
    if k.hack {
        out |= REPORT_TYPE_HACK;
    }
    if k.chat {
        out |= REPORT_TYPE_CHAT;
    }
    out
}

fn report_since_24h(mgr: &GameManager, now_ms: i64) -> i64 {
    let utc = DateTime::<Utc>::from_timestamp_millis(now_ms).unwrap_or_else(Utc::now);
    let tz = mgr.cfg.tz;
    let local = utc.with_timezone(&tz) - Duration::hours(24);
    now_num64(&local, "yyMMddHHmm")
}

fn report_low_rank(mgr: &GameManager, p: &Account) -> bool {
    let min_r = if mgr.cfg.report_min_rank > 0 {
        mgr.cfg.report_min_rank
    } else {
        3
    };
    p.get_rank() < min_r && !p.is_gm()
}

pub async fn tickets_left(mgr: &GameManager, p: &mut Account, now_ms: i64) -> i32 {
    let max_t = if mgr.cfg.report_tickets > 0 {
        mgr.cfg.report_tickets
    } else {
        3
    };
    let Some(pool) = mgr.db_pool() else {
        return (max_t - p.report.ticket_count).max(0);
    };
    let since = report_since_24h(mgr, now_ms);
    let Ok(Some(row)) = query_one_map(
        pool,
        "SELECT count(*) AS n FROM base_report_history WHERE sender_id=$1 AND date >= $2",
        &[&p.player_id, &since],
    )
    .await
    else {
        return max_t;
    };
    let used = as_int(row.get("n"));
    let left = (max_t - used).max(0);
    if p.report.ticket_count != left {
        p.report.ticket_count = left;
        if let Ok(client) = pool.get().await {
            let _ = client
                .execute(
                    "UPDATE player_reports SET ticket_count=$1 WHERE owner_id=$2",
                    &[&left, &p.player_id],
                )
                .await;
        }
    }
    left
}

pub async fn is_muted(mgr: &GameManager, p: &Account, now_ms: i64) -> i64 {
    let until = mgr.mutes.get(&p.player_id).map(|v| *v).unwrap_or(0);
    if until > now_ms {
        return (until - now_ms + 999) / 1000;
    }
    if let Some(pool) = mgr.db_pool() {
        let now_naive = DateTime::<Utc>::from_timestamp_millis(now_ms)
            .unwrap_or_else(Utc::now)
            .naive_utc();
        if let Ok(client) = pool.get().await {
            if let Ok(Some(row)) = client
                .query_opt(
                    "SELECT expire_date FROM base_ban_history
                     WHERE (owner_id=$1 OR player_id=$1) AND type='MUTE' AND expire_date > $2
                     ORDER BY object_id DESC LIMIT 1",
                    &[&p.player_id, &now_naive],
                )
                .await
            {
                let exp: NaiveDateTime = row.get(0);
                let ms = exp.and_utc().timestamp_millis() - now_ms;
                if ms > 0 {
                    return (ms + 999) / 1000;
                }
                return 60;
            }
        }
    }
    0
}

pub async fn apply_mute(
    mgr: &GameManager,
    p: &Account,
    mins: i32,
    by_gm: i64,
    now_ms: i64,
) -> i64 {
    apply_mute_with_reason(mgr, p, mins, &format!("GM :mute by {by_gm}"), now_ms).await
}

pub async fn apply_mute_with_reason(
    mgr: &GameManager,
    p: &Account,
    mins: i32,
    reason_raw: &str,
    now_ms: i64,
) -> i64 {
    if mins <= 0 {
        mgr.mutes.remove(&p.player_id);
        if let Some(pool) = mgr.db_pool() {
            let now_naive = DateTime::<Utc>::from_timestamp_millis(now_ms)
                .unwrap_or_else(Utc::now)
                .naive_utc();
            if let Ok(client) = pool.get().await {
                let _ = client
                    .execute(
                        "UPDATE base_ban_history SET expire_date=$2
                         WHERE (owner_id=$1 OR player_id=$1) AND type='MUTE' AND expire_date > $2",
                        &[&p.player_id, &now_naive],
                    )
                    .await;
            }
        }
        return 0;
    }

    let until = now_ms + i64::from(mins) * 60 * 1000;
    mgr.mutes.insert(p.player_id, until);
    let mut oid = until;
    if let Some(pool) = mgr.db_pool() {
        let mut reason: String = reason_raw.chars().take(255).collect();
        if reason.len() > 255 {
            reason = reason.chars().take(200).collect();
        }
        let pid_str = p.player_id.to_string();
        let start_naive = DateTime::<Utc>::from_timestamp_millis(now_ms)
            .unwrap_or_else(Utc::now)
            .naive_utc();
        let expire_naive = DateTime::<Utc>::from_timestamp_millis(until)
            .unwrap_or_else(Utc::now)
            .naive_utc();
        if let Ok(client) = pool.get().await {
            if let Ok(row) = client
                .query_one(
                    "INSERT INTO base_ban_history(owner_id, player_id, type, value, reason, start_date, expire_date)
                     VALUES($1, $1, 'MUTE', $2, $3, $4, $5) RETURNING object_id",
                    &[&p.player_id, &pid_str, &reason, &start_naive, &expire_naive],
                )
                .await
            {
                oid = row.get(0);
            }
        }
    }
    oid
}

#[derive(Debug, Clone, Default)]
pub struct SubmitReportResult {
    pub ok: bool,
    pub err: u32,
    pub msg: String,
    pub left: i32,
}

pub async fn submit_report(
    mgr: &GameManager,
    reporter_arc: &AccountHandle,
    target_arc: &AccountHandle,
    reason: &str,
) -> SubmitReportResult {
    submit_report_internal(
        mgr,
        reporter_arc,
        target_arc,
        ReportKinds {
            chat: true,
            hack: false,
        },
        reason,
    )
    .await
}

pub async fn submit_report_internal(
    mgr: &GameManager,
    reporter_arc: &AccountHandle,
    target_arc: &AccountHandle,
    kinds: ReportKinds,
    detail_raw: &str,
) -> SubmitReportResult {
    if !kinds.chat && !kinds.hack {
        return SubmitReportResult {
            ok: false,
            err: REPORT_ERR_FAIL,
            msg: "Tipo de denuncia invalido.".to_string(),
            left: 0,
        };
    }

    let now = mgr.cfg.now();
    let now_ms = now.timestamp_millis();

    let (mut rep_snap, reporter_pid, reporter_nick, low_rank, rm_opt) = {
        let rep = reporter_arc.lock();
        let low = report_low_rank(mgr, &rep);
        let rm = mgr.room_of(&rep);
        let pid = rep.player_id;
        let nick = rep.nickname.clone();
        (rep.clone(), pid, nick, low, rm)
    };
    if low_rank {
        return SubmitReportResult {
            ok: false,
            err: REPORT_ERR_RANK,
            msg: "Rank insuficiente para denunciar.".to_string(),
            left: 0,
        };
    }
    let left = tickets_left(mgr, &mut rep_snap, now_ms).await;
    reporter_arc.lock().report.ticket_count = rep_snap.report.ticket_count;
    if left <= 0 {
        return SubmitReportResult {
            ok: false,
            err: REPORT_ERR_NO_TICKETS,
            msg: "Seus tickets de denuncia acabaram.".to_string(),
            left: 0,
        };
    }

    let (target_pid, target_nick, target_is_gm) = if Arc::ptr_eq(reporter_arc, target_arc) {
        return SubmitReportResult {
            ok: true,
            err: 0,
            msg: "Denuncia ignorada.".to_string(),
            left,
        };
    } else {
        let tgt = target_arc.lock();
        (tgt.player_id, tgt.nickname.clone(), tgt.is_gm())
    };

    if reporter_pid == target_pid || target_is_gm {
        return SubmitReportResult {
            ok: true,
            err: 0,
            msg: "Denuncia ignorada.".to_string(),
            left,
        };
    }

    let pair = format!("{reporter_pid}:{target_pid}");
    if let Some(ref rm) = rm_opt {
        let dup = rm.lock().reported.contains_key(&pair);
        if dup {
            return SubmitReportResult {
                ok: false,
                err: REPORT_ERR_DUPLICATE,
                left,
                msg: "Voce ja denunciou este jogador nesta partida.".to_string(),
            };
        }
    } else if let Some(pool) = mgr.db_pool() {
        let since = report_since_24h(mgr, now_ms);
        if let Ok(Some(_)) = query_one_map(
            pool,
            "SELECT 1 FROM base_report_history WHERE sender_id=$1 AND owner_id=$2 AND date >= $3 LIMIT 1",
            &[&reporter_pid, &target_pid, &since],
        )
        .await
        {
            return SubmitReportResult {
                ok: false,
                err: REPORT_ERR_DUPLICATE,
                left,
                msg: "Voce ja denunciou este jogador hoje.".to_string(),
            };
        }
    }

    let detail: String = clean_chat_text(detail_raw).trim().chars().take(255).collect();
    let t_nick_clip: String = target_nick.chars().take(32).collect();
    let s_nick_clip: String = reporter_nick.chars().take(32).collect();

    if let Some(pool) = mgr.db_pool() {
        let Ok(client) = pool.get().await else {
            return SubmitReportResult {
                ok: false,
                err: REPORT_ERR_FAIL,
                left,
                msg: "Falha ao registrar denuncia.".to_string(),
            };
        };
        let date_num = now_num64(&now, "yyMMddHHmm");
        let rtype = db_report_type(kinds);
        if client
            .execute(
                "INSERT INTO base_report_history(date, owner_id, owner_nick, sender_id, sender_nick, type, message)
                 VALUES($1, $2, $3, $4, $5, $6, $7)",
                &[
                    &date_num,
                    &target_pid,
                    &t_nick_clip,
                    &reporter_pid,
                    &s_nick_clip,
                    &rtype,
                    &detail,
                ],
            )
            .await
            .is_err()
        {
            return SubmitReportResult {
                ok: false,
                err: REPORT_ERR_FAIL,
                left,
                msg: "Falha ao registrar denuncia.".to_string(),
            };
        }
        let rem = left - 1;
        let _ = client
            .execute(
                "UPDATE player_reports SET ticket_count=$1 WHERE owner_id=$2",
                &[&rem, &reporter_pid],
            )
            .await;
        let _ = client
            .execute(
                "UPDATE player_reports SET reported_count=reported_count+1 WHERE owner_id=$1",
                &[&target_pid],
            )
            .await;
    }

    if let Some(ref rm) = rm_opt {
        rm.lock().reported.insert(pair, true);
    }
    {
        let mut rep = reporter_arc.lock();
        rep.report.ticket_count = left - 1;
    }
    {
        let mut tgt = target_arc.lock();
        tgt.report.reported_count += 1;
    }

    notify_gms_of_report(mgr, &reporter_nick, &target_nick, kinds, &detail, rm_opt.as_ref()).await;
    if kinds.chat {
        let tgt_snapshot = target_arc.lock().clone();
        maybe_auto_mute_target(mgr, &tgt_snapshot, now_ms).await;
    }

    SubmitReportResult {
        ok: true,
        err: 0,
        left: left - 1,
        msg: format!(
            "Denuncia contra {} registrada. Tickets restantes: {}.",
            target_nick,
            left - 1
        ),
    }
}

async fn notify_gms_of_report(
    mgr: &GameManager,
    reporter_nick: &str,
    target_nick: &str,
    kinds: ReportKinds,
    detail: &str,
    rm: Option<&Arc<Mutex<Room>>>,
) {
    let mut tags = Vec::new();
    if kinds.chat {
        tags.push("chat");
    }
    if kinds.hack {
        tags.push("hack");
    }
    let mut hdr = format!(
        "[DENUNCIA] {} -> {} ({})",
        reporter_nick,
        target_nick,
        tags.join("+")
    );
    if !detail.is_empty() {
        hdr.push_str(": ");
        hdr.push_str(detail);
    }
    let mut lines = vec![hdr];
    if let Some(rm) = rm {
        let ring = {
            let guard = rm.lock();
            ring_lines(&guard.chat_ring, 12)
        };
        for l in ring {
            let mark = if l.nick == target_nick { ">>" } else { "  " };
            let dt = DateTime::<Utc>::from_timestamp_millis(l.t).unwrap_or_else(Utc::now);
            let ts = dt.format("%H:%M:%S");
            lines.push(format!("  {ts} {mark} {}: {}", l.nick, l.text));
        }
    }

    let sessions = mgr.online_sessions();
    for sess in sessions {
        let Some(acc_arc) = sess.account() else {
            continue;
        };
        let is_gm = acc_arc.lock().is_gm();
        if !is_gm {
            continue;
        }
        for line in &lines {
            sess.send_packet(&lobby_chat_ack(0, "Server", 5, false, line));
        }
    }
}

async fn maybe_auto_mute_target(mgr: &GameManager, target: &Account, now_ms: i64) {
    let Some(pool) = mgr.db_pool() else {
        return;
    };
    let since = report_since_24h(mgr, now_ms);
    let Ok(Some(row)) = query_one_map(
        pool,
        "SELECT count(DISTINCT sender_id) AS n FROM base_report_history
         WHERE owner_id=$1 AND (type & $2) = $2 AND date >= $3",
        &[&target.player_id, &REPORT_TYPE_CHAT, &since],
    )
    .await
    else {
        return;
    };
    if as_int(row.get("n")) < AUTO_MUTE_REPORTERS || is_muted(mgr, target, now_ms).await > 0 {
        return;
    }
    apply_mute_with_reason(
        mgr,
        target,
        AUTO_MUTE_MINUTES,
        &format!("Auto: {AUTO_MUTE_REPORTERS} chat reports in 24 h"),
        now_ms,
    )
    .await;
    mgr.send_account_id(
        target.player_id,
        &lobby_chat_ack(
            0,
            "Server",
            5,
            false,
            &format!(
                "Você foi silenciado por {AUTO_MUTE_MINUTES} minutos após denúncias de chat de vários jogadores."
            ),
        ),
    );
    let notice = lobby_chat_ack(
        0,
        "Server",
        5,
        false,
        &format!(
            "[DENUNCIA] {} silenciado {} min ({} denunciantes de chat em 24 h).",
            target.nickname, AUTO_MUTE_MINUTES, AUTO_MUTE_REPORTERS
        ),
    );
    for sess in mgr.online_sessions() {
        let Some(acc_arc) = sess.account() else {
            continue;
        };
        if acc_arc.lock().is_gm() {
            sess.send_packet(&notice);
        }
    }
}

pub async fn handle_report_ticket_req(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now_ms = mgr.cfg.now().timestamp_millis();
    let (low, mut p_snap) = {
        let p = acc_arc.lock();
        (report_low_rank(mgr, &p), p.clone())
    };
    let err_code = if low { REPORT_ERR_RANK } else { 0 };
    let can = if err_code == 0 {
        let left = tickets_left(mgr, &mut p_snap, now_ms).await;
        acc_arc.lock().report.ticket_count = p_snap.report.ticket_count;
        if left > 0 {
            1u8
        } else {
            0u8
        }
    } else {
        0u8
    };
    let mut w = Writer::new(16);
    w.write_h(3853).write_h(0).write_c(can).write_d(err_code);
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_report_submit(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let n_len = r.read_c().unwrap_or(0) as usize;
    let detail = r.read_u(n_len * 2).unwrap_or_default();
    let wire = r.read_c().unwrap_or(255);
    let m_len = r.read_c().unwrap_or(0) as usize;
    let nick = r.read_u(m_len * 2).unwrap_or_default();

    let Some(reporter_arc) = sess.account() else {
        return;
    };
    let ack = |err_code: u32| {
        let mut w = Writer::new(16);
        w.write_h(3851).write_h(0).write_d(err_code);
        sess.send_packet(&w.into_bytes());
    };

    let Some(kinds) = kinds_of_wire(i32::from(wire)) else {
        ack(REPORT_ERR_FAIL);
        return;
    };
    let trimmed_nick = nick.trim();
    let my_nick_empty = reporter_arc.lock().nickname.is_empty();
    if trimmed_nick.is_empty() || my_nick_empty {
        ack(REPORT_ERR_FAIL);
        return;
    }
    let Some(target_arc) = mgr.find_real_account_by_nick(trimmed_nick).await else {
        ack(REPORT_ERR_FAIL);
        return;
    };
    let res = submit_report_internal(mgr, &reporter_arc, &target_arc, kinds, &detail).await;
    ack(res.err);
}

pub async fn reports_summary(mgr: &GameManager, nick: &str, mut limit: i64) -> Vec<String> {
    if limit <= 0 {
        limit = 10;
    }
    let Some(pool) = mgr.db_pool() else {
        return vec!["Sem denuncias recentes.".to_string()];
    };
    let trimmed = nick.trim();
    let rows = if !trimmed.is_empty() {
        query_maps(
            pool,
            "SELECT * FROM base_report_history
             WHERE lower(owner_nick)=lower($1) OR lower(sender_nick)=lower($1)
             ORDER BY object_id DESC LIMIT $2",
            &[&trimmed, &limit],
        )
        .await
    } else {
        query_maps(
            pool,
            "SELECT * FROM base_report_history ORDER BY object_id DESC LIMIT $1",
            &[&limit],
        )
        .await
    };
    let Ok(rows) = rows else {
        return if !trimmed.is_empty() {
            vec![format!("No reports for '{nick}'.")]
        } else {
            vec!["No reports.".to_string()]
        };
    };
    if rows.is_empty() {
        return if !trimmed.is_empty() {
            vec![format!("No reports for '{nick}'.")]
        } else {
            vec!["No reports.".to_string()]
        };
    }

    let header = if !trimmed.is_empty() {
        format!("Reports of '{nick}' (last {}):", rows.len())
    } else {
        format!("Reports (last {}):", rows.len())
    };
    let mut out = vec![header];
    let tz = mgr.cfg.tz;
    for r in rows {
        let tp = as_int(r.get("type"));
        let mut kinds = Vec::new();
        if (tp & REPORT_TYPE_CHAT) != 0 {
            kinds.push("chat");
        }
        if (tp & REPORT_TYPE_HACK) != 0 {
            kinds.push("hack");
        }
        let kind_str = if kinds.is_empty() {
            "?".to_string()
        } else {
            kinds.join("+")
        };
        let raw_dt = as_int64(r.get("date")).to_string();
        let parsed = convert_date(&raw_dt, tz);
        let dt_str = if parsed > pb_shared::min_date(tz) {
            parsed.format("%d/%m %H:%M").to_string()
        } else {
            raw_dt
        };
        out.push(format!(
            "#{} {} {} <- {} [{}] {}",
            as_int64(r.get("object_id")),
            dt_str,
            as_str(r.get("owner_nick")),
            as_str(r.get("sender_nick")),
            kind_str,
            as_str(r.get("message"))
        ));
    }
    out
}
