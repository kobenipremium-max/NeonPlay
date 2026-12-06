use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub struct ServerConfigJson {
    pub config_id: i32,
    pub client_version: String,
    #[serde(rename = "AccessUFL")]
    pub access_ufl: bool,
    pub user_file_list: String,
    #[serde(rename = "ChannelOnlyGM")]
    pub channel_only_gm: bool,
    pub enable_clan: bool,
    pub enable_ticket: bool,
    pub enable_tags: bool,
    pub enable_playtime: bool,
    pub enable_missions: bool,
}

impl Default for ServerConfigJson {
    fn default() -> Self {
        Self {
            config_id: 1,
            client_version: "1.0".to_string(),
            access_ufl: false,
            user_file_list: String::new(),
            channel_only_gm: false,
            enable_clan: true,
            enable_ticket: true,
            enable_tags: true,
            enable_playtime: true,
            enable_missions: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub struct PlaytimeEvent {
    pub id: i32,
    pub begin: i32,
    pub ended: i32,
    pub priority: bool,
    pub period: bool,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub runtime_dir: PathBuf,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub db_url: String,
    pub db_host: String,
    pub db_port: u16,
    pub db_name: String,
    pub db_user: String,
    pub db_pass: String,
    pub db_ssl: bool,
    pub db_ssl_strict: bool,
    pub auth_host: String,
    pub auth_port: u16,
    pub game_host: String,
    pub game_port_base: u16,
    pub web_host: String,
    pub web_port: u16,
    pub web_origins: Vec<String>,
    pub trust_proxy: bool,
    pub no_tcp: bool,
    pub idle_kick_min: i32,
    pub web_msg_burst: f64,
    pub web_msg_per_sec: f64,
    pub web_max_conn_per_ip: i32,
    pub pkt_burst: f64,
    pub pkt_per_sec: f64,
    pub advertise_host: String,
    pub ticket_secret_raw: String,
    pub game_server_ids: Vec<i32>,
    pub node_gateway: String,
    pub node_id: String,
    pub match_data_path: PathBuf,
    pub match_udp_addr: String,
    pub match_public_ip: String,
    pub stun_urls: Vec<String>,
    pub assets_dir: String,
    pub web_dist_dir: String,
    pub gm_dist_dir: String,
    pub test_mode: bool,
    pub throttle_seconds: i32,
    pub min_user_size: i32,
    pub max_user_size: i32,
    pub min_pass_size: i32,
    pub update_interval: i32,
    pub interval_enter_room_after_kick_seconds: i32,
    pub server: ServerConfigJson,
    pub udp_type: i32,
    pub match_port: u16,
    pub max_exp_reward: i32,
    pub max_gold_reward: i32,
    pub max_cash_reward: i32,
    pub win_cash_per_battle: bool,
    pub show_cash_receive_warn: bool,
    pub max_latency: i32,
    pub max_repeat_latency: i32,
    pub max_buy_item_days: i32,
    pub max_buy_item_units: i32,
    pub min_create_rank: i32,
    pub min_create_gold: i32,
    pub max_active_clans: i32,
    pub report_min_rank: i32,
    pub report_tickets: i32,
    pub vote_min_rank: i32,
    pub dev_ops: bool,
    pub battle_strikes: i32,
    pub time_zone: String,
    pub tz: Tz,
    pub playtime_events: Vec<PlaytimeEvent>,
}

impl Config {
    pub fn now(&self) -> DateTime<Tz> {
        Utc::now().with_timezone(&self.tz)
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            runtime_dir: PathBuf::from("runtime"),
            config_dir: PathBuf::from("runtime").join("Config"),
            data_dir: PathBuf::from("runtime").join("Data"),
            db_url: String::new(),
            db_host: "127.0.0.1".to_string(),
            db_port: 5433,
            db_name: "pb".to_string(),
            db_user: "postgres".to_string(),
            db_pass: "postgres".to_string(),
            db_ssl: false,
            db_ssl_strict: false,
            auth_host: "0.0.0.0".to_string(),
            auth_port: 39290,
            game_host: "0.0.0.0".to_string(),
            game_port_base: 39290,
            web_host: "0.0.0.0".to_string(),
            web_port: 8090,
            web_origins: Vec::new(),
            trust_proxy: false,
            no_tcp: false,
            idle_kick_min: 0,
            web_msg_burst: 300.0,
            web_msg_per_sec: 150.0,
            web_max_conn_per_ip: 32,
            pkt_burst: 60.0,
            pkt_per_sec: 30.0,
            advertise_host: String::new(),
            ticket_secret_raw: String::new(),
            game_server_ids: Vec::new(),
            node_gateway: String::new(),
            node_id: String::new(),
            match_data_path: PathBuf::from("..")
                .join("PBLabs")
                .join("src")
                .join("host")
                .join("data")
                .join("matchData.json"),
            match_udp_addr: String::new(),
            match_public_ip: String::new(),
            stun_urls: Vec::new(),
            assets_dir: PathBuf::from("..")
                .join("staged-assets-mobile")
                .join("assets")
                .to_string_lossy()
                .into_owned(),
            web_dist_dir: PathBuf::from(".")
                .join("web-dist")
                .to_string_lossy()
                .into_owned(),
            gm_dist_dir: PathBuf::from(".")
                .join("web")
                .join("gm")
                .to_string_lossy()
                .into_owned(),
            test_mode: true,
            throttle_seconds: 0,
            min_user_size: 4,
            max_user_size: 16,
            min_pass_size: 4,
            update_interval: 2,
            interval_enter_room_after_kick_seconds: 30,
            server: ServerConfigJson::default(),
            udp_type: 3,
            match_port: 40009,
            max_exp_reward: 1000,
            max_gold_reward: 1000,
            max_cash_reward: 1000,
            win_cash_per_battle: false,
            show_cash_receive_warn: false,
            max_latency: 0,
            max_repeat_latency: 0,
            max_buy_item_days: 0,
            max_buy_item_units: 0,
            min_create_rank: 0,
            min_create_gold: 0,
            max_active_clans: 0,
            report_min_rank: 3,
            report_tickets: 3,
            vote_min_rank: 5,
            dev_ops: false,
            battle_strikes: 0,
            time_zone: "UTC".to_string(),
            tz: Tz::UTC,
            playtime_events: Vec::new(),
        }
    }
}

fn parse_ini(text: &str) -> HashMap<String, HashMap<String, String>> {
    let mut out: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut sec = String::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
            sec = line[1..line.len() - 1].to_string();
            out.entry(sec.clone()).or_default();
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            if !k.is_empty() {
                out.entry(sec.clone())
                    .or_default()
                    .insert(k.to_string(), v.trim().to_string());
            }
        }
    }
    out
}

