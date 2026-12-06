use crate::clan_handlers::update_clan_online_status;
use crate::db_worker::AccountHandle;
use crate::game_server::{GameManager, GameSession};
use crate::packets::{
    change_inventory_ack, create_chara_ack, goods_buy_ack, goods_gift_ack, gift_auth_ack,
    inv_item_data_ack, inventory_enter_ack, inventory_get_info_ack, inventory_leave_ack,
    my_info_basic_ack, my_info_record_ack, shop_enter_ack, shop_leave_ack,
};
use crate::progress::{buy_season_pass_ack, coupon_increase_bp_locked, handle_buy_season_pass, tz_name_for_offset};
use crate::room_handlers::stop_count_down_by_slot_locked;
use crate::room_model::{
    Room, SLOT_STATE_INVENTORY, SLOT_STATE_NORMAL, SLOT_STATE_SHOP, TEAM_FR,
};
use crate::social_handlers::{create_note, sync_player_to_friends, NoteEntry};
use crate::chat_guard::clean_chat_text;
use chrono::{Offset, TimeZone};
use deadpool_postgres::Pool;
use pb_auth::meta_packets::{chara_block, equipment_data_chara};
use pb_auth::packets::cs_write_u;
use pb_auth::{announce_ack, point_cash_ack, season_challenge_info_ack, utf16_len};
use pb_proto_pb::packet::{PacketError, Reader, Writer};
use pb_shared::{
    add_bonuses_for_effect, add_money, as_int, as_int64, check_equiped_items, config_now,
    convert_date, create_character, delete_db, equipment_columns, get_id_statics,
    get_item_category, is_maintenance_effect_item, now_num, now_num64, parse_tz, query_one_map,
    remove_bonuses, remove_character, try_create_item, update1, update_db, update_player_bonus,
    zlib_compress, Account, CharacterModel, DataStore, GoodsItem, ItemsModel, ItemsRepair,
    ShopCatalog, ShopStore, SqlParam, ITEM_CAT_CHARACTER, ITEM_CAT_COUPON, ITEM_EQUIP_DURABLE,
    ITEM_EQUIP_PERMANENT, ITEM_EQUIP_TEMPORARY, ITEM_TAG_EVENT, NO_FAKE_RANK,
};
use rand::Rng;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::warn;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CartItem {
    pub good_id: i32,
    pub buy_type: i32,
}

pub const DEFAULT_GACHA_GOODS_POOL: &[i32] = &[
    10627112, // M1887 PBIC2024 Neon
    10362306, // AUG A3 Cyberpunk Deluxe
    10354312, // AUG A3 EvosGalaxy
    10380906, // AUG A3 PBIC2023
    10407806, // P90 Neon (Limited)
    10505206, // Cheytac M200 GRS
    10554806, // Tactilite T2 PBIC2023
    10602606, // M1887 W GRS
    10633204, // Zombie Slayer PBNC2026 XVI
    20207104, // Glock 18 G.
    30149804, // FangBlade PBNC2026 XVI
    10306304, // AUG A3 E-Sport
    10503004, // Cheytac M200
];

fn rand_range_usize(max: usize) -> usize {
    if max <= 1 {
        return 0;
    }
    rand::thread_rng().gen_range(0..max)
}

fn rand_range_i32(low: i32, high_exclusive: i32) -> i32 {
    if high_exclusive <= low {
        return low;
    }
    rand::thread_rng().gen_range(low..high_exclusive)
}

pub fn read_object_id(r: &mut Reader<'_>) -> Result<i64, PacketError> {
    if r.remaining() >= 8 {
        return r.read_q();
    }
    let id = r.read_d()?;
    if r.remaining() == 1 {
        let _ = r.read_c();
    }
    Ok(i64::from(id))
}

pub fn is_activatable_equipment(item_id: i32) -> bool {
    let cls = item_id / 100_000;
    (1..=8).contains(&cls)
        || (9..=14).contains(&cls)
        || cls == 15
        || cls == 27
        || (30..=35).contains(&cls)
}

pub fn remove_inv_item_from_slice(p: &mut Account, obj_id: i64) {
    if let Some(pos) = p.inventory.items.iter().position(|it| it.object_id == obj_id) {
        p.inventory.items.remove(pos);
    }
}

pub fn utf16_arg(buf: &[u8]) -> String {
    let mut u = Vec::with_capacity(buf.len() / 2);
    let mut i = 0;
    while i + 1 < buf.len() {
        let ch = u16::from_le_bytes([buf[i], buf[i + 1]]);
        if ch == 0 {
            break;
        }
        u.push(ch);
        i += 2;
    }
    String::from_utf16_lossy(&u)
}

pub fn change_equip_err_ack(err_code: u32) -> Vec<u8> {
    let mut w = Writer::new(8);
    w.write_h(6150).write_d(err_code).write_h(0);
    w.into_bytes()
}

pub fn change_state_slot_ack(slot: i32) -> Vec<u8> {
    let mut w = Writer::new(12);
    w.write_h(6153)
        .write_h(0)
        .write_d(0)
        .write_c(20)
        .write_c(slot as u8);
    w.into_bytes()
}

pub fn plus_point_ack(total: i32, added: i32) -> Vec<u8> {
    let mut w = Writer::new(16);
    w.write_h(1077)
        .write_h(0)
        .write_c(0)
        .write_d(total as u32)
        .write_d(added as u32);
    w.into_bytes()
}

pub fn capsule_ack(indices: &[i32], coupon_id: i32) -> Vec<u8> {
    let mut w = Writer::new(32);
    w.write_h(1067).write_h(0).write_c(indices.len() as u8);
    for &idx in indices {
        w.write_c(idx as u8);
    }
    w.write_c(indices.len() as u8).write_d(coupon_id as u32);
    w.into_bytes()
}

pub fn max_upgrade_ack(err_code: u32, p: Option<&Account>, slots: i32) -> Vec<u8> {
    let mut w = Writer::new(20);
    if err_code == 0 {
        if let Some(acc) = p {
            w.write_h(3337)
                .write_h(0)
                .write_d(0)
                .write_h(0)
                .write_h(0)
                .write_h(slots as u16)
                .write_d(acc.cash as u32);
            return w.into_bytes();
        }
    }
    w.write_h(3337).write_h(0).write_d(err_code);
    w.into_bytes()
}

pub fn jackpot_ack(nick: &str, box_id: i32, index: i32) -> Vec<u8> {
    let rn = utf16_len(nick);
    let mut w = Writer::new(32 + rn * 2);
    w.write_h(1073)
        .write_h(0)
        .write_c(index as u8)
        .write_d(box_id as u32)
        .write_c(rn as u8);
    w.write_u(nick, rn * 2);
    w.into_bytes()
}

pub fn change_nick_ack(nick: &str) -> Vec<u8> {
    let rn = utf16_len(nick);
    let mut w = Writer::new(8 + rn * 2);
    w.write_h(1836).write_c(rn as u8);
    w.write_u(nick, rn * 2);
    w.into_bytes()
}

pub async fn item_auth_ack_packet<Z: chrono::TimeZone>(
    pool: Option<&Pool>,
    now: &chrono::DateTime<Z>,
    mut code: u32,
    mut item: Option<&mut ItemsModel>,
    p: &mut Account,
) -> Vec<u8> {
    if code == 1 {
        if let Some(it) = item.as_deref_mut() {
            let cls = get_id_statics(it.id, 1);
            match cls {
                17 | 18 | 20 | 37 => {
                    if it.count > 1 && it.equip == ITEM_EQUIP_DURABLE {
                        it.count -= 1;
                        if let Some(pool) = pool {
                            if let Ok(client) = pool.get().await {
                                let cnt = i64::from(it.count);
                                let _ = client
                                    .execute(
                                        "UPDATE player_items SET count=$1 WHERE object_id=$2 AND owner_id=$3",
                                        &[&cnt, &it.object_id, &p.player_id],
                                    )
                                    .await;
                            }
                        }
                        if let Some(inv_it) = p.inventory.get_item_by_object_mut(it.object_id) {
                            inv_it.count = it.count;
                        }
                    } else {
                        if let Some(pool) = pool {
                            delete_db(
                                pool,
                                "player_items",
                                "object_id",
                                &[it.object_id],
                                "owner_id",
                                SqlParam::I64(p.player_id),
                            )
                            .await;
                        }
                        remove_inv_item_from_slice(p, it.object_id);
                        it.id = 0;
                        it.count = 0;
                    }
                }
                36 => {
                    // Inventory expansion items handle deletion directly inside run_item_auth.
                }
                _ => {
                    it.equip = ITEM_EQUIP_TEMPORARY;
                    if let Some(inv_it) = p.inventory.get_item_by_object_mut(it.object_id) {
                        inv_it.equip = ITEM_EQUIP_TEMPORARY;
                    }
                }
            }
        } else {
            code = 0x8000_0000;
        }
    } else {
        code = 0x8000_0000;
    }

    let mut w = Writer::new(32);
    w.write_h(1051).write_d(code);
    let Some(it) = item else {
        return w.into_bytes();
    };
    if code != 1 {
        return w.into_bytes();
    }
    w.write_d(now_num(now, "yyMMddHHmm"))
        .write_d(it.object_id as u32);
    if it.category == ITEM_CAT_COUPON && it.id == 0 {
        w.write_d(0).write_c(1).write_d(0);
    } else {
        w.write_d(it.id as u32)
            .write_c(it.equip as u8)
            .write_d(it.count);
    }
    w.into_bytes()
}

pub async fn activate_durable_item_locked<Z: chrono::TimeZone>(
    pool: Option<&Pool>,
    now: &chrono::DateTime<Z>,
    item: &mut ItemsModel,
    p: &Account,
    check_db: bool,
) -> bool {
    if item.equip != ITEM_EQUIP_DURABLE {
        return true;
    }
    let exp_dt = now.clone() + chrono::Duration::seconds(i64::from(item.count));
    let exp = now_num(&exp_dt, "yyMMddHHmm");
    if let Some(pool) = pool {
        let ok = match pool.get().await {
            Ok(client) => {
                let cnt = i64::from(exp);
                client
                    .execute(
                        "UPDATE player_items SET count=$1, equip=$2 WHERE object_id=$3 AND owner_id=$4",
                        &[&cnt, &ITEM_EQUIP_TEMPORARY, &item.object_id, &p.player_id],
                    )
                    .await
                    .is_ok()
            }
            Err(_) => false,
        };
        if !ok && check_db {
            return false;
        }
    }
    item.equip = ITEM_EQUIP_TEMPORARY;
    item.count = exp;
    true
}

// ---- Shared inventory/money helpers ----

pub fn resolve_cart_goods_catalog<'a>(
    cat: &'a ShopCatalog,
    cart: &[CartItem],
) -> (Vec<&'a GoodsItem>, i32, i32, bool) {
    if cart.is_empty() {
        return (Vec::new(), 0, 0, false);
    }
    let mut found: HashMap<i32, bool> = HashMap::with_capacity(cart.len());
    let mut goods: Vec<&GoodsItem> = Vec::with_capacity(cart.len());
    let mut total_gold = 0i32;
    let mut total_cash = 0i32;

    let mut pass = |list: &'a [GoodsItem], found: &mut HashMap<i32, bool>| -> bool {
        for g in list {
            if g.visibility == 4 {
                continue;
            }
            for ci in cart {
                if ci.good_id != g.id || found.get(&g.id).copied().unwrap_or(false) {
                    continue;
                }
                if ci.buy_type == 2 && g.price_gold > 1 {
                    total_gold += g.price_gold;
                } else if ci.buy_type == 1 && g.price_cash > 1 {
                    total_cash += g.price_cash;
                } else if g.price_cash > 1 {
                    total_cash += g.price_cash;
                } else if g.price_gold > 1 {
                    total_gold += g.price_gold;
                } else {
                    return false;
                }
                goods.push(g);
                found.insert(g.id, true);
            }
        }
        true
    };

    if !pass(&cat.buyable, &mut found) {
        return (Vec::new(), 0, 0, false);
    }
    let found_len = found.len();
    if found_len < cart.len() && !pass(&cat.all, &mut found) {
        return (Vec::new(), 0, 0, false);
    }
    if found.len() != cart.len() {
        return (Vec::new(), 0, 0, false);
    }
    (goods, total_gold, total_cash, true)
}

pub fn resolve_cart_goods(
    shop: &ShopStore,
    cart: &[CartItem],
) -> (Vec<GoodsItem>, i32, i32, bool) {
    let snap = shop.snapshot();
    let (refs, gold, cash, ok) = resolve_cart_goods_catalog(&snap, cart);
    if !ok {
        return (Vec::new(), 0, 0, false);
    }
    (refs.into_iter().cloned().collect(), gold, cash, true)
}

pub async fn debit_or_credit_money(
    pool: Option<&Pool>,
    p: &mut Account,
    gold: i32,
    cash: i32,
    tags: i32,
) -> bool {
    if let Some(pool) = pool {
        return add_money(pool, p, gold, cash, tags).await;
    }
    if p.gold + gold < 0 || p.cash + cash < 0 || p.tags + tags < 0 {
        return false;
    }
    p.gold += gold;
    p.cash += cash;
    p.tags += tags;
    true
}

