/// Converts float32 to IEEE-754 binary16 matching SharpDX.Half / `half.go`.
pub fn to_half(v: f32) -> u16 {
    let x = v.to_bits();
    let sign = ((x >> 16) & 0x8000) as u16;
    let mut exp = (((x >> 23) & 0xff) as i32) - 127 + 15;
    let mut mant = x & 0x7fffff;
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        mant = (mant | 0x800000) >> ((1 - exp) as u32);
        return sign | ((mant + 0x1000) >> 13) as u16;
    }
    if exp >= 31 {
        return sign | 0x7c00;
    }
    mant += 0x1000;
    if (mant & 0x800000) != 0 {
        mant = 0;
        exp += 1;
        if exp >= 31 {
            return sign | 0x7c00;
        }
    }
    sign | ((exp as u16) << 10) | ((mant >> 13) as u16)
}

/// Converts IEEE-754 binary16 to float32 matching `half.go`.
pub fn from_half(h: u16) -> f32 {
    let s = if (h & 0x8000) != 0 { -1.0f64 } else { 1.0f64 };
    let e = ((h >> 10) & 0x1f) as i32;
    let m = (h & 0x3ff) as i32;
    if e == 0 {
        return (s * (m as f64) * (-24.0f64).exp2()) as f32;
    }
    if e == 31 {
        if m != 0 {
            return f32::NAN;
        }
        return (s * f64::INFINITY) as f32;
    }
    (s * (1.0 + (m as f64) / 1024.0) * ((e - 15) as f64).exp2()) as f32
}
