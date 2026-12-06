use std::collections::HashMap;
use std::fmt::Display;
use std::fs;
use std::path::Path;
use tracing::warn;

#[derive(Debug, Clone, Default)]
pub struct Translator {
    strings: HashMap<String, String>,
}

impl Translator {
    pub fn load(config_dir: &Path) -> Self {
        let mut strings = HashMap::new();
        let p = config_dir.join("Translate").join("Strings.ini");
        match fs::read_to_string(&p) {
            Ok(raw) => {
                let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
                for line in text.split('\n') {
                    let line = line.strip_suffix('\r').unwrap_or(line);
                    if let Some((k, v)) = line.split_once(" = ") {
                        strings.entry(k.to_string()).or_insert_with(|| v.to_string());
                    }
                }
            }
            Err(e) => {
                warn!("[translation] Strings.ini ({}): {}", p.display(), e);
            }
        }
        Self { strings }
    }

    pub fn get_label(&self, title: &str, args: &[&dyn Display]) -> String {
        let s = self
            .strings
            .get(title)
            .map(String::as_str)
            .unwrap_or(title);
        if args.is_empty() {
            return s.to_string();
        }
        let mut out = String::with_capacity(s.len());
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{' {
                if let Some(rel_end) = s[i + 1..].find('}') {
                    let inner = &s[i + 1..i + 1 + rel_end];
                    if !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit()) {
                        if let Ok(idx) = inner.parse::<usize>() {
                            if idx < args.len() {
                                out.push_str(&args[idx].to_string());
                                i += rel_end + 2;
                                continue;
                            }
                        }
                    }
                }
            }
            if let Some(ch) = s[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
        }
        out
    }

    pub fn get_raw<'a>(&'a self, title: &'a str) -> &'a str {
        self.strings
            .get(title)
            .map(String::as_str)
            .unwrap_or(title)
    }
}
