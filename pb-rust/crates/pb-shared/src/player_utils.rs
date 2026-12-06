use crate::account::Account;
use crate::dao::{
    create_player_character, create_player_missions_db, delete_db, delete_player_character,
    get_player_inventory_items, get_player_missions_db, get_player_vip, try_exec, update1,
    update_db, update_player_bonus, update_player_character, upsert_player_vip, SqlParam,
    PERMANENT_VIP_EXPIRATE,
};
use crate::data::DataStore;
use crate::items::{
    gen_stock_id, get_id_statics, ItemsModel, ITEM_CAT_COUPON, ITEM_EQUIP_DURABLE,
    ITEM_EQUIP_PERMANENT, ITEM_EQUIP_TEMPORARY,
};
use crate::models::{CharacterModel, PlayerEquipment, MISSION_PROGRESS_SIZE};
use crate::rank::NO_FAKE_RANK;
use crate::shop::ShopStore;
use crate::time::{convert_date, now_num, running_playtime_event, yymmdd0000};
use chrono::{DateTime, Duration};
use chrono_tz::Tz;
use deadpool_postgres::Pool;
use pb_config::Config;
use tracing::{info, warn};

pub async fn validate_auth_level(pool: Option<&Pool>, p: &mut Account) {
    if crate::account::is_defined_access(p.access) {
        return;
    }
    let lvl = p.auth_level();
    if let Some(pool) = pool {
        if update1(pool, "accounts", "access_level", lvl, "player_id", p.player_id).await {
            p.access = lvl;
        }
    }
}

pub async fn load_player_inventory(pool: &Pool, p: &mut Account) {
    match get_player_inventory_items(pool, p.player_id).await {
        Ok(items) => p.inventory.items.extend(items),
        Err(e) => warn!("[player] LoadPlayerInventory: {e}"),
    }
}

pub async fn load_player_missions(
    pool: &Pool,
    d: Option<&DataStore>,
    now: &DateTime<Tz>,
    p: &mut Account,
) {
    let Some(m) = get_player_missions_db(pool, p.player_id).await else {
        if create_player_missions_db(pool, p.player_id).await {
            return;
        }
        warn!("[player] There was an error when creating Player Missions!");
        return;
    };
    p.mission = m;
    if d.is_some_and(|ds| ds.running_quest_event(now).is_none()) {
        for s in &mut p.mission.slots {
            if s.card_set_id == 13 {
                s.card_set_id = 0;
                s.current_card = 0;
                s.progress = [0u8; MISSION_PROGRESS_SIZE];
            }
        }
        if p.mission.current().is_empty() {
            p.mission.actual_mission = p.mission.first_owned_slot();
        }
    }
}

pub async fn create_character(
    pool: Option<&Pool>,
    now: &DateTime<Tz>,
    p: &mut Account,
    item: &ItemsModel,
) -> CharacterModel {
    let mut c = CharacterModel {
        object_id: item.object_id,
        id: item.id,
        name: item.name.clone(),
        slot: p.next_chara_slot(),
        create_date: now_num(now, "yyMMddHHmm"),
        play_time: 0,
    };
    if let Some(pool) = pool {
        if !create_player_character(pool, &mut c, p.player_id).await {
            warn!("[player] CreateCharacter failed (ID: {})", item.id);
        }
    }
    p.character.characters.push(c.clone());
    c
}

pub async fn remove_character(pool: Option<&Pool>, p: &mut Account, item_id: i32) {
    let Some(c1) = p.character.get_character(item_id).cloned() else {
        return;
    };
    let mut slot = 0;
    for c2 in &mut p.character.characters {
        if c2.slot != c1.slot {
            c2.slot = slot;
            if let Some(pool) = pool {
                update_player_character(pool, slot, c2.object_id, p.player_id).await;
            }
            slot += 1;
        }
    }
    if let Some(pool) = pool {
        if !delete_player_character(pool, c1.object_id, p.player_id).await {
            return;
        }
    }
    p.character
        .characters
        .retain(|c| !(c.object_id == c1.object_id && c.id == c1.id));
}

fn cafe_name(t: i32) -> String {
    match t {
        0 => "None".to_string(),
        1 => "Silver".to_string(),
        2 => "Gold".to_string(),
        3 => "Unk".to_string(),
        _ => t.to_string(),
    }
}

