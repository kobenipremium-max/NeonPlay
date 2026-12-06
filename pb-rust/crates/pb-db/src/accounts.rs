use crate::db::{APIError, DbError, DB};
use crate::password::{
    generate_token, hash_password, needs_rehash, stored_token, verify_password,
};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LoginResult {
    pub token: String,
    pub player_id: String,
    pub nickname: String,
}

fn map_lookalike(c: char) -> char {
    match c {
        'а' | 'А' | 'Α' | 'α' | 'ᴀ' => 'a',
        'в' | 'В' | 'Β' => 'b',
        'с' | 'С' => 'c',
        'ԁ' | 'ᴅ' => 'd',
        'е' | 'Е' | 'Ε' | 'ε' | 'ᴇ' => 'e',
        'ꜰ' => 'f',
        'ɡ' | 'ɢ' => 'g',
        'н' | 'Н' | 'һ' | 'Η' => 'h',
        'і' | 'І' | 'ӏ' | 'Ι' | 'ι' | 'ı' | 'ɪ' => 'i',
        'ј' | 'Ј' => 'j',
        'к' | 'К' | 'Κ' | 'κ' => 'k',
        'м' | 'М' | 'Μ' | 'ᴍ' => 'm',
        'п' | 'Ν' | 'η' | 'ɴ' => 'n',
        'о' | 'О' | 'Ο' | 'ο' | 'ᴏ' => 'o',
        'р' | 'Р' | 'Ρ' | 'ρ' | 'ᴘ' => 'p',
        'ʀ' => 'r',
        'ѕ' | 'Ѕ' | 'ꜱ' => 's',
        'т' | 'Т' | 'Τ' | 'τ' | 'ᴛ' => 't',
        'υ' | 'ᴜ' => 'u',
        'ν' | 'ѵ' | 'ᴠ' => 'v',
        'х' | 'Х' | 'Χ' | 'χ' => 'x',
        'у' | 'У' | 'ү' | 'Ү' | 'Υ' | 'ʏ' => 'y',
        'Ζ' => 'z',
        _ => c,
    }
}

fn is_combining_or_format(c: char) -> bool {
    if matches!(
        c,
        '\u{00ad}'
            | '\u{061c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{3164}'
            | '\u{ffa0}'
    ) {
        return true;
    }
    let cp = c as u32;
    // Unicode combining diacritical marks & common non-spacing/enclosing/combining blocks
    matches!(
        cp,
        0x0300..=0x036f
            | 0x0483..=0x0489
            | 0x0591..=0x05bd
            | 0x05bf
            | 0x05c1..=0x05c2
            | 0x05c4..=0x05c5
            | 0x05c7
            | 0x0610..=0x061a
            | 0x064b..=0x065f
            | 0x0670
            | 0x06d6..=0x06dc
            | 0x06df..=0x06e4
            | 0x06e7..=0x06e8
            | 0x06ea..=0x06ed
            | 0x1ab0..=0x1aff
            | 0x1dc0..=0x1dff
            | 0x20d0..=0x20ff
            | 0xfe00..=0xfe0f
            | 0xfe20..=0xfe2f
            | 0xe0100..=0xe01ef
    )
}

pub fn is_reserved_nick(nick: &str) -> bool {
    let mut b = String::with_capacity(nick.len());
    for r in nick.nfkd() {
        if is_combining_or_format(r) {
            continue;
        }
        b.push(map_lookalike(r));
    }
    let norm = b.trim().to_ascii_lowercase();
    matches!(
        norm.as_str(),
        "server"
            | "servidor"
            | "system"
            | "sistema"
            | "admin"
            | "administrator"
            | "administrador"
            | "gm"
            | "gamemaster"
            | "moderator"
            | "moderador"
            | "staff"
            | "support"
            | "suporte"
    )
}

