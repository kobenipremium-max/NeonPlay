use bevy::prelude::*;
use ewebsock::{WsEvent, WsMessage, WsReceiver, WsSender};
use pb_proto_pb::cmess::{
    build_encrypted_frame, cmess_encrypt, next_session_seed, read_connect_ack, FrameDecoder,
    MODE_AUTH,
};
use pb_proto_pb::packet::{PacketError, Reader, Writer};
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use web_time::Instant;

use crate::net::zlib::inflate_zlib;
use crate::state::catalog_data::{self, item_description, item_display_name, map_name_by_id};
use crate::state::{
    AccountState, ActiveBattleItem, AppScreen, ChannelInfo, CharaSlot, ChatChannel, ChatLine,
    ClanApplicant, ClanHighlight, ClanInfo, ClanMember, ClanState, ClanSummary, ClanWarMember,
    ClanWarRoster, ClanWarTeam, EquipPair, FriendInfo, GameServerInfo, GoodsOption,
    InspectorResult, InventoryItem, InventoryState, LobbyPlayerInfo, LobbyState, MatchHudState,
    NoteInfo, ProfileMissionState, RecordStats, RoomPlayerInfo, RoomState, RoomSummary,
    ShopCatalogEntry, ShopGoodEntry, ShopItemEntry, ShopRepairEntry, ShopState, SlotInfo,
    SocialState, ToastMessage,
};

pub mod op {
    pub const BASE_CONNECT_ACK: u16 = 2306;
    pub const BASE_LOGIN_REQ: u16 = 1281;
    pub const BASE_LOGIN_ACK: u16 = 1283;
    pub const BASE_KEEP_ALIVE_REQ: u16 = 2309;
    pub const BASE_USER_LEAVE_REQ: u16 = 2328;
    pub const BASE_USER_LEAVE_ACK: u16 = 2329;
    pub const BASE_USER_ENTER_REQ: u16 = 2330;
    pub const BASE_USER_ENTER_ACK: u16 = 2331;
    pub const BASE_GET_CHANNELLIST_REQ: u16 = 2332;
    pub const BASE_GET_CHANNELLIST_ACK: u16 = 2333;
    pub const BASE_SELECT_CHANNEL_REQ: u16 = 2334;
    pub const BASE_SELECT_CHANNEL_ACK: u16 = 2335;
    pub const BASE_GAME_SERVER_STATE_REQ: u16 = 2399;
    pub const BASE_GAME_SERVER_STATE_ACK: u16 = 2400;

    pub const GET_USER_INFO_REQ: u16 = 2316;
    pub const GET_USER_INFO_ACK: u16 = 2317;
    pub const GET_INVEN_INFO_REQ: u16 = 2318;
    pub const GET_INVEN_INFO_ACK: u16 = 2319;
    pub const GET_OPTION_REQ: u16 = 2320;
    pub const GET_POINT_CASH_REQ: u16 = 1060;
    pub const GET_POINT_CASH_ACK: u16 = 1061;
    pub const GET_CHARA_INFO_ACK: u16 = 2453;
    pub const BASE_RANK_UP_ACK: u16 = 2343;
    pub const MYINFO_RECORD_ACK: u16 = 2369;
    pub const MYINFO_BASIC_ACK: u16 = 2371;
    pub const INV_ITEM_DATA_ACK: u16 = 2395;
    pub const CHANGE_INVENTORY_ACK: u16 = 3082;
    pub const INVENTORY_GET_INFO_ACK: u16 = 3334;

    pub const LOBBY_ENTER_REQ: u16 = 2583;
    pub const LOBBY_ENTER_ACK: u16 = 2584;
    pub const LOBBY_GET_ROOMLIST_REQ: u16 = 2587;
    pub const LOBBY_GET_ROOMLIST_ACK: u16 = 2588;
    pub const LOBBY_GET_ROOMINFOADD_REQ: u16 = 2567;
    pub const LOBBY_GET_ROOMINFOADD_ACK: u16 = 2568;

    // Shop & Inventory
    pub const SHOP_GET_SAILLIST_REQ: u16 = 1029;
    pub const SHOP_GET_SAILLIST_ACK: u16 = 1030;
    pub const SHOP_GOODSLIST_ACK: u16 = 1037;
    pub const SHOP_ITEMLIST_ACK: u16 = 1039;
    pub const SHOP_MATCHINGLIST_VER_ACK: u16 = 1041;
    pub const SHOP_MATCHINGLIST_ACK: u16 = 1042;
    pub const SHOP_GOODS_BUY_REQ: u16 = 1045;
    pub const SHOP_GOODS_BUY_ACK: u16 = 1047;
    pub const SHOP_GOODS_GIFT_REQ: u16 = 1048;
    pub const SHOP_GOODS_GIFT_ACK: u16 = 1049;
    pub const EQUIP_SINGLE_REQ: u16 = 1050;
    pub const ITEM_AUTH_ACK: u16 = 1051;
    pub const USE_ITEM_REQ: u16 = 1052;
    pub const SHOP_AUTH_GIFT_REQ: u16 = 1056;
    pub const SHOP_AUTH_GIFT_ACK: u16 = 1057;
    pub const SHOP_DELETE_ITEM_ACK: u16 = 1059;
    pub const SHOP_REPAIRLIST_ACK: u16 = 1075;
    pub const SHOP_FLASH_SALE_ACK: u16 = 1120;
    pub const SHOP_BATTLEBOX_ACK: u16 = 7426;
    pub const CHAR_CREATE_CHARA_REQ: u16 = 6145;
    pub const CHAR_CREATE_CHARA_ACK: u16 = 6146;
    pub const CHAR_CHANGE_EQUIP_REQ: u16 = 6149;
    pub const CHAR_CHANGE_EQUIP_ACK: u16 = 6150;
    pub const CHAR_DELETE_CHARA_REQ: u16 = 6151;
    pub const CHAR_DELETE_CHARA_ACK: u16 = 6152;
    pub const ROOM_GET_USER_ITEM_ACK: u16 = 3647;

    // Room & Battle
    pub const ROOM_JOIN_REQ: u16 = 3585;
    pub const ROOM_JOIN_ACK: u16 = 3586;
    pub const ROOM_GET_SLOTONEINFO_ACK: u16 = 3588;
    pub const ROOM_CREATE_REQ: u16 = 3592;
    pub const ROOM_CREATE_ACK: u16 = 3593;
    pub const ROOM_GET_SLOTINFO_ACK: u16 = 3595;
    pub const ROOM_GET_PLAYERINFO_REQ: u16 = 3596;
    pub const ROOM_GET_PLAYERINFO_ACK: u16 = 3597;
    pub const ROOM_GET_NICKNAME_ACK: u16 = 3599;
    pub const ROOM_CHANGE_ROOMINFO_ACK: u16 = 3601;
    pub const ROOM_CHANGE_SLOT_REQ: u16 = 3604;
    pub const ROOM_PERSONAL_TEAM_CHANGE_REQ: u16 = 3609;
    pub const ROOM_REQUEST_MAIN_CHANGE_WHO_REQ: u16 = 3615;
    pub const ROOM_REQUEST_MAIN_CHANGE_WHO_ACK: u16 = 3616;
    pub const ROOM_TEAM_BALANCE_ACK: u16 = 3622;
    pub const ROOM_GET_COLOR_NICK_ACK: u16 = 3629;
    pub const ROOM_CHANGE_ROOM_OPTIONINFO_ACK: u16 = 3637;
    pub const ROOM_GET_NICK_OUTLINE_COLOR_ACK: u16 = 3639;
    pub const ROOM_CHANGE_ROOMINFO_REQ: u16 = 3640;
    pub const ROOM_LOADING_START_REQ: u16 = 3657;
    pub const ROOM_LOADING_START_ACK: u16 = 3659;
    pub const ROOM_GET_COLOR_MUZZLE_FLASH_ACK: u16 = 3671;
    pub const BATTLE_READYBATTLE_REQ: u16 = 5123;
    pub const BATTLE_READYBATTLE_ACK: u16 = 5124;
    pub const BATTLE_START_COUNTDOWN_ACK: u16 = 5126;
    pub const BATTLE_START_GAME_ACK: u16 = 5127;
    pub const BATTLE_PRESTARTBATTLE_REQ: u16 = 5129;
    pub const BATTLE_PRESTARTBATTLE_ACK: u16 = 5130;
    pub const BATTLE_STARTBATTLE_REQ: u16 = 5131;
    pub const BATTLE_STARTBATTLE_ACK: u16 = 5132;
    pub const BATTLE_GIVEUPBATTLE_REQ: u16 = 5133;
    pub const BATTLE_GIVEUPBATTLE_ACK: u16 = 5134;
    pub const BATTLE_DEATH_REQ: u16 = 5135;
    pub const BATTLE_DEATH_ACK: u16 = 5136;
    pub const BATTLE_RESPAWN_REQ: u16 = 5137;
    pub const BATTLE_RESPAWN_ACK: u16 = 5138;
    pub const BATTLE_ENDBATTLE_ACK: u16 = 5140;
    pub const BATTLE_ROUND_PRE_START_ACK: u16 = 5151;
    pub const BATTLE_ROUND_START_ACK: u16 = 5153;
    pub const BATTLE_ROUND_END_ACK: u16 = 5155;
    pub const BATTLE_MISSION_BOMB_INSTALL_REQ: u16 = 5156;
    pub const BATTLE_MISSION_BOMB_INSTALL_ACK: u16 = 5157;
    pub const BATTLE_MISSION_BOMB_UNINSTALL_REQ: u16 = 5158;
    pub const BATTLE_MISSION_BOMB_UNINSTALL_ACK: u16 = 5159;
    pub const BATTLE_MISSION_GENERATOR_INFO_REQ: u16 = 5166;
    pub const BATTLE_MISSION_GENERATOR_INFO_ACK: u16 = 5167;
    pub const BATTLE_TIMERSYNC_REQ: u16 = 5168;
    pub const SERVER_KICK_PLAYER_ACK: u16 = 3075;
    pub const SERVER_KICK_BATTLE_ACK: u16 = 3076;

    // Clan & Clan War
    pub const CLAN_ENTER_REQ: u16 = 769;
    pub const CLAN_ENTER_ACK: u16 = 770;
    pub const CLAN_LEAVE_REQ: u16 = 771;
    pub const CLAN_LEAVE_ACK: u16 = 772;
    pub const CLAN_DETAIL_REQ: u16 = 800;
    pub const CLAN_DETAIL_ACK: u16 = 801;
    pub const CLAN_MEMBER_CTX_REQ: u16 = 802;
    pub const CLAN_MEMBER_CTX_ACK: u16 = 803;
    pub const CLAN_MEMBER_LIST_REQ: u16 = 804;
    pub const CLAN_MEMBER_LIST_ACK: u16 = 805;
    pub const CLAN_CREATE_REQ: u16 = 806;
    pub const CLAN_CREATE_ACK: u16 = 807;
    pub const CLAN_CLOSE_REQ: u16 = 808;
    pub const CLAN_CLOSE_ACK: u16 = 809;
    pub const CLAN_JOIN_REQ: u16 = 812;
    pub const CLAN_JOIN_ACK: u16 = 813;
    pub const CLAN_CANCEL_REQ: u16 = 814;
    pub const CLAN_CANCEL_ACK: u16 = 815;
    pub const CLAN_REQ_CTX_REQ: u16 = 816;
    pub const CLAN_REQ_CTX_ACK: u16 = 817;
    pub const CLAN_REQ_LIST_REQ: u16 = 818;
    pub const CLAN_REQ_LIST_ACK: u16 = 819;
    pub const CLAN_ACCEPT_REQ: u16 = 822;
    pub const CLAN_ACCEPT_ACK: u16 = 823;
    pub const CLAN_ACCEPT_RESULT_PUSH: u16 = 824;
    pub const CLAN_DENY_REQ: u16 = 825;
    pub const CLAN_DENY_ACK: u16 = 826;
    pub const CLAN_SECEDE_REQ: u16 = 828;
    pub const CLAN_SECEDE_ACK: u16 = 829;
    pub const CLAN_DEPORT_REQ: u16 = 830;
    pub const CLAN_DEPORT_ACK: u16 = 831;
    pub const CLAN_DEPORTED_PUSH: u16 = 832;
    pub const CLAN_MASTER_REQ: u16 = 833;
    pub const CLAN_MASTER_ACK: u16 = 834;
    pub const CLAN_STAFF_REQ: u16 = 836;
    pub const CLAN_STAFF_ACK: u16 = 837;
    pub const CLAN_REGULAR_REQ: u16 = 839;
    pub const CLAN_REGULAR_ACK: u16 = 840;
    pub const CLAN_MEMBER_INFO_PUSH: u16 = 845;
    pub const CLAN_MEMBER_LEAVE_PUSH: u16 = 849;
    pub const CLAN_MEMBER_STATUS_PUSH: u16 = 851;
    pub const CLAN_CHAT_REQ: u16 = 854;
    pub const CLAN_CHAT_ACK: u16 = 855;
    pub const CLAN_MARK_REQ: u16 = 856;
    pub const CLAN_MARK_ACK: u16 = 857;
    pub const CLAN_NOTICE_REQ: u16 = 858;
    pub const CLAN_NOTICE_ACK: u16 = 859;
    pub const CLAN_INTRO_REQ: u16 = 860;
    pub const CLAN_INTRO_ACK: u16 = 861;
    pub const CLAN_MANAGE_REQ: u16 = 868;
    pub const CLAN_MANAGE_ACK: u16 = 869;
    pub const CLAN_INVITE_REQ: u16 = 888;
    pub const CLAN_INVITE_ACK: u16 = 889;
    pub const CLAN_INVITE_ACCEPT_REQ: u16 = 890;
    pub const CLAN_INVITE_ERR_ACK: u16 = 891;
    pub const CLAN_INVITE_RESULT_PUSH: u16 = 1922;
    pub const CLAN_LIST_REQ: u16 = 997;
    pub const CLAN_LIST_ACK: u16 = 1000;
    pub const CLAN_SIMPLE_REQ: u16 = 1001;
    pub const CLAN_SIMPLE_ACK: u16 = 1002;
    pub const CW_LIST_REQ: u16 = 6916;
    pub const CW_COUNT_ACK: u16 = 6915;
    pub const CW_LIST_ACK: u16 = 6917;
    pub const CW_CREATE_REQ: u16 = 6918;
    pub const CW_CREATE_ACK: u16 = 6919;
    pub const CW_JOIN_REQ: u16 = 6920;
    pub const CW_JOIN_ACK: u16 = 6921;
    pub const CW_LEAVE_REQ: u16 = 6922;
    pub const CW_LEAVE_ACK: u16 = 6923;
    pub const CW_MATCHMAKING_REQ: u16 = 6932;
    pub const CW_MATCHMAKING_ACK: u16 = 6933;
    pub const CW_CANCEL_REQ: u16 = 6934;
    pub const CW_CANCEL_ACK: u16 = 6935;