async fn has_cafe_access(
    pool: Option<&Pool>,
    now: &DateTime<Tz>,
    p: &Account,
) -> (bool, &'static str) {
    if p.is_gm() {
        return (true, "GM Special Access");
    }
    let Some(pool) = pool else {
        if p.cafe_pc > 0 {
            return (true, "Auto-Restored Access");
        }
        return (false, "Database Not Found!");
    };
    let Some(vip) = get_player_vip(pool, p.player_id).await else {
        if p.cafe_pc > 0 {
            upsert_player_vip(pool, p.player_id, &cafe_name(p.cafe_pc), PERMANENT_VIP_EXPIRATE).await;
            return (true, "Auto-Restored Access");
        }
        return (false, "Database Not Found!");
    };
    if vip.expirate >= now_num(now, "yyMMddHHmm") {
        let s = cafe_name(p.cafe_pc);
        if vip.benefit != s {
            update1(pool, "player_vip", "last_benefit", s, "owner_id", p.player_id).await;
        }
        return (true, "Valid Access");
    }
    (false, "The Time Has Expired!")
}

async fn update_coupon_effect(pool: Option<&Pool>, p: &Account) -> bool {
    let Some(pool) = pool else {
        return false;
    };
    update1(
        pool,
        "accounts",
        "coupon_effect",
        SqlParam::I64(p.effects as i64),
        "player_id",
        p.player_id,
    )
    .await
}

pub fn rank_items(rank: i32, gm: bool) -> Vec<ItemsModel> {
    let mut out = Vec::new();
    let mut add = |id: i32, name: &str| {
        let mut it = ItemsModel::new(id, name, ITEM_EQUIP_PERMANENT, 1);
        it.object_id = i64::from(gen_stock_id(id));
        out.push(it);
    };
    if rank >= 46 {
        add(2700008, "Beret S. General");
    }
    if gm {
        add(1700026, "MOD Hat");
    }
    out
}

pub async fn validate_player_inventory_status(
    pool: Option<&Pool>,
    d: Option<&DataStore>,
    now: &DateTime<Tz>,
    p: &mut Account,
) {
    if let Some(d) = d {
        let snap = d.snapshot();
        p.inventory.items.extend(snap.basics.iter().cloned());
    }
    p.inventory.items.extend(rank_items(p.rank, p.is_gm()));
    if !p.nickname.is_empty() {
        let snapshot = p.inventory.items.clone();
        for it in &snapshot {
            if get_id_statics(it.id, 1) == 6 && p.character.get_character(it.id).is_none() {
                create_character(pool, now, p, it).await;
            }
        }
    }

    let now_n = now_num(now, "yyMMddHHmm");
    let mut bonus_synced = false;
    let items_copy = p.inventory.items.clone();
    for it in &items_copy {
        if it.equip == ITEM_EQUIP_PERMANENT || (it.equip == ITEM_EQUIP_TEMPORARY && it.count >= now_n)
        {
            if add_bonuses_for_effect(p, it.id) {
                bonus_synced = true;
            }
        }
    }
    if bonus_synced {
        if let Some(pool) = pool {
            update_player_bonus(pool, p.player_id, p.bonus.bonuses, p.bonus.free_pass).await;
        }
    }

    let (ok, why) = has_cafe_access(pool, now, p).await;
    let rewards = d
        .map(|ds| ds.get_pc_cafe_rewards(p.cafe_pc))
        .unwrap_or_default();

    if ok {
        p.inventory.items.extend(rewards.iter().cloned());
        for it in &rewards {
            if get_id_statics(it.id, 1) == 6 && p.character.get_character(it.id).is_none() {
                create_character(pool, now, p, it).await;
            }
            if get_id_statics(it.id, 1) == 16 {
                if let Some(d) = d {
                    let flag = d.snapshot().coupons.get(&it.id).copied().unwrap_or(0);
                    if flag > 0 && (p.effects & flag) != flag {
                        p.effects |= flag;
                        update_coupon_effect(pool, p).await;
                    }
                }
            }
        }
        return;
    }

    for it in &rewards {
        if get_id_statics(it.id, 1) == 6 && p.character.get_character(it.id).is_some() {
            remove_character(pool, p, it.id).await;
        }
        if get_id_statics(it.id, 1) == 16 {
            if let Some(d) = d {
                let flag = d.snapshot().coupons.get(&it.id).copied().unwrap_or(0);
                if flag > 0 && (p.effects & flag) == flag {
                    p.effects -= flag;
                    update_coupon_effect(pool, p).await;
                }
            }
        }
    }

    if p.cafe_pc <= 0 {
        return;
    }
    let Some(pool) = pool else {
        return;
    };
    if !update1(pool, "accounts", "pc_cafe", 0, "player_id", p.player_id).await {
        return;
    }
    p.cafe_pc = 0;
    if !why.is_empty() && delete_db(pool, "player_vip", "owner_id", &[p.player_id], "owner_id", p.player_id).await {
        info!("[player] VIP for UID: {} Nick: {} Deleted Due To {}", p.player_id, p.nickname, why);
    }
    info!("[player] Player PC Cafe was resetted by default into 'None'; (UID: {} Nick: {})", p.player_id, p.nickname);
}

