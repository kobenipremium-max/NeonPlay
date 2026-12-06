use crate::bitwise::{bitwise_decrypt, bitwise_encrypt};
use crate::cipher::{udp121_decrypt_s2c, udp121_encrypt_c2s};
use crate::packet::Writer;

pub const OP_PVP: u8 = 3;
pub const OP_PVE: u8 = 4;
pub const OP_REGISTER: u8 = 65;
pub const OP_CONNECT: u8 = 66;
pub const OP_UNREGISTER: u8 = 67;
pub const OP_PING: u8 = 97;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MatchHeader {
    pub opcode: u8,
    pub slot: u8,
    pub time: f32,
    pub round: u8,
    pub length: u16,
    pub respawn: u8,
    pub round_number: u8,
    pub account_id: u8,
    pub unk1: u8,
    pub unk2: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoomKey {
    pub unique_room_id: u32,
    pub room_seed: u32,
}

pub fn write_header(w: &mut Writer, h: MatchHeader, length: u16) {
    w.write_c(h.opcode)
        .write_c(h.slot)
        .write_t(h.time)
        .write_c(h.round)
        .write_h(length)
        .write_c(h.respawn)
        .write_c(h.round_number)
        .write_c(h.account_id)
        .write_c(h.unk1)
        .write_d(h.unk2);
}

pub fn read_header(data: &[u8]) -> Option<MatchHeader> {
    if data.len() < 17 {
        return None;
    }
    Some(MatchHeader {
        opcode: data[0],
        slot: data[1],
        time: f32::from_bits(u32::from_le_bytes([data[2], data[3], data[4], data[5]])),
        round: data[6],
        length: u16::from_le_bytes([data[7], data[8]]),
        respawn: data[9],
        round_number: data[10],
        account_id: data[11],
        unk1: data[12],
        unk2: u32::from_le_bytes([data[13], data[14], data[15], data[16]]),
    })
}

pub fn build_handshake(
    opcode: u8,
    slot: u8,
    account_id: u8,
    key: RoomKey,
    dedication_slot: Option<u8>,
) -> Vec<u8> {
    let ded = dedication_slot.unwrap_or(255);
    let mut w = Writer::new(38);
    write_header(
        &mut w,
        MatchHeader {
            opcode,
            slot,
            account_id,
            ..Default::default()
        },
        38,
    );
    w.write_d(0x34282e8c)
        .write_d(0x2b3c3014)
        .write_d(0x000705e4)
        .write_d(key.unique_room_id)
        .write_d(key.room_seed)
        .write_c(ded);
    w.into_bytes()
}

pub fn build_game_data(
    mut h: MatchHeader,
    actions: &[u8],
    key: RoomKey,
    mut rnd: Option<&mut dyn FnMut() -> f64>,
) -> Vec<u8> {
    let unk2 = if let Some(f) = rnd.as_deref_mut() {
        (f() * 4294967296.0).floor() as u32
    } else {
        let zero = [0u8; 4];
        let blob_tmp = udp121_encrypt_c2s(&[], &zero, &zero, None);
        u32::from_le_bytes([blob_tmp[0], blob_tmp[1], blob_tmp[2], blob_tmp[3]])
    };
    let time_bytes = h.time.to_bits().to_le_bytes();
    let unk2_bytes = unk2.to_le_bytes();
    let blob = udp121_encrypt_c2s(actions, &time_bytes, &unk2_bytes, rnd);
    let mut tw = Writer::new(9);
    tw.write_d(key.unique_room_id)
        .write_c(255)
        .write_d(key.room_seed);
    let trailer = tw.into_bytes();

    let mut region = Vec::with_capacity(blob.len() + 9);
    region.extend_from_slice(&blob);
    region.extend_from_slice(&trailer);

    let length = (25 + region.len()) as u16;
    let mut w = Writer::new(length as usize);
    h.opcode = OP_PVP;
    h.unk2 = unk2;
    write_header(&mut w, h, length);
    w.write_d(0).write_d(0);
    w.write_b(&bitwise_encrypt(&region, (length as usize % 6) + 1));
    w.into_bytes()
}

pub fn build_ping(slot: u8, account_id: u8, key: RoomKey, t: f32) -> Vec<u8> {
    let mut tw = Writer::new(9);
    tw.write_d(key.unique_room_id)
        .write_c(255)
        .write_d(key.room_seed);
    let trailer = tw.into_bytes();
    let length = (17 + trailer.len()) as u16;
    let mut w = Writer::new(length as usize);
    write_header(
        &mut w,
        MatchHeader {
            opcode: OP_PING,
            slot,
            time: t,
            account_id,
            ..Default::default()
        },
        length,
    );
    w.write_b(&bitwise_encrypt(&trailer, (length as usize % 6) + 1));
    w.into_bytes()
}

pub fn decode_server_game_data(data: &[u8]) -> Option<(MatchHeader, Vec<u8>)> {
    if data.len() < 25 {
        return None;
    }
    let h = read_header(data)?;
    let len = h.length as usize;
    if len > data.len() || len < 25 {
        return None;
    }
    let region = bitwise_decrypt(&data[25..len], (len % 6) + 1);
    let key1: [u8; 4] = data[2..6].try_into().ok()?;
    let key2: [u8; 4] = data[13..17].try_into().ok()?;
    let actions = udp121_decrypt_s2c(&region, &key1, &key2)?;
    Some((h, actions))
}
