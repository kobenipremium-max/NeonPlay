use crate::packets::{write_u_safe, RECORD_FIELDS};
use crate::room_model::{
    Room, SlotModel, ROOM_COND_DEATH_MATCH, ROOM_COND_FREE_FOR_ALL, SLOT_STATE_EMPTY,
    SLOT_STATE_READY, SWAP_ROUNDS, TEAM_FR,
};
use pb_auth::meta_packets::equipment_data_chara;
use pb_auth::packets::utf16_len;
use pb_proto_pb::packet::Writer;
use pb_shared::{new_stat, Account, StatKind};
use rand::Rng;
use std::net::Ipv4Addr;

pub fn room_info_block(r: &mut Room) -> Vec<u8> {
    let visible = r.get_visible_players() as u8;
    let slot_count = r.get_slot_count() as u8;
    let flag = r.get_flag() as u32;

    let mut w = Writer::new(256);
    w.write_d(r.room_id as u32);
    write_u_safe(&mut w, &r.name, 46);
    w.write_c(r.map_id as u8)
        .write_c(r.rule as u8)
        .write_c(r.stage as u8)
        .write_c(r.room_type as u8)
        .write_c(r.state as u8)
        .write_c(visible)
        .write_c(slot_count)
        .write_c(r.ping as u8)
        .write_h(r.weapons_flag as u16)
        .write_d(flag)
        .write_h(0)
        .write_d(r.new_int as u32)
        .write_h(0);
    write_u_safe(&mut w, &r.leader_name, 66);
    w.write_d(r.kill_time as u32)
        .write_c(r.limit as u8)
        .write_c(r.watch_rule_flag as u8)
        .write_h(r.balance_type as u16)
        .write_b(&r.random_maps)
        .write_c(5)
        .write_b(&r.leader_addr)
        .write_c(r.kill_cam as u8)
        .write_h(0)
        .zeros(68);
    w.into_bytes()
}

pub fn create_room_ack(err_code: u32, r: Option<&mut Room>) -> Vec<u8> {
    let mut val = err_code;
    if err_code == 0 {
        if let Some(rm) = r.as_ref() {
            val = rm.room_id as u32;
        }
    }
    let mut w = Writer::new(260);
    w.write_h(3593).write_d(val);
    if err_code != 0 {
        return w.into_bytes();
    }
    if let Some(rm) = r {
        w.write_b(&room_info_block(rm));
    }
    w.into_bytes()
}

pub fn change_room_info_ack(r: &mut Room) -> Vec<u8> {
    let block = room_info_block(r);
    let mut w = Writer::new(260);
    w.write_h(3601).write_b(&block);
    if r.is_bot_mode() {
        w.write_c(r.ai_count as u8).write_c(r.ai_level as u8);
    }
    w.into_bytes()
}

pub fn room_option_info_ack(r: &Room) -> Vec<u8> {
    let mut w = Writer::new(200);
    w.write_h(3637).write_c(0);
    write_u_safe(&mut w, &r.leader_name, 66);
    w.write_d(r.kill_time as u32)
        .write_c(r.limit as u8)
        .write_c(r.watch_rule_flag as u8)
        .write_h(r.balance_type as u16)
        .write_b(&r.random_maps)
        .write_c(5)
        .write_b(&r.leader_addr)
        .write_c(r.kill_cam as u8)
        .write_h(0)
        .zeros(68);
    w.into_bytes()
}

pub fn room_info_add_ack(r: &Room) -> Vec<u8> {
    let in_battle = r.get_in_battle_time() as u16;
    let mut w = Writer::new(200);
    w.write_h(2568).write_c(0);
    write_u_safe(&mut w, &r.leader_name, 66);
    w.write_c(r.kill_time as u8)
        .write_c((r.rounds - 1) as u8)
        .write_h(in_battle)
        .write_c(r.limit as u8)
        .write_c(r.watch_rule_flag as u8)
        .write_h(r.balance_type as u16)
        .write_b(&r.random_maps)
        .write_c(5)
        .write_b(&r.leader_addr)
        .write_c(r.kill_cam as u8)
        .write_h(0)
        .zeros(68);
    w.into_bytes()
}