fn env_opt(keys: &[&str]) -> Option<String> {
    for &k in keys {
        if let Ok(v) = env::var(k) {
            return Some(v);
        }
    }
    None
}

fn env_nonempty(keys: &[&str]) -> Option<String> {
    for &k in keys {
        if let Ok(v) = env::var(k) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn env_or(k: &str, def: &str) -> String {
    env::var(k).unwrap_or_else(|_| def.to_string())
}

fn env_or_any(keys: &[&str], def: &str) -> String {
    env_opt(keys).unwrap_or_else(|| def.to_string())
}

fn env_bool_any(keys: &[&str], def: bool) -> bool {
    match env_opt(keys) {
        Some(v) => matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        None => def,
    }
}

fn env_int(k: &str, def: i32) -> i32 {
    env::var(k)
        .ok()
        .and_then(|v| v.trim().parse::<i32>().ok())
        .unwrap_or(def)
}

fn env_int_any(keys: &[&str], def: i32) -> i32 {
    for &k in keys {
        if let Ok(v) = env::var(k) {
            if let Ok(parsed) = v.trim().parse::<i32>() {
                return parsed;
            }
        }
    }
    def
}

fn env_float(k: &str, def: f64) -> f64 {
    env::var(k)
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or(def)
}

fn ini_get<'a>(
    ini: &'a HashMap<String, HashMap<String, String>>,
    sec: &str,
    k: &str,
) -> Option<&'a str> {
    ini.get(sec).and_then(|m| m.get(k)).map(|s| s.as_str())
}

fn ini_str(
    ini: &HashMap<String, HashMap<String, String>>,
    sec: &str,
    k: &str,
    def: &str,
) -> String {
    ini_get(ini, sec, k)
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| def.to_string())
}

fn ini_bool(ini: &HashMap<String, HashMap<String, String>>, sec: &str, k: &str, def: bool) -> bool {
    match ini_get(ini, sec, k) {
        Some(v) => v.eq_ignore_ascii_case("true"),
        None => def,
    }
}

