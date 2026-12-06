pub mod account;
pub mod dao;
pub mod data;
pub mod items;
pub mod models;
pub mod player_utils;
pub mod rank;
pub mod rewards;
pub mod shop;
pub mod time;
pub mod translation;

pub use account::{
    is_defined_access, Account, AccountStatus, ClanModel, ACCESS_BANNED, ACCESS_GAME_MASTER,
    ACCESS_MODERATOR, ACCESS_NORMAL, ACCESS_VIP,
};
pub use dao::{
    add_money, apply_account_row, as_bool, as_bytes, as_int, as_int64, as_str, as_u32, as_uint64,
    col, count_player_messages, create_player, create_player_character, create_player_message,
    create_player_missions_db, delete_db, delete_player_character, delete_player_friend,
    delete_player_messages, delete_player_vip, get_account_db, get_account_infos, get_clan_db,
    get_clan_players, get_player_inventory_items, get_player_missions_db, get_player_vip,
    load_account, load_player_battlepass, load_player_bonus, load_player_characters,
    load_player_competitive, load_player_config, load_player_equipments, load_player_event,
    load_player_friend, load_player_messages, load_player_report, load_player_statistic,
    load_player_titles, mark_messages_read, query_maps, query_one_map, save_account_stats,
    stat_column, stat_table, top_player_rankings, try_exec, update1, update_db,
    update_player_bonus, update_player_character, update_player_config, update_player_equipments,
    update_player_mission_slot_progress, update_player_titles, upsert_player_friend,
    upsert_player_vip, DbVal, RankingEntry, RowMap, SqlParam, VIPInfo, PERMANENT_VIP_EXPIRATE,
};
pub use data::{
    coupon_effects_map, load_mission_cards, load_quest_bin, parse_chara_health_xml,
    parse_coupon_effects, parse_item_statistics_xml, parse_map_structure_xml, visit_event_enabled,
    zlib_compress, DataStore, ItemStatistic, MapAnimSync, MapDestroyEffect, MapObjectDef,
    MapStructure, StaticData,
};
pub use items::{
    gen_stock_id, get_id_statics, get_item_category, is_stock_id, validate_stock_id, ItemsModel,
    ITEM_CAT_CHARACTER, ITEM_CAT_COUPON, ITEM_CAT_EMOTICON, ITEM_CAT_NEW_ITEM, ITEM_CAT_NONE,
    ITEM_CAT_WEAPON, ITEM_EQUIP_CAFE_PC, ITEM_EQUIP_DURABLE, ITEM_EQUIP_PERMANENT,
    ITEM_EQUIP_TEMPORARY,
};
pub use models::{
    bc_kd_ratio, bc_win_ratio, new_stat, stat_fields, BattlePassCard, BattlePassSeason,
    BattleRewardGroup, CharacterModel, EventLoginModel, EventQuestModel, EventVisitModel,
    EventXmasModel, FriendModel, MissionAwards, MissionCardAwards, MissionCardModel, MissionItem,
    MissionSlot, PCCafeModel, PlayerBattlepass, PlayerBonus, PlayerCharacters, PlayerCompetitive,
    PlayerConfig, PlayerEquipment, PlayerEvent, PlayerInventory, PlayerMessage, PlayerMissions,
    PlayerReport, PlayerStatistic, PlayerTitles, QuickstartModel, RandomBoxItem, RandomBoxModel,
    Stat, StatKind, VisitBox, MISSION_PROGRESS_SIZE, MISSION_SLOTS,
};
pub use player_utils::{
    add_bonuses_for_effect, check_equiped_items, check_game_events, compute_match_boost_pct,
    create_character, discount_player_items, equipment_columns, exp_up, is_buff_effect_item,
    is_maintenance_effect_item, limitation_index, load_player_inventory, load_player_missions,
    point_up, process_battlepass, rank_items, remove_bonuses, remove_character, try_create_item,
    validate_auth_level, validate_player_inventory_status,
};
pub use rank::{cs_floor_int, is_staff_rank, is_valid_rank, resolve_rank, sanitize_rank, NO_FAKE_RANK};
pub use rewards::{item_price, ITEM_PRICE_MULTIPLIER, MATCH_EXP_MULTIPLIER, MATCH_GOLD_MULTIPLIER};
pub use shop::{
    csv_field, md5_hex_upper, GoodsItem, ItemsLimited, ItemsRepair, ShopCatalog, ShopData,
    ShopStore, EMPTY_MD5_HEX, ITEM_TAG_EVENT, ITEM_TAG_HOT, ITEM_TAG_NEW, ITEM_TAG_NONE,
    ITEM_TAG_PC_CAFE, ITEM_TAG_SALE, SHOP_CHUNK_SIZE,
};
pub use time::{
    config_now, convert_date, fmt_date, min_date, now_num, now_num64, parse_tz,
    running_playtime_event, yymmdd0000,
};
pub use translation::Translator;

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use chrono_tz::UTC;
    use flate2::read::ZlibDecoder;
    use std::io::Read;
    use std::path::PathBuf;

    #[test]
    fn time_helpers_parity() {
        let d = UTC.with_ymd_and_hms(2026, 11, 28, 7, 5, 9).unwrap();
        assert_eq!(fmt_date(&d, "yyMMddHHmm"), "2611280705");
        assert_eq!(now_num(&d, "yyMMddHHmm"), 2_611_280_705);
        assert_eq!(yymmdd0000(&d), 2_611_280_000);

        let c = convert_date("2611280705", UTC);
        assert_eq!(c, UTC.with_ymd_and_hms(2026, 11, 28, 7, 5, 0).unwrap());

        let c_old = convert_date("990102", UTC);
        assert_eq!(c_old, UTC.with_ymd_and_hms(1999, 1, 2, 0, 0, 0).unwrap());

        let c_invalid = convert_date("269999", UTC);
        assert_eq!(c_invalid, min_date(UTC));

        let c_short = convert_date("12", UTC);
        assert_eq!(c_short, UTC.with_ymd_and_hms(2010, 10, 10, 0, 0, 0).unwrap());
    }

    #[test]
    fn item_helpers_and_rank_parity() {
        assert_eq!(get_id_statics(103004, 1), 1);
        assert_eq!(get_item_category(103004), ITEM_CAT_WEAPON);
        assert_eq!(get_item_category(601001), ITEM_CAT_CHARACTER);
        assert_eq!(get_item_category(1600001), ITEM_CAT_COUPON);
        assert_eq!(gen_stock_id(103004), 0x4001_925c);
        assert!(is_stock_id(0x4001_925c));
        assert_eq!(resolve_rank(5, 255), 5);
        assert_eq!(resolve_rank(5, 200), 50);
    }

    #[test]
    fn zlib_md5_and_xml_parsers() {
        assert_eq!(md5_hex_upper(b""), EMPTY_MD5_HEX);
        assert_eq!(
            md5_hex_upper(b"abc"),
            "900150983CD24FB0D6963F7D28E17F72"
        );

        let raw = b"point-blank-shop-test-payload-0123456789";
        let comp = zlib_compress(raw);
        assert!(comp.len() >= 2 && comp[0] == 0x78);
        let mut dec = ZlibDecoder::new(&comp[..]);
        let mut out = Vec::new();
        dec.read_to_end(&mut out).expect("zlib decode");
        assert_eq!(out, raw);

        let hp = parse_chara_health_xml(r#"<List><Chara Id="602002" HP="100"/> ;AcidPol</List>"#);
        assert_eq!(hp.get(&602002), Some(&100));

        let stats = parse_item_statistics_xml(
            r#"<List><Statistic Id="103002" Name="AK-47 &amp; DualMag" LoadedBullet="30" TotalBullet="240" Damage="33" FireDelay="0.10" HelmetPenetrate="85" Range="140.00"/></List>"#,
        );
        let ak = stats.get(&103002).expect("ak stat");
        assert_eq!(ak.name, "AK-47 & DualMag");
        assert_eq!(ak.damage, 33);

        let maps = parse_map_structure_xml(
            r#"<List><Map Id="1"><Objects><Obj Id="0" NeedSync="true" Animation="255" Life="-1"><Anims><Sync Id="255" Date="0" Next="255" OtherOBJ="0" OtherANIM="0"/></Anims><DestroyEffects><Effect Id="1" Percent="900"/></DestroyEffects></Obj></Objects><BombPositions><Bomb X="1.5" Y="2.0" Z="-3.5"/></BombPositions></Map></List>"#,
        );
        let m1 = maps.get(&1).expect("map 1");
        assert_eq!(m1.objects.len(), 1);
        assert_eq!(m1.objects[0].anims.len(), 1);
        assert_eq!(m1.objects[0].destroy_effects.len(), 1);
        assert_eq!(m1.bomb_positions, vec![[1.5, 2.0, -3.5]]);

        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("PBLabs")
            .join("server")
            .join("runtime")
            .join("Data");
        if data_dir.exists() {
            let (cards, _, _) = load_mission_cards(&data_dir);
            assert!(!cards.is_empty());
        }
    }

    #[test]
    fn coupon_effects_and_status_parity() {
        let map = coupon_effects_map();
        let f = parse_coupon_effects("Defense10, HP5").expect("parse_coupon_effects");
        assert_eq!(f, map["Defense10"] | map["HP5"]);

        let mut st = AccountStatus::default();
        st.set_data(0xffff_ffff);
        assert_eq!(st.buffer(), 0xffff_ffff);
        st.server_id = 1;
        st.channel_id = 2;
        st.room_id = 3;
        st.clan_match_id = 4;
        assert_eq!(st.buffer(), 0x0401_0302);
        assert!(st.reset());
        assert_eq!(st.buffer(), 0xffff_ffff);
    }

    #[test]
    fn match_boost_and_csv_field_parity() {
        let now = UTC.with_ymd_and_hms(2026, 12, 2, 12, 0, 0).unwrap();
        let future = now_num(&(now + chrono::Duration::hours(24)), "yyMMddHHmm");
        let past = now_num(&(now - chrono::Duration::hours(24)), "yyMMddHHmm");

        let mut p = Account::new(now.with_timezone(&chrono::Utc));
        p.player_id = 101;
        p.nickname = "Tester".to_string();
        p.cafe_pc = 2;
        p.inventory.items.extend([
            ItemsModel { object_id: 1, id: 1600001, equip: ITEM_EQUIP_TEMPORARY, count: future, ..Default::default() },
            ItemsModel { object_id: 2, id: 1600002, equip: ITEM_EQUIP_TEMPORARY, count: future, ..Default::default() },
            ItemsModel { object_id: 3, id: 1600003, equip: ITEM_EQUIP_TEMPORARY, count: past, ..Default::default() },
            ItemsModel { object_id: 4, id: 1600037, equip: ITEM_EQUIP_TEMPORARY, count: future, ..Default::default() },
            ItemsModel { object_id: 5, id: 1600004, equip: ITEM_EQUIP_TEMPORARY, count: future, ..Default::default() },
            ItemsModel { object_id: 6, id: 1600119, equip: ITEM_EQUIP_TEMPORARY, count: future, ..Default::default() },
            ItemsModel { object_id: 7, id: 1600038, equip: ITEM_EQUIP_TEMPORARY, count: future, ..Default::default() },
        ]);
        let (exp_pct, gp_pct) = compute_match_boost_pct(&p, &now);
        assert_eq!((exp_pct, gp_pct), (140, 180));

        let mut p2 = Account::new(now.with_timezone(&chrono::Utc));
        p2.bonus.bonuses = 8;
        p2.inventory.items.push(ItemsModel {
            object_id: 9,
            id: 1600037,
            equip: ITEM_EQUIP_TEMPORARY,
            count: future,
            ..Default::default()
        });
        assert_eq!(compute_match_boost_pct(&p2, &now), (100, 0));

        assert_eq!(
            csv_field(Some(&DbVal::Str("86400; 259200; 604800".to_string()))),
            vec!["86400", "259200", "604800"]
        );
    }
}
