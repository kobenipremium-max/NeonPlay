use rand::RngCore;

fn tap4(buf: &[u8; 4], bit: u32) -> u8 {
    let i = ((bit >> 3) & 3) as usize;
    let sh = bit & 7;
    if sh == 0 {
        return buf[i];
    }
    let next = buf[(i + 1) & 3];
    let lo = (buf[i] & (0xffu8 >> sh)) << sh;
    let hi = next >> (8 - sh);
    lo.wrapping_add(hi)
}

pub fn udp121_pad_len(plain_len: usize) -> usize {
    (((2isize - plain_len as isize) & 7) as usize) + 2
}

/// Encrypts client->server game payload (inverse of `Udp121Cipher.Decrypt`).
pub fn udp121_encrypt_c2s(
    plain: &[u8],
    key1: &[u8; 4],
    key2: &[u8; 4],
    mut rnd: Option<&mut dyn FnMut() -> f64>,
) -> Vec<u8> {
    let mut k1 = *key1;
    let mut k2 = *key2;
    let mut next_rnd = || -> f64 {
        if let Some(f) = rnd.as_deref_mut() {
            f()
        } else {
            let mut b = [0u8; 4];
            rand::thread_rng().fill_bytes(&mut b);
            (u32::from_le_bytes(b) as f64) / 4294967296.0
        }
    };
    let iv1 = (next_rnd() * 32.0).floor() as u8;
    let iv2 = (next_rnd() * 32.0).floor() as u8;
    let mix = (next_rnd() * 256.0).floor() as u8;
    let pad_len = udp121_pad_len(plain.len());
    let mut out = vec![0u8; 4 + plain.len() + pad_len];
    out[0] = iv1;
    out[1] = iv2;
    out[2] = mix;
    out[3] = pad_len as u8;

    let idx1 = (((mix & 0xf) as u32) + iv1 as u32) & 0xff;
    let idx2 = (((mix >> 4) as u32) + iv2 as u32) & 0xff;
    let mut fb = 0u8;
    let mut jit = 0u32;
    for i in 0..(plain.len() + pad_len) {
        fb = fb ^ tap4(&k1, idx1 + jit) ^ tap4(&k2, idx2 + jit);
        let p = if i < plain.len() {
            plain[i]
        } else {
            pad_len as u8
        };
        let c = fb ^ p;
        out[4 + i] = c;
        jit = jit.wrapping_add(fb as u32 + 8);
        k1[0] ^= c;
        k1[2] ^= c;
        k2[1] ^= c;
        k2[3] ^= c;
    }
    out
}

/// Decrypts a client->server blob (`Server.Match Udp121Cipher.Decrypt`).
pub fn udp121_decrypt_c2s(
    blob: &[u8],
    length: usize,
    key1: &[u8; 4],
    key2: &[u8; 4],
) -> Option<Vec<u8>> {
    if length < 4 || length > blob.len() {
        return None;
    }
    let iv1 = blob[0];
    let iv2 = blob[1];
    let mix = blob[2];
    let pad_len = blob[3] as usize;
    let ct_len = length.checked_sub(4 + pad_len)?;
    let mut k1 = *key1;
    let mut k2 = *key2;
    let idx1 = (((mix & 0xf) as u32) + iv1 as u32) & 0xff;
    let idx2 = (((mix >> 4) as u32) + iv2 as u32) & 0xff;
    let mut fb = 0u8;
    let mut jit = 0u32;
    let mut plain = vec![0u8; ct_len];
    for i in 0..ct_len {
        fb = fb ^ tap4(&k1, idx1 + jit) ^ tap4(&k2, idx2 + jit);
        let c = blob[4 + i];
        plain[i] = fb ^ c;
        jit = jit.wrapping_add(fb as u32 + 8);
        k1[0] ^= c;
        k1[2] ^= c;
        k2[1] ^= c;
        k2[3] ^= c;
    }
    Some(plain)
}

/// Writes the encrypted server->client blob directly into `dst`.
pub fn udp121_encrypt_s2c_to(dst: &mut [u8], plain: &[u8], key1: [u8; 4], rand7: [u8; 7]) -> u32 {
    let key2 = u32::from_le_bytes([rand7[0], rand7[1], rand7[2], rand7[3]]);
    let mut k1 = key1;
    let mut k2 = [rand7[0], rand7[1], rand7[2], rand7[3]];
    let iv1 = rand7[4] & 31;
    let iv2 = rand7[5] & 31;
    let mix = rand7[6];
    let pad_len = udp121_pad_len(plain.len());
    dst[0] = iv1;
    dst[1] = iv2;
    dst[2] = mix;
    dst[3] = pad_len as u8;
    let idx1 = ((iv1 as u32) + ((mix >> 4) as u32)) & 0xff;
    let idx2 = ((iv2 as u32) + ((mix & 15) as u32)) & 0xff;
    let mut fb = 0u8;
    let mut jit = 0u32;
    let total = plain.len() + pad_len;
    for i in 0..total {
        fb = fb ^ tap4(&k1, idx1 + jit) ^ tap4(&k2, idx2 + jit);
        let p = if i < plain.len() {
            plain[i]
        } else {
            pad_len as u8
        };
        let c = fb ^ p;
        dst[4 + i] = c;
        jit = jit.wrapping_add(fb as u32 + 14);
        k1[0] ^= c;
        k1[2] ^= c;
        k2[1] ^= c;
        k2[3] ^= c;
    }
    key2
}

pub fn udp121_encrypt_s2c(plain: &[u8], key1: &[u8; 4], rand7: Option<[u8; 7]>) -> (Vec<u8>, u32) {
    let r7 = rand7.unwrap_or_else(|| {
        let mut b = [0u8; 7];
        rand::thread_rng().fill_bytes(&mut b);
        b
    });
    let pad_len = udp121_pad_len(plain.len());
    let mut blob = vec![0u8; 4 + plain.len() + pad_len];
    let key2 = udp121_encrypt_s2c_to(&mut blob, plain, *key1, r7);
    (blob, key2)
}

pub fn udp121_decrypt_s2c(blob: &[u8], key1: &[u8; 4], key2: &[u8; 4]) -> Option<Vec<u8>> {
    if blob.len() < 4 {
        return None;
    }
    let iv1 = blob[0];
    let iv2 = blob[1];
    let mix = blob[2];
    let pad_len = blob[3] as usize;
    let ct_len = blob.len().checked_sub(4 + pad_len)?;
    let mut k1 = *key1;
    let mut k2 = *key2;
    let idx1 = ((iv1 as u32) + ((mix >> 4) as u32)) & 0xff;
    let idx2 = ((iv2 as u32) + ((mix & 15) as u32)) & 0xff;
    let mut fb = 0u8;
    let mut jit = 0u32;
    let mut out = vec![0u8; ct_len];
    for i in 0..ct_len {
        fb = fb ^ tap4(&k1, idx1 + jit) ^ tap4(&k2, idx2 + jit);
        let c = blob[4 + i];
        out[i] = fb ^ c;
        jit = jit.wrapping_add(fb as u32 + 14);
        k1[0] ^= c;
        k1[2] ^= c;
        k2[1] ^= c;
        k2[3] ^= c;
    }
    Some(out)
}