fn buff_bonus_bit(item_id: i32) -> (i32, i32) {
    match item_id {
        1600001 => (1, 0),
        1600002 => (2, 0),
        1600003 => (4, 0),
        1600004 => (32, 0),
        1600011 | 1600162 => (0, 128),
        1600012 => (256, 0),
        1600037 => (8, 0),
        1600038 => (128, 0),
        1600119 => (64, 0),
        1600201 => (512, 0),
        1600202 => (1024, 0),
        1600203 => (2048, 0),
        1600204 => (4096, 0),
        _ => (0, 0),
    }
}

pub fn is_buff_effect_item(item_id: i32) -> bool {
    let (bit, fp) = buff_bonus_bit(item_id);
    bit != 0 || fp != 0
}

pub fn is_maintenance_effect_item(item_id: i32) -> bool {
    if is_buff_effect_item(item_id) {
        return true;
    }
    matches!(
        item_id,
        1600007
            | 1600008
            | 1600026
            | 1600027
            | 1600028
            | 1600029
            | 1600030
            | 1600031
            | 1600032
            | 1600033
            | 1600034
            | 1600035
            | 1600036
            | 1600040
            | 1600044
            | 1600064
            | 1600065
            | 1600077
            | 1600078
            | 1600079
            | 1600080
            | 1600101
            | 1600163
            | 1600164
            | 1600165
            | 1600166
            | 1600167
            | 1600169
            | 1600170
            | 1600182
            | 1600183
            | 1600185
            | 1600191
            | 1600211
    )
}

pub fn add_bonuses_for_effect(p: &mut Account, item_id: i32) -> bool {
    let before_bonuses = p.bonus.bonuses;
    let before_pass = p.bonus.free_pass;
    let (bit, fp) = buff_bonus_bit(item_id);
    if bit != 0 {
        p.bonus.bonuses |= bit;
    }
    if fp != 0 {
        p.bonus.free_pass |= fp;
    }
    p.bonus.bonuses != before_bonuses || p.bonus.free_pass != before_pass
}

pub fn compute_match_boost_pct(p: &Account, now: &DateTime<Tz>) -> (i32, i32) {
    let mut mask = p.bonus.bonuses;
    let now_n = now_num(now, "yyMMddHHmm");
    for it in &p.inventory.items {
        let active = it.equip == ITEM_EQUIP_PERMANENT
            || (it.equip == ITEM_EQUIP_TEMPORARY && it.count >= now_n);
        if !active {
            continue;
        }
        let (bit, _) = buff_bonus_bit(it.id);
        if bit != 0 {
            mask |= bit;
        }
    }
    let mut exp_pct = 0;
    let mut gp_pct = 0;
    if (mask & 1) != 0 {
        exp_pct += 10;
    }
    if (mask & 2) != 0 {
        exp_pct += 30;
    }
    if (mask & 4) != 0 {
        exp_pct += 50;
    }
    if (mask & 8) != 0 {
        exp_pct += 100;
    }
    if (mask & 256) != 0 && p.clan_id > 0 {
        exp_pct += 50;
    }
    if (mask & 512) != 0 {
        exp_pct += 20;
    }
    if (mask & 1024) != 0 {
        exp_pct += 30;
    }
    if (mask & 2048) != 0 {
        exp_pct += 50;
    }
    if (mask & 4096) != 0 {
        exp_pct += 100;
    }
    if (mask & 32) != 0 {
        gp_pct += 30;
    }
    if (mask & 64) != 0 {
        gp_pct += 50;
    }
    if (mask & 128) != 0 {
        gp_pct += 100;
    }
    (exp_pct, gp_pct)
}

