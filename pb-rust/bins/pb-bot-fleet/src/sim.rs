use crate::maps::{MapAssets, SpawnPoint};
use crate::net::{BotGameClient, MatchWsLink};
use crate::provision::BotProfile;
use crate::weapons::{
    ai_row_for, find_weapon_or_default, range_falloff, ray_vs_actor, shotgun_weapon,
    sniper_weapon, spread_dir, AiRow, HitZone, WeaponDef,
};
use pb_nav::{
    collect_ally_lane_claims, compute_separation_steering, find_cover_node, select_role_target,
    AllyState, BombBotInput, BombDriverAction, BombMode, BotBombDriver, BotRole, HoldKind,
    NavScratch,
};
use pb_proto_matchudp::actions::{
    ActionIn, ActionOut, ActionState, FireInfo, HitInfo, PosRot, WeaponSyncOut,
};
use rand::Rng;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

const POSTURE_CROUCH: u16 = 1;
const WEAPON_SLOT_SHIFT: u16 = 2;
const TORSO_SHIFT: u16 = 10;
const FLAG_MOVING: u16 = 0x4000;
const FLAG_RUNNING: u16 = 0x8000;
const MARK_NO_KILLER: u8 = 0x7f;

#[derive(Debug, Clone)]
struct RemoteActor {
    slot: u16,
    team: u8,
    pos: [f32; 3],
    vel: [f32; 3],
    yaw: f32,
    crouch: bool,
    hp: i32,
    alive: bool,
    last_seen: Instant,
    invuln_until: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AiState {
    Patrol,
    Combat,
    Investigate,
}

pub struct BotActor {
    pub slot: u8,
    pub team: u8,
    pub name: String,
    pub game: Arc<BotGameClient>,
    pub match_link: Arc<MatchWsLink>,
    pub weapon: WeaponDef,
    pub ai: AiRow,
    pub skill: f32,
    pub role: BotRole,
    pub lane_side: f32,
    pub equip_ids: [i32; 18],

    pos: [f32; 3],
    vel: [f32; 3],
    yaw: f32,
    pitch: f32,
    crouch: bool,
    zoom: bool,
    hp: i32,
    max_hp: i32,
    alive: bool,
    invuln_until: f32,
    respawn_at: f32,
    respawn_count: u8,

    state: AiState,
    objective: Option<[f32; 3]>,
    holding: bool,
    hold_kind: Option<HoldKind>,
    path: Vec<usize>,
    path_idx: usize,
    repath_in: f32,
    flank_pending: bool,
    claimed_mid: Option<usize>,
    claimed_goal: Option<usize>,
    cover_target: Option<[f32; 3]>,
    cover_check_after: f32,

