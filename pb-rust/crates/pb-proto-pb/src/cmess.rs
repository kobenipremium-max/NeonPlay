use crate::packet::{PacketError, Reader, Writer};
use rand::RngCore;

pub const MODE_AUTH: i32 = 1;
pub const MODE_GAME: i32 = 2;
pub const ENCRYPTED_FLAG: u16 = 0x8000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CMessRandom {
    pub r0: u8,
    pub r1: u8,
    pub r2: u8,
}

fn bits_at(reg: &[u8; 8], bit_pos: usize) -> u8 {
    let byte_idx = (bit_pos >> 3) & 7;
    let bit_off = (bit_pos & 7) as u32;
    if bit_off != 0 {
        let lo = (reg[byte_idx] & (0xffu8 >> bit_off)) << bit_off;
        let hi = reg[(byte_idx + 1) & 7] >> (8 - bit_off);
        lo.wrapping_add(hi)
    } else {
        reg[byte_idx]
    }
}

fn update_state(k0: &mut [u8; 8], k1: &mut [u8; 8], c: u8) {
    k0[0] ^= c;
    k0[2] ^= c;
    k0[4] ^= c;
    k0[6] ^= c;
    k1[1] ^= c;
    k1[3] ^= c;
    k1[5] ^= c;
    k1[7] ^= c;
}

struct Keystream {
    k0: [u8; 8],
    k1: [u8; 8],
    v18: usize,
    run_xor: u8,
    p0: usize,
    p1: usize,
    step: usize,
}

impl Keystream {
    fn new(key: &[u8], r0: u8, r1: u8, r2: u8, mode: i32) -> Self {
        let mut k0 = [0u8; 8];
        let mut k1 = [0u8; 8];
        k0.copy_from_slice(&key[..8]);
        k1.copy_from_slice(&key[8..16]);
        let (init_pos0, r2_adj, step) = match mode {
            MODE_AUTH => (
                (r2 >> 4) as usize + r0 as usize,
                (r2 & 0x0f) as usize,
                8usize,
            ),
            MODE_GAME => (
                (r2 & 0x0f) as usize + r0 as usize,
                (r2 >> 4) as usize,
                14usize,
            ),
            _ => (r2 as usize + r0 as usize, r2 as usize, 12usize),
        };
        Self {
            k0,
            k1,
            v18: 0,
            run_xor: 0,
            p0: init_pos0,
            p1: r2_adj + r1 as usize,
            step,
        }
    }

    fn next_byte(&mut self) -> u8 {
        let s0 = bits_at(&self.k0, self.v18 + self.p0);
        let s1 = bits_at(&self.k1, self.v18 + self.p1);
        self.run_xor ^= s0 ^ s1;
        self.v18 += self.run_xor as usize + self.step;
        self.run_xor
    }

    fn feed(&mut self, c: u8) {
        update_state(&mut self.k0, &mut self.k1, c);
    }
}

pub fn random_cmess_header() -> CMessRandom {
    let mut b = [0u8; 3];
    rand::thread_rng().fill_bytes(&mut b);
    CMessRandom {
        r0: b[0] % 64,
        r1: b[1] % 64,
        r2: b[2],
    }
}

pub fn cmess_encrypt(key: &[u8], src: &[u8], mode: i32, rnd: Option<CMessRandom>) -> Vec<u8> {
    assert!(key.len() >= 16, "CMess key must be at least 16 bytes");
    let r = rnd.unwrap_or_else(random_cmess_header);
    let pad_len = ((2isize - src.len() as isize) & 7) as usize + 2;
    let mut ks = Keystream::new(key, r.r0, r.r1, r.r2, mode);
    let mut dst = Vec::with_capacity(4 + src.len() + pad_len);
    dst.push(r.r0);
    dst.push(r.r1);
    dst.push(r.r2);
    dst.push(pad_len as u8);
    for &b in src {
        let c = ks.next_byte() ^ b;
        dst.push(c);
        ks.feed(c);
    }
    for _ in 0..pad_len {
        let c = (pad_len as u8) ^ ks.next_byte();
        dst.push(c);
        ks.feed(c);
    }
    dst
}