fn player_slot_fields(w: &mut Writer, a: &Account, s: &SlotModel, join: bool) {
    let c = &a.clan;
    let vt = if join { 0 } else { s.view_type as u8 };
    let auth_lvl = a.auth_level().max(0);
    w.write_c(a.get_rank() as u8)
        .write_d(c.id as u32)
        .write_d(a.clan_access as u32)
        .write_c(c.rank as u8)
        .write_d(c.logo)
        .write_c(a.cafe_pc as u8)
        .write_c(0)
        .write_q(a.effects)
        .write_c(c.effect as u8)
        .write_c(vt)
        .write_c(a.config.nations as u8)
        .write_c(0)
        .write_d(a.equipment.name_card_id as u32)
        .write_c(a.bonus.nick_border_color as u8)
        .write_c(auth_lvl as u8)
        .write_c(0);
    write_u_safe(w, &c.name, 34);
    w.write_c(s.id as u8);
    write_u_safe(w, &a.nickname, 66);
    w.write_c(a.nick_color as u8)
        .write_c(a.bonus.muzzle_color as u8)
        .write_c(0)
        .write_c(0xff)
        .write_c(0xff);
}

pub fn join_room_ack(err_code: u32, a: Option<&Account>, r: Option<&mut Room>) -> Vec<u8> {
    let mut w = Writer::new(3200);
    w.write_h(3586).write_h(0).write_d(err_code);
    let (Some(a), Some(r)) = (a, r) else {
        return w.into_bytes();
    };
    if err_code != 0 {
        return w.into_bytes();
    }
    w.write_c(18);
    for s in &r.slots {
        w.write_c(s.team as u8);
    }
    w.write_c(18);
    let a_is_gm = a.is_gm();
    let a_slot = a.slot_id;
    let a_pid = a.player_id;
    for s in &r.slots {
        let mut p_snap: Option<Account> = None;
        if s.player_id > 0 {
            if s.player_id == a_pid {
                p_snap = Some(a.clone());
            } else if let Some(h) = r.svc.get_account(s.player_id) {
                p_snap = Some(h.lock().clone());
            }
        }
        if p_snap.is_some() && s.stealth && !a_is_gm && s.id != a_slot {
            w.write_c(SLOT_STATE_EMPTY as u8)
                .zeros(10)
                .write_d(0xffff_ffff)
                .zeros(55)
                .write_c(s.id as u8)
                .zeros(66)
                .write_c(0)
                .write_c(0)
                .write_c(0)
                .write_c(0xff)
                .write_c(0xff);
            continue;
        }
        w.write_c(s.client_state() as u8);
        if let Some(p) = &p_snap {
            player_slot_fields(&mut w, p, s, true);
        } else {
            w.zeros(10)
                .write_d(0xffff_ffff)
                .zeros(55)
                .write_c(s.id as u8)
                .zeros(66)
                .write_c(0)
                .write_c(0)
                .write_c(0)
                .write_c(0xff)
                .write_c(0xff);
        }
    }
    w.write_c(r.kill_cam as u8)
        .write_c(0)
        .write_c(0)
        .write_c(r.get_slot_count() as u8)
        .write_c(r.leader as u8)
        .write_c(r.countdown_time_left() as u8)
        .write_c(4)
        .zeros(4);
    let raw_block = room_info_block(r);
    let mut blob = [0u8; 247];
    let n = raw_block.len().min(247);
    blob[..n].copy_from_slice(&raw_block[..n]);
    w.write_b(&blob[71..246]).write_b(&blob[0..71]);
    w.write_c(a_slot as u8);
    w.into_bytes()
}

pub fn slot_one_info_ack(a: &Account, r: &Room) -> Vec<u8> {
    let Some(s) = r.get_slot(a.slot_id) else {
        return Vec::new();
    };
    let mut w = Writer::new(160);
    w.write_h(3588)
        .write_h(0)
        .write_c(s.team as u8)
        .write_c(s.client_state() as u8);
    player_slot_fields(&mut w, a, s, false);
    w.into_bytes()
}