fn ini_int(ini: &HashMap<String, HashMap<String, String>>, sec: &str, k: &str, def: i32) -> i32 {
    ini_get(ini, sec, k)
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(def)
}

fn json_as_bool(row: &serde_json::Map<String, serde_json::Value>, k: &str, def: bool) -> bool {
    match row.get(k) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => def,
    }
}

fn json_as_str(row: &serde_json::Map<String, serde_json::Value>, k: &str) -> String {
    match row.get(k) {
        Some(serde_json::Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

fn load_server_config(data_dir: &Path, config_id: i32) -> ServerConfigJson {
    let mut cfg = ServerConfigJson {
        config_id,
        ..Default::default()
    };
    let Ok(raw) = fs::read_to_string(data_dir.join("ServerConfig.json")) else {
        return cfg;
    };
    let Ok(serde_json::Value::Object(root)) = serde_json::from_str::<serde_json::Value>(&raw)
    else {
        return cfg;
    };
    let Some(serde_json::Value::Array(rows)) = root.get("Server") else {
        return cfg;
    };
    for item in rows {
        let Some(row) = item.as_object() else {
            continue;
        };
        let cid = match row.get("ConfigId") {
            Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(0) as i32,
            Some(serde_json::Value::String(s)) => s.parse::<i32>().unwrap_or(0),
            _ => 0,
        };
        if cid == config_id {
            cfg = ServerConfigJson {
                config_id,
                client_version: json_as_str(row, "ClientVersion"),
                access_ufl: json_as_bool(row, "AccessUFL", false),
                user_file_list: json_as_str(row, "UserFileList"),
                channel_only_gm: json_as_bool(row, "ChannelOnlyGM", false),
                enable_clan: json_as_bool(row, "EnableClan", true),
                enable_ticket: json_as_bool(row, "EnableTicket", true),
                enable_tags: json_as_bool(row, "EnableTags", true),
                enable_playtime: json_as_bool(row, "EnablePlaytime", true),
                enable_missions: json_as_bool(row, "EnableMissions", true),
            };
            break;
        }
    }
    cfg
}

fn load_playtime_events(data_dir: &Path) -> Vec<PlaytimeEvent> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct ListDoc {
        event: Vec<PlaytimeEvent>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Doc {
        list: ListDoc,
    }
    let Ok(raw) = fs::read_to_string(data_dir.join("Events").join("Play.json")) else {
        return Vec::new();
    };
    serde_json::from_str::<Doc>(&raw)
        .map(|d| d.list.event)
        .unwrap_or_default()
}

fn split_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

pub fn load() -> Result<Config, ConfigError> {
    let default_runtime = if Path::new("runtime").exists() {
        PathBuf::from("runtime")
    } else {
        PathBuf::from("..")
            .join("PBLabs")
            .join("server")
            .join("runtime")
    };
    let runtime_dir = env_nonempty(&["PB_RUNTIME_DIR"])
        .map(PathBuf::from)
        .unwrap_or(default_runtime);
    let config_dir = env_nonempty(&["PB_CONFIG_DIR"])
        .map(PathBuf::from)
        .unwrap_or_else(|| runtime_dir.join("Config"));
    let data_dir = env_nonempty(&["PB_DATA_DIR"])
        .map(PathBuf::from)
        .unwrap_or_else(|| runtime_dir.join("Data"));

    let ini = fs::read_to_string(config_dir.join("Settings.ini"))
        .map(|s| parse_ini(&s))
        .unwrap_or_default();

    let config_id = ini_int(&ini, "Server", "ConfigId", 1);
    let server = load_server_config(&data_dir, config_id);
    let playtime_events = load_playtime_events(&data_dir);

    let web_origins = split_csv(&env_or("PB_WEB_ORIGINS", ""));
    let stun_urls = split_csv(&env_or("PB_STUN_URLS", ""));

    let game_server_ids = env_or("PB_GAME_SERVER_IDS", "")
        .split(',')
        .filter_map(|s| s.trim().parse::<i32>().ok())
        .filter(|&n| n >= 1)
        .collect();

    let mut db_host = env_or_any(
        &["PB_DB_HOST", "DB_HOST"],
        &ini_str(&ini, "Database", "Host", "127.0.0.1"),
    );
    if db_host == "localhost" {
        db_host = "127.0.0.1".to_string();
    }
    let db_port = env_int_any(
        &["PB_DB_PORT", "DB_PORT"],
        ini_int(&ini, "Database", "Port", 5433),
    ) as u16;
    let web_port = env_int_any(&["PB_WEB_PORT", "WEB_PORT", "PORT"], 8090) as u16;

    let tz_raw = env_or_any(&["PB_TZ", "PB_TIMEZONE"], "UTC");
    let tz_candidate = if tz_raw.trim().is_empty() {
        "UTC"
    } else {
        tz_raw.trim()
    };
    let (time_zone, tz) = match tz_candidate.parse::<Tz>() {
        Ok(parsed) => (tz_candidate.to_string(), parsed),
        Err(_) => ("UTC".to_string(), Tz::UTC),
    };

    let default_match_data = PathBuf::from("..")
        .join("PBLabs")
        .join("src")
        .join("host")
        .join("data")
        .join("matchData.json");

    let default_assets_dir = PathBuf::from("..")
        .join("staged-assets-mobile")
        .join("assets")
        .to_string_lossy()
        .into_owned();
    let default_web_dist_dir = PathBuf::from(".")
        .join("web-dist")
        .to_string_lossy()
        .into_owned();
    let default_gm_dist_dir = PathBuf::from(".")
        .join("web")
        .join("gm")
        .to_string_lossy()
        .into_owned();

    let test_mode = env_bool_any(&["PB_TEST_MODE"], ini_bool(&ini, "Server", "Test", true));

    Ok(Config {
        runtime_dir,
        config_dir,
        data_dir,
        db_url: env_or_any(&["PB_DB_URL", "DB_URL"], ""),
        db_host,
        db_port,
        db_name: env_or_any(
            &["PB_DB_NAME", "DB_NAME"],
            &ini_str(&ini, "Database", "Name", "pb"),
        ),
        db_user: env_or_any(
            &["PB_DB_USER", "DB_USER"],
            &ini_str(&ini, "Database", "User", "postgres"),
        ),
        db_pass: env_or_any(
            &["PB_DB_PASS", "DB_PASS"],
            &ini_str(&ini, "Database", "Pass", "postgres"),
        ),
        db_ssl: env_bool_any(&["PB_DB_SSL", "DB_SSL"], false),
        db_ssl_strict: env_bool_any(&["PB_DB_SSL_STRICT", "DB_SSL_STRICT"], false),
        auth_host: env_or_any(&["PB_TS_AUTH_HOST", "PB_AUTH_HOST", "AUTH_HOST"], "0.0.0.0"),
        auth_port: env_int_any(&["PB_TS_AUTH_PORT", "PB_AUTH_PORT", "AUTH_PORT"], 39290) as u16,
        game_host: env_or_any(&["PB_TS_GAME_HOST", "PB_GAME_HOST", "GAME_HOST"], "0.0.0.0"),
        game_port_base: env_int_any(
            &["PB_TS_GAME_PORT_BASE", "PB_GAME_PORT_BASE", "GAME_PORT_BASE"],
            39290,
        ) as u16,
        web_host: env_or_any(&["PB_WEB_HOST", "WEB_HOST"], "0.0.0.0"),
        web_port,
        web_origins,
        trust_proxy: env_bool_any(&["PB_TRUST_PROXY"], false),
        no_tcp: env_bool_any(&["PB_NO_TCP"], false),
        idle_kick_min: env_int("PB_IDLE_KICK_MIN", 0),
        web_msg_burst: env_float("PB_WEB_MSG_BURST", 300.0),
        web_msg_per_sec: env_float("PB_WEB_MSG_PER_SEC", 150.0),
        web_max_conn_per_ip: env_int("PB_WEB_MAX_CONN_PER_IP", 32),
        pkt_burst: env_float("PB_PKT_BURST", 60.0),
        pkt_per_sec: env_float("PB_PKT_PER_SEC", 30.0),
        advertise_host: env_or("PB_ADVERTISE_HOST", ""),
        ticket_secret_raw: env_or("PB_TICKET_SECRET", ""),
        game_server_ids,
        node_gateway: env_or("PB_NODE_GATEWAY", "")
            .trim_end_matches('/')
            .to_string(),
        node_id: env_or("PB_NODE_ID", ""),
        match_data_path: env_nonempty(&["PB_MATCH_DATA"])
            .map(PathBuf::from)
            .unwrap_or(default_match_data),
        match_udp_addr: env_or("PB_MATCH_UDP_ADDR", "").trim().to_string(),
        match_public_ip: env_or("PB_MATCH_PUBLIC_IP", "").trim().to_string(),
        stun_urls,
        assets_dir: env_nonempty(&["PB_ASSETS_DIR"]).unwrap_or(default_assets_dir),
        web_dist_dir: env_nonempty(&["PB_WEB_DIST_DIR"]).unwrap_or(default_web_dist_dir),
        gm_dist_dir: env_nonempty(&["PB_GM_DIST_DIR"]).unwrap_or(default_gm_dist_dir),
        test_mode,
        throttle_seconds: ini_int(&ini, "Server", "ConnectionThrottleSeconds", 0),
        min_user_size: ini_int(&ini, "Essentials", "MinUserSize", 4),
        max_user_size: ini_int(&ini, "Essentials", "MaxUserSize", 16),
        min_pass_size: ini_int(&ini, "Essentials", "MinPassSize", 4),
        update_interval: ini_int(&ini, "Internal", "UpdateIntervalPlayersServer", 2),
        interval_enter_room_after_kick_seconds: ini_int(
            &ini,
            "Internal",
            "IntervalEnterRoomAfterKickSeconds",
            30,
        ),
        server,
        udp_type: ini_int(&ini, "Others", "UdpType", 3),
        match_port: env_int("PB_MATCH_PORT", 40009) as u16,
        max_exp_reward: ini_int(&ini, "Internal", "MaxExpReward", 1000),
        max_gold_reward: ini_int(&ini, "Internal", "MaxGoldReward", 1000),
        max_cash_reward: ini_int(&ini, "Internal", "MaxCashReward", 1000),
        win_cash_per_battle: ini_bool(&ini, "Internal", "WinCashPerBattle", false),
        show_cash_receive_warn: ini_bool(&ini, "Internal", "ShowCashReceiveWarn", false),
        max_latency: ini_int(&ini, "Internal", "MaxLatency", 0),
        max_repeat_latency: ini_int(&ini, "Internal", "MaxRepeatLatency", 0),
        max_buy_item_days: ini_int(&ini, "Internal", "MaxBuyItemDays", 0),
        max_buy_item_units: ini_int(&ini, "Internal", "MaxBuyItemUnits", 0),
        min_create_rank: ini_int(&ini, "Internal", "MinCreateRank", 0),
        min_create_gold: ini_int(&ini, "Internal", "MinCreateGold", 0),
        max_active_clans: ini_int(&ini, "Internal", "MaxActiveClans", 0),
        report_min_rank: env_int("PB_REPORT_MIN_RANK", 3),
        report_tickets: env_int("PB_REPORT_TICKETS", 3),
        vote_min_rank: env_int("PB_VOTE_MIN_RANK", 5),
        dev_ops: env_bool_any(&["PB_DEV_OPS"], false),
        battle_strikes: env_int("PB_BATTLE_STRIKES", 0),
        time_zone,
        tz,
        playtime_events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_pblabs_runtime_or_defaults() {
        let runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("PBLabs")
            .join("server")
            .join("runtime");
        if runtime.exists() {
            let ini = fs::read_to_string(runtime.join("Config").join("Settings.ini")).unwrap();
            let parsed = parse_ini(&ini);
            let cfg_id = ini_int(&parsed, "Server", "ConfigId", 1);
            let sc = load_server_config(&runtime.join("Data"), cfg_id);
            assert_eq!(sc.config_id, cfg_id);
            assert!(!sc.client_version.is_empty());
        }
        let cfg = load().expect("config load with defaults");
        assert_eq!(cfg.web_port, 8090);
        assert_eq!(cfg.match_port, 40009);
        assert_eq!(cfg.tz, Tz::UTC);
        assert_eq!(cfg.now().timezone(), Tz::UTC);
        assert!(!cfg.assets_dir.is_empty());
        assert!(!cfg.web_dist_dir.is_empty());
        assert!(!cfg.gm_dist_dir.is_empty());
    }

    #[test]
    fn parses_valid_and_invalid_timezones() {
        let valid: Tz = "Asia/Jakarta".parse().unwrap();
        assert_eq!(valid, Tz::Asia__Jakarta);
        assert!("Invalid/Zone".parse::<Tz>().is_err());
    }
}