pub(crate) async fn debit_or_credit_money_handle(
    pool: Option<&Pool>,
    acc_arc: &AccountHandle,
    gold: i32,
    cash: i32,
    tags: i32,
) -> bool {
    let mut tmp = {
        let p = acc_arc.lock();
        if p.gold + gold < 0 || p.cash + cash < 0 || p.tags + tags < 0 {
            return false;
        }
        if pool.is_none() {
            drop(p);
            let mut p = acc_arc.lock();
            p.gold += gold;
            p.cash += cash;
            p.tags += tags;
            return true;
        }
        let mut t = Account::default();
        t.player_id = p.player_id;
        t.gold = p.gold;
        t.cash = p.cash;
        t.tags = p.tags;
        t
    };
    let ok = if let Some(pool) = pool {
        add_money(pool, &mut tmp, gold, cash, tags).await
    } else {
        true
    };
    if ok {
        let mut p = acc_arc.lock();
        p.gold = tmp.gold;
        p.cash = tmp.cash;
        p.tags = tmp.tags;
    }
    ok
}

pub fn create_item_model_mem<Z: chrono::TimeZone>(
    shop: Option<&ShopStore>,
    now: &chrono::DateTime<Z>,
    model: &mut ItemsModel,
    p: &mut Account,
) -> bool {
    let off_secs = now.offset().fix().local_minus_utc();
    let tz = parse_tz(tz_name_for_offset(off_secs));
    let tz_now = tz.from_utc_datetime(&now.naive_utc());

    let ex_idx = p.inventory.items.iter().position(|it| it.id == model.id);
    let Some(idx) = ex_idx else {
        let mut max_oid = 999i64;
        for cur in &p.inventory.items {
            if cur.object_id > max_oid {
                max_oid = cur.object_id;
            }
        }
        model.object_id = max_oid + 1;
        p.inventory.items.push(model.clone());
        return true;
    };

    let (ex_oid, ex_equip, ex_count) = {
        let ex = &p.inventory.items[idx];
        (ex.object_id, ex.equip, ex.count)
    };
    model.object_id = ex_oid;
    if ex_equip == ITEM_EQUIP_PERMANENT {
        model.equip = ex_equip;
        model.count = ex_count;
        return true;
    }
    if ex_equip == ITEM_EQUIP_DURABLE {
        if shop.map(|s| s.is_repairable(model.id)).unwrap_or(false) {
            model.count = 100;
        } else {
            model.count = model.count.saturating_add(ex_count);
        }
    } else if ex_equip == ITEM_EQUIP_TEMPORARY {
        let mut exact = convert_date(&ex_count.to_string(), tz);
        if exact < tz_now {
            exact = tz_now;
        }
        let next_time = if model.category == ITEM_CAT_COUPON {
            let model_dt = convert_date(&model.count.to_string(), tz);
            exact + (model_dt - tz_now)
        } else {
            exact + chrono::Duration::seconds(i64::from(model.count))
        };
        model.count = now_num(&next_time, "yyMMddHHmm");
        model.equip = ITEM_EQUIP_TEMPORARY;
    }
    p.inventory.items[idx].equip = model.equip;
    p.inventory.items[idx].count = model.count;
    true
}

pub async fn create_item_model<Z: chrono::TimeZone>(
    pool: Option<&Pool>,
    shop: Option<&ShopStore>,
    now: &chrono::DateTime<Z>,
    model: &mut ItemsModel,
    p: &mut Account,
) -> bool {
    if let Some(pool) = pool {
        let off_secs = now.offset().fix().local_minus_utc();
        let tz = parse_tz(tz_name_for_offset(off_secs));
        let tz_now = tz.from_utc_datetime(&now.naive_utc());
        return try_create_item(pool, shop, &tz_now, model, p).await;
    }
    create_item_model_mem(shop, now, model, p)
}

pub async fn create_character_with_pool<Z: chrono::TimeZone>(
    pool: Option<&Pool>,
    now: &chrono::DateTime<Z>,
    p: &mut Account,
    model: &ItemsModel,
    name: &str,
) -> Option<CharacterModel> {
    let off_secs = now.offset().fix().local_minus_utc();
    let tz = parse_tz(tz_name_for_offset(off_secs));
    let tz_now = tz.from_utc_datetime(&now.naive_utc());

    if let Some(pool) = pool {
        let mut m = ItemsModel::new(model.id, name, model.equip, model.count);
        m.object_id = model.object_id;
        return Some(create_character(Some(pool), &tz_now, p, &m).await);
    }

    let ch = CharacterModel {
        object_id: model.object_id,
        id: model.id,
        name: name.to_string(),
        slot: p.next_chara_slot(),
        create_date: now_num(now, "yyMMddHHmm"),
        play_time: 0,
    };
    p.character.characters.push(ch.clone());
    Some(ch)
}

// ---- 1055: Delete item ----

pub async fn handle_delete_item(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(obj_id) = read_object_id(r) else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() {
        return;
    }
    let pool = mgr.db_pool();

    let (player_id, item_opt) = {
        let p = acc_arc.lock();
        (p.player_id, p.inventory.get_item_by_object(obj_id).cloned())
    };
    let Some(it) = item_opt else {
        sess.send_packet(&delete_item_ack(0x8000_0000, 0));
        return;
    };

    let mut code = 1u32;
    let mut extra_pkts: Vec<Vec<u8>> = Vec::new();
    let stat1 = get_id_statics(it.id, 1);

    if stat1 == 16 {
        let (changed_bonus, before_bonuses, after_bonuses, after_free_pass) = {
            let mut p = acc_arc.lock();
            let before = (p.bonus.bonuses, p.bonus.free_pass);
            let ch = remove_bonuses(&mut p, it.id);
            (ch, before, p.bonus.bonuses, p.bonus.free_pass)
        };
        let _ = before_bonuses;
        if changed_bonus {
            if let Some(pool) = pool {
                update_player_bonus(pool, player_id, after_bonuses, after_free_pass).await;
            }
        }
        match it.id {
            1600014 => {
                let ok = if let Some(pool) = pool {
                    update1(
                        pool,
                        "player_bonus",
                        "crosshair_color",
                        SqlParam::I32(4),
                        "owner_id",
                        SqlParam::I64(player_id),
                    )
                    .await
                } else {
                    true
                };
                if ok {
                    let mut p = acc_arc.lock();
                    p.bonus.crosshair_color = 4;
                    extra_pkts.push(inv_item_data_ack(&p));
                    extra_pkts.push(my_info_basic_ack(&p, &p.clan));
                } else {
                    code = 0x8000_0000;
                }
            }
            1600009 => {
                let ok = if let Some(pool) = pool {
                    update1(
                        pool,
                        "player_bonus",
                        "fake_rank",
                        SqlParam::I32(NO_FAKE_RANK),
                        "owner_id",
                        SqlParam::I64(player_id),
                    )
                    .await
                } else {
                    true
                };
                if ok {
                    let mut p = acc_arc.lock();
                    p.bonus.fake_rank = NO_FAKE_RANK;
                    extra_pkts.push(inv_item_data_ack(&p));
                    extra_pkts.push(my_info_basic_ack(&p, &p.clan));
                } else {
                    code = 0x8000_0000;
                }
            }
            1600187 => {
                let ok = if let Some(pool) = pool {
                    update1(
                        pool,
                        "player_bonus",
                        "muzzle_color",
                        SqlParam::I32(0),
                        "owner_id",
                        SqlParam::I64(player_id),
                    )
                    .await
                } else {
                    true
                };
                if ok {
                    let mut p = acc_arc.lock();
                    p.bonus.muzzle_color = 0;
                    extra_pkts.push(inv_item_data_ack(&p));
                } else {
                    code = 0x8000_0000;
                }
            }
            1600205 => {
                let ok = if let Some(pool) = pool {
                    update1(
                        pool,
                        "player_bonus",
                        "nick_border_color",
                        SqlParam::I32(0),
                        "owner_id",
                        SqlParam::I64(player_id),
                    )
                    .await
                } else {
                    true
                };
                if ok {
                    let mut p = acc_arc.lock();
                    p.bonus.nick_border_color = 0;
                    extra_pkts.push(inv_item_data_ack(&p));
                } else {
                    code = 0x8000_0000;
                }
            }
            1600006 => {
                code = 0x8000_0000;
            }
            1600010 | 1600186 => {
                let fake_nick = { acc_arc.lock().bonus.fake_nick.clone() };
                let ok = if !fake_nick.is_empty() {
                    if let Some(pool) = pool {
                        update1(
                            pool,
                            "accounts",
                            "nickname",
                            SqlParam::Str(fake_nick.clone()),
                            "player_id",
                            SqlParam::I64(player_id),
                        )
                        .await
                            && update1(
                                pool,
                                "player_bonus",
                                "fake_nick",
                                SqlParam::Str(String::new()),
                                "owner_id",
                                SqlParam::I64(player_id),
                            )
                            .await
                    } else {
                        true
                    }
                } else {
                    false
                };
                if ok {
                    let mut p = acc_arc.lock();
                    p.nickname = fake_nick;
                    p.bonus.fake_nick.clear();
                    extra_pkts.push(inv_item_data_ack(&p));
                    extra_pkts.push(my_info_basic_ack(&p, &p.clan));
                } else {
                    code = 0x8000_0000;
                }
            }
            _ => {}
        }
        let flag = mgr.data.snapshot().coupons.get(&it.id).copied().unwrap_or(0);
        if flag > 0 {
            let updated_eff = {
                let mut p = acc_arc.lock();
                if (p.effects & flag) == flag {
                    p.effects -= flag;
                    Some(p.effects)
                } else {
                    None
                }
            };
            if let (Some(eff_val), Some(pool)) = (updated_eff, pool) {
                update1(
                    pool,
                    "accounts",
                    "coupon_effect",
                    SqlParam::Str(eff_val.to_string()),
                    "player_id",
                    SqlParam::I64(player_id),
                )
                .await;
            }
        }
    } else if get_item_category(it.id) == ITEM_CAT_CHARACTER {
        let mut tmp_acc = { acc_arc.lock().clone() };
        remove_character(pool, &mut tmp_acc, it.id).await;
        let mut p = acc_arc.lock();
        p.character = tmp_acc.character;
        p.equipment = tmp_acc.equipment;
    }

    if code == 1 {
        let (mask, eq_snap) = {
            let mut p = acc_arc.lock();
            let inv_clone = p.inventory.items.clone();
            let m = check_equiped_items(&mut p.equipment, &inv_clone, false);
            (m, p.equipment.clone())
        };
        if mask > 0 {
            if let Some(pool) = pool {
                let (cols, vals) = equipment_columns(&eq_snap, mask);
                update_db(
                    pool,
                    "player_equipments",
                    "owner_id",
                    SqlParam::I64(player_id),
                    &cols,
                    &vals,
                )
                .await;
            }
        }
        let del_ok = if let Some(pool) = pool {
            delete_db(
                pool,
                "player_items",
                "object_id",
                &[it.object_id],
                "owner_id",
                SqlParam::I64(player_id),
            )
            .await
        } else {
            true
        };
        if del_ok {
            let mut p = acc_arc.lock();
            remove_inv_item_from_slice(&mut p, it.object_id);
        } else {
            code = 0x8000_0000;
        }
    }

    for pkt in extra_pkts {
        sess.send_packet(&pkt);
    }
    if code == 1 {
        let rm_opt = {
            let p = acc_arc.lock();
            mgr.room_of(&p)
        };
        if let Some(rm) = rm_opt {
            rm.lock().update_slots_info();
        }
    }
    let out_oid = if code == 1 { obj_id as u32 } else { 0 };
    sess.send_packet(&delete_item_ack(code, out_oid));
}

pub fn delete_item_ack(code: u32, out_oid: u32) -> Vec<u8> {
    let mut w = Writer::new(12);
    w.write_h(1059).write_d(code).write_d(out_oid);
    w.into_bytes()
}

// ---- 1050: Single equip / emoticon / fallback to 1047 ----