pub fn cmess_decrypt(key: &[u8], ct: &[u8], mode: i32) -> Option<Vec<u8>> {
    if key.len() < 16 || ct.len() < 4 {
        return None;
    }
    let pad_len = ct[3] as usize;
    if !(2..=9).contains(&pad_len) {
        return None;
    }
    let data_len = ct.len().checked_sub(4 + pad_len)?;
    let mut ks = Keystream::new(key, ct[0], ct[1], ct[2], mode);
    let mut plain = vec![0u8; data_len];
    let mut idx = 4;
    for slot in &mut plain {
        let b = ct[idx];
        *slot = ks.next_byte() ^ b;
        ks.feed(b);
        idx += 1;
    }
    let mut pad0 = 0u8;
    let mut pad1 = 0u8;
    for j in 0..pad_len {
        let b = ct[idx];
        let p = ks.next_byte() ^ b;
        ks.feed(b);
        if j == 0 {
            pad0 = p;
        } else if j == 1 {
            pad1 = p;
        }
        idx += 1;
    }
    if pad0 as usize != pad_len || pad1 as usize != pad_len {
        return None;
    }
    Some(plain)
}

pub fn build_encrypted_frame(cmess: &[u8]) -> Vec<u8> {
    let hw = (cmess.len() as u16) | ENCRYPTED_FLAG;
    let mut frame = vec![0u8; 3 + cmess.len()];
    frame[0..2].copy_from_slice(&hw.to_le_bytes());
    frame[2..2 + cmess.len()].copy_from_slice(cmess);
    frame
}

pub fn build_server_frame(payload: &[u8]) -> Vec<u8> {
    let mut wire = vec![0u8; 2 + payload.len() + 5];
    let len_field = (payload.len() + 2) as u16;
    wire[0..2].copy_from_slice(&len_field.to_le_bytes());
    wire[2..2 + payload.len()].copy_from_slice(payload);
    wire
}

pub fn next_session_seed(seed: i32) -> i32 {
    (seed.wrapping_mul(214013).wrapping_add(2531011) >> 16) & 0x7fff
}