    // Social, Chat, Missions, Titles, Vote
    pub const FRIEND_LIST_ACK: u16 = 1810;
    pub const FRIEND_INVITE_REQ: u16 = 1811;
    pub const FRIEND_INVITE_ERR_ACK: u16 = 1812;
    pub const FRIEND_CHANGE_ACK: u16 = 1815;
    pub const FRIEND_ACCEPT_REQ: u16 = 1816;
    pub const FRIEND_ACCEPT_ERR_ACK: u16 = 1817;
    pub const FRIEND_DELETE_REQ: u16 = 1820;
    pub const FRIEND_DELETE_ACK: u16 = 1821;
    pub const WHISPER_NICK_REQ: u16 = 1826;
    pub const WHISPER_ERR_ACK: u16 = 1827;
    pub const WHISPER_ACK: u16 = 1830;
    pub const NOTE_SEND_REQ: u16 = 1921;
    pub const NOTE_SEND_ACK: u16 = 1922;
    pub const NOTE_LIST_ACK: u16 = 1925;
    pub const NOTE_READ_REQ: u16 = 1926;
    pub const NOTE_READ_ACK: u16 = 1927;
    pub const NOTE_DELETE_REQ: u16 = 1928;
    pub const NOTE_DELETE_ACK: u16 = 1929;
    pub const NOTE_REPLY_REQ: u16 = 1930;
    pub const NOTE_RECEIVE_ACK: u16 = 1931;
    pub const FIND_USER_REQ: u16 = 2426;
    pub const USER_DETAIL_ACK: u16 = 2438;
    pub const CHAT_REQ: u16 = 2384;
    pub const LOBBY_CHAT_ACK: u16 = 2571;
    pub const ROOM_CHAT_ACK: u16 = 3606;
    pub const BUG_REPORT_REQ: u16 = 9001;
    pub const BUG_REPORT_ACK: u16 = 9002;

    pub const MISSION_INFO_ACK: u16 = 2355;
    pub const MISSION_CHANGE_ACK: u16 = 2359;
    pub const MISSION_ACTIVE_REQ: u16 = 2360;
    pub const MISSION_ACTIVE_ACK: u16 = 2361;
    pub const MISSION_BUY_REQ: u16 = 2364;
    pub const MISSION_BUY_ACK: u16 = 2365;
    pub const MISSION_DELETE_REQ: u16 = 2366;
    pub const MISSION_DELETE_ACK: u16 = 2367;
    pub const MEDAL_INFO_ACK: u16 = 2363;
    pub const TITLE_CHANGE_REQ: u16 = 2376;
    pub const TITLE_CHANGE_ACK: u16 = 2377;
    pub const TITLE_EQUIP_REQ: u16 = 2378;
    pub const TITLE_EQUIP_ACK: u16 = 2379;
    pub const TITLE_RELEASE_REQ: u16 = 2380;
    pub const TITLE_RELEASE_ACK: u16 = 2381;
    pub const TITLE_INFO_ACK: u16 = 2383;

    pub const VOTE_KICK_START_REQ: u16 = 5190;
    pub const VOTE_KICK_START: u16 = 5193;
    pub const VOTE_KICK_REQ: u16 = 5194;
    pub const VOTE_KICK_RESULT: u16 = 5197;
    pub const VOTE_KICK_CANCEL: u16 = 5199;
    pub const VOTE_KICK_CURRENT: u16 = 5201;
    pub const VOTE_KICKED: u16 = 5203;
    pub const VOTE_LEADER_START_REQ: u16 = 9010;
    pub const VOTE_LEADER_START: u16 = 9013;
    pub const VOTE_LEADER_REQ: u16 = 9014;
    pub const VOTE_LEADER_CURRENT: u16 = 9017;
    pub const VOTE_LEADER_RESULT: u16 = 9019;
    pub const VOTE_LEADER_CANCEL: u16 = 9021;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PbConnPhase {
    Disconnected,
    AuthConnecting,
    AuthMetaSync,
    AuthReady,
    GameConnecting,
    ChannelSelect,
    GameReady,
}

pub struct PbSocketSession {
    pub sender: Option<WsSender>,
    pub receiver: Option<WsReceiver>,
    pub decoder: FrameDecoder,
    pub seed: i32,
    pub client_key: [u8; 16],
    pub connected_ack: bool,
    pub target: String,
    pub last_keepalive_sec: f64,
    pub last_ping_sec: f64,
    pub pending_out: VecDeque<WsMessage>,
}

impl Default for PbSocketSession {
    fn default() -> Self {
        Self {
            sender: None,
            receiver: None,
            decoder: FrameDecoder::default(),
            seed: 0,
            client_key: [0u8; 16],
            connected_ack: false,
            target: String::new(),
            last_keepalive_sec: 0.0,
            last_ping_sec: 0.0,
            pending_out: VecDeque::new(),
        }
    }
}

impl PbSocketSession {
    pub fn open(&mut self, ws_base: &str, target: &str) -> Result<(), String> {
        self.close();
        let url = format!("{}/tcp?target={target}", ws_base.trim_end_matches('/'));
        let (sender, receiver) =
            ewebsock::connect(&url, ewebsock::Options::default()).map_err(|e| format!("{e}"))?;
        self.sender = Some(sender);
        self.receiver = Some(receiver);
        self.target = target.to_string();
        self.decoder = FrameDecoder::default();
        self.connected_ack = false;
        self.seed = 0;
        self.pending_out.clear();
        Ok(())
    }

    pub fn close(&mut self) {
        self.sender = None;
        self.receiver = None;
        self.connected_ack = false;
        self.pending_out.clear();
    }

    pub fn send_packet(&mut self, opcode: u16, body: Option<&[u8]>) {
        if !self.connected_ack {
            return;
        }
        self.seed = next_session_seed(self.seed);
        let body_len = body.map_or(0, |b| b.len());
        let mut w = Writer::new(4 + body_len);
        w.write_h(opcode).write_h(self.seed as u16);
        if let Some(b) = body {
            w.write_b(b);
        }
        let plain = w.into_bytes();
        let enc = cmess_encrypt(&self.client_key, &plain, MODE_AUTH, None);
        let frame = build_encrypted_frame(&enc);
        self.pending_out.push_back(WsMessage::Binary(frame));
    }

    pub fn send_text(&mut self, json_str: String) {
        self.pending_out.push_back(WsMessage::Text(json_str));
    }

    pub fn flush(&mut self) {
        if let Some(tx) = self.sender.as_mut() {
            while let Some(msg) = self.pending_out.pop_front() {
                tx.send(msg);
            }
        }
    }
}

/// `!Send` WebSocket holder for Bevy (matches `ewebsock` on `wasm32`).
#[derive(Default)]
pub struct PbWsTransport {
    pub auth: PbSocketSession,
    pub game: PbSocketSession,
}

#[derive(Default)]
pub struct ShopAssembler {
    chunks: HashMap<u16, (u32, Vec<u8>, usize)>,
    raw: HashMap<u16, Vec<u8>>,
    pub version: u32,
}

impl ShopAssembler {
    pub fn push_chunk(&mut self, op_code: u16, r: &mut Reader<'_>) -> Result<bool, PacketError> {
        let total = r.read_d()? as usize;
        let offset = r.read_d()? as usize;
        let len = r.read_d()? as usize;
        let data = r.read_b(len)?;
        let entry = self
            .chunks
            .entry(op_code)
            .or_insert_with(|| (total as u32, vec![0u8; total], 0));
        if entry.1.len() != total {
            *entry = (total as u32, vec![0u8; total], 0);
        }
        if offset + data.len() <= entry.1.len() {
            entry.1[offset..offset + data.len()].copy_from_slice(&data);
            entry.2 += data.len();
        }
        if entry.2 >= entry.1.len() {
            let full = entry.1.clone();
            self.raw.insert(op_code, full);
            return Ok(true);
        }
        Ok(false)
    }

    pub fn take_raw(&mut self, op_code: u16) -> Option<Vec<u8>> {
        self.raw.remove(&op_code)
    }
}

#[derive(Resource)]
pub struct PbSessionManager {
    pub phase: PbConnPhase,
    pub ws_base: String,
    pub boot_at: Instant,
    pub shop_asm: ShopAssembler,
    pub rtt_samples: VecDeque<u32>,
    pub smoothed_ping: Option<u32>,
    pub match_exit_at_sec: Option<f64>,
    pub pending_server_idx: Option<usize>,
    pub pending_channel_idx: Option<u16>,
    pub pending_enter_game: bool,
    pub pending_auto_nick_check: bool,
    pub pending_inspect_slot: Option<u8>,
    pub last_room_poll_sec: f64,
    pub awaiting_lobby_after_create: bool,
    pub pending_create_allies: u8,
    pub pending_create_bot_diff: u8,
    pub pending_create_bot_count: u8,
    pub pending_use_item: Option<(u32, u32)>,
}

impl Default for PbSessionManager {
    fn default() -> Self {
        Self {
            phase: PbConnPhase::Disconnected,
            ws_base: String::new(),
            boot_at: Instant::now(),
            shop_asm: ShopAssembler::default(),
            rtt_samples: VecDeque::with_capacity(5),
            smoothed_ping: None,
            match_exit_at_sec: None,
            pending_server_idx: None,
            pending_channel_idx: None,
            pending_enter_game: false,
            pending_auto_nick_check: false,
            pending_inspect_slot: None,
            last_room_poll_sec: 0.0,
            awaiting_lobby_after_create: false,
            pending_create_allies: 0,
            pending_create_bot_diff: 5,
            pending_create_bot_count: 0,
            pending_use_item: None,
        }
    }
}

impl PbSessionManager {
    pub fn record_ws_ping(&mut self, rtt_ms: u32, now_sec: f64) {
        if let Some(exit_at) = self.match_exit_at_sec {
            // 2.5s post-match teardown grace: drop WebGL hitch spikes > 65ms / 1.6x baseline
            if now_sec - exit_at < 2.5 {
                let ref_ms = self.smoothed_ping.unwrap_or(45);
                if rtt_ms > ref_ms.saturating_mul(16).saturating_div(10).max(65) {
                    return;
                }
            }
        }
        self.rtt_samples.push_back(rtt_ms.max(1));
        while self.rtt_samples.len() > 5 {
            self.rtt_samples.pop_front();
        }
        let mut sorted: Vec<u32> = self.rtt_samples.iter().copied().collect();
        sorted.sort_unstable();
        let med = sorted[sorted.len() / 2];
        self.smoothed_ping = Some(match self.smoothed_ping {
            None => med,
            Some(prev) if prev.abs_diff(med) <= 2 => med,
            Some(prev) => {
                let alpha = if med > prev { 0.45 } else { 0.65 };
                (prev as f32 + (med as f32 - prev as f32) * alpha).round() as u32
            }
        });
    }

    pub fn notify_match_exited(&mut self) {
        self.match_exit_at_sec = Some(self.boot_at.elapsed().as_secs_f64());
    }
}

#[derive(Deserialize)]
struct TcpControlText {
    t: String,
    #[serde(default)]
    t0: Option<f64>,
    #[serde(default)]
    ticket: Option<String>,
    #[serde(default)]
    pid: Option<String>,
    #[serde(default)]
    #[serde(rename = "matchMode")]
    match_mode: Option<String>,
    #[serde(default)]
    #[serde(rename = "matchUrl")]
    match_url: Option<String>,
}

fn stable_mac_bytes() -> [u8; 6] {
    let mut mac = [0u8; 6];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut mac);
    mac[0] = (mac[0] & 0xfe) | 0x02;
    mac
}

pub fn build_login_req(token: &[u8]) -> Vec<u8> {
    let ufl = "c9bb7c4f004ede8ed47e11ca58721167";
    let mut w = Writer::new(128 + token.len());
    w.write_b(&[0x00, 0x57, 0x45, 0x42]);
    w.write_b(&stable_mac_bytes());
    w.zeros(21);
    w.write_h(1280).write_h(720);
    w.zeros(10);
    w.write_c(ufl.len() as u8).write_s(ufl, ufl.len());
    w.zeros(16);
    w.write_c(9); // locale
    w.write_c(122).write_c(0); // client version 122.0
    w.zeros(1);
    w.write_h(token.len() as u16).write_b(token);
    w.into_bytes()
}

pub fn build_create_room_req(lobby: &LobbyState) -> Vec<u8> {
    let d = &lobby.create_room_draft;
    let mode = catalog_data::ROOM_MODES
        .get(d.mode_index)
        .copied()
        .unwrap_or(catalog_data::ROOM_MODES[0]);
    let mut w_flag: u16 = mode.weapons_flag;
    if !mode.is_ai {
        if !d.allow_primary {
            w_flag &= !0x0008;
        }
        if !d.allow_secondary {
            w_flag &= !0x0004;
        }
        if !d.allow_throw {
            w_flag &= !0x0001;
        }
    }
    let mut w = Writer::new(260);
    w.write_d(0)
        .write_u(&d.name, 46)
        .write_c(d.map_id)
        .write_c(mode.rule)
        .write_c(mode.stage)
        .write_c(mode.room_type)
        .write_c(1) // READY
        .write_c(0)
        .write_c(d.max_players.clamp(2, 16))
        .write_c(0)
        .write_h(w_flag)
        .write_d(0)
        .write_h(0)
        .write_d(0)
        .write_h(0)
        .write_u("", 66)
        .write_d(d.kill_time as u32)
        .write_c(if d.limit_enter { 1 } else { 0 })
        .write_c(0)
        .write_h(d.balance_type)
        .zeros(24)
        .write_c(1) // cdFlag
        .zeros(4)
        .write_c(0)
        .write_h(0)
        .write_s(if d.password_enabled { &d.password } else { "" }, 4)
        .zeros(68);
    if mode.is_ai {
        w.write_c(d.bot_count.clamp(1, 8))
            .write_c(d.bot_difficulty.clamp(1, 10))
            .write_c(0);
    } else {
        w.write_c(0).write_c(0).write_c(0);
    }
    w.into_bytes()
}

pub fn build_change_room_info_req(room: &RoomState, lobby: &LobbyState) -> Vec<u8> {
    let d = &lobby.create_room_draft;
    let mode = catalog_data::ROOM_MODES
        .get(d.mode_index)
        .copied()
        .unwrap_or(catalog_data::ROOM_MODES[0]);
    let mut w = Writer::new(260);
    w.write_d(room.room_id as u32)
        .write_u(&d.name, 46)
        .write_c(d.map_id)
        .write_c(mode.rule)
        .write_c(mode.stage)
        .write_c(mode.room_type)
        .write_c(1)
        .write_c(room.slots.iter().filter(|s| !s.nick.is_empty()).count() as u8)
        .write_c(d.max_players.clamp(2, 16))
        .write_c(0)
        .write_h(mode.weapons_flag)
        .write_d(0)
        .write_h(0)
        .write_d(0)
        .write_h(0)
        .write_u(
            room.slots
                .get(room.leader_slot.max(0) as usize)
                .map(|s| s.nick.as_str())
                .unwrap_or(""),
            66,
        )
        .write_d(d.kill_time as u32)
        .write_c(if d.limit_enter { 1 } else { 0 })
        .write_c(0)
        .write_h(d.balance_type)
        .zeros(24)
        .write_c(5)
        .zeros(4)
        .write_c(0)
        .write_h(0)
        .write_c(if mode.is_ai { d.bot_count } else { 0 })
        .write_c(if mode.is_ai { d.bot_difficulty } else { 0 });
    if d.password_enabled {
        w.write_c(1).write_s(&d.password, 4);
    } else {
        w.write_c(1).write_s("", 4);
    }
    w.into_bytes()
}

