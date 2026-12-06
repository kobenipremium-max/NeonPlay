use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use subtle::ConstantTimeEq;
use thiserror::Error;

type HmacSha256 = Hmac<Sha256>;

pub const SIGNAL_TTL_MS: i64 = 3 * 3600 * 1000;
pub const ENTER_TTL_MS: i64 = 12 * 3600 * 1000;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TicketError {
    #[error("bad ticket")]
    BadTicket,
    #[error("expired ticket")]
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalTicket {
    pub key: String,
    pub slot: i32,
    pub player_id: i64,
    pub exp_ms: i64,
}

/// Mirrors `ticket.SecretFromEnv` / `signalTicket.ts fromEnv()`:
/// even-length ASCII hex strings are decoded as hex bytes, otherwise UTF-8 bytes are returned.
pub fn secret_from_env(s: &str) -> Vec<u8> {
    if s.is_empty() {
        return Vec::new();
    }
    if s.len().is_multiple_of(2) && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        if let Some(decoded) = decode_hex(s) {
            if !decoded.is_empty() {
                return decoded;
            }
        }
    }
    s.as_bytes().to_vec()
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for &pair in bytes.as_chunks::<2>().0 {
        let hi = hex_val(pair[0])?;
        let lo = hex_val(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn random_secret() -> [u8; 32] {
    let mut buf = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut buf);
    buf
}

fn sign_body(secret: &[u8], body_b64: &str) -> Vec<u8> {
    let mut mac =
        HmacSha256::new_from_slice(secret).expect("HMAC-SHA256 accepts keys of any length");
    mac.update(body_b64.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn mint(secret: &[u8], claims: &str, ttl_ms: i64, now_ms: i64) -> String {
    let exp_sec = (now_ms + ttl_ms) / 1000;
    let payload = format!("{claims}.{exp_sec}");
    let body = URL_SAFE_NO_PAD.encode(payload.as_bytes());
    let sig = URL_SAFE_NO_PAD.encode(sign_body(secret, &body));
    format!("{body}.{sig}")
}

fn open(secret: &[u8], token: &str) -> Result<String, TicketError> {
    if token.is_empty() || token.len() > 256 {
        return Err(TicketError::BadTicket);
    }
    let Some((body_b64, sig_b64)) = token.split_once('.') else {
        return Err(TicketError::BadTicket);
    };
    if body_b64.is_empty() || sig_b64.is_empty() || sig_b64.contains('.') {
        return Err(TicketError::BadTicket);
    }
    let got_sig = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| TicketError::BadTicket)?;
    let want_sig = sign_body(secret, body_b64);
    if got_sig.len() != want_sig.len() || got_sig.ct_eq(&want_sig).unwrap_u8() != 1 {
        return Err(TicketError::BadTicket);
    }
    let body_bytes = URL_SAFE_NO_PAD
        .decode(body_b64)
        .map_err(|_| TicketError::BadTicket)?;
    String::from_utf8(body_bytes).map_err(|_| TicketError::BadTicket)
}

fn is_lower_hex_1_to_8(s: &str) -> bool {
    (1..=8).contains(&s.len()) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_ascii_digits(s: &str, min_len: usize, max_len: usize) -> bool {
    (min_len..=max_len).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn is_valid_room_key(key: &str) -> bool {
    let Some((a, b)) = key.split_once('-') else {
        return false;
    };
    !b.contains('-') && is_lower_hex_1_to_8(a) && is_lower_hex_1_to_8(b)
}

pub fn mint_signal_ticket(
    secret: &[u8],
    key: &str,
    slot: i32,
    player_id: i64,
    ttl_ms: i64,
    now_ms: i64,
) -> String {
    let eff_ttl = if ttl_ms <= 0 { SIGNAL_TTL_MS } else { ttl_ms };
    mint(
        secret,
        &format!("{key}.{slot}.{player_id}"),
        eff_ttl,
        now_ms,
    )
}

pub fn read_signal_ticket(
    secret: &[u8],
    token: &str,
    now_ms: i64,
) -> Result<SignalTicket, TicketError> {
    let raw = open(secret, token)?;
    let parts: Vec<&str> = raw.split('.').collect();
    if parts.len() != 4 {
        return Err(TicketError::BadTicket);
    }
    let key = parts[0];
    let slot_s = parts[1];
    let pid_s = parts[2];
    let exp_s = parts[3];
    if !is_valid_room_key(key)
        || !is_ascii_digits(slot_s, 1, 2)
        || !is_ascii_digits(pid_s, 1, 20)
        || !is_ascii_digits(exp_s, 1, 12)
    {
        return Err(TicketError::BadTicket);
    }
    let slot: i32 = slot_s.parse().map_err(|_| TicketError::BadTicket)?;
    let player_id: i64 = pid_s.parse().map_err(|_| TicketError::BadTicket)?;
    let exp_sec: i64 = exp_s.parse().map_err(|_| TicketError::BadTicket)?;
    let exp_ms = exp_sec.saturating_mul(1000);
    if exp_ms <= now_ms {
        return Err(TicketError::Expired);
    }
    Ok(SignalTicket {
        key: key.to_string(),
        slot,
        player_id,
        exp_ms,
    })
}

pub fn mint_enter_ticket(secret: &[u8], player_id: i64, ttl_ms: i64, now_ms: i64) -> String {
    let eff_ttl = if ttl_ms <= 0 { ENTER_TTL_MS } else { ttl_ms };
    mint(secret, &format!("enter.{player_id}"), eff_ttl, now_ms)
}

pub fn read_enter_ticket(secret: &[u8], token: &str, now_ms: i64) -> Result<i64, TicketError> {
    let raw = open(secret, token)?;
    let parts: Vec<&str> = raw.split('.').collect();
    if parts.len() != 3 || parts[0] != "enter" {
        return Err(TicketError::BadTicket);
    }
    if !is_ascii_digits(parts[1], 1, 20) || !is_ascii_digits(parts[2], 1, 12) {
        return Err(TicketError::BadTicket);
    }
    let player_id: i64 = parts[1].parse().map_err(|_| TicketError::BadTicket)?;
    let exp_sec: i64 = parts[2].parse().map_err(|_| TicketError::BadTicket)?;
    if exp_sec.saturating_mul(1000) <= now_ms {
        return Err(TicketError::Expired);
    }
    Ok(player_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_from_env_hex_and_utf8() {
        assert!(secret_from_env("").is_empty());
        assert_eq!(
            secret_from_env("00112233445566778899aabbccddeeff"),
            vec![
                0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
                0xee, 0xff
            ]
        );
        assert_eq!(secret_from_env("abc"), b"abc");
        assert_eq!(secret_from_env("my-secret-key"), b"my-secret-key");
    }

    #[test]
    fn signal_ticket_roundtrip_and_errors() {
        let sec = secret_from_env("00112233445566778899aabbccddeeff");
        let now_ms = 1_700_000_000_000i64;
        let tok = mint_signal_ticket(&sec, "100007-2401004", 3, 1001, SIGNAL_TTL_MS, now_ms);
        let parsed = read_signal_ticket(&sec, &tok, now_ms + 5000).expect("valid ticket");
        assert_eq!(parsed.key, "100007-2401004");
        assert_eq!(parsed.slot, 3);
        assert_eq!(parsed.player_id, 1001);

        assert_eq!(
            read_signal_ticket(&sec, &tok, now_ms + SIGNAL_TTL_MS + 1000),
            Err(TicketError::Expired)
        );

        let mut tampered = tok.clone().into_bytes();
        let last = tampered.len() - 1;
        tampered[last] = if tampered[last] == b'a' { b'b' } else { b'a' };
        let tampered_s = String::from_utf8(tampered).unwrap();
        assert_eq!(
            read_signal_ticket(&sec, &tampered_s, now_ms),
            Err(TicketError::BadTicket)
        );

        assert_eq!(
            read_signal_ticket(&sec, &"a".repeat(257), now_ms),
            Err(TicketError::BadTicket)
        );
        assert_eq!(
            read_signal_ticket(&sec, "bad.sig", now_ms),
            Err(TicketError::BadTicket)
        );
    }

    #[test]
    fn enter_ticket_roundtrip() {
        let sec = secret_from_env("test-secret");
        let now_ms = 1_700_000_000_000i64;
        let tok = mint_enter_ticket(&sec, 4242, 0, now_ms);
        assert_eq!(read_enter_ticket(&sec, &tok, now_ms + 1000), Ok(4242));
        assert_eq!(
            read_enter_ticket(&sec, &tok, now_ms + ENTER_TTL_MS + 5000),
            Err(TicketError::Expired)
        );
    }
}