pub fn remove_bonuses(p: &mut Account, item_id: i32) -> bool {
    let before_bonuses = p.bonus.bonuses;
    let before_pass = p.bonus.free_pass;
    let (bit, fp) = buff_bonus_bit(item_id);
    if bit != 0 {
        p.bonus.bonuses &= !bit;
    }
    if fp != 0 {
        p.bonus.free_pass &= !fp;
    }
    p.bonus.bonuses != before_bonuses || p.bonus.free_pass != before_pass
}

pub fn check_equiped_items(e: &mut PlayerEquipment, inv: &[ItemsModel], battle_rules: bool) -> i32 {
    let mut f = [false; 21];
    if e.weapon_primary == 103004 {
        f[1] = true;
    }
    if battle_rules {
        if !f[1] && (e.weapon_primary == 105025 || e.weapon_primary == 106007) {
            f[1] = true;
        }
        if !f[3] && e.weapon_melee == 323001 {
            f[3] = true;
        }
    }
    if e.part_head == 0 {
        f[8] = true;
    }
    if e.part_face == 0 {
        f[9] = true;
    }
    if e.part_jacket == 0 {
        f[10] = true;
    }
    if e.part_pocket == 0 {
        f[11] = true;
    }
    if e.part_glove == 0 {
        f[12] = true;
    }
    if e.part_belt == 0 {
        f[13] = true;
    }
    if e.part_holster == 0 {
        f[14] = true;
    }
    if e.part_skin == 0 {
        f[15] = true;
    }
    if e.beret_item == 0 {
        f[16] = true;
    }
    if e.dino_item == 0 {
        f[17] = true;
    }
    if e.accessory_id == 0 {
        f[18] = true;
    }
    if e.spray_id == 0 {
        f[19] = true;
    }
    if e.name_card_id == 0 {
        f[20] = true;
    }

    for it in inv {
        if it.count == 0 {
            continue;
        }
        let id = it.id;
        if id == e.weapon_primary {
            f[1] = true;
        } else if id == e.weapon_secondary {
            f[2] = true;
        } else if id == e.weapon_melee {
            f[3] = true;
        } else if id == e.weapon_explosive {
            f[4] = true;
        } else if id == e.weapon_special {
            f[5] = true;
        } else if id == e.chara_red_id {
            f[6] = true;
        } else if id == e.chara_blue_id {
            f[7] = true;
        } else if id == e.part_head {
            f[8] = true;
        } else if id == e.part_face {
            f[9] = true;
        } else if id == e.part_jacket {
            f[10] = true;
        } else if id == e.part_pocket {
            f[11] = true;
        } else if id == e.part_glove {
            f[12] = true;
        } else if id == e.part_belt {
            f[13] = true;
        } else if id == e.part_holster {
            f[14] = true;
        } else if id == e.part_skin {
            f[15] = true;
        } else if id == e.beret_item {
            f[16] = true;
        } else if id == e.dino_item {
            f[17] = true;
        } else if id == e.accessory_id {
            f[18] = true;
        } else if id == e.spray_id {
            f[19] = true;
        } else if id == e.name_card_id {
            f[20] = true;
        }
        if f[1..=20].iter().all(|&x| x) {
            break;
        }
    }

    let mut num = 0;
    if !f[1] || !f[2] || !f[3] || !f[4] || !f[5] {
        num += 2;
    }
    if (6..18).any(|i| !f[i]) {
        num += 1;
    }
    if !f[18] || !f[19] || !f[20] {
        num += 3;
    }
    if !f[1] {
        e.weapon_primary = 103004;
    }
    if !f[2] {
        e.weapon_secondary = 202022;
    }
    if !f[3] {
        e.weapon_melee = 301012;
    }
    if !f[4] {
        e.weapon_explosive = 407001;
    }
    if !f[5] {
        e.weapon_special = 508002;
    }
    if !f[6] {
        e.chara_red_id = 601001;
    }
    if !f[7] {
        e.chara_blue_id = 602002;
    }
    if !f[8] {
        e.part_head = 0;
    }
    if !f[9] {
        e.part_face = 0;
    }
    if !f[10] {
        e.part_jacket = 0;
    }
    if !f[11] {
        e.part_pocket = 0;
    }
    if !f[12] {
        e.part_glove = 0;
    }
    if !f[13] {
        e.part_belt = 0;
    }
    if !f[14] {
        e.part_holster = 0;
    }
    if !f[15] {
        e.part_skin = 0;
    }
    if !f[16] {
        e.beret_item = 0;
    }
    if !f[17] {
        e.dino_item = 1500511;
    }
    if !f[18] {
        e.accessory_id = 0;
    }
    if !f[19] {
        e.spray_id = 0;
    }
    if !f[20] {
        e.name_card_id = 0;
    }
    num
}

