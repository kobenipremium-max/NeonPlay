use bytes::Bytes;
use chrono::{Datelike, Timelike};
use pb_auth::meta_packets::{chara_block, equipment_data_chara, questing_info, write_user_info_basic};
use pb_auth::packets::cs_write_u;
use pb_proto_pb::packet::Writer;
use pb_shared::{
    new_stat, now_num, Account, CharacterModel, ClanModel, DataStore, GoodsItem, ItemsModel,
    PlayerMissions, ShopStore, Stat, StatKind,
};

pub use crate::room_packets::err_ack;

pub const RECORD_FIELDS: [&str; 12] = [
    "matches",
    "matchWins",
    "matchLoses",
    "matchDraws",
    "killsCount",
    "headshotsCount",
    "deathsCount",
    "totalMatchesCount",
    "totalKillsCount",
    "escapesCount",
    "assistsCount",
    "mvpCount",
];

pub fn write_u_safe(w: &mut Writer, text: &str, count: usize) {
    if cs_write_u(w, text, count).is_err() {
        sync_u(w, text, count);
    }
}

/// Writes UTF-16LE into at most `count - 2` bytes, zero-padded to `count`.
pub fn sync_u(w: &mut Writer, text: &str, count: usize) {
    let mut out = vec![0u8; count];
    let limit = count.saturating_sub(2);
    for (i, unit) in text.encode_utf16().enumerate() {
        let off = i * 2;
        if off + 1 >= limit {
            break;
        }
        let le = unit.to_le_bytes();
        out[off] = le[0];
        out[off + 1] = le[1];
    }
    w.write_b(&out);
}

pub fn user_enter_ack(err_code: u32) -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(2331).write_d(err_code);
    w.into_bytes()
}

pub fn my_info_basic_ack(a: &Account, clan: &ClanModel) -> Vec<u8> {
    let mut w = Writer::new(200);
    w.write_h(2371);
    if write_user_info_basic(&mut w, a, clan, true).is_err() {
        // Fallback already cannot happen with valid <=32 char names, but keep framing safe.
        let mut fallback = Account::default();
        fallback.rank = a.rank;
        fallback.exp = a.exp;
        fallback.gold = a.gold;
        fallback.cash = a.cash;
        fallback.tags = a.tags;
        let _ = write_user_info_basic(&mut w, &fallback, &ClanModel::default(), true);
    }
    w.into_bytes()
}

pub fn inv_item_data_ack(a: &Account) -> Vec<u8> {
    let b = &a.bonus;
    let mut w = Writer::new(90);
    w.write_h(2395)
        .write_c(0)
        .write_c(a.nick_color as u8)
        .write_d(b.fake_rank as u32)
        .write_d(b.fake_rank as u32);
    write_u_safe(&mut w, &b.fake_nick, 66);
    w.write_h(b.crosshair_color as u16)
        .write_h(b.muzzle_color as u16)
        .write_c(b.nick_border_color as u8);
    w.into_bytes()
}

pub fn my_info_record_ack(a: &Account) -> Vec<u8> {
    let mut w = Writer::new(100);
    w.write_h(2369);
    let def_season = new_stat(StatKind::Season);
    let def_basic = new_stat(StatKind::Basic);
    let season: &Stat = if a.statistic.season.is_empty() {
        &def_season
    } else {
        &a.statistic.season
    };
    let basic: &Stat = if a.statistic.basic.is_empty() {
        &def_basic
    } else {
        &a.statistic.basic
    };
    for s in [season, basic] {
        for f in RECORD_FIELDS {
            w.write_d(s.get(f).copied().unwrap_or(0) as u32);
        }
    }
    w.into_bytes()
}

pub fn change_inventory_ack(a: &Account) -> Vec<u8> {
    let e = &a.equipment;
    let inv = Some(&a.inventory);
    let mut w = Writer::new(260);
    w.write_h(3082).write_h(0).write_c(6);
    for i in 0..6 {
        w.write_b(&equipment_data_chara(inv, e.emoticons[i]));
    }
    let mut handles = Vec::with_capacity(2);
    if let Some(red) = a.character.get_character(e.chara_red_id) {
        handles.push(red.slot);
    }
    if let Some(blue) = a.character.get_character(e.chara_blue_id) {
        handles.push(blue.slot);
    }
    w.write_c(handles.len() as u8);
    for h in handles {
        w.write_d(h as u32);
    }
    w.write_c(0)
        .write_b(&equipment_data_chara(inv, e.accessory_id))
        .write_c(0)
        .write_h(0)
        .write_h(0);
    for b in chara_block(a, e.chara_red_id) {
        w.write_b(&b);
    }
    w.write_c(3)
        .write_b(&equipment_data_chara(inv, e.dino_item))
        .write_b(&equipment_data_chara(inv, e.spray_id))
        .write_b(&equipment_data_chara(inv, e.name_card_id));
    w.into_bytes()
}

