use crate::models::{
    FriendModel, PlayerBattlepass, PlayerBonus, PlayerCharacters, PlayerCompetitive, PlayerConfig,
    PlayerEquipment, PlayerEvent, PlayerInventory, PlayerMissions, PlayerReport, PlayerStatistic,
    PlayerTitles, QuickstartModel,
};
use crate::rank::{is_staff_rank, resolve_rank, NO_FAKE_RANK};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const ACCESS_BANNED: i32 = -1;
pub const ACCESS_NORMAL: i32 = 0;
pub const ACCESS_VIP: i32 = 2;
pub const ACCESS_MODERATOR: i32 = 50;
pub const ACCESS_GAME_MASTER: i32 = 100;

pub fn is_defined_access(v: i32) -> bool {
    matches!(
        v,
        ACCESS_BANNED | ACCESS_NORMAL | ACCESS_VIP | ACCESS_MODERATOR | ACCESS_GAME_MASTER
    )
}

/// Encodes `u32` `[channel, room, server, clanMatch]`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountStatus {
    pub channel_id: u8,
    pub room_id: u8,
    pub server_id: u8,
    pub clan_match_id: u8,
}

impl AccountStatus {
    pub fn buffer(&self) -> u32 {
        u32::from(self.channel_id)
            | (u32::from(self.room_id) << 8)
            | (u32::from(self.server_id) << 16)
            | (u32::from(self.clan_match_id) << 24)
    }

    pub fn set_data(&mut self, v: u32) {
        self.channel_id = (v & 0xff) as u8;
        self.room_id = ((v >> 8) & 0xff) as u8;
        self.server_id = ((v >> 16) & 0xff) as u8;
        self.clan_match_id = ((v >> 24) & 0xff) as u8;
    }