pub fn build_char_change_equip_req(account: &AccountState) -> Vec<u8> {
    let mut w = Writer::new(256);
    w.write_c(0); // emoticons count
    w.write_c(0); // emoticonsChanged
    w.write_d(account.equipped_loadout.accessory.item_id)
        .write_d(account.equipped_loadout.accessory.object_id)
        .write_c(0);
    w.write_c(0).write_h(0); // couponsDisable
    w.write_c(0).write_h(0); // couponsEnable
    w.write_c(0);
    let pairs = account.equipped_loadout.to_18_pairs();
    for (i, p) in pairs.iter().enumerate() {
        if (5..=7).contains(&i) {
            w.write_d(0).write_d(0);
        } else {
            w.write_d(p.item_id).write_d(p.object_id);
        }
    }
    w.write_c(1); // equipChanged
    w.write_c(0).write_c(0); // items3
    let red_slot = account.equipped_loadout.chara_slots.first().copied().unwrap_or(0xff);
    let blue_slot = account.equipped_loadout.chara_slots.get(1).copied().unwrap_or(0xff);
    w.write_c(2).write_c(red_slot).write_c(blue_slot);
    w.into_bytes()
}

pub fn build_respawn_req(account: &AccountState, weapons_flag: u16) -> Vec<u8> {
    let mut w = Writer::new(160);
    let pairs = account.equipped_loadout.to_18_pairs();
    for (i, p) in pairs.iter().enumerate() {
        if (5..=7).contains(&i) {
            w.write_d(0).write_d(0);
        } else {
            w.write_d(p.item_id).write_d(p.object_id);
        }
    }
    w.write_h(weapons_flag)
        .write_d(account.equipped_loadout.accessory.item_id)
        .write_d(account.equipped_loadout.accessory.object_id);
    w.into_bytes()
}

#[allow(clippy::too_many_arguments)]
pub fn poll_pb_websockets(
    mut mgr: ResMut<PbSessionManager>,
    mut ws: NonSendMut<PbWsTransport>,
    mut account: ResMut<AccountState>,
    mut lobby: ResMut<LobbyState>,
    mut room: ResMut<RoomState>,
    mut shop: ResMut<ShopState>,
    mut inventory: ResMut<InventoryState>,
    mut clan: ResMut<ClanState>,
    mut social: ResMut<SocialState>,
    mut profile: ResMut<ProfileMissionState>,
    mut match_hud: ResMut<MatchHudState>,
    mut next_screen: ResMut<NextState<AppScreen>>,
    cur_screen: Res<State<AppScreen>>,
) {
    let now_sec = mgr.boot_at.elapsed().as_secs_f64();

    // Flush outgoing packets first
    ws.auth.flush();
    ws.game.flush();

    // Periodic KeepAlive + Ping on Auth/Game
    if ws.auth.connected_ack && now_sec - ws.auth.last_keepalive_sec >= 25.0 {
        ws.auth.last_keepalive_sec = now_sec;
        ws.auth.send_packet(op::BASE_KEEP_ALIVE_REQ, None);
    }
    if ws.game.connected_ack {
        if now_sec - ws.game.last_keepalive_sec >= 25.0 {
            ws.game.last_keepalive_sec = now_sec;
            ws.game.send_packet(op::BASE_KEEP_ALIVE_REQ, None);
        }
        if now_sec - ws.game.last_ping_sec >= 2.5 {
            ws.game.last_ping_sec = now_sec;
            let ping = format!("{{\"t\":\"ping\",\"t0\":{:.2}}}", now_sec * 1000.0);
            ws.game.send_text(ping);
        }
        if *cur_screen.get() == AppScreen::Lobby && now_sec - mgr.last_room_poll_sec >= 4.0 {
            mgr.last_room_poll_sec = now_sec;
            ws.game.send_packet(op::LOBBY_GET_ROOMLIST_REQ, None);
        }
    }

    // Drain Auth WS events
    let ws = &mut *ws;
    let auth_events = drain_ws_events(&ws.auth.receiver);
    for ev in auth_events {
        match ev {
            WsEvent::Opened => {
                mgr.phase = PbConnPhase::AuthConnecting;
            }
            WsEvent::Message(WsMessage::Text(txt)) => {
                if let Ok(ctrl) = serde_json::from_str::<TcpControlText>(&txt) {
                    if ctrl.t == "enterTicket" {
                        if let Some(t) = ctrl.ticket {
                            room.enter_ticket = Some(t);
                        }
                    }
                }
            }
            WsEvent::Message(WsMessage::Binary(chunk)) => {
                let frames = ws.auth.decoder.push(&chunk);
                for f in frames {
                    if f.encrypted || f.payload.len() < 2 {
                        continue;
                    }
                    let opcode = u16::from_le_bytes([f.payload[0], f.payload[1]]);
                    let mut r = Reader::new(&f.payload, 2);
                    handle_auth_packet(
                        opcode,
                        &mut r,
                        &mut mgr,
                        &mut ws.auth,
                        &mut ws.game,
                        &mut account,
                        &mut lobby,
                        &mut inventory,
                        &mut social,
                        &mut profile,
                        &mut next_screen,
                    );
                }
            }
            WsEvent::Error(e) => {
                account.auth_busy = false;
                account.auth_error = Some(format!("Koneksi Auth error: {e}"));
                lobby.error_banner = Some(format!("Koneksi Auth error: {e}"));
            }
            WsEvent::Closed => {
                if mgr.phase == PbConnPhase::AuthConnecting || mgr.phase == PbConnPhase::AuthMetaSync {
                    account.auth_busy = false;
                }
                if mgr.pending_enter_game {
                    open_pending_game(&mut mgr, &mut lobby, &mut ws.game);
                }
            }
            WsEvent::Message(_) => {}
        }
    }

    // Drain Game WS events
    let game_events = drain_ws_events(&ws.game.receiver);
    for ev in game_events {
        match ev {
            WsEvent::Opened => {
                mgr.phase = PbConnPhase::GameConnecting;
            }
            WsEvent::Message(WsMessage::Text(txt)) => {
                if let Ok(ctrl) = serde_json::from_str::<TcpControlText>(&txt) {
                    match ctrl.t.as_str() {
                        "pong" => {
                            if let Some(t0) = ctrl.t0 {
                                let rtt = ((now_sec * 1000.0) - t0).max(1.0).round() as u32;
                                mgr.record_ws_ping(rtt, now_sec);
                                lobby.server_ping_ms = mgr.smoothed_ping;
                                if let Some(ms) = mgr.smoothed_ping {
                                    lobby.server_status_label = format!("ONLINE · {ms} ms");
                                }
                            }
                        }
                        "signalTicket" => {
                            room.signal_ticket = ctrl.ticket;
                            room.match_mode = ctrl.match_mode;
                            if let Some(mu) = ctrl.match_url {
                                room.match_ws_url = Some(mu);
                            }
                        }
                        "enterTicket" => {
                            if let Some(t) = ctrl.ticket {
                                room.enter_ticket = Some(t);
                            }
                        }
                        _ => {}
                    }
                }
            }
            WsEvent::Message(WsMessage::Binary(chunk)) => {
                let frames = ws.game.decoder.push(&chunk);
                for f in frames {
                    if f.encrypted || f.payload.len() < 2 {
                        continue;
                    }
                    let opcode = u16::from_le_bytes([f.payload[0], f.payload[1]]);
                    let mut r = Reader::new(&f.payload, 2);
                    handle_game_packet(
                        opcode,
                        &mut r,
                        &mut mgr,
                        &mut ws.game,
                        &mut account,
                        &mut lobby,
                        &mut room,
                        &mut shop,
                        &mut inventory,
                        &mut clan,
                        &mut social,
                        &mut profile,
                        &mut match_hud,
                        &mut next_screen,
                    );
                }
            }
            WsEvent::Error(e) => {
                lobby.error_banner = Some(format!("Koneksi Game error: {e}"));
                lobby.server_status_label = "PUTUS".to_string();
            }
            WsEvent::Closed => {
                ws.game.connected_ack = false;
                lobby.server_status_label = "TERPUTUS".to_string();
            }
            WsEvent::Message(_) => {}
        }
    }

    // Flush any packets queued while handling incoming messages
    ws.auth.flush();
    ws.game.flush();
}