pub async fn handle_equip_item(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(obj_id) = read_object_id(r) else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() {
        return;
    }
    let now = config_now(Some(&mgr.cfg));
    let pool = mgr.db_pool();

    let (item_opt, p_snap) = {
        let p = acc_arc.lock();
        (p.inventory.get_item_by_object(obj_id).cloned(), p.clone())
    };
    let Some(mut it) = item_opt else {
        sess.send_packet(&change_equip_err_ack(0x8000_0000));
        return;
    };

    let k = get_id_statics(it.id, 1);
    if k == 41 {
        let was_durable = it.equip == ITEM_EQUIP_DURABLE;
        let ok = activate_durable_item_locked(pool, &now, &mut it, &p_snap, true).await;
        let mut pkts = Vec::new();
        if ok && was_durable {
            let mut acc_tmp = acc_arc.lock().clone();
            if let Some(inv_it) = acc_tmp.inventory.get_item_by_object_mut(it.object_id) {
                *inv_it = it.clone();
            }
            let auth_pkt = item_auth_ack_packet(pool, &now, 1, Some(&mut it), &mut acc_tmp).await;
            {
                let mut p = acc_arc.lock();
                p.inventory = acc_tmp.inventory;
            }
            pkts.push(auth_pkt);
        } else if ok {
            let mut p = acc_arc.lock();
            if let Some(inv_it) = p.inventory.get_item_by_object_mut(it.object_id) {
                *inv_it = it.clone();
            }
        }
        if ok {
            let mut update_slot: Option<(usize, i32, i64)> = None;
            {
                let mut p = acc_arc.lock();
                let mut slot_idx = None;
                let mut already = false;
                for (i, &cur) in p.equipment.emoticons.iter().enumerate() {
                    if cur == it.id {
                        already = true;
                        break;
                    }
                    if cur == 0 && slot_idx.is_none() {
                        slot_idx = Some(i);
                    }
                }
                if !already {
                    let sidx = slot_idx.unwrap_or(0);
                    p.equipment.emoticons[sidx] = it.id;
                    update_slot = Some((sidx, it.id, p.player_id));
                }
            }
            if let (Some((sidx, item_id, pid)), Some(pool)) = (update_slot, pool) {
                let col = match sidx {
                    0 => "emoticon_0",
                    1 => "emoticon_1",
                    2 => "emoticon_2",
                    3 => "emoticon_3",
                    4 => "emoticon_4",
                    _ => "emoticon_5",
                };
                update1(
                    pool,
                    "player_equipments",
                    col,
                    SqlParam::I32(item_id),
                    "owner_id",
                    SqlParam::I64(pid),
                )
                .await;
            }
            let p = acc_arc.lock();
            pkts.push(change_inventory_ack(&p));
        }
        for pkt in pkts {
            sess.send_packet(&pkt);
        }
        sess.send_packet(&change_equip_err_ack(if ok { 0 } else { 0x8000_0000 }));
        return;
    }

    if !is_activatable_equipment(it.id) {
        run_item_auth(mgr, sess, obj_id).await;
        return;
    }

    let was_durable = it.equip == ITEM_EQUIP_DURABLE;
    let ok = activate_durable_item_locked(pool, &now, &mut it, &p_snap, true).await;
    let mut pkts = Vec::new();
    if ok {
        let mut acc_tmp = acc_arc.lock().clone();
        if let Some(inv_it) = acc_tmp.inventory.get_item_by_object_mut(it.object_id) {
            *inv_it = it.clone();
        }
        if was_durable {
            let auth_pkt = item_auth_ack_packet(pool, &now, 1, Some(&mut it), &mut acc_tmp).await;
            pkts.push(auth_pkt);
            if k == 6 {
                if let Some(ch) = acc_tmp.character.get_character(it.id) {
                    pkts.push(change_state_slot_ack(ch.slot));
                }
            }
        }
        let (eq_snap, slot_id, rm_opt) = {
            let mut p = acc_arc.lock();
            p.inventory = acc_tmp.inventory;
            (p.equipment.clone(), p.slot_id, mgr.room_of(&p))
        };
        if let Some(rm) = rm_opt {
            let mut g = rm.lock();
            if let Some(s) = g.get_slot_mut(slot_id) {
                s.equipment = Some(eq_snap);
            }
            g.update_slots_info();
        }
    }
    for pkt in pkts {
        sess.send_packet(&pkt);
    }
    sess.send_packet(&change_equip_err_ack(if ok { 0 } else { 0x8000_0000 }));
}

// ---- 1047: Item auth / activation ----

pub async fn handle_item_auth(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(obj_id) = read_object_id(r) else {
        return;
    };
    run_item_auth(mgr, sess, obj_id).await;
}

pub async fn run_item_auth(mgr: &GameManager, sess: &Arc<GameSession>, obj_id: i64) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() {
        return;
    }
    let now = config_now(Some(&mgr.cfg));
    let pool = mgr.db_pool();

    let mut acc = acc_arc.lock().clone();
    let (pre_pkts, ack_pkt, jackpot_pkts, updated_acc) =
        run_item_auth_on_account(mgr, pool, &now, &mut acc, obj_id).await;
    {
        let mut p = acc_arc.lock();
        p.gold = updated_acc.gold;
        p.cash = updated_acc.cash;
        p.tags = updated_acc.tags;
        p.effects = updated_acc.effects;
        p.inventory_plus = updated_acc.inventory_plus;
        p.bonus = updated_acc.bonus;
        p.inventory = updated_acc.inventory;
        p.statistic = updated_acc.statistic;
        p.battlepass = updated_acc.battlepass;
    }
    for jp in jackpot_pkts {
        mgr.broadcast_all(&jp);
    }
    for pkt in pre_pkts {
        sess.send_packet(&pkt);
    }
    sess.send_packet(&ack_pkt);
}

pub async fn run_item_auth_on_account<Z: chrono::TimeZone>(
    mgr: &GameManager,
    pool: Option<&Pool>,
    now: &chrono::DateTime<Z>,
    p: &mut Account,
    obj_id: i64,
) -> (Vec<Vec<u8>>, Vec<u8>, Vec<Vec<u8>>, Account) {
    let Some(mut it) = p.inventory.get_item_by_object(obj_id).cloned() else {
        let ack = item_auth_ack_packet(pool, now, 0x8000_0000, None, p).await;
        return (Vec::new(), ack, Vec::new(), p.clone());
    };
    if it.category == ITEM_CAT_COUPON && p.inventory.items.len() >= 1500 {
        let ack = item_auth_ack_packet(pool, now, 0x8000_1029, None, p).await;
        return (Vec::new(), ack, Vec::new(), p.clone());
    }

    let mut pre_pkts: Vec<Vec<u8>> = Vec::new();
    let mut jackpot_pkts: Vec<Vec<u8>> = Vec::new();
    let mut err_code: u32 = 1;
    let id = it.id;
    let data_snap = mgr.data.snapshot();

    if id == 1800049 {
        let hs = p.statistic.season.get("headshotsCount").copied().unwrap_or(0);
        let tk = p.statistic.season.get("totalKillsCount").copied().unwrap_or(0);
        let ok = if let Some(pool) = pool {
            update_db(
                pool,
                "player_stat_seasons",
                "owner_id",
                SqlParam::I64(p.player_id),
                &["kills_count", "deaths_count", "headshots_count", "total_kills"],
                &[
                    SqlParam::I32(0),
                    SqlParam::I32(0),
                    SqlParam::I32(hs),
                    SqlParam::I32(tk),
                ],
            )
            .await
        } else {
            true
        };
        if ok {
            p.statistic.season.insert("killsCount".to_string(), 0);
            p.statistic.season.insert("deathsCount".to_string(), 0);
            pre_pkts.push(my_info_record_ack(p));
        } else {
            err_code = 0x8000_0000;
        }
    } else if id == 1800048 {
        let tm = p.statistic.season.get("totalMatchesCount").copied().unwrap_or(0);
        let ok = if let Some(pool) = pool {
            update_db(
                pool,
                "player_stat_seasons",
                "owner_id",
                SqlParam::I64(p.player_id),
                &["matches", "match_wins", "match_loses", "match_draws", "total_matches"],
                &[
                    SqlParam::I32(0),
                    SqlParam::I32(0),
                    SqlParam::I32(0),
                    SqlParam::I32(0),
                    SqlParam::I32(tm),
                ],
            )
            .await
        } else {
            true
        };
        if ok {
            p.statistic.season.insert("matches".to_string(), 0);
            p.statistic.season.insert("matchWins".to_string(), 0);
            p.statistic.season.insert("matchLoses".to_string(), 0);
            p.statistic.season.insert("matchDraws".to_string(), 0);
            pre_pkts.push(my_info_record_ack(p));
        } else {
            err_code = 0x8000_0000;
        }
    } else if id == 1800050 {
        let ok = if let Some(pool) = pool {
            update1(
                pool,
                "player_stat_seasons",
                "escapes_count",
                SqlParam::I32(0),
                "owner_id",
                SqlParam::I64(p.player_id),
            )
            .await
        } else {
            true
        };
        if ok {
            p.statistic.season.insert("escapesCount".to_string(), 0);
            pre_pkts.push(my_info_record_ack(p));
        } else {
            err_code = 0x8000_0000;
        }
    } else if id == 1800053 || id == 1800055 || id == 1800056 {
        err_code = apply_clan_item_locked(pool, p, id, &mut pre_pkts).await;
    } else if (1800114..=1800118).contains(&id) {
        const AMTS: [i32; 5] = [500, 1000, 5000, 10_000, 30_000];
        let amt = AMTS[(id - 1800114) as usize];
        if debit_or_credit_money(pool, p, amt, 0, 0).await {
            pre_pkts.push(plus_point_ack(amt, p.gold));
        } else {
            err_code = 0x8000_0000;
        }
    } else if id == 1801145 {
        const TAG_OPTS: [i32; 9] = [1, 2, 3, 4, 5, 10, 15, 25, 30];
        let rr = rand_range_usize(TAG_OPTS.len());
        if debit_or_credit_money(pool, p, 0, 0, TAG_OPTS[rr]).await {
            pre_pkts.push(point_cash_ack(0, p.cash, p.gold, p.tags));
            pre_pkts.push(capsule_ack(&[rr as i32], 1801145));
        } else {
            err_code = 0x8000_0000;
        }
    } else if it.category == ITEM_CAT_COUPON && data_snap.random_boxes.contains_key(&id) {
        err_code = open_random_box_locked(
            mgr,
            pool,
            now,
            p,
            id,
            &mut pre_pkts,
            &mut jackpot_pkts,
        )
        .await;
    } else {
        let k = get_id_statics(id, 1);
        let sub = get_id_statics(id, 2);
        let num = get_id_statics(id, 3);
        let coupon_flag = data_snap.coupons.get(&id).copied().unwrap_or(0);

        if is_activatable_equipment(id) {
            if it.equip == ITEM_EQUIP_DURABLE {
                activate_durable_item_locked(pool, now, &mut it, p, false).await;
                if let Some(inv_it) = p.inventory.get_item_by_object_mut(it.object_id) {
                    *inv_it = it.clone();
                }
                if k == 6 {
                    if let Some(ch) = p.character.get_character(it.id) {
                        pre_pkts.push(change_state_slot_ack(ch.slot));
                    }
                }
            } else {
                err_code = 0x8000_0000;
            }
        } else if k == 16 && (is_maintenance_effect_item(id) || coupon_flag > 0) {
            let (before_b, before_fp) = (p.bonus.bonuses, p.bonus.free_pass);
            if it.equip == ITEM_EQUIP_DURABLE {
                activate_durable_item_locked(pool, now, &mut it, p, false).await;
                if let Some(inv_it) = p.inventory.get_item_by_object_mut(it.object_id) {
                    *inv_it = it.clone();
                }
            }
            add_bonuses_for_effect(p, id);
            if p.bonus.bonuses != before_b || p.bonus.free_pass != before_fp {
                if let Some(pool) = pool {
                    update_player_bonus(pool, p.player_id, p.bonus.bonuses, p.bonus.free_pass).await;
                }
            }
            if coupon_flag > 0 && (p.effects & coupon_flag) != coupon_flag {
                p.effects |= coupon_flag;
                if let Some(pool) = pool {
                    update1(
                        pool,
                        "accounts",
                        "coupon_effect",
                        SqlParam::Str(p.effects.to_string()),
                        "player_id",
                        SqlParam::I64(p.player_id),
                    )
                    .await;
                }
            }
            pre_pkts.push(inventory_get_info_ack(1, p, &[it.clone()]));
            err_code = 1;
        } else if k == 17 {
            err_code = apply_buff_coupon_locked(mgr, pool, now, p, &it, &mut pre_pkts).await;
        } else if k == 20 {
            let gold = num * 100 + sub * 100_000;
            if debit_or_credit_money(pool, p, gold, 0, 0).await {
                pre_pkts.push(plus_point_ack(gold, p.gold));
            } else {
                err_code = 0x8000_0000;
            }
        } else if k == 37 {
            let exp = num * 10 + sub * 100_000;
            if !coupon_increase_bp_locked(mgr, p, exp).await {
                err_code = 0x8000_0000;
            }
        } else if k == 36 {
            let slots = if id == 3601005 { 50 } else { 0 };
            let updated_db = if slots <= 0 || p.inventory_plus + slots > 400 {
                false
            } else if let Some(pool) = pool {
                update1(
                    pool,
                    "accounts",
                    "inventory_plus",
                    SqlParam::I32(p.inventory_plus + slots),
                    "player_id",
                    SqlParam::I64(p.player_id),
                )
                .await
            } else {
                true
            };
            if !updated_db {
                err_code = 0x8000_0000;
            } else {
                let deleted_db = if let Some(pool) = pool {
                    delete_db(
                        pool,
                        "player_items",
                        "object_id",
                        &[it.object_id],
                        "owner_id",
                        SqlParam::I64(p.player_id),
                    )
                    .await
                } else {
                    true
                };
                if !deleted_db {
                    if let Some(pool) = pool {
                        update1(
                            pool,
                            "accounts",
                            "inventory_plus",
                            SqlParam::I32(p.inventory_plus),
                            "player_id",
                            SqlParam::I64(p.player_id),
                        )
                        .await;
                    }
                    err_code = 0x8000_0000;
                } else {
                    p.inventory_plus += slots;
                    remove_inv_item_from_slice(p, it.object_id);
                    it.id = 0;
                    it.count = 0;
                    pre_pkts.push(max_upgrade_ack(0, Some(p), slots));
                    pre_pkts.push(announce_ack(&format!(
                        "Capacidade do inventário ampliada em {} espaços.",
                        slots
                    )));
                }
            }
        } else if k == 18 && id != 1800047 && id != 1800051 && id != 1800052 && id != 1800085 {
            err_code = open_default_gacha_box_locked(mgr, pool, now, p, id, &mut pre_pkts).await;
        } else {
            err_code = 0x8000_0000;
        }
    }

    let ack_pkt = item_auth_ack_packet(pool, now, err_code, Some(&mut it), p).await;
    if it.id > 0 {
        if let Some(inv_it) = p.inventory.get_item_by_object_mut(it.object_id) {
            *inv_it = it;
        }
    }
    (pre_pkts, ack_pkt, jackpot_pkts, p.clone())
}

