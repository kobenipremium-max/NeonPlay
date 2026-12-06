use crate::db::{DbError, DB};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerDevice {
    pub player_id: i64,
    pub device_id: String,
    pub ip_address: String,
    pub user_agent: String,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
}

fn truncate_str(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

pub fn sanitize_device_id(raw: &str) -> String {
    truncate_str(raw.trim(), 128).to_string()
}

pub fn parse_pid_string(s: &str) -> i64 {
    s.trim().parse::<i64>().unwrap_or(0)
}

impl DB {
    pub async fn record_player_device(
        &self,
        player_id: i64,
        device_id: &str,
        ip: &str,
        ua: &str,
    ) -> Result<(), DbError> {
        if player_id <= 0 {
            return Ok(());
        }
        let dev = sanitize_device_id(device_id);
        if dev.is_empty() {
            return Ok(());
        }
        let ip = truncate_str(ip, 64);
        let ua = truncate_str(ua, 255);
        let client = self.pool.get().await?;
        client
            .execute(
                "INSERT INTO pb_player_devices (player_id, device_id, ip_address, user_agent, first_seen, last_seen)
                 VALUES ($1, $2, $3, $4, now(), now())
                 ON CONFLICT (player_id, device_id) DO UPDATE
                 SET ip_address = CASE WHEN EXCLUDED.ip_address <> '' THEN EXCLUDED.ip_address ELSE pb_player_devices.ip_address END,
                     user_agent = CASE WHEN EXCLUDED.user_agent <> '' THEN EXCLUDED.user_agent ELSE pb_player_devices.user_agent END,
                     last_seen = now()",
                &[&player_id, &dev, &ip, &ua],
            )
            .await?;
        Ok(())
    }

    pub async fn player_devices(&self, player_id: i64) -> Result<Vec<PlayerDevice>, DbError> {
        if player_id <= 0 {
            return Ok(Vec::new());
        }
        let client = self.pool.get().await?;
        let rows = client
            .query(
                "SELECT player_id, device_id, COALESCE(ip_address,''), COALESCE(user_agent,''), first_seen, last_seen
                   FROM pb_player_devices
                  WHERE player_id = $1
                  ORDER BY last_seen DESC
                  LIMIT 20",
                &[&player_id],
            )
            .await?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(PlayerDevice {
                player_id: r.get(0),
                device_id: r.get(1),
                ip_address: r.get(2),
                user_agent: r.get(3),
                first_seen: r.get(4),
                last_seen: r.get(5),
            });
        }
        Ok(out)
    }

    pub async fn latest_player_device(&self, player_id: i64) -> (String, String) {
        if player_id <= 0 {
            return (String::new(), String::new());
        }
        let Ok(client) = self.pool.get().await else {
            return (String::new(), String::new());
        };
        let Ok(Some(row)) = client
            .query_opt(
                "SELECT device_id, COALESCE(ip_address,'')
                   FROM pb_player_devices
                  WHERE player_id = $1
                  ORDER BY last_seen DESC
                  LIMIT 1",
                &[&player_id],
            )
            .await
        else {
            return (String::new(), String::new());
        };
        (row.get(0), row.get(1))
    }

    pub async fn is_device_banned(
        &self,
        device_id: &str,
        ip: &str,
    ) -> Result<(bool, String), DbError> {
        let dev = sanitize_device_id(device_id);
        let ip = ip.trim();
        let client = self.pool.get().await?;

        if !dev.is_empty() {
            if let Some(r) = client
                .query_opt(
                    "SELECT COALESCE(reason, '')
                       FROM banned_hwid
                      WHERE hwid = $1
                        AND (expires_at IS NULL OR expires_at > now())
                      ORDER BY id DESC
                      LIMIT 1",
                    &[&dev],
                )
                .await?
            {
                let mut reason: String = r.get(0);
                if reason.is_empty() {
                    reason = "Perangkat diblokir".to_string();
                }
                return Ok((true, reason));
            }
        }

        let mut vals: Vec<&str> = Vec::with_capacity(2);
        if !dev.is_empty() {
            vals.push(&dev);
        }
        if !ip.is_empty() && ip != "unknown" {
            vals.push(ip);
        }

        for v in vals {
            if let Some(r) = client
                .query_opt(
                    "SELECT COALESCE(reason, '')
                       FROM base_ban_history
                      WHERE type IN ('DEVICE', 'IP4', 'MAC')
                        AND value = $1
                        AND expire_date > now()
                      ORDER BY object_id DESC
                      LIMIT 1",
                    &[&v],
                )
                .await?
            {
                let mut reason: String = r.get(0);
                if reason.is_empty() {
                    reason = "Perangkat/IP diblokir".to_string();
                }
                return Ok((true, reason));
            }
        }

        Ok((false, String::new()))
    }

    pub async fn ban_device(
        &self,
        player_id: i64,
        device_id: &str,
        reason: &str,
        banned_by: &str,
        days: i32,
    ) -> Result<usize, DbError> {
        let mut reason = reason.trim().to_string();
        if reason.is_empty() {
            reason = "Device Ban".to_string();
        }
        reason = truncate_str(&reason, 250).to_string();

        let mut banned_by = banned_by.trim().to_string();
        if banned_by.is_empty() {
            banned_by = "GM".to_string();
        }
        banned_by = truncate_str(&banned_by, 50).to_string();

        let now_utc = Utc::now();
        let now_naive = now_utc.naive_utc();
        let (exp_naive, hist_exp_naive): (Option<NaiveDateTime>, NaiveDateTime) = if days > 0 {
            let t = (now_utc + Duration::days(i64::from(days))).naive_utc();
            (Some(t), t)
        } else {
            (None, (now_utc + Duration::days(36500)).naive_utc())
        };

        let mut seen: HashSet<String> = HashSet::new();
        let mut targets: Vec<String> = Vec::new();
        let dev = sanitize_device_id(device_id);
        if !dev.is_empty() {
            seen.insert(dev.clone());
            targets.push(dev);
        }
        if player_id > 0 {
            if let Ok(devs) = self.player_devices(player_id).await {
                for pd in devs {
                    if pd.device_id.is_empty() {
                        continue;
                    }
                    if seen.insert(pd.device_id.clone()) {
                        targets.push(pd.device_id);
                    }
                }
            }
        }

        let client = self.pool.get().await?;
        let mut banned_count = 0usize;
        for hwid in targets {
            client
                .execute(
                    "INSERT INTO banned_hwid (hwid, reason, banned_by, banned_at, expires_at)
                     VALUES ($1, $2, $3, now(), $4)",
                    &[&hwid, &reason, &banned_by, &exp_naive],
                )
                .await?;
            let _ = client
                .execute(
                    "INSERT INTO base_ban_history (owner_id, player_id, type, value, reason, start_date, expire_date)
                     VALUES ($1, $1, 'DEVICE', $2, $3, $4, $5)",
                    &[&player_id, &hwid, &reason, &now_naive, &hist_exp_naive],
                )
                .await;
            banned_count += 1;
        }
        Ok(banned_count)
    }

    pub async fn unban_player_devices(&self, player_id: i64) -> Result<(), DbError> {
        if player_id <= 0 {
            return Ok(());
        }
        let devs = self.player_devices(player_id).await?;
        let client = self.pool.get().await?;
        for pd in devs {
            if pd.device_id.is_empty() {
                continue;
            }
            let _ = client
                .execute(
                    "UPDATE banned_hwid SET expires_at = now() WHERE hwid = $1 AND (expires_at IS NULL OR expires_at > now())",
                    &[&pd.device_id],
                )
                .await;
            let _ = client
                .execute(
                    "UPDATE base_ban_history SET expire_date = now() WHERE type = 'DEVICE' AND value = $1 AND expire_date > now()",
                    &[&pd.device_id],
                )
                .await;
        }
        Ok(())
    }

    pub async fn unban_hwid_by_id(&self, ban_id: i64) -> Result<(), DbError> {
        if ban_id <= 0 {
            return Ok(());
        }
        let client = self.pool.get().await?;
        let bid = ban_id as i32;
        let hwid: Option<String> = client
            .query_opt("SELECT hwid FROM banned_hwid WHERE id = $1", &[&bid])
            .await
            .ok()
            .flatten()
            .map(|r| r.get(0));
        client
            .execute(
                "UPDATE banned_hwid SET expires_at = now() WHERE id = $1",
                &[&bid],
            )
            .await?;
        if let Some(h) = hwid {
            if !h.is_empty() {
                let _ = client
                    .execute(
                        "UPDATE base_ban_history SET expire_date = now() WHERE type = 'DEVICE' AND value = $1 AND expire_date > now()",
                        &[&h],
                    )
                    .await;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn record_ac_detection(
        &self,
        player_id: i64,
        hwid: &str,
        ip: &str,
        det_type: &str,
        item: &str,
        action: &str,
        details: &str,
    ) -> Result<i64, DbError> {
        let hwid = sanitize_device_id(hwid);
        let ip = truncate_str(ip, 64);
        let det_type = truncate_str(det_type, 50);
        let item = truncate_str(item, 255);
        let action = truncate_str(action, 50);
        let pid = player_id as i32;

        let client = self.pool.get().await?;
        let row = client
            .query_one(
                "INSERT INTO anticheat_detections (player_id, hwid, ip_address, detection_type, detected_item, action_taken, detected_at, details)
                 VALUES ($1, $2, $3, $4, $5, $6, now(), $7)
                 RETURNING id",
                &[&pid, &hwid, &ip, &det_type, &item, &action, &details],
            )
            .await?;
        let id: i64 = row
            .try_get::<_, i32>(0)
            .map(i64::from)
            .or_else(|_| row.try_get::<_, i64>(0))?;
        Ok(id)
    }

    pub async fn recent_ac_kick_count(
        &self,
        player_id: i64,
        window: std::time::Duration,
    ) -> Result<i32, DbError> {
        if player_id <= 0 {
            return Ok(0);
        }
        let pid = player_id as i32;
        let win_chrono = Duration::from_std(window).unwrap_or_else(|_| Duration::seconds(0));
        let since = (Utc::now() - win_chrono).naive_utc();
        let client = self.pool.get().await?;
        let row = client
            .query_one(
                "SELECT count(*)::int
                   FROM anticheat_detections
                  WHERE player_id = $1
                    AND detected_at >= $2",
                &[&pid, &since],
            )
            .await?;
        let cnt: i32 = row.get(0);
        Ok(cnt)
    }
}
