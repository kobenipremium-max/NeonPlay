use pb_proto_pb::packet::Writer;
use std::net::Ipv4Addr;
use thiserror::Error;

pub const ERR_SUCCESS: u32 = 0x0000_0000;
pub const ERR_FAIL: u32 = 0x8000_0000;
pub const ERR_LOGIN_ALREADY_LOGIN: u32 = 0x8000_0101;
pub const ERR_LOGIN_TIMEOUT_2: u32 = 0x8000_0106;
pub const ERR_LOGIN_BLOCK_ACCOUNT: u32 = 0x8000_0107;
pub const ERR_LOGIN_ID_PASS_INCORRECT: u32 = 0x8000_0117;
pub const ERR_LOGIN_BLOCK_IP: u32 = 0x8000_0121;
pub const ERR_DISCONNECT_INVALID_AUTH: u32 = 0x8000_0100;

pub const S_CHANNEL_TYPE: &[(&str, i32)] = &[
    ("all", 0),
    ("training", 1),
    ("novice", 2),
    ("public", 3),
    ("expert", 4),
    ("clan", 5),
    ("combination", 6),
    ("championship", 7),
    ("nation", 8),
];

pub const CHANNEL_TYPE: &[(&str, i32)] = &[
    ("blocked", -1),
    ("unk", 0),
    ("public", 1),
    ("training", 2),
    ("novice", 3),
    ("clan", 4),
    ("special", 5),
    ("expert", 6),
    ("championship", 7),
    ("unk_14", 14),
    ("ch_pw", 111),
    ("ch_ip", 120),
];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AuthPacketError {
    #[error("enum value not found: {0}")]
    EnumNotFound(String),
    #[error("invalid IPv4 host: {0}")]
    InvalidIpv4Host(String),
    #[error("WriteU overflow: {got} > {max}")]
    WriteUOverflow { got: usize, max: usize },
}

pub fn parse_enum(table: &[(&str, i32)], value: &str) -> Result<i32, AuthPacketError> {
    let trimmed = value.trim();
    let lower = trimmed.to_ascii_lowercase();
    for &(k, v) in table {
        if k == lower {
            return Ok(v);
        }
    }
    if let Ok(n) = trimmed.parse::<i32>() {
        return Ok(n);
    }
    Err(AuthPacketError::EnumNotFound(value.to_string()))
}

pub fn validate_key(player_id: i64, session_id: u32, hw_spec0: u32) -> u32 {
    let a = hw_spec0 % 999;
    let p = player_id.rem_euclid(999) as u32;
    let s = session_id % 999;
    a * 1_000_000 + p * 1_000 + s
}

/// Writes UTF-8 bytes zero-padded (or truncated) to `count` bytes.
pub fn cs_write_s(w: &mut Writer, text: &str, count: usize) {
    w.write_s(text, count);
}

/// Writes UTF-16LE bytes (max `count - 2` bytes when `count >= 2`) zero-padded to `count`.
pub fn cs_write_u(w: &mut Writer, text: &str, count: usize) -> Result<(), AuthPacketError> {
    let utf16_bytes = text.encode_utf16().count() * 2;
    if count >= 2 {
        let max_bytes = count - 2;
        if utf16_bytes > max_bytes {
            return Err(AuthPacketError::WriteUOverflow {
                got: utf16_bytes,
                max: max_bytes,
            });
        }
    } else if utf16_bytes > count {
        return Err(AuthPacketError::WriteUOverflow {
            got: utf16_bytes,
            max: count,
        });
    }
    w.write_u(text, count);
    Ok(())
}

pub fn cs_write_n16(w: &mut Writer, text: &str, count: usize) {
    let mut written = 0usize;
    for ch in text.encode_utf16() {
        w.write_h(ch);
        written += 1;
    }
    if count > written {
        w.zeros(count - written);
    }
}

pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