pub fn equipment_columns(e: &PlayerEquipment, mask: i32) -> (Vec<&'static str>, Vec<SqlParam>) {
    let mut cols = Vec::new();
    let mut vals = Vec::new();
    let mut add = |c: &'static str, v: i32| {
        cols.push(c);
        vals.push(SqlParam::I32(v));
    };
    if (mask & 2) == 2 {
        add("weapon_primary", e.weapon_primary);
        add("weapon_secondary", e.weapon_secondary);
        add("weapon_melee", e.weapon_melee);
        add("weapon_explosive", e.weapon_explosive);
        add("weapon_special", e.weapon_special);
    }
    if (mask & 1) == 1 {
        add("chara_red_side", e.chara_red_id);
        add("chara_blue_side", e.chara_blue_id);
        add("part_head", e.part_head);
        add("part_face", e.part_face);
        add("part_jacket", e.part_jacket);
        add("part_pocket", e.part_pocket);
        add("part_glove", e.part_glove);
        add("part_belt", e.part_belt);
        add("part_holster", e.part_holster);
        add("part_skin", e.part_skin);
        add("beret_item_part", e.beret_item);
        add("dino_item_chara", e.dino_item);
    }
    if (mask & 3) == 3 {
        add("accesory_id", e.accessory_id);
        add("spray_id", e.spray_id);
        add("namecard_id", e.name_card_id);
    }
    (cols, vals)
}

pub async fn discount_player_items(
    pool: Option<&Pool>,
    d: Option<&DataStore>,
    now: &DateTime<Tz>,
    p: &mut Account,
) -> bool {
    let mut effects_changed = false;
    let now_n = now_num(now, "yyMMddHHmm");
    let mut removed: Vec<i64> = Vec::new();
    let mut removed_chars: Vec<i32> = Vec::new();
    let bonuses = p.bonus.bonuses;
    let free_pass = p.bonus.free_pass;

    let items = std::mem::take(&mut p.inventory.items);
    let mut kept = Vec::with_capacity(items.len());

    for it in items {
        if it.count <= now_n && it.equip == ITEM_EQUIP_TEMPORARY {
            if it.category == ITEM_CAT_COUPON {
                if !remove_bonuses(p, it.id) {
                    if let Some(pool) = pool {
                        match it.id {
                            1600014 => {
                                update1(pool, "player_bonus", "crosshair_color", 4, "owner_id", p.player_id).await;
                                p.bonus.crosshair_color = 4;
                            }
                            1600006 => {
                                update1(pool, "accounts", "nick_color", 0, "player_id", p.player_id).await;
                                p.nick_color = 0;
                            }
                            1600009 => {
                                update1(pool, "player_bonus", "fake_rank", NO_FAKE_RANK, "owner_id", p.player_id).await;
                                p.bonus.fake_rank = NO_FAKE_RANK;
                            }
                            1600010 => {
                                if !p.bonus.fake_nick.is_empty() {
                                    update1(pool, "player_bonus", "fake_nick", "", "owner_id", p.player_id).await;
                                    update1(pool, "accounts", "nickname", p.bonus.fake_nick.clone(), "player_id", p.player_id).await;
                                    p.nickname = std::mem::take(&mut p.bonus.fake_nick);
                                }
                            }
                            1600187 => {
                                update1(pool, "player_bonus", "muzzle_color", 0, "owner_id", p.player_id).await;
                                p.bonus.muzzle_color = 0;
                            }
                            1600205 => {
                                update1(pool, "player_bonus", "nick_border_color", 0, "owner_id", p.player_id).await;
                                p.bonus.nick_border_color = 0;
                            }
                            _ => {}
                        }
                    }
                }
                if let Some(d) = d {
                    let flag = d.snapshot().coupons.get(&it.id).copied().unwrap_or(0);
                    if flag > 0 && (p.effects & flag) == flag {
                        p.effects -= flag;
                        effects_changed = true;
                    }
                }
            }
            removed.push(it.object_id);
            if get_id_statics(it.id, 1) == 6 {
                removed_chars.push(it.id);
            }
            continue;
        }
        if it.count == 0 {
            removed.push(it.object_id);
            continue;
        }
        kept.push(it);
    }
    p.inventory.items = kept;

    if !removed.is_empty() {
        for id in removed_chars {
            remove_character(pool, p, id).await;
        }
        if let Some(pool) = pool {
            delete_db(pool, "player_items", "object_id", &removed, "owner_id", p.player_id).await;
        }
    }
    if p.bonus.bonuses != bonuses || p.bonus.free_pass != free_pass {
        if let Some(pool) = pool {
            update_player_bonus(pool, p.player_id, p.bonus.bonuses, p.bonus.free_pass).await;
        }
    }
    if effects_changed {
        update_coupon_effect(pool, p).await;
    }
    let mask = check_equiped_items(&mut p.equipment, &p.inventory.items, false);
    if mask > 0 {
        if let Some(pool) = pool {
            let (cols, vals) = equipment_columns(&p.equipment, mask);
            update_db(
                pool,
                "player_equipments",
                "owner_id",
                SqlParam::I64(p.player_id),
                &cols,
                &vals,
            )
            .await;
        }
    }
    true
}

