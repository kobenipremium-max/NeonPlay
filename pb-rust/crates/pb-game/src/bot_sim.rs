use crate::channel::Channel;
use crate::db_worker::AccountHandle;
use crate::game_server::GameManager;
use crate::room_model::{
    Room, RoomServices, ROOM_COND_ANNIHILATION, ROOM_COND_ACE, ROOM_COND_BOMB,
    ROOM_COND_DEATH_MATCH, ROOM_COND_TUTORIAL, ROOM_STATE_BATTLE, ROOM_STATE_READY,
    SLOT_STATE_BATTLE, SLOT_STATE_EMPTY, SLOT_STATE_NORMAL, SLOT_STATE_READY, TEAM_CT, TEAM_FR,
};
use crate::room_packets::slot_one_info_ack;
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use pb_shared::Account;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::task::AbortHandle;
use tracing::info;

pub const BOT_BASE_PLAYER_ID: i64 = 900_001;
pub const BOT_TICK_INTERVAL: Duration = Duration::from_secs(2);

pub const PRO_CLAN_TAGS: &[&str] = &[
    "RRQ", "EVOS", "BTR", "ONIC", "NXL", "XCN", "AURA", "AE", "DG", "GEEK", "BOOM", "PRX", "T1",
    "IDN", "KINGS", "ELITE", "GARUDA", "DELTA", "VIPER", "NOVA",
];

