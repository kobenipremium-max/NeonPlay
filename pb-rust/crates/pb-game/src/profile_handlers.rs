use crate::game_server::{GameManager, GameSession};
use crate::item_handlers::{
    create_character_with_pool, create_item_model, create_item_model_mem, debit_or_credit_money,
    debit_or_credit_money_handle, plus_point_ack, remove_inv_item_from_slice,
    resolve_cart_goods, CartItem,
};
use crate::packets::{
    create_chara_ack, inventory_get_info_ack, medal_info_ack, quest_get_info_ack, title_info_ack,
    RECORD_FIELDS,
};
use crate::room_model::{enforce_room_weapons, TEAM_FR};
use chrono::{TimeZone, Utc};
use deadpool_postgres::Pool;
use parking_lot::RwLock;
use pb_auth::meta_packets::{
    chara_block, equipment_data, equipment_data_chara, write_user_info_basic,
};
use pb_auth::packets::cs_write_u;
use pb_auth::{get_chara_info_ack, point_cash_ack, utf16_len};
use pb_db::is_reserved_nick;
use pb_proto_pb::packet::{Reader, Writer};
use pb_shared::{
    as_int, as_int64, as_str, as_u32, config_now, delete_db, delete_player_character,
    get_account_db, get_clan_db, new_stat, now_num64, parse_tz, query_maps, query_one_map,
    try_create_item, update1, update_db, update_player_character, Account, GoodsItem, ItemsModel,
    SqlParam, StatKind, ITEM_EQUIP_DURABLE, ITEM_EQUIP_PERMANENT,
};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

#[derive(Debug, Clone)]
pub struct TitleAwardEntry {
    pub title_id: i32,
    pub item: ItemsModel,
}