pub async fn try_create_item(
    pool: &Pool,
    shop: Option<&ShopStore>,
    now: &DateTime<Tz>,
    model: &mut ItemsModel,
    p: &mut Account,
) -> bool {
    let existing = p.inventory.items.iter().position(|it| it.id == model.id);
    let Some(ex_idx) = existing else {
        let Ok(client) = pool.get().await else {
            return false;
        };
        let cnt = i64::from(model.count);
        match client
            .query_one(
                "INSERT INTO player_items(owner_id, id, name, count, equip) VALUES($1, $2, $3, $4, $5) RETURNING object_id",
                &[&p.player_id, &model.id, &model.name, &cnt, &model.equip],
            )
            .await
        {
            Ok(row) => {
                model.object_id = row.get(0);
                p.inventory.items.push(model.clone());
                return true;
            }
            Err(e) => {
                warn!("[player] TryCreateItem INSERT: {e}");
                return false;
            }
        }
    };

    let ex_oid = p.inventory.items[ex_idx].object_id;
    let ex_equip = p.inventory.items[ex_idx].equip;
    let ex_count = p.inventory.items[ex_idx].count;
    model.object_id = ex_oid;
    let tz = now.timezone();

    if ex_equip == ITEM_EQUIP_PERMANENT {
        model.equip = ex_equip;
        model.count = ex_count;
        return true;
    }
    if ex_equip == ITEM_EQUIP_DURABLE {
        if shop.is_some_and(|s| s.is_repairable(model.id)) {
            model.count = 100;
        } else {
            model.count = model.count.saturating_add(ex_count);
        }
        let cnt = i64::from(model.count);
        if !try_exec(
            pool,
            "TryCreateItem UPDATE durable",
            "UPDATE player_items SET count=$1 WHERE owner_id=$2 AND id=$3",
            &[&cnt, &p.player_id, &model.id],
        )
        .await
        {
            return false;
        }
    } else if ex_equip == ITEM_EQUIP_TEMPORARY {
        let mut exact = convert_date(&ex_count.to_string(), tz);
        if exact < *now {
            exact = *now;
        }
        let next_time = if model.category == ITEM_CAT_COUPON {
            let ts = convert_date(&model.count.to_string(), tz).signed_duration_since(*now);
            exact + ts
        } else {
            exact + Duration::seconds(i64::from(model.count))
        };
        model.count = now_num(&next_time, "yyMMddHHmm");
        model.equip = ITEM_EQUIP_TEMPORARY;
        let cnt = i64::from(model.count);
        if !try_exec(
            pool,
            "TryCreateItem UPDATE temp",
            "UPDATE player_items SET count=$1 WHERE owner_id=$2 AND id=$3",
            &[&cnt, &p.player_id, &model.id],
        )
        .await
        {
            return false;
        }
    }

    p.inventory.items[ex_idx].equip = model.equip;
    p.inventory.items[ex_idx].count = model.count;
    true
}