async fn apply_clan_item_locked(
    pool: Option<&Pool>,
    p: &Account,
    id: i32,
    pre_pkts: &mut Vec<Vec<u8>>,
) -> u32 {
    if p.clan_id <= 0 {
        return 0x8000_1056;
    }
    let Some(pool) = pool else {
        return 0x8000_1056;
    };
    let Ok(Some(cl)) = query_one_map(
        pool,
        "SELECT id, owner_id, max_players, point FROM system_clan WHERE id=$1",
        &[&p.clan_id],
    )
    .await
    else {
        return 0x8000_1056;
    };
    let is_owner = as_int64(cl.get("owner_id")) == p.player_id;
    match id {
        1800053 => {
            if !is_owner {
                return 0x8000_0000;
            }
            let Ok(client) = pool.get().await else {
                return 0x8000_0000;
            };
            if client
                .execute(
                    "UPDATE system_clan SET matches=0, match_wins=0, match_loses=0 WHERE id=$1",
                    &[&p.clan_id],
                )
                .await
                .is_err()
            {
                return 0x8000_0000;
            }
            let mut w = Writer::new(4);
            w.write_h(909);
            pre_pkts.push(w.into_bytes());
            1
        }
        1800055 => {
            if !is_owner {
                return 0x8000_1056;
            }
            let max_p = as_int(cl.get("max_players"));
            if max_p + 50 > 250
                || !update1(
                    pool,
                    "system_clan",
                    "max_players",
                    SqlParam::I32(max_p + 50),
                    "id",
                    SqlParam::I32(p.clan_id),
                )
                .await
            {
                return 0x8000_1056;
            }
            let mut w = Writer::new(8);
            w.write_h(873).write_d(0).write_c((max_p + 50) as u8);
            pre_pkts.push(w.into_bytes());
            1
        }
        _ => {
            // 1800056
            if as_int(cl.get("point")) == 1000
                || !update1(
                    pool,
                    "system_clan",
                    "point",
                    SqlParam::I32(1000),
                    "id",
                    SqlParam::I32(p.clan_id),
                )
                .await
            {
                return 0x8000_1056;
            }
            let mut w = Writer::new(4);
            w.write_h(910);
            pre_pkts.push(w.into_bytes());
            1
        }
    }
}

async fn apply_buff_coupon_locked<Z: chrono::TimeZone>(
    mgr: &GameManager,
    pool: Option<&Pool>,
    now: &chrono::DateTime<Z>,
    p: &mut Account,
    item: &ItemsModel,
    pre_pkts: &mut Vec<Vec<u8>>,
) -> u32 {
    let eff = 1_600_000 + get_id_statics(item.id, 3);
    let days = get_id_statics(item.id, 2);
    let marker_idx = p.inventory.items.iter().position(|x| {
        x.id == eff && x.equip == ITEM_EQUIP_TEMPORARY && x.object_id != item.object_id
    });
    let flag = mgr.data.snapshot().coupons.get(&eff).copied().unwrap_or(0);
    if flag > 0 && (p.effects & flag) == flag && marker_idx.is_none() {
        return 0x8000_0000;
    }
    if let Some(midx) = marker_idx {
        let off_secs = now.offset().fix().local_minus_utc();
        let tz = parse_tz(tz_name_for_offset(off_secs));
        let marker_count = p.inventory.items[midx].count;
        let marker_oid = p.inventory.items[midx].object_id;
        let base = convert_date(&marker_count.to_string(), tz);
        let new_count = now_num(
            &(base + chrono::Duration::days(i64::from(days))),
            "yyMMddHHmm",
        );
        p.inventory.items[midx].count = new_count;
        if let Some(pool) = pool {
            if let Ok(client) = pool.get().await {
                let cnt = i64::from(new_count);
                let _ = client
                    .execute(
                        "UPDATE player_items SET count=$1 WHERE object_id=$2 AND owner_id=$3",
                        &[&cnt, &marker_oid, &p.player_id],
                    )
                    .await;
            }
        }
        let updated = p.inventory.items[midx].clone();
        pre_pkts.push(inventory_get_info_ack(1, p, &[updated]));
    } else {
        let (before_b, before_fp) = (p.bonus.bonuses, p.bonus.free_pass);
        add_bonuses_for_effect(p, eff);
        if flag > 0 && (p.effects & flag) != flag {
            p.effects |= flag;
            if let Some(pool) = pool {
                update1(
                    pool,
                    "accounts",
                    "coupon_effect",
                    SqlParam::Str(p.effects.to_string()),
                    "player_id",
                    SqlParam::I64(p.player_id),
                )
                .await;
            }
        }
        if p.bonus.bonuses != before_b || p.bonus.free_pass != before_fp {
            if let Some(pool) = pool {
                update_player_bonus(pool, p.player_id, p.bonus.bonuses, p.bonus.free_pass).await;
            }
        }
        let exp_dt = now.clone() + chrono::Duration::days(i64::from(days));
        let mut model = ItemsModel::new(
            eff,
            format!("{} [Active]", item.name),
            ITEM_EQUIP_TEMPORARY,
            now_num(&exp_dt, "yyMMddHHmm"),
        );
        if create_item_model(pool, Some(&mgr.shop), now, &mut model, p).await {
            pre_pkts.push(inventory_get_info_ack(0, p, &[model]));
        }
    }
    1
}

// ---- 1052: Inventory Use Item (13 cosmetic/consumable effects) ----

