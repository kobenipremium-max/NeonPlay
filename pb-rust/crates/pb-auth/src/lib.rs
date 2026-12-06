pub mod auth;
pub mod meta;
pub mod meta_packets;
pub mod packets;

pub use auth::{
    AuthError, AuthServer, AuthSession, BotAccountFn, HostsGameFn, KickLocalFn, KickRemoteFn,
};
pub use meta::{
    BoxFuture, ClanMemberInfoCb, FriendInfoAckCb, MetaHandler, MetaHooks, NoteListAckCb,
    RefreshAccountCb, SessionSink, SocialCallbacks,
};
pub use meta_packets::{
    announce_ack, chara_block, equipment_data, equipment_data_chara, get_chara_info_ack,
    get_inven_info_ack, get_option_ack, get_user_info_ack, questing_info,
    season_challenge_info_ack, season_change_ack, write_user_info_basic,
};
pub use packets::{
    account_kick_ack, channel_list_ack, cs_write_n16, cs_write_s, cs_write_u,
    disconnection_success_ack, game_server_state_ack, login_ack, parse_enum, point_cash_ack,
    server_message_error_ack, user_leave_ack, utf16_len, validate_key, AuthPacketError,
    ChannelEntry, ServerEntry, CHANNEL_TYPE, ERR_DISCONNECT_INVALID_AUTH, ERR_FAIL,
    ERR_LOGIN_ALREADY_LOGIN, ERR_LOGIN_BLOCK_ACCOUNT, ERR_LOGIN_BLOCK_IP,
    ERR_LOGIN_ID_PASS_INCORRECT, ERR_LOGIN_TIMEOUT_2, ERR_SUCCESS, S_CHANNEL_TYPE,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use pb_shared::{
        now_num64, Account, CharacterModel, ClanModel, DataStore, EventVisitModel, ItemsModel,
        ShopStore, VisitBox,
    };
    use serde::Deserialize;
    use std::path::PathBuf;

    #[test]
    fn validate_key_and_packets_parity() {
        assert_eq!(validate_key(1234, 56, 78), 78_235_056);

        let pkt = point_cash_ack(0, 80_000, 100_000, 5);
        assert_eq!(u16::from_le_bytes([pkt[0], pkt[1]]), 1061);
        assert_eq!(pkt.len(), 18);

        let login = login_ack(ERR_SUCCESS, 123_456, 0x87fd_776e, 42, "vicky", true);
        assert_eq!(u16::from_le_bytes([login[0], login[1]]), 1283);
        assert!(login.windows(5).any(|w| w == b"vicky"));

        let srvs = vec![
            ServerEntry {
                id: 0,
                state: true,
                host: "127.0.0.1".to_string(),
                port: 39190,
                r#type: 0,
                max_players: 1000,
                last_players: 0,
                channel_players: 0,
                gateway: String::new(),
            },
            ServerEntry {
                id: 1,
                state: true,
                host: "10.0.0.10".to_string(),
                port: 39191,
                r#type: 3,
                max_players: 1000,
                last_players: 0,
                channel_players: 100,
                gateway: String::new(),
            },
        ];
        let mut chs = Vec::with_capacity(11);
        for i in 0..11 {
            chs.push(ChannelEntry {
                server_id: 1,
                id: i,
                r#type: 1,
                total_players: 0,
            });
        }
        let gs = game_server_state_ack(&srvs, &chs).expect("GameServerStateAck");
        assert_eq!(u16::from_le_bytes([gs[0], gs[1]]), 2400);

        let mut w = pb_proto_pb::packet::Writer::new(66);
        assert!(cs_write_u(&mut w, &"a".repeat(32), 66).is_ok());
        assert!(matches!(
            cs_write_u(&mut w, &"a".repeat(33), 66),
            Err(AuthPacketError::WriteUOverflow { .. })
        ));
    }

    #[derive(Deserialize)]
    struct MetaVectorDoc {
        db: MetaVectorDb,
        vectors: Vec<MetaVectorEntry>,
    }

    #[derive(Deserialize)]
    struct MetaVectorDb {
        account: MetaVectorAccount,
        wallet0: MetaVectorWallet,
    }

    #[derive(Deserialize)]
    struct MetaVectorAccount {
        player_id: String,
        username: String,
        nickname: String,
        rank: String,
        experience: String,
    }

    #[derive(Deserialize)]
    struct MetaVectorWallet {
        cash: i32,
        gold: i32,
        tags: i32,
    }

    #[derive(Deserialize)]
    struct MetaVectorEntry {
        conn: String,
        op: i32,
        hex: String,
        step: String,
    }

    fn decode_hex(s: &str) -> Vec<u8> {
        let trimmed = s.trim();
        let mut out = Vec::with_capacity(trimmed.len() / 2);
        let bytes = trimmed.as_bytes();
        let mut i = 0;
        while i + 1 < bytes.len() {
            let hi = std::str::from_utf8(&bytes[i..i + 2]).unwrap();
            out.push(u8::from_str_radix(hi, 16).unwrap());
            i += 2;
        }
        out
    }

    #[test]
    fn meta_vectors_parity() {
        let vec_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("PBLabs")
            .join("src")
            .join("net")
            .join("test")
            .join("meta-vectors.json");
        let raw = std::fs::read_to_string(&vec_path).expect("read meta-vectors.json");
        let doc: MetaVectorDoc = serde_json::from_str(&raw).expect("parse meta-vectors.json");

        let find_vec = |conn: &str, step: &str, op: i32| -> Vec<u8> {
            for v in &doc.vectors {
                if v.conn == conn && v.step == step && v.op == op {
                    let mut b = decode_hex(&v.hex);
                    if b.len() >= 2 && b[b.len() - 1] == 0 && b[b.len() - 2] == 0 {
                        b.truncate(b.len() - 2);
                    }
                    return b;
                }
            }
            panic!("vector {conn}/{step}/{op} not found");
        };

        // 1. PointCashAck (1061)
        let want_1061 = find_vec("auth-A", "login", 1061);
        let got_1061 = point_cash_ack(
            0,
            doc.db.wallet0.cash,
            doc.db.wallet0.gold,
            doc.db.wallet0.tags,
        );
        assert_eq!(got_1061, want_1061, "1061 mismatch");

        // 2. GetInvenInfoAck (2319)
        let want_2319 = find_vec("auth-A", "login", 2319);
        let n_items = u16::from_le_bytes([want_2319[8], want_2319[9]]) as usize;
        let mut inv_items = Vec::with_capacity(n_items);
        let mut off = 10;
        for _ in 0..n_items {
            let oid = u32::from_le_bytes([
                want_2319[off],
                want_2319[off + 1],
                want_2319[off + 2],
                want_2319[off + 3],
            ]) as i64;
            let id = u32::from_le_bytes([
                want_2319[off + 4],
                want_2319[off + 5],
                want_2319[off + 6],
                want_2319[off + 7],
            ]) as i32;
            let eq = want_2319[off + 8] as i32;
            let cnt = u32::from_le_bytes([
                want_2319[off + 9],
                want_2319[off + 10],
                want_2319[off + 11],
                want_2319[off + 12],
            ]);
            let mut it = ItemsModel::new(id, "", eq, cnt);
            it.object_id = oid;
            inv_items.push(it);
            off += 13;
        }
        let template_count = u16::from_le_bytes([want_2319[off], want_2319[off + 1]]) as usize;
        let got_2319 = get_inven_info_ack(&inv_items, template_count);
        assert_eq!(got_2319, want_2319, "2319 mismatch");

        // 3. GetCharaInfoAck (2453)
        let now = Utc.with_ymd_and_hms(2026, 9, 27, 12, 2, 0).unwrap();
        let mut acc = Account::new(now);
        acc.player_id = doc.db.account.player_id.parse().unwrap();
        acc.username = doc.db.account.username.clone();
        acc.nickname = doc.db.account.nickname.clone();
        acc.gold = doc.db.wallet0.gold;
        acc.cash = doc.db.wallet0.cash;
        acc.tags = doc.db.wallet0.tags;
        acc.rank = doc.db.account.rank.parse().unwrap();
        acc.exp = doc.db.account.experience.parse().unwrap();
        acc.inventory.items = inv_items;
        acc.character.characters = vec![
            CharacterModel {
                slot: 0,
                id: 601005,
                object_id: 151,
                ..Default::default()
            },
            CharacterModel {
                slot: 1,
                id: 601666,
                object_id: 0x4009_2e42,
                ..Default::default()
            },
            CharacterModel {
                slot: 2,
                id: 602002,
                object_id: 0x4009_2f92,
                ..Default::default()
            },
            CharacterModel {
                slot: 3,
                id: 602011,
                object_id: 154,
                ..Default::default()
            },
        ];
        acc.equipment.weapon_primary = 103004;
        acc.equipment.weapon_secondary = 202022;
        acc.equipment.weapon_melee = 301012;
        acc.equipment.weapon_explosive = 407056;
        acc.equipment.weapon_special = 508002;
        acc.equipment.chara_red_id = 601666;
        acc.equipment.chara_blue_id = 602002;
        acc.bonus.crosshair_color = 0;
        acc.age = 21;

        let want_2453 = find_vec("auth-A", "login", 2453);
        let got_2453 = get_chara_info_ack(&acc);
        assert_eq!(got_2453, want_2453, "2453 mismatch");

        // 4. GetUserInfoAck (2317)
        let want_2317 = find_vec("auth-A", "login", 2317);
        let minute_of_day = u32::from_le_bytes([
            want_2317[155],
            want_2317[156],
            want_2317[157],
            want_2317[158],
        ]);
        let now_2317 = Utc
            .with_ymd_and_hms(2026, 9, 27, minute_of_day / 60, minute_of_day % 60, 0)
            .unwrap();
        if want_2317[920] != 0 {
            acc.mission.at_mut(0).card_set_id = want_2317[920] as i32;
        }
        let att_data = &want_2317[1418..1418 + 468];
        let mut ev = EventVisitModel {
            id: u32::from_le_bytes([att_data[72], att_data[73], att_data[74], att_data[75]]) as i32,
            begin_date: u32::from_le_bytes([att_data[76], att_data[77], att_data[78], att_data[79]])
                as i64,
            ended_date: u32::from_le_bytes([att_data[80], att_data[81], att_data[82], att_data[83]])
                as i64,
            title: "ATTENDANCE TEST 31 DAYS".to_string(),
            checks: att_data[71] as i32,
            boxes: vec![VisitBox::default(); 31],
        };
        if ev.ended_date <= now_num64(&now_2317, "yyMMddHHmm") {
            ev.ended_date += 1i64 << 32;
        }
        let ev_check = &want_2317[1896..1896 + 9];
        acc.event.last_visit_check_day = ev_check[4] as i32;
        acc.event.last_visit_seq_type = ev_check[7] as i32;
        if ev_check[6] == 2 {
            acc.event.last_visit_date = 2_609_270_000;
        }
        let shop = ShopStore::new();
        for i in 0..31 {
            let bo = 96 + i * 12;
            let r1 = u32::from_le_bytes([
                att_data[bo + 4],
                att_data[bo + 5],
                att_data[bo + 6],
                att_data[bo + 7],
            ]) as i32;
            let r2 = u32::from_le_bytes([
                att_data[bo + 8],
                att_data[bo + 9],
                att_data[bo + 10],
                att_data[bo + 11],
            ]) as i32;
            ev.boxes[i] = VisitBox {
                reward1: r1,
                reward2: r2,
                is_both_reward: att_data[bo] == 1,
                reward_count: i32::from(r1 != 0) + i32::from(r2 != 0),
            };
            if r1 != 0 {
                shop.insert_packed_good_for_test(r1);
            }
            if r2 != 0 {
                shop.insert_packed_good_for_test(r2);
            }
        }
        let ds = DataStore::new();
        let next_begin =
            u32::from_le_bytes([att_data[84], att_data[85], att_data[86], att_data[87]]) as i64;
        let next_ended =
            u32::from_le_bytes([att_data[88], att_data[89], att_data[90], att_data[91]]) as i64;
        ds.set_visit_events(vec![
            ev.clone(),
            EventVisitModel {
                id: ev.id + 1,
                begin_date: next_begin,
                ended_date: next_ended,
                ..Default::default()
            },
        ]);

        let got_2317 = get_user_info_ack(
            &acc,
            &ClanModel::default(),
            Some(&ds),
            Some(&shop),
            Some(&ev),
            true,
            now_2317,
        )
        .expect("get_user_info_ack");
        assert_eq!(got_2317, want_2317, "2317 mismatch");
    }
}