pub async fn check_game_events(
    pool: &Pool,
    cfg: &Config,
    d: &DataStore,
    shop: Option<&ShopStore>,
    now: &DateTime<Tz>,
    p: &mut Account,
) -> bool {
    let mut login_gift_announce = false;
    let n0 = now_num(now, "yyMMddHHmm");
    let n1 = now_num(now, "yyMMdd");
    let tz = now.timezone();

    if let Some(q) = d.running_quest_event(now) {
        let last_date = p.event.last_quest_date;
        let last_finish = p.event.last_quest_finish;
        if i64::from(p.event.last_quest_date) < q.begin_date {
            p.event.last_quest_date = 0;
            p.event.last_quest_finish = 0;
        }
        if p.event.last_quest_finish == 0 {
            if !p.mission.owns_card_set(13) {
                if let Some(slot) = p.mission.find_free_slot() {
                    p.mission.at_mut(slot).card_set_id = 13;
                }
            }
            if p.event.last_quest_date == 0 {
                p.event.last_quest_date = n0;
            }
        }
        if p.event.last_quest_date != last_date || p.event.last_quest_finish != last_finish {
            update_db(
                pool,
                "player_events",
                "owner_id",
                SqlParam::I64(p.player_id),
                &["last_quest_date", "last_quest_finish"],
                &[
                    SqlParam::I64(i64::from(p.event.last_quest_date)),
                    SqlParam::I32(p.event.last_quest_finish),
                ],
            )
            .await;
        }
    }

    if let Some(lg) = d.running_login_event(now) {
        if i64::from(p.event.last_login_date) < lg.begin_date {
            p.event.last_login_date = 0;
            update1(pool, "player_events", "last_login_date", 0, "owner_id", p.player_id).await;
        }
        let last_login_day = now_num(&convert_date(&p.event.last_login_date.to_string(), tz), "yyMMdd");
        if last_login_day < n1 {
            let mut delivered = false;
            let mut failed = false;
            for good_id in lg.goods {
                let Some(good) = shop.and_then(|s| s.get_good(good_id)) else {
                    warn!("[EventLogin] Good {good_id} not in shop; gift withheld for UID {}", p.player_id);
                    failed = true;
                    continue;
                };
                let mut item = good.item.clone();
                if try_create_item(pool, shop, now, &mut item, p).await {
                    delivered = true;
                } else {
                    warn!("[EventLogin] Failed to grant good {good_id} to UID {}", p.player_id);
                    failed = true;
                }
            }
            if delivered && !failed {
                p.event.last_login_date = n0;
                update1(
                    pool,
                    "player_events",
                    "last_login_date",
                    SqlParam::I64(i64::from(n0)),
                    "owner_id",
                    p.player_id,
                )
                .await;
                login_gift_announce = true;
            }
        }
    }

    if let Some(v) = d.running_visit_event(now) {
        if i64::from(p.event.last_visit_date) < v.begin_date {
            p.event.last_visit_date = 0;
            p.event.last_visit_check_day = 0;
            p.event.last_visit_seq_type = 0;
            p.event.last_visit_reward_day = 0;
            update_db(
                pool,
                "player_events",
                "owner_id",
                SqlParam::I64(p.player_id),
                &[
                    "last_visit_check_day",
                    "last_visit_seq_type",
                    "last_visit_date",
                    "last_visit_reward_day",
                ],
                &[
                    SqlParam::I32(p.event.last_visit_check_day),
                    SqlParam::I32(p.event.last_visit_seq_type),
                    SqlParam::I64(i64::from(p.event.last_visit_date)),
                    SqlParam::I32(p.event.last_visit_reward_day),
                ],
            )
            .await;
        }
    }

    if let Some(x) = d.running_xmas_event(now) {
        if i64::from(p.event.last_xmas_date) < x.begin_date {
            p.event.last_xmas_date = 0;
            update1(pool, "player_events", "last_xmas_date", 0, "owner_id", p.player_id).await;
        }
    }

    if let Some(pt) = running_playtime_event(&cfg.playtime_events, now) {
        let today = yymmdd0000(now);
        let last_day = if p.event.last_playtime_date > 0 {
            yymmdd0000(&convert_date(&p.event.last_playtime_date.to_string(), tz))
        } else {
            0
        };
        let is_new = (p.event.last_playtime_date as i32) < pt.begin;
        let is_diff = p.event.current_playtime_event_id != pt.id
            && p.event.current_playtime_event_id != 0;

        let mut should_reset = false;
        if is_new || is_diff {
            p.event.last_playtime_date = today;
            p.event.last_playtime_finish = 0;
            p.event.last_playtime_value = 0;
            p.event.current_playtime_event_id = pt.id;
            if is_new {
                p.event.playtime_completed_levels.clear();
            }
            should_reset = true;
        } else if last_day > 0 && last_day < today {
            if pt.period {
                p.event.last_playtime_date = today;
                p.event.last_playtime_value = 0;
                p.event.last_playtime_finish = 0;
                p.event.playtime_completed_levels.clear();
                should_reset = true;
            }
        } else if p.event.last_playtime_date == 0 {
            p.event.last_playtime_date = today;
            p.event.last_playtime_finish = 0;
            p.event.last_playtime_value = 0;
            p.event.current_playtime_event_id = pt.id;
            should_reset = true;
        }

        if should_reset {
            update_db(
                pool,
                "player_events",
                "owner_id",
                SqlParam::I64(p.player_id),
                &[
                    "last_playtime_date",
                    "last_playtime_value",
                    "last_playtime_finish",
                    "current_playtime_event_id",
                    "playtime_completed_levels",
                ],
                &[
                    SqlParam::I64(i64::from(p.event.last_playtime_date)),
                    SqlParam::I32(p.event.last_playtime_value),
                    SqlParam::I32(p.event.last_playtime_finish),
                    SqlParam::I32(p.event.current_playtime_event_id),
                    SqlParam::Text(p.event.playtime_completed_levels.clone()),
                ],
            )
            .await;
        }
    }

    update1(
        pool,
        "accounts",
        "last_login_date",
        SqlParam::I64(i64::from(n0)),
        "player_id",
        p.player_id,
    )
    .await;
    login_gift_announce
}