pub fn slot_info_ack(r: &mut Room, hide_stealth: bool) -> Vec<u8> {
    if r.get_leader().is_none() {
        let old = r.leader;
        r.set_new_leader(-1, SLOT_STATE_EMPTY, old, false);
    }
    let mut w = Writer::new(1400);
    w.write_h(3595).write_c(r.leader as u8);
    for s in &r.slots {
        let hidden = hide_stealth && s.stealth;
        let a_snap = if s.player_id > 0 && !hidden {
            r.svc.get_account(s.player_id).map(|h| h.lock().clone())
        } else {
            None
        };
        let cs = if hidden {
            SLOT_STATE_EMPTY
        } else {
            s.client_state()
        };
        w.write_h(36).write_c(cs as u8);
        let Some(a) = a_snap else {
            w.zeros(10).write_d(0xffff_ffff).zeros(22);
            continue;
        };
        let c = &a.clan;
        let cn_len = utf16_len(&c.name) * 2;
        w.write_c(a.get_rank() as u8)
            .write_d(c.id as u32)
            .write_d(a.clan_access as u32)
            .write_c(c.rank as u8)
            .write_d(c.logo)
            .write_c(a.cafe_pc as u8)
            .write_c(0)
            .write_q(a.effects)
            .write_c(c.effect as u8)
            .write_c(s.view_type as u8)
            .write_c(a.config.nations as u8)
            .write_c(0)
            .write_d(a.equipment.name_card_id as u32)
            .write_c(a.bonus.nick_border_color as u8)
            .write_c(a.country_flags as u8)
            .write_c(0)
            .write_c(cn_len as u8);
        write_u_safe(&mut w, &c.name, cn_len);
    }
    for s in &r.slots {
        w.write_c(r.validate_team(s.team, s.team) as u8);
    }
    w.into_bytes()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotChange {
    pub old_id: i32,
    pub new_id: i32,
    pub old_state: i32,
    pub new_state: i32,
}

pub fn team_balance_ack(list: &[SlotChange], leader: i32, typ: i32) -> Vec<u8> {
    let mut w = Writer::new(16 + list.len() * 4);
    w.write_h(3622)
        .write_c(typ as u8)
        .write_c(leader as u8)
        .write_c(list.len() as u8);
    for c in list {
        w.write_c(c.old_id as u8)
            .write_c(c.new_id as u8)
            .write_c(c.old_state as u8)
            .write_c(c.new_state as u8);
    }
    w.into_bytes()
}

pub fn err_ack(op: u16, err_code: u32) -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(op).write_d(err_code);
    w.into_bytes()
}

pub fn loading_start_ack() -> Vec<u8> {
    err_ack(3659, 0)
}

pub fn kick_battle_player_ack(e: u32) -> Vec<u8> {
    err_ack(3076, e)
}

pub fn change_slot_ack(e: u32) -> Vec<u8> {
    err_ack(3605, e)
}

pub fn ready_battle_ack(e: u32) -> Vec<u8> {
    let mut w = Writer::new(10);
    w.write_h(5124).write_h(0).write_c(0).write_d(e);
    w.into_bytes()
}

pub fn countdown_ack(typ: i32) -> Vec<u8> {
    let mut w = Writer::new(4);
    w.write_h(5126).write_c(typ as u8);
    w.into_bytes()
}

pub fn leave_p2p_ack(leader: i32) -> Vec<u8> {
    err_ack(5149, leader as u32)
}

pub fn ping_ack(b: &[u8]) -> Vec<u8> {
    let mut w = Writer::new(24);
    w.write_h(5147).write_b(b);
    w.into_bytes()
}

pub fn user_equipment_ack(r: &Room, s: Option<&SlotModel>) -> Vec<u8> {
    let mut w = Writer::new(120);
    w.write_h(3667).write_h(0);
    let Some(s) = s else {
        w.write_d(0x0800_0000);
        return w.into_bytes();
    };
    let Some(e) = &s.equipment else {
        w.write_d(0x0800_0000);
        return w.into_bytes();
    };
    w.write_d(0).write_q(0).write_d(0).write_c(10);
    let team = r.validate_team(s.team, s.team);
    if team == TEAM_FR {
        w.write_d(e.chara_red_id as u32);
    } else {
        w.write_d(e.chara_blue_id as u32);
    }
    for v in [
        e.part_head,
        e.part_face,
        e.part_jacket,
        e.part_pocket,
        e.part_glove,
        e.part_belt,
        e.part_holster,
        e.part_skin,
        e.beret_item,
    ] {
        w.write_d(v as u32);
    }
    w.write_c(8);
    for v in [
        e.weapon_primary,
        e.weapon_secondary,
        e.weapon_melee,
        e.weapon_explosive,
        e.weapon_special,
        0,
        0,
        0,
    ] {
        w.write_d(v as u32);
    }
    w.write_c(2)
        .write_d(e.chara_red_id as u32)
        .write_d(e.chara_blue_id as u32)
        .write_c(s.id as u8);
    w.into_bytes()
}

const WEAPON_DEFAULTS: [i32; 5] = [103004, 202022, 301012, 407001, 508002];

fn safe_weapon(id: i32, c: i32) -> i32 {
    if id != 0 && (id / 100_000) % 100 == c {
        return id;
    }
    WEAPON_DEFAULTS[(c - 1) as usize]
}

