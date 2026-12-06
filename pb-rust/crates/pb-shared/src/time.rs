use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use pb_config::{Config, PlaytimeEvent};

pub fn parse_tz(name: &str) -> Tz {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return chrono_tz::UTC;
    }
    trimmed.parse::<Tz>().unwrap_or(chrono_tz::UTC)
}

pub fn config_now(cfg: Option<&Config>) -> DateTime<Tz> {
    let tz = cfg.map(|c| parse_tz(&c.time_zone)).unwrap_or(chrono_tz::UTC);
    Utc::now().with_timezone(&tz)
}

/// Formats `t` with .NET-style tokens (`yyyy`, `yy`, `MM`, `dd`, `HH`, `mm`, `ss`).
pub fn fmt_date<T: Datelike + Timelike>(t: &T, format: &str) -> String {
    let bytes = format.as_bytes();
    let mut out = String::with_capacity(format.len() + 4);
    let mut i = 0;
    while i < bytes.len() {
        let rest = &format[i..];
        if rest.starts_with("yyyy") {
            out.push_str(&format!("{:04}", t.year()));
            i += 4;
        } else if rest.starts_with("yy") {
            out.push_str(&format!("{:02}", t.year().rem_euclid(100)));
            i += 2;
        } else if rest.starts_with("MM") {
            out.push_str(&format!("{:02}", t.month()));
            i += 2;
        } else if rest.starts_with("dd") {
            out.push_str(&format!("{:02}", t.day()));
            i += 2;
        } else if rest.starts_with("HH") {
            out.push_str(&format!("{:02}", t.hour()));
            i += 2;
        } else if rest.starts_with("mm") {
            out.push_str(&format!("{:02}", t.minute()));
            i += 2;
        } else if rest.starts_with("ss") {
            out.push_str(&format!("{:02}", t.second()));
            i += 2;
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Returns `DateTimeUtil.Now(format)` parsed as `u32`.
pub fn now_num<T: Datelike + Timelike>(t: &T, format: &str) -> u32 {
    fmt_date(t, format).parse::<u32>().unwrap_or(0)
}

/// Returns `DateTimeUtil.Now(format)` parsed as `i64` (safe for `yyMMddHHmm` past year 2042).
pub fn now_num64<T: Datelike + Timelike>(t: &T, format: &str) -> i64 {
    fmt_date(t, format).parse::<i64>().unwrap_or(0)
}

/// Returns .NET's `new DateTime()` (`0001-01-01 00:00:00` in `tz`).
pub fn min_date(tz: Tz) -> DateTime<Tz> {
    let naive = NaiveDate::from_ymd_opt(1, 1, 1)
        .expect("valid date 0001-01-01")
        .and_hms_opt(0, 0, 0)
        .expect("valid time 00:00:00");
    tz.from_local_datetime(&naive)
        .earliest()
        .unwrap_or_else(|| tz.from_utc_datetime(&naive))
}

/// Parses `"yyMMddHHmm"` or `"yyMMdd"` (shorter than 6 chars -> `"101010"`); invalid -> `min_date`.
pub fn convert_date(s: &str, tz: Tz) -> DateTime<Tz> {
    let mut v = s.trim();
    if v.len() < 6 {
        v = "101010";
    }
    if (v.len() != 10 && v.len() != 6) || !v.bytes().all(|b| b.is_ascii_digit()) {
        return min_date(tz);
    }
    let two = |idx: usize| -> u32 { v[idx..idx + 2].parse::<u32>().unwrap_or(0) };
    let yy = two(0) as i32;
    let y = if yy >= 50 { 1900 + yy } else { 2000 + yy };
    let mo = two(2);
    let da = two(4);
    let (h, mi) = if v.len() == 10 {
        (two(6), two(8))
    } else {
        (0, 0)
    };
    if h >= 24 || mi >= 60 {
        return min_date(tz);
    }
    let Some(naive) = NaiveDate::from_ymd_opt(y, mo, da).and_then(|d| d.and_hms_opt(h, mi, 0))
    else {
        return min_date(tz);
    };
    tz.from_local_datetime(&naive)
        .earliest()
        .unwrap_or_else(|| min_date(tz))
}

/// Formats `t` as integer `yyMMdd0000`.
pub fn yymmdd0000<T: Datelike>(t: &T) -> u32 {
    ((t.year().rem_euclid(100) as u32) * 100_000_000)
        + (t.month() * 1_000_000)
        + (t.day() * 10_000)
}

/// Mirrors `EventPlaytimeXML.GetRunningEvent`.
pub fn running_playtime_event<'a, T: Datelike>(
    events: &'a [PlaytimeEvent],
    now: &T,
) -> Option<&'a PlaytimeEvent> {
    let date = yymmdd0000(now) as i32;
    let mut active: Option<&'a PlaytimeEvent> = None;
    for e in events {
        let b = (e.begin / 10_000) * 10_000;
        let en = (e.ended / 10_000) * 10_000;
        if b <= date && date < en && (active.is_none() || (e.priority && !active.unwrap().priority))
        {
            active = Some(e);
            if e.priority {
                break;
            }
        }
    }
    active
}