#[derive(Debug, Clone)]
pub struct RedeemTicket {
    pub token: String,
    pub kind: String,
    pub ticket_count: i32,
    pub player_ration: i32,
    pub gold: i32,
    pub cash: i32,
    pub tags: i32,
    pub rewards: Vec<i32>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TitleDef {
    pub id: i32,
    pub class_id: i32,
    pub ribbon: i32,
    pub ensign: i32,
    pub medal: i32,
    pub master: i32,
    pub rank: i32,
    pub slot: i32,
    pub req1: i32,
    pub req2: i32,
}

struct ProfileStaticData {
    loaded: bool,
    titles: HashMap<i32, TitleDef>,
    title_awards: Vec<TitleAwardEntry>,
    tickets: Vec<RedeemTicket>,
    nick_filters: Vec<String>,
    min_nick: i32,
    max_nick: i32,
}

static PROFILE_STORE: LazyLock<RwLock<ProfileStaticData>> = LazyLock::new(|| {
    RwLock::new(ProfileStaticData {
        loaded: false,
        titles: HashMap::new(),
        title_awards: Vec::new(),
        tickets: Vec::new(),
        nick_filters: Vec::new(),
        min_nick: 4,
        max_nick: 16,
    })
});

fn build_title_catalog() -> HashMap<i32, TitleDef> {
    let entries: &[TitleDef] = &[
        TitleDef { id: 1, class_id: 1, ribbon: 1, rank: 1, slot: 1, ..TitleDef::default() },
        TitleDef { id: 2, class_id: 1, ribbon: 2, rank: 2, slot: 1, req1: 1, ..TitleDef::default() },
        TitleDef { id: 3, class_id: 1, ribbon: 3, rank: 3, slot: 1, req1: 2, ..TitleDef::default() },
        TitleDef { id: 4, class_id: 1, ribbon: 4, rank: 4, slot: 1, req1: 3, ..TitleDef::default() },
        TitleDef { id: 5, class_id: 2, ensign: 2, master: 1, rank: 5, slot: 2, req1: 4, ..TitleDef::default() },
        TitleDef { id: 6, class_id: 4, ensign: 2, master: 2, rank: 5, slot: 2, req1: 4, ..TitleDef::default() },
        TitleDef { id: 7, class_id: 6, ensign: 2, master: 1, rank: 5, slot: 2, req1: 4, ..TitleDef::default() },
        TitleDef { id: 8, class_id: 2, ensign: 3, master: 1, rank: 8, slot: 2, req1: 5, ..TitleDef::default() },
        TitleDef { id: 9, class_id: 2, medal: 6, master: 2, rank: 12, slot: 2, req1: 8, ..TitleDef::default() },
        TitleDef { id: 10, class_id: 2, medal: 14, master: 4, rank: 17, slot: 2, req1: 9, ..TitleDef::default() },
        TitleDef { id: 11, class_id: 2, medal: 13, master: 3, rank: 21, slot: 3, req1: 10, req2: 28, ..TitleDef::default() },
        TitleDef { id: 12, class_id: 2, medal: 21, master: 6, rank: 26, slot: 3, req1: 11, ..TitleDef::default() },
        TitleDef { id: 13, class_id: 2, medal: 26, master: 7, rank: 31, slot: 3, req1: 11, ..TitleDef::default() },
        TitleDef { id: 14, class_id: 4, ensign: 9, master: 4, rank: 8, slot: 2, req1: 6, ..TitleDef::default() },
        TitleDef { id: 15, class_id: 4, ensign: 8, master: 2, rank: 12, slot: 2, req1: 14, ..TitleDef::default() },
        TitleDef { id: 16, class_id: 4, medal: 14, master: 4, rank: 17, slot: 2, req1: 15, ..TitleDef::default() },
        TitleDef { id: 17, class_id: 4, medal: 13, master: 3, rank: 21, slot: 3, req1: 16, req2: 32, ..TitleDef::default() },
        TitleDef { id: 18, class_id: 4, medal: 21, master: 6, rank: 26, slot: 2, req1: 17, ..TitleDef::default() },
        TitleDef { id: 19, class_id: 4, medal: 26, master: 3, rank: 31, slot: 3, req1: 18, ..TitleDef::default() },
        TitleDef { id: 20, class_id: 6, ensign: 6, master: 1, rank: 8, slot: 2, req1: 7, ..TitleDef::default() },
        TitleDef { id: 21, class_id: 6, medal: 20, master: 2, rank: 12, slot: 2, req1: 20, ..TitleDef::default() },
        TitleDef { id: 22, class_id: 6, medal: 20, master: 4, rank: 17, slot: 2, req1: 21, ..TitleDef::default() },
        TitleDef { id: 23, class_id: 6, ensign: 13, medal: 23, master: 21, rank: 21, slot: 3, req1: 22, req2: 42, ..TitleDef::default() },
        TitleDef { id: 24, class_id: 6, medal: 28, master: 6, rank: 26, slot: 3, req1: 23, ..TitleDef::default() },
        TitleDef { id: 25, class_id: 6, medal: 28, master: 7, rank: 31, slot: 3, req1: 24, ..TitleDef::default() },
        TitleDef { id: 26, class_id: 3, ensign: 6, medal: 1, rank: 8, slot: 2, req1: 5, ..TitleDef::default() },
        TitleDef { id: 27, class_id: 3, medal: 6, rank: 12, slot: 2, req1: 26, ..TitleDef::default() },
        TitleDef { id: 28, class_id: 3, ensign: 3, medal: 14, rank: 17, slot: 2, req1: 27, ..TitleDef::default() },
        TitleDef { id: 29, class_id: 3, medal: 12, master: 6, rank: 31, slot: 2, req1: 28, ..TitleDef::default() },
        TitleDef { id: 30, class_id: 5, ensign: 9, master: 1, rank: 8, slot: 2, req1: 6, ..TitleDef::default() },
        TitleDef { id: 31, class_id: 5, medal: 6, master: 2, rank: 12, slot: 2, req1: 30, ..TitleDef::default() },
        TitleDef { id: 32, class_id: 5, medal: 14, master: 3, rank: 17, slot: 2, req1: 31, ..TitleDef::default() },
        TitleDef { id: 33, class_id: 5, medal: 12, master: 4, rank: 26, slot: 2, req1: 32, ..TitleDef::default() },
        TitleDef { id: 34, class_id: 5, medal: 14, master: 6, rank: 31, slot: 2, req1: 33, ..TitleDef::default() },
        TitleDef { id: 35, class_id: 8, ensign: 6, master: 1, rank: 8, slot: 2, req1: 7, ..TitleDef::default() },
        TitleDef { id: 36, class_id: 8, medal: 8, master: 2, rank: 12, slot: 2, req1: 35, ..TitleDef::default() },
        TitleDef { id: 37, class_id: 8, ensign: 10, master: 4, rank: 17, slot: 2, req1: 36, ..TitleDef::default() },
        TitleDef { id: 38, class_id: 8, ensign: 13, master: 5, rank: 26, slot: 2, req1: 37, ..TitleDef::default() },
        TitleDef { id: 39, class_id: 8, medal: 15, master: 6, rank: 31, slot: 2, req1: 38, ..TitleDef::default() },
        TitleDef { id: 40, class_id: 7, medal: 6, master: 1, rank: 8, slot: 2, req1: 7, ..TitleDef::default() },
        TitleDef { id: 41, class_id: 7, medal: 7, master: 2, rank: 12, slot: 2, req1: 40, ..TitleDef::default() },
        TitleDef { id: 42, class_id: 7, ensign: 20, master: 3, rank: 17, slot: 2, req1: 41, ..TitleDef::default() },
        TitleDef { id: 43, class_id: 7, ensign: 12, master: 5, rank: 21, slot: 3, req1: 42, ..TitleDef::default() },
        TitleDef { id: 44, class_id: 7, medal: 15, master: 6, rank: 31, slot: 3, req1: 43, ..TitleDef::default() },
    ];
    let mut map = HashMap::with_capacity(entries.len());
    for e in entries {
        map.insert(e.id, *e);
    }
    map
}

static DEFAULT_TITLE_CATALOG: LazyLock<HashMap<i32, TitleDef>> =
    LazyLock::new(build_title_catalog);

fn default_title_awards(id: i32) -> Vec<ItemsModel> {
    match id {
        13 => vec![ItemsModel::new(2700014, "Beret Title Assault", ITEM_EQUIP_PERMANENT, 1)],
        19 => vec![ItemsModel::new(2700016, "Beret Title Sniper", ITEM_EQUIP_PERMANENT, 1)],
        25 => vec![ItemsModel::new(2700017, "Beret Title Submachine", ITEM_EQUIP_PERMANENT, 1)],
        34 => vec![ItemsModel::new(2700015, "Beret Title Handgun", ITEM_EQUIP_PERMANENT, 1)],
        39 => vec![ItemsModel::new(2700018, "Beret Title Shotgun", ITEM_EQUIP_PERMANENT, 1)],
        _ => Vec::new(),
    }
}

pub async fn load_profile_data(mgr: &GameManager) {
    let pool = mgr.db_pool();
    let mut titles = HashMap::new();
    let mut awards = Vec::new();
    let mut tickets = Vec::new();

    if let Some(pool) = pool {
        if let Ok(rows) = query_maps(pool, "SELECT * FROM system_titles", &[]).await {
            for x in rows {
                let id = as_int(x.get("id"));
                if id <= 0 {
                    continue;
                }
                titles.insert(
                    id,
                    TitleDef {
                        id,
                        class_id: as_int(x.get("class_id")),
                        ribbon: as_int(x.get("ribbon")),
                        ensign: as_int(x.get("ensign")),
                        medal: as_int(x.get("medal")),
                        master: as_int(x.get("master_medal")),
                        rank: as_int(x.get("rank")),
                        slot: as_int(x.get("slot")),
                        req1: as_int(x.get("req_title_1")),
                        req2: as_int(x.get("req_title_2")),
                    },
                );
            }
        }
        if let Ok(rows) = query_maps(
            pool,
            "SELECT title_id, item_id, item_count, equip_type, item_name FROM system_title_awards ORDER BY title_id ASC, ordinal ASC",
            &[],
        )
        .await
        {
            for x in rows {
                awards.push(TitleAwardEntry {
                    title_id: as_int(x.get("title_id")),
                    item: ItemsModel::new(
                        as_int(x.get("item_id")),
                        as_str(x.get("item_name")),
                        as_int(x.get("equip_type")),
                        as_u32(x.get("item_count")),
                    ),
                });
            }
        }
        if let Ok(rows) = query_maps(
            pool,
            "SELECT token, type, ticket_count, player_ration, gold_reward, cash_reward, tags_reward FROM system_redeem_codes ORDER BY token ASC",
            &[],
        )
        .await
        {
            for x in rows {
                let mut pr = as_int(x.get("player_ration"));
                if pr <= 0 {
                    pr = 1;
                }
                tickets.push(RedeemTicket {
                    token: as_str(x.get("token")),
                    kind: as_str(x.get("type")),
                    ticket_count: as_int(x.get("ticket_count")),
                    player_ration: pr,
                    gold: as_int(x.get("gold_reward")),
                    cash: as_int(x.get("cash_reward")),
                    tags: as_int(x.get("tags_reward")),
                    rewards: Vec::new(),
                });
            }
            if let Ok(rw_rows) = query_maps(
                pool,
                "SELECT token, type, good_id FROM system_redeem_code_rewards ORDER BY token ASC, ordinal ASC",
                &[],
            )
            .await
            {
                for x in rw_rows {
                    let tk_tok = as_str(x.get("token"));
                    let tk_typ = as_str(x.get("type"));
                    let gid = as_int(x.get("good_id"));
                    for tk in &mut tickets {
                        if tk.token == tk_tok && tk.kind == tk_typ {
                            tk.rewards.push(gid);
                        }
                    }
                }
            }
        }
    }

    let mut filters = Vec::new();
    let mut min_n = 4i32;
    let mut max_n = 16i32;
    if !mgr.cfg.config_dir.as_os_str().is_empty() {
        let p = mgr.cfg.config_dir.join("Filters").join("Nicks.txt");
        if let Ok(raw) = std::fs::read_to_string(p) {
            for line in raw.lines() {
                let t = line.trim();
                if !t.is_empty() {
                    filters.push(t.to_string());
                }
            }
        }
        if mgr.cfg.min_user_size > 0 {
            min_n = mgr.cfg.min_user_size;
        }
        if mgr.cfg.max_user_size >= min_n {
            max_n = mgr.cfg.max_user_size;
        }
        if max_n < min_n {
            max_n = 16;
        }
    }

    let mut store = PROFILE_STORE.write();
    if !titles.is_empty() {
        store.titles = titles;
        store.loaded = true;
    }
    store.title_awards = awards;
    store.tickets = tickets;
    store.nick_filters = filters;
    store.min_nick = min_n;
    store.max_nick = max_n;
}

pub fn lookup_title_def(id: i32) -> Option<TitleDef> {
    {
        let store = PROFILE_STORE.read();
        if store.loaded && !store.titles.is_empty() {
            return store.titles.get(&id).copied();
        }
    }
    DEFAULT_TITLE_CATALOG.get(&id).copied()
}

pub fn title_awards_for(id: i32) -> Vec<ItemsModel> {
    let mut out = {
        let store = PROFILE_STORE.read();
        store
            .title_awards
            .iter()
            .filter(|a| a.title_id == id && a.item.id > 0)
            .map(|a| a.item.clone())
            .collect::<Vec<_>>()
    };
    if out.is_empty() {
        out = default_title_awards(id);
    }
    out
}

/// Backfills missing permanent title award items (e.g. Major berets) for unlocked titles.
/// Caller owns `&mut Account`.
pub async fn ensure_owned_title_awards_locked<Z: chrono::TimeZone>(
    mgr: &GameManager,
    a: &mut Account,
    now: &chrono::DateTime<Z>,
) -> Vec<ItemsModel> {
    let pool = mgr.db_pool();
    let shop = Some(mgr.shop.as_ref());
    let mut granted = Vec::new();
    for tid in 1..=44 {
        if (a.title.flags & (1u64 << (tid as u32))) == 0 {
            continue;
        }
        for mut aw in title_awards_for(tid) {
            if aw.id <= 0 {
                continue;
            }
            if a.inventory.get_item(aw.id).is_some() {
                continue;
            }
            if create_item_model(pool, shop, now, &mut aw, a).await {
                granted.push(aw);
            }
        }
    }
    granted
}

pub fn ensure_owned_title_awards_sync<Z: chrono::TimeZone>(
    mgr: &GameManager,
    a: &mut Account,
    now: &chrono::DateTime<Z>,
) -> Vec<ItemsModel> {
    let shop = Some(mgr.shop.as_ref());
    let mut granted = Vec::new();
    for tid in 1..=44 {
        if (a.title.flags & (1u64 << (tid as u32))) == 0 {
            continue;
        }
        for mut aw in title_awards_for(tid) {
            if aw.id <= 0 || a.inventory.get_item(aw.id).is_some() {
                continue;
            }
            if create_item_model_mem(shop, now, &mut aw, a) {
                granted.push(aw);
            }
        }
    }
    if !granted.is_empty() {
        if let Some(pool) = mgr.db_pool().cloned() {
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                let shop_arc = Arc::clone(&mgr.shop);
                let mut acc_snap = a.clone();
                let to_persist = granted.clone();
                let tz = parse_tz("UTC");
                let tz_now = tz.from_utc_datetime(&now.naive_utc());
                rt.spawn(async move {
                    for mut item in to_persist {
                        let _ = try_create_item(&pool, Some(&shop_arc), &tz_now, &mut item, &mut acc_snap).await;
                    }
                });
            }
        }
    }
    granted
}