fn safe_part(id: i32, c: i32) -> i32 {
    if id != 0 && (id / 100_000) % 100 == c {
        return id;
    }
    1_000_000_000 + c * 100_000
}

fn start_game_entry(w: &mut Writer, r: &Room, s: &SlotModel) {
    let Some(e) = &s.equipment else {
        return;
    };
    let chara = if r.validate_team(s.team, s.team) == TEAM_FR {
        e.chara_red_id
    } else {
        e.chara_blue_id
    };
    w.write_d(chara as u32)
        .write_d(safe_weapon(e.weapon_primary, 1) as u32)
        .write_d(safe_weapon(e.weapon_secondary, 2) as u32)
        .write_d(safe_weapon(e.weapon_melee, 3) as u32)
        .write_d(safe_weapon(e.weapon_explosive, 4) as u32)
        .write_d(safe_weapon(e.weapon_special, 5) as u32)
        .write_d(0)
        .write_d(0)
        .write_d(0)
        .write_d(chara as u32);
    let parts = [
        e.part_head,
        e.part_face,
        e.part_jacket,
        e.part_pocket,
        e.part_glove,
        e.part_belt,
        e.part_holster,
        e.part_skin,
    ];
    for (i, v) in parts.into_iter().enumerate() {
        w.write_d(safe_part(v, 7 + i as i32) as u32);
    }
    w.write_d(0)
        .write_b(&[100, 100, 100, 100, 100, 100, 100, 100])
        .zeros(39);
}

pub fn start_game_ack(r: &Room, for_gm: bool) -> Vec<u8> {
    let mut w = Writer::new(2600);
    w.write_h(5127).write_h(0).write_c(18);
    for s in &r.slots {
        w.write_d(s.all_kills as u32);
    }
    w.write_c(18);
    for s in &r.slots {
        w.write_c(s.team as u8);
    }
    let mut ready = Vec::new();
    for s in &r.slots {
        if s.state < SLOT_STATE_READY || s.equipment.is_none() || (s.stealth && !for_gm) {
            continue;
        }
        if let Some(a) = r.svc.get_account(s.player_id) {
            if a.lock().slot_id == s.id {
                ready.push(s);
            }
        }
    }
    w.write_c(ready.len() as u8);
    for s in ready {
        w.write_c(s.id as u8);
        start_game_entry(&mut w, r, s);
    }
    w.write_c(r.map_id as u8)
        .write_c(r.rule as u8)
        .write_c(r.stage as u8)
        .write_c(r.room_type as u8)
        .write_c(0);
    w.into_bytes()
}

pub fn start_game_trans_ack(r: &Room, s: &SlotModel, a: &Account) -> Vec<u8> {
    let mut w = Writer::new(140);
    w.write_h(5128)
        .write_h(0)
        .write_d(a.player_id as u32)
        .write_c(2)
        .write_c(s.id as u8);
    start_game_entry(&mut w, r, s);
    w.into_bytes()
}

const PRESTART_TAIL: [u8; 35] = [
    0x02, 0x14, 0x03, 0x15, 0x04, 0x16, 0x05, 0x17, 0x06, 0x18, 0x07, 0x19, 0x08, 0x1a, 0x09, 0x1b,
    0x0a, 0x1c, 0x0b, 0x1d, 0x0c, 0x1e, 0x0d, 0x1f, 0x0e, 0x20, 0x0f, 0x21, 0x10, 0x22, 0x11, 0x00,
    0x12, 0x01, 0x13,
];

fn ip4_bytes(host: &str) -> [u8; 4] {
    if let Ok(ip) = host.trim().parse::<Ipv4Addr>() {
        return ip.octets();
    }
    [127, 0, 0, 1]
}

pub fn pre_start_battle_ack(
    a: Option<&Account>,
    r: Option<&Room>,
    advertise_host: &str,
    udp_type: i32,
    match_port: i32,
    is_self: bool,
) -> Vec<u8> {
    let mut w = Writer::new(80);
    w.write_h(5130);
    let (Some(a), Some(r)) = (a, r) else {
        w.write_d(0);
        return w.into_bytes();
    };
    if !r.is_preparing() {
        w.write_d(0);
        return w.into_bytes();
    }
    let host = ip4_bytes(advertise_host);
    let ut = if r.room_type == crate::room_model::ROOM_COND_TUTORIAL {
        1
    } else {
        udp_type
    };
    w.write_d(1)
        .write_d(a.slot_id as u32)
        .write_c(ut as u8)
        .write_b(&host)
        .write_b(&host)
        .write_h(match_port as u16)
        .write_d(r.unique_room_id)
        .write_d(r.seed);
    if is_self {
        w.write_b(&PRESTART_TAIL);
    }
    w.into_bytes()
}