fn drain_ws_events(rx: &Option<WsReceiver>) -> Vec<WsEvent> {
    let mut out = Vec::new();
    if let Some(r) = rx.as_ref() {
        while let Some(ev) = r.try_recv() {
            out.push(ev);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn handle_auth_packet(
    opcode: u16,
    r: &mut Reader<'_>,
    mgr: &mut PbSessionManager,
    auth: &mut PbSocketSession,
    game: &mut PbSocketSession,
    account: &mut AccountState,
    lobby: &mut LobbyState,
    inventory: &mut InventoryState,
    social: &mut SocialState,
    profile: &mut ProfileMissionState,
    next_screen: &mut NextState<AppScreen>,
) {
    match opcode {
        op::BASE_CONNECT_ACK => {
            let mut full = Vec::with_capacity(2 + r.remaining());
            full.extend_from_slice(&op::BASE_CONNECT_ACK.to_le_bytes());
            if let Ok(rem) = r.read_b(r.remaining()) {
                full.extend_from_slice(&rem);
            }
            if let Ok(ack) = read_connect_ack(&full) {
                auth.seed = ack.session_seed as i32;
                if ack.modulus.len() >= 32 {
                    auth.client_key.copy_from_slice(&ack.modulus[16..32]);
                }
                auth.connected_ack = true;
                let body = build_login_req(&account.token);
                auth.send_packet(op::BASE_LOGIN_REQ, Some(&body));
            }
        }
        op::BASE_LOGIN_ACK => {
            let _ = r.read_h();
            let _vk = r.read_d();
            let _ = r.skip(12);
            let _ = r.read_d();
            let _ = r.read_h();
            let _ = r.skip(16);
            if let Ok(pid_len) = r.read_c() {
                if pid_len > 0 {
                    let _ = r.read_s(pid_len as usize);
                    let _ = r.read_c();
                    if let Ok(uname_len) = r.read_c() {
                        if let Ok(uname) = r.read_s(uname_len as usize) {
                            account.username = uname;
                        }
                    }
                    if let Ok(pid) = r.read_q() {
                        account.player_id = pid as u64;
                    }
                } else {
                    let _ = r.skip(10);
                }
            }
            let err = r.read_d().unwrap_or(0x8000_0000);
            account.auth_busy = false;
            if err == 0 {
                account.logged_in = true;
                account.auth_error = None;
                mgr.phase = PbConnPhase::AuthMetaSync;
                auth.send_packet(op::GET_USER_INFO_REQ, None);
                auth.send_packet(op::GET_INVEN_INFO_REQ, None);
                auth.send_packet(op::GET_OPTION_REQ, None);
                auth.send_packet(op::GET_POINT_CASH_REQ, None);
                auth.send_packet(op::BASE_GAME_SERVER_STATE_REQ, None);
            } else {
                account.auth_error = Some(format!("Login ditolak server (kode 0x{err:08X})."));
            }
        }
        op::GET_USER_INFO_ACK => {
            let _ = parse_auth_user_info(r, account, profile);
        }
        op::GET_INVEN_INFO_ACK => {
            if let Ok(items) = parse_inven_info(r) {
                sync_inventory_items(items, account, inventory);
            }
        }
        op::GET_POINT_CASH_ACK => {
            if let Ok((err, cash, gold, tags)) = parse_point_cash(r) {
                if err == 0 {
                    account.cash = cash;
                    account.gold = gold;
                    account.tags = tags;
                }
            }
        }
        op::FRIEND_LIST_ACK => {
            social.friends = parse_friend_list(r);
        }
        op::NOTE_LIST_ACK => {
            social.notes = parse_note_list(r);
        }
        op::BASE_GAME_SERVER_STATE_ACK => {
            if let Ok(servers) = parse_server_list(r) {
                lobby.servers = servers;
                mgr.phase = PbConnPhase::AuthReady;
                if let Some(first_online) = lobby.servers.iter().position(|s| s.online && s.row_id > 0)
                {
                    lobby.selected_server = Some(first_online);
                    let srv_id = lobby.servers[first_online].row_id as u32;
                    let mut w = Writer::new(4);
                    w.write_d(srv_id);
                    auth.send_packet(op::BASE_GET_CHANNELLIST_REQ, Some(&w.into_bytes()));
                }
                next_screen.set(AppScreen::Channels);
            }
        }
        op::BASE_GET_CHANNELLIST_ACK => {
            if let Ok((counts, max_per)) = parse_channel_list(r) {
                lobby.max_per_channel = max_per;
                let ch_types = lobby
                    .selected_server
                    .and_then(|idx| lobby.servers.get(idx))
                    .map(|s| s.channel_types.clone())
                    .unwrap_or_default();
                lobby.channels = build_channel_infos(&counts, max_per, &ch_types);
            }
        }
        op::BASE_USER_LEAVE_ACK => {
            auth.close();
            if mgr.pending_enter_game {
                open_pending_game(mgr, lobby, game);
            }
        }
        _ => {}
    }
}

fn open_pending_game(
    mgr: &mut PbSessionManager,
    lobby: &mut LobbyState,
    game: &mut PbSocketSession,
) {
    mgr.pending_enter_game = false;
    if let Some(srv_idx) = mgr.pending_server_idx {
        if let Some(srv) = lobby.servers.get(srv_idx) {
            let target = format!("game{}", srv.row_id.max(1));
            let base = if srv.gateway.is_empty() {
                mgr.ws_base.clone()
            } else {
                srv.gateway.clone()
            };
            if let Err(e) = game.open(&base, &target) {
                lobby.error_banner = Some(format!("Gagal membuka koneksi game: {e}"));
            } else {
                mgr.phase = PbConnPhase::GameConnecting;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_game_packet(
    opcode: u16,
    r: &mut Reader<'_>,
    mgr: &mut PbSessionManager,
    game: &mut PbSocketSession,
    account: &mut AccountState,
    lobby: &mut LobbyState,
    room: &mut RoomState,
    shop: &mut ShopState,
    inventory: &mut InventoryState,
    clan: &mut ClanState,
    social: &mut SocialState,
    profile: &mut ProfileMissionState,
    match_hud: &mut MatchHudState,
    next_screen: &mut NextState<AppScreen>,
) {
    match opcode {
        op::BASE_CONNECT_ACK => {
            let mut full = Vec::with_capacity(2 + r.remaining());
            full.extend_from_slice(&op::BASE_CONNECT_ACK.to_le_bytes());
            if let Ok(rem) = r.read_b(r.remaining()) {
                full.extend_from_slice(&rem);
            }
            if let Ok(ack) = read_connect_ack(&full) {
                game.seed = ack.session_seed as i32;
                if ack.modulus.len() >= 32 {
                    game.client_key.copy_from_slice(&ack.modulus[16..32]);
                }
                game.connected_ack = true;
                if let Some(t) = room.enter_ticket.as_ref() {
                    game.send_text(serde_json::json!({ "t": "enter", "ticket": t }).to_string());
                }
                let mut w = Writer::new(80);
                w.write_c(account.username.len() as u8)
                    .write_s(&account.username, account.username.len())
                    .write_q(account.player_id);
                game.send_packet(op::BASE_USER_ENTER_REQ, Some(&w.into_bytes()));
            }
        }
        op::BASE_USER_ENTER_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            if err == 0 {
                mgr.phase = PbConnPhase::GameReady;
                lobby.server_status_label = "ONLINE".to_string();
                let ch = mgr.pending_channel_idx.unwrap_or(0);
                let srv_id = mgr
                    .pending_server_idx
                    .and_then(|i| lobby.servers.get(i))
                    .map(|s| s.row_id as u32)
                    .unwrap_or(1);
                let mut w = Writer::new(6);
                w.write_d(srv_id).write_h(ch);
                game.send_packet(op::BASE_SELECT_CHANNEL_REQ, Some(&w.into_bytes()));
                // Request full shop catalog once entered
                let mut shop_req = Writer::new(32);
                shop_req.write_s("", 32);
                game.send_packet(op::SHOP_GET_SAILLIST_REQ, Some(&shop_req.into_bytes()));
            } else {
                lobby.error_banner = Some(format!("Gagal masuk Game Server (kode 0x{err:08X})."));
            }
        }
        op::MYINFO_BASIC_ACK => {
            let _ = parse_user_info_basic(r, account);
        }
        op::INV_ITEM_DATA_ACK => {
            let _ = parse_inv_item_data(r, account, match_hud);
        }
        op::GET_POINT_CASH_ACK => {
            if let Ok((err, cash, gold, tags)) = parse_point_cash(r) {
                if err == 0 {
                    account.cash = cash;
                    account.gold = gold;
                    account.tags = tags;
                }
            }
        }
        op::MYINFO_RECORD_ACK => {
            if let (Ok(season), Ok(total)) = (parse_record_stats(r), parse_record_stats(r)) {
                profile.season = season;
                profile.total = total;
            }
        }
        op::GET_CHARA_INFO_ACK => {
            if let Ok((charas, pairs)) = parse_chara_info(r) {
                inventory.characters = charas;
                account.equipped_loadout.from_18_pairs(&pairs);
                account.sync_equipped_shortcuts();
            }
        }
        op::CHANGE_INVENTORY_ACK => {
            let _ = parse_change_inventory(r, account);
        }
        op::BASE_RANK_UP_ACK => {
            if let (Ok(new_rank), Ok(_prev), Ok(gold_up)) = (r.read_d(), r.read_d(), r.read_d()) {
                account.rank = new_rank;
                account.gold = account.gold.saturating_add(gold_up);
                push_toast(
                    lobby,
                    format!(
                        "Naik Pangkat! Sekarang {} (+{} Gold)",
                        catalog_data::rank_name(new_rank),
                        gold_up
                    ),
                    false,
                );
            }
        }
        op::INVENTORY_GET_INFO_ACK => {
            if let Ok((_total, items, change_type)) = parse_inventory_delta(r) {
                for it in items {
                    if let Some(existing) = inventory
                        .owned_items
                        .iter_mut()
                        .find(|x| x.object_id == it.object_id)
                    {
                        *existing = it;
                    } else if change_type == 0 || change_type == 1 {
                        inventory.owned_items.push(it);
                    }
                }
                refresh_active_battle_items(account, inventory);
            }
        }
        op::ITEM_AUTH_ACK => {
            if let Ok(code) = r.read_d() {
                if code == 1 {
                    let _now = r.read_d().unwrap_or(0);
                    let obj_id = r.read_d().unwrap_or(0);
                    let item_id = r.read_d().unwrap_or(0);
                    let equip = r.read_c().unwrap_or(0);
                    let count = r.read_d().unwrap_or(0);
                    if let Some(existing) = inventory
                        .owned_items
                        .iter_mut()
                        .find(|x| x.object_id == obj_id)
                    {
                        if item_id != 0 {
                            existing.item_id = item_id;
                        }
                        if equip != 0 {
                            existing.equip = equip;
                        }
                        if count != 0 {
                            existing.count = count;
                        }
                    }
                    refresh_active_battle_items(account, inventory);
                    if let Some(modal) = inventory.use_modal.as_mut() {
                        modal.busy = false;
                        modal.feedback = Some("Berhasil diterapkan!".to_string());
                    }
                    push_toast(lobby, "Item berhasil digunakan/diaktifkan!".to_string(), false);
                } else if let Some(modal) = inventory.use_modal.as_mut() {
                    modal.busy = false;
                    modal.feedback = Some(format!("Gagal menggunakan item (0x{code:08X})."));
                }
            }
        }
        op::ROOM_GET_USER_ITEM_ACK => {
            if let Ok(mut insp) = parse_inspector_equip(r) {
                let slot = mgr.pending_inspect_slot.unwrap_or(0);
                insp.target_slot = slot;
                insp.target_nick = room
                    .slots
                    .get(slot as usize)
                    .map(|s| s.nick.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| format!("Slot {}", slot + 1));
                inventory.inspector_result = Some(insp);
                inventory.use_modal = None;
            }
        }
        op::SHOP_DELETE_ITEM_ACK => {
            if let (Ok(code), Ok(obj_id)) = (r.read_d(), r.read_d()) {
                if code == 1 {
                    inventory.owned_items.retain(|i| i.object_id != obj_id);
                    refresh_active_battle_items(account, inventory);
                    push_toast(lobby, "Item berhasil dihapus.".to_string(), false);
                }
            }
        }
        op::CHAR_CREATE_CHARA_ACK => {
            let _ = r.read_h();
            let err = r.read_d().unwrap_or(0x8000_0000);
            if err == 0 {
                let _ = r.read_c();
                let mut pairs = [EquipPair::default(); 18];
                for p in &mut pairs {
                    *p = EquipPair {
                        item_id: r.read_d().unwrap_or(0),
                        object_id: r.read_d().unwrap_or(0),
                    };
                }
                account.cash = r.read_d().unwrap_or(account.cash);
                account.gold = r.read_d().unwrap_or(account.gold);
                let _kind = r.read_c().unwrap_or(0);
                let _ = r.read_c();
                let slot = r.read_c().unwrap_or(0);
                inventory.characters.push(CharaSlot {
                    slot,
                    item_id: pairs[8].item_id,
                    object_id: pairs[8].object_id,
                });
                account.equipped_loadout.from_18_pairs(&pairs);
                account.sync_equipped_shortcuts();
                push_toast(lobby, "Karakter baru berhasil ditambahkan!".to_string(), false);
            }
        }
        op::CHAR_CHANGE_EQUIP_ACK => {
            let err = r.read_d().unwrap_or(0);
            if err == 0 {
                inventory.feedback = Some("Loadout berhasil diperbarui.".to_string());
            } else {
                inventory.feedback = Some(format!("Gagal memasang perlengkapan (0x{err:08X})."));
            }
        }
        op::BASE_SELECT_CHANNEL_ACK => {
            let _ = r.read_h();
            let err = r.read_d().unwrap_or(0x8000_0000);
            if err == 0 {
                let _srv = r.read_d().unwrap_or(0);
                let ch = r.read_h().unwrap_or(0);
                lobby.selected_channel = Some(ch);
                game.send_packet(op::LOBBY_ENTER_REQ, None);
            } else {
                lobby.error_banner = Some(format!("Gagal memilih channel (kode 0x{err:08X})."));
            }
        }
        op::LOBBY_ENTER_ACK => {
            let err = r.read_d().unwrap_or(0);
            if err == 0 {
                next_screen.set(AppScreen::Lobby);
                game.send_packet(op::LOBBY_GET_ROOMLIST_REQ, None);
            }
        }
        op::LOBBY_GET_ROOMLIST_ACK => {
            if let Ok((rooms, players)) = parse_room_list(r) {
                lobby.rooms = rooms;
                lobby.waiting_players = players;
            }
        }
        op::SHOP_ITEMLIST_ACK
        | op::SHOP_GOODSLIST_ACK
        | op::SHOP_REPAIRLIST_ACK
        | op::SHOP_MATCHINGLIST_ACK => {
            if let Ok(complete) = mgr.shop_asm.push_chunk(opcode, r) {
                if complete {
                    // Wait for 1030 SAILLIST_ACK or decode immediately when matching+goods ready
                }
            }
        }
        op::SHOP_MATCHINGLIST_VER_ACK => {
            shop.catalog_version = r.read_d().unwrap_or(0);
        }
        op::SHOP_GET_SAILLIST_ACK => {
            decode_shop_catalog(mgr, shop);
        }
        op::SHOP_GOODS_BUY_ACK | op::SHOP_GOODS_GIFT_ACK => {
            let _ = r.read_h();
            let n = r.read_c().unwrap_or(0) as usize;
            let mut good_ids = Vec::with_capacity(n);
            for _ in 0..n {
                let _ = r.read_d();
                if let Ok(gid) = r.read_d() {
                    good_ids.push(gid);
                }
                let _ = r.read_c();
            }
            if opcode == op::SHOP_GOODS_BUY_ACK {
                let _ = r.read_d();
                let gold = r.read_d().unwrap_or(account.gold);
                let cash = r.read_d().unwrap_or(account.cash);
                let code = r.read_d().unwrap_or(0);
                shop.busy = false;
                if n > 0 && good_ids.iter().all(|&g| g != 0) {
                    account.gold = gold;
                    account.cash = cash;
                    shop.buy_modal_open = false;
                    shop.feedback = Some("Pembelian berhasil! Item masuk ke Inventaris.".to_string());
                    push_toast(lobby, "Pembelian berhasil!".to_string(), false);
                } else {
                    shop.feedback = Some(format!("Pembelian gagal (kode 0x{code:08X})."));
                }
            } else {
                let cash = r.read_d().unwrap_or(account.cash);
                let gold = r.read_d().unwrap_or(account.gold);
                shop.busy = false;
                account.cash = cash;
                account.gold = gold;
                shop.gift_modal_open = false;
                shop.feedback = Some("Hadiah berhasil dikirim ke pemain tujuan!".to_string());
                push_toast(lobby, "Hadiah terkirim!".to_string(), false);
            }
        }
        op::SHOP_AUTH_GIFT_ACK => {
            let code = r.read_d().unwrap_or(0x8000_0000);
            if code == 1 {
                push_toast(lobby, "Hadiah berhasil diklaim ke Inventaris!".to_string(), false);
            } else {
                push_toast(lobby, format!("Gagal klaim hadiah (0x{code:08X})."), true);
            }
        }
        op::ROOM_CREATE_ACK => {
            let id_or_err = r.read_d().unwrap_or(0x8000_0000);
            lobby.create_room_draft.busy = false;
            if r.remaining() >= 240 {
                if let Ok(summary) = parse_room_info_block(r) {
                    apply_room_summary(room, &summary);
                    room.my_slot = 0;
                    room.leader_slot = 0;
                    room.is_host = true;
                    for (i, s) in room.slots.iter_mut().enumerate() {
                        *s = SlotInfo {
                            slot: i as u8,
                            team: (i % 2) as u8,
                            clan_logo: u32::MAX,
                            ..Default::default()
                        };
                    }
                    room.slots[0] = SlotInfo {
                        slot: 0,
                        state: 12,
                        team: 0,
                        nick: account.nickname.clone(),
                        rank: account.rank as u8,
                        clan: account.clan_name.clone(),
                        clan_logo: account.clan_logo,
                        nick_color: account.nick_color,
                        ..Default::default()
                    };
                    room.bot_count = mgr.pending_create_bot_count;
                    room.bot_allies = mgr.pending_create_allies;
                    room.bot_difficulty = mgr.pending_create_bot_diff;
                    lobby.create_room_open = false;
                    next_screen.set(AppScreen::ReadyRoom);
                }
            } else {
                push_toast(
                    lobby,
                    format!("Gagal membuat room (kode 0x{id_or_err:08X})."),
                    true,
                );
            }
        }
        op::ROOM_JOIN_ACK => {
            let _ = r.read_h();
            let err = r.read_d().unwrap_or(0x8000_0000);
            if err != 0 {
                push_toast(lobby, format!("Gagal masuk room (kode 0x{err:08X})."), true);
                return;
            }
            let n_teams = r.read_c().unwrap_or(0) as usize;
            let mut teams = Vec::with_capacity(n_teams);
            for _ in 0..n_teams {
                teams.push(r.read_c().unwrap_or(0));
            }
            let n_slots = r.read_c().unwrap_or(0) as usize;
            for i in 0..n_slots {
                let team = teams.get(i).copied().unwrap_or((i % 2) as u8);
                if let Ok(slot_info) = parse_slot_record(r, team) {
                    set_room_slot(room, slot_info);
                }
            }
            let _ = r.skip(3);
            let _slot_count = r.read_c().unwrap_or(16);
            room.leader_slot = r.read_c().unwrap_or(0) as i8;
            let _ = r.skip(6);
            if let (Ok(opt), Ok(basic)) = (r.read_b(175), r.read_b(71)) {
                let mut blob = [0u8; 246];
                blob[0..71].copy_from_slice(&basic);
                blob[71..246].copy_from_slice(&opt);
                let mut br = Reader::new(&blob, 0);
                if let Ok(summary) = parse_room_info_block(&mut br) {
                    apply_room_summary(room, &summary);
                }
            }
            room.my_slot = r.read_c().unwrap_or(0) as i8;
            room.is_host = room.my_slot >= 0 && room.my_slot == room.leader_slot;
            if let Some(s) = room.slots.get(room.my_slot.max(0) as usize) {
                if s.auth > 0 {
                    room.is_gm = true;
                }
            }
            room.sync_combat_fields();
            lobby.password_prompt_room_id = None;
            next_screen.set(AppScreen::ReadyRoom);
        }
        op::ROOM_GET_SLOTINFO_ACK => {
            let _ = parse_slot_info_ack(r, room);
        }
        op::ROOM_GET_SLOTONEINFO_ACK => {
            let _ = r.read_h();
            if let Ok(team) = r.read_c() {
                if let Ok(slot_info) = parse_slot_record(r, team) {
                    set_room_slot(room, slot_info);
                }
            }
        }
        op::ROOM_CHANGE_ROOMINFO_ACK => {
            if let Ok(summary) = parse_room_info_block(r) {
                apply_room_summary(room, &summary);
                if (summary.stage == 2 || summary.stage == 4 || summary.stage == 6)
                    && r.remaining() >= 2
                {
                    room.bot_count = r.read_c().unwrap_or(room.bot_count);
                    room.bot_difficulty = r.read_c().unwrap_or(room.bot_difficulty);
                }
            }
        }
        op::ROOM_REQUEST_MAIN_CHANGE_WHO_ACK | 5149 => {
            if let Ok(new_leader) = r.read_d() {
                if new_leader < 18 {
                    room.leader_slot = new_leader as i8;
                    room.is_host = room.my_slot == room.leader_slot;
                }
            }
        }
        op::ROOM_GET_PLAYERINFO_ACK => {
            if let Ok(mut pinfo) = parse_room_player_info_ack(r, room.selected_player_modal.target_slot)
            {
                pinfo.slot = room.selected_player_modal.target_slot;
                room.selected_player_modal.loading_info = false;
                room.selected_player_modal.info = Some(pinfo);
            } else {
                room.selected_player_modal.loading_info = false;
            }
        }
        op::ROOM_GET_NICKNAME_ACK => {
            if let (Ok(slot), Ok(nick), Ok(nc)) = (r.read_d(), r.read_u(66), r.read_c()) {
                if let Some(s) = room.slots.get_mut(slot as usize) {
                    s.nick = nick;
                    s.nick_color = nc;
                }
            }
        }
        op::ROOM_GET_COLOR_NICK_ACK => {
            if let (Ok(slot), Ok(nc)) = (r.read_d(), r.read_c()) {
                if let Some(s) = room.slots.get_mut(slot as usize) {
                    s.nick_color = nc;
                }
            }
        }
        op::ROOM_GET_COLOR_MUZZLE_FLASH_ACK => {
            if let (Ok(slot), Ok(mc)) = (r.read_d(), r.read_h()) {
                if let Some(s) = room.slots.get_mut(slot as usize) {
                    s.muzzle_color = mc as u8;
                }
            }
        }
        op::ROOM_GET_NICK_OUTLINE_COLOR_ACK => {
            if let (Ok(slot), Ok(nbc)) = (r.read_d(), r.read_c()) {
                if let Some(s) = room.slots.get_mut(slot as usize) {
                    s.nick_border_color = nbc;
                }
            }
        }
        op::ROOM_TEAM_BALANCE_ACK => {
            let _ = r.read_c();
            room.leader_slot = r.read_c().unwrap_or(0) as i8;
            room.is_host = room.my_slot == room.leader_slot;
            let n = r.read_c().unwrap_or(0) as usize;
            for _ in 0..n {
                let old = r.read_c().unwrap_or(0) as usize;
                let new = r.read_c().unwrap_or(0) as usize;
                let _ = r.skip(2);
                if old < 16 && new < 16 && old != new {
                    let mut moved = room.slots[old].clone();
                    moved.slot = new as u8;
                    moved.team = (new % 2) as u8;
                    room.slots[new] = moved;
                    room.slots[old] = SlotInfo {
                        slot: old as u8,
                        team: (old % 2) as u8,
                        clan_logo: u32::MAX,
                        ..Default::default()
                    };
                    if room.my_slot == old as i8 {
                        room.my_slot = new as i8;
                    }
                }
            }
        }
        op::BATTLE_START_COUNTDOWN_ACK => {
            let c = r.read_c().unwrap_or(0) as i8;
            room.countdown_sec = if c > 0 { c } else { 0 };
        }
        op::BATTLE_READYBATTLE_ACK => {
            let _ = r.skip(3);
            let err = r.read_d().unwrap_or(0);
            if (err & 0x8000_0000) != 0 {
                push_toast(
                    lobby,
                    "Tidak dapat memulai match: pastikan ada pemain Siap di tim lawan.".to_string(),
                    true,
                );
            }
        }
        op::BATTLE_START_GAME_ACK => {
            room.countdown_sec = 0;
            let mname = map_name_by_id(room.map_id);
            let mut w = Writer::new(1 + mname.len());
            w.write_c(mname.len() as u8).write_s(&mname, mname.len());
            game.send_packet(op::ROOM_LOADING_START_REQ, Some(&w.into_bytes()));
        }
        op::ROOM_LOADING_START_ACK => {
            let mut w = Writer::new(4);
            w.write_c(room.map_id)
                .write_c(room.rule)
                .write_c(room.stage)
                .write_c(room.room_type);
            game.send_packet(op::BATTLE_PRESTARTBATTLE_REQ, Some(&w.into_bytes()));
        }
        op::BATTLE_PRESTARTBATTLE_ACK => {
            let ok_flag = r.read_d().unwrap_or(0);
            let target_slot = r.read_d().unwrap_or(0) as i8;
            if ok_flag == 1 && (target_slot == room.my_slot || room.my_slot < 0) {
                let _udp_type = r.read_c().unwrap_or(0);
                let ip_b = r.read_b(4).unwrap_or_else(|_| vec![127, 0, 0, 1]);
                let _ = r.read_b(4);
                let port = r.read_h().unwrap_or(39190);
                let unique_id = r.read_d().unwrap_or(0);
                let seed = r.read_d().unwrap_or(0);
                room.room_key = format!("{unique_id:x}-{seed:x}");
                if room.match_ws_url.is_none() {
                    room.match_ws_url = Some(format!(
                        "ws://{}.{}.{}.{}:{port}/match",
                        ip_b[0], ip_b[1], ip_b[2], ip_b[3]
                    ));
                }
                game.send_packet(op::BATTLE_STARTBATTLE_REQ, None);
                match_hud.local_practice_mode = false;
                next_screen.set(AppScreen::InMatch);
            }
        }
        op::BATTLE_STARTBATTLE_ACK => {
            let body = build_respawn_req(account, room.weapon_flags);
            game.send_packet(op::BATTLE_RESPAWN_REQ, Some(&body));
        }
        op::BATTLE_RESPAWN_ACK => {
            let slot = r.read_d().unwrap_or(255) as i8;
            let _room_spawns = r.read_d().unwrap_or(0);
            let slot_spawns = r.read_d().unwrap_or(0);
            if slot == room.my_slot {
                room.my_spawns = slot_spawns;
                match_hud.hp = match_hud.max_hp;
                match_hud.respawn_menu_open = false;
            }
        }
        op::BATTLE_DEATH_ACK => {
            let _ktype = r.read_c().unwrap_or(0);
            let count = r.read_c().unwrap_or(0) as usize;
            let _killer_slot = r.read_c().unwrap_or(0);
            let _wid = r.read_d().unwrap_or(0);
            let _ = r.skip(14);
            for _ in 0..count {
                let _ = r.skip(22);
            }
            if let Ok(fr_k) = r.read_h() {
                let _ = r.skip(4);
                if let Ok(ct_k) = r.read_h() {
                    match_hud.red_score = fr_k as u32;
                    match_hud.blue_score = ct_k as u32;
                }
            }
        }
        op::BATTLE_ROUND_START_ACK => {
            room.round = r.read_c().unwrap_or(1);
            let time_left = r.read_d().unwrap_or(180);
            let _slots_flag = r.read_d().unwrap_or(0);
            let _swap = r.read_c().unwrap_or(0);
            match_hud.red_score = r
                .read_h()
                .map(|v| v as u32)
                .unwrap_or(match_hud.red_score);
            match_hud.blue_score = r
                .read_h()
                .map(|v| v as u32)
                .unwrap_or(match_hud.blue_score);
            match_hud.round_number = room.round as u32;
            match_hud.time_left_sec = time_left as f32;
            match_hud.bomb_planted = false;
            match_hud.bomb_fuse_sec = 0.0;
        }
        op::BATTLE_MISSION_BOMB_INSTALL_ACK => {
            let _slot = r.read_d().unwrap_or(0);
            let _zone = r.read_c().unwrap_or(0);
            let h16 = r.read_h().unwrap_or(0);
            match_hud.bomb_planted = true;
            match_hud.bomb_fuse_sec = if (h16 & 0x8000) != 0 {
                (h16 & 0x7fff) as f32 / 10.0
            } else {
                42.0
            };
        }
        op::BATTLE_MISSION_BOMB_UNINSTALL_ACK => {
            match_hud.bomb_planted = false;
            match_hud.bomb_fuse_sec = 0.0;
        }
        op::BATTLE_ENDBATTLE_ACK => {
            mgr.notify_match_exited();
            room.countdown_sec = 0;
            next_screen.set(AppScreen::ReadyRoom);
        }
        op::SERVER_KICK_PLAYER_ACK | op::SERVER_KICK_BATTLE_ACK => {
            mgr.notify_match_exited();
            push_toast(lobby, "Kamu dikeluarkan dari room oleh Host/Server.".to_string(), true);
            next_screen.set(AppScreen::Lobby);
        }
        op::LOBBY_CHAT_ACK => {
            if let Ok((session, nick, color, gm, text)) = parse_lobby_chat(r) {
                if session == 0 && text == "\u{0001}GM" {
                    account.access_level = account.access_level.max(3);
                    room.is_gm = true;
                    return;
                }
                if session == 0 && text == "\u{0001}BUG" {
                    return;
                }
                let ch = if session == 0 {
                    ChatChannel::System
                } else {
                    ChatChannel::All
                };
                push_chat_line(
                    &mut lobby.chat_log,
                    ChatLine {
                        channel: ch,
                        sender: if session == 0 && nick.is_empty() {
                            "Server".to_string()
                        } else {
                            nick
                        },
                        text,
                        gm,
                        color_idx: color,
                        to_nick: None,
                    },
                );
            }
        }
        op::ROOM_CHAT_ACK => {
            if let Ok((ctype, slot, gm, text)) = parse_room_chat(r) {
                let sender = room
                    .slots
                    .get(slot as usize)
                    .map(|s| s.nick.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| format!("Slot {}", slot + 1));
                let color_idx = room
                    .slots
                    .get(slot as usize)
                    .map(|s| s.nick_color)
                    .unwrap_or(0);
                push_chat_line(
                    &mut lobby.chat_log,
                    ChatLine {
                        channel: if ctype == 4 {
                            ChatChannel::Team
                        } else {
                            ChatChannel::All
                        },
                        sender,
                        text,
                        gm,
                        color_idx,
                        to_nick: None,
                    },
                );
            }
        }
        op::WHISPER_ACK => {
            if let Ok((nick, gm, text)) = parse_whisper(r) {
                social.whisper_target = nick.clone();
                push_chat_line(
                    &mut lobby.chat_log,
                    ChatLine {
                        channel: ChatChannel::Whisper,
                        sender: nick,
                        text,
                        gm,
                        color_idx: 0,
                        to_nick: None,
                    },
                );
            }
        }
        op::WHISPER_ERR_ACK => {
            push_toast(lobby, "Pemain tujuan bisik tidak ditemukan atau offline.".to_string(), true);
        }
        op::FRIEND_LIST_ACK => {
            social.friends = parse_friend_list(r);
        }
        op::FRIEND_CHANGE_ACK => {
            apply_friend_change(r, &mut social.friends);
        }
        op::FRIEND_INVITE_ERR_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            social.feedback = Some(match err {
                0x8000_1037 => "Tidak bisa menambahkan diri sendiri.".to_string(),
                0x8000_1038 => "Daftar teman sudah penuh.".to_string(),
                0x8000_1041 => "Pemain sudah ada di daftar teman.".to_string(),
                _ => "Pemain tidak ditemukan atau sedang offline.".to_string(),
            });
        }
        op::NOTE_LIST_ACK => {
            social.notes = parse_note_list(r);
        }
        op::NOTE_RECEIVE_ACK => {
            if let Ok(n) = parse_single_note(r) {
                social.notes.retain(|x| x.id != n.id);
                social.notes.push(n);
            }
        }
        op::NOTE_SEND_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            if err == 0 {
                social.compose_note_open = false;
                social.note_to_nick.clear();
                social.note_text.clear();
                social.feedback = Some("Pesan berhasil dikirim!".to_string());
            } else {
                social.feedback = Some(format!("Gagal mengirim pesan (0x{err:08X})."));
            }
        }
        op::USER_DETAIL_ACK => {
            let _ = r.read_h();
            let err = r.read_d().unwrap_or(0x8000_0000);
            if let Some(modal) = inventory.use_modal.as_mut() {
                modal.availability_msg = Some(if err == 0 {
                    "Nickname sudah dipakai pemain lain.".to_string()
                } else {
                    "Nickname tersedia dan bisa digunakan!".to_string()
                });
            }
        }
        // Missions & Titles
        op::MISSION_INFO_ACK => {
            let _ = r.read_c();
            parse_questing_block(r, profile);
        }
        op::MISSION_CHANGE_ACK => {
            if let (Ok(b), Ok(cnt)) = (r.read_c(), r.read_c()) {
                let slot_idx = (profile.active_mission_slot as usize).min(3);
                let task = b & 0x0f;
                let s = &mut profile.mission_slots[slot_idx];
                if s.set_id > 0 && task < 4 {
                    let key = s.current_card * 4 + task;
                    s.task_counts.insert(key, cnt);
                    if b >= 240 {
                        let card_i = (s.current_card as usize).min(9);
                        s.flags[card_i] |= 0xfu16 << (task * 4);
                    }
                }
            }
        }
        op::MISSION_BUY_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            if err == 0 {
                account.gold = r.read_d().unwrap_or(account.gold);
                let _ = r.read_c();
                parse_questing_block(r, profile);
                account.cash = r.read_d().unwrap_or(account.cash);
                profile.feedback = Some("Kartu misi berhasil dibeli!".to_string());
            } else {
                profile.feedback = Some(format!("Gagal membeli kartu misi (0x{err:08X})."));
            }
        }
        op::MISSION_DELETE_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            if err == 0 {
                parse_questing_block(r, profile);
                profile.feedback = Some("Kartu misi dihapus.".to_string());
            }
        }
        op::TITLE_INFO_ACK => {
            let _ = r.read_d();
            profile.title_flags = r.read_q().unwrap_or(0) as u64;
            profile.equipped_titles = [
                r.read_c().unwrap_or(0),
                r.read_c().unwrap_or(0),
                r.read_c().unwrap_or(0),
            ];
            profile.unlocked_title_slots = (r.read_d().unwrap_or(1) as u8).clamp(1, 3);
        }
        op::MEDAL_INFO_ACK => {
            let _ = r.read_q();
            profile.ribbon = r.read_d().unwrap_or(0);
            profile.ensign = r.read_d().unwrap_or(0);
            profile.medal = r.read_d().unwrap_or(0);
            profile.master_medal = r.read_d().unwrap_or(0);
        }
        op::TITLE_CHANGE_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            let slots = r.read_d().unwrap_or(1);
            if err == 0 {
                profile.unlocked_title_slots = (slots as u8).clamp(1, 3);
                if profile.selected_title_id > 0 && profile.selected_title_id <= 44 {
                    profile.title_flags |= 1u64 << profile.selected_title_id;
                }
                profile.feedback = Some("Gelar berhasil diambil!".to_string());
            } else {
                profile.feedback = Some("Syarat pangkat/medali/gelar prasyarat belum terpenuhi.".to_string());
            }
        }
        op::TITLE_EQUIP_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            let slot = r.read_c().unwrap_or(0) as usize;
            let tid = r.read_c().unwrap_or(0);
            if err == 0 && slot < 3 {
                profile.equipped_titles[slot] = tid;
                profile.feedback = Some("Gelar berhasil dipasang!".to_string());
            } else {
                profile.feedback = Some("Gagal memasang gelar.".to_string());
            }
        }
        op::TITLE_RELEASE_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            if err == 0 {
                let s = (profile.selected_title_slot as usize).min(2);
                profile.equipped_titles[s] = 0;
                profile.feedback = Some("Gelar dilepas.".to_string());
            }
        }
        // Clan & Clan War
        op::CLAN_ENTER_ACK => {
            let err = r.read_d().unwrap_or(0);
            let cid = r.read_d().unwrap_or(0);
            let acc = r.read_d().unwrap_or(0) as u8;
            if err == 0 {
                clan.clan_id = cid;
                clan.access = acc;
                account.clan_id = cid;
                account.clan_access = acc;
                if cid == 0 {
                    game.send_packet(op::CLAN_LIST_REQ, Some(&[0, 0, 0, 0]));
                } else {
                    let mut w = Writer::new(5);
                    w.write_d(cid).write_c(0);
                    game.send_packet(op::CLAN_DETAIL_REQ, Some(&w.into_bytes()));
                    game.send_packet(op::CLAN_MEMBER_CTX_REQ, None);
                    game.send_packet(op::CLAN_MEMBER_LIST_REQ, Some(&[0]));
                    if acc == 1 || acc == 2 {
                        game.send_packet(op::CLAN_REQ_LIST_REQ, Some(&[0]));
                    }
                }
            }
        }
        op::CLAN_LIST_ACK => {
            let err = r.read_d().unwrap_or(0);
            if err == 0 {
                let n = r.read_h().unwrap_or(0) as usize;
                let _total = r.read_h().unwrap_or(0);
                let _start = r.read_h().unwrap_or(0);
                let mut list = Vec::with_capacity(n);
                for _ in 0..n {
                    let id = r.read_d().unwrap_or(0);
                    let nc = r.read_c().unwrap_or(0) as usize;
                    let name = r.read_u(nc * 2).unwrap_or_default();
                    let logo = r.read_d().unwrap_or(u32::MAX);
                    let ic = r.read_h().unwrap_or(0) as usize;
                    let info = r.read_u(ic * 2).unwrap_or_default();
                    let _ = r.read_c();
                    list.push(ClanSummary { id, name, logo, info });
                }
                clan.browser_list = list;
            }
        }
        op::CLAN_DETAIL_ACK => {
            if let Ok(detail) = parse_clan_detail(r) {
                clan.clan_id = detail.id;
                clan.best_players = detail.highlights.clone();
                clan.notice_draft = detail.news.clone();
                clan.intro_draft = detail.info.clone();
                account.clan_id = detail.id;
                account.clan_name = detail.name.clone();
                account.clan_logo = detail.logo;
                account.clan_name_color = detail.name_color;
                clan.info = Some(detail);
            }
        }
        op::CLAN_MEMBER_LIST_ACK => {
            if let Ok(members) = parse_clan_members(r) {
                clan.members = members;
            }
        }
        op::CLAN_REQ_LIST_ACK => {
            if let Ok(apps) = parse_clan_requests(r) {
                clan.applicants = apps;
            }
        }
        op::CLAN_CREATE_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            if err == 0 {
                clan.create_modal_open = false;
                clan.feedback = Some("Klan berhasil dibuat!".to_string());
                game.send_packet(op::CLAN_ENTER_REQ, None);
            } else {
                clan.feedback = Some(format!("Gagal membuat klan (kode 0x{err:08X})."));
            }
        }
        op::CLAN_JOIN_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            if err == 0 {
                clan.feedback = Some("Lamaran bergabung ke klan terkirim!".to_string());
            } else {
                clan.feedback = Some(format!("Gagal melamar ke klan (0x{err:08X})."));
            }
        }
        op::CLAN_CHAT_ACK => {
            let nc = r.read_c().unwrap_or(0) as usize;
            let nick = r.read_u(nc * 2).unwrap_or_default();
            let gm = r.read_c().unwrap_or(0) != 0;
            let nick_color = r.read_c().unwrap_or(0);
            let tc = r.read_c().unwrap_or(0) as usize;
            let text = r.read_u(tc * 2).unwrap_or_default();
            let line = ChatLine {
                channel: ChatChannel::Clan,
                sender: nick,
                text,
                gm,
                color_idx: nick_color,
                to_nick: None,
            };
            push_chat_line(&mut clan.chat_log, line.clone());
            push_chat_line(&mut lobby.chat_log, line);
        }
        op::CLAN_MARK_ACK => {
            let err = r.read_d().unwrap_or(0x8000_0000);
            if let Some(modal) = inventory.use_modal.as_mut() {
                modal.availability_msg = Some(if err == 0 {
                    "Logo emblem tersedia!".to_string()
                } else {
                    "Logo emblem sudah dipakai klan lain.".to_string()
                });
            }
        }
        op::CW_LIST_ACK => {
            let _ = r.read_h();
            if r.read_d().unwrap_or(1) == 0 {
                let n = r.read_c().unwrap_or(0) as usize;
                let mut teams = Vec::with_capacity(n);
                for _ in 0..n {
                    teams.push(ClanWarTeam {
                        match_id: r.read_h().unwrap_or(0),
                        squad: r.read_c().unwrap_or(0),
                        state: r.read_c().unwrap_or(0),
                        capacity: r.read_c().unwrap_or(0),
                        count: r.read_c().unwrap_or(0),
                    });
                }
                clan.war_teams = teams;
            }
        }
        op::CW_JOIN_ACK => {
            if let Ok(roster) = parse_cw_roster(r) {
                clan.war_roster = Some(roster);
            }
        }
        op::CW_LEAVE_ACK => {
            clan.war_roster = None;
        }
        // Vote
        op::VOTE_KICK_START => {
            let _creator = r.read_c().unwrap_or(0);
            let target = r.read_c().unwrap_or(0);
            let _reason = r.read_c().unwrap_or(0);
            let tnick = room
                .slots
                .get(target as usize)
                .map(|s| s.nick.as_str())
                .unwrap_or("Pemain");
            match_hud.vote_kick_open = true;
            match_hud.active_vote_title = Some(format!("Voting Kick: {tnick}"));
            match_hud.vote_yes_count = 1;
            match_hud.vote_no_count = 0;
        }
        op::VOTE_KICK_CURRENT | op::VOTE_LEADER_CURRENT => {
            match_hud.vote_yes_count = r.read_c().unwrap_or(0);
            match_hud.vote_no_count = r.read_c().unwrap_or(0);
        }
        op::VOTE_KICK_RESULT
        | op::VOTE_KICK_CANCEL
        | op::VOTE_LEADER_RESULT
        | op::VOTE_LEADER_CANCEL => {
            match_hud.vote_kick_open = false;
            match_hud.active_vote_title = None;
        }
        op::VOTE_LEADER_START => {
            let _creator = r.read_c().unwrap_or(0);
            let target = r.read_c().unwrap_or(0);
            let tnick = room
                .slots
                .get(target as usize)
                .map(|s| s.nick.as_str())
                .unwrap_or("Pemain");
            match_hud.vote_kick_open = true;
            match_hud.active_vote_title = Some(format!("Voting Ganti Host -> {tnick}"));
            match_hud.vote_yes_count = 1;
            match_hud.vote_no_count = 0;
        }
        _ => {}
    }
}

