pub const CRYPTO: [i32; 3] = [29890, 32759, 1360];

pub fn session_shift(session_id: i32) -> usize {
    (((session_id + CRYPTO[0]).rem_euclid(7)) + 1) as usize
}

/// Rotates the buffer left by `shift` bits (`1..=7`) in place.
pub fn bitwise_encrypt_in_place(r: &mut [u8], shift: usize) {
    if r.is_empty() {
        return;
    }
    let s = (shift & 7) as u32;
    if s == 0 {
        return;
    }
    let inv = 8 - s;
    let first = r[0];
    let last_idx = r.len() - 1;
    for i in 0..last_idx {
        r[i] = (r[i + 1] >> inv) | (r[i] << s);
    }
    r[last_idx] = (first >> inv) | (r[last_idx] << s);
}

/// Rotates the buffer right by `shift` bits (`1..=7`) in place.
pub fn bitwise_decrypt_in_place(r: &mut [u8], shift: usize) {
    if r.is_empty() {
        return;
    }
    let s = (shift & 7) as u32;
    if s == 0 {
        return;
    }
    let inv = 8 - s;
    let last_idx = r.len() - 1;
    let last = r[last_idx];
    for i in (1..=last_idx).rev() {
        r[i] = (r[i - 1] << inv) | (r[i] >> s);
    }
    r[0] = (last << inv) | (r[0] >> s);
}

pub fn bitwise_encrypt(data: &[u8], shift: usize) -> Vec<u8> {
    if data.is_empty() {
        return Vec::new();
    }
    let mut out = data.to_vec();
    bitwise_encrypt_in_place(&mut out, shift);
    out
}

pub fn bitwise_decrypt(data: &[u8], shift: usize) -> Vec<u8> {
    if data.is_empty() {
        return Vec::new();
    }
    let mut out = data.to_vec();
    bitwise_decrypt_in_place(&mut out, shift);
    out
}
