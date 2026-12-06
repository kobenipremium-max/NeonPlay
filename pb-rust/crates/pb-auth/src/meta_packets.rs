use crate::packets::{cs_write_n16, cs_write_u, utf16_len, AuthPacketError};
use chrono::{DateTime, Timelike, Utc};
use pb_proto_pb::packet::Writer;
use pb_shared::{
    bc_kd_ratio, bc_win_ratio, convert_date, exp_up, now_num, parse_tz, point_up,
    visit_event_enabled, Account, BattlePassCard, BattlePassSeason, ClanModel, DataStore,
    EventVisitModel, ItemsModel, PlayerConfig, PlayerInventory, PlayerMissions, ShopStore,
    StatKind,
};
use tracing::warn;

pub fn equipment_data_chara(inv: Option<&PlayerInventory>, item_id: i32) -> [u8; 8] {
    let mut out = [0u8; 8];
    if let Some(it) = inv.and_then(|i| i.get_item(item_id)) {
        out[0..4].copy_from_slice(&(it.id as u32).to_le_bytes());
        out[4..8].copy_from_slice(&(it.object_id as u32).to_le_bytes());
    } else {
        out[0..4].copy_from_slice(&(item_id as u32).to_le_bytes());
    }
    out
}

pub fn equipment_data(inv: Option<&PlayerInventory>, item_id: i32) -> [u8; 8] {
    let mut out = [0u8; 8];
    if let Some(it) = inv.and_then(|i| i.get_item(item_id)) {
        out[0..4].copy_from_slice(&(it.object_id as u32).to_le_bytes());
        out[4..8].copy_from_slice(&(it.id as u32).to_le_bytes());
    } else {
        out[4..8].copy_from_slice(&(item_id as u32).to_le_bytes());
    }
    out
}

/// Builds the 89-byte mission status block.
pub fn questing_info(d: Option<&DataStore>, m: &PlayerMissions) -> Vec<u8> {
    let mut w = Writer::new(89);
    w.write_c(m.actual_mission as u8);
    for i in 0..4 {
        w.write_c(m.at(i).current_card as u8);
    }
    for i in 0..4 {
        let s = m.at(i);
        if let Some(ds) = d {
            let flags = ds.mission_card_flags(s.card_set_id, &s.progress);
            w.write_b(&flags);
        } else {
            w.zeros(20);
        }
    }
    for i in 0..4 {
        w.write_c(m.at(i).card_set_id as u8);
    }
    w.into_bytes()
}

/// Writes the 185-byte USER_INFO_BASIC block shared by 2317 (Auth) and 2371 (Game).
pub fn write_user_info_basic(
    w: &mut Writer,
    a: &Account,
    clan: &ClanModel,
    game_logo: bool,
) -> Result<(), AuthPacketError> {
    cs_write_u(w, &a.nickname, 66)?;
    let logo = if game_logo && clan.id == 0 {
        0xffff_ffff
    } else {
        clan.logo
    };
    w.write_d(a.get_display_rank() as u32)
        .write_d(a.get_rank() as u32)
        .write_d(a.gold as u32)
        .write_d(0)
        .write_q(a.exp as u64)
        .write_d(0)
        .write_c(0)
        .write_q(0)
        .write_c(0)
        .write_c(0)
        .write_d(a.tags as u32)
        .write_h(0)
        .write_d(0)
        .write_h(a.inventory_plus as u16)
        .write_d(0)
        .write_d(a.cash as u32)
        .write_d(clan.id as u32)
        .write_d(a.clan_access as u32)
        .write_d(0)
        .write_d(0)
        .write_c(a.cafe_pc as u8)
        .write_c(0);
    cs_write_u(w, &clan.name, 34)?;
    w.write_c(clan.rank as u8)
        .write_c(clan.unit as u8)
        .write_d(logo)
        .write_c(clan.name_color as u8)
        .write_c(clan.effect as u8);
    Ok(())
}