fn push_toast(lobby: &mut LobbyState, text: String, is_error: bool) {
    lobby.toast = Some(ToastMessage {
        text,
        is_error,
        ttl_sec: 3.5,
    });
}

fn push_chat_line(log: &mut Vec<ChatLine>, line: ChatLine) {
    log.push(line);
    if log.len() > 100 {
        let drop_n = log.len() - 100;
        log.drain(0..drop_n);
    }
}

fn set_room_slot(room: &mut RoomState, info: SlotInfo) {
    let idx = info.slot as usize;
    if idx < 16 {
        room.slots[idx] = info;
    } else if idx < 18 {
        room.observer_slots[idx - 16] = info;
    }
}

fn apply_room_summary(room: &mut RoomState, s: &RoomSummary) {
    room.room_id = s.room_id;
    room.title = s.name.clone();
    room.map_id = s.map_id;
    room.rule = s.rule;
    room.stage = s.stage;
    room.room_type = s.room_type;
    room.max_players = s.slots;
    room.weapon_flags = s.weapons_flag;
    room.kill_time = s.kill_time;
    let low = (s.kill_time & 0x0f) as usize;
    let high = ((s.kill_time >> 4) & 0x0f) as usize;
    room.kill_limit = catalog_data::KILLS_TABLE.get(low).copied().unwrap_or(60) as u8;
    room.time_limit = catalog_data::TIMES_MIN_TABLE.get(high).copied().unwrap_or(10) as u8;
    room.round_time_secs = (room.time_limit as f32).max(1.0) * 60.0;
    room.sync_combat_fields();
}