    pub fn reset(&mut self) -> bool {
        let before = self.buffer();
        self.set_data(0xffff_ffff);
        before != 0xffff_ffff
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClanModel {
    pub id: i32,
    pub rank: i32,
    pub exp: i32,
    pub name: String,
    pub owner_id: i64,
    pub logo: u32,
    pub name_color: i32,
    pub effect: i32,
    pub unit: i32,
}

impl Default for ClanModel {
    fn default() -> Self {
        Self {
            id: 0,
            rank: 0,
            exp: 0,
            name: String::new(),
            owner_id: 0,
            logo: 0xffff_ffff,
            name_color: 0,
            effect: 0,
            unit: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Account {
    pub player_id: i64,
    pub username: String,
    pub password: String,
    pub email: String,
    pub age: i32,
    pub nickname: String,
    pub nick_color: i32,
    pub rank: i32,
    pub exp: i32,
    pub gold: i32,
    pub cash: i32,
    pub cafe_pc: i32,
    pub access: i32,
    pub is_online: bool,
    pub clan_id: i32,
    pub clan_access: i32,
    pub clan_date: u32,
    pub effects: u64,
    pub last_rank_up_date: u32,
    pub ban_object_id: i64,
    pub ribbon: i32,
    pub ensign: i32,
    pub medal: i32,
    pub master_medal: i32,
    pub tags: i32,
    pub inventory_plus: i32,
    pub country_flags: i32,
    pub ip4_address: String,
    pub mac_address: String,
    pub token: String,
    pub status: AccountStatus,

    // Game-side runtime state
    pub server_id: i32,
    pub channel_id: i32,
    pub slot_id: i32,
    pub room_id: Option<u32>,
    pub session_id: u32,
    pub last_room_page: i32,
    pub last_player_page: i32,
    pub mission_card_bootstrap: i32,
    pub loaded_shop: bool,
    pub shop_catalog_ver: i32,
    pub find_clan_id: i32,
    pub find_player: String,
    pub clan: ClanModel,
    pub hide_gm_color: bool,
    pub anti_kick_gm: bool,
    pub refresh_lobby_info: bool,
    pub update_seasonpass: bool,
    pub last: HashMap<String, DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub last_login_date: DateTime<Utc>,
    pub auth_side: bool,
    pub is_bot_sim: bool,

    pub config: PlayerConfig,
    pub my_configs_loaded: bool,
    pub bonus: PlayerBonus,
    pub event: PlayerEvent,
    pub title: PlayerTitles,
    pub inventory: PlayerInventory,
    pub statistic: PlayerStatistic,
    pub character: PlayerCharacters,
    pub equipment: PlayerEquipment,
    pub friends: Vec<FriendModel>,
    pub quickjoins: Vec<QuickstartModel>,
    pub mission: PlayerMissions,
    pub report: PlayerReport,
    pub battlepass: PlayerBattlepass,
    pub competitive: PlayerCompetitive,
}

impl Default for Account {
    fn default() -> Self {
        Self::new(Utc::now())
    }
}

impl Account {
    pub fn new(now: DateTime<Utc>) -> Self {
        Self {
            player_id: 0,
            username: String::new(),
            password: String::new(),
            email: String::new(),
            age: 0,
            nickname: String::new(),
            nick_color: 0,
            rank: 0,
            exp: 0,
            gold: 0,
            cash: 0,
            cafe_pc: 0,
            access: 0,
            is_online: false,
            clan_id: 0,
            clan_access: 0,
            clan_date: 0,
            effects: 0,
            last_rank_up_date: 0,
            ban_object_id: 0,
            ribbon: 0,
            ensign: 0,
            medal: 0,
            master_medal: 0,
            tags: 0,
            inventory_plus: 0,
            country_flags: 0,
            ip4_address: String::new(),
            mac_address: String::new(),
            token: String::new(),
            status: AccountStatus::default(),
            server_id: -1,
            channel_id: -1,
            slot_id: -1,
            room_id: None,
            session_id: 0,
            last_room_page: 0,
            last_player_page: 0,
            mission_card_bootstrap: 0,
            loaded_shop: false,
            shop_catalog_ver: 0,
            find_clan_id: 0,
            find_player: String::new(),
            clan: ClanModel::default(),
            hide_gm_color: false,
            anti_kick_gm: false,
            refresh_lobby_info: false,
            update_seasonpass: false,
            last: HashMap::new(),
            created_at: now,
            last_login_date: now,
            auth_side: false,
            is_bot_sim: false,
            config: PlayerConfig::default(),
            my_configs_loaded: false,
            bonus: PlayerBonus::default(),
            event: PlayerEvent::default(),
            title: PlayerTitles::default(),
            inventory: PlayerInventory::default(),
            statistic: PlayerStatistic::default(),
            character: PlayerCharacters::default(),
            equipment: PlayerEquipment::default(),
            friends: Vec::new(),
            quickjoins: Vec::new(),
            mission: PlayerMissions::default(),
            report: PlayerReport::default(),
            battlepass: PlayerBattlepass::default(),
            competitive: PlayerCompetitive::default(),
        }
    }

    pub fn last_at(&self, k: &str) -> DateTime<Utc> {
        self.last.get(k).copied().unwrap_or(self.created_at)
    }

    pub fn touch(&mut self, k: impl Into<String>, now: DateTime<Utc>) {
        self.last.insert(k.into(), now);
    }

    pub fn duration_since(&self, k: &str, now: DateTime<Utc>) -> f64 {
        let dur = now.signed_duration_since(self.last_at(k));
        dur.num_milliseconds() as f64 / 1000.0
    }

    pub fn get_rank(&self) -> i32 {
        let fake = self.bonus.fake_rank;
        let _ = NO_FAKE_RANK;
        resolve_rank(self.rank, fake)
    }

    pub fn get_display_rank(&self) -> i32 {
        self.get_rank()
    }

    pub fn auth_level(&self) -> i32 {
        if self.access == ACCESS_BANNED {
            return ACCESS_BANNED;
        }
        if self.access >= ACCESS_GAME_MASTER {
            return ACCESS_GAME_MASTER;
        }
        if self.access >= ACCESS_MODERATOR {
            return ACCESS_MODERATOR;
        }
        match self.rank {
            53 => {
                if self.auth_side {
                    ACCESS_NORMAL
                } else {
                    ACCESS_GAME_MASTER
                }
            }
            54 => {
                if self.auth_side {
                    ACCESS_NORMAL
                } else {
                    ACCESS_MODERATOR
                }
            }
            58 => ACCESS_GAME_MASTER,
            59 => ACCESS_MODERATOR,
            _ => ACCESS_NORMAL,
        }
    }

    pub fn is_gm(&self) -> bool {
        self.auth_level() > ACCESS_NORMAL
    }

    pub fn use_chat_gm(&self, hide_gm_color: bool) -> bool {
        if hide_gm_color {
            return false;
        }
        matches!(self.rank, 53 | 54 | 58 | 59) || is_staff_rank(self.rank)
    }

    pub fn next_chara_slot(&self) -> i32 {
        let used: HashSet<i32> = self.character.characters.iter().map(|c| c.slot).collect();
        let mut s = 0;
        while used.contains(&s) {
            s += 1;
        }
        s
    }
}