pub async fn handle_use_item(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(obj_id32) = r.read_signed_d() else {
        return;
    };
    let Ok(arg_len) = r.read_c() else {
        return;
    };
    let Ok(buf) = r.read_b(usize::from(arg_len)) else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() {
        return;
    }
    let obj_id = i64::from(obj_id32);
    let now = config_now(Some(&mgr.cfg));
    let pool = mgr.db_pool();

    let it_opt = {
        let p = acc_arc.lock();
        p.inventory.get_item_by_object(obj_id).cloned()
    };
    let eff = it_opt
        .as_ref()
        .map(|it| 1_600_000 + get_id_statics(it.id, 3))
        .unwrap_or(0);
    let mut is_cosmetic = it_opt.as_ref().map_or(false, |it| {
        it.id > 1_700_000
            || (get_id_statics(it.id, 1) == 16
                && matches!(
                    eff,
                    1600187 | 1600009 | 1600205 | 1600006 | 1600010 | 1600014
                ))
    });
    if !matches!(
        eff,
        1600005
            | 1600006
            | 1600009
            | 1600010
            | 1600014
            | 1600047
            | 1600051
            | 1600052
            | 1600085
            | 1600187
            | 1600193
            | 1600205
            | 1600186
    ) {
        is_cosmetic = false;
    }
    let Some(mut it) = it_opt else {
        run_item_auth(mgr, sess, obj_id).await;
        return;
    };
    if !is_cosmetic {
        run_item_auth(mgr, sess, obj_id).await;
        return;
    }

    let exp = now_num(
        &(now + chrono::Duration::days(i64::from(get_id_statics(it.id, 2)))),
        "yyMMddHHmm",
    );
    let u32_val = if buf.len() >= 4 {
        u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]])
    } else {
        0
    };
    let arg = if eff != 1600005 && eff != 1600052 && eff != 1600187 {
        buf.first().map(|&b| i32::from(b)).unwrap_or(0)
    } else {
        u32_val as i32
    };
    let name = utf16_arg(&buf);

    let mut pre_pkts: Vec<Vec<u8>> = Vec::new();
    let mut room_pkts: Vec<Vec<u8>> = Vec::new();
    let mut clan_broadcast_id = 0i32;
    let mut clan_broadcast_pkts: Vec<Vec<u8>> = Vec::new();
    let mut clan_mark_update: Option<u32> = None;
    let mut clan_name_update: Option<String> = None;
    let mut clan_name_color_update: Option<i32> = None;
    let mut clan_effect_update: Option<i32> = None;
    let mut notify_clan_change = false;
    let mut notify_friends = false;
    let mut code = 1u32;

    let mut acc = acc_arc.lock().clone();

    async fn grant_marker<Z: chrono::TimeZone>(
        mgr: &GameManager,
        pool: Option<&Pool>,
        now: &chrono::DateTime<Z>,
        eff: i32,
        exp: u32,
        label: &str,
        acc: &mut Account,
        pre_pkts: &mut Vec<Vec<u8>>,
    ) {
        let mut m = ItemsModel::new(eff, format!("{label} [Active]"), ITEM_EQUIP_TEMPORARY, exp);
        if create_item_model(pool, Some(&mgr.shop), now, &mut m, acc).await {
            pre_pkts.push(inventory_get_info_ack(0, acc, &[m]));
        }
    }

    match eff {
        1600006 => {
            let ok = if let Some(pool) = pool {
                update1(
                    pool,
                    "accounts",
                    "nick_color",
                    SqlParam::I32(arg),
                    "player_id",
                    SqlParam::I64(acc.player_id),
                )
                .await
            } else {
                true
            };
            if ok {
                acc.nick_color = arg;
                pre_pkts.push(inv_item_data_ack(&acc));
                pre_pkts.push(my_info_basic_ack(&acc, &acc.clan));
                grant_marker(mgr, pool, &now, eff, exp, "Name Color", &mut acc, &mut pre_pkts)
                    .await;
                let mut rw = Writer::new(8);
                rw.write_h(3629)
                    .write_d(acc.slot_id as u32)
                    .write_c(acc.nick_color as u8);
                room_pkts.push(rw.into_bytes());
            } else {
                code = 0x8000_0000;
            }
        }
        1600009 => {
            let range_ok = arg < 51 && (acc.rank - 10) <= arg && arg <= (acc.rank + 10);
            let db_ok = range_ok
                && if let Some(pool) = pool {
                    update1(
                        pool,
                        "player_bonus",
                        "fake_rank",
                        SqlParam::I32(arg),
                        "owner_id",
                        SqlParam::I64(acc.player_id),
                    )
                    .await
                } else {
                    true
                };
            if db_ok {
                acc.bonus.fake_rank = arg;
                pre_pkts.push(inv_item_data_ack(&acc));
                pre_pkts.push(my_info_basic_ack(&acc, &acc.clan));
                grant_marker(mgr, pool, &now, eff, exp, "Fake Rank", &mut acc, &mut pre_pkts).await;
            } else {
                code = 0x8000_0000;
            }
        }
        1600014 => {
            let ok = if let Some(pool) = pool {
                update1(
                    pool,
                    "player_bonus",
                    "crosshair_color",
                    SqlParam::I32(arg),
                    "owner_id",
                    SqlParam::I64(acc.player_id),
                )
                .await
            } else {
                true
            };
            if ok {
                acc.bonus.crosshair_color = arg;
                pre_pkts.push(inv_item_data_ack(&acc));
                grant_marker(
                    mgr,
                    pool,
                    &now,
                    eff,
                    exp,
                    "Crosshair Color",
                    &mut acc,
                    &mut pre_pkts,
                )
                .await;
            } else {
                code = 0x8000_0000;
            }
        }
        1600187 => {
            let ok = if let Some(pool) = pool {
                update1(
                    pool,
                    "player_bonus",
                    "muzzle_color",
                    SqlParam::I32(arg),
                    "owner_id",
                    SqlParam::I64(acc.player_id),
                )
                .await
            } else {
                true
            };
            if ok {
                acc.bonus.muzzle_color = arg;
                pre_pkts.push(inv_item_data_ack(&acc));
                grant_marker(
                    mgr,
                    pool,
                    &now,
                    eff,
                    exp,
                    "Muzzle Color",
                    &mut acc,
                    &mut pre_pkts,
                )
                .await;
                let mut rw = Writer::new(8);
                rw.write_h(3671)
                    .write_d(acc.slot_id as u32)
                    .write_h(arg as u16);
                room_pkts.push(rw.into_bytes());
            } else {
                code = 0x8000_0000;
            }
        }
        1600205 => {
            let ok = if let Some(pool) = pool {
                update1(
                    pool,
                    "player_bonus",
                    "nick_border_color",
                    SqlParam::I32(arg),
                    "owner_id",
                    SqlParam::I64(acc.player_id),
                )
                .await
            } else {
                true
            };
            if ok {
                acc.bonus.nick_border_color = arg;
                pre_pkts.push(inv_item_data_ack(&acc));
                grant_marker(
                    mgr,
                    pool,
                    &now,
                    eff,
                    exp,
                    "Nick Border Color",
                    &mut acc,
                    &mut pre_pkts,
                )
                .await;
                let mut rw = Writer::new(8);
                rw.write_h(3639)
                    .write_d(acc.slot_id as u32)
                    .write_c(arg as u8);
                room_pkts.push(rw.into_bytes());
            } else {
                code = 0x8000_0000;
            }
        }
        1600052 => {
            if acc.clan_id > 0 {
                if let Some(pool) = pool {
                    let cl = query_one_map(
                        pool,
                        "SELECT owner_id FROM system_clan WHERE id=$1",
                        &[&acc.clan_id],
                    )
                    .await
                    .ok()
                    .flatten();
                    let logo64 = i64::from(u32_val);
                    let cnt_row = query_one_map(
                        pool,
                        "SELECT COUNT(*) AS n FROM system_clan WHERE logo=$1",
                        &[&logo64],
                    )
                    .await
                    .ok()
                    .flatten();
                    let owner_ok = cl
                        .as_ref()
                        .map_or(false, |m| as_int64(m.get("owner_id")) == acc.player_id);
                    let free_ok = cnt_row
                        .as_ref()
                        .map_or(false, |m| as_int(m.get("n")) == 0);
                    if owner_ok
                        && free_ok
                        && update1(
                            pool,
                            "system_clan",
                            "logo",
                            SqlParam::I64(logo64),
                            "id",
                            SqlParam::I32(acc.clan_id),
                        )
                        .await
                    {
                        clan_mark_update = Some(u32_val);
                        clan_broadcast_id = acc.clan_id;
                        let mut cw = Writer::new(8);
                        cw.write_h(867).write_d(u32_val);
                        clan_broadcast_pkts.push(cw.into_bytes());
                    } else {
                        code = 0x8000_0000;
                    }
                } else {
                    code = 0x8000_0000;
                }
            } else {
                code = 0x8000_0000;
            }
        }
        1600005 => {
            if acc.clan_id > 0 {
                if let Some(pool) = pool {
                    let cl = query_one_map(
                        pool,
                        "SELECT owner_id FROM system_clan WHERE id=$1",
                        &[&acc.clan_id],
                    )
                    .await
                    .ok()
                    .flatten();
                    let owner_ok = cl
                        .as_ref()
                        .map_or(false, |m| as_int64(m.get("owner_id")) == acc.player_id);
                    if owner_ok
                        && update1(
                            pool,
                            "system_clan",
                            "name_color",
                            SqlParam::I32(arg),
                            "id",
                            SqlParam::I32(acc.clan_id),
                        )
                        .await
                    {
                        clan_name_color_update = Some(arg);
                        clan_broadcast_id = acc.clan_id;
                        acc.clan.name_color = arg;
                        let mut cw = Writer::new(8);
                        cw.write_h(902).write_c(arg as u8);
                        pre_pkts.push(cw.into_bytes());
                        pre_pkts.push(my_info_basic_ack(&acc, &acc.clan));
                    } else {
                        code = 0x8000_0000;
                    }
                } else {
                    code = 0x8000_0000;
                }
            } else {
                code = 0x8000_0000;
            }
        }
        1600010 | 1600186 => {
            let rn = name.chars().count();
            if !(4..=16).contains(&rn) {
                code = 0x8000_0000;
            } else {
                let old = acc.nickname.clone();
                let ok = if let Some(pool) = pool {
                    update1(
                        pool,
                        "player_bonus",
                        "fake_nick",
                        SqlParam::Str(old.clone()),
                        "owner_id",
                        SqlParam::I64(acc.player_id),
                    )
                    .await
                        && update1(
                            pool,
                            "accounts",
                            "nickname",
                            SqlParam::Str(name.clone()),
                            "player_id",
                            SqlParam::I64(acc.player_id),
                        )
                        .await
                } else {
                    true
                };
                if ok {
                    acc.bonus.fake_nick = old;
                    acc.nickname = name.clone();
                    pre_pkts.push(inv_item_data_ack(&acc));
                    pre_pkts.push(change_nick_ack(&name));
                    pre_pkts.push(my_info_basic_ack(&acc, &acc.clan));
                    let mut w_room = Writer::new(80);
                    w_room.write_h(3599).write_d(acc.slot_id as u32);
                    let _ = cs_write_u(&mut w_room, &acc.nickname, 66);
                    w_room.write_c(acc.nick_color as u8);
                    room_pkts.push(w_room.into_bytes());
                    grant_marker(mgr, pool, &now, eff, exp, "Fake Nick", &mut acc, &mut pre_pkts)
                        .await;
                } else {
                    code = 0x8000_0000;
                }
            }
        }
        1600047 => {
            let rn = name.chars().count();
            if !(4..=16).contains(&rn) || acc.inventory.get_item(1600010).is_some() {
                code = 0x8000_0000;
            } else {
                let taken = if let Some(pool) = pool {
                    query_one_map(
                        pool,
                        "SELECT COUNT(*) AS n FROM accounts WHERE nickname=$1",
                        &[&name],
                    )
                    .await
                    .ok()
                    .flatten()
                    .map_or(false, |m| as_int(m.get("n")) > 0)
                } else {
                    false
                };
                if taken {
                    code = 0x8000_0113;
                } else {
                    let ok = if let Some(pool) = pool {
                        update1(
                            pool,
                            "accounts",
                            "nickname",
                            SqlParam::Str(name.clone()),
                            "player_id",
                            SqlParam::I64(acc.player_id),
                        )
                        .await
                    } else {
                        true
                    };
                    if ok {
                        let old = acc.nickname.clone();
                        if let Some(pool) = pool {
                            if let Ok(client) = pool.get().await {
                                let ch_date = now_num64(&now, "yyMMddHHmm");
                                let _ = client
                                    .execute(
                                        "INSERT INTO base_nick_history(owner_id, old_nick, new_nick, change_date, motive) VALUES($1, $2, $3, $4, $5)",
                                        &[&acc.player_id, &old, &name, &ch_date, &"Nickname changed (Item)"],
                                    )
                                    .await;
                            }
                        }
                        acc.nickname = name.clone();
                        pre_pkts.push(change_nick_ack(&name));
                        pre_pkts.push(my_info_basic_ack(&acc, &acc.clan));
                        let mut w_room = Writer::new(80);
                        w_room.write_h(3599).write_d(acc.slot_id as u32);
                        let _ = cs_write_u(&mut w_room, &acc.nickname, 66);
                        w_room.write_c(acc.nick_color as u8);
                        room_pkts.push(w_room.into_bytes());
                        notify_clan_change = acc.clan_id > 0;
                        notify_friends = true;
                    } else {
                        code = 0x8000_0000;
                    }
                }
            }
        }
        1600051 => {
            let rn = name.chars().count();
            if acc.clan_id > 0 && (1..=16).contains(&rn) {
                if let Some(pool) = pool {
                    let cl = query_one_map(
                        pool,
                        "SELECT owner_id FROM system_clan WHERE id=$1",
                        &[&acc.clan_id],
                    )
                    .await
                    .ok()
                    .flatten();
                    let cnt_row = query_one_map(
                        pool,
                        "SELECT COUNT(*) AS n FROM system_clan WHERE name=$1",
                        &[&name],
                    )
                    .await
                    .ok()
                    .flatten();
                    let owner_ok = cl
                        .as_ref()
                        .map_or(false, |m| as_int64(m.get("owner_id")) == acc.player_id);
                    let free_ok = cnt_row
                        .as_ref()
                        .map_or(false, |m| as_int(m.get("n")) == 0);
                    if owner_ok
                        && free_ok
                        && update1(
                            pool,
                            "system_clan",
                            "name",
                            SqlParam::Str(name.clone()),
                            "id",
                            SqlParam::I32(acc.clan_id),
                        )
                        .await
                    {
                        clan_name_update = Some(name.clone());
                        clan_broadcast_id = acc.clan_id;
                        let mut w_clan = Writer::new(40);
                        w_clan.write_h(864);
                        let _ = cs_write_u(&mut w_clan, &name, 34);
                        clan_broadcast_pkts.push(w_clan.into_bytes());
                    } else {
                        code = 0x8000_0000;
                    }
                } else {
                    code = 0x8000_0000;
                }
            } else {
                code = 0x8000_0000;
            }
        }
        1600085 => {
            if let Some(rm) = mgr.room_of(&acc) {
                let target_handle = {
                    let g = rm.lock();
                    g.get_slot(arg)
                        .filter(|s| s.player_id > 0)
                        .and_then(|s| mgr.get_account(s.player_id))
                };
                if let Some(target_arc) = target_handle {
                    let t_snap = target_arc.lock().clone();
                    let pkt = build_room_user_item_ack(&rm, &t_snap);
                    pre_pkts.push(pkt);
                } else {
                    code = 0x8000_0000;
                }
            } else {
                code = 0x8000_0000;
            }
        }
        1600193 => {
            if acc.clan_id > 0 {
                if let Some(pool) = pool {
                    let cl = query_one_map(
                        pool,
                        "SELECT owner_id FROM system_clan WHERE id=$1",
                        &[&acc.clan_id],
                    )
                    .await
                    .ok()
                    .flatten();
                    let owner_ok = cl
                        .as_ref()
                        .map_or(false, |m| as_int64(m.get("owner_id")) == acc.player_id);
                    if owner_ok
                        && update1(
                            pool,
                            "system_clan",
                            "effects",
                            SqlParam::I32(arg),
                            "id",
                            SqlParam::I32(acc.clan_id),
                        )
                        .await
                    {
                        clan_effect_update = Some(arg);
                        clan_broadcast_id = acc.clan_id;
                        acc.clan.effect = arg;
                        let mut cw = Writer::new(8);
                        cw.write_h(982).write_c(arg as u8);
                        clan_broadcast_pkts.push(cw.into_bytes());
                        pre_pkts.push(my_info_basic_ack(&acc, &acc.clan));
                    } else {
                        code = 0x8000_0000;
                    }
                } else {
                    code = 0x8000_0000;
                }
            } else {
                code = 0x8000_0000;
            }
        }
        _ => {
            code = 0x8000_0000;
        }
    }

    let ack_pkt = item_auth_ack_packet(pool, &now, code, Some(&mut it), &mut acc).await;
    if it.id > 0 {
        if let Some(inv_it) = acc.inventory.get_item_by_object_mut(it.object_id) {
            *inv_it = it;
        }
    }

    let acc_snap = {
        let mut p = acc_arc.lock();
        p.nickname = acc.nickname;
        p.nick_color = acc.nick_color;
        p.bonus = acc.bonus;
        p.clan = acc.clan;
        p.inventory = acc.inventory;
        p.clone()
    };

    if clan_broadcast_id > 0 {
        for m_arc in mgr.clan_online_members(clan_broadcast_id) {
            {
                let mut m = m_arc.lock();
                if let Some(v) = clan_mark_update {
                    m.clan.logo = v;
                }
                if let Some(ref v) = clan_name_update {
                    m.clan.name = v.clone();
                }
                if let Some(v) = clan_name_color_update {
                    m.clan.name_color = v;
                }
                if let Some(v) = clan_effect_update {
                    m.clan.effect = v;
                }
            }
            let pid = m_arc.lock().player_id;
            for cpkt in &clan_broadcast_pkts {
                mgr.send_account_id(pid, cpkt);
            }
        }
    }
    if !room_pkts.is_empty() {
        if let Some(rm) = mgr.room_of(&acc_snap) {
            let mut g = rm.lock();
            let all = g.get_all_players(-1, -1, &[]);
            for rp in &room_pkts {
                g.send_to_players(rp, &all);
            }
            g.update_slots_info();
        }
    }
    if notify_clan_change {
        update_clan_online_status(mgr, &acc_snap, true).await;
    }
    if notify_friends {
        sync_player_to_friends(mgr, &acc_snap).await;
    }
    for pkt in pre_pkts {
        sess.send_packet(&pkt);
    }
    sess.send_packet(&ack_pkt);
}

pub fn build_room_user_item_ack(rm: &Arc<parking_lot::Mutex<Room>>, t: &Account) -> Vec<u8> {
    let e = &t.equipment;
    let inv = Some(&t.inventory);
    let chara = {
        let g = rm.lock();
        match g.get_slot(t.slot_id) {
            Some(ts) if g.validate_team(ts.team, ts.team) != TEAM_FR => e.chara_blue_id,
            _ => e.chara_red_id,
        }
    };
    let mut w = Writer::new(256);
    w.write_h(3647)
        .write_h(0)
        .write_b(&equipment_data_chara(inv, e.accessory_id))
        .write_h(0)
        .write_c(3)
        .write_b(&equipment_data_chara(inv, e.dino_item))
        .write_b(&equipment_data_chara(inv, e.spray_id))
        .write_b(&equipment_data_chara(inv, e.name_card_id));
    for b in chara_block(t, chara) {
        w.write_b(&b);
    }
    w.into_bytes()
}

// ---- 1045 / 1048: Buy & Gift goods ----

pub fn parse_cart_items(r: &mut Reader<'_>) -> Option<Vec<CartItem>> {
    let cnt = r.read_c().ok()?;
    if cnt == 0 || cnt > 10 {
        return None;
    }
    let mut cart = Vec::with_capacity(usize::from(cnt));
    for _ in 0..cnt {
        r.read_c().ok()?;
        let gid = r.read_d().ok()?;
        let bt = r.read_c().ok()?;
        r.read_c().ok()?;
        r.read_q().ok()?;
        cart.push(CartItem {
            good_id: gid as i32,
            buy_type: i32::from(bt),
        });
    }
    Some(cart)
}

pub async fn handle_buy_goods(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Some(cart) = parse_cart_items(r) else {
        return;
    };
    execute_buy_cart(mgr, sess, &cart).await;
}

pub async fn execute_buy_cart(mgr: &GameManager, sess: &Arc<GameSession>, cart: &[CartItem]) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() || cart.is_empty() {
        return;
    }
    let now = config_now(Some(&mgr.cfg));
    let pool = mgr.db_pool();
    let cat = mgr.shop.snapshot();

    let mut acc = acc_arc.lock().clone();
    let pkts = execute_buy_cart_on_account(&cat, pool, Some(&mgr.shop), &now, &mut acc, cart).await;
    {
        let mut p = acc_arc.lock();
        p.gold = acc.gold;
        p.cash = acc.cash;
        p.tags = acc.tags;
        p.inventory = acc.inventory;
        p.character = acc.character;
    }
    for pkt in pkts {
        sess.send_packet(&pkt);
    }
}