fn dino_block(w: &mut Writer, r: &Room, dinos: &[i32], bot: bool) {
    if bot {
        w.write_b(&[0xff; 10]);
        return;
    }
    if !r.is_dino_mode("") {
        w.zeros(10);
        return;
    }
    let mut trex = r.t_rex;
    if dinos.len() == 1 || r.is_dino_mode("CC") {
        trex = 255;
    }
    w.write_c(trex as u8).write_c(10);
    let mut listed = Vec::new();
    for &i in dinos {
        if (i != r.t_rex && r.is_dino_mode("DE")) || r.is_dino_mode("CC") {
            listed.push(i);
        }
    }
    for &i in &listed {
        w.write_c(i as u8);
    }
    let mut pad = 8i32 - listed.len() as i32;
    if trex == 255 {
        pad -= 1;
    }
    for _ in 0..pad.max(0) {
        w.write_c(0xff);
    }
    w.write_c(0xff);
}

pub fn start_battle_ack(r: &Room, s: &SlotModel, dinos: &[i32]) -> Vec<u8> {
    let mut w = Writer::new(64);
    w.write_h(5132).write_h(0).write_d(0).write_c(0).write_c(0);
    dino_block(&mut w, r, dinos, false);
    w.write_c(0)
        .write_d(0)
        .write_c(2)
        .write_h(r.fr_rounds as u16)
        .write_h(r.ct_rounds as u16)
        .write_c(2)
        .write_h(r.fr_rounds as u16)
        .write_h(r.ct_rounds as u16)
        .write_d(0)
        .write_c(0)
        .write_c(s.id as u8);
    w.into_bytes()
}

fn swap_flag(r: &Room) -> i32 {
    let idx = (r.kill_time & 15) as usize;
    let swap_at = SWAP_ROUNDS.get(idx).copied().unwrap_or(1);
    if r.is_team_swap() && r.fr_rounds + r.ct_rounds == swap_at && !r.swap_round {
        3
    } else {
        0
    }
}

fn chara_list(w: &mut Writer, r: &Room) {
    for s in &r.slots {
        let fr = s.team == TEAM_FR;
        if let Some(e) = &s.equipment {
            if fr {
                if r.swap_round {
                    w.write_d(e.chara_red_id as u32);
                } else {
                    w.write_d(e.chara_blue_id as u32);
                }
            } else if r.swap_round {
                w.write_d(e.chara_blue_id as u32);
            } else {
                w.write_d(e.chara_red_id as u32);
            }
        } else if fr {
            if r.swap_round {
                w.write_d(601001);
            } else {
                w.write_d(602002);
            }
        } else if r.swap_round {
            w.write_d(602002);
        } else {
            w.write_d(601001);
        }
    }
}

pub fn round_pre_start_ack(r: &Room, dinos: &[i32]) -> Vec<u8> {
    let mut w = Writer::new(128);
    w.write_h(5151).write_d(r.get_slots_flag(false, false));
    dino_block(&mut w, r, dinos, r.is_bot_mode());
    w.write_c(swap_flag(r) as u8);
    if r.is_team_swap() {
        chara_list(&mut w, r);
    }
    w.into_bytes()
}

pub fn generator_info_ack(r: &Room) -> Vec<u8> {
    let mut w = Writer::new(64);
    w.write_h(5167)
        .write_h(r.bar1 as u16)
        .write_h(r.bar2 as u16);
    for s in &r.slots {
        w.write_h(s.damage_bar1 as u16);
    }
    w.into_bytes()
}

pub fn round_start_ack(r: &Room) -> Vec<u8> {
    let mut w = Writer::new(128);
    w.write_h(5153)
        .write_c(r.rounds as u8)
        .write_d(r.get_in_battle_time_left() as u32)
        .write_d(r.get_slots_flag(true, false))
        .write_c(swap_flag(r) as u8)
        .write_h(r.fr_rounds as u16)
        .write_h(r.ct_rounds as u16);
    chara_list(&mut w, r);
    w.into_bytes()
}

pub fn record_ack(r: &Room) -> Vec<u8> {
    let mut w = Writer::new(128);
    w.write_h(5163);
    team_stats(&mut w, r);
    w.into_bytes()
}