pub const PRO_HANDLES: &[&str] = &[
    "Vyn", "Kage", "Zuxxy", "Sanz", "Sys", "Hades", "Rex", "Putar", "Maut", "Raze", "Kuro", "Zero",
    "Blaze", "Valk", "Fury", "Nero", "Cobra", "Razor", "Apex", "Rival", "Ghost", "Nova", "Sniper",
    "Rush", "Mamba", "Tyson", "Wick", "Alucard", "Ryu", "Kael", "Bara", "Raka", "Dimas", "Bayu",
    "Rizky", "Fajar", "Zaki", "Aldi", "Rama", "Gibran",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BotMapSpec {
    pub map_id: i32,
    pub name: &'static str,
}

pub const PRO_DEATHMATCH_MAPS: &[BotMapSpec] = &[
    BotMapSpec { map_id: 4, name: "M. Station" },
    BotMapSpec { map_id: 7, name: "Burning Hall" },
    BotMapSpec { map_id: 2, name: "Red Rock" },
    BotMapSpec { map_id: 3, name: "Old Library" },
    BotMapSpec { map_id: 12, name: "Down Town" },
    BotMapSpec { map_id: 1, name: "Port Acaba" },
    BotMapSpec { map_id: 5, name: "Midnight Zone" },
    BotMapSpec { map_id: 11, name: "Eastern Road" },
    BotMapSpec { map_id: 20, name: "Desert Camp" },
    BotMapSpec { map_id: 23, name: "Supply Base" },
    BotMapSpec { map_id: 36, name: "Metro" },
    BotMapSpec { map_id: 22, name: "Face Rock" },
    BotMapSpec { map_id: 29, name: "Two Towers" },
    BotMapSpec { map_id: 69, name: "Battle Ship" },
];

pub const PRO_BOMB_MAPS: &[BotMapSpec] = &[
    BotMapSpec { map_id: 12, name: "Down Town" },
    BotMapSpec { map_id: 13, name: "Luxville" },
    BotMapSpec { map_id: 14, name: "Blow City" },
    BotMapSpec { map_id: 15, name: "Storm Tube" },
    BotMapSpec { map_id: 19, name: "Sentry Base" },
    BotMapSpec { map_id: 24, name: "Sand Storm" },
    BotMapSpec { map_id: 25, name: "Shopping Center" },
    BotMapSpec { map_id: 43, name: "Out Post" },
    BotMapSpec { map_id: 44, name: "Hospital" },
    BotMapSpec { map_id: 45, name: "Down Town II" },
    BotMapSpec { map_id: 46, name: "Cargo Ship" },
    BotMapSpec { map_id: 47, name: "Airport" },
    BotMapSpec { map_id: 48, name: "Safe House" },
];

pub const PRO_DM_ROOM_TITLES: &[&str] = &[
    "M. Station Gas 8v8",
    "Burning Hall No Baper",
    "Red Rock Full Cash",
    "Publik Santai | Auto Gas",
    "Adu Aim Kepala + SG",
    "Scrim Clan Pro Lobby",
    "Pemanasan Turnamen PB",
    "Latihan Mekanik Pro",
    "No Cheater | Gas Terus",
    "Full Cash Room | Masuk!",
    "Sniper Only Pro",
    "Shotgun M1887 Only",
];

pub const PRO_BOMB_ROOM_TITLES: &[&str] = &[
    "Luxville Bomb 5v5 Pro",
    "Downtown Bomb Scrim",
    "Blow City No Baper",
    "Midtown Bomb Tournament",
    "Sand Storm 5v5 Gas",
    "Safe House Pro Bomb",
    "Storm Tube Competitive",
];

#[derive(Debug, Clone, Serialize)]
pub struct SimChannelStat {
    #[serde(rename = "serverId")]
    pub server_id: i32,
    #[serde(rename = "channelId")]
    pub channel_id: i32,
    pub players: i32,
    pub lobby: i32,
    pub rooms: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SimStatsInfo {
    pub enabled: bool,
    #[serde(rename = "botPlayers")]
    pub bot_players: i32,
    #[serde(rename = "realPlayers")]
    pub real_players: i32,
    #[serde(rename = "totalOnline")]
    pub total_online: i32,
    #[serde(rename = "activeRooms")]
    pub active_rooms: i32,
    #[serde(rename = "battleRooms")]
    pub battle_rooms: i32,
    #[serde(rename = "waitingRooms")]
    pub waiting_rooms: i32,
    pub goroutines: i32,
    #[serde(rename = "numCpu")]
    pub num_cpu: i32,
    #[serde(rename = "heapAllocMb")]
    pub heap_alloc_mb: f64,
    #[serde(rename = "sysMemMb")]
    pub sys_mem_mb: f64,
    #[serde(rename = "numGc")]
    pub num_gc: u32,
    pub channels: Vec<SimChannelStat>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SimBotRosterEntry {
    pub slot: i32,
    pub team: i32,
    pub name: String,
}

struct BotRoomMeta {
    #[allow(dead_code)]
    ch_key: String,
    started_at: Instant,
}

struct BotSimState {
    rng: StdRng,
    bots: Vec<AccountHandle>,
    by_ch: HashMap<String, Vec<AccountHandle>>,
    rooms: HashMap<u32, BotRoomMeta>,
}

pub struct BotSim {
    mgr: Arc<GameManager>,
    state: Mutex<BotSimState>,
    loop_abort: Mutex<Option<AbortHandle>>,
}

impl BotSim {
    pub fn bot_count(&self) -> usize {
        self.state.lock().bots.len()
    }

    pub fn stop(&self) {
        if let Some(abort) = self.loop_abort.lock().take() {
            abort.abort();
        }
    }

    pub fn start_new(mgr: Arc<GameManager>, count: usize) -> Option<Arc<Self>> {
        if count == 0 {
            return None;
        }
        let mut rng = StdRng::from_entropy();

        #[derive(Clone, Copy)]
        struct TargetSpec {
            server_id: i32,
            ch_id: i32,
            weight: i32,
        }
        let mut targets: Vec<TargetSpec> = Vec::new();
        let mut total_weight = 0i32;

        let chs_srv1 = mgr.channels_for_server(1);
        let mut active_srv1: Vec<Arc<Channel>> = chs_srv1
            .iter()
            .filter(|ch| ch.channel_type != 4 && matches!(ch.id, 0 | 5 | 9))
            .cloned()
            .collect();
        if active_srv1.len() < 2 {
            active_srv1 = chs_srv1
                .into_iter()
                .filter(|ch| ch.channel_type != 4)
                .collect();
        }
        for ch in active_srv1 {
            let w = 100;
            targets.push(TargetSpec {
                server_id: 1,
                ch_id: ch.id,
                weight: w,
            });
            total_weight += w;
        }
        for ch in mgr.channels_for_server(2) {
            if ch.channel_type == 4 || ch.id >= 5 {
                continue;
            }
            let w = 100;
            targets.push(TargetSpec {
                server_id: 2,
                ch_id: ch.id,
                weight: w,
            });
            total_weight += w;
        }
        if targets.is_empty() {
            for (_sid, list) in mgr.all_channels_grouped() {
                for ch in list {
                    targets.push(TargetSpec {
                        server_id: ch.server_id,
                        ch_id: ch.id,
                        weight: 30,
                    });
                    total_weight += 30;
                }
            }
        }
        if targets.is_empty() || total_weight == 0 {
            return None;
        }

        let mut alloc = vec![0usize; targets.len()];
        let mut assigned = 0usize;
        for (i, t) in targets.iter().enumerate() {
            let n = (count * (t.weight as usize)) / (total_weight as usize);
            alloc[i] = n;
            assigned += n;
        }
        let mut idx_wrap = 0usize;
        while assigned < count {
            alloc[idx_wrap] += 1;
            assigned += 1;
            idx_wrap = (idx_wrap + 1) % targets.len();
        }

        let primary_weapons = [
            103063, 103147, 103148, 103251, 103279, 103226, 118065, 104227, 105118, 105123,
            105033, 106005,
        ];
        let secondary_weapons = [202003, 202004, 201001];
        let melee_weapons = [301051, 301149, 301017, 301004];
        let char_red = [601005, 601007, 601024, 601038, 601068, 601032];
        let char_blue = [602009, 602008, 602011, 602034, 602039, 602067, 602035];
        let head_masks = [
            700197, 700168, 700167, 700154, 700153, 700152, 700180, 700206, 700122, 700128,
        ];
        let face_masks = [800019, 800020, 800022, 800032];
        let berets = [2700001, 2700008, 2700012, 2700020, 2700021, 2700024];

        let mut used_nick = HashSet::with_capacity(count);
        let now = Utc::now();
        let mut bot_idx = 0usize;
        let mut bots = Vec::with_capacity(count);
        let mut by_ch: HashMap<String, Vec<AccountHandle>> = HashMap::new();

        for (ti, t) in targets.iter().enumerate() {
            let Some(ch) = mgr.get_channel(t.server_id, t.ch_id) else {
                continue;
            };
            let key = format!("{}:{}", t.server_id, t.ch_id);
            for _ in 0..alloc[ti] {
                let idx = bot_idx;
                bot_idx += 1;
                let pid = BOT_BASE_PLAYER_ID + idx as i64;
                let sid = 900_001u32 + idx as u32;

                let mut nick = String::new();
                for attempt in 0..20 {
                    let tag = PRO_CLAN_TAGS[(idx + attempt) % PRO_CLAN_TAGS.len()];
                    let hdl = PRO_HANDLES[(idx * 7 + attempt * 13) % PRO_HANDLES.len()];
                    let mut cand = format!("{tag}_{hdl}{:02}", (idx + attempt) % 100);
                    if cand.len() > 16 {
                        cand.truncate(16);
                    }
                    if used_nick.insert(cand.clone()) {
                        nick = cand;
                        break;
                    }
                }
                if nick.is_empty() {
                    nick = format!("PRO_PB{:04}", idx + 1);
                }

                let mut acc = Account::new(now);
                acc.player_id = pid;
                acc.session_id = sid;
                acc.username = format!("botsim_{:04}", idx + 1);
                acc.nickname = nick;
                acc.rank = 20 + rng.gen_range(0..31);
                acc.exp = 150_000 + rng.gen_range(0..2_500_000);
                acc.gold = 50_000 + rng.gen_range(0..500_000);
                acc.cash = 10_000 + rng.gen_range(0..100_000);
                acc.server_id = t.server_id;
                acc.channel_id = t.ch_id;
                acc.slot_id = -1;
                acc.is_online = true;
                acc.is_bot_sim = true;
                if idx % 4 != 0 {
                    acc.nick_color = (idx as i32 % 7) + 1;
                }
                if idx % 5 < 3 {
                    acc.cafe_pc = 1 + (idx as i32 % 2);
                }
                acc.clan = Default::default();
                acc.clan.name = format!("{} PRO", PRO_CLAN_TAGS[idx % PRO_CLAN_TAGS.len()]);
                acc.equipment.weapon_primary = primary_weapons[idx % primary_weapons.len()];
                acc.equipment.weapon_secondary = secondary_weapons[idx % secondary_weapons.len()];
                acc.equipment.weapon_melee = melee_weapons[idx % melee_weapons.len()];
                acc.equipment.weapon_explosive = 407001;
                acc.equipment.weapon_special = 508001;
                acc.equipment.chara_red_id = char_red[idx % char_red.len()];
                acc.equipment.chara_blue_id = char_blue[idx % char_blue.len()];
                if idx % 10 < 7 {
                    acc.equipment.part_head = head_masks[idx % head_masks.len()];
                } else {
                    acc.equipment.part_face = face_masks[idx % face_masks.len()];
                }
                if idx % 20 < 13 {
                    acc.equipment.beret_item = berets[idx % berets.len()];
                }
                acc.status.server_id = (t.server_id & 0xff) as u8;
                acc.status.channel_id = (t.ch_id & 0xff) as u8;
                acc.status.room_id = 255;

                let handle = Arc::new(Mutex::new(acc));
                mgr.insert_bot_account(pid, Arc::clone(&handle));
                bots.push(Arc::clone(&handle));
                by_ch.entry(key.clone()).or_default().push(Arc::clone(&handle));
                ch.add_player(
                    crate::channel::PlayerSession {
                        session_id: sid,
                        player_id: pid,
                    },
                    &handle,
                );
            }
        }

        let sim = Arc::new(Self {
            mgr: Arc::clone(&mgr),
            state: Mutex::new(BotSimState {
                rng,
                bots,
                by_ch,
                rooms: HashMap::new(),
            }),
            loop_abort: Mutex::new(None),
        });
        mgr.set_bot_sim(Some(Arc::clone(&sim)));
        sim.step();
        sim.step();

        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let sim_bg = Arc::clone(&sim);
            let jh = rt.spawn(async move {
                let mut ticker = tokio::time::interval(BOT_TICK_INTERVAL);
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    ticker.tick().await;
                    sim_bg.step();
                }
            });
            *sim.loop_abort.lock() = Some(jh.abort_handle());
        }

        info!(
            "[pb-botsim] spawned {} Pro/Expert bot players across {} channels",
            sim.bot_count(),
            sim.state.lock().by_ch.len()
        );
        Some(sim)
    }

    fn desired_rooms_for(ch: &Channel) -> usize {
        if ch.server_id == 1 {
            5
        } else {
            3
        }
    }

    pub fn step(&self) {
        let mut st = self.state.lock();
        let now_inst = Instant::now();
        let now_dt: DateTime<Utc> = Utc::now();
        let chs = self.mgr.all_channels_flat();

        for ch in chs {
            if ch.channel_type == 4 {
                continue;
            }
            let key = format!("{}:{}", ch.server_id, ch.id);
            let pool = match st.by_ch.get(&key) {
                Some(p) if !p.is_empty() => p.clone(),
                _ => continue,
            };

            let mut idle: Vec<AccountHandle> = Vec::new();
            for b in &pool {
                let g = b.lock();
                let in_room = g.room_id.is_some() || g.slot_id >= 0;
                drop(g);
                if !in_room {
                    idle.push(Arc::clone(b));
                }
            }

            let rooms = ch.rooms_snapshot();

            // 1. Prioritize auto-joining & auto-readying pro bots into open human rooms first
            for rm_arc in &rooms {
                let mut rm = rm_arc.lock();
                if rm.destroyed || !room_has_real_human_locked(&rm) {
                    continue;
                }
                let mut cnt = rm.get_count_players();
                if rm.password.is_empty()
                    && rm.state == ROOM_STATE_READY
                    && rm.channel_type != 4
                    && rm.room_type != ROOM_COND_TUTORIAL
                    && rm.room_type != ROOM_COND_ACE
                {
                    if rm.is_bot_mode() {
                        let cap_team = (rm.count_max_slots / 2).clamp(4, 8);
                        let mut join_team = TEAM_FR;
                        if rm.leader >= 0 && (rm.leader as usize) < rm.slots.len() {
                            let ls = &rm.slots[rm.leader as usize];
                            if ls.player_id > 0 {
                                join_team = ls.team;
                            }
                        }
                        let mut added = false;
                        for _ in 0..2 {
                            if cnt >= cap_team || idle.is_empty() {
                                break;
                            }
                            let bot = idle.pop().unwrap();
                            let slot = rm.add_player(&bot, join_team);
                            if slot >= 0 {
                                rm.slots[slot as usize].state = SLOT_STATE_READY;
                                let (bot_pid, bot_snap) = {
                                    let g = bot.lock();
                                    (g.player_id, g.clone())
                                };
                                let pkt = slot_one_info_ack(&bot_snap, &rm);
                                let others = rm.get_all_players_except_pid(bot_pid);
                                rm.send_about_slot(slot, &pkt, &others);
                                cnt += 1;
                                added = true;
                            }
                        }
                        if added {
                            rm.update_slots_info();
                        }
                    } else {
                        let target_cap = if rm.count_max_slots <= 0 || rm.count_max_slots > 16 {
                            16
                        } else {
                            rm.count_max_slots
                        };
                        if cnt < target_cap && !idle.is_empty() {
                            let add_n = 4
                                .min((target_cap - cnt) as usize)
                                .min(idle.len());
                            let mut added = false;
                            for _ in 0..add_n {
                                let (mut fr_cnt, mut ct_cnt) = (0, 0);
                                for sl in &rm.slots[..16] {
                                    if sl.player_id > 0 {
                                        if sl.team == TEAM_FR {
                                            fr_cnt += 1;
                                        } else {
                                            ct_cnt += 1;
                                        }
                                    }
                                }
                                let join_team = if fr_cnt < ct_cnt { TEAM_FR } else { TEAM_CT };
                                let bot = idle.pop().unwrap();
                                let mut slot = rm.add_player(&bot, join_team);
                                if slot < 0 {
                                    slot = rm.add_player(&bot, -1);
                                }
                                if slot >= 0 {
                                    rm.slots[slot as usize].state = SLOT_STATE_READY;
                                    let (bot_pid, bot_snap) = {
                                        let g = bot.lock();
                                        (g.player_id, g.clone())
                                    };
                                    let pkt = slot_one_info_ack(&bot_snap, &rm);
                                    let others = rm.get_all_players_except_pid(bot_pid);
                                    rm.send_about_slot(slot, &pkt, &others);
                                    added = true;
                                }
                            }
                            if added {
                                rm.update_slots_info();
                            }
                        }
                    }
                }
            }

            // 2. Advance existing pure-bot PvP rooms
            let mut bot_rooms = 0usize;
            for rm_arc in &rooms {
                let mut rm = rm_arc.lock();
                if rm.destroyed || room_has_real_human_locked(&rm) {
                    continue;
                }
                bot_rooms += 1;
                let mut cnt = rm.get_count_players();
                if cnt == 0 {
                    continue;
                }
                let max_cap = if rm.count_max_slots <= 0 || rm.count_max_slots > 16 {
                    16
                } else {
                    rm.count_max_slots
                };
                let want_bots = (8 + (rm.room_id % 3)).min(max_cap - 2).max(4);
                if rm.state == ROOM_STATE_READY && cnt < want_bots && idle.len() > 25 {
                    let need = (want_bots - cnt)
                        .max(0)
                        .min(idle.len() as i32)
                        .min(4);
                    for _ in 0..need {
                        let (mut fr_cnt, mut ct_cnt) = (0, 0);
                        for sl in &rm.slots[..16] {
                            if sl.player_id > 0 {
                                if sl.team == TEAM_FR {
                                    fr_cnt += 1;
                                } else {
                                    ct_cnt += 1;
                                }
                            }
                        }
                        let mut join_team = if fr_cnt <= ct_cnt { TEAM_FR } else { TEAM_CT };
                        if rm.is_bot_mode() {
                            join_team = TEAM_FR;
                        }
                        let bot = idle.pop().unwrap();
                        let slot = rm.add_player(&bot, join_team);
                        if slot >= 0 {
                            rm.slots[slot as usize].state = SLOT_STATE_READY;
                        }
                    }
                    cnt = rm.get_count_players();
                }

                let uid = rm.unique_room_id;
                let meta_started = st
                    .rooms
                    .entry(uid)
                    .or_insert_with(|| BotRoomMeta {
                        ch_key: key.clone(),
                        started_at: now_inst,
                    })
                    .started_at;

                if rm.state == ROOM_STATE_READY && cnt >= 4 && rm.room_id % 4 != 0 {
                    rm.state = ROOM_STATE_BATTLE;
                    rm.fr_kills = 0;
                    rm.ct_kills = 0;
                    rm.fr_rounds = 0;
                    rm.ct_rounds = 0;
                    rm.start_tick = now_dt.timestamp_millis() * 10_000 + 621_355_968_000_000_000;
                    if let Some(m) = st.rooms.get_mut(&uid) {
                        m.started_at = now_inst;
                    }
                    for sl in &mut rm.slots {
                        if sl.player_id > 0 {
                            sl.state = SLOT_STATE_BATTLE;
                        }
                    }
                    continue;
                }

                if rm.state == ROOM_STATE_BATTLE {
                    let elapsed = now_inst.saturating_duration_since(meta_started);
                    let mut done = false;
                    if rm.room_type == ROOM_COND_BOMB || rm.room_type == ROOM_COND_ANNIHILATION {
                        if st.rng.gen_range(0..7) == 0 {
                            if st.rng.gen_range(0..2) == 0 {
                                rm.fr_rounds += 1;
                            } else {
                                rm.ct_rounds += 1;
                            }
                        }
                        rm.fr_kills += st.rng.gen_range(0..2);
                        rm.ct_kills += st.rng.gen_range(0..2);
                        if rm.fr_rounds >= 5
                            || rm.ct_rounds >= 5
                            || elapsed >= Duration::from_secs(240)
                        {
                            done = true;
                        }
                    } else {
                        rm.fr_kills += 1 + st.rng.gen_range(0..3);
                        rm.ct_kills += 1 + st.rng.gen_range(0..3);
                        if rm.fr_kills >= 80
                            || rm.ct_kills >= 80
                            || elapsed >= Duration::from_secs(240)
                        {
                            done = true;
                        }
                    }
                    if done {
                        rm.state = ROOM_STATE_READY;
                        rm.fr_kills = 0;
                        rm.ct_kills = 0;
                        rm.fr_rounds = 0;
                        rm.ct_rounds = 0;
                        rm.start_tick = 0;
                        let mp = if rm.room_type == ROOM_COND_BOMB {
                            PRO_BOMB_MAPS[st.rng.gen_range(0..PRO_BOMB_MAPS.len())]
                        } else {
                            PRO_DEATHMATCH_MAPS[st.rng.gen_range(0..PRO_DEATHMATCH_MAPS.len())]
                        };
                        rm.map_id = mp.map_id;
                        rm.map_name = mp.name.to_string();
                        rm.ai_level = 9 + st.rng.gen_range(0..2);

                        let leader_slot = rm.leader;
                        let mut released = 0;
                        let mut bots_to_lobby = Vec::new();
                        for i in 0..18 {
                            let pid = rm.slots[i].player_id;
                            if pid <= 0 {
                                continue;
                            }
                            if rm.slots[i].id != leader_slot
                                && released < 2
                                && st.rng.gen_range(0..3) == 0
                            {
                                if let Some(a) = self.mgr.get_account(pid) {
                                    let is_sim = a.lock().is_bot_sim;
                                    if is_sim {
                                        rm.slots[i].reset_slot();
                                        rm.slots[i].player_id = 0;
                                        rm.slots[i].equipment = None;
                                        rm.slots[i].state = SLOT_STATE_EMPTY;
                                        {
                                            let mut ag = a.lock();
                                            ag.room_id = None;
                                            ag.slot_id = -1;
                                            ag.status.room_id = 255;
                                        }
                                        self.mgr.clear_player_room(pid);
                                        bots_to_lobby.push(a);
                                        released += 1;
                                        continue;
                                    }
                                }
                            }
                            rm.slots[i].state = if rm.slots[i].id == leader_slot {
                                SLOT_STATE_NORMAL
                            } else {
                                SLOT_STATE_READY
                            };
                        }
                        for a in bots_to_lobby {
                            ch.add_to_lobby(&a);
                        }
                    }
                }
            }

            // 3. Create additional Expert/Pro PvP rooms (3-5 per channel)
            let want_rooms = Self::desired_rooms_for(&ch);
            while bot_rooms < want_rooms && idle.len() >= 30 {
                let leader = idle.pop().unwrap();
                let mut inner = ch.inner.lock();
                let room_id = Channel::next_free_room_id_from_locked(&inner, ch.max_rooms, 10);
                if room_id < 0 {
                    break;
                }
                let mut mode_roll = (room_id + st.rng.gen_range(0..20)) % 20;
                if bot_rooms == 0 {
                    mode_roll = 10;
                } else if bot_rooms == 1 && want_rooms >= 2 {
                    mode_roll = 0;
                }
                let mut room_type = ROOM_COND_DEATH_MATCH;
                let mut mp = PRO_DEATHMATCH_MAPS[st.rng.gen_range(0..PRO_DEATHMATCH_MAPS.len())];
                let mut title = PRO_DM_ROOM_TITLES[st.rng.gen_range(0..PRO_DM_ROOM_TITLES.len())];
                let mut kill_time = (4 << 4) | 3;
                let mut max_slots = 16;
                if mode_roll < 6 {
                    room_type = ROOM_COND_BOMB;
                    mp = PRO_BOMB_MAPS[st.rng.gen_range(0..PRO_BOMB_MAPS.len())];
                    title = PRO_BOMB_ROOM_TITLES[st.rng.gen_range(0..PRO_BOMB_ROOM_TITLES.len())];
                    kill_time = (1 << 4) | 1;
                    if room_id % 2 == 0 {
                        max_slots = 10;
                    }
                } else if mode_roll < 9 {
                    room_type = ROOM_COND_ANNIHILATION;
                    kill_time = (1 << 4) | 1;
                }

                let svc: Arc<dyn RoomServices> = Arc::clone(&self.mgr) as Arc<dyn RoomServices>;
                let rm_arc = Room::new_shared(
                    room_id,
                    Arc::clone(&ch),
                    svc,
                    Some(Arc::downgrade(&self.mgr)),
                    Some(Arc::clone(&self.mgr.maps)),
                );
                let uid = {
                    let mut rm = rm_arc.lock();
                    rm.name = title.to_string();
                    rm.map_id = mp.map_id;
                    rm.map_name = mp.name.to_string();
                    rm.rule = 0;
                    rm.stage = 0;
                    rm.room_type = room_type;
                    rm.generate_seed();
                    rm.state = ROOM_STATE_READY;
                    rm.leader_name = leader.lock().nickname.clone();
                    rm.ping = 5;
                    rm.limit = 0;
                    rm.weapons_flag = 0x1ff;
                    rm.balance_type = 1;
                    rm.kill_time = kill_time;
                    rm.ai_level = 9 + st.rng.gen_range(0..2);
                    rm.set_slot_count(max_slots, true, false);
                    rm.count_players = max_slots;
                    rm.count_max_slots = max_slots;

                    let slot = rm.add_player(&leader, TEAM_FR);
                    if slot >= 0 {
                        rm.leader = slot;
                        rm.slots[slot as usize].state = SLOT_STATE_NORMAL;
                    }
                    let mut extra = 5 + st.rng.gen_range(0..5);
                    if extra > (max_slots - 3).max(0) {
                        extra = (max_slots - 3).max(0);
                    }
                    for j in 0..extra {
                        let Some(bot) = idle.pop() else {
                            break;
                        };
                        let join_team = if j % 2 == 1 { TEAM_FR } else { TEAM_CT };
                        let s = rm.add_player(&bot, join_team);
                        if s >= 0 {
                            rm.slots[s as usize].state = SLOT_STATE_READY;
                        }
                    }
                    rm.unique_room_id
                };
                Channel::add_room_locked(&mut inner, room_id, rm_arc);
                drop(inner);

                st.rooms.insert(
                    uid,
                    BotRoomMeta {
                        ch_key: key.clone(),
                        started_at: now_inst,
                    },
                );
                bot_rooms += 1;
            }
        }
    }
}

pub fn room_has_real_human_locked(r: &Room) -> bool {
    for sl in &r.slots {
        if sl.player_id <= 0 {
            continue;
        }
        if let Some(a) = r.svc.get_account(sl.player_id) {
            if !a.lock().is_bot_sim {
                return true;
            }
        }
    }
    false
}

pub fn sim_bot_roster_locked(r: &Room, my_team: i32) -> (i32, i32, Vec<SimBotRosterEntry>) {
    let mut ally_bots = 0;
    let mut enemy_bots = 0;
    let mut roster = Vec::new();
    for sl in &r.slots {
        if !(0..16).contains(&sl.id) || sl.player_id <= 0 || sl.state < SLOT_STATE_NORMAL {
            continue;
        }
        if let Some(a) = r.svc.get_account(sl.player_id) {
            let guard = a.lock();
            if guard.is_bot_sim {
                if sl.team == my_team {
                    ally_bots += 1;
                } else {
                    enemy_bots += 1;
                }
                roster.push(SimBotRosterEntry {
                    slot: sl.id,
                    team: sl.team,
                    name: guard.nickname.clone(),
                });
            }
        }
    }
    (ally_bots, enemy_bots, roster)
}

pub fn sim_bot_counts_locked(r: &Room, my_team: i32) -> (i32, i32) {
    let (ally, enemy, _) = sim_bot_roster_locked(r, my_team);
    (ally, enemy)
}

pub fn sim_bot_ready_counts_locked(r: &Room, leader_team: i32) -> (i32, i32) {
    let mut ally_ready = 0;
    let mut enemy_ready = 0;
    for sl in &r.slots {
        if sl.id >= 16 || sl.player_id <= 0 || sl.state != SLOT_STATE_READY {
            continue;
        }
        if let Some(a) = r.svc.get_account(sl.player_id) {
            if a.lock().is_bot_sim {
                if sl.team == leader_team {
                    ally_ready += 1;
                } else {
                    enemy_ready += 1;
                }
            }
        }
    }
    (ally_ready, enemy_ready)
}