    target_slot: Option<u16>,
    last_seen: [f32; 3],
    last_seen_time: f32,
    perceive_in: f32,
    reaction: f32,
    fire_cd: f32,
    firing_t: f32,
    burst_t: f32,
    burst_pause: f32,
    ammo: i32,
    reload_left: f32,
    strafe: f32,
    strafe_timer: f32,
    evade_until: f32,
    evade_dir: f32,
    dead_mark: u8,
    dead_mark_until: f32,
}

impl BotActor {
    pub fn new(
        idx: usize,
        slot: u8,
        team: u8,
        name: String,
        game: Arc<BotGameClient>,
        match_link: Arc<MatchWsLink>,
        profile: Option<&BotProfile>,
        stage: u8,
    ) -> Self {
        let gear = profile.map(|p| &p.gear);
        let primary_id = gear.and_then(|g| g.get("primary").copied()).unwrap_or(103004);
        let base_weapon = find_weapon_or_default(primary_id);
        let weapon = match stage {
            96 => sniper_weapon(idx),
            128 => shotgun_weapon(idx),
            _ => base_weapon,
        };
        let skill = profile.map(|p| p.skill as f32).unwrap_or(0.95).clamp(0.1, 1.0);
        let ai = ai_row_for(skill, slot as usize);

        let mut equip_ids = [0i32; 18];
        equip_ids[0] = weapon.id;
        equip_ids[1] = gear.and_then(|g| g.get("secondary").copied()).unwrap_or(202022);
        equip_ids[2] = gear.and_then(|g| g.get("melee").copied()).unwrap_or(301012);
        equip_ids[3] = gear.and_then(|g| g.get("grenade").copied()).unwrap_or(407001);
        equip_ids[4] = gear.and_then(|g| g.get("special").copied()).unwrap_or(508002);
        equip_ids[8] = if team == 0 {
            gear.and_then(|g| g.get("red").copied()).unwrap_or(601005)
        } else {
            gear.and_then(|g| g.get("blue").copied()).unwrap_or(602011)
        };
        equip_ids[9] = gear.and_then(|g| g.get("head").copied()).unwrap_or(0);
        equip_ids[17] = gear.and_then(|g| g.get("beret").copied()).unwrap_or(0);

        Self {
            slot,
            team,
            name,
            game,
            match_link,
            weapon,
            ai,
            skill,
            role: BotRole::from_index(slot as usize),
            lane_side: if slot.is_multiple_of(2) { 1.0 } else { -1.0 },
            equip_ids,
            pos: [0.0; 3],
            vel: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            crouch: false,
            zoom: false,
            hp: ai.hp,
            max_hp: ai.hp,
            alive: false,
            invuln_until: 0.0,
            respawn_at: 0.0,
            respawn_count: 1,
            state: AiState::Patrol,
            objective: None,
            holding: false,
            hold_kind: None,
            path: Vec::new(),
            path_idx: 0,
            repath_in: 0.0,
            flank_pending: BotRole::from_index(slot as usize) == BotRole::Flanker,
            claimed_mid: None,
            claimed_goal: None,
            cover_target: None,
            cover_check_after: 0.0,
            target_slot: None,
            last_seen: [0.0; 3],
            last_seen_time: -999.0,
            perceive_in: 0.0,
            reaction: ai.pre,
            fire_cd: 0.0,
            firing_t: 0.0,
            burst_t: 0.0,
            burst_pause: 0.0,
            ammo: weapon.mag,
            reload_left: 0.0,
            strafe: 1.0,
            strafe_timer: 0.3,
            evade_until: 0.0,
            evade_dir: 1.0,
            dead_mark: 0,
            dead_mark_until: 0.0,
        }
    }

    fn spawn(&mut self, sp: &SpawnPoint, now: f32) {
        self.pos = sp.feet;
        self.vel = [0.0; 3];
        self.yaw = sp.yaw;
        self.pitch = 0.0;
        self.crouch = false;
        self.zoom = false;
        self.hp = self.max_hp;
        self.alive = true;
        self.invuln_until = now + 1.5;
        self.respawn_at = f32::INFINITY;
        self.state = AiState::Patrol;
        self.objective = None;
        self.holding = false;
        self.hold_kind = None;
        self.path.clear();
        self.path_idx = 0;
        self.repath_in = 0.0;
        self.flank_pending = self.role == BotRole::Flanker;
        self.claimed_mid = None;
        self.claimed_goal = None;
        self.cover_target = None;
        self.target_slot = None;
        self.ammo = self.weapon.mag;
        self.reload_left = 0.0;
        self.reaction = self.ai.pre;
        self.burst_t = 0.0;
        self.burst_pause = 0.0;
        self.dead_mark = 0;
    }

    #[inline]
    fn eye(&self) -> [f32; 3] {
        [
            self.pos[0],
            self.pos[1] + if self.crouch { 1.0 } else { 1.7 },
            self.pos[2],
        ]
    }
}

pub struct RoomMatchSim {
    pub map: MapAssets,
    pub bots: Vec<BotActor>,
    remotes: HashMap<u16, RemoteActor>,
    bomb: BombMode,
    bomb_driver: BotBombDriver,
    is_bomb_mission: bool,
    round: i32,
    scratch: NavScratch,
    avoid_scratch: Vec<usize>,
    boot: Instant,
    weapon_sync_at: f32,
}

impl RoomMatchSim {
    pub fn new(map: MapAssets, mut bots: Vec<BotActor>, room_type: u8, rule: u8) -> Self {
        let is_bomb_mission = (room_type == 2 || rule == 2) && !map.bomb_sites.is_empty();
        let bomb = BombMode::new(map.bomb_sites.clone());
        let scratch = NavScratch::new(map.graph.len());
        let mut sim = Self {
            map,
            bots: Vec::new(),
            remotes: HashMap::new(),
            bomb,
            bomb_driver: BotBombDriver::new(),
            is_bomb_mission,
            round: 1,
            scratch,
            avoid_scratch: Vec::with_capacity(16),
            boot: Instant::now(),
            weapon_sync_at: 0.0,
        };
        for (idx, b) in bots.iter_mut().enumerate() {
            sim.respawn_bot(b, idx, 0.0);
        }
        sim.bots = bots;
        sim
    }