pub fn respawn_ack(r: &mut Room, slot_idx: i32) -> Vec<u8> {
    let room_spawns = r.spawns_count;
    r.spawns_count += 1;
    let s = &mut r.slots[slot_idx as usize];
    s.spawns_count += 1;
    let slot_spawns = s.spawns_count;
    let s_id = s.id;
    let s_team = s.team;
    let e = s.equipment.clone().unwrap_or_default();
    let team_validated = r.validate_team(s_team, s_team);

    let mut w = Writer::new(112);
    w.write_h(5138)
        .write_d(s_id as u32)
        .write_d(room_spawns as u32)
        .write_d(slot_spawns as u32);
    for v in [
        e.weapon_primary,
        e.weapon_secondary,
        e.weapon_melee,
        e.weapon_explosive,
        e.weapon_special,
    ] {
        w.write_d(v as u32);
    }
    w.write_d(0)
        .write_d(0)
        .write_d(0)
        .write_b(&[0x64, 0x64, 0x64, 0x64, 0x64, 0, 0, 0]);
    if team_validated == TEAM_FR {
        w.write_d(e.chara_red_id as u32);
    } else {
        w.write_d(e.chara_blue_id as u32);
    }
    for v in [
        e.part_head,
        e.part_face,
        e.part_jacket,
        e.part_pocket,
        e.part_glove,
        e.part_belt,
        e.part_holster,
        e.part_skin,
        e.beret_item,
        e.accessory_id,
    ] {
        w.write_d(v as u32);
    }
    w.into_bytes()
}

