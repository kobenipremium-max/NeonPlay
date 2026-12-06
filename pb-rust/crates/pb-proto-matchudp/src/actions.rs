use crate::half::{from_half, to_half};
use crate::packet::{Reader, ShortPacketError, Writer};
use std::f64::consts::PI;

pub const EV_ACTION_STATE: u32 = 0x00000100;
pub const EV_ANIMATION: u32 = 0x00000002;
pub const EV_POS_ROTATION: u32 = 0x08000000;
pub const EV_SOUND_POS_ROTATION: u32 = 0x00800000;
pub const EV_USE_OBJECT: u32 = 0x00000004;
pub const EV_ACTION_FOR_OBJECT_SYNC: u32 = 0x00000010;
pub const EV_RADIO_CHAT: u32 = 0x00000020;
pub const EV_WEAPON_SYNC: u32 = 0x04000000;
pub const EV_WEAPON_RECOIL: u32 = 0x00000080;
pub const EV_HP_SYNC: u32 = 0x00000008;
pub const EV_SUICIDE: u32 = 0x00100000;
pub const EV_MISSION_DATA: u32 = 0x00000800;
pub const EV_RETRIVE_DATA_FOR_CLIENT: u32 = 0x00001000;
pub const EV_SEIZE_DATA_FOR_CLIENT: u32 = 0x00008000;
pub const EV_DROP_WEAPON: u32 = 0x00400000;
pub const EV_GET_WEAPON_FOR_CLIENT: u32 = 0x01000000;
pub const EV_FIRE_DATA: u32 = 0x02000000;
pub const EV_CHARA_FIRE_N_HIT_DATA: u32 = 0x00000400;
pub const EV_HIT_DATA: u32 = 0x00020000;
pub const EV_GRENADE_HIT: u32 = 0x10000000;
pub const EV_GET_WEAPON_FOR_HOST: u32 = 0x00000200;
pub const EV_FIRE_DATA_ON_OBJECT: u32 = 0x40000000;
pub const EV_FIRE_N_HIT_DATA_ON_OBJECT: u32 = 0x00002000;
pub const EV_BATTLE_ROYAL_ITEM: u32 = 0x00000040;
pub const EV_DIRECT_PICK_UP: u32 = 0x00004000;

pub const SUB_USER: u8 = 0;
pub const SUB_GRENADE: u8 = 1;
pub const SUB_DROPPED_WEAPON: u8 = 2;
pub const SUB_OBJECT_STATIC: u8 = 3;
pub const SUB_OBJECT_MOVE: u8 = 4;
pub const SUB_OBJECT_ANIM: u8 = 6;
pub const SUB_STAGE_INFO_CHARA: u8 = 8;
pub const SUB_STAGE_INFO_OBJECT_STATIC: u8 = 9;
pub const SUB_STAGE_INFO_OBJECT_ANIM: u8 = 12;
pub const SUB_STAGE_INFO_OBJECT_CONTROL: u8 = 13;

pub fn angle_to_u16(a: f64) -> u16 {
    let two_pi = 2.0 * PI;
    let norm = ((a % two_pi) + two_pi) % two_pi;
    ((norm / two_pi) * 65535.0).round() as u16
}