    fn respawn_bot(&self, bot: &mut BotActor, idx: usize, now: f32) {
        let team_spawns: Vec<&SpawnPoint> = self
            .map
            .spawns
            .iter()
            .filter(|s| s.team == bot.team)
            .collect();
        if let Some(sp) = team_spawns.get(idx % team_spawns.len().max(1)) {
            bot.spawn(sp, now);
            bot.respawn_count = bot.respawn_count.wrapping_add(1).max(1);
            let wf = bot
                .game
                .state
                .lock()
                .room
                .as_ref()
                .map_or(0x1ff, |r| r.weapons_flag);
            bot.game.send_respawn(&bot.equip_ids, wf);
        }
    }

    pub fn tick(&mut self, dt: f32) {
        let now = self.boot.elapsed().as_secs_f32();
        let mut rng = rand::thread_rng();

        // 1. Ingest Room events (Bomb install/uninstall, round start/end)
        self.poll_room_events(now);

        // 2. Ingest remote match packets from human players (and bots outside this sim)
        self.ingest_match_packets(now, &mut rng);

        // 3. Prune stale remote players (> 2s silent)
        self.remotes
            .retain(|_, r| r.last_seen.elapsed().as_secs_f32() <= 2.0);

        // 4. Bomb Mission tactical coordination via pb-nav BotBombDriver
        if self.is_bomb_mission {
            self.bomb.tick_fuse(dt);
            let bomb_inputs: Vec<BombBotInput> = self
                .bots
                .iter()
                .map(|b| BombBotInput {
                    id: format!("slot{}", b.slot),
                    alive: b.alive,
                    team: b.team,
                    in_combat: b.state == AiState::Combat,
                    feet: b.pos,
                })
                .collect();
            let tick_res = self.bomb_driver.update(
                dt,
                &self.bomb,
                &bomb_inputs,
                self.round,
                rng.gen::<f32>(),
            );
            for b in &mut self.bots {
                let key = format!("slot{}", b.slot);
                if let Some(dir) = tick_res.directives.get(&key) {
                    b.objective = dir.objective;
                    b.holding = dir.holding;
                    b.hold_kind = dir.hold_kind;
                }
            }
            if let Some(action) = tick_res.action {
                match action {
                    BombDriverAction::Install { bot_id, site, pos } => {
                        if let Some(b) = self.bots.iter().find(|x| format!("slot{}", x.slot) == bot_id) {
                            b.game.bomb_install(b.slot, site, pos);
                        }
                    }
                    BombDriverAction::Uninstall { bot_id } => {
                        if let Some(b) = self.bots.iter().find(|x| format!("slot{}", x.slot) == bot_id) {
                            b.game.bomb_uninstall(b.slot);
                        }
                    }
                }
            }
        }

        // 5. Respawns + 30Hz tactical AI per bot
        let send_weapon_sync = now >= self.weapon_sync_at;
        if send_weapon_sync {
            self.weapon_sync_at = now + 1.0;
        }

        // Snapshot ally states for separation + A* lane claims
        let ally_snapshot: Vec<(u8, AllyState)> = self
            .bots
            .iter()
            .filter(|b| b.alive)
            .map(|b| {
                (
                    b.team,
                    AllyState {
                        pos: b.pos,
                        in_combat: b.state == AiState::Combat,
                        claimed_mid: b.claimed_mid,
                        claimed_goal: b.claimed_goal,
                    },
                )
            })
            .collect();

        let n_bots = self.bots.len();

        // Clean safe respawn check without mem::replace:
        let spawns = &self.map.spawns;
        for (idx, b) in self.bots.iter_mut().enumerate() {
            if !b.alive && !self.is_bomb_mission && now >= b.respawn_at {
                let team_spawns: Vec<&SpawnPoint> =
                    spawns.iter().filter(|s| s.team == b.team).collect();
                if let Some(sp) = team_spawns.get(idx % team_spawns.len().max(1)) {
                    b.spawn(sp, now);
                    b.respawn_count = b.respawn_count.wrapping_add(1).max(1);
                    let wf = b
                        .game
                        .state
                        .lock()
                        .room
                        .as_ref()
                        .map_or(0x1ff, |r| r.weapons_flag);
                    b.game.send_respawn(&b.equip_ids, wf);
                }
            }
        }

        for idx in 0..n_bots {
            let team = self.bots[idx].team;
            let me_pos = self.bots[idx].pos;
            let allies: Vec<AllyState> = ally_snapshot
                .iter()
                .filter(|(t, a)| *t == team && (a.pos[0] != me_pos[0] || a.pos[2] != me_pos[2]))
                .map(|(_, a)| *a)
                .collect();
            let enemy_spawns: Vec<[f32; 3]> = self
                .map
                .spawns
                .iter()
                .filter(|s| s.team != team)
                .map(|s| s.feet)
                .collect();

            let mut hits_to_send = Vec::new();
            let mut fired_info = None;

            {
                let b = &mut self.bots[idx];
                if b.alive {
                    b.firing_t = (b.firing_t - dt).max(0.0);
                    b.perceive_in -= dt;
                    if b.perceive_in <= 0.0 {
                        b.perceive_in = if b.state == AiState::Combat {
                            0.10
                        } else {
                            0.18
                        };
                        perceive_remote(b, &self.remotes, now);
                    }

                    let mut wish_xz = [0.0f32; 2];
                    if b.state == AiState::Combat {
                        if let Some(target) = b.target_slot.and_then(|s| self.remotes.get(&s)) {
                            let dist = dist_xz(b.pos, target.pos);
                            aim_at_remote(b, target, dt);

                            b.strafe_timer -= dt;
                            if b.strafe_timer <= 0.0 {
                                b.strafe_timer = 0.35 + rng.gen::<f32>() * 0.45;
                                b.strafe = if rng.gen::<bool>() { 1.0 } else { -1.0 };
                            }
                            b.crouch = dist > 12.0 && b.reload_left <= 0.0 && now >= b.evade_until && rng.gen::<f32>() < 0.25;
                            b.zoom = dist > 18.0 && b.reload_left <= 0.0;

                            let fx = -b.yaw.sin();
                            let fz = -b.yaw.cos();

                            if b.reload_left > 0.0 || (b.hp < (b.max_hp * 35) / 100 && dist > 6.0) {
                                if now >= b.cover_check_after {
                                    b.cover_check_after = now + 0.55;
                                    b.cover_target = find_cover_node(
                                        &self.map.graph,
                                        b.pos,
                                        target.pos,
                                        |eye, threat| {
                                            // Heuristic LOS check when headless: nodes with lateral offset behind cover score higher.
                                            let mid_x = (eye[0] + threat[0]) * 0.5;
                                            (mid_x - eye[0]).abs() < 3.0
                                        },
                                    )
                                    .map(|nid| self.map.graph.pos(nid));
                                }
                                if let Some(cov) = b.cover_target {
                                    wish_xz = [cov[0] - b.pos[0], cov[2] - b.pos[2]];
                                } else {
                                    wish_xz = [
                                        -fz * b.strafe * 0.85 - fx * 0.9,
                                        fx * b.strafe * 0.85 - fz * 0.9,
                                    ];
                                }
                            } else {
                                b.cover_target = None;
                                wish_xz = [-fz * b.strafe, fx * b.strafe];
                                if dist > 25.0 {
                                    wish_xz[0] += fx;
                                    wish_xz[1] += fz;
                                } else if dist < 6.5 {
                                    wish_xz[0] -= fx;
                                    wish_xz[1] -= fz;
                                }
                            }

                            fire_at_remote(
                                b,
                                target,
                                dt,
                                now,
                                &mut rng,
                                &mut fired_info,
                                &mut hits_to_send,
                            );
                        } else {
                            b.state = AiState::Patrol;
                        }
                    } else {
                        b.zoom = false;
                        b.crouch = false;
                        if b.state == AiState::Investigate && now - b.last_seen_time > 7.0 {
                            b.state = AiState::Patrol;
                        }
                        if b.reload_left > 0.0 {
                            b.reload_left -= dt;
                            if b.reload_left <= 0.0 {
                                b.ammo = b.weapon.mag;
                            }
                        } else if b.ammo < b.weapon.mag / 2 {
                            b.reload_left = b.weapon.reload_time;
                        }

                        if !b.holding {
                            if let Some(wp) = next_waypoint(
                                b,
                                &self.map,
                                &allies,
                                &enemy_spawns,
                                &mut self.scratch,
                                &mut self.avoid_scratch,
                                dt,
                                &mut rng,
                            ) {
                                wish_xz = [wp[0] - b.pos[0], wp[2] - b.pos[2]];
                                let want_yaw = (-wish_xz[0]).atan2(-wish_xz[1]);
                                let dyaw = angle_diff(b.yaw, want_yaw);
                                b.yaw += dyaw * (dt * 8.0).min(1.0);
                                b.pitch *= 1.0 - (dt * 4.0).min(1.0);
                            }
                        }
                    }

                    if !b.holding {
                        wish_xz = compute_separation_steering(
                            b.pos,
                            b.yaw,
                            b.lane_side,
                            &allies,
                            wish_xz,
                        );
                        let wl = (wish_xz[0] * wish_xz[0] + wish_xz[1] * wish_xz[1]).sqrt();
                        let (ux, uz) = if wl > 1e-4 {
                            (wish_xz[0] / wl, wish_xz[1] / wl)
                        } else {
                            (0.0, 0.0)
                        };
                        let speed = if b.crouch {
                            1.4
                        } else if b.zoom {
                            3.0
                        } else if b.firing_t > 0.0 {
                            3.5
                        } else {
                            4.5
                        };
                        let target_vx = ux * speed;
                        let target_vz = uz * speed;
                        let max_dv = (4.5 / 0.2) * dt;
                        let dvx = target_vx - b.vel[0];
                        let dvz = target_vz - b.vel[2];
                        let dvl = (dvx * dvx + dvz * dvz).sqrt();
                        let k = if dvl > max_dv { max_dv / dvl } else { 1.0 };
                        b.vel[0] += dvx * k;
                        b.vel[2] += dvz * k;
                        b.pos[0] += b.vel[0] * dt;
                        b.pos[2] += b.vel[2] * dt;
                        if let Some(nid) = self.map.graph.nearest(b.pos, 2) {
                            let gp = self.map.graph.pos(nid);
                            b.pos[1] += (gp[1] - b.pos[1]) * (dt * 12.0).min(1.0);
                        }
                    } else {
                        b.vel = [0.0; 3];
                    }
                }
            }

            // Send ActionOut over /match at 30Hz
            let b = &self.bots[idx];
            let speed_xz = (b.vel[0] * b.vel[0] + b.vel[2] * b.vel[2]).sqrt();
            let moving = b.alive && speed_xz > 0.15;
            let running = moving && speed_xz > 3.5;
            let torso: u16 = if !b.alive {
                0
            } else if b.holding {
                match b.hold_kind {
                    Some(HoldKind::Plant) => 6,
                    Some(HoldKind::Defuse) => 7,
                    None => 0,
                }
            } else if b.firing_t > 0.0 {
                1
            } else if b.reload_left > 0.0 {
                2
            } else if b.zoom {
                4
            } else {
                0
            };

            let mut action: u16 = (torso & 0x0f) << TORSO_SHIFT;
            if b.crouch {
                action |= POSTURE_CROUCH;
            }
            if moving {
                action |= FLAG_MOVING;
                if running {
                    action |= FLAG_RUNNING;
                }
            }
            action |= (0 & 7) << WEAPON_SLOT_SHIFT;

            let value = if !b.alive && now < b.dead_mark_until && b.dead_mark != 0 {
                b.dead_mark
            } else {
                let zoom_bits = if b.zoom { 2u8 << 4 } else { 0 };
                zoom_bits
            };

            let out = ActionOut {
                action_state: Some(ActionState {
                    action,
                    value,
                    weapon_flag: 0,
                }),
                pos_rot: Some(PosRot {
                    x: b.pos[0],
                    y: b.pos[1],
                    z: b.pos[2],
                    yaw: b.yaw as f64,
                    pitch: b.pitch as f64,
                    area: 0,
                }),
                hp: Some(if b.alive { b.hp.max(0) as u16 } else { 0 }),
                weapon: if send_weapon_sync {
                    Some(WeaponSyncOut {
                        weapon_id: b.weapon.id as u32,
                        accessory: 0,
                        extensions: 0,
                    })
                } else {
                    None
                },
                fire: fired_info,
                hits: hits_to_send,
                ..Default::default()
            };
            b.match_link
                .send_action(now, self.round.max(1) as u8, b.respawn_count, &out);
        }
    }