pub fn select_channel_ack(err_code: u32, server_id: i32, channel_id: i32) -> Vec<u8> {
    let mut w = Writer::new(16);
    w.write_h(2335).write_h(0).write_d(err_code);
    if err_code == 0 {
        w.write_d(server_id as u32).write_h(channel_id as u16);
    }
    w.into_bytes()
}

pub fn lobby_enter_ack(err_code: u32) -> Vec<u8> {
    let mut w = Writer::new(24);
    w.write_h(2584)
        .write_d(err_code)
        .write_c(0)
        .write_c(0)
        .write_d(0)
        .zeros(9);
    w.into_bytes()
}

pub fn lobby_leave_ack(err_code: u32) -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(2562).write_d(err_code);
    w.into_bytes()
}

pub fn saillist_ack<T: Datelike + Timelike>(flag: bool, now: &T) -> Vec<u8> {
    let c = if flag { 1u8 } else { 0u8 };
    let mut w = Writer::new(8);
    w.write_h(1030)
        .write_c(c)
        .write_d(now_num(now, "yyMMddHHmm"));
    w.into_bytes()
}

pub fn user_leave_ack() -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(2329).write_d(0).write_h(0);
    w.into_bytes()
}

pub fn logout_ack() -> Vec<u8> {
    let mut w = Writer::new(4);
    w.write_h(2308).write_h(0);
    w.into_bytes()
}

pub fn inventory_enter_ack<T: Datelike + Timelike>(now: &T) -> Vec<u8> {
    let mut w = Writer::new(12);
    w.write_h(3330)
        .write_d(0)
        .write_d(now_num(now, "yyMMddHHmm"));
    w.into_bytes()
}

pub fn inventory_leave_ack() -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(3332).write_h(0).write_d(0);
    w.into_bytes()
}

pub fn change_equip_ack() -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(6150).write_d(0).write_h(0);
    w.into_bytes()
}

pub fn room_info_enter_ack() -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(3673).write_d(0).write_c(68);
    w.into_bytes()
}

pub fn room_info_leave_ack() -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(3675).write_d(0);
    w.into_bytes()
}

pub fn room_list_ack(
    room_count: usize,
    wait_count: usize,
    room_page: i32,
    player_page: i32,
    n_r: usize,
    n_p: usize,
    rooms: &[u8],
    players: &[u8],
) -> Vec<u8> {
    let mut w = Writer::new(64 + rooms.len() + players.len());
    w.write_h(2588)
        .write_d(room_count as u32)
        .write_d(room_page as u32)
        .write_d(n_r as u32)
        .write_b(rooms)
        .write_d(wait_count as u32)
        .write_d(player_page as u32)
        .write_d(n_p as u32)
        .write_b(players);
    w.into_bytes()
}

pub fn shop_enter_ack<T: Datelike + Timelike>(now: &T) -> Vec<u8> {
    let mut w = Writer::new(12);
    w.write_h(1026)
        .write_d(0)
        .write_c(0)
        .write_d(now_num(now, "yyMMddHHmm"));
    w.into_bytes()
}

pub fn shop_leave_ack() -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(1028).write_h(0).write_d(0);
    w.into_bytes()
}

pub fn full_catalog(shop: &ShopStore, a: &Account, include_packed_goods: bool) -> Vec<Bytes> {
    shop.full_catalog(a, include_packed_goods)
}

pub fn flash_sale_list_ack(shop: Option<&ShopStore>) -> Bytes {
    match shop {
        Some(s) => s.flash_sale_list_ack(),
        None => {
            let mut w = Writer::new(8);
            w.write_h(1120).write_d(0);
            Bytes::from(w.into_bytes())
        }
    }
}

pub fn shop_tag_info_ack() -> Vec<u8> {
    let mut w = Writer::new(96);
    w.write_h(1106)
        .write_h(0)
        .write_c(7)
        .write_c(5)
        .write_h(0)
        .write_c(0)
        .write_d(0)
        .write_h(0);
    let tags = [3u8, 4, 2, 6, 1];
    for (i, &t) in tags.iter().enumerate() {
        w.write_c(t).write_q(0);
        if i + 1 < tags.len() {
            w.write_c(0);
        }
    }
    w.write_d(0)
        .write_c(0)
        .write_c(0xff)
        .write_c(0xff)
        .write_c(0xff)
        .write_c(0)
        .write_c(0xff)
        .write_c(1)
        .write_c(7)
        .write_c(2);
    w.into_bytes()
}