pub fn u16_to_angle(v: u16) -> f64 {
    ((v as f64) / 65535.0) * 2.0 * PI
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ActionState {
    pub action: u16,
    pub value: u8,
    pub weapon_flag: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PosRot {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f64,
    pub pitch: f64,
    pub area: u16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FireInfo {
    pub effect: u8,
    pub part: u8,
    pub index: u16,
    pub weapon_id: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HitInfo {
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub victim_slot: u16,
    pub damage: u32,
    pub part: u32,
    pub object_type: u32,
    pub weapon_id: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WeaponDropInfo {
    pub ammo: u16,
    pub extra: u16,
    pub reserve: u16,
    pub flags: u8,
    pub weapon_id: u32,
    pub accessory: u8,
    pub extensions: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RadioInfo {
    pub id: u8,
    pub area: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeathEvent {
    pub killer_slot: u8,
    pub death_type: u8,
    pub hit_part: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GrenadeSyncInfo {
    pub state: u8,
    pub owner: u8,
    pub weapon_id: u32,
    pub accessory: u8,
    pub extensions: u8,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub boom_info: u16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DroppedWeaponInfo {
    pub pos: [f32; 3],
    pub ammo: u16,
    pub extra: u16,
    pub reserve: u16,
    pub resting: bool,
    pub flags: u8,
    pub weapon_id: u32,
    pub owner: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WeaponSyncOut {
    pub weapon_id: u32,
    pub accessory: u8,
    pub extensions: u8,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActionOut {
    pub action_state: Option<ActionState>,
    pub pos_rot: Option<PosRot>,
    pub hp: Option<u16>,
    pub weapon: Option<WeaponSyncOut>,
    pub fire: Option<FireInfo>,
    pub hits: Vec<HitInfo>,
    pub radio: Option<RadioInfo>,
    pub drop: Option<WeaponDropInfo>,
    pub pickup: Option<WeaponDropInfo>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActionIn {
    pub slot: u16,
    pub sub: u8,
    pub flags: u32,
    pub action_state: Option<ActionState>,
    pub pos_rot: Option<PosRot>,
    pub sound_time: Option<f32>,
    pub weapon_id: Option<u32>,
    pub hp: Option<u16>,
    pub fire: Option<FireInfo>,
    pub hits: Vec<HitInfo>,
    pub death: Option<DeathEvent>,
    pub radio: Option<RadioInfo>,
    pub drop: Option<WeaponDropInfo>,
    pub pickup: Option<WeaponDropInfo>,
    pub grenade: Option<GrenadeSyncInfo>,
    pub dropped: Option<DroppedWeaponInfo>,
}

pub fn make_hit_index(victim_slot: u32, damage: u32, part: u32, object_type: u32) -> u32 {
    let ot = if object_type == 0 { 1 } else { object_type };
    ((damage & 0x7ff) << 21) | ((part & 63) << 11) | ((victim_slot & 0x1ff) << 2) | (ot & 3)
}

pub fn encode_user_action(slot: u16, a: &ActionOut) -> Vec<u8> {
    let mut body = Writer::new(64);
    let mut flags = 0u32;
    if let Some(st) = a.action_state {
        flags |= EV_ACTION_STATE;
        body.write_h(st.action)
            .write_c(st.value)
            .write_c(st.weapon_flag);
    }
    if let Some(p) = a.pos_rot {
        flags |= EV_POS_ROTATION;
        body.write_h(angle_to_u16(p.yaw))
            .write_h(angle_to_u16(p.pitch))
            .write_h(p.area)
            .write_h(to_half(p.z))
            .write_h(to_half(p.x))
            .write_h(to_half(p.y));
    }
    if let Some(r) = a.radio {
        flags |= EV_RADIO_CHAT;
        body.write_c(r.id).write_c(r.area);
    }
    if let Some(wpn) = a.weapon {
        if a.drop.is_none() && a.pickup.is_none() {
            flags |= EV_WEAPON_SYNC;
            body.write_d(wpn.weapon_id)
                .write_c(wpn.accessory)
                .write_c(wpn.extensions);
        }
    }
    if let Some(hp) = a.hp {
        flags |= EV_HP_SYNC;
        body.write_h(hp);
    }
    if let Some(d) = a.drop {
        flags |= EV_DROP_WEAPON;
        write_drop_info(&mut body, d);
    }
    if let Some(p) = a.pickup {
        flags |= EV_GET_WEAPON_FOR_CLIENT;
        write_drop_info(&mut body, p);
    }
    if let Some(f) = a.fire {
        flags |= EV_FIRE_DATA;
        body.write_c(f.effect)
            .write_c(f.part)
            .write_h(f.index)
            .write_d(f.weapon_id)
            .write_c(0)
            .write_c(0)
            .write_h(to_half(f.x))
            .write_h(to_half(f.y))
            .write_h(to_half(f.z));
    }
    if !a.hits.is_empty() {
        flags |= EV_HIT_DATA;
        body.write_c(a.hits.len() as u8);
        for h in &a.hits {
            body.write_t(h.start[0])
                .write_t(h.start[1])
                .write_t(h.start[2]);
            body.write_t(h.end[0]).write_t(h.end[1]).write_t(h.end[2]);
            body.write_t(h.end[0]).write_t(h.end[1]).write_t(h.end[2]);
            let ot = if h.object_type == 0 { 1 } else { h.object_type };
            body.write_h(0)
                .write_h(h.victim_slot)
                .write_d(make_hit_index(h.victim_slot as u32, h.damage, h.part, ot))
                .write_d(h.weapon_id)
                .write_c(0)
                .write_c(0);
        }
    }
    let data = body.into_bytes();
    let mut out = Writer::new(9 + data.len());
    out.write_h((9 + data.len()) as u16)
        .write_h(slot)
        .write_c(0)
        .write_d(flags)
        .write_b(&data);
    out.into_bytes()
}

fn write_drop_info(w: &mut Writer, d: WeaponDropInfo) {
    w.write_h(d.ammo)
        .write_h(d.extra)
        .write_h(d.reserve)
        .write_h(0)
        .write_h(0)
        .write_h(0)
        .write_c(d.flags)
        .write_d(d.weapon_id)
        .write_c(d.accessory)
        .write_c(d.extensions);
}

fn read_drop_info(r: &mut Reader<'_>) -> Result<WeaponDropInfo, ShortPacketError> {
    let ammo = r.read_h()?;
    let extra = r.read_h()?;
    let reserve = r.read_h()?;
    r.skip(6)?;
    let flags = r.read_c()?;
    let weapon_id = r.read_d()?;
    let accessory = r.read_c()?;
    let extensions = r.read_c()?;
    Ok(WeaponDropInfo {
        ammo,
        extra,
        reserve,
        flags,
        weapon_id,
        accessory,
        extensions,
    })
}

pub fn decode_actions(stream: &[u8]) -> Vec<ActionIn> {
    let mut out = Vec::new();
    let mut r = Reader::new(stream);
    while r.remaining() >= 5 {
        let Ok(length) = r.read_h() else { break };
        let Ok(slot) = r.read_h() else { break };
        let Ok(sub) = r.read_c() else { break };
        let len_usize = length as usize;
        let start = r.pos() - 5;
        if sub == 0xff || len_usize < 5 || start + len_usize > stream.len() {
            break;
        }
        let end = start + len_usize;
        if (sub == SUB_USER || sub == SUB_STAGE_INFO_CHARA) && len_usize >= 9 {
            let Ok(flags) = r.read_d() else { break };
            let mut a = ActionIn {
                slot,
                sub,
                flags,
                ..Default::default()
            };
            let _ = decode_events(&mut Reader::new(&stream[r.pos()..end]), flags, &mut a);
            out.push(a);
        } else if sub == SUB_GRENADE && len_usize >= 35 {
            if let Ok(g) = read_grenade(&mut Reader::new(&stream[r.pos()..end])) {
                out.push(ActionIn {
                    slot,
                    sub,
                    grenade: Some(g),
                    ..Default::default()
                });
            }
        } else if sub == SUB_DROPPED_WEAPON && len_usize >= 36 {
            if let Ok(d) = read_dropped(&mut Reader::new(&stream[r.pos()..end])) {
                out.push(ActionIn {
                    slot,
                    sub,
                    dropped: Some(d),
                    ..Default::default()
                });
            }
        }
        r.set_pos(end);
    }
    out
}

fn read_grenade(r: &mut Reader<'_>) -> Result<GrenadeSyncInfo, ShortPacketError> {
    let state = r.read_c()?;
    let owner = r.read_c()?;
    r.skip(2)?;
    let boom_info = r.read_h()?;
    let weapon_id = r.read_d()?;
    let accessory = r.read_c()?;
    let extensions = r.read_c()?;
    let px = r.read_h()?;
    let py = r.read_h()?;
    let pz = r.read_h()?;
    let vx = r.read_t()?;
    let vy = r.read_t()?;
    let vz = r.read_t()?;
    Ok(GrenadeSyncInfo {
        state,
        owner,
        weapon_id,
        accessory,
        extensions,
        pos: [from_half(px), from_half(py), from_half(pz)],
        vel: [vx, vy, vz],
        boom_info,
    })
}

fn read_dropped(r: &mut Reader<'_>) -> Result<DroppedWeaponInfo, ShortPacketError> {
    let px = r.read_h()?;
    let py = r.read_h()?;
    let pz = r.read_h()?;
    let ammo = r.read_h()?;
    let extra = r.read_h()?;
    let reserve = r.read_h()?;
    let rest = r.read_h()?;
    let flags = r.read_c()?;
    let weapon_id = r.read_d()?;
    let owner = r.read_c()?;
    Ok(DroppedWeaponInfo {
        pos: [from_half(px), from_half(py), from_half(pz)],
        ammo,
        extra,
        reserve,
        resting: rest == 1,
        flags,
        weapon_id,
        owner,
    })
}

fn read_tv(r: &mut Reader<'_>) -> Result<[f32; 3], ShortPacketError> {
    Ok([r.read_t()?, r.read_t()?, r.read_t()?])
}

fn decode_events(r: &mut Reader<'_>, flags: u32, a: &mut ActionIn) -> Result<(), ShortPacketError> {
    let has = |f: u32| (flags & f) != 0;
    if flags == (EV_HP_SYNC | EV_GET_WEAPON_FOR_HOST) || flags == EV_HP_SYNC {
        let hp = r.read_h()?;
        a.hp = Some(hp);
        if has(EV_GET_WEAPON_FOR_HOST) {
            let death_type = r.read_c()?;
            let killer_slot = r.read_c()?;
            r.skip(10)?;
            let hit_part = r.read_c()?;
            a.death = Some(DeathEvent {
                killer_slot,
                death_type,
                hit_part,
            });
        }
        return Ok(());
    }
    if has(EV_ACTION_STATE) {
        let action = r.read_h()?;
        let value = r.read_c()?;
        let weapon_flag = r.read_c()?;
        a.action_state = Some(ActionState {
            action,
            value,
            weapon_flag,
        });
    }
    if has(EV_ANIMATION) {
        r.skip(8)?;
    }
    if has(EV_POS_ROTATION) {
        let yh = r.read_h()?;
        let ph = r.read_h()?;
        let area = r.read_h()?;
        let zh = r.read_h()?;
        let xh = r.read_h()?;
        let yh2 = r.read_h()?;
        let mut pitch = u16_to_angle(ph);
        if pitch > PI {
            pitch -= 2.0 * PI;
        }
        a.pos_rot = Some(PosRot {
            x: from_half(xh),
            y: from_half(yh2),
            z: from_half(zh),
            yaw: u16_to_angle(yh),
            pitch,
            area,
        });
    }
    if has(EV_SOUND_POS_ROTATION) {
        a.sound_time = Some(r.read_t()?);
    }
    if has(EV_USE_OBJECT) {
        let n = r.read_c()? as usize;
        r.skip(n * 4)?;
    }
    if has(EV_ACTION_FOR_OBJECT_SYNC) {
        r.skip(2)?;
    }
    if has(EV_RADIO_CHAT) {
        let id = r.read_c()?;
        let area = r.read_c()?;
        a.radio = Some(RadioInfo { id, area });
    }
    if has(EV_WEAPON_SYNC) {
        let wid = r.read_d()?;
        r.skip(2)?;
        a.weapon_id = Some(wid);
    }
    if has(EV_WEAPON_RECOIL) {
        r.skip(27)?;
    }
    if has(EV_HP_SYNC) {
        a.hp = Some(r.read_h()?);
    }
    if has(EV_SUICIDE) {
        let n = r.read_c()? as usize;
        r.skip(n * 16)?;
    }
    if has(EV_MISSION_DATA) {
        return Ok(());
    }
    if has(EV_DROP_WEAPON) {
        a.drop = Some(read_drop_info(r)?);
    }
    if has(EV_GET_WEAPON_FOR_CLIENT) {
        a.pickup = Some(read_drop_info(r)?);
    }
    if has(EV_FIRE_DATA) {
        let effect = r.read_c()?;
        let part = r.read_c()?;
        let index = r.read_h()?;
        let weapon_id = r.read_d()?;
        r.skip(2)?;
        let fx = r.read_h()?;
        let fy = r.read_h()?;
        let fz = r.read_h()?;
        a.fire = Some(FireInfo {
            effect,
            part,
            index,
            weapon_id,
            x: from_half(fx),
            y: from_half(fy),
            z: from_half(fz),
        });
    }
    if has(EV_CHARA_FIRE_N_HIT_DATA) {
        return Ok(());
    }
    if has(EV_HIT_DATA) {
        let n = r.read_c()? as usize;
        a.hits = Vec::with_capacity(n);
        for _ in 0..n {
            let start = read_tv(r)?;
            let end = read_tv(r)?;
            let _ = read_tv(r)?;
            let _ = r.read_h()?;
            let obj_id = r.read_h()?;
            let idx = r.read_d()?;
            let wid = r.read_d()?;
            r.skip(2)?;
            a.hits.push(HitInfo {
                start,
                end,
                victim_slot: obj_id,
                damage: idx >> 21,
                part: (idx >> 11) & 63,
                object_type: idx & 3,
                weapon_id: wid,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitwise::bitwise_decrypt;
    use crate::cipher::udp121_decrypt_c2s;
    use crate::datagram::{
        build_game_data, build_handshake, decode_server_game_data, read_header, MatchHeader,
        RoomKey, OP_PVE, OP_REGISTER,
    };
    use serde::Deserialize;
    use std::path::PathBuf;

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct MatchVectors {
        actions: String,
        c2s_datagram: String,
        csharp_decoded_plain: String,
        csharp_trailer: String,
        s2c_datagram: String,
    }

    fn load_vectors() -> MatchVectors {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("PBLabs")
            .join("src")
            .join("net")
            .join("test")
            .join("match-vectors.json");
        let raw = std::fs::read_to_string(&p).expect("read match-vectors.json");
        serde_json::from_str(&raw).expect("parse match-vectors.json")
    }

    fn to_hex(b: &[u8]) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut s = String::with_capacity(b.len() * 2);
        for &byte in b {
            s.push(HEX[(byte >> 4) as usize] as char);
            s.push(HEX[(byte & 0xf) as usize] as char);
        }
        s
    }

    fn from_hex(s: &str) -> Vec<u8> {
        s.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn encode_actions_parity() {
        let v = load_vectors();
        let act = encode_user_action(
            3,
            &ActionOut {
                pos_rot: Some(PosRot {
                    x: 12.5,
                    y: 1.75,
                    z: -30.25,
                    yaw: 1.2,
                    pitch: -0.3,
                    area: 0,
                }),
                hp: Some(100),
                hits: vec![HitInfo {
                    start: [1.0, 2.0, 3.0],
                    end: [4.0, 5.0, 6.0],
                    victim_slot: 2,
                    damage: 33,
                    part: 14,
                    object_type: 0,
                    weapon_id: 100003001,
                }],
                ..Default::default()
            },
        );
        assert_eq!(to_hex(&act), v.actions);
    }

    #[test]
    fn c2s_datagram_parity() {
        let v = load_vectors();
        let mut seed = 1.0f64;
        let mut rnd = || -> f64 {
            seed = ((seed * 1103515245.0 + 12345.0) as i64 as u32) as f64;
            seed / 4294967296.0
        };
        let dg = build_game_data(
            MatchHeader {
                slot: 3,
                time: 5.25,
                respawn: 1,
                account_id: 42,
                ..Default::default()
            },
            &from_hex(&v.actions),
            RoomKey {
                unique_room_id: 0x00101005,
                room_seed: 0x02401004,
            },
            Some(&mut rnd),
        );
        assert_eq!(to_hex(&dg), v.c2s_datagram);

        let h = read_header(&dg).expect("read_header");
        assert_eq!(h.length as usize, dg.len());
        let region_len = (h.length as usize) - 25;
        let unrot = bitwise_decrypt(&dg[25..25 + region_len], (h.length as usize % 6) + 1);
        let blob_len = region_len - 9;
        let key1: [u8; 4] = dg[2..6].try_into().unwrap();
        let key2: [u8; 4] = dg[13..17].try_into().unwrap();
        let plain = udp121_decrypt_c2s(&unrot, blob_len, &key1, &key2).expect("decrypt c2s");
        assert_eq!(to_hex(&plain), v.csharp_decoded_plain);
        assert_eq!(to_hex(&unrot[blob_len..]), v.csharp_trailer);
    }

    #[test]
    fn s2c_datagram_parity() {
        let v = load_vectors();
        let (h, actions) =
            decode_server_game_data(&from_hex(&v.s2c_datagram)).expect("decode_server_game_data");
        assert_eq!(h.opcode, OP_PVE);
        assert_eq!(to_hex(&actions), v.actions);
        let acts = decode_actions(&actions);
        assert_eq!(acts.len(), 1);
        assert_eq!(acts[0].slot, 3);
        assert_eq!(acts[0].hp, Some(100));
        let pr = acts[0].pos_rot.expect("pos_rot");
        assert_eq!(pr.x, 12.5);
        assert_eq!(pr.y, 1.75);
        assert_eq!(pr.z, -30.25);
        assert_eq!(acts[0].hits.len(), 1);
        assert_eq!(acts[0].hits[0].victim_slot, 2);
        assert_eq!(acts[0].hits[0].damage, 33);
        assert_eq!(acts[0].hits[0].part, 14);
    }

    #[test]
    fn handshake_and_half() {
        let h = build_handshake(
            OP_REGISTER,
            1,
            7,
            RoomKey {
                unique_room_id: 0x00101005,
                room_seed: 0x02401004,
            },
            None,
        );
        assert_eq!(h.len(), 38);
        assert_eq!(u16::from_le_bytes([h[7], h[8]]), 38);
        let want_tail = "8c2e283414303c2be40507000510100004104002ff";
        assert_eq!(to_hex(&h[17..]), want_tail);

        for &x in &[0.0f32, 1.0, -1.0, 0.5, 12.5, -30.25, 100.0, 1000.5] {
            let got = from_half(to_half(x));
            assert!(
                (got - x).abs() <= x.abs() / 1024.0,
                "half mismatch for {x}: got {got}"
            );
        }
    }
}
