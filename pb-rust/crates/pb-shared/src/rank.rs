pub const NO_FAKE_RANK: i32 = 255;
const FALLBACK_RANK: i32 = 50;

pub fn is_valid_rank(r: i32) -> bool {
    (0..=56).contains(&r)
        || (58..=60).contains(&r)
        || (97..=99).contains(&r)
        || (101..=112).contains(&r)
}

pub fn is_staff_rank(r: i32) -> bool {
    r == 98 || r == 99
}

pub fn sanitize_rank(r: i32) -> i32 {
    if is_valid_rank(r) {
        r
    } else {
        FALLBACK_RANK
    }
}

pub fn resolve_rank(real: i32, fake: i32) -> i32 {
    if fake != NO_FAKE_RANK {
        sanitize_rank(fake)
    } else {
        sanitize_rank(real)
    }
}

/// Matches C# `(int)Math.Floor(double)`: NaN/Inf convert to `i32::MIN`.
pub fn cs_floor_int(v: f64) -> i32 {
    if v.is_nan() || v.is_infinite() {
        return i32::MIN;
    }
    let f = v.floor();
    if f <= f64::from(i32::MIN) {
        i32::MIN
    } else if f >= f64::from(i32::MAX) {
        i32::MAX
    } else {
        f as i32
    }
}