// ---- Characters 6145 / 6151 ----

pub async fn handle_character_create(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    if r.read_c().is_err() {
        return;
    }
    let Ok(name_len) = r.read_c() else {
        return;
    };
    let Ok(name) = r.read_u(usize::from(name_len) * 2) else {
        return;
    };
    if r.read_c().is_err() {
        return;
    }
    let Ok(good_id) = r.read_d() else {
        return;
    };
    let Ok(buy_type) = r.read_c() else {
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

    let (inv_len, chara_len, gold, cash) = {
        let p = acc_arc.lock();
        (
            p.inventory.items.len(),
            p.character.characters.len(),
            p.gold,
            p.cash,
        )
    };
    if inv_len >= 1500 || chara_len >= 150 {
        sess.send_packet(&create_chara_ack(0x8000_10b9, 0, None, None));
        return;
    }
    let (goods, total_gold, total_cash, ok) = resolve_cart_goods(
        &mgr.shop,
        &[CartItem {
            good_id: good_id as i32,
            buy_type: i32::from(buy_type),
        }],
    );
    if !ok || goods.is_empty() || goods[0].item.id <= 0 {
        sess.send_packet(&create_chara_ack(0x8000_1017, 0, None, None));
        return;
    }
    if total_gold > gold || total_cash > cash {
        sess.send_packet(&create_chara_ack(0x8000_1018, 0, None, None));
        return;
    }
    if (total_gold > 0 || total_cash > 0)
        && !debit_or_credit_money_handle(pool, &acc_arc, -total_gold, -total_cash, 0).await
    {
        let err_code = {
            let p = acc_arc.lock();
            if total_gold > p.gold || total_cash > p.cash {
                0x8000_1018
            } else {
                0x8000_1019
            }
        };
        sess.send_packet(&create_chara_ack(err_code, 0, None, None));
        return;
    }

    let mut acc = acc_arc.lock().clone();
    let mut model = goods[0].item.clone();
    let mut inv_pkt = Vec::new();
    let chara_pkt = if create_item_model(pool, Some(&mgr.shop), &now, &mut model, &mut acc).await {
        inv_pkt = inventory_get_info_ack(0, &acc, &[model.clone()]);
        if let Some(ch) = create_character_with_pool(pool, &now, &mut acc, &model, &name).await {
            create_chara_ack(0, 1, Some(&ch), Some(&acc))
        } else {
            create_chara_ack(0x8000_0000, 255, None, None)
        }
    } else {
        create_chara_ack(0x8000_0000, 255, None, None)
    };
    {
        let mut p = acc_arc.lock();
        p.inventory = acc.inventory;
        p.character = acc.character;
    }
    if !inv_pkt.is_empty() {
        sess.send_packet(&inv_pkt);
    }
    if !chara_pkt.is_empty() {
        sess.send_packet(&chara_pkt);
    }
}

pub async fn handle_character_delete(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(slot_idx) = r.read_c() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if sess.is_loading() {
        return;
    }
    let pool = mgr.db_pool();

    let (player_id, ch_opt, it_opt, chara_count) = {
        let p = acc_arc.lock();
        let ch = p.character.get_character_slot(i32::from(slot_idx)).cloned();
        let it = ch
            .as_ref()
            .and_then(|c| p.inventory.get_item(c.id).cloned());
        (p.player_id, ch, it, p.character.characters.len())
    };
    let (Some(ch), Some(it)) = (ch_opt, it_opt) else {
        let mut w = Writer::new(8);
        w.write_h(6152).write_d(0x8000_10a7);
        sess.send_packet(&w.into_bytes());
        return;
    };
    if chara_count <= 2 {
        let mut w = Writer::new(8);
        w.write_h(6152).write_d(0x8000_10a7);
        sess.send_packet(&w.into_bytes());
        return;
    }
    if let Some(pool) = pool {
        let ok_c = delete_player_character(pool, ch.object_id, player_id).await;
        let ok_i = delete_db(
            pool,
            "player_items",
            "object_id",
            &[it.object_id],
            "owner_id",
            SqlParam::I64(player_id),
        )
        .await;
        if !ok_c || !ok_i {
            let mut w = Writer::new(8);
            w.write_h(6152).write_d(0x8000_10a7);
            sess.send_packet(&w.into_bytes());
            return;
        }
    }

    let slot_updates: Vec<(i32, i64)> = {
        let mut p = acc_arc.lock();
        p.character
            .characters
            .retain(|x| x.object_id != ch.object_id);
        remove_inv_item_from_slice(&mut p, it.object_id);
        let mut ups = Vec::new();
        for (i, x) in p.character.characters.iter_mut().enumerate() {
            let idx = i as i32;
            if x.slot != idx {
                x.slot = idx;
                ups.push((idx, x.object_id));
            }
        }
        ups
    };
    if let Some(pool) = pool {
        for (idx, oid) in slot_updates {
            update_player_character(pool, idx, oid, player_id).await;
        }
    }

    let (ack_pkt, skip_ack, chara_info_pkt) = {
        let p = acc_arc.lock();
        let mut typ = (it.id % 100_000) / 1000;
        if (632_001..=632_999).contains(&it.id) {
            typ = 1;
        }
        if (664_001..=664_999).contains(&it.id) {
            typ = 2;
        }
        let mut w = Writer::new(16);
        w.write_h(6152)
            .write_d(0)
            .write_c(slot_idx)
            .write_d(it.object_id as u32);
        let mut skip_ack = false;
        if typ == 1 || typ == 2 {
            let eq_id = if typ == 2 {
                p.equipment.chara_blue_id
            } else {
                p.equipment.chara_red_id
            };
            if let Some(eq) = p.character.get_character(eq_id) {
                w.write_d(eq.slot as u32);
            } else {
                skip_ack = true;
            }
        }
        (w.into_bytes(), skip_ack, get_chara_info_ack(&p))
    };

    if !skip_ack {
        sess.send_packet(&ack_pkt);
    }
    sess.send_packet(&chara_info_pkt);
}

// ---- 3596 Room Player Info / 2350 RecordInfoDB / 2414 DailyRecord ----

pub fn write_record_blocks(w: &mut Writer, a: &Account) {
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
    for s in [season, basic] {
        for f in RECORD_FIELDS {
            w.write_d(s.get(f).copied().unwrap_or(0) as u32);
        }
    }
}

pub async fn handle_room_player_info(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(slot_idx) = r.read_d() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let rm_opt = {
        let p = acc_arc.lock();
        mgr.room_of(&p)
    };
    let Some(rm) = rm_opt else {
        return;
    };

    let (t_handle, stage, weapons_flag, slot_team_opt) = {
        let g = rm.lock();
        let t_handle = g
            .get_slot(slot_idx as i32)
            .filter(|s| s.player_id > 0)
            .and_then(|s| mgr.get_account(s.player_id));
        let st = t_handle.as_ref().and_then(|ta| {
            let t_slot_id = ta.lock().slot_id;
            g.get_slot(t_slot_id)
                .map(|ts| g.validate_team(ts.team, ts.team))
        });
        (t_handle, g.stage, g.weapons_flag, st)
    };
    let Some(t_arc) = t_handle else {
        return;
    };

    let pkt = {
        let t = t_arc.lock();
        let inv = Some(&t.inventory);
        let e = &t.equipment;
        let mut w = Writer::new(480);
        w.write_h(3597)
            .write_h(0)
            .write_d(0)
            .write_b(&equipment_data_chara(inv, e.accessory_id));
        write_record_blocks(&mut w, &t);
        w.write_c(3)
            .write_b(&equipment_data_chara(inv, e.dino_item))
            .write_b(&equipment_data_chara(inv, e.spray_id))
            .write_b(&equipment_data_chara(inv, e.name_card_id));
        let chara = match slot_team_opt {
            Some(st) if st == TEAM_FR => e.chara_red_id,
            Some(_) => e.chara_blue_id,
            None => 0,
        };
        let mut blocks = chara_block(&t, chara);
        if slot_team_opt.is_none() {
            blocks[8] = [0u8; 8];
        }
        let owned: Vec<i32> = t
            .inventory
            .items
            .iter()
            .filter(|it| it.equip != ITEM_EQUIP_DURABLE)
            .map(|it| it.id)
            .collect();
        let wep = enforce_room_weapons(
            [
                e.weapon_primary,
                e.weapon_secondary,
                e.weapon_melee,
                e.weapon_explosive,
                e.weapon_special,
            ],
            &owned,
            weapons_flag,
            stage,
        );
        for (i, wid) in wep.iter().enumerate() {
            blocks[i] = equipment_data_chara(inv, *wid);
        }
        for b in blocks {
            w.write_b(&b);
        }
        w.write_c(3).zeros(3);
        let _ = write_user_info_basic(&mut w, &t, &t.clan, true);
        w.write_c(0).write_c(0);
        w.into_bytes()
    };
    sess.send_packet(&pkt);
}

pub async fn handle_record_info_db(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(target_id) = r.read_q() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let self_id = acc_arc.lock().player_id;
    if target_id <= 0 || target_id == self_id {
        return;
    }

    let pkt = if let Some(t_arc) = mgr.get_account(target_id) {
        let t = t_arc.lock();
        let mut w = Writer::new(100);
        w.write_h(2351);
        write_record_blocks(&mut w, &t);
        w.into_bytes()
    } else if let Some(pool) = mgr.db_pool() {
        let Ok(Some(t)) = get_account_db(
            pool,
            "player_id",
            SqlParam::I64(target_id),
            4,
            false,
            Utc::now(),
        )
        .await
        else {
            return;
        };
        let mut w = Writer::new(100);
        w.write_h(2351);
        write_record_blocks(&mut w, &t);
        w.into_bytes()
    } else {
        return;
    };
    sess.send_packet(&pkt);
}

pub async fn handle_daily_record(sess: &Arc<GameSession>) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let pkt = {
        let p = acc_arc.lock();
        let d = &p.statistic.daily;
        let ev = &p.event;
        let mut w = Writer::new(64);
        w.write_h(2415)
            .write_h(d.get("matches").copied().unwrap_or(0) as u16)
            .write_h(d.get("matchWins").copied().unwrap_or(0) as u16)
            .write_h(d.get("matchLoses").copied().unwrap_or(0) as u16)
            .write_h(d.get("matchDraws").copied().unwrap_or(0) as u16)
            .write_h(d.get("killsCount").copied().unwrap_or(0) as u16)
            .write_h(d.get("headshotsCount").copied().unwrap_or(0) as u16)
            .write_h(d.get("deathsCount").copied().unwrap_or(0) as u16)
            .write_d(d.get("expGained").copied().unwrap_or(0) as u32)
            .write_d(d.get("pointGained").copied().unwrap_or(0) as u32)
            .write_d(d.get("playtime").copied().unwrap_or(0) as u32)
            .write_c(ev.last_playtime_finish as u8)
            .write_d(ev.last_playtime_value as u32)
            .write_h(0)
            .write_d(0)
            .write_d(0)
            .write_c(0)
            .write_d(0);
        w.into_bytes()
    };
    sess.send_packet(&pkt);
}