pub fn write_connect_ack(
    session_id: u32,
    session_seed: i32,
    modulus: &[u8],
    exponent: &[u8],
) -> Vec<u8> {
    let mut w = Writer::new(64 + modulus.len() + exponent.len());
    w.write_h(2306)
        .write_h(0)
        .write_c(11)
        .zeros(11)
        .write_h((modulus.len() + exponent.len() + 2) as u16)
        .write_h(modulus.len() as u16)
        .write_b(modulus)
        .write_b(exponent)
        .write_c(118)
        .write_h(0)
        .write_h(session_seed as u16)
        .write_d(session_id & 0xffff);
    w.into_bytes()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectAck {
    pub modulus: Vec<u8>,
    pub exponent: Vec<u8>,
    pub session_seed: u16,
    pub session_id_low: u32,
}

pub fn read_connect_ack(payload: &[u8]) -> Result<ConnectAck, PacketError> {
    let mut r = Reader::new(payload, 0);
    let op = r.read_h()?;
    if op != 2306 {
        return Err(PacketError::Underflow);
    }
    let _ = r.read_h()?;
    let _ = r.read_c()?;
    r.skip(11)?;
    let total_key_len = r.read_h()? as usize;
    let mod_len = r.read_h()? as usize;
    let modulus = r.read_b(mod_len)?;
    let exp_len = total_key_len.checked_sub(2 + mod_len).ok_or(PacketError::Underflow)?;
    let exponent = r.read_b(exp_len)?;
    let _ = r.read_c()?;
    let _ = r.read_h()?;
    let session_seed = r.read_h()?;
    let session_id_low = r.read_d()?;
    Ok(ConnectAck {
        modulus,
        exponent,
        session_seed,
        session_id_low,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub payload: Vec<u8>,
    pub encrypted: bool,
}

#[derive(Debug, Clone, Default)]
pub struct FrameDecoder {
    pending: Vec<u8>,
}

impl FrameDecoder {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Frame> {
        let owned;
        let buf: &[u8] = if self.pending.is_empty() {
            chunk
        } else {
            let mut tmp = Vec::with_capacity(self.pending.len() + chunk.len());
            tmp.extend_from_slice(&self.pending);
            tmp.extend_from_slice(chunk);
            owned = tmp;
            &owned
        };
        let mut out = Vec::new();
        let mut off = 0usize;
        while off + 2 <= buf.len() {
            let hw = u16::from_le_bytes([buf[off], buf[off + 1]]);
            let encrypted = (hw & ENCRYPTED_FLAG) != 0;
            let pl = (hw & 0x7fff) as usize;
            let wire = if encrypted { 3 + pl } else { 5 + pl };
            if off + wire > buf.len() {
                break;
            }
            if pl >= 2 {
                out.push(Frame {
                    payload: buf[off + 2..off + 2 + pl].to_vec(),
                    encrypted,
                });
            }
            off += wire;
        }
        let rem = buf.len() - off;
        if rem == 0 {
            self.pending.clear();
        } else {
            self.pending = buf[off..].to_vec();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::path::PathBuf;

    #[derive(Deserialize)]
    struct CMessVec {
        mode: i32,
        key: String,
        pt: String,
        ct: String,
    }

    #[derive(Deserialize)]
    struct SeedVec {
        seed: i32,
        next: Vec<i32>,
    }

    #[derive(Deserialize)]
    struct PBVectors {
        cmess: Vec<CMessVec>,
        seeds: Vec<SeedVec>,
    }

    fn decode_hex(s: &str) -> Vec<u8> {
        s.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
            .collect()
    }

    fn load_vectors() -> PBVectors {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("PBLabs")
            .join("src")
            .join("net")
            .join("test")
            .join("vectors.json");
        let raw = std::fs::read_to_string(&p).expect("read vectors.json");
        serde_json::from_str(&raw).expect("parse vectors.json")
    }

    #[test]
    fn cmess_vectors_parity() {
        let v = load_vectors();
        for (i, c) in v.cmess.iter().enumerate() {
            let key = decode_hex(&c.key);
            let pt = decode_hex(&c.pt);
            let ct = decode_hex(&c.ct);
            let rnd = CMessRandom {
                r0: ct[0],
                r1: ct[1],
                r2: ct[2],
            };
            let got_ct = cmess_encrypt(&key, &pt, c.mode, Some(rnd));
            assert_eq!(got_ct, ct, "vector {i} encrypt mismatch");

            let got_pt = cmess_decrypt(&key, &ct, c.mode).expect("decrypt");
            assert_eq!(got_pt, pt, "vector {i} decrypt mismatch");

            let mut bad = ct.clone();
            bad[4 + pt.len()] ^= 0x55;
            assert!(
                cmess_decrypt(&key, &bad, c.mode).is_none(),
                "vector {i} bad pad accepted"
            );
        }
    }

    #[test]
    fn session_seeds_and_frame_decoder() {
        let v = load_vectors();
        for s in &v.seeds {
            let mut cur = s.seed;
            for &want in &s.next {
                cur = next_session_seed(cur);
                assert_eq!(cur, want, "seed {} mismatch", s.seed);
            }
        }

        let mut stream = build_server_frame(&[0x02, 0x09, 1, 2, 3]);
        stream.extend_from_slice(&build_server_frame(&[0x1d, 0x09]));
        let mut dec = FrameDecoder::default();
        let mut all = Vec::new();
        all.extend(dec.push(&stream[..4]));
        all.extend(dec.push(&stream[4..13]));
        all.extend(dec.push(&stream[13..]));
        assert_eq!(all.len(), 2);
        assert_eq!(&all[0].payload[..5], &[0x02, 0x09, 1, 2, 3]);
        assert_eq!(
            u16::from_le_bytes([all[1].payload[0], all[1].payload[1]]),
            2333
        );
    }

    #[test]
    fn connect_ack_roundtrip() {
        let modulus = vec![0xAA; 170];
        let exp = vec![0x01, 0x00, 0x01];
        let ack = write_connect_ack(42, 1234, &modulus, &exp);
        let parsed = read_connect_ack(&ack).expect("read_connect_ack");
        assert_eq!(parsed.modulus, modulus);
        assert_eq!(parsed.exponent, exp);
        assert_eq!(parsed.session_seed, 1234);
        assert_eq!(parsed.session_id_low, 42);
    }
}