fn check_event_visit(
    a: &Account,
    ev: Option<&EventVisitModel>,
    date: u32,
    now: DateTime<Utc>,
) -> [u8; 9] {
    let mut w = Writer::new(9);
    if let Some(ev) = ev {
        let pe = &a.event;
        if visit_event_enabled(ev, now) {
            let utc = parse_tz("UTC");
            let n1 = now_num(&convert_date(&date.to_string(), utc), "yyMMdd");
            let n2 = now_num(&convert_date(&pe.last_visit_date.to_string(), utc), "yyMMdd");
            let can_check = if n2 < n1 { 1u8 } else { 2u8 };
            w.write_d(ev.id as u32)
                .write_c(pe.last_visit_check_day as u8)
                .write_c((pe.last_visit_check_day.wrapping_sub(1)) as u8)
                .write_c(can_check)
                .write_c(pe.last_visit_seq_type as u8)
                .write_c(1);
        } else {
            w.zeros(9);
        }
    } else {
        w.zeros(9);
    }
    let bytes = w.into_bytes();
    let mut out = [0u8; 9];
    out.copy_from_slice(&bytes[..9]);
    out
}

fn attendance_data(
    a: &Account,
    d: Option<&DataStore>,
    shop: Option<&ShopStore>,
    ev: Option<&EventVisitModel>,
    now: DateTime<Utc>,
) -> Vec<u8> {
    let mut w = Writer::new(468);
    if let Some(ev) = ev.filter(|e| visit_event_enabled(e, now)) {
        let next = d.and_then(|ds| ds.visit_event_by_id(ev.id + 1));
        w.write_u(&ev.title, 70);
        let (next_begin, next_end) = match next {
            Some(n) => (n.begin_date as u32, n.ended_date as u32),
            None => (0u32, 0u32),
        };
        let check_day = a.event.last_visit_check_day as u8;
        w.write_c(check_day)
            .write_c(ev.checks as u8)
            .write_d(ev.id as u32)
            .write_d(ev.begin_date as u32)
            .write_d(ev.ended_date as u32)
            .write_d(next_begin)
            .write_d(next_end)
            .write_d(0);
        for i in 0..31 {
            let Some(box_item) = ev.boxes.get(i) else {
                w.zeros(12);
                continue;
            };
            let mut rewards = Vec::with_capacity(2);
            for good_id in [box_item.reward1, box_item.reward2] {
                if good_id == 0 {
                    continue;
                }
                if let Some(sh) = shop {
                    if !sh.is_packed_good(good_id) {
                        warn!(
                            "[auth-rs] Attendance day {}: skipped good {} (not packed)",
                            i + 1,
                            good_id
                        );
                        continue;
                    }
                }
                rewards.push(good_id as u32);
            }
            let both = if box_item.is_both_reward && rewards.len() > 1 {
                1u8
            } else {
                0u8
            };
            let r0 = rewards.first().copied().unwrap_or(0);
            let r1 = rewards.get(1).copied().unwrap_or(0);
            w.write_c(both)
                .write_c(rewards.len() as u8)
                .write_h(0)
                .write_d(r0)
                .write_d(r1);
        }
    } else {
        w.zeros(468);
    }
    w.into_bytes()
}