fn sync_inventory_items(
    items: Vec<InventoryItem>,
    account: &mut AccountState,
    inventory: &mut InventoryState,
) {
    inventory.owned_items = items;
    refresh_active_battle_items(account, inventory);
}

pub fn refresh_active_battle_items(account: &mut AccountState, inventory: &mut InventoryState) {
    let mut active = Vec::new();
    for it in &inventory.owned_items {
        if crate::state::is_active_battle_buff(it) {
            let expires_yymmddhhmm = if it.equip == 2 { it.count } else { 0 };
            let permanent = it.equip == 3;
            let expires_label = if permanent {
                "Permanen".to_string()
            } else if expires_yymmddhhmm > 0 {
                format!("Aktif ({expires_yymmddhhmm})")
            } else {
                "Aktif".to_string()
            };
            active.push(ActiveBattleItem {
                object_id: it.object_id,
                item_id: it.item_id,
                name: item_display_name(it.item_id),
                expires_label,
                expires_yymmddhhmm,
                expires_epoch_ms: 0,
                permanent,
            });
        }
    }
    account.active_battle_items = active.clone();
    inventory.active_battle_items = active;
    account.sync_equipped_shortcuts();
}

fn decode_shop_catalog(mgr: &mut PbSessionManager, shop: &mut ShopState) {
    let matching_raw = mgr
        .shop_asm
        .take_raw(op::SHOP_MATCHINGLIST_ACK)
        .and_then(|z| inflate_zlib(&z).ok())
        .unwrap_or_default();
    let mut matching_map: HashMap<u32, (u32, u32)> = HashMap::new();
    for chunk in matching_raw.chunks_exact(16) {
        let gid = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let iid = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        let cnt = u32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
        matching_map.insert(gid, (iid, cnt));
    }

    if let Some(z) = mgr.shop_asm.take_raw(op::SHOP_ITEMLIST_ACK) {
        if let Ok(raw) = inflate_zlib(&z) {
            shop.items = raw
                .chunks_exact(11)
                .map(|c| ShopItemEntry {
                    item_id: u32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                    auth_type: c[4],
                    buy_type2: c[5],
                    buy_type3: c[6],
                    title: c[7],
                    title_flag: c[8],
                })
                .collect();
        }
    }

    if let Some(z) = mgr.shop_asm.take_raw(op::SHOP_REPAIRLIST_ACK) {
        if let Ok(raw) = inflate_zlib(&z) {
            shop.repairs = raw
                .chunks_exact(16)
                .map(|c| ShopRepairEntry {
                    item_id: u32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                    point_per_unit: i32::from_le_bytes([c[4], c[5], c[6], c[7]]),
                    cash_per_unit: i32::from_le_bytes([c[8], c[9], c[10], c[11]]),
                    quantity: i32::from_le_bytes([c[12], c[13], c[14], c[15]]),
                })
                .collect();
        }
    }

    if let Some(z) = mgr.shop_asm.take_raw(op::SHOP_GOODSLIST_ACK) {
        if let Ok(raw) = inflate_zlib(&z) {
            let mut goods = Vec::with_capacity(raw.len() / 210);
            for c in raw.chunks_exact(210) {
                let good_id = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                let visibility = c[5];
                let mut options = Vec::with_capacity(12);
                for i in 0..12 {
                    let p = 6 + i * 17;
                    options.push(GoodsOption {
                        gold: i32::from_le_bytes([c[p], c[p + 1], c[p + 2], c[p + 3]]),
                        cash: i32::from_le_bytes([c[p + 4], c[p + 5], c[p + 6], c[p + 7]]),
                        code: c[p + 16],
                    });
                }
                let (item_id, count) = matching_map.get(&good_id).copied().unwrap_or((0, 0));
                goods.push(ShopGoodEntry {
                    good_id,
                    item_id,
                    count,
                    visibility,
                    price_gold: options[0].gold,
                    price_cash: options[0].cash,
                    tag: options[0].code,
                    options,
                });
            }
            shop.goods = goods;
        }
    }

    if !shop.goods.is_empty() {
        let mut by_item: HashMap<u32, ShopCatalogEntry> = HashMap::new();
        for g in &shop.goods {
            if g.item_id == 0 || g.visibility == 0 {
                continue;
            }
            if g.price_gold <= 0 && g.price_cash <= 0 {
                continue;
            }
            let entry = by_item.entry(g.item_id).or_insert_with(|| ShopCatalogEntry {
                good_id: g.good_id,
                item_id: g.item_id,
                name: item_display_name(g.item_id),
                desc: item_description(g.item_id),
                count: g.count,
                price_gold: g.price_gold,
                price_cash: g.price_cash,
                is_glacier: catalog_data::is_glacier_item(g.item_id),
                is_neon: catalog_data::is_neon_item(g.item_id),
                is_limited: catalog_data::is_glacier_item(g.item_id)
                    || catalog_data::is_neon_item(g.item_id),
                ammo_plus_50: catalog_data::is_ammo_plus_50(g.item_id),
                tag: g.tag,
            });
            if g.price_cash > 0 && (entry.price_cash <= 0 || g.price_cash < entry.price_cash) {
                entry.price_cash = g.price_cash;
                entry.good_id = g.good_id;
            }
            if g.price_gold > 0 && (entry.price_gold <= 0 || g.price_gold < entry.price_gold) {
                entry.price_gold = g.price_gold;
                entry.good_id = g.good_id;
            }
        }
        let mut list: Vec<ShopCatalogEntry> = by_item.into_values().collect();
        list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        shop.catalog_entries = list;
        shop.catalog_loaded = true;
    }
}

fn parse_point_cash(r: &mut Reader<'_>) -> Result<(u32, u32, u32, u32), PacketError> {
    Ok((r.read_d()?, r.read_d()?, r.read_d()?, r.read_d()?))
}