#[derive(Debug, Clone, Default)]
pub struct FragEntry {
    pub victim: i32,
    pub weapon_class: i32,
    pub hitspot_info: i32,
    pub kill_flag: i32,
    pub unk: i32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub assist: i32,
    pub unks: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct FragInfo {
    pub killing_type: i32,
    pub kills_count: i32,
    pub killer_idx: i32,
    pub weapon: i32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub flag: i32,
    pub unk: i32,
    pub frags: Vec<FragEntry>,
    pub score: i32,
}

fn team_stats(w: &mut Writer, r: &Room) {
    w.write_h(r.fr_kills as u16)
        .write_h(r.fr_deaths as u16)
        .write_h(r.fr_assists as u16)
        .write_h(r.ct_kills as u16)
        .write_h(r.ct_deaths as u16)
        .write_h(r.ct_assists as u16);
    for s in &r.slots {
        w.write_h(s.all_kills as u16)
            .write_h(s.all_deaths as u16)
            .write_h(s.all_assists as u16);
    }
}

pub fn death_ack(r: &Room, k: &FragInfo, ks: &SlotModel) -> Vec<u8> {
    let mut w = Writer::new(256);
    w.write_h(5136)
        .write_c(k.killing_type as u8)
        .write_c(k.kills_count as u8)
        .write_c(k.killer_idx as u8)
        .write_d(k.weapon as u32)
        .write_t(k.x)
        .write_t(k.y)
        .write_t(k.z)
        .write_c(k.flag as u8)
        .write_c(k.unk as u8);
    for f in &k.frags {
        w.write_c(f.victim as u8)
            .write_c(f.weapon_class as u8)
            .write_c(f.hitspot_info as u8)
            .write_h(f.kill_flag as u16)
            .write_c(f.unk as u8)
            .write_t(f.x)
            .write_t(f.y)
            .write_t(f.z)
            .write_c(f.assist as u8)
            .write_b(&f.unks);
    }
    team_stats(&mut w, r);
    let kol = ks.kills_on_life;
    let kl = match kol {
        2 => 1,
        3 => 2,
        n if n > 3 => 3,
        _ => 0,
    };
    w.write_c(kl).write_h(k.score as u16);
    w.into_bytes()
}

pub fn give_up_battle_ack(a: &Account, motive: i32) -> Vec<u8> {
    let def_season = new_stat(StatKind::Season);
    let def_basic = new_stat(StatKind::Basic);
    let season = if a.statistic.season.is_empty() {
        &def_season
    } else {
        &a.statistic.season
    };
    let basic = if a.statistic.basic.is_empty() {
        &def_basic
    } else {
        &a.statistic.basic
    };
    let mut w = Writer::new(48);
    w.write_h(5134)
        .write_d(a.slot_id as u32)
        .write_c(motive as u8)
        .write_q(a.exp as u64)
        .write_d(a.rank as u32)
        .write_d(a.gold as u32)
        .write_d(season.get("escapesCount").copied().unwrap_or(0) as u32)
        .write_d(basic.get("escapesCount").copied().unwrap_or(0) as u32)
        .write_d(0)
        .write_c(0);
    w.into_bytes()
}

pub fn round_end_ack(r: &mut Room, winner: i32, motive: i32) -> Vec<u8> {
    let mut w = Writer::new(16);
    w.write_h(5155)
        .write_c(winner as u8)
        .write_c(motive as u8);
    if r.is_dino_mode("DE") {
        w.write_h(r.fr_dino as u16).write_h(r.ct_dino as u16);
    } else if r.room_type != ROOM_COND_DEATH_MATCH && r.room_type != ROOM_COND_FREE_FOR_ALL {
        w.write_h(r.fr_rounds as u16).write_h(r.ct_rounds as u16);
    } else {
        w.write_h(r.fr_kills as u16).write_h(r.ct_kills as u16);
    }
    for s in &mut r.slots {
        if s.spec_gm {
            s.first_respawn = true;
        }
    }
    w.into_bytes()
}

pub fn init_bot_rank(level: i32) -> i32 {
    if (1..=10).contains(&level) {
        let lo = (level - 1) * 5;
        lo + rand::thread_rng().gen_range(0..4)
    } else {
        52
    }
}

pub fn end_battle_ack(
    a: &Account,
    r: &Room,
    winner: i32,
    slot_flag: u32,
    mission_flag: u32,
    _bot: bool,
    result: &[u8],
) -> Vec<u8> {
    let s = r.get_slot(a.slot_id);
    let mut mode = r.room_type / 4;
    if r.room_type == crate::room_model::ROOM_COND_BATTLE_ROYALE {
        mode = 11;
    }
    let mut w = Writer::new(1200);
    w.write_h(5140)
        .write_d(slot_flag)
        .write_c(winner as u8)
        .write_b(result)
        .write_d(mission_flag);
    match mode {
        2 | 3 | 4 | 5 | 7 | 8 | 12 | 13 | 15 | 16 | 17 | 18 | 19 => {
            if r.is_dino_mode("DE") {
                w.write_h(r.fr_dino as u16).write_h(r.ct_dino as u16);
            } else if r.is_dino_mode("CC") {
                w.write_h(r.fr_kills as u16).write_h(r.ct_kills as u16);
            } else {
                w.write_h(r.fr_rounds as u16).write_h(r.ct_rounds as u16);
            }
            w.write_h(0).write_h(0).zeros(36);
        }
        _ => {}
    }
    match mode {
        0 | 7 | 9 | 10 | 12 => {}
        _ => {
            w.zeros(36);
        }
    }
    w.zeros(5);
    let rw = r.slot_rewards.as_ref();
    for i in 0..5 {
        if let Some(rw) = rw {
            w.write_c(rw.slots[i] as u8);
        } else {
            w.write_c(0xff);
        }
    }
    for i in 0..5 {
        if let Some(rw) = rw {
            w.write_d(rw.items[i] as u32);
        } else {
            w.write_d(0);
        }
    }
    let lvl = if r.is_starting_match() {
        r.ingame_ai_level
    } else {
        r.ai_level
    };
    for x in &r.slots {
        let p_rank = if x.player_id > 0 {
            r.svc
                .get_account(x.player_id)
                .map(|h| h.lock().get_rank())
                .unwrap_or_else(|| init_bot_rank(lvl))
        } else {
            init_bot_rank(lvl)
        };
        w.write_c(p_rank as u8).write_h(0).write_d(1);
    }
    w.zeros(72).zeros(36);
    let c = &a.clan;
    let nick_len = utf16_len(&a.nickname) * 2;
    w.write_c(nick_len as u8);
    write_u_safe(&mut w, &a.nickname, nick_len);
    w.write_d(a.get_display_rank() as u32)
        .write_d(a.get_rank() as u32)
        .write_d(a.gold as u32)
        .write_q(a.exp as u64)
        .write_d(0)
        .write_c(0)
        .write_q(0)
        .write_c(0)
        .write_c(0)
        .write_d(a.tags as u32)
        .write_d(a.cash as u32)
        .write_d(c.id as u32)
        .write_d(a.clan_access as u32)
        .write_d(0)
        .write_d(0)
        .write_c(a.cafe_pc as u8)
        .write_c(0);
    let cname_len = utf16_len(&c.name) * 2;
    w.write_c(cname_len as u8);
    write_u_safe(&mut w, &c.name, cname_len);
    w.write_c(c.rank as u8)
        .write_c(c.unit as u8)
        .write_d(c.logo)
        .write_c(c.name_color as u8)
        .write_c(c.effect as u8);

    let def_season = new_stat(StatKind::Season);
    let def_basic = new_stat(StatKind::Basic);
    let season = if a.statistic.season.is_empty() {
        &def_season
    } else {
        &a.statistic.season
    };
    let basic = if a.statistic.basic.is_empty() {
        &def_basic
    } else {
        &a.statistic.basic
    };
    for st in [season, basic] {
        for f in RECORD_FIELDS {
            w.write_d(st.get(f).copied().unwrap_or(0) as u32);
        }
    }
    let red_slot = a
        .character
        .get_character(a.equipment.chara_red_id)
        .map(|ch| ch.slot as u8)
        .unwrap_or(0);
    let blue_slot = a
        .character
        .get_character(a.equipment.chara_blue_id)
        .map(|ch| ch.slot as u8)
        .unwrap_or(1);
    w.write_c(red_slot).write_c(blue_slot);
    w.write_b(&equipment_data_chara(
        Some(&a.inventory),
        a.equipment.dino_item,
    ))
    .write_b(&equipment_data_chara(
        Some(&a.inventory),
        a.equipment.spray_id,
    ))
    .write_b(&equipment_data_chara(
        Some(&a.inventory),
        a.equipment.name_card_id,
    ));
    w.write_d(0)
        .zeros(3)
        .write_c(a.event.last_playtime_finish as u8)
        .write_d(a.event.last_playtime_value as u32);

    let def_weapon = new_stat(StatKind::Weapon);
    let ws = if a.statistic.weapon.is_empty() {
        &def_weapon
    } else {
        &a.statistic.weapon
    };
    for (kf, df) in [
        ("assaultKills", "assaultDeaths"),
        ("smgKills", "smgDeaths"),
        ("sniperKills", "sniperDeaths"),
        ("shotgunKills", "shotgunDeaths"),
        ("machinegunKills", "machinegunDeaths"),
        ("shieldKills", "shieldDeaths"),
    ] {
        w.write_d(ws.get(kf).copied().unwrap_or(0) as u32)
            .write_d(ws.get(df).copied().unwrap_or(0) as u32)
            .zeros(24);
    }
    w.write_c(0)
        .write_c(0)
        .write_h(0)
        .write_h(0)
        .write_h(0)
        .write_c(0)
        .zeros(16)
        .write_c(0);
    if mode == 11 {
        let def_bc = new_stat(StatKind::Battlecup);
        let b = if a.statistic.battlecup.is_empty() {
            &def_bc
        } else {
            &a.statistic.battlecup
        };
        for f in [
            "matches",
            "matchWins",
            "matchLoses",
            "killsCount",
            "deathsCount",
            "headshotsCount",
            "assistsCount",
            "escapesCount",
            "matchWins",
            "averageDamage",
            "playTime",
            "matches",
        ] {
            w.write_d(b.get(f).copied().unwrap_or(0) as u32);
        }
    }
    if mode == 8 {
        let def_ace = new_stat(StatKind::Acemode);
        let b = if a.statistic.acemode.is_empty() {
            &def_ace
        } else {
            &a.statistic.acemode
        };
        for f in [
            "matches",
            "matchWins",
            "matchLoses",
            "kills",
            "deaths",
            "headshots",
            "assists",
            "escapes",
            "winstreaks",
        ] {
            w.write_d(b.get(f).copied().unwrap_or(0) as u32);
        }
    }
    let (sp, bbp) = if let Some(s) = s {
        (s.season_point as u16, s.bonus_battle_pass as u16)
    } else {
        (0, 0)
    };
    w.write_h(sp)
        .write_h(bbp)
        .zeros(21)
        .write_d(0)
        .write_h((600 + a.inventory_plus + 8) as u16);
    w.into_bytes()
}

pub fn bomb_install_ack(slot: i32, zone: i32, unk: i32, x: f32, y: f32, z: f32) -> Vec<u8> {
    let mut w = Writer::new(32);
    w.write_h(5157)
        .write_d(slot as u32)
        .write_c(zone as u8)
        .write_h(unk as u16)
        .write_t(x)
        .write_t(y)
        .write_t(z);
    w.into_bytes()
}

pub fn bomb_uninstall_ack(slot: i32) -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(5159).write_d(slot as u32);
    w.into_bytes()
}
