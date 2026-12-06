pub mod catalog_data;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Top-level application navigation states.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppScreen {
    #[default]
    Login,
    Channels,
    Lobby,
    ReadyRoom,
    InMatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LobbyPage {
    #[default]
    Main,
    Shop,
    Inventory,
    Clan,
    Social,
    Profile,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EquipPair {
    pub item_id: u32,
    pub object_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EquippedLoadout {
    /// Primary, Secondary, Melee, Throw, Special (indices 0..4).
    pub weapons: [EquipPair; 5],
    /// Equipped character (index 8).
    pub chara: EquipPair,
    /// Head, Face, Jacket, Pocket, Glove, Belt, Holster, Skin (indices 9..16).
    pub parts: [EquipPair; 8],
    /// Beret (index 17).
    pub beret: EquipPair,
    pub accessory: EquipPair,
    pub dino: EquipPair,
    pub spray: EquipPair,
    pub namecard: EquipPair,
    pub chara_slots: Vec<u8>,
    pub emoticons: [EquipPair; 6],
}

impl EquippedLoadout {
    pub fn to_18_pairs(&self) -> [EquipPair; 18] {
        let mut arr = [EquipPair::default(); 18];
        arr[0..5].copy_from_slice(&self.weapons);
        arr[8] = self.chara;
        arr[9..17].copy_from_slice(&self.parts);
        arr[17] = self.beret;
        arr
    }

    pub fn from_18_pairs(&mut self, pairs: &[EquipPair]) {
        if pairs.len() >= 5 {
            self.weapons.copy_from_slice(&pairs[0..5]);
        }
        if pairs.len() > 8 {
            self.chara = pairs[8];
        }
        if pairs.len() >= 17 {
            self.parts.copy_from_slice(&pairs[9..17]);
        }
        if pairs.len() > 17 {
            self.beret = pairs[17];
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveBattleItem {
    pub object_id: u32,
    pub item_id: u32,
    pub name: String,
    pub expires_label: String,
    /// Wire expiry in `yyMMddHHmm` (0 if permanent).
    pub expires_yymmddhhmm: u32,
    /// Epoch milliseconds if timed, 0 if permanent.
    pub expires_epoch_ms: u64,
    pub permanent: bool,
}

#[derive(Resource, Debug, Clone)]
pub struct AccountState {
    pub player_id: u64,
    pub username: String,
    pub nickname: String,
    pub rank: u32,
    pub rank_high: u32,
    pub exp: u64,
    pub gold: u32,
    pub cash: u32,
    pub vip_tier: u8,
    pub tags: u32,
    pub access_level: u8,
    pub device_id: String,
    pub token: Vec<u8>,
    pub token_b64: String,
    pub cafe_pc: u8,
    pub nick_color: u8,
    pub fake_nick: String,
    pub fake_rank: u32,
    pub crosshair_color: u16,
    pub muzzle_color: u16,
    pub nick_border_color: u8,
    pub point_up: f32,
    pub exp_up: f32,
    pub age: u8,
    pub clan_id: u32,
    pub clan_access: u8,
    pub clan_name: String,
    pub clan_logo: u32,
    pub clan_name_color: u8,
    pub equipped_loadout: EquippedLoadout,
    pub active_battle_items: Vec<ActiveBattleItem>,
    pub chara_red: u32,
    pub equipped_primary: u32,
    pub equipped_secondary: u32,
    pub equipped_melee: u32,
    pub equipped_grenade: u32,
    pub equipped_special: u32,
    pub quick_change_weapon: bool,
    pub quick_change_reload: bool,
    pub c4_speed_kit: bool,
    pub logged_in: bool,
    // Login/Register form drafts
    pub login_username: String,
    pub login_password: String,
    pub login_email: String,
    pub register_mode: bool,
    pub remember_username: bool,
    pub auth_busy: bool,
    pub auth_status: Option<String>,
    pub auth_error: Option<String>,
}

impl Default for AccountState {
    fn default() -> Self {
        Self {
            player_id: 0,
            username: String::new(),
            nickname: String::new(),
            rank: 0,
            rank_high: 0,
            exp: 0,
            gold: 0,
            cash: 0,
            vip_tier: 0,
            tags: 0,
            access_level: 0,
            device_id: String::new(),
            token: Vec::new(),
            token_b64: String::new(),
            cafe_pc: 0,
            nick_color: 0,
            fake_nick: String::new(),
            fake_rank: 0,
            crosshair_color: 0,
            muzzle_color: 0,
            nick_border_color: 0,
            point_up: 0.0,
            exp_up: 0.0,
            age: 20,
            clan_id: 0,
            clan_access: 0,
            clan_name: String::new(),
            clan_logo: u32::MAX,
            clan_name_color: 0,
            equipped_loadout: EquippedLoadout::default(),
            active_battle_items: Vec::new(),
            chara_red: 601001,
            equipped_primary: 105991,
            equipped_secondary: 201001,
            equipped_melee: 301001,
            equipped_grenade: 401001,
            equipped_special: 501001,
            quick_change_weapon: false,
            quick_change_reload: false,
            c4_speed_kit: false,
            logged_in: false,
            login_username: String::new(),
            login_password: String::new(),
            login_email: String::new(),
            register_mode: false,
            remember_username: true,
            auth_busy: false,
            auth_status: None,
            auth_error: None,
        }
    }
}

impl AccountState {
    pub fn sync_equipped_shortcuts(&mut self) {
        if self.equipped_loadout.chara.item_id != 0 {
            self.chara_red = self.equipped_loadout.chara.item_id;
        }
        if self.equipped_loadout.weapons[0].item_id != 0 {
            self.equipped_primary = self.equipped_loadout.weapons[0].item_id;
        }
        if self.equipped_loadout.weapons[1].item_id != 0 {
            self.equipped_secondary = self.equipped_loadout.weapons[1].item_id;
        }
        if self.equipped_loadout.weapons[2].item_id != 0 {
            self.equipped_melee = self.equipped_loadout.weapons[2].item_id;
        }
        if self.equipped_loadout.weapons[3].item_id != 0 {
            self.equipped_grenade = self.equipped_loadout.weapons[3].item_id;
        }
        if self.equipped_loadout.weapons[4].item_id != 0 {
            self.equipped_special = self.equipped_loadout.weapons[4].item_id;
        }
        let mut qcw = false;
        let mut qcr = false;
        let mut c4k = false;
        for b in &self.active_battle_items {
            let n = b.name.to_ascii_lowercase();
            if b.item_id == 1600009 || n.contains("quick change weapon") {
                qcw = true;
            }
            if b.item_id == 1600010 || n.contains("quick change magazine") || n.contains("quick reload") {
                qcr = true;
            }
            if b.item_id == 1600014 || n.contains("c4 speed") {
                c4k = true;
            }
        }
        self.quick_change_weapon = qcw;
        self.quick_change_reload = qcr;
        self.c4_speed_kit = c4k;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameServerInfo {
    pub index: usize,
    pub row_id: u16,
    pub online: bool,
    pub ip: String,
    pub port: u16,
    pub server_type: u8,
    pub max_players: u16,
    pub players: i32,
    pub channel_types: Vec<u8>,
    pub name: String,
    pub category: String,
    pub gateway: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelInfo {
    pub index: u16,
    pub title: String,
    pub players: u16,
    pub max_players: u16,
    pub channel_type: u8,
    pub allowed: bool,
    pub restriction_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomSummary {
    pub room_id: i32,
    pub name: String,
    pub map_id: u8,
    pub rule: u8,
    pub stage: u8,
    pub room_type: u8,
    pub state: u8,
    pub players: u8,
    pub slots: u8,
    pub ping: u8,
    pub weapons_flag: u16,
    pub flag: u32,
    pub leader_name: String,
    pub kill_time: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LobbyPlayerInfo {
    pub session_id: u32,
    pub clan_logo: u32,
    pub clan_name: String,
    pub rank: u8,
    pub nick_color: u8,
    pub nickname: String,
    pub nation: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatChannel {
    All,
    Team,
    Clan,
    Whisper,
    System,
}

#[derive(Debug, Clone)]
pub struct ChatLine {
    pub channel: ChatChannel,
    pub sender: String,
    pub text: String,
    pub gm: bool,
    pub color_idx: u8,
    pub to_nick: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RankingSort {
    #[default]
    Exp,
    Kills,
    Wins,
    Headshots,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingEntry {
    pub position: u32,
    pub nickname: String,
    #[serde(default)]
    pub rank: u32,
    pub exp: u64,
    pub kills: u32,
    pub deaths: u32,
    pub headshots: u32,
    #[serde(default)]
    pub wins: u32,
    pub kd_ratio: f32,
    pub hs_rate: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveMatchEntry {
    pub room_id: i32,
    pub title: String,
    pub map_name: String,
    pub mode_name: String,
    pub players: u8,
    pub max_players: u8,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityReport {
    pub id: u32,
    pub reporter_nick: String,
    pub category: String,
    pub target_nick: String,
    pub map_name: String,
    pub description: String,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedeemCodeInfo {
    pub code: String,
    pub label: String,
    pub claimed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeCoinStatus {
    pub gold: u32,
    pub cash: u32,
    pub cooldown_sec: u32,
    pub next_claim_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyBonusStatus {
    pub gold: u32,
    pub cash: u32,
    pub claimed_today: bool,
    pub vip_multiplier: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateHubStatus {
    pub nickname: String,
    pub gold: u32,
    pub cash: u32,
    pub vip_tier: u8,
    pub free_coin: FreeCoinStatus,
    pub daily_bonus: DailyBonusStatus,
    #[serde(default)]
    pub vip_prices: HashMap<String, u32>,
    #[serde(default)]
    pub catalog: Vec<VipCatalogItem>,
    #[serde(default)]
    pub medal_catalog: Vec<MedalPackItem>,
    #[serde(default)]
    pub available_codes: Vec<RedeemCodeInfo>,
}

#[derive(Debug, Clone)]
pub struct CreateRoomDraft {
    pub name: String,
    pub map_id: u8,
    pub mode_index: usize,
    pub max_players: u8,
    pub kill_time: u8,
    pub password_enabled: bool,
    pub password: String,
    pub balance_type: u16,
    pub limit_enter: bool,
    pub allow_primary: bool,
    pub allow_secondary: bool,
    pub allow_throw: bool,
    pub ai_mode: bool,
    pub bot_count: u8,
    pub bot_allies: u8,
    pub bot_difficulty: u8,
    pub edit_mode: bool,
    pub busy: bool,
}

impl Default for CreateRoomDraft {
    fn default() -> Self {
        Self {
            name: "PB Neon Room".to_string(),
            map_id: 4,
            mode_index: 0,
            max_players: 16,
            kill_time: 0x42,
            password_enabled: false,
            password: String::new(),
            balance_type: 1,
            limit_enter: false,
            allow_primary: true,
            allow_secondary: true,
            allow_throw: true,
            ai_mode: false,
            bot_count: 4,
            bot_allies: 3,
            bot_difficulty: 5,
            edit_mode: false,
            busy: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToastMessage {
    pub text: String,
    pub is_error: bool,
    pub ttl_sec: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RoomFilter {
    #[default]
    All,
    Open,
    TeamDeathmatch,
    BombMission,
    AiBot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RoomSortKey {
    #[default]
    RoomId,
    Title,
    Players,
    State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrivateHubTab {
    #[default]
    Bonus,
    Vip,
    VipCatalog,
    Reports,
}

#[derive(Resource, Debug, Clone)]
pub struct LobbyState {
    pub servers: Vec<GameServerInfo>,
    pub channels: Vec<ChannelInfo>,
    pub selected_server: Option<usize>,
    pub selected_channel: Option<u16>,
    pub max_per_channel: u16,
    pub rooms: Vec<RoomSummary>,
    pub waiting_players: Vec<LobbyPlayerInfo>,
    pub chat_log: Vec<ChatLine>,
    pub chat_tab: ChatChannel,
    pub chat_draft: String,
    pub chat_open: bool,
    pub ranking: Vec<RankingEntry>,
    pub ranking_sort: RankingSort,
    pub ranking_modal_open: bool,
    pub live_matches: Vec<LiveMatchEntry>,
    pub community_reports: Vec<CommunityReport>,
    pub create_room_draft: CreateRoomDraft,
    pub create_room_open: bool,
    pub private_hub_open: bool,
    pub private_hub_tab: PrivateHubTab,
    pub private_status: Option<PrivateHubStatus>,
    pub redeem_code_draft: String,
    pub report_category: String,
    pub report_target_nick: String,
    pub report_map_name: String,
    pub report_description: String,
    pub toast: Option<ToastMessage>,
    pub error_banner: Option<String>,
    pub active_page: LobbyPage,
    pub room_filter: RoomFilter,
    pub room_search: String,
    pub room_sort_key: RoomSortKey,
    pub room_sort_desc: bool,
    pub selected_room_id: Option<i32>,
    pub password_prompt_room_id: Option<i32>,
    pub room_password_draft: String,
    pub player_search: String,
    pub server_ping_ms: Option<u32>,
    pub server_status_label: String,
}

impl Default for LobbyState {
    fn default() -> Self {
        Self {
            servers: Vec::new(),
            channels: Vec::new(),
            selected_server: None,
            selected_channel: None,
            max_per_channel: 100,
            rooms: Vec::new(),
            waiting_players: Vec::new(),
            chat_log: Vec::new(),
            chat_tab: ChatChannel::All,
            chat_draft: String::new(),
            chat_open: true,
            ranking: Vec::new(),
            ranking_sort: RankingSort::Exp,
            ranking_modal_open: false,
            live_matches: Vec::new(),
            community_reports: Vec::new(),
            create_room_draft: CreateRoomDraft::default(),
            create_room_open: false,
            private_hub_open: false,
            private_hub_tab: PrivateHubTab::Bonus,
            private_status: None,
            redeem_code_draft: String::new(),
            report_category: "bug".to_string(),
            report_target_nick: String::new(),
            report_map_name: String::new(),
            report_description: String::new(),
            toast: None,
            error_banner: None,
            active_page: LobbyPage::Main,
            room_filter: RoomFilter::All,
            room_search: String::new(),
            room_sort_key: RoomSortKey::RoomId,
            room_sort_desc: false,
            selected_room_id: None,
            password_prompt_room_id: None,
            room_password_draft: String::new(),
            player_search: String::new(),
            server_ping_ms: None,
            server_status_label: "OFFLINE".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SlotInfo {
    pub slot: u8,
    /// Wire slot state: 0=Empty, 1=Close, 12=Normal, 13=Ready, 14..19=InMatch.
    pub state: u8,
    /// 0=Red/Orange (FR), 1=Blue (CT).
    pub team: u8,
    pub player_id: u64,
    pub nick: String,
    pub rank: u8,
    pub auth: u8,
    pub cafe: u8,
    pub clan: String,
    pub nick_color: u8,
    pub clan_logo: u32,
    pub nick_border_color: u8,
    pub muzzle_color: u8,
}

#[derive(Debug, Clone, Default)]
pub struct RecordStats {
    pub matches: u32,
    pub wins: u32,
    pub loses: u32,
    pub draws: u32,
    pub kills: u32,
    pub headshots: u32,
    pub deaths: u32,
    pub total_matches: u32,
    pub total_kills: u32,
    pub escapes: u32,
    pub assists: u32,
    pub mvp: u32,
}

#[derive(Debug, Clone, Default)]
pub struct RoomPlayerInfo {
    pub slot: u8,
    pub nick: String,
    pub rank: u8,
    pub equip_item_ids: [u32; 18],
    pub season: RecordStats,
    pub total: RecordStats,
    pub cafe: u8,
    pub clan: String,
}

#[derive(Debug, Clone, Default)]
pub struct PlayerActionModalState {
    pub open: bool,
    pub target_slot: u8,
    pub target_nick: String,
    pub target_team: u8,
    pub target_rank: u8,
    pub target_clan: String,
    pub is_host_target: bool,
    pub viewing_info: bool,
    pub loading_info: bool,
    pub info: Option<RoomPlayerInfo>,
    pub feedback: Option<String>,
}

#[derive(Resource, Debug, Clone)]
pub struct RoomState {
    pub room_id: i32,
    pub room_key: String,
    pub title: String,
    pub map_id: u8,
    pub rule: u8,
    pub stage: u8,
    pub room_type: u8,
    pub max_players: u8,
    pub time_limit: u8,
    pub kill_limit: u8,
    pub kill_time: u8,
    pub weapon_flags: u16,
    pub bot_count: u8,
    pub bot_allies: u8,
    pub bot_difficulty: u8,
    pub slots: [SlotInfo; 16],
    pub observer_slots: [SlotInfo; 2],
    pub my_slot: i8,
    pub leader_slot: i8,
    pub countdown_sec: i8,
    pub is_host: bool,
    pub is_gm: bool,
    pub gm_observer_mode: bool,
    pub hidden_gm: bool,
    pub match_ws_url: Option<String>,
    pub enter_ticket: Option<String>,
    pub signal_ticket: Option<String>,
    pub match_mode: Option<String>,
    pub selected_player_modal: PlayerActionModalState,
    pub chat_draft: String,
    pub room_settings_open: bool,
    pub my_spawns: u32,
    pub round: u8,
    pub balance_type: u16,
    pub limit_enter: bool,
    pub password: String,
    pub local_team: u8,
    pub local_slot: u8,
    pub is_offline_practice: bool,
    pub bot_level: u8,
    pub is_bomb_mission: bool,
    pub round_time_secs: f32,
}

impl Default for RoomState {
    fn default() -> Self {
        let slots = std::array::from_fn(|i| SlotInfo {
            slot: i as u8,
            team: (i % 2) as u8,
            clan_logo: u32::MAX,
            ..Default::default()
        });
        let observer_slots = std::array::from_fn(|i| SlotInfo {
            slot: (16 + i) as u8,
            team: (i % 2) as u8,
            clan_logo: u32::MAX,
            ..Default::default()
        });
        Self {
            room_id: -1,
            room_key: String::new(),
            title: String::new(),
            map_id: 4,
            rule: 0,
            stage: 1,
            room_type: 4,
            max_players: 16,
            time_limit: 10,
            kill_limit: 60,
            kill_time: 0x42,
            weapon_flags: 0x1ff,
            bot_count: 0,
            bot_allies: 0,
            bot_difficulty: 5,
            slots,
            observer_slots,
            my_slot: -1,
            leader_slot: -1,
            countdown_sec: 0,
            is_host: false,
            is_gm: false,
            gm_observer_mode: false,
            hidden_gm: false,
            match_ws_url: None,
            enter_ticket: None,
            signal_ticket: None,
            match_mode: None,
            selected_player_modal: PlayerActionModalState::default(),
            chat_draft: String::new(),
            room_settings_open: false,
            my_spawns: 0,
            round: 1,
            balance_type: 1,
            limit_enter: false,
            password: String::new(),
            local_team: 0,
            local_slot: 0,
            is_offline_practice: false,
            bot_level: 5,
            is_bomb_mission: false,
            round_time_secs: 600.0,
        }
    }
}

impl RoomState {
    pub fn sync_combat_fields(&mut self) {
        let slot = if self.my_slot >= 0 {
            self.my_slot as u8
        } else {
            self.local_slot
        };
        self.local_slot = slot;
        self.local_team = self
            .slots
            .get(slot as usize)
            .map(|s| s.team)
            .unwrap_or(slot % 2);
        self.is_bomb_mission = matches!(self.stage, 5 | 6);
        self.bot_level = self.bot_difficulty.clamp(1, 10);
        if self.round_time_secs <= 0.0 {
            self.round_time_secs = (self.time_limit as f32).max(1.0) * 60.0;
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GoodsOption {
    pub gold: i32,
    pub cash: i32,
    pub code: u8,
}

#[derive(Debug, Clone)]
pub struct ShopItemEntry {
    pub item_id: u32,
    pub auth_type: u8,
    pub buy_type2: u8,
    pub buy_type3: u8,
    pub title: u8,
    pub title_flag: u8,
}

#[derive(Debug, Clone)]
pub struct ShopGoodEntry {
    pub good_id: u32,
    pub item_id: u32,
    pub count: u32,
    pub visibility: u8,
    pub price_gold: i32,
    pub price_cash: i32,
    pub tag: u8,
    pub options: Vec<GoodsOption>,
}

#[derive(Debug, Clone)]
pub struct ShopRepairEntry {
    pub item_id: u32,
    pub point_per_unit: i32,
    pub cash_per_unit: i32,
    pub quantity: i32,
}

#[derive(Debug, Clone)]
pub struct BattleBoxEntry {
    pub box_id: u32,
    pub good_id: u32,
    pub name: String,
    pub price_cash: u32,
    pub price_gold: u32,
}

#[derive(Debug, Clone)]
pub struct FlashSaleEntry {
    pub good_id: u32,
    pub item_id: u32,
    pub promo_cash: i32,
    pub full_cash: i32,
    pub promo_gold: i32,
    pub ends_at_yymmddhhmm: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VipCatalogItem {
    pub item_id: u32,
    pub name: String,
    pub category: String,
    pub days: u32,
    pub cash: u32,
    pub min_vip: u8,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MedalPackItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub cash: u32,
    pub ribbon: u32,
    pub ensign: u32,
    pub medal: u32,
    pub master: u32,
    pub unlock_all_titles: bool,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct ShopCatalogEntry {
    pub good_id: u32,
    pub item_id: u32,
    pub name: String,
    pub desc: String,
    pub count: u32,
    pub price_gold: i32,
    pub price_cash: i32,
    pub is_glacier: bool,
    pub is_neon: bool,
    pub is_limited: bool,
    pub ammo_plus_50: bool,
    pub tag: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShopTab {
    #[default]
    Weapon,
    Chara,
    Item,
    Limited,
    Vip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemTab {
    #[default]
    Weapon,
    Chara,
    Item,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemFilter {
    #[default]
    All,
    Primary,
    Secondary,
    Melee,
    Throw,
    Special,
    Chara,
    Head,
    Face,
    Beret,
    Parts,
    Maintenance,
    Expendable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CurrencyFilter {
    #[default]
    All,
    Gold,
    Cash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShopSortMode {
    #[default]
    NameAsc,
    NameDesc,
    PriceAsc,
    PriceDesc,
    Featured,
}

#[derive(Resource, Debug, Clone)]
pub struct ShopState {
    pub items: Vec<ShopItemEntry>,
    pub goods: Vec<ShopGoodEntry>,
    pub repairs: Vec<ShopRepairEntry>,
    pub battleboxes: Vec<BattleBoxEntry>,
    pub flash_sale: Vec<FlashSaleEntry>,
    pub vip_catalog: Vec<VipCatalogItem>,
    pub catalog_entries: Vec<ShopCatalogEntry>,
    pub search_query: String,
    pub category_tab: ShopTab,
    pub sub_filter: ItemFilter,
    pub currency_filter: CurrencyFilter,
    pub sort_mode: ShopSortMode,
    pub selected_good_id: Option<u32>,
    pub selected_item_id: Option<u32>,
    pub buy_modal_open: bool,
    pub gift_modal_open: bool,
    pub gift_target_nick: String,
    pub gift_message: String,
    pub buy_with_cash: bool,
    pub busy: bool,
    pub feedback: Option<String>,
    pub catalog_loaded: bool,
    pub catalog_version: u32,
}

impl Default for ShopState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            goods: Vec::new(),
            repairs: Vec::new(),
            battleboxes: Vec::new(),
            flash_sale: Vec::new(),
            vip_catalog: Vec::new(),
            catalog_entries: default_featured_shop_entries(),
            search_query: String::new(),
            category_tab: ShopTab::Weapon,
            sub_filter: ItemFilter::All,
            currency_filter: CurrencyFilter::All,
            sort_mode: ShopSortMode::NameAsc,
            selected_good_id: None,
            selected_item_id: None,
            buy_modal_open: false,
            gift_modal_open: false,
            gift_target_nick: String::new(),
            gift_message: String::new(),
            buy_with_cash: true,
            busy: false,
            feedback: None,
            catalog_loaded: false,
            catalog_version: 0,
        }
    }
}

fn default_featured_shop_entries() -> Vec<ShopCatalogEntry> {
    let presets = [
        (10412001, 104120, 0, 1800),
        (10391401, 103914, 0, 2200),
        (10599101, 105991, 0, 2500),
        (10627001, 106270, 0, 2100),
        (10362301, 103623, 0, 2400),
        (10627101, 106271, 0, 2300),
        (10395101, 103951, 8500, 0),
        (10395301, 103953, 0, 1900),
        (20218001, 202180, 0, 1200),
        (30149901, 301499, 0, 1100),
    ];
    presets
        .into_iter()
        .map(|(good_id, item_id, gold, cash)| ShopCatalogEntry {
            good_id,
            item_id,
            name: catalog_data::item_display_name(item_id),
            desc: catalog_data::item_description(item_id),
            count: 7 * 86400,
            price_gold: gold,
            price_cash: cash,
            is_glacier: catalog_data::is_glacier_item(item_id),
            is_neon: catalog_data::is_neon_item(item_id),
            is_limited: catalog_data::is_glacier_item(item_id)
                || catalog_data::is_neon_item(item_id),
            ammo_plus_50: catalog_data::is_ammo_plus_50(item_id),
            tag: if catalog_data::is_glacier_item(item_id) {
                2
            } else {
                1
            },
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryItem {
    pub object_id: u32,
    pub item_id: u32,
    /// 1=Durable, 2=Temporary (count=yyMMddHHmm), 3=Permanent, 4=CafePC.
    pub equip: u8,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharaSlot {
    pub slot: u8,
    pub item_id: u32,
    pub object_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseItemKind {
    ChangeNick,
    ChangeClanName,
    FakeNick,
    FakeRank,
    NickColor,
    CrosshairColor,
    NickBorderColor,
    MuzzleFlashColor,
    ClanNameColor,
    ClanMarkPicker,
    StatReset,
    PbInspector,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClanMarkParts {
    pub back_color: u8,
    pub back_image: u8,
    pub shape_image: u8,
    pub shape_color: u8,
}

impl Default for ClanMarkParts {
    fn default() -> Self {
        Self {
            back_color: 7,
            back_image: 1,
            shape_image: 1,
            shape_color: 1,
        }
    }
}

impl ClanMarkParts {
    pub fn encode(self) -> u32 {
        ((self.back_color as u32) << 24)
            | ((self.back_image as u32) << 16)
            | ((self.shape_image as u32) << 8)
            | (self.shape_color as u32)
    }

    pub fn decode(logo: u32) -> Option<Self> {
        if logo == u32::MAX || logo == 0 {
            return None;
        }
        Some(Self {
            back_color: ((logo >> 24) & 0xff) as u8,
            back_image: ((logo >> 16) & 0xff) as u8,
            shape_image: ((logo >> 8) & 0xff) as u8,
            shape_color: (logo & 0xff) as u8,
        })
    }
}

#[derive(Debug, Clone)]
pub struct InspectorResult {
    pub target_nick: String,
    pub target_slot: u8,
    pub accessory: EquipPair,
    pub dino: EquipPair,
    pub spray: EquipPair,
    pub namecard: EquipPair,
    pub blocks: [EquipPair; 18],
}

#[derive(Debug, Clone)]
pub struct UseItemModalState {
    pub object_id: u32,
    pub item_id: u32,
    pub title: String,
    pub kind: UseItemKind,
    pub text_input: String,
    pub color_index: u8,
    pub fake_rank: u8,
    pub inspector_slot: u8,
    pub clan_mark: ClanMarkParts,
    pub availability_msg: Option<String>,
    pub feedback: Option<String>,
    pub busy: bool,
}

#[derive(Resource, Debug, Clone)]
pub struct InventoryState {
    pub owned_items: Vec<InventoryItem>,
    pub characters: Vec<CharaSlot>,
    pub active_battle_items: Vec<ActiveBattleItem>,
    pub search_query: String,
    pub category_tab: ItemTab,
    pub sub_filter: ItemFilter,
    pub sort_az: bool,
    pub selected_object_id: Option<u32>,
    pub team_preview: u8,
    pub use_modal: Option<UseItemModalState>,
    pub inspector_result: Option<InspectorResult>,
    pub feedback: Option<String>,
}

impl Default for InventoryState {
    fn default() -> Self {
        Self {
            owned_items: Vec::new(),
            characters: Vec::new(),
            active_battle_items: Vec::new(),
            search_query: String::new(),
            category_tab: ItemTab::Weapon,
            sub_filter: ItemFilter::All,
            sort_az: true,
            selected_object_id: None,
            team_preview: 0,
            use_modal: None,
            inspector_result: None,
            feedback: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ClanHighlight {
    pub nick: String,
    pub nick_color: u8,
    pub value: u32,
}

#[derive(Debug, Clone, Default)]
pub struct ClanInfo {
    pub id: u32,
    pub name: String,
    pub rank: u8,
    pub members: u8,
    pub max_players: u8,
    pub create_date: u32,
    pub logo: u32,
    pub name_color: u8,
    pub effects: u8,
    pub unit: u8,
    pub exp: u32,
    pub owner_id: u64,
    pub owner_nick: String,
    pub owner_rank: u8,
    pub info: String,
    pub news: String,
    pub join_permission: u8,
    pub rank_limit: u8,
    pub min_age: u8,
    pub max_age: u8,
    pub authority: u8,
    pub points: u32,
    pub wins: u32,
    pub loses: u32,
    pub matches: u32,
    pub clan_rank: u32,
    pub highlights: Vec<ClanHighlight>,
}

#[derive(Debug, Clone)]
pub struct ClanMember {
    pub player_id: u64,
    pub nick: String,
    pub rank: u8,
    pub access: u8,
    pub status_raw: u64,
    pub online_state: u8,
    pub wins: u32,
    pub loses: u32,
    pub nick_color: u8,
}

#[derive(Debug, Clone)]
pub struct ClanApplicant {
    pub player_id: u64,
    pub nick: String,
    pub rank: u8,
    pub invite_date: u32,
    pub kills: u32,
    pub deaths: u32,
    pub matches: u32,
    pub wins: u32,
    pub loses: u32,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ClanSummary {
    pub id: u32,
    pub name: String,
    pub logo: u32,
    pub info: String,
}

#[derive(Debug, Clone)]
pub struct ClanWarTeam {
    pub match_id: u16,
    pub squad: u8,
    pub state: u8,
    pub capacity: u8,
    pub count: u8,
}

#[derive(Debug, Clone)]
pub struct ClanWarMember {
    pub player_id: u64,
    pub rank: u8,
    pub seat: u8,
    pub nick: String,
}

#[derive(Debug, Clone, Default)]
pub struct ClanWarRoster {
    pub match_id: u16,
    pub channel_id: u8,
    pub server_id: u8,
    pub capacity: u8,
    pub count: u8,
    pub leader: u8,
    pub clan_name: String,
    pub local_seat: Option<u8>,
    pub members: Vec<ClanWarMember>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClanTab {
    #[default]
    Info,
    Members,
    BestPlayers,
    Browser,
    Applicants,
    Chat,
    ClanWar,
}

#[derive(Resource, Debug, Clone)]
pub struct ClanState {
    pub clan_id: u32,
    pub access: u8,
    pub info: Option<ClanInfo>,
    pub members: Vec<ClanMember>,
    pub applicants: Vec<ClanApplicant>,
    pub browser_list: Vec<ClanSummary>,
    pub chat_log: Vec<ChatLine>,
    pub best_players: Vec<ClanHighlight>,
    pub war_teams: Vec<ClanWarTeam>,
    pub war_roster: Option<ClanWarRoster>,
    pub active_tab: ClanTab,
    pub browser_search: String,
    pub member_search: String,
    pub create_name_draft: String,
    pub create_intro_draft: String,
    pub create_mark: ClanMarkParts,
    pub notice_draft: String,
    pub intro_draft: String,
    pub chat_draft: String,
    pub join_note_draft: String,
    pub create_modal_open: bool,
    pub feedback: Option<String>,
}

impl Default for ClanState {
    fn default() -> Self {
        Self {
            clan_id: 0,
            access: 0,
            info: None,
            members: Vec::new(),
            applicants: Vec::new(),
            browser_list: Vec::new(),
            chat_log: Vec::new(),
            best_players: Vec::new(),
            war_teams: Vec::new(),
            war_roster: None,
            active_tab: ClanTab::Info,
            browser_search: String::new(),
            member_search: String::new(),
            create_name_draft: String::new(),
            create_intro_draft: String::new(),
            create_mark: ClanMarkParts::default(),
            notice_draft: String::new(),
            intro_draft: String::new(),
            chat_draft: String::new(),
            join_note_draft: "Mohon izin bergabung ke klan!".to_string(),
            create_modal_open: false,
            feedback: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FriendInfo {
    pub list_index: u8,
    pub player_id: u64,
    pub nick: String,
    pub status: u32,
    pub rank: u8,
}

impl FriendInfo {
    /// Wire friend state nibble: 1=Sent, 2=Received, 3=Offline, 4=Online, 5=Lobby, 8=Room.
    pub fn state_code(&self) -> u8 {
        ((self.status >> 28) & 0x0f) as u8
    }
}

#[derive(Debug, Clone)]
pub struct NoteInfo {
    pub id: u32,
    pub sender_id: u64,
    pub note_type: u8,
    pub state: u8,
    pub days: u8,
    pub clan_id: u32,
    pub sender: String,
    pub text: String,
    pub clan_note: u16,
}

impl NoteInfo {
    pub fn is_unread(&self) -> bool {
        self.state == 1
    }
    pub fn is_gift(&self) -> bool {
        self.note_type == 2
    }
    pub fn is_clan_invite(&self) -> bool {
        self.note_type == 5 || self.note_type == 6
    }
    pub fn gift_good_id(&self) -> u32 {
        (self.sender_id & 0xffff_ffff) as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SocialTab {
    #[default]
    Friends,
    Requests,
    Notes,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct SocialState {
    pub friends: Vec<FriendInfo>,
    pub notes: Vec<NoteInfo>,
    pub whisper_target: String,
    pub active_tab: SocialTab,
    pub search_query: String,
    pub add_friend_nick: String,
    pub note_to_nick: String,
    pub note_text: String,
    pub compose_note_open: bool,
    pub feedback: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MissionSlotProgress {
    pub set_id: u8,
    pub current_card: u8,
    pub flags: [u16; 10],
    pub task_counts: HashMap<u8, u8>,
}

#[derive(Debug, Clone, Default)]
pub struct PlaytimeRewardProgress {
    pub minutes_played: u32,
    pub target_minutes: u32,
    pub reward_label: String,
    pub claimable: bool,
    pub claimed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProfileTab {
    #[default]
    Stats,
    Missions,
    Titles,
}

#[derive(Resource, Debug, Clone)]
pub struct ProfileMissionState {
    pub season: RecordStats,
    pub total: RecordStats,
    pub active_mission_slot: u8,
    pub mission_slots: [MissionSlotProgress; 4],
    pub title_flags: u64,
    pub equipped_titles: [u8; 3],
    pub unlocked_title_slots: u8,
    pub ribbon: u32,
    pub ensign: u32,
    pub medal: u32,
    pub master_medal: u32,
    pub selected_title_id: u8,
    pub selected_title_slot: u8,
    pub active_tab: ProfileTab,
    pub playtime: PlaytimeRewardProgress,
    pub feedback: Option<String>,
}

impl Default for ProfileMissionState {
    fn default() -> Self {
        Self {
            season: RecordStats::default(),
            total: RecordStats::default(),
            active_mission_slot: 0,
            mission_slots: std::array::from_fn(|_| MissionSlotProgress::default()),
            title_flags: 0,
            equipped_titles: [0, 0, 0],
            unlocked_title_slots: 1,
            ribbon: 0,
            ensign: 0,
            medal: 0,
            master_medal: 0,
            selected_title_id: 1,
            selected_title_slot: 0,
            active_tab: ProfileTab::Titles,
            playtime: PlaytimeRewardProgress {
                minutes_played: 0,
                target_minutes: 30,
                reward_label: "5.000 Gold + Quick Change 1 Hari".to_string(),
                claimable: false,
                claimed: false,
            },
            feedback: None,
        }
    }
}

impl ProfileMissionState {
    pub fn has_title(&self, id: u8) -> bool {
        if id == 0 || id > 63 {
            return false;
        }
        (self.title_flags & (1u64 << id)) != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GraphicsQuality {
    Lite,
    #[default]
    Standar,
    HD,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HudStyle {
    #[default]
    Gold,
    Neon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JoystickMode {
    #[default]
    Fixed,
    Floating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GyroMode {
    #[default]
    Off,
    Scope,
    Always,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct HudOffset {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileHudLayout {
    pub scale: f32,
    #[serde(default)]
    pub scales: HashMap<String, f32>,
    pub opacity: f32,
    #[serde(default)]
    pub opacities: HashMap<String, f32>,
    #[serde(default)]
    pub offsets: HashMap<String, HudOffset>,
    pub show_fire_left: bool,
    pub hud_style: HudStyle,
    #[serde(default)]
    pub hidden_ids: Vec<String>,
    pub joystick_mode: JoystickMode,
    pub auto_sprint: bool,
    pub walk_threshold: f32,
    pub stand_on_move: bool,
    pub touch_sensitivity: f32,
    pub gyro_mode: GyroMode,
    pub gyro_sensitivity: f32,
    pub gyro_invert_x: bool,
    pub gyro_invert_y: bool,
    pub gyro_swap_axes: bool,
    #[serde(default)]
    pub updated_at: u64,
}

impl Default for MobileHudLayout {
    fn default() -> Self {
        Self {
            scale: 1.0,
            scales: HashMap::new(),
            opacity: 0.88,
            opacities: HashMap::new(),
            offsets: HashMap::new(),
            show_fire_left: false,
            hud_style: HudStyle::Gold,
            hidden_ids: Vec::new(),
            joystick_mode: JoystickMode::Fixed,
            auto_sprint: false,
            walk_threshold: 0.6,
            stand_on_move: true,
            touch_sensitivity: 1.0,
            gyro_mode: GyroMode::Off,
            gyro_sensitivity: 1.2,
            gyro_invert_x: false,
            gyro_invert_y: false,
            gyro_swap_axes: false,
            updated_at: 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CacheManagerStats {
    pub bytes: u64,
    pub label: String,
    pub native_files: Option<u32>,
    pub confirm_clear_armed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Control,
    Video,
    Audio,
    Hud,
    Cache,
}

#[derive(Resource, Debug, Clone)]
pub struct GraphicsHudSettings {
    pub quality: GraphicsQuality,
    pub brightness: f32,
    pub mouse_sensitivity: f32,
    pub aim_sensitivity: f32,
    pub gyro_sensitivity: f32,
    pub master_volume: f32,
    pub bgm_volume: f32,
    pub sfx_volume: f32,
    pub sfx_on: bool,
    pub radio_message: bool,
    pub show_ally_nick: bool,
    pub crosshair_color_idx: usize,
    pub crosshair_type: u8,
    pub fov: f32,
    pub invert_mouse_y: bool,
    pub show_blood: bool,
    pub mobile_hud_layout: MobileHudLayout,
    pub hud_editor_open: bool,
    pub hud_dragging: bool,
    pub hud_selected_id: String,
    pub hud_panel_collapsed: bool,
    pub hud_reset_armed: bool,
    pub settings_open: bool,
    pub settings_tab: SettingsTab,
    pub cache_stats: CacheManagerStats,
    pub status_msg: Option<String>,
}

impl Default for GraphicsHudSettings {
    fn default() -> Self {
        Self {
            quality: GraphicsQuality::Standar,
            brightness: 0.55,
            mouse_sensitivity: 0.5,
            aim_sensitivity: 1.0,
            gyro_sensitivity: 1.2,
            master_volume: 0.85,
            bgm_volume: 0.65,
            sfx_volume: 0.9,
            sfx_on: true,
            radio_message: true,
            show_ally_nick: true,
            crosshair_color_idx: 0,
            crosshair_type: 1,
            fov: 72.0,
            invert_mouse_y: false,
            show_blood: true,
            mobile_hud_layout: MobileHudLayout::default(),
            hud_editor_open: false,
            hud_dragging: false,
            hud_selected_id: "joy".to_string(),
            hud_panel_collapsed: false,
            hud_reset_armed: false,
            settings_open: false,
            settings_tab: SettingsTab::Control,
            cache_stats: CacheManagerStats {
                bytes: 0,
                label: "Memeriksa...".to_string(),
                native_files: None,
                confirm_clear_armed: false,
            },
            status_msg: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct KillFeedEntry {
    pub killer_nick: String,
    pub killer_team: u8,
    pub victim_nick: String,
    pub victim_team: u8,
    pub weapon_name: String,
    pub headshot: bool,
    pub ttl_sec: f32,
}

#[derive(Debug, Clone, Default)]
pub struct ScoreboardRow {
    pub slot: u8,
    pub team: u8,
    pub nick: String,
    pub rank: u8,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub alive: bool,
    pub ping_ms: u32,
    pub is_bot: bool,
}

#[derive(Resource, Debug, Clone)]
pub struct MatchHudState {
    pub hp: u16,
    pub max_hp: u16,
    pub armor: u16,
    pub weapon_id: u32,
    pub weapon_name: String,
    pub ammo_clip: u16,
    pub ammo_reserve: u16,
    pub dual_mode_active: bool,
    pub scope_active: bool,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub headshots: u32,
    pub red_score: u32,
    pub blue_score: u32,
    pub round_number: u32,
    pub time_left_sec: f32,
    pub bomb_planted: bool,
    pub bomb_fuse_sec: f32,
    pub match_ended: bool,
    pub kill_feed: Vec<KillFeedEntry>,
    pub kill_banner: Option<String>,
    pub hitmarker_timer: f32,
    pub crosshair_color: u16,
    pub muzzle_color: u16,
    pub scoreboard_rows: Vec<ScoreboardRow>,
    pub scoreboard_open: bool,
    pub respawn_menu_open: bool,
    pub radio_open: bool,
    pub vote_kick_open: bool,
    pub pause_menu_open: bool,
    pub local_practice_mode: bool,
    pub active_vote_title: Option<String>,
    pub vote_yes_count: u8,
    pub vote_no_count: u8,
    pub match_ping_ms: Option<u32>,
    pub match_route_tag: String,
}

impl Default for MatchHudState {
    fn default() -> Self {
        Self {
            hp: 100,
            max_hp: 100,
            armor: 100,
            weapon_id: 104120,
            weapon_name: "P90 Silence Glacier".to_string(),
            ammo_clip: 50,
            ammo_reserve: 150,
            dual_mode_active: false,
            scope_active: false,
            kills: 0,
            deaths: 0,
            assists: 0,
            headshots: 0,
            red_score: 0,
            blue_score: 0,
            round_number: 1,
            time_left_sec: 600.0,
            bomb_planted: false,
            bomb_fuse_sec: 0.0,
            match_ended: false,
            kill_feed: Vec::new(),
            kill_banner: None,
            hitmarker_timer: 0.0,
            crosshair_color: 0,
            muzzle_color: 0,
            scoreboard_rows: Vec::new(),
            scoreboard_open: false,
            respawn_menu_open: false,
            radio_open: false,
            vote_kick_open: false,
            pause_menu_open: false,
            local_practice_mode: false,
            active_vote_title: None,
            vote_yes_count: 0,
            vote_no_count: 0,
            match_ping_ms: None,
            match_route_tag: "UDP/WS".to_string(),
        }
    }
}

/// Plugin registering `AppScreen` state and all shared UI/Net/Match state resources.
pub struct PbStatePlugin;

impl Plugin for PbStatePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<AppScreen>()
            .init_resource::<AccountState>()
            .init_resource::<LobbyState>()
            .init_resource::<RoomState>()
            .init_resource::<ShopState>()
            .init_resource::<InventoryState>()
            .init_resource::<ClanState>()
            .init_resource::<SocialState>()
            .init_resource::<ProfileMissionState>()
            .init_resource::<GraphicsHudSettings>()
            .init_resource::<MatchHudState>();
    }
}

/// Helper to check whether a player item ID is currently active as a battle buff (`1050`).
pub fn is_active_battle_buff(item: &InventoryItem) -> bool {
    catalog_data::equip_slot_of(item.item_id).is_none()
        && !catalog_data::is_interactive_use_item(item.item_id)
        && (item.equip == 2 || item.equip == 3)
}

/// Helper to check if an inventory item is equipped in `EquippedLoadout`.
pub fn is_item_equipped(loadout: &EquippedLoadout, item: &InventoryItem) -> bool {
    let pairs = loadout.to_18_pairs();
    pairs.iter().any(|p| {
        (p.object_id != 0 && p.object_id == item.object_id)
            || (p.item_id != 0 && p.item_id == item.item_id)
    }) || (loadout.dino.item_id == item.item_id && item.item_id != 0)
        || (loadout.spray.item_id == item.item_id && item.item_id != 0)
        || (loadout.namecard.item_id == item.item_id && item.item_id != 0)
        || (loadout.accessory.item_id == item.item_id && item.item_id != 0)
}

/// Helper to format integer with Indonesian dot grouping (e.g. `12.500`).
pub fn fmt_id(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(bytes.len() + bytes.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(b as char);
    }
    out
}

pub fn fmt_i32_id(n: i32) -> String {
    if n < 0 {
        format!("-{}", fmt_id((-n) as u64))
    } else {
        fmt_id(n as u64)
    }
}

/// Helper to convert `yyMMddHHmm` to readable Indonesian expiry text.
pub fn format_item_term(item: &InventoryItem) -> String {
    match item.equip {
        3 => "Permanen".to_string(),
        4 => "Warnet / Cafe PC".to_string(),
        2 => {
            let v = item.count;
            let yr = 2000 + (v / 100_000_000);
            let mo = (v / 1_000_000) % 100;
            let dy = (v / 10_000) % 100;
            let hr = (v / 100) % 100;
            let mi = v % 100;
            format!("Aktif s.d. {dy:02}/{mo:02}/{yr} {hr:02}:{mi:02}")
        }
        1 => {
            if catalog_data::is_activatable_equipment(item.item_id)
                || (catalog_data::item_class(item.item_id) == 16 && item.count >= 3600)
            {
                let days = item.count / 86400;
                if days > 0 {
                    format!("Belum dipakai ({days} Hari)")
                } else {
                    let hrs = (item.count / 3600).max(1);
                    format!("Belum dipakai ({hrs} Jam)")
                }
            } else {
                format!("Jumlah: {}x", item.count.max(1))
            }
        }
        _ => format!("{}x", item.count),
    }
}

/// Keep track of `HashSet` usage cleanly if needed by UI/Net callers.
#[allow(dead_code)]
pub fn _owned_item_ids(items: &[InventoryItem]) -> HashSet<u32> {
    items.iter().map(|i| i.item_id).collect()
}
