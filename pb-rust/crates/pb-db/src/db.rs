use crate::password::{is_stored_token, stored_token, PasswordError};
use chrono::{DateTime, NaiveDateTime, Utc};
use deadpool_postgres::{
    BuildError, Config as PgPoolConfig, ConfigError as PgConfigError, ManagerConfig, Pool,
    PoolConfig, PoolError, RecyclingMethod, Runtime,
};
use pb_config::Config;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, RootCertStore, SignatureScheme};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use thiserror::Error;
use tokio_postgres::types::ToSql;
use tokio_postgres::NoTls;
use tokio_postgres_rustls::MakeRustlsConnect;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct APIError {
    pub status: u16,
    pub message: String,
}

impl APIError {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

impl fmt::Display for APIError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for APIError {}

pub type ApiError = APIError;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("postgres error: {0}")]
    Pg(#[from] tokio_postgres::Error),
    #[error("pool error: {0}")]
    Pool(#[from] PoolError),
    #[error("pool config error: {0}")]
    Config(#[from] PgConfigError),
    #[error("pool build error: {0}")]
    Build(#[from] BuildError),
    #[error("{0}")]
    Api(#[from] APIError),
    #[error("password error: {0}")]
    Password(#[from] PasswordError),
    #[error("{0}")]
    Message(String),
}

impl DbError {
    pub fn api_status(&self) -> Option<u16> {
        match self {
            Self::Api(e) => Some(e.status),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AccountRow {
    pub player_id: i64,
    pub username: String,
    pub password: String,
    pub nickname: String,
    pub rank: i32,
    pub gold: i32,
    pub cash: i32,
    pub tags: i32,
    pub access: i32,
    pub online: bool,
    pub clan_id: i32,
    pub ban_object_id: i64,
    pub status: u32,
    pub cafe_pc: i32,
}

#[derive(Debug, Clone)]
pub struct ServerRow {
    pub id: i32,
    pub state: bool,
    pub host: String,
    pub port: i32,
    pub server_type: String,
    pub is_mobile: bool,
    pub max_players: i32,
    pub channel_players: i32,
    pub gateway: String,
    pub name: String,
    pub category: String,
}

#[derive(Debug, Clone)]
pub struct ChannelRow {
    pub server_id: i32,
    pub id: i32,
    pub channel_type: String,
    pub max_rooms: i32,
}

#[derive(Debug, Clone)]
pub struct BanInfo {
    pub object_id: i64,
    pub expire: DateTime<Utc>,
}

#[derive(Debug)]
struct AcceptAllVerifier {
    schemes: Vec<SignatureScheme>,
}

impl AcceptAllVerifier {
    fn new() -> Self {
        let schemes = rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes();
        Self { schemes }
    }
}

impl ServerCertVerifier for AcceptAllVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.schemes.clone()
    }
}

fn strip_sslmode_query(raw_url: &str) -> String {
    let Some((base, query)) = raw_url.split_once('?') else {
        return raw_url.to_string();
    };
    let filtered: Vec<&str> = query
        .split('&')
        .filter(|part| !part.is_empty() && !part.starts_with("sslmode="))
        .collect();
    if filtered.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{}", filtered.join("&"))
    }
}

fn build_rustls_config(strict: bool) -> ClientConfig {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    if strict {
        let mut roots = RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("safe default TLS protocol versions")
            .with_root_certificates(roots)
            .with_no_client_auth()
    } else {
        let mut tls_cfg = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("safe default TLS protocol versions")
            .with_root_certificates(RootCertStore::empty())
            .with_no_client_auth();
        tls_cfg
            .dangerous()
            .set_certificate_verifier(Arc::new(AcceptAllVerifier::new()));
        tls_cfg
    }
}

#[derive(Clone)]
pub struct DB {
    pub pool: Pool,
}

impl fmt::Debug for DB {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DB").finish_non_exhaustive()
    }
}

impl DB {
    pub async fn open(cfg: &Config) -> Result<Self, DbError> {
        let mut pg_cfg = PgPoolConfig::new();
        if !cfg.db_url.is_empty() {
            let conn_str = if cfg.db_ssl {
                strip_sslmode_query(&cfg.db_url)
            } else {
                cfg.db_url.clone()
            };
            pg_cfg.url = Some(conn_str);
        } else {
            pg_cfg.host = Some(cfg.db_host.clone());
            pg_cfg.port = Some(cfg.db_port);
            pg_cfg.dbname = Some(cfg.db_name.clone());
            pg_cfg.user = Some(cfg.db_user.clone());
            pg_cfg.password = Some(cfg.db_pass.clone());
        }

        pg_cfg.pool = Some(PoolConfig::new(24));
        pg_cfg.manager = Some(ManagerConfig {
            recycling_method: RecyclingMethod::Fast,
        });

        let pool = if cfg.db_ssl {
            pg_cfg.ssl_mode = Some(deadpool_postgres::SslMode::Require);
            let tls_cfg = build_rustls_config(cfg.db_ssl_strict);
            let connector = MakeRustlsConnect::new(tls_cfg);
            pg_cfg
                .create_pool(Some(Runtime::Tokio1), connector)
                .map_err(|e| DbError::Message(e.to_string()))?
        } else {
            pg_cfg
                .create_pool(Some(Runtime::Tokio1), NoTls)
                .map_err(|e| DbError::Message(e.to_string()))?
        };

        let client = pool.get().await?;
        client.simple_query("SELECT 1").await?;

        Ok(Self { pool })
    }

    pub fn from_pool(pool: Pool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &Pool {
        &self.pool
    }

    pub fn close(&self) {
        self.pool.close();
    }

    pub async fn ensure_schemas(&self) -> Result<(), DbError> {
        let stmts = [
            "ALTER TABLE system_servers ADD COLUMN IF NOT EXISTS gateway text NOT NULL DEFAULT ''",
            "ALTER TABLE system_servers ADD COLUMN IF NOT EXISTS name text NOT NULL DEFAULT ''",
            "ALTER TABLE system_servers ADD COLUMN IF NOT EXISTS category text NOT NULL DEFAULT ''",
            "CREATE TABLE IF NOT EXISTS account_api_credentials (
                username varchar(16) PRIMARY KEY,
                password_hash text NOT NULL,
                created_at timestamptz NOT NULL DEFAULT now(),
                updated_at timestamptz NOT NULL DEFAULT now()
            )",
            "CREATE TABLE IF NOT EXISTS pb_private_claims (
                player_id bigint NOT NULL,
                claim_key text NOT NULL,
                claimed_at timestamptz NOT NULL DEFAULT now(),
                PRIMARY KEY (player_id, claim_key)
            )",
            "CREATE TABLE IF NOT EXISTS pb_gm_audit_log (
                id bigserial PRIMARY KEY,
                actor_id bigint NOT NULL,
                actor_nick text NOT NULL,
                actor_level int NOT NULL,
                action text NOT NULL,
                target text NOT NULL,
                detail text NOT NULL DEFAULT '',
                created_at timestamptz NOT NULL DEFAULT now()
            )",
            "CREATE TABLE IF NOT EXISTS pb_gm_redeem_codes (
                code text PRIMARY KEY,
                label text NOT NULL,
                gold int NOT NULL DEFAULT 0,
                cash int NOT NULL DEFAULT 0,
                vip_tier int NOT NULL DEFAULT 0,
                item_id int NOT NULL DEFAULT 0,
                item_name text NOT NULL DEFAULT '',
                item_days int NOT NULL DEFAULT 0,
                max_uses int NOT NULL DEFAULT 0,
                active boolean NOT NULL DEFAULT true,
                created_at timestamptz NOT NULL DEFAULT now()
            )",
            "CREATE TABLE IF NOT EXISTS pb_gm_vip_items (
                item_id int PRIMARY KEY,
                name text NOT NULL,
                category text NOT NULL,
                days int NOT NULL DEFAULT 3,
                cash int NOT NULL DEFAULT 3000,
                min_vip int NOT NULL DEFAULT 0,
                note text NOT NULL DEFAULT '',
                active boolean NOT NULL DEFAULT true,
                sort_order int NOT NULL DEFAULT 100
            )",
            "CREATE TABLE IF NOT EXISTS pb_player_devices (
                player_id bigint NOT NULL,
                device_id text NOT NULL,
                ip_address text NOT NULL DEFAULT '',
                user_agent text NOT NULL DEFAULT '',
                first_seen timestamptz NOT NULL DEFAULT now(),
                last_seen timestamptz NOT NULL DEFAULT now(),
                PRIMARY KEY (player_id, device_id)
            )",
            "CREATE TABLE IF NOT EXISTS pb_player_hud_configs (
                player_id bigint PRIMARY KEY,
                config_json text NOT NULL,
                updated_at bigint NOT NULL DEFAULT 0
            )",
            "CREATE TABLE IF NOT EXISTS banned_hwid (
                id serial PRIMARY KEY,
                hwid varchar(255) NOT NULL,
                reason varchar(255),
                banned_by varchar(50),
                banned_at timestamp(6) without time zone DEFAULT CURRENT_TIMESTAMP,
                expires_at timestamp(6) without time zone
            )",
            "CREATE INDEX IF NOT EXISTS idx_banned_hwid_hwid ON banned_hwid(hwid)",
            "CREATE TABLE IF NOT EXISTS anticheat_detections (
                id serial PRIMARY KEY,
                player_id integer,
                hwid varchar(255),
                ip_address varchar(64),
                detection_type varchar(50) NOT NULL,
                detected_item varchar(255) NOT NULL,
                action_taken varchar(50) NOT NULL,
                detected_at timestamp(6) without time zone DEFAULT CURRENT_TIMESTAMP,
                details text
            )",
            "ALTER TABLE anticheat_detections ALTER COLUMN ip_address TYPE varchar(64)",
        ];

        let client = self.pool.get().await?;
        for stmt in stmts {
            client.batch_execute(stmt).await?;
        }
        Ok(())
    }

    pub async fn account_by_token(&self, token: &str) -> Result<Option<AccountRow>, DbError> {
        if token.is_empty() || is_stored_token(token) {
            return Ok(None);
        }
        let hashed = stored_token(token);
        let client = self.pool.get().await?;
        let row = client
            .query_opt(
                "SELECT player_id, COALESCE(username,''), COALESCE(password,''), COALESCE(nickname,''),
                        COALESCE(rank,0), COALESCE(gold,0), COALESCE(cash,0), COALESCE(tags,0),
                        COALESCE(access_level,0), COALESCE(online,false), COALESCE(clan_id,0),
                        COALESCE(ban_object_id,0), COALESCE(status,0)::bigint, COALESCE(pc_cafe,0), COALESCE(token,'')
                   FROM accounts
                  WHERE token = $1 OR token = $2
                  LIMIT 1",
                &[&hashed, &token],
            )
            .await?;

        let Some(r) = row else {
            return Ok(None);
        };

        let status64: i64 = r.get(12);
        let cur_tok: String = r.get(14);
        let acc = AccountRow {
            player_id: r.get(0),
            username: r.get(1),
            password: r.get(2),
            nickname: r.get(3),
            rank: r.get(4),
            gold: r.get(5),
            cash: r.get(6),
            tags: r.get(7),
            access: r.get(8),
            online: r.get(9),
            clan_id: r.get(10),
            ban_object_id: r.get(11),
            status: status64 as u32,
            cafe_pc: r.get(13),
        };

        if cur_tok != hashed {
            let _ = client
                .execute(
                    "UPDATE accounts SET token=$1 WHERE player_id=$2 AND token=$3",
                    &[&hashed, &acc.player_id, &token],
                )
                .await;
        }

        Ok(Some(acc))
    }

    pub async fn update_account_col(
        &self,
        player_id: i64,
        col: &str,
        val: &(dyn ToSql + Sync),
    ) -> Result<(), DbError> {
        let sql = match col {
            "online" => "UPDATE accounts SET online=$1 WHERE player_id=$2",
            "status" => "UPDATE accounts SET status=$1 WHERE player_id=$2",
            "mac_address" => "UPDATE accounts SET mac_address=$1::text::macaddr WHERE player_id=$2",
            "ban_object_id" => "UPDATE accounts SET ban_object_id=$1 WHERE player_id=$2",
            _ => {
                return Err(DbError::Message(format!("invalid account column: {col}")));
            }
        };
        let client = self.pool.get().await?;
        client.execute(sql, &[val, &player_id]).await?;
        Ok(())
    }

    pub async fn reset_stale_online(&self) -> Result<u64, DbError> {
        let client = self.pool.get().await?;
        let n = client
            .execute("UPDATE accounts SET online=false WHERE online=true", &[])
            .await?;
        Ok(n)
    }

    pub async fn account_by_username(&self, username: &str) -> Result<Option<AccountRow>, DbError> {
        let client = self.pool.get().await?;
        let row = client
            .query_opt(
                "SELECT player_id, COALESCE(username,''), COALESCE(password,''), COALESCE(nickname,''),
                        COALESCE(rank,0), COALESCE(gold,0), COALESCE(cash,0), COALESCE(tags,0),
                        COALESCE(access_level,0), COALESCE(online,false), COALESCE(clan_id,0),
                        COALESCE(ban_object_id,0), COALESCE(status,0)::bigint, COALESCE(pc_cafe,0)
                   FROM accounts
                  WHERE username = $1
                  LIMIT 1",
                &[&username],
            )
            .await?;

        let Some(r) = row else {
            return Ok(None);
        };
        let status64: i64 = r.get(12);
        Ok(Some(AccountRow {
            player_id: r.get(0),
            username: r.get(1),
            password: r.get(2),
            nickname: r.get(3),
            rank: r.get(4),
            gold: r.get(5),
            cash: r.get(6),
            tags: r.get(7),
            access: r.get(8),
            online: r.get(9),
            clan_id: r.get(10),
            ban_object_id: r.get(11),
            status: status64 as u32,
            cafe_pc: r.get(13),
        }))
    }

    pub async fn set_account_online(&self, player_id: i64, online: bool) -> Result<(), DbError> {
        self.update_account_col(player_id, "online", &online).await
    }

    pub async fn set_account_status(&self, player_id: i64, status: i64) -> Result<(), DbError> {
        self.update_account_col(player_id, "status", &status).await
    }

    pub async fn set_account_ban_object_id(
        &self,
        player_id: i64,
        ban_object_id: i64,
    ) -> Result<(), DbError> {
        self.update_account_col(player_id, "ban_object_id", &ban_object_id)
            .await
    }

    pub async fn set_account_mac(&self, player_id: i64, mac: &str) -> Result<(), DbError> {
        self.update_account_col(player_id, "mac_address", &mac)
            .await
    }

    pub async fn active_ban_for_player(&self, player_id: i64) -> Result<Option<BanInfo>, DbError> {
        let client = self.pool.get().await?;
        let now_naive = Utc::now().naive_utc();
        let row = client
            .query_opt(
                "SELECT object_id, expire_date FROM base_ban_history
                  WHERE (owner_id=$1 OR player_id=$1) AND expire_date > $2 AND type <> 'MUTE'
                  ORDER BY object_id DESC LIMIT 1",
                &[&player_id, &now_naive],
            )
            .await?;

        Ok(row.map(|r| {
            let exp_naive: NaiveDateTime = r.get(1);
            BanInfo {
                object_id: r.get(0),
                expire: DateTime::<Utc>::from_naive_utc_and_offset(exp_naive, Utc),
            }
        }))
    }

    pub async fn account_ban_expire(&self, object_id: i64) -> Result<Option<DateTime<Utc>>, DbError> {
        let client = self.pool.get().await?;
        let row = client
            .query_opt(
                "SELECT expire_date FROM base_ban_history WHERE object_id=$1",
                &[&object_id],
            )
            .await?;
        Ok(row.map(|r| {
            let exp_naive: NaiveDateTime = r.get(0);
            DateTime::<Utc>::from_naive_utc_and_offset(exp_naive, Utc)
        }))
    }

    pub async fn is_banned(&self, a: &AccountRow) -> Result<bool, DbError> {
        if a.access == -1 {
            return Ok(true);
        }
        let client = self.pool.get().await?;
        let row = client
            .query_one(
                "SELECT (SELECT count(*) FROM base_auto_ban WHERE owner_id=$1)
                      + (SELECT count(*) FROM base_ban_history WHERE owner_id=$1 AND type <> 'MUTE')",
                &[&a.player_id],
            )
            .await?;
        let n: i64 = row.get(0);
        Ok(n > 0)
    }

    pub async fn ban_status(&self, mac: &str, ip: &str) -> Result<(bool, bool), DbError> {
        let client = self.pool.get().await?;
        let rows = client
            .query(
                "SELECT type, value, expire_date FROM base_ban_history WHERE value IN ($1, $2)",
                &[&mac, &ip],
            )
            .await?;

        let now = Utc::now().naive_utc();
        let mut mac_banned = false;
        let mut ip_banned = false;
        for r in rows {
            let typ: String = r.get(0);
            let val: String = r.get(1);
            let exp: NaiveDateTime = r.get(2);
            if exp < now {
                continue;
            }
            if typ == "MAC" && val == mac {
                mac_banned = true;
            } else if typ == "IP4" && val == ip {
                ip_banned = true;
            }
        }
        Ok((mac_banned, ip_banned))
    }

    pub async fn system_servers(&self) -> Result<Vec<ServerRow>, DbError> {
        let client = self.pool.get().await?;
        let rows = client
            .query(
                "SELECT id, state, host, port, type, is_mobile, max_players, channel_players,
                        COALESCE(gateway,''), COALESCE(name,''), COALESCE(category,'')
                   FROM system_servers ORDER BY id ASC",
                &[],
            )
            .await?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(ServerRow {
                id: r.get(0),
                state: r.get(1),
                host: r.get(2),
                port: r.get(3),
                server_type: r.get(4),
                is_mobile: r.get(5),
                max_players: r.get(6),
                channel_players: r.get(7),
                gateway: r.get(8),
                name: r.get(9),
                category: r.get(10),
            });
        }
        Ok(out)
    }

    pub async fn system_channels(&self) -> Result<Vec<ChannelRow>, DbError> {
        let client = self.pool.get().await?;
        let rows = client
            .query(
                "SELECT server_id, id, type, max_rooms FROM system_channels ORDER BY server_id ASC, id ASC",
                &[],
            )
            .await?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(ChannelRow {
                server_id: r.get(0),
                id: r.get(1),
                channel_type: r.get(2),
                max_rooms: r.get(3),
            });
        }
        Ok(out)
    }

    pub async fn online_counts(&self) -> Result<(HashMap<i32, i32>, HashMap<String, i32>), DbError> {
        let client = self.pool.get().await?;
        let rows = client
            .query(
                "SELECT ((status >> 16) & 255)::int AS srv, (status & 255)::int AS ch, count(*)::int AS n
                   FROM accounts WHERE online GROUP BY 1, 2",
                &[],
            )
            .await?;

        let mut servers: HashMap<i32, i32> = HashMap::new();
        let mut channels: HashMap<String, i32> = HashMap::new();
        for r in rows {
            let srv: i32 = r.get(0);
            let ch: i32 = r.get(1);
            let n: i32 = r.get(2);
            if srv == 255 {
                continue;
            }
            *servers.entry(srv).or_insert(0) += n;
            if ch != 255 {
                channels.insert(format!("{srv}:{ch}"), n);
            }
        }
        Ok((servers, channels))
    }

    pub async fn get_player_hud_config(&self, player_id: i64) -> Result<(String, i64), DbError> {
        let client = self.pool.get().await?;
        let row = client
            .query_opt(
                "SELECT config_json, updated_at FROM pb_player_hud_configs WHERE player_id = $1",
                &[&player_id],
            )
            .await?;
        match row {
            Some(r) => Ok((r.get(0), r.get(1))),
            None => Ok((String::new(), 0)),
        }
    }

    pub async fn save_player_hud_config(
        &self,
        player_id: i64,
        config_json: &str,
        updated_at: i64,
    ) -> Result<(), DbError> {
        let client = self.pool.get().await?;
        client
            .execute(
                "INSERT INTO pb_player_hud_configs (player_id, config_json, updated_at)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (player_id) DO UPDATE
                 SET config_json = EXCLUDED.config_json,
                     updated_at = EXCLUDED.updated_at
                 WHERE EXCLUDED.updated_at >= pb_player_hud_configs.updated_at",
                &[&player_id, &config_json, &updated_at],
            )
            .await?;
        Ok(())
    }
}