/// Opcode 2317 (PROTOCOL_BASE_GET_USER_INFO_ACK).
pub fn get_user_info_ack(
    a: &Account,
    clan: &ClanModel,
    d: Option<&DataStore>,
    shop: Option<&ShopStore>,
    event_visit: Option<&EventVisitModel>,
    enable_blood: bool,
    now: DateTime<Utc>,
) -> Result<Vec<u8>, AuthPacketError> {
    let mut w = Writer::new(2400);
    w.write_h(2317).write_h(0).write_d(0);

    let default_basic = pb_shared::new_stat(StatKind::Basic);
    let default_season = pb_shared::new_stat(StatKind::Season);
    let default_weapon = pb_shared::new_stat(StatKind::Weapon);
    let default_bc = pb_shared::new_stat(StatKind::Battlecup);
    let default_ace = pb_shared::new_stat(StatKind::Acemode);

    let basic = if a.statistic.basic.is_empty() {
        &default_basic
    } else {
        &a.statistic.basic
    };
    let season = if a.statistic.season.is_empty() {
        &default_season
    } else {
        &a.statistic.season
    };
    let weapon = if a.statistic.weapon.is_empty() {
        &default_weapon
    } else {
        &a.statistic.weapon
    };
    let bc = if a.statistic.battlecup.is_empty() {
        &default_bc
    } else {
        &a.statistic.battlecup
    };
    let ace = if a.statistic.acemode.is_empty() {
        &default_ace
    } else {
        &a.statistic.acemode
    };

    let stat_v = |m: &pb_shared::Stat, k: &str| -> u32 { m.get(k).copied().unwrap_or(0) as u32 };

    let date = now_num(&a.last_login_date, "yyMMddHHmm");
    w.write_d(0)
        .write_d(0)
        .write_c(0)
        .zeros(127)
        .write_c(0);
    w.write_d(0)
        .write_d(1)
        .write_h(0)
        .write_d(now.hour() * 60 + now.minute())
        .write_c(0);
    w.zeros(21).zeros(152).zeros(152);

    w.write_d(stat_v(bc, "matches"))
        .write_d(bc_win_ratio(Some(bc)) as u32)
        .write_d(stat_v(bc, "matchLoses"))
        .write_d(stat_v(bc, "killsCount"))
        .write_d(stat_v(bc, "deathsCount"))
        .write_d(stat_v(bc, "headshotsCount"))
        .write_d(stat_v(bc, "assistsCount"))
        .write_d(stat_v(bc, "escapesCount"))
        .write_d(bc_kd_ratio(Some(bc)) as u32)
        .write_d(stat_v(bc, "matchWins"))
        .write_d(stat_v(bc, "averageDamage"))
        .write_d(stat_v(bc, "playTime"));

    w.write_d(stat_v(ace, "matches"))
        .write_d(stat_v(ace, "matchWins"))
        .write_d(stat_v(ace, "matchLoses"))
        .write_d(stat_v(ace, "kills"))
        .write_d(stat_v(ace, "deaths"))
        .write_d(stat_v(ace, "headshots"))
        .write_d(stat_v(ace, "assists"))
        .write_d(stat_v(ace, "escapes"))
        .write_d(stat_v(ace, "winstreaks"));

    w.zeros(5)
        .write_c(0)
        .write_h(0)
        .write_d(0)
        .zeros(8)
        .write_c(0)
        .write_c(0);

    for (k, d_key) in [
        ("assaultKills", "assaultDeaths"),
        ("smgKills", "smgDeaths"),
        ("sniperKills", "sniperDeaths"),
        ("shotgunKills", "shotgunDeaths"),
        ("machinegunKills", "machinegunDeaths"),
        ("shieldKills", "shieldDeaths"),
    ] {
        w.write_d(stat_v(weapon, k))
            .write_d(stat_v(weapon, d_key))
            .zeros(24);
    }
    w.write_c(0).write_c(0).write_c(0);

    let qn = a.quickjoins.len().min(3);
    w.write_c(qn as u8);
    for q in a.quickjoins.iter().take(qn) {
        w.write_c(q.map_id as u8)
            .write_c(q.rule as u8)
            .write_c(q.stage_options as u8)
            .write_c(q.match_type as u8);
    }
    w.zeros(33)
        .write_c(0)
        .write_d(0)
        .write_c(0)
        .write_q(0)
        .write_c(0);
    w.write_b(&questing_info(d, &a.mission));
    w.write_d(0)
        .write_d(0)
        .write_d(0)
        .write_d(0)
        .zeros(9);

    let attendance = event_visit.is_some_and(|ev| visit_event_enabled(ev, now));
    if attendance {
        w.write_c(2);
        w.zeros(468)
            .write_b(&attendance_data(a, d, shop, event_visit, now));
        w.write_c(2);
        w.zeros(9)
            .write_b(&check_event_visit(a, event_visit, date, now));
    } else {
        w.write_c(0).write_c(0);
    }
    w.write_d(0).write_d(0);

    let chars = &a.character.characters;
    let eq = &a.equipment;
    let inv = Some(&a.inventory);
    let mut red_slot = 0u8;
    let mut blue_slot = 1u8;
    if !chars.is_empty() {
        if let Some(r) = a.character.get_character(eq.chara_red_id) {
            red_slot = r.slot as u8;
        }
        if let Some(b) = a.character.get_character(eq.chara_blue_id) {
            blue_slot = b.slot as u8;
        }
    }
    w.write_c(red_slot).write_c(blue_slot);
    w.write_b(&equipment_data_chara(inv, eq.dino_item))
        .write_b(&equipment_data_chara(inv, eq.spray_id))
        .write_b(&equipment_data_chara(inv, eq.name_card_id));
    w.write_d(0).write_d(0).write_d(0).write_c(0);
    w.write_t(d.map_or(0.0, |ds| point_up(ds, a) as f32))
        .write_t(d.map_or(0.0, |ds| exp_up(ds, a) as f32));
    w.write_c(0)
        .write_c(a.nick_color as u8)
        .write_d(a.bonus.fake_rank as u32)
        .write_d(a.bonus.fake_rank as u32);
    cs_write_u(&mut w, &a.bonus.fake_nick, 66)?;
    w.write_h(a.bonus.crosshair_color as u16)
        .write_h(a.bonus.muzzle_color as u16)
        .write_c(a.bonus.nick_border_color as u8);
    for s in [season, basic] {
        w.write_d(stat_v(s, "matches"))
            .write_d(stat_v(s, "matchWins"))
            .write_d(stat_v(s, "matchLoses"))
            .write_d(stat_v(s, "matchDraws"))
            .write_d(stat_v(s, "killsCount"))
            .write_d(stat_v(s, "headshotsCount"))
            .write_d(stat_v(s, "deathsCount"))
            .write_d(stat_v(s, "totalMatchesCount"))
            .write_d(stat_v(s, "totalKillsCount"))
            .write_d(stat_v(s, "escapesCount"))
            .write_d(stat_v(s, "assistsCount"))
            .write_d(stat_v(s, "mvpCount"));
    }
    write_user_info_basic(&mut w, a, clan, false)?;
    let age = if enable_blood { a.age as u8 } else { 42 };
    w.write_c(age);
    Ok(w.into_bytes())
}