// ---- 2422 / 2424 / 2425 / 2426 User Detail -> 2438 (+2427) & 2447 -> 2448 ----

pub fn user_detail_ack(err_code: u32, a: Option<&Account>) -> Vec<u8> {
    let mut w = Writer::new(2330);
    w.write_h(2438).write_h(0).write_d(err_code);
    let Some(a) = a else {
        return w.into_bytes();
    };
    if err_code != 0 {
        return w.into_bytes();
    }
    let def_season = new_stat(StatKind::Season);
    let s = if a.statistic.season.is_empty() {
        &def_season
    } else {
        &a.statistic.season
    };
    w.zeros(12).write_i64(a.player_id);
    let _ = cs_write_u(&mut w, &a.nickname, 66);
    let _ = cs_write_u(&mut w, &a.clan.name, 34);
    w.write_d(a.clan.logo)
        .write_c(a.clan.effect as u8)
        .write_c(0)
        .write_d(0)
        .write_d(0);
    for f in [
        "matches",
        "matchWins",
        "matchDraws",
        "matchLoses",
        "escapesCount",
        "killsCount",
        "deathsCount",
        "headshotsCount",
        "assistsCount",
        "mvpCount",
    ] {
        w.write_d(s.get(f).copied().unwrap_or(0) as u32);
    }
    w.zeros(270)
        .write_c(a.nick_color as u8)
        .write_c(0)
        .write_c(0)
        .write_h(a.bonus.crosshair_color as u16)
        .write_h(a.bonus.muzzle_color as u16)
        .zeros(19)
        .write_c(a.bonus.nick_border_color as u8)
        .write_d(a.bonus.fake_rank as u32)
        .write_d(a.bonus.fake_rank as u32)
        .zeros(1840);
    w.into_bytes()
}