fn parse_inven_info(r: &mut Reader<'_>) -> Result<Vec<InventoryItem>, PacketError> {
    let _ = r.read_h()?;
    let err = r.read_d()?;
    if err != 0 {
        return Ok(Vec::new());
    }
    let n = r.read_h()? as usize;
    let mut items = Vec::with_capacity(n);
    for _ in 0..n {
        items.push(InventoryItem {
            object_id: r.read_d()?,
            item_id: r.read_d()?,
            equip: r.read_c()?,
            count: r.read_d()?,
        });
    }
    let _basic_count = r.read_h()?;
    let _ = r.skip(8);
    Ok(items)
}

fn parse_inventory_delta(r: &mut Reader<'_>) -> Result<(u16, Vec<InventoryItem>, u8), PacketError> {
    let _ = r.read_h()?;
    let total = r.read_h()?;
    let n = r.read_h()? as usize;
    let mut items = Vec::with_capacity(n);
    for _ in 0..n {
        items.push(InventoryItem {
            object_id: r.read_d()?,
            item_id: r.read_d()?,
            equip: r.read_c()?,
            count: r.read_d()?,
        });
    }
    let change_type = r.read_c()?;
    Ok((total, items, change_type))
}

fn parse_record_stats(r: &mut Reader<'_>) -> Result<RecordStats, PacketError> {
    Ok(RecordStats {
        matches: r.read_d()?,
        wins: r.read_d()?,
        loses: r.read_d()?,
        draws: r.read_d()?,
        kills: r.read_d()?,
        headshots: r.read_d()?,
        deaths: r.read_d()?,
        total_matches: r.read_d()?,
        total_kills: r.read_d()?,
        escapes: r.read_d()?,
        assists: r.read_d()?,
        mvp: r.read_d()?,
    })
}

fn parse_user_info_basic(r: &mut Reader<'_>, account: &mut AccountState) -> Result<(), PacketError> {
    account.nickname = r.read_u(66)?;
    account.rank = r.read_d()?;
    account.rank_high = r.read_d()?;
    account.gold = r.read_d()?;
    let _core = r.read_d()?;
    account.exp = r.read_q()? as u64;
    r.skip(15)?;
    account.tags = r.read_d()?;
    r.skip(6)?;
    let _inv_plus = r.read_h()?;
    r.skip(4)?;
    account.cash = r.read_d()?;
    account.clan_id = r.read_d()?;
    account.clan_access = r.read_d()? as u8;
    r.skip(8)?;
    account.cafe_pc = r.read_c()?;
    r.skip(1)?;
    account.clan_name = r.read_u(34)?;
    let _clan_rank = r.read_c()?;
    let _clan_unit = r.read_c()?;
    account.clan_logo = r.read_d()?;
    account.clan_name_color = r.read_c()?;
    let _clan_effect = r.read_c()?;
    Ok(())
}

fn parse_inv_item_data(
    r: &mut Reader<'_>,
    account: &mut AccountState,
    match_hud: &mut MatchHudState,
) -> Result<(), PacketError> {
    let _tag = r.read_c()?;
    account.nick_color = r.read_c()?;
    account.fake_rank = r.read_d()?;
    let _dup = r.read_d()?;
    account.fake_nick = r.read_u(66)?;
    account.crosshair_color = r.read_h()?;
    account.muzzle_color = r.read_h()?;
    account.nick_border_color = r.read_c()?;
    match_hud.crosshair_color = account.crosshair_color;
    match_hud.muzzle_color = account.muzzle_color;
    Ok(())
}

fn parse_auth_user_info(
    r: &mut Reader<'_>,
    account: &mut AccountState,
    profile: &mut ProfileMissionState,
) -> Result<(), PacketError> {
    let _ = r.read_h()?;
    let err = r.read_d()?;
    if err != 0 {
        return Ok(());
    }
    r.skip(8)?; // 01, 02
    let c0 = r.read_c()?;
    if c0 != 0 {
        return Ok(());
    }
    r.skip(127)?;
    let c1 = r.read_c()?;
    if c1 != 0 {
        return Ok(());
    }
    r.skip(15 + 21 + 152 + 152 + 48 + 36 + 5 + 1 + 2 + 4 + 8)?;
    let _ = r.read_c()?;
    let _ = r.read_c()?;
    r.skip(6 * 32 + 3)?;
    let qj = r.read_c()? as usize;
    r.skip(4 * qj)?;
    r.skip(33)?;
    let _ = r.read_c()?;
    r.skip(4)?;
    let _ = r.read_c()?;
    r.skip(8)?;
    let _ = r.read_c()?;
    parse_questing_block(r, profile);
    r.skip(25)?;
    let att_info = r.read_c()? as usize;
    r.skip(468 * att_info)?;
    let att_user = r.read_c()? as usize;
    r.skip(9 * att_user)?;
    r.skip(8)?;
    let red_slot = r.read_c()?;
    let blue_slot = r.read_c()?;
    account.equipped_loadout.chara_slots = vec![red_slot, blue_slot];
    account.equipped_loadout.dino = EquipPair {
        item_id: r.read_d()?,
        object_id: r.read_d()?,
    };
    account.equipped_loadout.spray = EquipPair {
        item_id: r.read_d()?,
        object_id: r.read_d()?,
    };
    account.equipped_loadout.namecard = EquipPair {
        item_id: r.read_d()?,
        object_id: r.read_d()?,
    };
    r.skip(13)?;
    account.point_up = r.read_t()?;
    account.exp_up = r.read_t()?;
    let _ = parse_inv_item_data(r, account, &mut MatchHudState::default());
    profile.season = parse_record_stats(r)?;
    profile.total = parse_record_stats(r)?;
    parse_user_info_basic(r, account)?;
    account.age = r.read_c()?;
    Ok(())
}

fn parse_chara_info(r: &mut Reader<'_>) -> Result<(Vec<CharaSlot>, Vec<EquipPair>), PacketError> {
    let _ = r.read_h()?;
    let n = r.read_h()? as usize;
    let mut charas = Vec::with_capacity(n);
    for _ in 0..n {
        let slot = r.read_c()?;
        let _ = r.read_c()?;
        charas.push(CharaSlot {
            slot,
            item_id: r.read_d()?,
            object_id: r.read_d()?,
        });
    }
    let mut equip = Vec::with_capacity(18);
    for _ in 0..18 {
        equip.push(EquipPair {
            item_id: r.read_d()?,
            object_id: r.read_d()?,
        });
    }
    Ok((charas, equip))
}

fn parse_change_inventory(r: &mut Reader<'_>, account: &mut AccountState) -> Result<(), PacketError> {
    let _ = r.read_h()?;
    let n_em = r.read_c()? as usize;
    for i in 0..n_em {
        let pair = EquipPair {
            item_id: r.read_d()?,
            object_id: r.read_d()?,
        };
        if i < 6 {
            account.equipped_loadout.emoticons[i] = pair;
        }
    }
    let n_cs = r.read_c()? as usize;
    let mut cs = Vec::with_capacity(n_cs);
    for _ in 0..n_cs {
        cs.push(r.read_d()? as u8);
    }
    account.equipped_loadout.chara_slots = cs;
    let _ = r.read_c()?;
    account.equipped_loadout.accessory = EquipPair {
        item_id: r.read_d()?,
        object_id: r.read_d()?,
    };
    r.skip(5)?;
    let mut eq = Vec::with_capacity(18);
    for _ in 0..18 {
        eq.push(EquipPair {
            item_id: r.read_d()?,
            object_id: r.read_d()?,
        });
    }
    account.equipped_loadout.from_18_pairs(&eq);
    account.sync_equipped_shortcuts();
    let n_extra = r.read_c()? as usize;
    for i in 0..n_extra {
        let p = EquipPair {
            item_id: r.read_d()?,
            object_id: r.read_d()?,
        };
        match i {
            0 => account.equipped_loadout.dino = p,
            1 => account.equipped_loadout.spray = p,
            2 => account.equipped_loadout.namecard = p,
            _ => {}
        }
    }
    Ok(())
}

fn parse_server_list(r: &mut Reader<'_>) -> Result<Vec<GameServerInfo>, PacketError> {
    let _ = r.read_h()?;
    let count = r.read_c()? as usize;
    let mut list = Vec::with_capacity(count);
    for i in 0..count {
        let online = r.read_d()? != 0;
        let ipb = r.read_b(4)?;
        r.skip(4)?;
        let port = r.read_h()?;
        let server_type = r.read_c()?;
        let max_players = r.read_h()?;
        let players = r.read_signed_d()?;
        let channel_types = r.read_b(11)?;
        r.skip(4)?;
        let row_id = if i == 0 || port == 39190 {
            0
        } else {
            ((port as i32 - 39190).max(i as i32) as u16).min(9999)
        };
        list.push(GameServerInfo {
            index: i,
            row_id,
            online,
            ip: format!("{}.{}.{}.{}", ipb[0], ipb[1], ipb[2], ipb[3]),
            port,
            server_type,
            max_players,
            players,
            channel_types,
            name: if i == 0 {
                "Auth Gateway".to_string()
            } else {
                format!("Server {i}")
            },
            category: if server_type == 1 {
                "Publik".to_string()
            } else {
                "Klan / Khusus".to_string()
            },
            gateway: String::new(),
        });
    }
    Ok(list)
}

fn parse_channel_list(r: &mut Reader<'_>) -> Result<(Vec<u16>, u16), PacketError> {
    r.skip(15)?;
    let n = r.read_c()? as usize;
    let mut counts = Vec::with_capacity(n);
    for _ in 0..n {
        counts.push(r.read_h()?);
    }
    let _ = r.read_h()?;
    let max_per = r.read_h()?;
    Ok((counts, max_per.max(100)))
}

pub fn build_channel_infos(counts: &[u16], max_per: u16, ch_types: &[u8]) -> Vec<ChannelInfo> {
    let mut out = Vec::with_capacity(counts.len());
    for (i, &p) in counts.iter().enumerate() {
        let ct = ch_types.get(i).copied().unwrap_or(1);
        let (title, restriction) = match ct {
            4 => (format!("Channel {:02} · Klan", i + 1), "Khusus Anggota Klan"),
            5 => (format!("Channel {:02} · Mobile", i + 1), "Lintas Platform"),
            _ => (format!("Channel {:02} · Publik", i + 1), "Semua Perangkat (PC & Mobile)"),
        };
        out.push(ChannelInfo {
            index: i as u16,
            title,
            players: p,
            max_players: max_per,
            channel_type: ct,
            allowed: true,
            restriction_reason: restriction.to_string(),
        });
    }
    out
}

fn parse_room_list(
    r: &mut Reader<'_>,
) -> Result<(Vec<RoomSummary>, Vec<LobbyPlayerInfo>), PacketError> {
    let _total_rooms = r.read_d()?;
    let _room_page = r.read_d()?;
    let room_count = r.read_d()? as usize;
    let mut rooms = Vec::with_capacity(room_count);
    for _ in 0..room_count {
        let room_id = r.read_signed_d()?;
        let name = r.read_u(46)?;
        let map_id = r.read_c()?;
        let rule = r.read_c()?;
        let stage = r.read_c()?;
        let room_type = r.read_c()?;
        let state = r.read_c()?;
        let players = r.read_c()?;
        let slots = r.read_c()?;
        let ping = r.read_c()?;
        let weapons_flag = r.read_h()?;
        let flag = r.read_d()?;
        r.skip(7)?;
        rooms.push(RoomSummary {
            room_id,
            name,
            map_id,
            rule,
            stage,
            room_type,
            state,
            players,
            slots,
            ping,
            weapons_flag,
            flag,
            leader_name: String::new(),
            kill_time: 0x42,
        });
    }
    let _total_players = r.read_d()?;
    let _player_page = r.read_d()?;
    let player_count = r.read_d()? as usize;
    let mut players = Vec::with_capacity(player_count);
    for _ in 0..player_count {
        let session_id = r.read_d()?;
        let clan_logo = r.read_d()?;
        let _clan_fx = r.read_c()?;
        let clan_name = r.read_u(34)?;
        let rank = r.read_c()?;
        let _ = r.read_c()?;
        let nick_color = r.read_c()?;
        let nickname = r.read_u(66)?;
        let nation = r.read_c()?;
        r.skip(7)?;
        players.push(LobbyPlayerInfo {
            session_id,
            clan_logo,
            clan_name,
            rank,
            nick_color,
            nickname,
            nation,
        });
    }
    Ok((rooms, players))
}

fn parse_room_info_block(r: &mut Reader<'_>) -> Result<RoomSummary, PacketError> {
    let start = r.pos();
    let room_id = r.read_signed_d()?;
    let name = r.read_u(46)?;
    let map_id = r.read_c()?;
    let rule = r.read_c()?;
    let stage = r.read_c()?;
    let room_type = r.read_c()?;
    let state = r.read_c()?;
    let players = r.read_c()?;
    let slots = r.read_c()?;
    let ping = r.read_c()?;
    let weapons_flag = r.read_h()?;
    let flag = r.read_d()?;
    let _ = r.read_h()?;
    let _new_int = r.read_d()?;
    let _ = r.read_h()?;
    let leader_name = r.read_u(66)?;
    let kill_time = r.read_d()? as u8;
    let target_end = (start + 246).min(start + r.remaining() + (r.pos() - start));
    r.set_pos(target_end);
    Ok(RoomSummary {
        room_id,
        name,
        map_id,
        rule,
        stage,
        room_type,
        state,
        players,
        slots,
        ping,
        weapons_flag,
        flag,
        leader_name,
        kill_time,
    })
}

fn parse_slot_record(r: &mut Reader<'_>, team: u8) -> Result<SlotInfo, PacketError> {
    let base = r.pos();
    let state = r.read_c()?;
    let rank = r.read_c()?;
    r.set_pos(base + 11);
    let clan_logo = r.read_d()?;
    r.set_pos(base + 15);
    let cafe = r.read_c()?;
    r.set_pos(base + 33);
    let nick_border_color = r.read_c()?;
    let auth = r.read_c()?;
    r.set_pos(base + 36);
    let clan = r.read_u(34)?;
    let slot = r.read_c()?;
    let nick = r.read_u(66)?;
    let nick_color = r.read_c()?;
    r.set_pos(base + 138);
    let muzzle_color = r.read_c()?;
    r.set_pos((base + 142).min(base + r.remaining() + (r.pos() - base)));
    Ok(SlotInfo {
        slot,
        state,
        team,
        player_id: 0,
        nick,
        rank,
        auth,
        cafe,
        clan,
        nick_color,
        clan_logo,
        nick_border_color,
        muzzle_color,
    })
}