/// Opcode 2319 (PROTOCOL_BASE_GET_INVEN_INFO_ACK).
pub fn get_inven_info_ack(items: &[ItemsModel], template_count: usize) -> Vec<u8> {
    let mut w = Writer::new(64 + items.len() * 13);
    w.write_h(2319)
        .write_h(0)
        .write_d(0)
        .write_h(items.len() as u16);
    for it in items {
        w.write_d(it.object_id as u32)
            .write_d(it.id as u32)
            .write_c(it.equip as u8)
            .write_d(it.count);
    }
    w.write_h(template_count as u16)
        .write_h(items.len() as u16)
        .write_h(items.len() as u16)
        .write_h(items.len() as u16)
        .write_h(0);
    w.into_bytes()
}

/// Opcode 2321 (PROTOCOL_BASE_GET_OPTION_ACK).
pub fn get_option_ack(c: &PlayerConfig) -> Vec<u8> {
    let mut w = Writer::new(320);
    w.write_h(2321)
        .write_h(0)
        .write_d(0)
        .write_h(c.nations as u16);
    for m in [&c.macro5, &c.macro4, &c.macro3, &c.macro2, &c.macro1] {
        let mlen = utf16_len(m);
        w.write_h(mlen as u16);
        cs_write_n16(&mut w, m, mlen);
    }
    w.write_h(49)
        .write_b(&[0xda, 0x7f, 0x1b, 0x00])
        .write_b(&c.keyboard_keys);
    w.write_h(c.show_blood as u16)
        .write_c(c.crosshair as u8)
        .write_c(c.hand_position as u8)
        .write_d(c.config as u32)
        .write_d(c.audio_enable as u32)
        .write_h(0)
        .write_c(c.audio_sfx as u8)
        .write_c(c.audio_bgm as u8)
        .write_c(c.point_of_view as u8)
        .write_c(0)
        .write_c(c.sensitivity as u8)
        .write_c(c.invert_mouse as u8)
        .write_h(0)
        .write_c(c.enable_invite_msg as u8)
        .write_c(c.enable_whisper_msg as u8)
        .write_d(c.macro_flags as u32);
    w.into_bytes()
}

/// Builds the 18x8-byte equipment block of 2453 / 3082.
pub fn chara_block(a: &Account, chara: i32) -> [[u8; 8]; 18] {
    let mut blocks = [[0u8; 8]; 18];
    let e = &a.equipment;
    let inv = Some(&a.inventory);
    let pairs = [
        (0usize, e.weapon_primary),
        (1, e.weapon_secondary),
        (2, e.weapon_melee),
        (3, e.weapon_explosive),
        (4, e.weapon_special),
        (8, chara),
        (9, e.part_head),
        (10, e.part_face),
        (11, e.part_jacket),
        (12, e.part_pocket),
        (13, e.part_glove),
        (14, e.part_belt),
        (15, e.part_holster),
        (16, e.part_skin),
        (17, e.beret_item),
    ];
    for (slot, item_id) in pairs {
        blocks[slot] = equipment_data_chara(inv, item_id);
    }
    blocks
}