pub async fn handle_user_detail(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    op: u16,
    r: &mut Reader<'_>,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let now_utc = now.with_timezone(&Utc);
    let pool = mgr.db_pool();

    match op {
        2422 => {
            let Ok(sid) = r.read_d() else {
                return;
            };
            if let Some(t_arc) = mgr.find_real_by_session_id(sid) {
                let pkt = {
                    let t = t_arc.lock();
                    user_detail_ack(0, Some(&t))
                };
                sess.send_packet(&pkt);
            }
        }
        2424 => {
            let Ok(slot_idx) = r.read_d() else {
                return;
            };
            let rm_opt = {
                let p = acc_arc.lock();
                mgr.room_of(&p)
            };
            if let Some(rm) = rm_opt {
                let t_handle = {
                    let g = rm.lock();
                    g.get_slot(slot_idx as i32)
                        .filter(|s| s.player_id > 0)
                        .and_then(|s| mgr.get_account(s.player_id))
                };
                if let Some(t_arc) = t_handle {
                    let pkt = {
                        let t = t_arc.lock();
                        user_detail_ack(0, Some(&t))
                    };
                    sess.send_packet(&pkt);
                }
            }
        }
        2425 => {
            let Ok(pid) = r.read_q() else {
                return;
            };
            let (self_id, self_nick) = {
                let p = acc_arc.lock();
                (p.player_id, p.nickname.clone())
            };
            let target_opt: Option<Account> = if pid > 0 && pid != self_id {
                if let Some(t_arc) = mgr.get_account(pid) {
                    Some(t_arc.lock().clone())
                } else if let Some(pool) = pool {
                    if let Ok(Some(mut t)) =
                        get_account_db(pool, "player_id", SqlParam::I64(pid), 20, false, now_utc)
                            .await
                    {
                        if t.clan_id > 0 {
                            t.clan = get_clan_db(pool, t.clan_id).await;
                        }
                        Some(t)
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };

            if let Some(t) = target_opt.filter(|_| !self_nick.is_empty()) {
                sess.send_packet(&user_detail_ack(0, Some(&t)));
                let mut w = Writer::new(8);
                w.write_h(2427).write_h(0).write_d(0);
                sess.send_packet(&w.into_bytes());
            } else {
                let mut w = Writer::new(8);
                w.write_h(2427).write_h(0).write_d(0x8000_1803);
                sess.send_packet(&w.into_bytes());
            }
        }
        2426 => {
            let Ok(nick_raw) = r.read_u(66) else {
                return;
            };
            let nick = nick_raw.trim().to_string();
            let self_nick = {
                let mut p = acc_arc.lock();
                if p.duration_since("findUser", now_utc) < 1.0 {
                    return;
                }
                p.find_player = nick.clone();
                p.touch("findUser", now_utc);
                p.nickname.clone()
            };
            if !nick.is_empty() && !nick.eq_ignore_ascii_case(&self_nick) {
                let target_opt: Option<Account> =
                    if let Some(t_arc) = mgr.find_real_account_by_nick(&nick).await {
                        let mut t = t_arc.lock().clone();
                        if t.clan_id > 0 && t.clan.id == 0 {
                            if let Some(pool) = pool {
                                t.clan = get_clan_db(pool, t.clan_id).await;
                            }
                        }
                        Some(t)
                    } else if let Some(pool) = pool {
                        if let Ok(Some(mut t)) = get_account_db(
                            pool,
                            "nickname",
                            SqlParam::Str(nick.clone()),
                            20,
                            false,
                            now_utc,
                        )
                        .await
                        {
                            if t.clan_id > 0 {
                                t.clan = get_clan_db(pool, t.clan_id).await;
                            }
                            Some(t)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                if let Some(t) = target_opt {
                    acc_arc.lock().find_player = t.nickname.clone();
                    sess.send_packet(&user_detail_ack(0, Some(&t)));
                }
            }
        }
        _ => {}
    }
}

pub async fn handle_user_subtask(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(sid) = r.read_d() else {
        return;
    };
    let Some(t_arc) = mgr.find_real_by_session_id(sid) else {
        return;
    };
    let t_sid = t_arc.lock().session_id;
    let mut w = Writer::new(16);
    w.write_h(2448)
        .write_h(0)
        .write_d(0)
        .write_c(0)
        .write_d(t_sid);
    sess.send_packet(&w.into_bytes());
}

// ---- Nickname 1061/1063/1064 check (read-only) & 2326 create/change ----

async fn nick_taken(pool: Option<&Pool>, nick: &str, exclude_pid: i64) -> bool {
    if nick.is_empty() {
        return true;
    }
    let Some(pool) = pool else {
        return false;
    };
    let Ok(Some(row)) = query_one_map(
        pool,
        "SELECT COUNT(*) AS n FROM accounts WHERE LOWER(nickname)=LOWER($1) AND player_id<>$2",
        &[&nick, &exclude_pid],
    )
    .await
    else {
        return false;
    };
    as_int(row.get("n")) > 0
}

pub fn is_nick_filtered(nick: &str) -> bool {
    let lower = nick.to_lowercase();
    let store = PROFILE_STORE.read();
    for f in &store.nick_filters {
        if lower.contains(&f.to_lowercase()) {
            return true;
        }
    }
    false
}

pub async fn handle_check_nick(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    op: u16,
    r: &mut Reader<'_>,
) {
    let nick_raw = match r.read_u(66) {
        Ok(s) => s,
        Err(_) => {
            let rem = r.remaining();
            r.read_u(rem).unwrap_or_default()
        }
    };
    let nick = nick_raw.trim();
    let pool = mgr.db_pool();

    let mut err_code = 0u32;
    if op == 1061 {
        if nick_taken(pool, nick, 0).await {
            err_code = 0x8000_0113;
        }
        let mut w = Writer::new(8);
        w.write_h(1065).write_d(err_code);
        sess.send_packet(&w.into_bytes());
        return;
    }

    let (min_n, max_n) = {
        let s = PROFILE_STORE.read();
        (s.min_nick, s.max_nick)
    };
    let rn = nick.chars().count() as i32;
    if nick.is_empty() || rn < min_n || rn > max_n || is_reserved_nick(nick) || is_nick_filtered(nick) {
        let mut w = Writer::new(8);
        w.write_h(1065).write_d(0x8000_0000);
        sess.send_packet(&w.into_bytes());
        return;
    }
    if nick_taken(pool, nick, 0).await {
        err_code = 0x8000_0113;
    }
    let mut w = Writer::new(8);
    w.write_h(1065).write_d(err_code);
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_create_nick(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(n_len) = r.read_c() else {
        return;
    };
    let nick_raw = match r.read_u(usize::from(n_len) * 2) {
        Ok(s) => s,
        Err(_) => {
            let rem = r.remaining();
            r.read_u(rem).unwrap_or_default()
        }
    };
    let nick = nick_raw.trim().to_string();
    let Some(acc_arc) = sess.account() else {
        return;
    };

    let send_err = |code: u32| {
        let mut w = Writer::new(8);
        w.write_h(2327).write_h(0).write_d(code);
        sess.send_packet(&w.into_bytes());
    };

    let (min_n, max_n) = {
        let s = PROFILE_STORE.read();
        (s.min_nick, s.max_nick)
    };
    let rn = nick.chars().count() as i32;
    let (player_id, old_nick) = {
        let p = acc_arc.lock();
        (p.player_id, p.nickname.clone())
    };
    if !old_nick.is_empty() || rn < min_n || rn > max_n {
        send_err(0x8000_0113);
        return;
    }
    if is_reserved_nick(&nick) || is_nick_filtered(&nick) {
        send_err(0x8000_1013);
        return;
    }
    let pool = mgr.db_pool();
    if nick_taken(pool, &nick, player_id).await {
        send_err(0x8000_0113);
        return;
    }
    let now = config_now(Some(&mgr.cfg));
    if let Some(pool) = pool {
        if !update1(
            pool,
            "accounts",
            "nickname",
            SqlParam::Str(nick.clone()),
            "player_id",
            SqlParam::I64(player_id),
        )
        .await
        {
            send_err(0x8000_1013);
            return;
        }
        if let Ok(client) = pool.get().await {
            let ch_date = now_num64(&now, "yyMMddHHmm");
            let _ = client
                .execute(
                    "INSERT INTO base_nick_history(owner_id, old_nick, new_nick, change_date, motive) VALUES($1, $2, $3, $4, $5)",
                    &[&player_id, &old_nick, &nick, &ch_date, &"First nick choosed"],
                )
                .await;
        }
    }

    let mut acc = acc_arc.lock().clone();
    acc.nickname = nick.clone();
    let mut init_pkts = Vec::new();
    let static_snap = mgr.data.snapshot();

    for b in &static_snap.basics {
        if b.id / 100_000 == 6 && acc.character.get_character(b.id).is_none() {
            let mut m = b.clone();
            if create_item_model(pool, Some(&mgr.shop), &now, &mut m, &mut acc).await {
                init_pkts.push(inventory_get_info_ack(0, &acc, &[m.clone()]));
                if let Some(ch) =
                    create_character_with_pool(pool, &now, &mut acc, &m, &m.name).await
                {
                    init_pkts.push(create_chara_ack(0, 3, Some(&ch), Some(&acc)));
                }
            }
        }
    }
    for a in &static_snap.awards {
        let mut m = a.clone();
        if create_item_model(pool, Some(&mgr.shop), &now, &mut m, &mut acc).await {
            init_pkts.push(inventory_get_info_ack(0, &acc, &[m.clone()]));
            if a.id / 100_000 == 6 && acc.character.get_character(a.id).is_none() {
                if let Some(ch) =
                    create_character_with_pool(pool, &now, &mut acc, &m, &m.name).await
                {
                    init_pkts.push(create_chara_ack(0, 3, Some(&ch), Some(&acc)));
                }
            }
        }
    }

    let un = utf16_len(&nick);
    let mut w = Writer::new(64 + un * 2);
    w.write_h(2327)
        .write_h(0)
        .write_d(0)
        .write_c(1)
        .write_b(&equipment_data(Some(&acc.inventory), acc.equipment.dino_item))
        .write_c((un * 2) as u8);
    w.write_u(&nick, un * 2);
    let ack_pkt = w.into_bytes();
    let plus_pkt = plus_point_ack(acc.gold, acc.gold);
    let quest_pkt = quest_get_info_ack(Some(&mgr.data), &acc.mission);

    {
        let mut p = acc_arc.lock();
        p.nickname = acc.nickname;
        p.inventory = acc.inventory;
        p.character = acc.character;
    }

    for pkt in init_pkts {
        sess.send_packet(&pkt);
    }
    sess.send_packet(&ack_pkt);
    sess.send_packet(&plus_pkt);
    if !quest_pkt.is_empty() {
        sess.send_packet(&quest_pkt);
    }
    let mut w1810 = Writer::new(8);
    w1810.write_h(1810).write_c(0);
    sess.send_packet(&w1810.into_bytes());
}

// ---- Titles 2376 / 2378 / 2380 ----

pub async fn title_change_on_account<Z: chrono::TimeZone>(
    pool: Option<&Pool>,
    shop: Option<&crate::game_server::GameManager>,
    now: &chrono::DateTime<Z>,
    p: &mut Account,
    tid: i32,
) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let def_opt = lookup_title_def(tid);
    let mut err_code = 0u32;
    let mut award_items = Vec::new();

    match def_opt {
        Some(def) if (1..=44).contains(&tid) => {
            let bit = 1u64 << (tid as u32);
            let has = |id: i32| id <= 0 || (p.title.flags & (1u64 << (id as u32))) != 0;
            if (p.title.flags & bit) != 0 {
                err_code = 0x8000_1082;
            } else if p.get_rank() < def.rank
                || !has(def.req1)
                || !has(def.req2)
                || p.ribbon < def.ribbon
                || p.ensign < def.ensign
                || p.medal < def.medal
                || p.master_medal < def.master
            {
                err_code = 0x8000_1083;
            } else {
                p.ribbon -= def.ribbon;
                p.ensign -= def.ensign;
                p.medal -= def.medal;
                p.master_medal -= def.master;
                p.title.flags |= bit;
                if def.slot > p.title.slots {
                    p.title.slots = def.slot;
                }
                let shop_ref = shop.map(|m| m.shop.as_ref());
                for mut m in title_awards_for(tid) {
                    if create_item_model(pool, shop_ref, now, &mut m, p).await {
                        award_items.push(m);
                    }
                }
                if let Some(pool) = pool {
                    update_db(
                        pool,
                        "player_titles",
                        "owner_id",
                        SqlParam::I64(p.player_id),
                        &["flags", "slots"],
                        &[
                            SqlParam::I64(p.title.flags as i64),
                            SqlParam::I32(p.title.slots),
                        ],
                    )
                    .await;
                    update_db(
                        pool,
                        "accounts",
                        "player_id",
                        SqlParam::I64(p.player_id),
                        &["ribbon", "ensign", "medal", "master_medal"],
                        &[
                            SqlParam::I32(p.ribbon),
                            SqlParam::I32(p.ensign),
                            SqlParam::I32(p.medal),
                            SqlParam::I32(p.master_medal),
                        ],
                    )
                    .await;
                }
            }
        }
        _ => {
            err_code = 0x8000_1083;
        }
    }

    if err_code == 0 && !award_items.is_empty() {
        out.push(inventory_get_info_ack(0, p, &award_items));
    }
    let mut w2377 = Writer::new(12);
    w2377
        .write_h(2377)
        .write_d(err_code)
        .write_d(p.title.slots as u32);
    out.push(w2377.into_bytes());
    if err_code == 0 {
        out.push(medal_info_ack(p));
        out.push(title_info_ack(p));
    }
    out
}

pub async fn handle_title_change(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(title_id) = r.read_c() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let now = config_now(Some(&mgr.cfg));
    let pool = mgr.db_pool();

    let mut acc = acc_arc.lock().clone();
    let pkts =
        title_change_on_account(pool, Some(mgr), &now, &mut acc, i32::from(title_id)).await;
    {
        let mut p = acc_arc.lock();
        p.ribbon = acc.ribbon;
        p.ensign = acc.ensign;
        p.medal = acc.medal;
        p.master_medal = acc.master_medal;
        p.title = acc.title;
        p.inventory = acc.inventory;
    }
    for pkt in pkts {
        sess.send_packet(&pkt);
    }
}

pub async fn title_equip_on_account(
    pool: Option<&Pool>,
    p: &mut Account,
    slot_idx: u8,
    title_id: u8,
) -> Vec<u8> {
    let tid = i32::from(title_id);
    let def_opt = lookup_title_def(tid);
    let mut err_code = 0u32;

    if i32::from(slot_idx) >= 3
        || i32::from(slot_idx) >= p.title.slots
        || def_opt.is_none()
        || !(1..=44).contains(&tid)
        || (p.title.flags & (1u64 << (tid as u32))) == 0
    {
        err_code = 0x8000_1083;
    } else if let Some(def) = def_opt {
        let eq = [p.title.equiped1, p.title.equiped2, p.title.equiped3];
        for (i, &cur) in eq.iter().enumerate() {
            if cur == tid {
                err_code = 0x8000_1084;
                break;
            }
            if i != usize::from(slot_idx) && cur > 0 {
                if let Some(cur_def) = lookup_title_def(cur) {
                    if cur_def.class_id == def.class_id {
                        err_code = 0x8000_1085;
                        break;
                    }
                }
            }
        }
        if err_code == 0 {
            match slot_idx {
                0 => p.title.equiped1 = tid,
                1 => p.title.equiped2 = tid,
                2 => p.title.equiped3 = tid,
                _ => {}
            }
            if let Some(pool) = pool {
                update_db(
                    pool,
                    "player_titles",
                    "owner_id",
                    SqlParam::I64(p.player_id),
                    &["equip_slot1", "equip_slot2", "equip_slot3"],
                    &[
                        SqlParam::I32(p.title.equiped1),
                        SqlParam::I32(p.title.equiped2),
                        SqlParam::I32(p.title.equiped3),
                    ],
                )
                .await;
            }
        }
    }

    let mut w = Writer::new(10);
    w.write_h(2379)
        .write_d(err_code)
        .write_c(slot_idx)
        .write_c(title_id);
    w.into_bytes()
}

pub async fn handle_title_equip(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(slot_idx) = r.read_c() else {
        return;
    };
    let Ok(title_id) = r.read_c() else {
        return;
    };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let pool = mgr.db_pool();

    let mut acc = acc_arc.lock().clone();
    let pkt = title_equip_on_account(pool, &mut acc, slot_idx, title_id).await;
    acc_arc.lock().title = acc.title;
    sess.send_packet(&pkt);
}

pub async fn title_release_on_account(
    pool: Option<&Pool>,
    p: &mut Account,
    slot_idx: u8,
    tid: i32,
) -> (Vec<u8>, bool) {
    let cur = [p.title.equiped1, p.title.equiped2, p.title.equiped3][usize::from(slot_idx)];
    let mut err_code = 0u32;
    let mut unequipped_beret = false;

    let col = match slot_idx {
        0 => "equip_slot1",
        1 => "equip_slot2",
        _ => "equip_slot3",
    };
    let db_ok = if tid < 45 && cur == tid {
        if let Some(pool) = pool {
            update1(
                pool,
                "player_titles",
                col,
                SqlParam::I32(0),
                "owner_id",
                SqlParam::I64(p.player_id),
            )
            .await
        } else {
            true
        }
    } else {
        false
    };

    if db_ok {
        match slot_idx {
            0 => p.title.equiped1 = 0,
            1 => p.title.equiped2 = 0,
            2 => p.title.equiped3 = 0,
            _ => {}
        }
        let beret = p.equipment.beret_item;
        if beret > 0 {
            for a in title_awards_for(tid) {
                if a.id == beret {
                    let ok_beret = if let Some(pool) = pool {
                        update1(
                            pool,
                            "player_equipments",
                            "beret_item_part",
                            SqlParam::I32(0),
                            "owner_id",
                            SqlParam::I64(p.player_id),
                        )
                        .await
                    } else {
                        true
                    };
                    if ok_beret {
                        p.equipment.beret_item = 0;
                        unequipped_beret = true;
                    }
                    break;
                }
            }
        }
    } else {
        err_code = 0x8000_0000;
    }

    let mut w = Writer::new(8);
    w.write_h(2381).write_d(err_code);
    (w.into_bytes(), unequipped_beret)
}

pub async fn handle_title_release(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(slot_idx) = r.read_c() else {
        return;
    };
    let tid = i32::from(r.read_c().unwrap_or(0));
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if slot_idx >= 3 {
        return;
    }
    let pool = mgr.db_pool();

    let mut acc = acc_arc.lock().clone();
    let (pkt, unequipped_beret) = title_release_on_account(pool, &mut acc, slot_idx, tid).await;
    let (eq_snap, slot_id, rm_opt) = {
        let mut p = acc_arc.lock();
        p.title = acc.title;
        p.equipment = acc.equipment;
        (p.equipment.clone(), p.slot_id, mgr.room_of(&p))
    };

    if unequipped_beret {
        if let Some(rm) = rm_opt {
            let mut g = rm.lock();
            if let Some(s) = g.get_slot_mut(slot_id) {
                s.equipment = Some(eq_snap);
            }
            g.update_slots_info();
        }
    }
    sess.send_packet(&pkt);
}

// ---- 1091 Redeem Coupon / Voucher -> 1092 ----

pub async fn handle_gift_voucher(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Ok(tok_len) = r.read_c() else {
        return;
    };
    let Ok(token) = r.read_s(usize::from(tok_len)) else {
        return;
    };
    let Ok(typ_byte) = r.read_c() else {
        return;
    };
    let typ_str = if typ_byte == 1 { "VOUCHER" } else { "COUPON" };
    let Some(acc_arc) = sess.account() else {
        return;
    };
    if token.is_empty() {
        return;
    }
    let pool = mgr.db_pool();
    let now = config_now(Some(&mgr.cfg));

    let tk_opt = {
        let s = PROFILE_STORE.read();
        s.tickets
            .iter()
            .find(|t| t.token == token && t.kind == typ_str)
            .cloned()
    };
    let Some(tk) = tk_opt else {
        let mut w = Writer::new(8);
        w.write_h(1092).write_h(0).write_d(0x8000_0000);
        sess.send_packet(&w.into_bytes());
        return;
    };

    let player_id = acc_arc.lock().player_id;
    let mut err_code = 0u32;

    if let Some(pool) = pool {
        let cnt_row = query_one_map(
            pool,
            "SELECT COUNT(used_count) AS n FROM base_redeem_history WHERE used_token=$1",
            &[&tk.token],
        )
        .await
        .ok()
        .flatten();
        if cnt_row
            .as_ref()
            .map_or(false, |m| as_int(m.get("n")) >= tk.ticket_count)
        {
            let mut w = Writer::new(8);
            w.write_h(1092).write_h(0).write_d(0x8000_0000);
            sess.send_packet(&w.into_bytes());
            return;
        }
        let row = query_one_map(
            pool,
            "SELECT object_id, used_count FROM base_redeem_history WHERE used_token=$1 AND owner_id=$2",
            &[&tk.token, &player_id],
        )
        .await
        .ok()
        .flatten();
        let used = row
            .as_ref()
            .map_or(0, |m| as_int(m.get("used_count")));
        let hist_oid = row
            .as_ref()
            .map_or(0, |m| as_int64(m.get("object_id")));

        if used >= tk.player_ration {
            err_code = 0x8000_0000;
        } else {
            let record_use = |pool: Pool| {
                let tok = tk.token.clone();
                let next = used + 1;
                let has_row = row.is_some() && hist_oid != 0;
                async move {
                    let Ok(client) = pool.get().await else {
                        return false;
                    };
                    if has_row {
                        client
                            .execute(
                                "UPDATE base_redeem_history SET used_count=$1 WHERE owner_id=$2 AND used_token=$3",
                                &[&next, &player_id, &tok],
                            )
                            .await
                            .is_ok()
                    } else {
                        client
                            .execute(
                                "INSERT INTO base_redeem_history(owner_id, used_token, used_count) VALUES($1, $2, $3)",
                                &[&player_id, &tok, &next],
                            )
                            .await
                            .is_ok()
                    }
                }
            };

            if tk.kind == "COUPON" {
                let goods: Vec<GoodsItem> = tk
                    .rewards
                    .iter()
                    .filter_map(|&gid| mgr.shop.get_good(gid))
                    .filter(|g| g.item.id > 0)
                    .collect();
                if !goods.is_empty() && record_use(pool.clone()).await {
                    let mut acc = acc_arc.lock().clone();
                    let mut pkts = Vec::new();
                    for g in goods {
                        let mut m = g.item.clone();
                        if g.item.id / 100_000 == 6 && acc.character.get_character(g.item.id).is_none() {
                            if create_item_model(Some(pool), Some(&mgr.shop), &now, &mut m, &mut acc)
                                .await
                            {
                                pkts.push(inventory_get_info_ack(0, &acc, &[m.clone()]));
                                if let Some(ch) = create_character_with_pool(
                                    Some(pool),
                                    &now,
                                    &mut acc,
                                    &m,
                                    &m.name,
                                )
                                .await
                                {
                                    pkts.push(create_chara_ack(0, 3, Some(&ch), Some(&acc)));
                                }
                            }
                        } else if create_item_model(
                            Some(pool),
                            Some(&mgr.shop),
                            &now,
                            &mut m,
                            &mut acc,
                        )
                        .await
                        {
                            pkts.push(inventory_get_info_ack(0, &acc, &[m]));
                        }
                    }
                    {
                        let mut p = acc_arc.lock();
                        p.inventory = acc.inventory;
                        p.character = acc.character;
                    }
                    for pkt in pkts {
                        sess.send_packet(&pkt);
                    }
                } else {
                    err_code = 0x8000_0000;
                }
            } else if (tk.gold != 0 || tk.cash != 0 || tk.tags != 0) && record_use(pool.clone()).await {
                let mut acc = acc_arc.lock().clone();
                debit_or_credit_money(Some(pool), &mut acc, tk.gold, tk.cash, tk.tags).await;
                let pc = point_cash_ack(0, acc.cash, acc.gold, acc.tags);
                {
                    let mut p = acc_arc.lock();
                    p.gold = acc.gold;
                    p.cash = acc.cash;
                    p.tags = acc.tags;
                }
                sess.send_packet(&pc);
            } else {
                err_code = 0x8000_0000;
            }
        }
    }

    let mut w = Writer::new(8);
    w.write_h(1092).write_h(0).write_d(err_code);
    sess.send_packet(&w.into_bytes());
}

pub async fn handle_option_save(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    r: &mut Reader<'_>,
) {
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (player_id, cols, vals) = {
        let mut p = acc_arc.lock();
        let mut cols: Vec<&'static str> = Vec::new();
        let mut vals: Vec<SqlParam> = Vec::new();
        if r.remaining() >= 4 {
            let blood = i32::from(r.read_h().unwrap_or(0));
            let cross = i32::from(r.read_c().unwrap_or(0));
            let hand = i32::from(r.read_c().unwrap_or(0));
            p.config.show_blood = blood;
            p.config.crosshair = cross;
            p.config.hand_position = hand;
            cols.extend(["show_blood", "crosshair", "hand_pos"]);
            vals.extend([
                SqlParam::I32(blood),
                SqlParam::I32(cross),
                SqlParam::I32(hand),
            ]);
        }
        if r.remaining() >= 8 {
            let cf = r.read_d().unwrap_or(0) as i32;
            let aud = r.read_d().unwrap_or(0) as i32;
            p.config.config = cf;
            p.config.audio_enable = aud;
            cols.extend(["configs", "audio_enable"]);
            vals.extend([SqlParam::I32(cf), SqlParam::I32(aud)]);
        }
        (p.player_id, cols, vals)
    };
    if !cols.is_empty() {
        if let Some(pool) = mgr.db_pool() {
            update_db(
                pool,
                "player_configs",
                "owner_id",
                SqlParam::I64(player_id),
                &cols,
                &vals,
            )
            .await;
        }
    }
    let mut w = Writer::new(10);
    w.write_h(2423).write_d(0);
    sess.send_packet(&w.into_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use pb_config::Config;

    #[tokio::test]
    async fn test_major_title_awards_grant_all_five_berets() {
        let mgr = GameManager::new_for_tests(Config::default());
        let mut acc = Account::new(Utc::now());
        acc.player_id = 9001;
        // Unlock all 44 titles (as unlock-all-titles / :title does)
        acc.title.flags = (1u64 << 45) - 2;
        acc.title.slots = 3;

        let now = Utc::now();
        let granted = ensure_owned_title_awards_locked(&mgr, &mut acc, &now).await;

        let mut expected: HashMap<i32, bool> = [
            (2700014, false),
            (2700015, false),
            (2700016, false),
            (2700017, false),
            (2700018, false),
        ]
        .into_iter()
        .collect();

        assert_eq!(granted.len(), expected.len());
        for it in &granted {
            assert!(expected.contains_key(&it.id), "unexpected title award {}", it.id);
            assert_eq!(it.equip, ITEM_EQUIP_PERMANENT);
            expected.insert(it.id, true);
        }
        for (id, seen) in &expected {
            assert!(*seen, "expected beret {id} granted");
            assert!(acc.inventory.get_item(*id).is_some(), "expected beret {id} in inventory");
        }

        // Second call must be idempotent (0 new items)
        let again = ensure_owned_title_awards_locked(&mgr, &mut acc, &now).await;
        assert_eq!(again.len(), 0);
    }

    #[tokio::test]
    async fn test_title_change_equip_release_2376_2380() {
        let now = Utc::now();
        let mut p = Account::new(now);
        p.player_id = 101;
        p.rank = 5;
        p.ribbon = 3;

        // 1. 2376: unlock Title 1 (requires 1 Ribbon, rank 1, bit 1 << 1)
        let sent = title_change_on_account(None, None, &now, &mut p, 1).await;
        assert_ne!(p.title.flags & (1u64 << 1), 0);
        assert_eq!(p.title.flags & 1, 0, "off-by-1 bit 0 must not be set");
        assert_eq!(p.ribbon, 2);

        let mut got2377 = false;
        let mut got2363 = false;
        let mut got2383 = false;
        for pkt in &sent {
            let op = u16::from_le_bytes([pkt[0], pkt[1]]);
            let mut r = Reader::new(pkt, 2);
            match op {
                2377 => {
                    got2377 = true;
                    let err_code = r.read_d().unwrap();
                    let slots = r.read_d().unwrap();
                    assert_eq!((err_code, slots), (0, 1));
                }
                2363 => {
                    got2363 = true;
                    let _ = r.read_q().unwrap();
                    let rib = r.read_d().unwrap();
                    assert_eq!(rib, 2);
                }
                2383 => {
                    got2383 = true;
                    let _ = r.read_d().unwrap();
                    let flags = r.read_q().unwrap() as u64;
                    assert_ne!(flags & (1u64 << 1), 0);
                }
                _ => {}
            }
        }
        assert!(got2377 && got2363 && got2383);

        // 2. 2378: equip title 1 into slot 0
        let pkt = title_equip_on_account(None, &mut p, 0, 1).await;
        assert_eq!(p.title.equiped1, 1);
        assert_eq!(u16::from_le_bytes([pkt[0], pkt[1]]), 2379);
        let mut r2379 = Reader::new(&pkt, 2);
        let e79 = r2379.read_d().unwrap();
        let s79 = r2379.read_c().unwrap();
        let t79 = r2379.read_c().unwrap();
        assert_eq!((e79, s79, t79), (0, 0, 1));

        // 3. 2380: release slot 0
        let (pkt, _) = title_release_on_account(None, &mut p, 0, 1).await;
        assert_eq!(p.title.equiped1, 0);
        assert_eq!(u16::from_le_bytes([pkt[0], pkt[1]]), 2381);
        let e81 = Reader::new(&pkt, 2).read_d().unwrap();
        assert_eq!(e81, 0);
    }
}
