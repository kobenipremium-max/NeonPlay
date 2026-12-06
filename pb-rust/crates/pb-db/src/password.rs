use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

pub const SCRYPT_N: u32 = 16384;
pub const SCRYPT_LOG_N: u8 = 14;
pub const SCRYPT_R: u32 = 8;
pub const SCRYPT_P: u32 = 5;
pub const SCRYPT_KEY_LEN: usize = 32;
pub const STORED_PREFIX: &str = "h:";

#[derive(Debug, Error)]
pub enum PasswordError {
    #[error("invalid scrypt parameters: {0}")]
    InvalidParams(String),
    #[error("scrypt output length error: {0}")]
    InvalidOutputLen(String),
}

/// Returns 24 random bytes encoded as 32-char standard base64 (matches token.ts / password.go).
pub fn generate_token() -> String {
    let mut b = [0u8; 24];
    OsRng.fill_bytes(&mut b);
    STANDARD.encode(b)
}

/// Computes `"h:" + base64url(sha256(token))[..30]` = 32 chars.
pub fn stored_token(token: &str) -> String {
    let sum = Sha256::digest(token.as_bytes());
    let enc = URL_SAFE_NO_PAD.encode(sum);
    let prefix = &enc[..enc.len().min(30)];
    format!("{STORED_PREFIX}{prefix}")
}

pub fn is_stored_token(v: &str) -> bool {
    v.starts_with(STORED_PREFIX)
}

/// Normalizes password with NFKC, generates a 16-byte random salt, and derives a 32-byte scrypt key.
pub fn hash_password(pw: &str) -> Result<String, PasswordError> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let nrm: String = pw.nfkc().collect();
    let params = scrypt::Params::new(SCRYPT_LOG_N, SCRYPT_R, SCRYPT_P, SCRYPT_KEY_LEN)
        .map_err(|e| PasswordError::InvalidParams(format!("{e:?}")))?;
    let mut key = [0u8; SCRYPT_KEY_LEN];
    scrypt::scrypt(nrm.as_bytes(), &salt, &params, &mut key)
        .map_err(|e| PasswordError::InvalidOutputLen(format!("{e:?}")))?;

    Ok(format!(
        "scrypt${SCRYPT_N}${SCRYPT_R}${SCRYPT_P}${}${}",
        URL_SAFE_NO_PAD.encode(salt),
        URL_SAFE_NO_PAD.encode(key),
    ))
}

/// Verifies legacy `$2*` bcrypt hashes as well as `scrypt$N$r$p$salt$key` hashes with constant-time compare.
pub fn verify_password(pw: &str, stored: &str) -> bool {
    if stored.starts_with("$2") {
        return bcrypt::verify(pw, stored).unwrap_or(false);
    }
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 6 || parts[0] != "scrypt" || parts[4].is_empty() || parts[5].is_empty() {
        return false;
    }
    let Ok(n) = parts[1].parse::<u32>() else {
        return false;
    };
    let Ok(r) = parts[2].parse::<u32>() else {
        return false;
    };
    let Ok(p) = parts[3].parse::<u32>() else {
        return false;
    };
    if !(1024..=(1 << 20)).contains(&n)
        || !n.is_power_of_two()
        || !(1..=32).contains(&r)
        || !(1..=16).contains(&p)
    {
        return false;
    }
    let Ok(salt) = URL_SAFE_NO_PAD.decode(parts[4]) else {
        return false;
    };
    let Ok(want) = URL_SAFE_NO_PAD.decode(parts[5]) else {
        return false;
    };
    if want.is_empty() {
        return false;
    }
    let log_n = n.trailing_zeros() as u8;
    let Ok(params) = scrypt::Params::new(log_n, r, p, want.len()) else {
        return false;
    };
    let nrm: String = pw.nfkc().collect();
    let mut got = vec![0u8; want.len()];
    if scrypt::scrypt(nrm.as_bytes(), &salt, &params, &mut got).is_err() {
        return false;
    }
    got.len() == want.len() && bool::from(got.ct_eq(&want))
}

/// Returns true for legacy bcrypt hashes or scrypt hashes with non-current parameters.
pub fn needs_rehash(stored: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() < 4 || parts[0] != "scrypt" {
        return true;
    }
    let n = parts[1].parse::<u32>().unwrap_or(0);
    let r = parts[2].parse::<u32>().unwrap_or(0);
    let p = parts[3].parse::<u32>().unwrap_or(0);
    n != SCRYPT_N || r != SCRYPT_R || p != SCRYPT_P
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_and_password_parity() {
        let tok = generate_token();
        assert_eq!(tok.len(), 32);
        let st = stored_token(&tok);
        assert!(is_stored_token(&st));
        assert_eq!(st.len(), 32);

        let h = hash_password("rahasia123").expect("hash_password");
        assert!(h.starts_with("scrypt$16384$8$5$"));
        assert!(verify_password("rahasia123", &h));
        assert!(!verify_password("salah", &h));
        assert!(!needs_rehash(&h));
    }

    #[test]
    fn node_vector_cross_verify_scrypt_and_token() {
        // Generated via Node crypto.scrypt (N=16384, r=8, p=5, keylen=32, salt="0123456789abcdef")
        // and PBLabs/server/src/web/accounts/token.ts storedToken("abcdefghijklmnopqrstuvwx").
        let node_hash =
            "scrypt$16384$8$5$MDEyMzQ1Njc4OWFiY2RlZg$4thAqGxH_9NRKwyx4HxT22UOEE9917y858YZs97aU0Q";
        let node_stored_tok = "h:k7DKv4Zo4MU0xSpWiVdJnhKihPWdl9";

        assert!(verify_password("VickyPB2026!", node_hash));
        assert!(!verify_password("wrong", node_hash));
        assert_eq!(stored_token("abcdefghijklmnopqrstuvwx"), node_stored_tok);
        assert!(!needs_rehash(node_hash));
    }

    #[test]
    fn nfkc_and_bcrypt_legacy_parity() {
        let h = hash_password("ﬀ12345").expect("hash_password");
        assert!(verify_password("ff12345", &h));

        let legacy = bcrypt::hash("rahasia123", 4).expect("bcrypt hash");
        assert!(verify_password("rahasia123", &legacy));
        assert!(!verify_password("wrong", &legacy));
        assert!(needs_rehash(&legacy));
    }

    #[test]
    fn rejects_invalid_scrypt_params() {
        assert!(!verify_password("pw", "scrypt$512$8$5$AAAA$BBBBBBBBBBBBBB"));
        assert!(!verify_password("pw", "scrypt$16384$8$5$$BBBBBBBBBBBBBB"));
        assert!(!verify_password("pw", "invalid"));
    }
}