/// Opcode 2453 (PROTOCOL_BASE_GET_CHARA_INFO_ACK).
pub fn get_chara_info_ack(a: &Account) -> Vec<u8> {
    let mut w = Writer::new(256);
    w.write_h(2453)
        .write_h(0)
        .write_h(a.character.characters.len() as u16);
    for c in &a.character.characters {
        w.write_c(c.slot as u8)
            .write_c(20)
            .write_d(c.id as u32)
            .write_d(c.object_id as u32);
    }
    for b in chara_block(a, a.equipment.chara_red_id) {
        w.write_b(&b);
    }
    w.into_bytes()
}

/// Opcode 8451 (PROTOCOL_SEASON_CHALLENGE_SEASON_CHANGE).
pub fn season_change_ack() -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(8451).write_h(0).write_c(1);
    w.into_bytes()
}

/// Opcode 8450 (PROTOCOL_SEASON_CHALLENGE_INFO_ACK).
pub fn season_challenge_info_ack(d: Option<&DataStore>, a: Option<&Account>) -> Vec<u8> {
    let mut user = [0u8; 21];
    let mut info = [0u8; 1665];

    let (season_opt, mut cards): (Option<BattlePassSeason>, Vec<BattlePassCard>) = match d {
        Some(ds) => {
            let snap = ds.snapshot();
            (snap.active_season.clone(), snap.bp_cards.clone())
        }
        None => (None, Vec::new()),
    };

    if let (Some(acc), Some(ds), Some(s)) = (a, d, season_opt.as_ref()) {
        if !cards.is_empty() {
            let (current_lvl, _) = ds.bp_level_info(acc.battlepass.earned_points);
            let season_id = s
                .season_id
                .parse::<i32>()
                .ok()
                .filter(|&v| v != 0)
                .unwrap_or(1);
            cards.sort_by_key(|c| c.number);
            let count = cards.len().min(100);

            user[0..4].copy_from_slice(&(season_id as u32).to_le_bytes());
            user[4] = current_lvl as u8;
            user[5..9].copy_from_slice(&(acc.battlepass.earned_points as u32).to_le_bytes());
            user[9] = acc.battlepass.battlepass_normal_level.clamp(0, 255) as u8;
            user[10] = acc.battlepass.battlepass_premium_level.clamp(0, 255) as u8;
            if acc.battlepass.have_premium {
                user[11] = 1;
            }

            info[0..4].copy_from_slice(&(season_id as u32).to_le_bytes());
            info[4] = if s.season_enabled == 1 { 1 } else { 2 };
            for (i, ch) in s.name.encode_utf16().take(20).enumerate() {
                if 5 + i * 2 + 1 >= 42 {
                    break;
                }
                info[5 + i * 2..7 + i * 2].copy_from_slice(&ch.to_le_bytes());
            }
            info[47] = count as u8;
            for i in 0..count {
                let c = &cards[i];
                let off = 53 + 16 * i;
                let req = if i > 0 {
                    cards[i - 1].required_exp
                } else {
                    0
                };
                info[off..off + 4].copy_from_slice(&(req as u32).to_le_bytes());
                if s.enabled_for_free {
                    info[off + 4..off + 8].copy_from_slice(&(c.normal_card as u32).to_le_bytes());
                }
                if s.enabled_for_premium {
                    info[off + 8..off + 12]
                        .copy_from_slice(&(c.premium_card_a as u32).to_le_bytes());
                    info[off + 12..off + 16]
                        .copy_from_slice(&(c.premium_card_b as u32).to_le_bytes());
                }
            }
            info[1653..1655].copy_from_slice(&1u16.to_le_bytes());
            let start_d = s.start_date.parse::<u32>().unwrap_or(0);
            let end_d = s.end_date.parse::<u32>().unwrap_or(0);
            info[1657..1661].copy_from_slice(&start_d.to_le_bytes());
            info[1661..1665].copy_from_slice(&end_d.to_le_bytes());
        }
    }

    let mut w = Writer::new(1700);
    w.write_h(8450)
        .write_h(0)
        .write_b(&user)
        .write_b(&info);
    w.into_bytes()
}

/// Opcode 3079 (PROTOCOL_SERVER_MESSAGE_ANNOUNCE_ACK).
pub fn announce_ack(message: &str) -> Vec<u8> {
    let mlen = utf16_len(message);
    let mut w = Writer::new(64 + mlen * 2);
    w.write_h(3079).write_h(0).write_d(0).write_h(mlen as u16);
    cs_write_n16(&mut w, message, mlen);
    w.write_d(2);
    w.into_bytes()
}