pub fn inventory_get_info_ack(typ: i32, a: &Account, items: &[ItemsModel]) -> Vec<u8> {
    let mut w = Writer::new(32 + items.len() * 13);
    w.write_h(3334)
        .write_h(0)
        .write_h(a.inventory.items.len() as u16)
        .write_h(items.len() as u16);
    for it in items {
        w.write_d(it.object_id as u32)
            .write_d(it.id as u32)
            .write_c(it.equip as u8)
            .write_d(it.count);
    }
    w.write_c(typ as u8);
    w.into_bytes()
}

pub fn goods_buy_ack<T: Datelike + Timelike>(
    code: i32,
    goods: &[GoodsItem],
    a: Option<&Account>,
    err_code: u32,
    now: &T,
) -> Vec<u8> {
    let mut w = Writer::new(64);
    w.write_h(1047).write_h(0);
    if code == 1 {
        let acc = a.expect("account required when code == 1");
        w.write_c(goods.len() as u8);
        for g in goods {
            w.write_d(0).write_d(g.id as u32).write_c(0);
        }
        w.write_d(0)
            .write_d(acc.gold as u32)
            .write_d(acc.cash as u32)
            .write_d(now_num(now, "yyMMddHHmm"));
        return w.into_bytes();
    }
    let (gold, cash) = match a {
        Some(acc) => (acc.gold as u32, acc.cash as u32),
        None => (0, 0),
    };
    w.write_c(1)
        .write_d(0)
        .write_d(0)
        .write_c(0)
        .write_d(0)
        .write_d(gold)
        .write_d(cash)
        .write_d(err_code);
    w.into_bytes()
}

pub fn goods_gift_ack<T: Datelike + Timelike>(
    goods: &[GoodsItem],
    a: &Account,
    now: &T,
) -> Vec<u8> {
    let mut w = Writer::new(64);
    w.write_h(1049).write_h(0).write_c(goods.len() as u8);
    for g in goods {
        w.write_d(0).write_d(g.id as u32).write_c(0);
    }
    w.write_d(a.cash as u32)
        .write_d(a.gold as u32)
        .write_d(now_num(now, "yyMMddHHmm"));
    w.into_bytes()
}

pub fn gift_auth_ack(code: u32, items: &[ItemsModel]) -> Vec<u8> {
    let mut w = Writer::new(16 + items.len() * 16);
    w.write_h(1057).write_d(code);
    if code != 1 {
        return w.into_bytes();
    }
    w.write_h(0).write_h(items.len() as u16);
    for it in items {
        w.write_d(it.object_id as u32)
            .write_d(it.id as u32)
            .write_c(it.equip as u8)
            .write_d(it.count);
    }
    w.into_bytes()
}

pub fn create_chara_ack(
    err_code: u32,
    field5: u8,
    ch: Option<&CharacterModel>,
    a: Option<&Account>,
) -> Vec<u8> {
    let mut w = Writer::new(200);
    w.write_h(6146).write_h(0).write_d(err_code);
    let (Some(ch), Some(a)) = (ch, a) else {
        return w.into_bytes();
    };
    if err_code != 0 {
        return w.into_bytes();
    }
    w.write_c(0);
    for b in chara_block(a, ch.id) {
        w.write_b(&b);
    }
    w.write_d(a.cash as u32)
        .write_d(a.gold as u32)
        .write_c(field5)
        .write_c(20)
        .write_c(ch.slot as u8)
        .write_c(1);
    w.into_bytes()
}

pub fn title_info_ack(a: &Account) -> Vec<u8> {
    let mut w = Writer::new(24);
    w.write_h(2383)
        .write_d(a.player_id as u32)
        .write_q(a.title.flags)
        .write_c(a.title.equiped1 as u8)
        .write_c(a.title.equiped2 as u8)
        .write_c(a.title.equiped3 as u8)
        .write_d(a.title.slots as u32);
    w.into_bytes()
}

pub fn medal_info_ack(a: &Account) -> Vec<u8> {
    let mut w = Writer::new(28);
    w.write_h(2363)
        .write_q(a.player_id as u64)
        .write_d(a.ribbon as u32)
        .write_d(a.ensign as u32)
        .write_d(a.medal as u32)
        .write_d(a.master_medal as u32);
    w.into_bytes()
}

pub fn quest_get_info_ack(d: Option<&DataStore>, m: &PlayerMissions) -> Vec<u8> {
    let mut w = Writer::new(96);
    w.write_h(2355)
        .write_c(m.actual_mission as u8)
        .write_b(&questing_info(d, m));
    w.into_bytes()
}
