use parking_lot::{Mutex, RwLock};
use std::fs;
use std::path::Path;

pub const GM_MARK: &str = "\x01GM";

pub const PLAYER_HELP: &[&str] = &[
    "Comandos: /w <nick> <texto> sussurro, /r <texto> responde, /ping, /bloquear <nick>, /desbloquear <nick>.",
    "/denunciar <nick> <hack|chat> [detalhe], /votekick <nick> <hack|chat> (batalha), /votelider [nick], /sim, /nao, /bug.",
    "Apelido com espaço: entre \"aspas\". Basta o começo do apelido se for único na sala.",
];

pub const FLOOD_WINDOW_MS: i64 = 5_000;
pub const FLOOD_MAX: usize = 5;
pub const FLOOD_MUTE_MS: i64 = 60_000;
pub const RING_SIZE: usize = 50;

pub fn clean_chat_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = false;
    for mut r in s.chars() {
        let code = r as u32;
        if code <= 0x1f
            || (0x7f..=0x9f).contains(&code)
            || (0x200b..=0x200f).contains(&code)
            || code == 0x2028
            || code == 0x2029
            || (0x202a..=0x202e).contains(&code)
            || (0x2060..=0x2064).contains(&code)
            || (0x2066..=0x2069).contains(&code)
            || code == 0xfeff
        {
            r = ' ';
        }
        if r.is_whitespace() {
            if !out.is_empty() && !last_space {
                out.push(' ');
                last_space = true;
            }
            continue;
        }
        last_space = false;
        out.push(r);
    }
    out.trim_end_matches(' ').to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub value: String,
    pub start: usize,
    pub end: usize,
}

pub fn tokenize(s: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b' ' {
            i += 1;
            continue;
        }
        let start = i;
        if bytes[i] == b'"' {
            if let Some(rel) = s[i + 1..].find('"') {
                let close_idx = i + 1 + rel;
                out.push(Token {
                    value: s[i + 1..close_idx].to_string(),
                    start,
                    end: close_idx + 1,
                });
                i = close_idx + 1;
            } else {
                out.push(Token {
                    value: s[i + 1..].to_string(),
                    start,
                    end: bytes.len(),
                });
                i = bytes.len();
            }
        } else {
            while i < bytes.len() && bytes[i] != b' ' {
                i += 1;
            }
            out.push(Token {
                value: s[start..i].to_string(),
                start,
                end: i,
            });
        }
    }
    out
}

fn fold_base_char(r: char) -> char {
    match r {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        'ý' | 'ÿ' | 'Ý' | 'Ÿ' => 'y',
        'š' | 'Š' => 's',
        'ž' | 'Ž' => 'z',
        _ => r.to_lowercase().next().unwrap_or(r),
    }
}

fn is_combining_mark(r: char) -> bool {
    let cp = r as u32;
    (0x0300..=0x036f).contains(&cp)
}

pub fn fold_runes(s: &str) -> Vec<char> {
    s.chars()
        .filter(|&c| !is_combining_mark(c))
        .map(fold_base_char)
        .collect()
}

pub fn fold_string(s: &str) -> String {
    fold_runes(s).into_iter().collect()
}

fn is_word_rune(r: char) -> bool {
    r.is_alphanumeric()
}

#[derive(Debug, Default)]
pub struct ChatFilter {
    words: RwLock<Vec<Vec<char>>>,
}

impl ChatFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load(&self, config_dir: &Path) {
        let p = config_dir.join("Filters").join("Chat.txt");
        let Ok(raw) = fs::read_to_string(p) else {
            self.set(&[]);
            return;
        };
        let mut list = Vec::new();
        for line in raw.split('\n') {
            let t = line.strip_suffix('\r').unwrap_or(line).trim();
            if !t.is_empty() && !t.starts_with('#') {
                list.push(t.to_string());
            }
        }
        self.set(&list);
    }

    pub fn set(&self, list: &[String]) {
        let mut words = Vec::with_capacity(list.len());
        for item in list {
            let fr = fold_runes(item);
            if !fr.is_empty() {
                words.push(fr);
            }
        }
        *self.words.write() = words;
    }

    pub fn filter_text(&self, text: &str) -> String {
        let words = self.words.read();
        if words.is_empty() {
            return text.to_string();
        }
        let mut orig: Vec<char> = text.chars().filter(|&c| !is_combining_mark(c)).collect();
        let folded = fold_runes(text);
        for w in words.iter() {
            let wl = w.len();
            if wl == 0 || wl > folded.len() {
                continue;
            }
            for i in 0..=folded.len() - wl {
                if folded[i..i + wl] != w[..] {
                    continue;
                }
                if (i > 0 && is_word_rune(folded[i - 1]))
                    || (i + wl < folded.len() && is_word_rune(folded[i + wl]))
                {
                    continue;
                }
                for ch in &mut orig[i..i + wl] {
                    *ch = '*';
                }
            }
        }
        orig.into_iter().collect()
    }
}

#[derive(Debug, Default)]
struct FloodInner {
    hits: Vec<i64>,
    muted_until: i64,
    last_notice: i64,
}

#[derive(Debug, Default)]
pub struct FloodState {
    inner: Mutex<FloodInner>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FloodResult {
    pub ok: bool,
    pub just_muted: bool,
    pub muted_for: i32,
    pub notice: bool,
}

impl FloodState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn check(&self, now_ms: i64) -> FloodResult {
        let mut fs = self.inner.lock();
        if fs.muted_until > now_ms {
            let notice = now_ms - fs.last_notice >= FLOOD_WINDOW_MS;
            if notice {
                fs.last_notice = now_ms;
            }
            let sec = ((fs.muted_until - now_ms + 999) / 1000) as i32;
            return FloodResult {
                ok: false,
                just_muted: false,
                muted_for: sec,
                notice,
            };
        }
        let cut = now_ms - FLOOD_WINDOW_MS;
        fs.hits.retain(|&t| t > cut);
        fs.hits.push(now_ms);
        if fs.hits.len() > FLOOD_MAX {
            fs.hits.clear();
            fs.muted_until = now_ms + FLOOD_MUTE_MS;
            fs.last_notice = now_ms;
            return FloodResult {
                ok: false,
                just_muted: true,
                muted_for: (FLOOD_MUTE_MS / 1000) as i32,
                notice: true,
            };
        }
        FloodResult {
            ok: true,
            just_muted: false,
            muted_for: 0,
            notice: false,
        }
    }
}

pub use crate::room_model::ChatLine;

pub fn ring_push(ring: &mut Vec<ChatLine>, line: ChatLine) {
    ring.push(line);
    if ring.len() > RING_SIZE {
        let drop_n = ring.len() - RING_SIZE;
        ring.drain(0..drop_n);
    }
}

pub fn ring_lines(ring: &[ChatLine], n: usize) -> Vec<ChatLine> {
    if ring.is_empty() {
        return Vec::new();
    }
    if n == 0 || n >= ring.len() {
        return ring.to_vec();
    }
    ring[ring.len() - n..].to_vec()
}