pub fn login_ack(
    err_code: u32,
    verification_key: u32,
    features: u32,
    player_id: i64,
    username: &str,
    has_account: bool,
) -> Vec<u8> {
    let mut w = Writer::new(128);
    w.write_h(1283)
        .write_h(0)
        .write_d(verification_key)
        .write_b(&[0x01, 0x03, 0x00])
        .zeros(9)
        .write_d(features)
        .write_h(1531)
        .zeros(16);
    if err_code == ERR_SUCCESS && has_account {
        let pid = player_id.to_string();
        w.write_c(pid.len() as u8);
        cs_write_s(&mut w, &pid, pid.len());
        w.write_c(0).write_c(username.len() as u8);
        cs_write_s(&mut w, username, username.len());
        w.write_i64(player_id);
    } else {
        w.zeros(11);
    }
    w.write_d(err_code);
    w.into_bytes()
}

pub fn point_cash_ack(err_code: u32, cash: i32, gold: i32, tags: i32) -> Vec<u8> {
    let mut w = Writer::new(20);
    w.write_h(1061)
        .write_d(err_code)
        .write_i32(cash)
        .write_i32(gold)
        .write_i32(tags);
    w.into_bytes()
}

#[derive(Debug, Clone)]
pub struct ServerEntry {
    pub id: i32,
    pub state: bool,
    pub host: String,
    pub port: i32,
    pub r#type: i32,
    pub max_players: i32,
    pub last_players: i32,
    pub channel_players: i32,
    pub gateway: String,
}

#[derive(Debug, Clone, Copy)]
pub struct ChannelEntry {
    pub server_id: i32,
    pub id: i32,
    pub r#type: i32,
    pub total_players: i32,
}

fn ip_bytes(host: &str) -> Result<[u8; 4], AuthPacketError> {
    let addr: Ipv4Addr = host
        .trim()
        .parse()
        .map_err(|_| AuthPacketError::InvalidIpv4Host(host.to_string()))?;
    Ok(addr.octets())
}

pub fn game_server_state_ack(
    servers: &[ServerEntry],
    channels: &[ChannelEntry],
) -> Result<Vec<u8>, AuthPacketError> {
    let mut w = Writer::new(256);
    w.write_h(2400).write_h(0).write_c(servers.len() as u8);
    for s in servers {
        let ip = ip_bytes(&s.host)?;
        let st = u32::from(s.state);
        w.write_d(st)
            .write_b(&ip)
            .write_b(&ip)
            .write_h(s.port as u16)
            .write_c(s.r#type as u8)
            .write_h(s.max_players as u16)
            .write_i32(s.last_players);
        if s.id != 0 {
            for c in channels {
                if c.server_id == s.id {
                    w.write_c(c.r#type as u8);
                }
            }
            w.write_c(s.r#type as u8).write_c(0).write_h(0);
        } else {
            w.write_b(&[
                0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x0e, 0x00, 0x00, 0x00,
                0x00,
            ]);
        }
    }
    w.write_c(0);
    Ok(w.into_bytes())
}

pub fn channel_list_ack(server: &ServerEntry, channels: &[ChannelEntry]) -> Vec<u8> {
    let mut w = Writer::new(64);
    w.write_h(2333)
        .write_d(0)
        .write_d(1)
        .write_d(0)
        .write_h(0)
        .write_c(0)
        .write_c(channels.len() as u8);
    for c in channels {
        w.write_h(c.total_players as u16);
    }
    w.write_h(310)
        .write_h(server.channel_players as u16)
        .write_c(channels.len() as u8)
        .write_c(0);
    w.into_bytes()
}

pub fn user_leave_ack(err_code: u32) -> Vec<u8> {
    let mut w = Writer::new(10);
    w.write_h(2329).write_d(err_code).write_h(0);
    w.into_bytes()
}

pub fn disconnection_success_ack(err_code: u32) -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(3074).write_d(err_code);
    w.into_bytes()
}

pub fn account_kick_ack() -> Vec<u8> {
    let mut w = Writer::new(24);
    w.write_h(2009).zeros(19).write_c(0);
    w.into_bytes()
}

pub fn server_message_error_ack(err_code: u32) -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(3078).write_d(err_code);
    w.into_bytes()
}