    fn poll_room_events(&mut self, now: f32) {
        let Some(lead) = self.bots.first() else {
            return;
        };
        let mut st = lead.game.state.lock();
        if let Some(rs) = st.round_start.take() {
            self.round = rs.round as i32;
            let atk = if rs.swap { 1 } else { 0 };
            self.bomb.reset(atk);
            drop(st);
            for (idx, b) in self.bots.iter_mut().enumerate() {
                let team_spawns: Vec<&SpawnPoint> =
                    self.map.spawns.iter().filter(|s| s.team == b.team).collect();
                if let Some(sp) = team_spawns.get(idx % team_spawns.len().max(1)) {
                    b.spawn(sp, now);
                }
            }
            return;
        }
        for ev in st.bomb_events.drain(..) {
            match ev {
                crate::net::BombNetEvent::Planted {
                    zone, pos, fuse, ..
                } => {
                    let elapsed = fuse.map(|f| (pb_nav::BOMB_FUSE_TIME - f).max(0.0)).unwrap_or(0.0);
                    self.bomb.plant(zone, pos, elapsed);
                }
                crate::net::BombNetEvent::Defused { .. } => {
                    self.bomb.defuse();
                }
            }
        }
    }

    fn ingest_match_packets(&mut self, now: f32, rng: &mut impl Rng) {
        let Some(first_link) = self.bots.first().map(|b| Arc::clone(&b.match_link)) else {
            return;
        };
        let actions = first_link.drain_incoming();
        // Also drain other links so their channels never back up.
        for b in self.bots.iter().skip(1) {
            let _ = b.match_link.drain_incoming();
        }

        let bot_slots: Vec<u16> = self.bots.iter().map(|b| b.slot as u16).collect();
        for act in actions {
            if bot_slots.contains(&act.slot) {
                continue;
            }
            let entry = self.remotes.entry(act.slot).or_insert_with(|| RemoteActor {
                slot: act.slot,
                team: (act.slot % 2) as u8,
                pos: [0.0; 3],
                vel: [0.0; 3],
                yaw: 0.0,
                crouch: false,
                hp: 100,
                alive: true,
                last_seen: Instant::now(),
                invuln_until: 0.0,
            });
            entry.last_seen = Instant::now();
            if let Some(pr) = act.pos_rot {
                let dt_est = 0.05;
                entry.vel = [
                    (pr.x - entry.pos[0]) / dt_est,
                    (pr.y - entry.pos[1]) / dt_est,
                    (pr.z - entry.pos[2]) / dt_est,
                ];
                entry.pos = [pr.x, pr.y, pr.z];
                entry.yaw = pr.yaw as f32;
            }
            if let Some(hp) = act.hp {
                let was_alive = entry.alive;
                entry.hp = hp as i32;
                entry.alive = hp > 0;
                if !was_alive && entry.alive {
                    entry.invuln_until = now + 1.5;
                }
            }
            if let Some(st) = act.action_state {
                entry.crouch = (st.action & POSTURE_CROUCH) != 0;
            }

            // Process incoming hits against our bots.
            for hit in &act.hits {
                if let Some(victim) = self.bots.iter_mut().find(|b| b.slot as u16 == hit.victim_slot) {
                    if !victim.alive || now < victim.invuln_until || victim.team == entry.team {
                        continue;
                    }
                    let (zone, _) = HitZone::decode_part(hit.part);
                    let dealt = (hit.damage as i32).max(1);
                    victim.hp = (victim.hp - dealt).max(0);
                    victim.evade_until = now + 1.1;
                    victim.evade_dir = if rng.gen::<bool>() { 1.0 } else { -1.0 };
                    victim.holding = false;
                    victim.hold_kind = None;
                    if victim.hp <= 0 {
                        victim.alive = false;
                        victim.respawn_at = now + 3.0;
                        let killer_mark = ((act.slot as u8).saturating_add(1) & 0x7f)
                            | if zone == HitZone::Head { 0x80 } else { 0 };
                        victim.dead_mark = if killer_mark == 0 {
                            MARK_NO_KILLER
                        } else {
                            killer_mark
                        };
                        victim.dead_mark_until = now + 0.35;
                    }
                }
            }
        }
    }
}

fn perceive_remote(b: &mut BotActor, remotes: &HashMap<u16, RemoteActor>, now: f32) {
    let eye = b.eye();
    let fx = -b.yaw.sin();
    let fz = -b.yaw.cos();
    let mut best: Option<(u16, f32, [f32; 3])> = None;
    for r in remotes.values() {
        if !r.alive || r.team == b.team {
            continue;
        }
        let chest = [r.pos[0], r.pos[1] + if r.crouch { 0.78 } else { 1.25 }, r.pos[2]];
        let dx = chest[0] - eye[0];
        let dy = chest[1] - eye[1];
        let dz = chest[2] - eye[2];
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        if d > 90.0 {
            continue;
        }
        let flat = (dx * dx + dz * dz).sqrt().max(1e-3);
        let facing = (dx * fx + dz * fz) / flat;
        let known = b.target_slot == Some(r.slot) && now - b.last_seen_time < 3.0;
        if (facing > b.ai.ang || d < b.ai.rng || known) && best.is_none_or(|(_, bd, _)| d < bd) {
            best = Some((r.slot, d, r.pos));
        }
    }

    if let Some((slot, _, pos)) = best {
        if b.target_slot != Some(slot) || b.state != AiState::Combat {
            b.reaction = (b.ai.pre * (0.85 - b.skill * 0.55)).max(0.09);
        }
        b.target_slot = Some(slot);
        b.last_seen = pos;
        b.last_seen_time = now;
        b.state = AiState::Combat;
    } else if b.state == AiState::Combat {
        b.state = AiState::Investigate;
        b.path.clear();
    }
}

fn aim_at_remote(b: &mut BotActor, target: &RemoteActor, dt: f32) {
    let eye = b.eye();
    let chest = [
        target.pos[0],
        target.pos[1] + if target.crouch { 0.72 } else { 1.13 },
        target.pos[2],
    ];
    let dist = dist_xz(eye, chest);
    let lead = (dist / 95.0).clamp(0.012, 0.11) * b.skill;
    let aim = [
        chest[0] + target.vel[0] * lead,
        chest[1] + target.vel[1] * lead * 0.45,
        chest[2] + target.vel[2] * lead,
    ];
    let dx = aim[0] - eye[0];
    let dy = aim[1] - eye[1];
    let dz = aim[2] - eye[2];
    let want_yaw = (-dx).atan2(-dz);
    let want_pitch = dy.atan2((dx * dx + dz * dz).sqrt());
    let turn = (6.5 + b.skill * 9.5) * dt;
    let dyaw = angle_diff(b.yaw, want_yaw);
    b.yaw += dyaw.signum() * dyaw.abs().min(turn * dyaw.abs().max(0.35) * 2.0);
    b.pitch += (want_pitch - b.pitch) * (dt * (9.0 + b.skill * 9.5)).min(1.0);
}

fn fire_at_remote(
    b: &mut BotActor,
    target: &RemoteActor,
    dt: f32,
    now: f32,
    rng: &mut impl Rng,
    fired_info: &mut Option<FireInfo>,
    hits_to_send: &mut Vec<HitInfo>,
) {
    b.fire_cd -= dt;
    b.reaction -= dt;
    if b.reload_left > 0.0 {
        b.reload_left -= dt;
        if b.reload_left <= 0.0 {
            b.ammo = b.weapon.mag;
        }
        return;
    }
    if b.reaction > 0.0 || now < target.invuln_until {
        return;
    }
    if b.burst_pause > 0.0 {
        b.burst_pause -= dt;
        return;
    }
    if b.burst_t > 0.0 {
        b.burst_t -= dt;
        if b.burst_t <= 0.0 {
            b.burst_pause = ((b.ai.tot - b.ai.atk) * (0.75 - b.skill * 0.45)).clamp(0.10, 0.65);
            return;
        }
    }
    if b.fire_cd > 0.0 {
        return;
    }

    let eye = b.eye();
    let cp = b.pitch.cos();
    let dir = [-b.yaw.sin() * cp, b.pitch.sin(), -b.yaw.cos() * cp];

    if b.burst_t <= 0.0 {
        b.burst_t = b.ai.atk.max(0.35 + b.skill * 0.45);
    }
    b.invuln_until = b.invuln_until.min(now);
    b.fire_cd = b.weapon.fire_delay;
    b.firing_t = b.fire_cd.max(0.15);
    b.ammo -= 1;
    if b.ammo <= 0 {
        b.reload_left = b.weapon.reload_time;
        b.zoom = false;
    }

    let spread_deg = (b.ai.dev * (1.28 - 0.45 * b.skill).max(0.32)).clamp(0.85, 5.5);
    let shot_dir = spread_dir(dir, spread_deg, rng);
    *fired_info = Some(FireInfo {
        effect: 1,
        part: 0,
        index: 0,
        weapon_id: b.weapon.id as u32,
        x: shot_dir[0],
        y: shot_dir[1],
        z: shot_dir[2],
    });

    if let Some((zone, dist)) = ray_vs_actor(
        eye,
        shot_dir,
        b.weapon.range,
        target.pos,
        target.yaw,
        target.crouch,
    ) {
        let final_zone = if zone == HitZone::Head && rng.gen::<f32>() < 0.68 {
            HitZone::Torso
        } else {
            zone
        };
        let falloff = range_falloff(dist, b.weapon.range, b.weapon.dpd_rate);
        let dmg = ((b.weapon.damage * falloff).round() as u32).max(1);
        let point = [
            eye[0] + shot_dir[0] * dist,
            eye[1] + shot_dir[1] * dist,
            eye[2] + shot_dir[2] * dist,
        ];
        hits_to_send.push(HitInfo {
            start: eye,
            end: point,
            victim_slot: target.slot,
            damage: dmg,
            part: final_zone.encode_part(false),
            object_type: 2,
            weapon_id: b.weapon.id as u32,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn next_waypoint(
    b: &mut BotActor,
    map: &MapAssets,
    allies: &[AllyState],
    enemy_spawns: &[[f32; 3]],
    scratch: &mut NavScratch,
    avoid_scratch: &mut Vec<usize>,
    dt: f32,
    rng: &mut impl Rng,
) -> Option<[f32; 3]> {
    if let Some(obj) = b.objective {
        if b.state != AiState::Investigate && dist_xz(obj, b.pos) < 1.0 {
            return None;
        }
    }
    b.repath_in -= dt;
    let needs_path = b.path_idx >= b.path.len() || b.repath_in <= 0.0;
    if needs_path {
        b.repath_in = if b.state == AiState::Investigate {
            2.5
        } else if b.objective.is_some() {
            3.2
        } else {
            6.0
        };
        let start = map
            .graph
            .nearest(b.pos, 3)
            .or_else(|| map.graph.nearest(b.pos, 10));
        let mut flank_pending = b.flank_pending;
        let goal = if b.state == AiState::Investigate {
            map.graph.nearest(b.last_seen, 3)
        } else if let Some(obj) = b.objective {
            map.graph.nearest(obj, 3)
        } else {
            let mut rng_fn = || rng.gen::<f32>();
            select_role_target(
                &map.graph,
                b.role,
                b.pos,
                enemy_spawns,
                b.lane_side,
                &mut flank_pending,
                &mut rng_fn,
            )
        };
        b.flank_pending = flank_pending;

        if let (Some(s), Some(g)) = (start, goal) {
            let found = if b.objective.is_none() {
                collect_ally_lane_claims(&map.graph, b.pos, allies, avoid_scratch);
                let first = map
                    .graph
                    .find_path(scratch, s, g, avoid_scratch, 64.0, 14.0)
                    .map(|p| p.to_vec());
                if first.is_some() {
                    first
                } else {
                    map.graph
                        .find_path(scratch, s, g, &[], 0.0, 0.0)
                        .map(|p| p.to_vec())
                }
            } else {
                map.graph
                    .find_path(scratch, s, g, &[], 0.0, 0.0)
                    .map(|p| p.to_vec())
            };
            if let Some(path) = found {
                b.path = path;
                b.path_idx = 0;
                b.claimed_goal = Some(g);
                b.claimed_mid = if b.path.len() > 3 {
                    Some(b.path[b.path.len() / 2])
                } else {
                    Some(g)
                };
            } else {
                b.path.clear();
                b.repath_in = 1.5;
                return b
                    .objective
                    .or_else(|| enemy_spawns.first().copied());
            }
        }
    }

    if b.path_idx >= b.path.len() {
        return b.objective;
    }

    let mut wp = map.graph.pos(b.path[b.path_idx]);
    if dist_xz(wp, b.pos) < 0.7 && (wp[1] - b.pos[1]).abs() < 1.4 {
        b.path_idx += 1;
        if b.path_idx >= b.path.len() {
            if b.state == AiState::Investigate {
                b.state = AiState::Patrol;
            }
            return None;
        }
        wp = map.graph.pos(b.path[b.path_idx]);
    }
    Some(wp)
}

#[inline]
fn dist_xz(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    (dx * dx + dz * dz).sqrt()
}

#[inline]
fn angle_diff(a: f32, b: f32) -> f32 {
    let mut d = b - a;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}