pub async fn execute_buy_cart_on_account<Z: chrono::TimeZone>(
    cat: &ShopCatalog,
    pool: Option<&Pool>,
    shop_store: Option<&ShopStore>,
    now: &chrono::DateTime<Z>,
    p: &mut Account,
    cart: &[CartItem],
) -> Vec<Vec<u8>> {
    if p.inventory.items.len() >= 1500 {
        return vec![goods_buy_ack(0, &[], Some(p), 0x8000_10b9, now)];
    }
    let (goods_refs, total_gold, total_cash, ok) = resolve_cart_goods_catalog(cat, cart);
    if !ok {
        return vec![goods_buy_ack(0, &[], Some(p), 0x8000_1017, now)];
    }
    let buy_goods: Vec<GoodsItem> = goods_refs.into_iter().cloned().collect();
    if total_gold > p.gold || total_cash > p.cash {
        return vec![goods_buy_ack(0, &[], Some(p), 0x8000_1018, now)];
    }
    if (total_gold > 0 || total_cash > 0)
        && !debit_or_credit_money(pool, p, -total_gold, -total_cash, 0).await
    {
        let err_code = if total_gold > p.gold || total_cash > p.cash {
            0x8000_1018
        } else {
            0x8000_1019
        };
        return vec![goods_buy_ack(0, &[], Some(p), err_code, now)];
    }

    let mut out_pkts = Vec::new();
    for g in &buy_goods {
        if g.item.id <= 0 {
            continue;
        }
        let mut model = g.item.clone();
        if g.item.id / 100_000 == 6 && p.character.get_character(g.item.id).is_none() {
            if create_item_model(pool, shop_store, now, &mut model, p).await {
                out_pkts.push(inventory_get_info_ack(0, p, &[model.clone()]));
                if let Some(ch) =
                    create_character_with_pool(pool, now, p, &model, &model.name).await
                {
                    out_pkts.push(create_chara_ack(0, 3, Some(&ch), Some(p)));
                }
            }
        } else if create_item_model(pool, shop_store, now, &mut model, p).await {
            out_pkts.push(inventory_get_info_ack(0, p, &[model]));
        }
    }
    out_pkts.push(goods_buy_ack(1, &buy_goods, Some(p), 0, now));
    out_pkts
}

pub async fn handle_goods_gift(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Some(cart) = parse_cart_items(r) else {
        return;
    };
    let Ok(t_len) = r.read_c() else {
        return;
    };
    let text = clean_chat_text(&r.read_u(usize::from(t_len) * 2).unwrap_or_default());
    let Ok(n_len) = r.read_c() else {
        return;
    };
    let nick = r
        .read_u(usize::from(n_len) * 2)
        .unwrap_or_default()
        .trim()
        .to_string();

    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() {
        return;
    }
    let (self_id, self_nick) = {
        let p = acc_arc.lock();
        (p.player_id, p.nickname.clone())
    };
    if nick.is_empty() || nick.eq_ignore_ascii_case(&self_nick) {
        execute_buy_cart(mgr, sess, &cart).await;
        return;
    }

    let now = config_now(Some(&mgr.cfg));
    let pool = mgr.db_pool();

    let Some(to_arc) = mgr.find_real_account_by_nick(&nick).await else {
        let p = acc_arc.lock();
        sess.send_packet(&goods_buy_ack(0, &[], Some(&p), 0x8000_1019, &now));
        return;
    };
    let to_pid = { to_arc.lock().player_id };
    if to_pid <= 0 || to_pid == self_id {
        let p = acc_arc.lock();
        sess.send_packet(&goods_buy_ack(0, &[], Some(&p), 0x8000_1019, &now));
        return;
    }

    let to_inv_count = if mgr.is_real_online(to_pid) {
        to_arc.lock().inventory.items.len()
    } else if let Some(pool) = pool {
        query_one_map(
            pool,
            "SELECT COUNT(*) AS n FROM player_items WHERE owner_id=$1",
            &[&to_pid],
        )
        .await
        .ok()
        .flatten()
        .map_or(0, |m| as_int(m.get("n")) as usize)
    } else {
        to_arc.lock().inventory.items.len()
    };
    if to_inv_count >= 1500 {
        let p = acc_arc.lock();
        sess.send_packet(&goods_buy_ack(0, &[], Some(&p), 0x8000_10b9, &now));
        return;
    }
    if let Some(pool) = pool {
        let msg_cnt = query_one_map(
            pool,
            "SELECT COUNT(*) AS n FROM player_messages WHERE owner_id=$1",
            &[&to_pid],
        )
        .await
        .ok()
        .flatten()
        .map_or(0, |m| as_int(m.get("n")));
        if msg_cnt >= 100 {
            let p = acc_arc.lock();
            sess.send_packet(&goods_buy_ack(0, &[], Some(&p), 0x8000_10b9, &now));
            return;
        }
    }

    let (buy_goods, total_gold, total_cash, ok) = resolve_cart_goods(&mgr.shop, &cart);
    if !ok {
        let p = acc_arc.lock();
        sess.send_packet(&goods_buy_ack(0, &[], Some(&p), 0x8000_1017, &now));
        return;
    }
    for g in &buy_goods {
        if g.tag == ITEM_TAG_EVENT && get_id_statics(g.item.id, 1) == 37 {
            let p = acc_arc.lock();
            sess.send_packet(&goods_buy_ack(0, &[], Some(&p), 0x8000_1019, &now));
            return;
        }
    }

    {
        let p = acc_arc.lock();
        if total_gold > p.gold || total_cash > p.cash {
            sess.send_packet(&goods_buy_ack(0, &[], Some(&p), 0x8000_1018, &now));
            return;
        }
    }
    if (total_gold > 0 || total_cash > 0)
        && !debit_or_credit_money_handle(pool, &acc_arc, -total_gold, -total_cash, 0).await
    {
        let p = acc_arc.lock();
        let err_code = if total_gold > p.gold || total_cash > p.cash {
            0x8000_1018
        } else {
            0x8000_1019
        };
        sess.send_packet(&goods_buy_ack(0, &[], Some(&p), err_code, &now));
        return;
    }

    let mut sent_all = true;
    for g in &buy_goods {
        let ok_note = create_note(
            mgr,
            &to_arc,
            NoteEntry {
                sender_id: i64::from(g.id),
                sender_name: self_nick.clone(),
                msg_type: 2,
                text: text.clone(),
                days: 15,
                clan_id: 0,
                clan_note: 0,
                ..Default::default()
            },
        )
        .await;
        if !ok_note {
            sent_all = false;
        }
    }
    if !sent_all {
        debit_or_credit_money_handle(pool, &acc_arc, total_gold, total_cash, 0).await;
        let p = acc_arc.lock();
        sess.send_packet(&goods_buy_ack(0, &[], Some(&p), 0x8000_0000, &now));
        return;
    }

    let (ack, pc) = {
        let p = acc_arc.lock();
        (
            goods_gift_ack(&buy_goods, &p, &now),
            point_cash_ack(0, p.cash, p.gold, p.tags),
        )
    };
    sess.send_packet(&ack);
    sess.send_packet(&pc);
}

pub async fn handle_auth_gift(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(id) = r.read_d() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() {
        return;
    }
    let pool = mgr.db_pool();
    let now = config_now(Some(&mgr.cfg));

    let (inv_len, player_id) = {
        let p = acc_arc.lock();
        (p.inventory.items.len(), p.player_id)
    };
    if inv_len >= 1500 {
        let mut w = Writer::new(8);
        w.write_h(1057).write_d(0x8000_10b9);
        sess.send_packet(&w.into_bytes());
        return;
    }
    let Some(pool) = pool else {
        sess.send_packet(&gift_auth_ack(0x8000_0000, &[]));
        return;
    };
    let Ok(client) = pool.get().await else {
        sess.send_packet(&gift_auth_ack(0x8000_0000, &[]));
        return;
    };
    let msg_id = i64::from(id);
    let Ok(row) = client
        .query_one(
            "SELECT sender_id FROM player_messages WHERE object_id=$1 AND owner_id=$2 AND type=2",
            &[&msg_id, &player_id],
        )
        .await
    else {
        sess.send_packet(&gift_auth_ack(0x8000_0000, &[]));
        return;
    };
    let sender_id: i64 = row.get(0);
    if sender_id <= 0 {
        sess.send_packet(&gift_auth_ack(0x8000_0000, &[]));
        return;
    }
    let Some(good) = mgr.shop.get_good(sender_id as i32) else {
        sess.send_packet(&gift_auth_ack(0x8000_0000, &[]));
        return;
    };

    let mut acc = acc_arc.lock().clone();
    let mut model = good.item.clone();
    let mut pkts = Vec::new();
    let mut created = false;
    if good.item.id / 100_000 == 6 && acc.character.get_character(good.item.id).is_none() {
        if create_item_model(Some(pool), Some(&mgr.shop), &now, &mut model, &mut acc).await {
            created = true;
            pkts.push(inventory_get_info_ack(0, &acc, &[model.clone()]));
            if let Some(ch) =
                create_character_with_pool(Some(pool), &now, &mut acc, &model, &model.name).await
            {
                pkts.push(create_chara_ack(0, 3, Some(&ch), Some(&acc)));
            }
        }
    } else if create_item_model(Some(pool), Some(&mgr.shop), &now, &mut model, &mut acc).await {
        created = true;
        pkts.push(inventory_get_info_ack(0, &acc, &[model.clone()]));
    }
    if !created {
        sess.send_packet(&gift_auth_ack(0x8000_0000, &[]));
        return;
    }
    {
        let mut p = acc_arc.lock();
        p.inventory = acc.inventory;
        p.character = acc.character;
    }
    if let Err(e) = client
        .execute(
            "DELETE FROM player_messages WHERE object_id=$1 AND owner_id=$2 AND type=2",
            &[&msg_id, &player_id],
        )
        .await
    {
        warn!("[shop] handle_auth_gift delete note {id} failed: {e}");
    }
    let ack = gift_auth_ack(1, &[model]);
    for pkt in pkts {
        sess.send_packet(&pkt);
    }
    sess.send_packet(&ack);
}

// ---- 8453 / 8454: Buy Season Pass ----

pub async fn handle_buy_season_pass_pkt(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    _r: &mut Reader<'_>,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() {
        return;
    }
    let err_code = handle_buy_season_pass(mgr, sess).await;
    let (ack, pt, info) = {
        let p = acc_arc.lock();
        (
            buy_season_pass_ack(err_code, Some(&mgr.data), Some(&p)),
            point_cash_ack(0, p.cash, p.gold, p.tags),
            season_challenge_info_ack(Some(&mgr.data), Some(&p)),
        )
    };
    sess.send_packet(&ack);
    if err_code == 0 {
        sess.send_packet(&pt);
        sess.send_packet(&info);
    }
}

// ---- RandomBox open + catalog (2500 -> 2501) ----

async fn open_random_box_locked<Z: chrono::TimeZone>(
    mgr: &GameManager,
    pool: Option<&Pool>,
    now: &chrono::DateTime<Z>,
    p: &mut Account,
    box_id: i32,
    pre_pkts: &mut Vec<Vec<u8>>,
    jackpot_pkts: &mut Vec<Vec<u8>>,
) -> u32 {
    let box_opt = mgr.data.snapshot().random_boxes.get(&box_id).cloned();
    let Some(rbox) = box_opt else {
        return 0x8000_0000;
    };
    if rbox.items.is_empty() {
        return 0x8000_0000;
    }

    let (rewards, won) = {
        let mut pct = 1 + rand_range_i32(0, 100);
        if pct < rbox.min_percent {
            pct = rbox.min_percent;
        }
        let mut cand: Vec<_> = rbox
            .items
            .iter()
            .filter(|bi| pct <= bi.percent)
            .cloned()
            .collect();
        if cand.is_empty() {
            cand = rbox.items.clone();
        }
        let chosen = cand[rand_range_usize(cand.len())].clone();
        let mut rewards: Vec<_> = rbox
            .items
            .iter()
            .filter(|bi| bi.index == chosen.index)
            .cloned()
            .collect();
        if rewards.is_empty() {
            rewards.push(chosen.clone());
        }
        (rewards, chosen.index)
    };

    let mut won_positions = Vec::new();
    let mut models = Vec::new();
    let mut code = 1u32;

    for rw in &rewards {
        if let Some(g) = mgr.shop.get_good(rw.goods_id) {
            models.push(g.item.clone());
            if let Some(pos) = rbox.items.iter().position(|bi| bi == rw) {
                won_positions.push(pos as i32);
            }
        } else if rw.index > 0 && debit_or_credit_money(pool, p, rw.index, 0, 0).await {
            pre_pkts.push(plus_point_ack(rw.index, p.gold));
        } else {
            code = 0x8000_0000;
            break;
        }
        if rw.special {
            jackpot_pkts.push(jackpot_ack(&p.nickname, box_id, won));
        }
    }
    if won_positions.len() > 20 {
        won_positions.truncate(20);
    }
    pre_pkts.push(capsule_ack(&won_positions, box_id));
    if !models.is_empty() {
        for m in &mut models {
            create_item_model(pool, Some(&mgr.shop), now, m, p).await;
        }
        pre_pkts.push(inventory_get_info_ack(0, p, &models));
    }
    code
}