pub async fn process_battlepass(
    pool: &Pool,
    d: &DataStore,
    now: &DateTime<Tz>,
    p: &mut Account,
) {
    let Some(s) = d.active_season_at(now) else {
        return;
    };
    let Ok(sid) = s.season_id.parse::<i32>() else {
        return;
    };
    if p.battlepass.battlepass_id == sid {
        return;
    }
    if p.battlepass.battlepass_id != 0 {
        p.battlepass.battlepass_id = sid;
        p.battlepass.have_premium = false;
        p.battlepass.battlepass_normal_level = 0;
        p.battlepass.battlepass_premium_level = 0;
        p.battlepass.earned_points = 0;
        p.battlepass.daily_points = 0;
        p.battlepass.last_record = now_num(now, "yyyyMMdd");
        update_db(
            pool,
            "player_battlepass",
            "owner_id",
            SqlParam::I64(p.player_id),
            &[
                "battlepass_id",
                "battlepass_premium_levels",
                "battlepass_normal_levels",
                "battlepass_premium",
                "earned_points",
                "points",
                "last_record",
            ],
            &[
                SqlParam::I32(sid),
                SqlParam::I32(0),
                SqlParam::I32(0),
                SqlParam::Bool(false),
                SqlParam::I32(0),
                SqlParam::I32(0),
                SqlParam::I32(p.battlepass.last_record as i32),
            ],
        )
        .await;
    } else {
        p.battlepass.battlepass_id = sid;
        update_db(
            pool,
            "player_battlepass",
            "owner_id",
            SqlParam::I64(p.player_id),
            &["battlepass_id"],
            &[SqlParam::I32(sid)],
        )
        .await;
    }
}

pub fn limitation_index(p: &Account, items: &[ItemsModel]) -> Vec<ItemsModel> {
    let num = (600 + p.inventory_plus).max(0) as usize;
    let mut out = items.to_vec();
    if out.len() > num {
        let index = num / 3;
        if out.len() > index {
            let drop = out.len() - num;
            let end = (index + drop).min(out.len());
            out.drain(index..end);
        }
    }
    out
}

pub fn point_up(d: &DataStore, p: &Account) -> i32 {
    d.get_pc_cafe(p.cafe_pc)
        .map(|c| c.point_up / 100)
        .unwrap_or(0)
}

pub fn exp_up(d: &DataStore, p: &Account) -> i32 {
    d.get_pc_cafe(p.cafe_pc)
        .map(|c| c.exp_up / 100)
        .unwrap_or(0)
}