fn parse_slot_info_ack(r: &mut Reader<'_>, room: &mut RoomState) -> Result<(), PacketError> {
    room.leader_slot = r.read_c()? as i8;
    room.is_host = room.my_slot >= 0 && room.my_slot == room.leader_slot;
    let mut states = Vec::with_capacity(18);
    for _ in 0..18 {
        let base = r.pos();
        let _ = r.read_h()?;
        let state = r.read_c()?;
        let rank = r.read_c()?;
        r.set_pos(base + 13);
        let clan_logo = r.read_d()?;
        r.set_pos(base + 17);
        let cafe = r.read_c()?;
        r.set_pos(base + 38);
        let clan_len = r.read_c()? as usize;
        let clan = r.read_u(clan_len)?;
        r.set_pos(base + 39 + clan_len);
        states.push((state, rank, cafe, clan, clan_logo));
    }
    for (i, (state, rank, cafe, clan, clan_logo)) in states.into_iter().enumerate() {
        let team = if r.remaining() > 0 {
            r.read_c().unwrap_or((i % 2) as u8)
        } else {
            (i % 2) as u8
        };
        let prev = if i < 16 {
            room.slots[i].clone()
        } else {
            room.observer_slots[i - 16].clone()
        };
        let next = SlotInfo {
            slot: i as u8,
            state,
            team,
            rank,
            cafe,
            clan,
            clan_logo,
            nick: if state == 0 || state == 1 {
                String::new()
            } else {
                prev.nick
            },
            ..prev
        };
        set_room_slot(room, next);
    }
    Ok(())
}

fn parse_room_player_info_ack(
    r: &mut Reader<'_>,
    slot: u8,
) -> Result<RoomPlayerInfo, PacketError> {
    let _ = r.read_h()?;
    let _ = r.read_d()?;
    r.skip(8)?;
    let season = parse_record_stats(r)?;
    let total = parse_record_stats(r)?;
    let _ = r.read_c()?;
    r.skip(24)?;
    let mut equip_item_ids = [0u32; 18];
    for id_slot in &mut equip_item_ids {
        *id_slot = r.read_d()?;
        let _ = r.read_d()?;
    }
    let _ = r.read_c()?;
    r.skip(3)?;
    let nick = r.read_u(66)?;
    let _display_rank = r.read_d()?;
    let rank = r.read_d()? as u8;
    r.skip(67)?;
    let cafe = r.read_c()?;
    let _ = r.read_c()?;
    let clan = r.read_u(34)?;
    Ok(RoomPlayerInfo {
        slot,
        nick,
        rank,
        equip_item_ids,
        season,
        total,
        cafe,
        clan,
    })
}

fn parse_inspector_equip(r: &mut Reader<'_>) -> Result<InspectorResult, PacketError> {
    let _ = r.read_h()?;
    let read_pair = |rd: &mut Reader<'_>| -> Result<EquipPair, PacketError> {
        Ok(EquipPair {
            item_id: rd.read_d()?,
            object_id: rd.read_d()?,
        })
    };
    let accessory = read_pair(r)?;
    let _ = r.read_h()?;
    let _ = r.read_c()?;
    let dino = read_pair(r)?;
    let spray = read_pair(r)?;
    let namecard = read_pair(r)?;
    let mut blocks = [EquipPair::default(); 18];
    for b in &mut blocks {
        *b = read_pair(r)?;
    }
    Ok(InspectorResult {
        target_nick: String::new(),
        target_slot: 0,
        accessory,
        dino,
        spray,
        namecard,
        blocks,
    })
}

fn parse_lobby_chat(r: &mut Reader<'_>) -> Result<(u32, String, u8, bool, String), PacketError> {
    let session = r.read_d()?;
    let n = r.read_c()? as usize;
    let nick = r.read_u(n * 2)?;
    let color = r.read_c()?;
    let gm = r.read_c()? != 0;
    let tl = r.read_h()? as usize;
    let text = r.read_u(tl * 2)?;
    Ok((session, nick, color, gm, text))
}

fn parse_room_chat(r: &mut Reader<'_>) -> Result<(u16, u32, bool, String), PacketError> {
    let ctype = r.read_h()?;
    let slot = r.read_d()?;
    let gm = r.read_c()? != 0;
    let tl = (r.read_d()? as usize).min(400);
    let text = r.read_u(tl * 2)?;
    Ok((ctype, slot, gm, text))
}

fn parse_whisper(r: &mut Reader<'_>) -> Result<(String, bool, String), PacketError> {
    let nick = r.read_u(66)?;
    let gm = r.read_c()? != 0;
    let _ = r.read_c()?;
    let tl = r.read_h()? as usize;
    let text = r.read_u(tl * 2)?;
    Ok((nick, gm, text))
}

fn parse_friend_entry(r: &mut Reader<'_>, tail: usize) -> Result<Option<(u64, String, u32, u8)>, PacketError> {
    let len = r.read_c()? as usize;
    if len == 0 {
        r.skip(tail + 17)?;
        return Ok(None);
    }
    let nick = r.read_u(len * 2)?;
    let pid = r.read_q()? as u64;
    let status = r.read_d()?;
    let _ = r.read_d()?;
    let rank = r.read_c()?;
    r.skip(tail)?;
    Ok(Some((pid, nick, status, rank)))
}

fn parse_friend_list(r: &mut Reader<'_>) -> Vec<FriendInfo> {
    let n = r.read_c().unwrap_or(0) as usize;
    let mut out = Vec::new();
    for i in 0..n {
        if let Ok(Some((player_id, nick, status, rank))) = parse_friend_entry(r, 13) {
            out.push(FriendInfo {
                list_index: i as u8,
                player_id,
                nick,
                status,
                rank,
            });
        }
    }
    out
}

fn apply_friend_change(r: &mut Reader<'_>, friends: &mut Vec<FriendInfo>) {
    let Ok(cs) = r.read_c() else { return };
    let Ok(idx) = r.read_c() else { return };
    if cs == 3 {
        friends.retain(|f| f.list_index != idx);
        return;
    }
    if let Ok(Some((player_id, nick, status, rank))) = parse_friend_entry(r, 6) {
        if let Some(f) = friends.iter_mut().find(|x| x.list_index == idx) {
            f.player_id = player_id;
            f.nick = nick;
            f.status = status;
            f.rank = rank;
        } else {
            friends.push(FriendInfo {
                list_index: idx,
                player_id,
                nick,
                status,
                rank,
            });
        }
    }
}

fn read_wstrz(r: &mut Reader<'_>) -> Result<String, PacketError> {
    let mut units = Vec::new();
    loop {
        let c = r.read_h()?;
        if c == 0 {
            break;
        }
        units.push(c);
    }
    Ok(String::from_utf16_lossy(&units))
}

fn parse_note_list(r: &mut Reader<'_>) -> Vec<NoteInfo> {
    let _ = r.read_c();
    let n = r.read_c().unwrap_or(0) as usize;
    let mut heads = Vec::with_capacity(n);
    for _ in 0..n {
        heads.push((
            r.read_d().unwrap_or(0),
            r.read_q().unwrap_or(0) as u64,
            r.read_c().unwrap_or(0),
            r.read_c().unwrap_or(0),
            r.read_c().unwrap_or(0),
            r.read_d().unwrap_or(0),
        ));
    }
    let mut out = Vec::with_capacity(n);
    for (id, sender_id, note_type, state, days, clan_id) in heads {
        let (sender, text, clan_note) = parse_note_body(r, note_type);
        out.push(NoteInfo {
            id,
            sender_id,
            note_type,
            state,
            days,
            clan_id,
            sender,
            text,
            clan_note,
        });
    }
    out
}

fn parse_single_note(r: &mut Reader<'_>) -> Result<NoteInfo, PacketError> {
    let id = r.read_d()?;
    let sender_id = r.read_q()? as u64;
    let note_type = r.read_c()?;
    let state = r.read_c()?;
    let days = r.read_c()?;
    let clan_id = r.read_d()?;
    let (sender, text, clan_note) = parse_note_body(r, note_type);
    Ok(NoteInfo {
        id,
        sender_id,
        note_type,
        state,
        days,
        clan_id,
        sender,
        text,
        clan_note,
    })
}

fn parse_note_body(r: &mut Reader<'_>, note_type: u8) -> (String, String, u16) {
    let name_len = r.read_c().unwrap_or(0) as usize;
    let text_len = r.read_c().unwrap_or(0) as usize;
    let sender = r.read_u(name_len * 2).unwrap_or_default();
    if (note_type != 4 && note_type != 5 && note_type != 6) || text_len > 0 {
        return (sender, read_wstrz(r).unwrap_or_default(), 0);
    }
    let h = r.read_h().unwrap_or(1) as usize;
    let second = r.read_h().unwrap_or(0);
    if (4..=6).contains(&second) {
        let text = r.read_u(h.saturating_sub(1) * 2).unwrap_or_default();
        let _ = r.read_c();
        (sender, text, second)
    } else {
        let _ = r.skip(4);
        (sender, String::new(), second)
    }
}

fn parse_questing_block(r: &mut Reader<'_>, profile: &mut ProfileMissionState) {
    if r.remaining() < 89 {
        return;
    }
    let active = r.read_c().unwrap_or(0);
    let mut cards = [0u8; 4];
    for c in &mut cards {
        *c = r.read_c().unwrap_or(0);
    }
    let mut flags = [[0u16; 10]; 4];
    for row in &mut flags {
        for f in row.iter_mut() {
            *f = r.read_h().unwrap_or(0);
        }
    }
    let mut sets = [0u8; 4];
    for s in &mut sets {
        *s = r.read_c().unwrap_or(0);
    }
    profile.active_mission_slot = if active < 4 { active } else { 0 };
    for i in 0..4 {
        profile.mission_slots[i].set_id = sets[i];
        profile.mission_slots[i].current_card = cards[i];
        profile.mission_slots[i].flags = flags[i];
    }
}

fn parse_clan_detail(r: &mut Reader<'_>) -> Result<ClanInfo, PacketError> {
    let _echo = r.read_d()?;
    let id = r.read_d()?;
    let name = r.read_u(34)?;
    let rank = r.read_c()?;
    let members = r.read_c()?;
    let max_players = r.read_c()?;
    let create_date = r.read_d()?;
    let logo = r.read_d()?;
    let name_color = r.read_c()?;
    let effects = r.read_c()?;
    let unit = r.read_c()?;
    let exp = r.read_d()?;
    let owner_id = r.read_q()? as u64;
    r.skip(4)?;
    let owner_nick = r.read_u(66)?;
    let _owner_nc = r.read_c()?;
    let owner_rank = r.read_c()?;
    let info = r.read_u(510)?;
    r.skip(41)?;
    let join_permission = r.read_c()?;
    let rank_limit = r.read_c()?;
    let max_age = r.read_c()?;
    let min_age = r.read_c()?;
    let authority = r.read_c()?;
    let news = r.read_u(510)?;
    let points = r.read_d()?;
    let wins = r.read_d()?;
    let loses = r.read_d()?;
    r.skip(96)?;
    let matches = r.read_d()?;
    let _mw = r.read_d()?;
    let _ml = r.read_d()?;
    r.skip(133)?;
    let clan_rank = r.read_d()?;
    let mut highlights = Vec::new();
    if r.remaining() >= 148 {
        let tail = r.read_b(148)?;
        if tail[0] == 0x53 {
            for i in 0..5 {
                let off = 9 + i * 27;
                let end = tail[off..off + 22]
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(22);
                let hnick = String::from_utf8_lossy(&tail[off..off + end]).into_owned();
                let hnc = tail[off + 22];
                let hval = u32::from_le_bytes([
                    tail[off + 23],
                    tail[off + 24],
                    tail[off + 25],
                    tail[off + 26],
                ]);
                if !hnick.is_empty() {
                    highlights.push(ClanHighlight {
                        nick: hnick,
                        nick_color: hnc,
                        value: hval,
                    });
                }
            }
        }
    }
    Ok(ClanInfo {
        id,
        name,
        rank,
        members,
        max_players,
        create_date,
        logo,
        name_color,
        effects,
        unit,
        exp,
        owner_id,
        owner_nick,
        owner_rank,
        info,
        news,
        join_permission,
        rank_limit,
        min_age,
        max_age,
        authority,
        points,
        wins,
        loses,
        matches,
        clan_rank,
        highlights,
    })
}

fn parse_clan_members(r: &mut Reader<'_>) -> Result<Vec<ClanMember>, PacketError> {
    let err = r.read_d()?;
    if err != 0 {
        return Ok(Vec::new());
    }
    let _page = r.read_c()?;
    let n = r.read_c()? as usize;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let player_id = r.read_q()? as u64;
        let nick = r.read_u(66)?;
        let rank = r.read_c()?;
        let access = r.read_c()?;
        let status_raw = r.read_q()? as u64;
        let _join_date = r.read_d()?;
        let nick_color = r.read_c()?;
        let wins = r.read_d()?;
        let loses = r.read_d()?;
        let _namecard = r.read_d()?;
        r.skip(13)?;
        let online_state = ((status_raw as u32) >> 28) as u8;
        out.push(ClanMember {
            player_id,
            nick,
            rank,
            access,
            status_raw,
            online_state,
            wins,
            loses,
            nick_color,
        });
    }
    Ok(out)
}

fn parse_clan_requests(r: &mut Reader<'_>) -> Result<Vec<ClanApplicant>, PacketError> {
    let err = r.read_d()?;
    if err != 0 {
        return Ok(Vec::new());
    }
    let _page = r.read_c()?;
    let n = r.read_c()? as usize;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let player_id = r.read_q()? as u64;
        let nick = r.read_u(66)?;
        let rank = r.read_c()?;
        let _nc = r.read_c()?;
        let invite_date = r.read_d()?;
        let kills = r.read_d()?;
        let deaths = r.read_d()?;
        let matches = r.read_d()?;
        let wins = r.read_d()?;
        let loses = r.read_d()?;
        let text = read_wstrz(r)?;
        let _ = r.read_d()?;
        out.push(ClanApplicant {
            player_id,
            nick,
            rank,
            invite_date,
            kills,
            deaths,
            matches,
            wins,
            loses,
            text,
        });
    }
    Ok(out)
}

fn parse_cw_roster(r: &mut Reader<'_>) -> Result<ClanWarRoster, PacketError> {
    let _ = r.read_h()?;
    let err = r.read_d()?;
    if err != 0 {
        return Err(PacketError::Underflow);
    }
    let n = r.read_c()? as usize;
    let mut members = Vec::with_capacity(n);
    for _ in 0..n {
        let player_id = r.read_q()? as u64;
        let rank = r.read_c()?;
        let seat = r.read_c()?;
        r.skip(2)?;
        let nick = r.read_u(66)?;
        r.skip(3)?;
        members.push(ClanWarMember {
            player_id,
            rank,
            seat,
            nick,
        });
    }
    let match_id = r.read_h()?;
    let channel_id = r.read_c()?;
    let server_id = r.read_c()?;
    let capacity = r.read_c()?;
    let count = r.read_c()?;
    let leader = r.read_c()?;
    let clan_name = r.read_u(128)?;
    r.skip(8)?;
    let local_seat = r.read_c()?;
    let has_local = r.read_c()? == 1;
    Ok(ClanWarRoster {
        match_id,
        channel_id,
        server_id,
        capacity,
        count,
        leader,
        clan_name,
        local_seat: if has_local { Some(local_seat) } else { None },
        members,
    })
}