async fn open_default_gacha_box_locked<Z: chrono::TimeZone>(
    mgr: &GameManager,
    pool: Option<&Pool>,
    now: &chrono::DateTime<Z>,
    p: &mut Account,
    box_id: i32,
    pre_pkts: &mut Vec<Vec<u8>>,
) -> u32 {
    let mut valid = Vec::new();
    for &gid in DEFAULT_GACHA_GOODS_POOL {
        if let Some(g) = mgr.shop.get_good(gid) {
            valid.push(g.item.clone());
        }
    }
    if !valid.is_empty() {
        let mut chosen = valid[rand_range_usize(valid.len())].clone();
        create_item_model(pool, Some(&mgr.shop), now, &mut chosen, p).await;
        pre_pkts.push(capsule_ack(&[0], box_id));
        pre_pkts.push(inventory_get_info_ack(0, p, &[chosen]));
        return 1;
    }
    let bonus = 5000 + rand_range_i32(0, 10001);
    if debit_or_credit_money(pool, p, bonus, 0, 0).await {
        pre_pkts.push(capsule_ack(&[0], box_id));
        pre_pkts.push(plus_point_ack(bonus, p.gold));
        return 1;
    }
    0x8000_0000
}

pub async fn handle_random_box_list(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let _ = r.read_c();
    let _ = r.read_s(33);
    let Some(acc_arc) = sess.account() else {
        return;
    };

    let cat = mgr.shop.snapshot();
    let ver = cat.catalog_version;
    let catalog_pkts = {
        let mut p = acc_arc.lock();
        if !p.loaded_shop || p.shop_catalog_ver != ver {
            p.loaded_shop = true;
            p.shop_catalog_ver = ver;
            mgr.shop.full_catalog(&p, true)
        } else {
            Vec::new()
        }
    };
    for b in catalog_pkts {
        sess.send_packet(&b);
    }

    let raw = mgr.data.snapshot().random_box_raw.clone();
    if raw.is_empty() {
        let mut w = Writer::new(16);
        w.write_h(2501).write_d(0).write_d(0).write_d(0);
        sess.send_packet(&w.into_bytes());
        return;
    }
    let packed = zlib_compress(&raw);
    if packed.is_empty() {
        let mut w = Writer::new(16);
        w.write_h(2501).write_d(0).write_d(0).write_d(0);
        sess.send_packet(&w.into_bytes());
        return;
    }
    let mut off = 0usize;
    while off < packed.len() {
        let end = (off + 8000).min(packed.len());
        let chunk = &packed[off..end];
        let mut w = Writer::new(chunk.len() + 16);
        w.write_h(2501)
            .write_d(packed.len() as u32)
            .write_d(off as u32)
            .write_d(chunk.len() as u32)
            .write_b(chunk);
        sess.send_packet(&w.into_bytes());
        off = end;
    }
}

// ---- 3333: Upgrade inventory slots (+100, 10000 cash) ----

pub async fn handle_inventory_upgrade(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() {
        return;
    }
    let pool = mgr.db_pool();

    let (inv_plus, cash, player_id) = {
        let p = acc_arc.lock();
        (p.inventory_plus, p.cash, p.player_id)
    };
    if inv_plus + 100 > 400 {
        sess.send_packet(&max_upgrade_ack(0xffff_fffe, None, 0));
        return;
    }
    if cash < 10_000 {
        sess.send_packet(&max_upgrade_ack(0x8000_2760, None, 0));
        return;
    }
    if !debit_or_credit_money_handle(pool, &acc_arc, 0, -10_000, 0).await {
        let err_code = if acc_arc.lock().cash < 10_000 {
            0x8000_2760
        } else {
            0xffff_ffff
        };
        sess.send_packet(&max_upgrade_ack(err_code, None, 0));
        return;
    }
    let ok = if let Some(pool) = pool {
        update1(
            pool,
            "accounts",
            "inventory_plus",
            SqlParam::I32(inv_plus + 100),
            "player_id",
            SqlParam::I64(player_id),
        )
        .await
    } else {
        true
    };
    if ok {
        let ack = {
            let mut p = acc_arc.lock();
            p.inventory_plus += 100;
            max_upgrade_ack(0, Some(&p), 100)
        };
        sess.send_packet(&ack);
        sess.send_packet(&announce_ack(
            "Capacidade do inventário ampliada em 100 espaços.",
        ));
        return;
    }
    debit_or_credit_money_handle(pool, &acc_arc, 0, 10_000, 0).await;
    sess.send_packet(&max_upgrade_ack(0xffff_ffff, None, 0));
}

// ---- 1076: Repair item batch -> 1084 ----

pub async fn handle_repair_item(mgr: &GameManager, sess: &Arc<GameSession>, r: &mut Reader<'_>) {
    let Ok(cnt) = r.read_c() else {
        return;
    };
    let mut ids = Vec::with_capacity(usize::from(cnt));
    for _ in 0..cnt {
        if r.remaining() < 4 {
            break;
        }
        if let Ok(id) = r.read_d() {
            ids.push(i64::from(id));
        }
    }
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() || ids.is_empty() {
        return;
    }
    let pool = mgr.db_pool();
    let shop_snap = mgr.shop.snapshot();

    let (player_id, list, fixes, total_gold, total_cash, mut err_code) = {
        let p = acc_arc.lock();
        let mut list: Vec<ItemsModel> = Vec::new();
        let mut fixes: Vec<(i64, i32, u32)> = Vec::new();
        let mut total_gold = 0i32;
        let mut total_cash = 0i32;
        let mut err_code = 0u32;

        for oid in ids {
            let Some(it) = p.inventory.get_item_by_object(oid) else {
                err_code = 0x8000_0110;
                continue;
            };
            list.push(it.clone());
            let rep: Option<&ItemsRepair> = shop_snap.repairs.iter().find(|r| r.id == it.id);
            let Some(rep) = rep else {
                err_code = 0x8000_0110;
                continue;
            };
            let dmg = (rep.quantity as i32 - it.count as i32).max(0);
            let mut ok_cost = false;
            if rep.point <= rep.cash {
                let cost = (rep.cash * dmg) / 100;
                if rep.cash > rep.point && p.cash >= total_cash + cost {
                    total_cash += cost;
                    ok_cost = true;
                }
            } else {
                let cost = (rep.point * dmg) / 100;
                if p.gold >= total_gold + cost {
                    total_gold += cost;
                    ok_cost = true;
                }
            }
            if !ok_cost {
                err_code = 0x8000_0110;
                continue;
            }
            fixes.push((it.object_id, it.id, rep.quantity));
            err_code = 1;
        }
        (p.player_id, list, fixes, total_gold, total_cash, err_code)
    };
    if list.is_empty() {
        return;
    }

    let mut inv_pkt = Vec::new();
    if err_code == 1 && !fixes.is_empty() {
        if debit_or_credit_money_handle(pool, &acc_arc, -total_gold, -total_cash, 0).await {
            {
                let mut p = acc_arc.lock();
                for (oid, _, qty) in &fixes {
                    if let Some(it) = p.inventory.get_item_by_object_mut(*oid) {
                        it.count = *qty;
                    }
                }
            }
            if let Some(pool) = pool {
                if let Ok(client) = pool.get().await {
                    for (_, item_id, qty) in &fixes {
                        let cnt = i64::from(*qty);
                        let _ = client
                            .execute(
                                "UPDATE player_items SET count=$1 WHERE owner_id=$2 AND id=$3",
                                &[&cnt, &player_id, item_id],
                            )
                            .await;
                    }
                }
            }
            let p = acc_arc.lock();
            let updated_list: Vec<ItemsModel> = list
                .iter()
                .map(|it| {
                    p.inventory
                        .get_item_by_object(it.object_id)
                        .cloned()
                        .unwrap_or_else(|| it.clone())
                })
                .collect();
            inv_pkt = inventory_get_info_ack(2, &p, &updated_list);
        } else {
            err_code = 0x8000_0110;
        }
    }

    let mut w = Writer::new(64);
    w.write_h(1084).write_h(0);
    {
        let p = acc_arc.lock();
        if err_code == 1 {
            w.write_c(list.len() as u8);
            for it in &list {
                w.write_d(it.object_id as u32).write_d(it.id as u32);
            }
            w.write_d(p.cash as u32).write_d(p.gold as u32);
        } else {
            w.write_d(err_code);
        }
    }
    if !inv_pkt.is_empty() {
        sess.send_packet(&inv_pkt);
    }
    sess.send_packet(&w.into_bytes());
}

// ---- Inventory / Shop Enter / Leave ----

pub async fn handle_inventory_enter(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let now_utc = now.with_timezone(&chrono::Utc);
    let (rm_opt, slot_id) = {
        let p = acc_arc.lock();
        if p.duration_since("inventoryEnter", now_utc) < 1.0 {
            return;
        }
        (mgr.room_of(&p), p.slot_id)
    };
    if let Some(rm) = rm_opt {
        let mut g = rm.lock();
        g.change_slot_state(slot_id, SLOT_STATE_INVENTORY, false);
        stop_count_down_by_slot_locked(&mut g, slot_id);
        g.update_slots_info();
    }
    sess.set_inventory_open(true);
    sess.send_packet(&inventory_enter_ack(&now));
    acc_arc.lock().touch("inventoryEnter", now_utc);
}

pub async fn handle_inventory_leave(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let now_utc = now.with_timezone(&chrono::Utc);
    let (rm_opt, slot_id) = {
        let p = acc_arc.lock();
        if p.duration_since("inventoryLeave", now_utc) < 1.0 {
            return;
        }
        (mgr.room_of(&p), p.slot_id)
    };
    if let Some(rm) = rm_opt {
        rm.lock().change_slot_state(slot_id, SLOT_STATE_NORMAL, true);
    }
    sess.set_inventory_open(false);
    sess.send_packet(&inventory_leave_ack());
    acc_arc.lock().touch("inventoryLeave", now_utc);
}

pub async fn handle_shop_enter(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let now_utc = now.with_timezone(&chrono::Utc);
    let (rm_opt, slot_id) = {
        let p = acc_arc.lock();
        if p.duration_since("shopEnter", now_utc) < 1.0 {
            return;
        }
        (mgr.room_of(&p), p.slot_id)
    };
    if let Some(rm) = rm_opt {
        let mut g = rm.lock();
        g.change_slot_state(slot_id, SLOT_STATE_SHOP, false);
        stop_count_down_by_slot_locked(&mut g, slot_id);
        g.update_slots_info();
    }
    sess.send_packet(&shop_enter_ack(&now));
    acc_arc.lock().touch("shopEnter", now_utc);
}

pub async fn handle_shop_leave(mgr: &GameManager, sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let now_utc = now.with_timezone(&chrono::Utc);
    let (rm_opt, slot_id) = {
        let p = acc_arc.lock();
        if p.duration_since("shopLeave", now_utc) < 1.0 {
            return;
        }
        (mgr.room_of(&p), p.slot_id)
    };
    if let Some(rm) = rm_opt {
        rm.lock().change_slot_state(slot_id, SLOT_STATE_NORMAL, true);
    }
    sess.send_packet(&shop_leave_ack());
    acc_arc.lock().touch("shopLeave", now_utc);
}

pub async fn grant_item_to_account(
    mgr: &GameManager,
    pid: i64,
    item_id: i32,
    name: &str,
    equip: i32,
    count: u32,
) -> (bool, bool) {
    if item_id <= 0 || count == 0 {
        return (false, false);
    }
    let Some(acc_arc) = mgr.get_account(pid) else {
        return (false, false);
    };
    if !mgr.is_real_online(pid) {
        return (false, false);
    }
    let now = config_now(Some(&mgr.cfg));
    let item_name = if !name.is_empty() {
        name.to_string()
    } else {
        mgr.shop
            .get_good_by_item_id(item_id)
            .map(|g| g.item.name)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Item {item_id}"))
    };
    let mut model = ItemsModel::new(item_id, &item_name, equip, count);
    let mut acc_snap = {
        let ag = acc_arc.lock();
        if ag.is_bot_sim {
            return (false, false);
        }
        ag.clone()
    };
    let ok = create_item_model(mgr.db_pool(), Some(&mgr.shop), &now, &mut model, &mut acc_snap).await;
    if ok {
        let pkt = {
            let mut ag = acc_arc.lock();
            ag.inventory = acc_snap.inventory;
            inventory_get_info_ack(0, &ag, &[model])
        };
        if !pkt.is_empty() {
            mgr.send_account_id(pid, &pkt);
        }
    }
    (true, ok)
}