fn is_valid_username(username: &str) -> bool {
    (3..=16).contains(&username.len())
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_valid_email(email: &str) -> bool {
    if email.is_empty() || email.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.contains('@') || domain.len() < 3 {
        return false;
    }
    domain[1..domain.len() - 1].contains('.')
}

pub fn validate_credentials(username: &str, password: &str, email: &str) -> Result<(), APIError> {
    if !is_valid_username(username) {
        return Err(APIError::new(
            400,
            "username must be 3-16 chars: letters, digits, underscore",
        ));
    }
    if password.len() < 6 || password.len() > 64 {
        return Err(APIError::new(400, "password must be 6-64 characters"));
    }
    if !email.is_empty() {
        let em = email.trim();
        if em.len() > 255 || !is_valid_email(em) {
            return Err(APIError::new(400, "email must be a valid address"));
        }
    }
    Ok(())
}

impl DB {
    pub async fn register_account(
        &self,
        username: &str,
        password: &str,
        email: &str,
    ) -> Result<LoginResult, DbError> {
        if is_reserved_nick(username) {
            return Err(APIError::new(400, "username not allowed").into());
        }
        let pw_hash = hash_password(password)?;
        let token = generate_token();
        let acc_pw_full = generate_token();
        let acc_pw = &acc_pw_full[..12];
        let trimmed_email = email.trim();
        let acc_email = if trimmed_email.is_empty() {
            format!("{username}@webclient.local")
        } else {
            trimmed_email.to_string()
        };

        let mut client = self.pool.get().await?;
        let tx = client.transaction().await?;

        if tx
            .query_opt(
                "SELECT 1 FROM account_api_credentials WHERE username=$1",
                &[&username],
            )
            .await?
            .is_some()
        {
            return Err(APIError::new(409, "username already registered").into());
        }
        if tx
            .query_opt("SELECT 1 FROM accounts WHERE username=$1", &[&username])
            .await?
            .is_some()
        {
            return Err(APIError::new(409, "username already registered").into());
        }

        tx.execute(
            "INSERT INTO account_api_credentials (username, password_hash) VALUES ($1, $2)",
            &[&username, &pw_hash],
        )
        .await?;

        let tok_hash = stored_token(&token);
        let row = tx
            .query_one(
                "INSERT INTO accounts (username, password, nickname, email, token, gold, cash, access_level)
                 VALUES ($1, $2, $3, $4, $5, 25000, 5000, 0)
                 RETURNING player_id, nickname",
                &[&username, &acc_pw, &username, &acc_email, &tok_hash],
            )
            .await?;

        let pid: i64 = row.get(0);
        let nick: String = row.get(1);
        tx.commit().await?;

        Ok(LoginResult {
            token,
            player_id: pid.to_string(),
            nickname: nick,
        })
    }

    pub async fn login_account(
        &self,
        username: &str,
        password: &str,
    ) -> Result<LoginResult, DbError> {
        let client = self.pool.get().await?;
        let row = client
            .query_opt(
                "SELECT password_hash FROM account_api_credentials WHERE username=$1",
                &[&username],
            )
            .await?;
        let Some(r) = row else {
            return Err(APIError::new(401, "invalid username or password").into());
        };
        let stored_hash: String = r.get(0);
        if !verify_password(password, &stored_hash) {
            return Err(APIError::new(401, "invalid username or password").into());
        }
        if needs_rehash(&stored_hash) {
            if let Ok(new_hash) = hash_password(password) {
                let _ = client
                    .execute(
                        "UPDATE account_api_credentials SET password_hash=$1, updated_at=now() WHERE username=$2",
                        &[&new_hash, &username],
                    )
                    .await;
            }
        }
        let token = generate_token();
        let tok_hash = stored_token(&token);
        let acc_row = client
            .query_opt(
                "UPDATE accounts SET token=$1 WHERE username=$2 RETURNING player_id, nickname",
                &[&tok_hash, &username],
            )
            .await?;
        let Some(ar) = acc_row else {
            return Err(APIError::new(401, "invalid username or password").into());
        };
        let pid: i64 = ar.get(0);
        let nick: String = ar.get(1);
        Ok(LoginResult {
            token,
            player_id: pid.to_string(),
            nickname: nick,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_nicks_and_validation() {
        assert!(is_reserved_nick("Admin"));
        assert!(is_reserved_nick("Аdmin")); // Cyrillic А
        assert!(is_reserved_nick("ｇｍ")); // fullwidth
        assert!(is_reserved_nick("S\u{200b}ystem"));
        assert!(!is_reserved_nick("Player01"));

        assert!(validate_credentials("vicky_01", "secret123", "").is_ok());
        assert!(validate_credentials("ab", "secret123", "").is_err());
        assert!(validate_credentials("vicky_01", "123", "").is_err());
        assert!(validate_credentials("vicky_01", "secret123", "bad-email").is_err());
        assert!(validate_credentials("vicky_01", "secret123", "a@b.com").is_ok());
    }
}
