use crate::items::ItemsModel;
use crate::rank::{cs_floor_int, NO_FAKE_RANK};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const MISSION_SLOTS: usize = 4;
pub const MISSION_PROGRESS_SIZE: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerEquipment {
    pub weapon_primary: i32,
    pub weapon_secondary: i32,
    pub weapon_melee: i32,
    pub weapon_explosive: i32,
    pub weapon_special: i32,
    pub chara_red_id: i32,
    pub chara_blue_id: i32,
    pub part_head: i32,
    pub part_face: i32,
    pub part_jacket: i32,
    pub part_pocket: i32,
    pub part_glove: i32,
    pub part_belt: i32,
    pub part_holster: i32,
    pub part_skin: i32,
    pub dino_item: i32,
    pub beret_item: i32,
    pub accessory_id: i32,
    pub spray_id: i32,
    pub name_card_id: i32,
    pub emoticons: [i32; 6],
}

impl Default for PlayerEquipment {
    fn default() -> Self {
        Self {
            weapon_primary: 103004,
            weapon_secondary: 202022,
            weapon_melee: 301012,
            weapon_explosive: 407001,
            weapon_special: 508002,
            chara_red_id: 601001,
            chara_blue_id: 602002,
            part_head: 0,
            part_face: 0,
            part_jacket: 0,
            part_pocket: 0,
            part_glove: 0,
            part_belt: 0,
            part_holster: 0,
            part_skin: 0,
            dino_item: 1500511,
            beret_item: 0,
            accessory_id: 0,
            spray_id: 0,
            name_card_id: 0,
            emoticons: [0; 6],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerBonus {
    pub bonuses: i32,
    pub crosshair_color: i32,
    pub free_pass: i32,
    pub fake_rank: i32,
    pub fake_nick: String,
    pub muzzle_color: i32,
    pub nick_border_color: i32,
}

impl Default for PlayerBonus {
    fn default() -> Self {
        Self {
            bonuses: 0,
            crosshair_color: 4,
            free_pass: 0,
            fake_rank: NO_FAKE_RANK,
            fake_nick: String::new(),
            muzzle_color: 0,
            nick_border_color: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerConfig {
    pub config: i32,
    pub show_blood: i32,
    pub crosshair: i32,
    pub hand_position: i32,
    pub audio_sfx: i32,
    pub audio_bgm: i32,
    pub audio_enable: i32,
    pub sensitivity: i32,
    pub point_of_view: i32,
    pub invert_mouse: i32,
    pub enable_invite_msg: i32,
    pub enable_whisper_msg: i32,
    pub macro_flags: i32,
    pub macro1: String,
    pub macro2: String,
    pub macro3: String,
    pub macro4: String,
    pub macro5: String,
    pub nations: i32,
    pub keyboard_keys: [u8; 240],
}

impl Default for PlayerConfig {
    fn default() -> Self {
        Self {
            config: 55,
            show_blood: 11,
            crosshair: 2,
            hand_position: 0,
            audio_sfx: 100,
            audio_bgm: 60,
            audio_enable: 7,
            sensitivity: 50,
            point_of_view: 80,
            invert_mouse: 0,
            enable_invite_msg: 0,
            enable_whisper_msg: 0,
            macro_flags: 31,
            macro1: String::new(),
            macro2: String::new(),
            macro3: String::new(),
            macro4: String::new(),
            macro5: String::new(),
            nations: 0,
            keyboard_keys: [0u8; 240],
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerEvent {
    pub last_visit_check_day: i32,
    pub last_visit_seq_type: i32,
    pub last_visit_date: u32,
    pub last_xmas_date: u32,
    pub last_playtime_date: u32,
    pub last_playtime_value: i32,
    pub last_playtime_finish: i32,
    pub last_login_date: u32,
    pub last_quest_date: u32,
    pub last_quest_finish: i32,
    pub current_playtime_event_id: i32,
    pub playtime_completed_levels: String,
    pub last_visit_reward_day: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerTitles {
    pub equiped1: i32,
    pub equiped2: i32,
    pub equiped3: i32,
    pub flags: u64,
    pub slots: i32,
}

impl Default for PlayerTitles {
    fn default() -> Self {
        Self {
            equiped1: 0,
            equiped2: 0,
            equiped3: 0,
            flags: 0,
            slots: 1,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuickstartModel {
    pub map_id: i32,
    pub rule: i32,
    pub stage_options: i32,
    pub match_type: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerBattlepass {
    pub battlepass_id: i32,
    pub battlepass_premium_level: i32,
    pub battlepass_normal_level: i32,
    pub have_premium: bool,
    pub earned_points: i32,
    pub daily_points: i32,
    pub last_record: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerCompetitive {
    pub level: i32,
    pub points: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerReport {
    pub ticket_count: i32,
    pub reported_count: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionSlot {
    pub card_set_id: i32,
    pub current_card: i32,
    pub progress: [u8; MISSION_PROGRESS_SIZE],
}

impl Default for MissionSlot {
    fn default() -> Self {
        Self {
            card_set_id: 0,
            current_card: 0,
            progress: [0u8; MISSION_PROGRESS_SIZE],
        }
    }
}

impl MissionSlot {
    pub fn is_empty(&self) -> bool {
        self.card_set_id == 0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerMissions {
    pub actual_mission: usize,
    pub selected_card: bool,
    pub slots: [MissionSlot; MISSION_SLOTS],
}

impl PlayerMissions {
    pub fn at(&self, i: usize) -> &MissionSlot {
        self.slots.get(i).unwrap_or(&self.slots[0])
    }

    pub fn at_mut(&mut self, i: usize) -> &mut MissionSlot {
        if i < MISSION_SLOTS {
            &mut self.slots[i]
        } else {
            &mut self.slots[0]
        }
    }

    pub fn current(&self) -> &MissionSlot {
        self.at(self.actual_mission)
    }

    pub fn current_mut(&mut self) -> &mut MissionSlot {
        let idx = self.actual_mission;
        self.at_mut(idx)
    }

    pub fn owns_card_set(&self, id: i32) -> bool {
        id > 0 && self.slots.iter().any(|s| s.card_set_id == id)
    }

    pub fn find_free_slot(&self) -> Option<usize> {
        self.slots.iter().position(MissionSlot::is_empty)
    }

    pub fn first_owned_slot(&self) -> usize {
        self.slots
            .iter()
            .position(|s| !s.is_empty())
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CharacterModel {
    pub object_id: i64,
    pub id: i32,
    pub slot: i32,
    pub name: String,
    pub create_date: u32,
    pub play_time: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerCharacters {
    pub characters: Vec<CharacterModel>,
}

impl PlayerCharacters {
    pub fn get_character(&self, id: i32) -> Option<&CharacterModel> {
        self.characters.iter().find(|c| c.id == id)
    }

    pub fn get_character_mut(&mut self, id: i32) -> Option<&mut CharacterModel> {
        self.characters.iter_mut().find(|c| c.id == id)
    }

    pub fn get_character_slot(&self, slot: i32) -> Option<&CharacterModel> {
        self.characters.iter().find(|c| c.slot == slot)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerInventory {
    pub items: Vec<ItemsModel>,
}

impl PlayerInventory {
    pub fn get_item(&self, id: i32) -> Option<&ItemsModel> {
        self.items.iter().find(|it| it.id == id)
    }

    pub fn get_item_mut(&mut self, id: i32) -> Option<&mut ItemsModel> {
        self.items.iter_mut().find(|it| it.id == id)
    }

    pub fn get_item_by_object(&self, object_id: i64) -> Option<&ItemsModel> {
        self.items.iter().find(|it| it.object_id == object_id)
    }

    pub fn get_item_by_object_mut(&mut self, object_id: i64) -> Option<&mut ItemsModel> {
        self.items.iter_mut().find(|it| it.object_id == object_id)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FriendModel {
    pub player_id: i64,
    pub object_id: i64,
    pub state: i32,
    pub removed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerMessage {
    pub object_id: i64,
    pub owner_id: i64,
    pub sender_id: i64,
    pub sender_name: String,
    pub clan_id: i32,
    pub clan_note: i32,
    pub text: String,
    pub msg_type: i32,
    pub state: i32,
    pub expire_date: i64,
}

pub type Stat = HashMap<String, i32>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatKind {
    Basic,
    Season,
    Clan,
    Daily,
    Weapon,
    Acemode,
    Battlecup,
    Mercenary,
}

impl StatKind {
    pub const ALL: [StatKind; 8] = [
        StatKind::Basic,
        StatKind::Season,
        StatKind::Clan,
        StatKind::Daily,
        StatKind::Weapon,
        StatKind::Acemode,
        StatKind::Mercenary,
        StatKind::Battlecup,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            StatKind::Basic => "basic",
            StatKind::Season => "season",
            StatKind::Clan => "clan",
            StatKind::Daily => "daily",
            StatKind::Weapon => "weapon",
            StatKind::Acemode => "acemode",
            StatKind::Battlecup => "battlecup",
            StatKind::Mercenary => "mercenary",
        }
    }
}

pub fn stat_fields(k: StatKind) -> &'static [&'static str] {
    match k {
        StatKind::Basic | StatKind::Season => &[
            "matches",
            "matchWins",
            "matchLoses",
            "matchDraws",
            "killsCount",
            "deathsCount",
            "headshotsCount",
            "assistsCount",
            "escapesCount",
            "mvpCount",
            "totalMatchesCount",
            "totalKillsCount",
        ],
        StatKind::Clan => &["matches", "matchWins", "matchLoses"],
        StatKind::Daily => &[
            "matches",
            "matchWins",
            "matchLoses",
            "matchDraws",
            "killsCount",
            "deathsCount",
            "headshotsCount",
            "expGained",
            "pointGained",
            "playtime",
        ],
        StatKind::Weapon => &[
            "assaultKills",
            "assaultDeaths",
            "smgKills",
            "smgDeaths",
            "sniperKills",
            "sniperDeaths",
            "machinegunKills",
            "machinegunDeaths",
            "shotgunKills",
            "shotgunDeaths",
            "shieldKills",
            "shieldDeaths",
        ],
        StatKind::Acemode => &[
            "matches",
            "matchWins",
            "matchLoses",
            "kills",
            "deaths",
            "headshots",
            "assists",
            "escapes",
            "winstreaks",
        ],
        StatKind::Battlecup => &[
            "matches",
            "matchWins",
            "matchLoses",
            "killsCount",
            "deathsCount",
            "headshotsCount",
            "assistsCount",
            "escapesCount",
            "averageDamage",
            "playTime",
        ],
        StatKind::Mercenary => &[
            "matches",
            "matchWins",
            "matchLoses",
            "dropsCount",
            "killsCount",
            "deathsCount",
            "headshotsCount",
            "assistsCount",
        ],
    }
}

pub fn new_stat(k: StatKind) -> Stat {
    let fields = stat_fields(k);
    let mut m = HashMap::with_capacity(fields.len());
    for &f in fields {
        m.insert(f.to_string(), 0);
    }
    m
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerStatistic {
    pub basic: Stat,
    pub season: Stat,
    pub clan: Stat,
    pub daily: Stat,
    pub weapon: Stat,
    pub acemode: Stat,
    pub battlecup: Stat,
    pub mercenary: Stat,
}

impl PlayerStatistic {
    pub fn by_kind(&self, k: StatKind) -> &Stat {
        match k {
            StatKind::Basic => &self.basic,
            StatKind::Season => &self.season,
            StatKind::Clan => &self.clan,
            StatKind::Daily => &self.daily,
            StatKind::Weapon => &self.weapon,
            StatKind::Acemode => &self.acemode,
            StatKind::Battlecup => &self.battlecup,
            StatKind::Mercenary => &self.mercenary,
        }
    }

    pub fn by_kind_mut(&mut self, k: StatKind) -> &mut Stat {
        match k {
            StatKind::Basic => &mut self.basic,
            StatKind::Season => &mut self.season,
            StatKind::Clan => &mut self.clan,
            StatKind::Daily => &mut self.daily,
            StatKind::Weapon => &mut self.weapon,
            StatKind::Acemode => &mut self.acemode,
            StatKind::Battlecup => &mut self.battlecup,
            StatKind::Mercenary => &mut self.mercenary,
        }
    }

    pub fn set_by_kind(&mut self, k: StatKind, s: Stat) {
        *self.by_kind_mut(k) = s;
    }
}

pub fn bc_win_ratio(b: Option<&Stat>) -> i32 {
    let Some(b) = b else {
        return 0;
    };
    let wins = b.get("matchWins").copied().unwrap_or(0);
    let matches = b.get("matches").copied().unwrap_or(0);
    let loses = b.get("matchLoses").copied().unwrap_or(0);
    if wins <= 0 && matches <= 0 {
        return 0;
    }
    let denom = (wins + loses) as f64;
    cs_floor_int(((wins * 100) as f64 + 0.5) / denom)
}

pub fn bc_kd_ratio(b: Option<&Stat>) -> i32 {
    let Some(b) = b else {
        return 0;
    };
    let hs = b.get("headshotsCount").copied().unwrap_or(0);
    let kills = b.get("killsCount").copied().unwrap_or(0);
    let deaths = b.get("deathsCount").copied().unwrap_or(0);
    if hs <= 0 && kills <= 0 {
        return 0;
    }
    let denom = (kills + deaths) as f64;
    cs_floor_int(((kills * 100) as f64 + 0.5) / denom)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PCCafeModel {
    pub cafe_type: i32,
    pub exp_up: i32,
    pub point_up: i32,
    pub rewards: Vec<ItemsModel>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventQuestModel {
    pub begin_date: i64,
    pub ended_date: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventLoginModel {
    pub id: i32,
    pub begin_date: i64,
    pub ended_date: i64,
    pub name: String,
    pub period: bool,
    pub priority: bool,
    pub goods: Vec<i32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VisitBox {
    pub reward1: i32,
    pub reward2: i32,
    pub is_both_reward: bool,
    pub reward_count: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventVisitModel {
    pub id: i32,
    pub begin_date: i64,
    pub ended_date: i64,
    pub title: String,
    pub checks: i32,
    pub boxes: Vec<VisitBox>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventXmasModel {
    pub begin_date: i64,
    pub ended_date: i64,
    pub good_id: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BattlePassCard {
    pub number: i32,
    pub required_exp: i32,
    pub normal_card: i32,
    pub premium_card_a: i32,
    pub premium_card_b: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BattlePassSeason {
    pub season_id: String,
    pub season_enabled: i32,
    pub max_daily_points: i32,
    pub enabled_for_free: bool,
    pub enabled_for_premium: bool,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub price: String,
    pub cards: Vec<BattlePassCard>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MissionCardAwards {
    pub id: i32,
    pub card: i32,
    pub ensign: i32,
    pub medal: i32,
    pub ribbon: i32,
    pub exp: i32,
    pub gold: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MissionAwards {
    pub id: i32,
    pub master_medal: i32,
    pub exp: i32,
    pub gold: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RandomBoxItem {
    pub index: i32,
    pub goods_id: i32,
    pub percent: i32,
    pub special: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RandomBoxModel {
    pub items_count: i32,
    pub min_percent: i32,
    pub max_percent: i32,
    pub items: Vec<RandomBoxItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MissionCardModel {
    pub mission_id: i32,
    pub card_basic_id: i32,
    pub mission_basic_id: i32,
    pub array_idx: i32,
    pub flag: i32,
    pub mission_limit: i32,
    pub mission_type: i32,
    pub map_id: i32,
    pub weapon_req: i32,
    pub weapon_req_id: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MissionItem {
    pub mission_id: i32,
    pub item: ItemsModel,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BattleRewardGroup {
    pub reward_type: String,
    pub percentage: i32,
    pub rewards: Vec<i32>,
}