pub fn grant_item_to_account_sync(
    mgr: &Arc<GameManager>,
    pid: i64,
    item_id: i32,
    name: &str,
    equip: i32,
    count: u32,
) -> (bool, bool) {
    if item_id <= 0 || count == 0 {
        return (false, false);
    }
    let Some(acc_arc) = mgr.get_account(pid) else {
        return (false, false);
    };
    if !mgr.is_real_online(pid) {
        return (false, false);
    }
    let now = config_now(Some(&mgr.cfg));
    let item_name = if !name.is_empty() {
        name.to_string()
    } else {
        mgr.shop
            .get_good_by_item_id(item_id)
            .map(|g| g.item.name)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Item {item_id}"))
    };
    let mut model = ItemsModel::new(item_id, &item_name, equip, count);
    let mut db_model = model.clone();
    let mut db_acc = {
        let ag = acc_arc.lock();
        if ag.is_bot_sim {
            return (false, false);
        }
        ag.clone()
    };
    let (ok, pkt) = {
        let mut ag = acc_arc.lock();
        let ok = create_item_model_mem(Some(&mgr.shop), &now, &mut model, &mut ag);
        let pkt = if ok {
            inventory_get_info_ack(0, &ag, &[model.clone()])
        } else {
            Vec::new()
        };
        (ok, pkt)
    };
    if ok && !pkt.is_empty() {
        mgr.send_account_id(pid, &pkt);
    }
    if ok {
        if let Some(pool) = mgr.db_pool().cloned() {
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                let shop = Arc::clone(&mgr.shop);
                let acc_ref = Arc::clone(&acc_arc);
                rt.spawn(async move {
                    if try_create_item(&pool, Some(&shop), &now, &mut db_model, &mut db_acc).await {
                        let mut ag = acc_ref.lock();
                        if let Some(it) = ag.inventory.items.iter_mut().find(|x| x.id == db_model.id) {
                            it.object_id = db_model.object_id;
                            it.equip = db_model.equip;
                            it.count = db_model.count;
                        }
                    }
                });
            }
        }
    }
    (true, ok)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use pb_config::Config;
    use pb_shared::compute_match_boost_pct;

    fn new_test_catalog() -> ShopCatalog {
        let mut ak = GoodsItem::new();
        ak.id = 10300401;
        ak.price_gold = 2500;
        ak.price_cash = 500;
        ak.item = ItemsModel::new(103004, "AK-47 Ext. (3 days)", ITEM_EQUIP_DURABLE, 259200);

        let mut cash_only = GoodsItem::new();
        cash_only.id = 10512001;
        cash_only.price_gold = 1; // not-for-sale sentinel
        cash_only.price_cash = 5500;
        cash_only.item = ItemsModel::new(
            105120,
            "Cheytac M200 PBIC 2015 (3 days)",
            ITEM_EQUIP_DURABLE,
            259200,
        );

        let mut cat = ShopCatalog::default();
        cat.buyable = vec![ak.clone(), cash_only.clone()];
        cat.all = vec![ak, cash_only];
        cat
    }

    fn build_buy_goods_packet(good_id: u32, buy_type: u8) -> Vec<u8> {
        let mut w = Writer::new(16);
        w.write_c(1)
            .write_c(0)
            .write_d(good_id)
            .write_c(buy_type)
            .write_c(0)
            .write_q(0);
        w.into_bytes()
    }

    #[test]
    fn test_resolve_cart_goods_buy_type() {
        let mut cat = new_test_catalog();

        let (goods, gold, cash, ok) = resolve_cart_goods_catalog(
            &cat,
            &[CartItem {
                good_id: 10300401,
                buy_type: 1,
            }],
        );
        assert!(ok && goods.len() == 1 && gold == 0 && cash == 500);

        let (goods, gold, cash, ok) = resolve_cart_goods_catalog(
            &cat,
            &[CartItem {
                good_id: 10300401,
                buy_type: 2,
            }],
        );
        assert!(ok && goods.len() == 1 && gold == 2500 && cash == 0);

        // Sentinel price 1 must not allow gold purchase; falls back to cash > 1 if available.
        let (goods, gold, cash, ok) = resolve_cart_goods_catalog(
            &cat,
            &[CartItem {
                good_id: 10512001,
                buy_type: 2,
            }],
        );
        assert!(ok && goods.len() == 1 && gold == 0 && cash == 5500);

        let mut unsellable = GoodsItem::new();
        unsellable.id = 99999901;
        unsellable.price_gold = 1;
        unsellable.price_cash = 0;
        cat.buyable.push(unsellable.clone());
        cat.all.push(unsellable);
        let (_, _, _, ok) = resolve_cart_goods_catalog(
            &cat,
            &[CartItem {
                good_id: 99999901,
                buy_type: 2,
            }],
        );
        assert!(!ok, "expected price <= 1 unsellable item to be rejected");

        let mut hidden = GoodsItem::new();
        hidden.id = 10300501;
        hidden.price_gold = 2500;
        hidden.price_cash = 500;
        hidden.visibility = 4;
        hidden.item = ItemsModel::new(103005, "F2000 Ext. (3 days)", ITEM_EQUIP_DURABLE, 259200);
        cat.all.push(hidden);
        let (_, _, _, ok) = resolve_cart_goods_catalog(
            &cat,
            &[CartItem {
                good_id: 10300501,
                buy_type: 1,
            }],
        );
        assert!(!ok, "expected visibility == 4 hidden item to be rejected");
    }

    #[tokio::test]
    async fn test_handle_buy_goods_sends_3334_before_1047_and_respects_buy_type() {
        let tz = parse_tz("UTC");
        let now = tz.with_ymd_and_hms(2026, 11, 29, 16, 0, 0).unwrap();
        let mut p = Account::new(now.with_timezone(&chrono::Utc));
        p.player_id = 77;
        p.gold = 10_000;
        p.cash = 6000;
        let cat = new_test_catalog();

        // 1. Buy with Cash (buyType = 1)
        let pkt_bytes = build_buy_goods_packet(10300401, 1);
        let mut r = Reader::new(&pkt_bytes, 0);
        let cart = parse_cart_items(&mut r).unwrap();
        let sent = execute_buy_cart_on_account(&cat, None, None, &now, &mut p, &cart).await;

        assert_eq!(p.cash, 5500);
        assert_eq!(p.gold, 10_000);
        assert_eq!(p.inventory.items.len(), 1);
        assert_eq!(p.inventory.items[0].id, 103004);
        assert_eq!(sent.len(), 2);

        let op0 = u16::from_le_bytes([sent[0][0], sent[0][1]]);
        let op1 = u16::from_le_bytes([sent[1][0], sent[1][1]]);
        assert_eq!((op0, op1), (3334, 1047));

        let mut r3334 = Reader::new(&sent[0], 2);
        let _ = r3334.read_h().unwrap();
        let inv_total = r3334.read_h().unwrap();
        let n_items = r3334.read_h().unwrap();
        let obj_id = r3334.read_d().unwrap();
        let item_id = r3334.read_d().unwrap();
        let equip = r3334.read_c().unwrap();
        let cnt = r3334.read_d().unwrap();
        assert_eq!(
            (inv_total, n_items, obj_id > 0, item_id, equip, cnt),
            (1, 1, true, 103004, 1, 259200)
        );

        let mut r1047 = Reader::new(&sent[1], 2);
        let _ = r1047.read_h().unwrap();
        let n_goods = r1047.read_c().unwrap();
        let _ = r1047.read_d().unwrap();
        let gid = r1047.read_d().unwrap();
        let _ = r1047.read_c().unwrap();
        let _ = r1047.read_d().unwrap();
        let g_out = r1047.read_d().unwrap();
        let c_out = r1047.read_d().unwrap();
        assert_eq!((n_goods, gid, g_out, c_out), (1, 10300401, 10_000, 5500));

        // 2. Buy with Gold (buyType = 2)
        let pkt_bytes = build_buy_goods_packet(10300401, 2);
        let mut r = Reader::new(&pkt_bytes, 0);
        let cart = parse_cart_items(&mut r).unwrap();
        let sent = execute_buy_cart_on_account(&cat, None, None, &now, &mut p, &cart).await;
        assert_eq!((p.gold, p.cash), (7500, 5500));
        assert_eq!(sent.len(), 2);
        assert_eq!(u16::from_le_bytes([sent[0][0], sent[0][1]]), 3334);

        // 3. Insufficient funds -> 1047 failure branch
        p.cash = 100;
        let pkt_bytes = build_buy_goods_packet(10512001, 1);
        let mut r = Reader::new(&pkt_bytes, 0);
        let cart = parse_cart_items(&mut r).unwrap();
        let sent = execute_buy_cart_on_account(&cat, None, None, &now, &mut p, &cart).await;
        assert_eq!(sent.len(), 1);
        assert_eq!(u16::from_le_bytes([sent[0][0], sent[0][1]]), 1047);
        let mut rf = Reader::new(&sent[0], 2);
        let _ = rf.read_h().unwrap();
        let n_fail = rf.read_c().unwrap();
        let _ = rf.read_d().unwrap();
        let gid_fail = rf.read_d().unwrap();
        let _ = rf.read_c().unwrap();
        let _ = rf.read_d().unwrap();
        let _ = rf.read_d().unwrap();
        let _ = rf.read_d().unwrap();
        let err_code = rf.read_d().unwrap();
        assert_eq!((n_fail, gid_fail, err_code), (1, 0, 0x8000_1018));
    }

    #[test]
    fn test_create_chara_ack_matches_frontend_layout() {
        let now = chrono::Utc.with_ymd_and_hms(2026, 11, 29, 16, 0, 0).unwrap();
        let mut p = Account::new(now);
        p.gold = 5000;
        p.cash = 3000;
        let mut it = ItemsModel::new(602009, "Hide", ITEM_EQUIP_DURABLE, 259200);
        it.object_id = 42;
        p.inventory.items.push(it);
        let ch = CharacterModel {
            id: 602009,
            slot: 2,
            object_id: 42,
            ..Default::default()
        };

        let pkt = create_chara_ack(0, 1, Some(&ch), Some(&p));
        let mut r = Reader::new(&pkt, 2);
        let _ = r.read_h().unwrap();
        let err_code = r.read_d().unwrap();
        let _ = r.read_c().unwrap();
        let mut chara_pair_id = 0u32;
        let mut chara_pair_oid = 0u32;
        for i in 0..18 {
            let id = r.read_d().unwrap();
            let oid = r.read_d().unwrap();
            if i == 8 {
                chara_pair_id = id;
                chara_pair_oid = oid;
            }
        }
        let cash = r.read_d().unwrap();
        let gold = r.read_d().unwrap();
        let kind = r.read_c().unwrap();
        let marker = r.read_c().unwrap();
        let slot = r.read_c().unwrap();
        assert_eq!(
            (
                err_code,
                chara_pair_id,
                chara_pair_oid,
                cash,
                gold,
                kind,
                marker,
                slot
            ),
            (0, 602009, 42, 3000, 5000, 1, 20, 2)
        );
    }

    #[tokio::test]
    async fn test_run_item_auth_activates_direct_buff_coupon_and_boosts_match() {
        let tz = parse_tz("UTC");
        let now = tz.with_ymd_and_hms(2026, 12, 2, 12, 0, 0).unwrap();
        let mut p = Account::new(now.with_timezone(&chrono::Utc));
        p.player_id = 108;
        p.nickname = "Booster".to_string();
        let mut item = ItemsModel::new(1600037, "EXP Up 200%", ITEM_EQUIP_DURABLE, 86400);
        item.object_id = 555;
        item.category = ITEM_CAT_COUPON;
        p.inventory.items.push(item);

        let mgr = GameManager::new_for_tests(Config::default());
        let (pre_pkts, ack_pkt, _, out) =
            run_item_auth_on_account(&mgr, None, &now, &mut p, 555).await;

        assert_eq!(
            out.inventory.get_item_by_object(555).unwrap().equip,
            ITEM_EQUIP_TEMPORARY
        );
        assert_eq!(out.bonus.bonuses & 8, 8);
        assert_eq!(compute_match_boost_pct(&out, &now), (100, 0));
        assert!(!pre_pkts.is_empty());
        assert_eq!(u16::from_le_bytes([ack_pkt[0], ack_pkt[1]]), 1051);

        let mut r = Reader::new(&ack_pkt, 2);
        let code = r.read_d().unwrap();
        let _ = r.read_d().unwrap();
        let _ = r.read_d().unwrap();
        let ack_id = r.read_d().unwrap();
        let ack_eq = r.read_c().unwrap();
        assert_eq!((code, ack_id, ack_eq), (1, 1600037, ITEM_EQUIP_TEMPORARY as u8));
    }

    #[tokio::test]
    async fn test_run_item_auth_battle_maintenance_items() {
        let tz = parse_tz("UTC");
        let now = tz.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap();
        let mgr = GameManager::new_for_tests(Config::default());
        let ids = [1600026, 1600034, 1600028, 1600032];

        for (i, &id) in ids.iter().enumerate() {
            let mut p = Account::new(now.with_timezone(&chrono::Utc));
            p.player_id = 200 + i as i64;
            p.nickname = "Tester".to_string();
            let oid = 700 + i as i64;
            let mut item = ItemsModel::new(id, "Battle Maintenance", ITEM_EQUIP_DURABLE, 86400);
            item.object_id = oid;
            item.category = ITEM_CAT_COUPON;
            p.inventory.items.push(item);

            let (pre_pkts, ack_pkt, _, out) =
                run_item_auth_on_account(&mgr, None, &now, &mut p, oid).await;

            assert_eq!(
                out.inventory.get_item_by_object(oid).unwrap().equip,
                ITEM_EQUIP_TEMPORARY
            );
            assert!(!pre_pkts.is_empty());
            assert_eq!(u16::from_le_bytes([ack_pkt[0], ack_pkt[1]]), 1051);

            let mut r = Reader::new(&ack_pkt, 2);
            let code = r.read_d().unwrap();
            let _ = r.read_d().unwrap();
            let _ = r.read_d().unwrap();
            let ack_id = r.read_d().unwrap();
            let ack_eq = r.read_c().unwrap();
            assert_eq!((code, ack_id, ack_eq), (1, id as u32, ITEM_EQUIP_TEMPORARY as u8));
        }
    }
}
