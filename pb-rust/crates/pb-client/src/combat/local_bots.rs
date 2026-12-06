use bevy::prelude::*;

use crate::config::{ClientBootConfig, MovementConfig};
use crate::engine::audio::{
    MatchAudioBank, play_announce_sfx, play_footstep_sfx, play_weapon_fire_sfx,
};
use crate::engine::character::{CharacterCatalog, HeadgearAccessoryEntity};
use crate::engine::collision::{MapCollisionWorld, PbKccState, kcc_step};
use crate::engine::graphics::MatchPlayerCamera;
use crate::engine::map_loader::{MapRuntimeState, MatchWorldEntity};
use crate::state::{MatchHudState, RoomState};

use super::hitbox::SplitHitboxWorld;
use super::projectiles::{
    ActiveSmokeField, BombModeState, PlantedC4Entity, trigger_c4_defused, trigger_c4_planted,
};
use super::shaders::{KillBannerFeedState, weapon_theme};
use super::weapons::{
    BulletTracerEntity, CombatWorldEntity, PendingBotHits, PlayerCombatState, WeaponDbRes,
    spawn_3pv_weapon_lod_child, spawn_dropped_weapon,
};

// ---------------------------------------------------------------------------
// Bot Roles & Authentic AI Difficulty (`aiCharacter.json` Levels 1..=10)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotRole {
    Flanker,
    Anchor,
    Rusher,
}

#[derive(Debug, Clone, Copy)]
pub struct BotDifficultyProfile {
    pub hp: i32,
    pub dev_rad: f32,
    pub fire_interval_mul: f32,
    pub hit_precision: f32,
    pub reaction_sec: f32,
    pub fov_cos: f32,
    pub max_range: f32,
    pub respawn_sec: f32,
}

impl BotDifficultyProfile {
    pub fn from_level(level: u8) -> Self {
        let lv = level.clamp(1, 10);
        let t = (lv - 1) as f32 / 9.0; // 0.0 at Lv1, 1.0 at Lv10
        let dev_deg = 8.5 - t * 6.9;   // Lv9-10: ~1.6-2.3 deg spread
        let fov_deg = 70.0 + t * 55.0; // Lv9-10: ~120 deg FOV
        Self {
            hp: if lv >= 9 { 110 } else { 100 },
            dev_rad: dev_deg.to_radians(),
            fire_interval_mul: 1.55 - t * 0.55,
            hit_precision: 0.35 + t * 0.52,
            reaction_sec: 0.62 - t * 0.44, // Lv9-10: ~0.18-0.23s
            fov_cos: (fov_deg * 0.5).to_radians().cos(),
            max_range: 42.0 + t * 38.0,
            respawn_sec: 3.5,
        }
    }
}

#[derive(Component)]
pub struct LocalBotEntity {
    pub slot: u16,
    pub name: String,
    pub team: u8,
    pub role: BotRole,
    pub chara_id: u32,
    pub weapon_id: u32,
    pub hp: i32,
    pub max_hp: i32,
    pub alive: bool,
    pub has_helmet: bool,
    pub helmet_popped: bool,
    pub invuln_until: f64,
    pub respawn_timer: f32,
    pub kcc: PbKccState,
    pub yaw: f32,
    pub pitch: f32,
    pub pose_seq: u64,
    pub nav_path: Vec<usize>,
    pub nav_cursor: usize,
    pub repath_timer: f32,
    pub fallback_target: Vec3,
    pub fire_cooldown: f32,
    pub react_timer: f32,
    pub burst_left: u8,
    pub c4_work_timer: f32,
    pub c4_site_idx: usize,
    pub step_acc: f32,
    pub step_idx: usize,
    pub rng_state: u64,
}

impl LocalBotEntity {
    fn next_rand_f32(&mut self) -> f32 {
        let mut x = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        self.rng_state = x;
        ((x >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

#[derive(Resource, Default)]
pub struct BotMatchAccumulator {
    pub tick_30hz_acc: f32,
}

// ---------------------------------------------------------------------------
// Spawn Tactical Squad Bots on Match Entry
// ---------------------------------------------------------------------------

const BOT_NAMES_RED: &[&str] = &[
    "ViperID", "Raptor99", "Kestrel", "SuryaRed", "ArkaPB", "NagaV", "BimaX",
];
const BOT_NAMES_BLUE: &[&str] = &[
    "FrostByte", "NeonWolf", "AegisCT", "Guntur7", "RakaBlue", "ZeroCool", "CobraZ",
];
const BOT_WEAPONS: &[u32] = &[
    105991, // AUG A3 Glacier
    103699, // AUG A3 Neon
    103913, // P90 Ext Glacier
    104078, // P90 Neon
    103004, // AUG A3
    104013, // Kriss S.V
    105992, // SC-2010 Glacier
];

#[allow(clippy::too_many_arguments)]
pub fn spawn_local_bots(
    mut commands: Commands,
    time: Res<Time>,
    room: Res<RoomState>,
    boot: Res<ClientBootConfig>,
    map_state: Res<MapRuntimeState>,
    chara_cat: Res<CharacterCatalog>,
    weapon_db: Res<WeaponDbRes>,
    asset_server: Res<AssetServer>,
    mut hitboxes: ResMut<SplitHitboxWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut acc: ResMut<BotMatchAccumulator>,
) {
    acc.tick_30hz_acc = 0.0;
    let total_bots = if room.bot_count > 0 {
        room.bot_count as usize
    } else if room.is_offline_practice || boot.auto_enter_match {
        boot.bot_count.max(6) as usize
    } else {
        0
    }
    .min(14);

    if total_bots == 0 {
        return;
    }

    let level = if room.bot_level > 0 {
        room.bot_level
    } else {
        boot.bot_level.clamp(1, 10)
    };
    let diff = BotDifficultyProfile::from_level(level);
    let now = time.elapsed_secs_f64();

    // Balance teams around local player
    let enemies_needed = (total_bots + 1) / 2;
    let allies_needed = total_bots - enemies_needed;
    let enemy_team = if room.local_team == 0 { 1 } else { 0 };

    let mut spawn_specs: Vec<(u16, u8, usize)> = Vec::new();
    for i in 0..enemies_needed {
        spawn_specs.push((100 + i as u16, enemy_team, i));
    }
    for i in 0..allies_needed {
        spawn_specs.push((120 + i as u16, room.local_team, i + 1));
    }

    let has_assets = boot.asset_base.is_some() || cfg!(target_arch = "wasm32");

    for (idx, (slot, team, team_slot_idx)) in spawn_specs.into_iter().enumerate() {
        let (spawn_pos, spawn_yaw) = map_state.pick_spawn(team, team_slot_idx);
        let role = match idx % 3 {
            0 => BotRole::Rusher,
            1 => BotRole::Flanker,
            _ => BotRole::Anchor,
        };
        let weapon_id = BOT_WEAPONS[idx % BOT_WEAPONS.len()];
        let chara_id = if team == 0 { 601001 } else { 602001 };
        let name = if team == 0 {
            BOT_NAMES_RED[team_slot_idx % BOT_NAMES_RED.len()].to_string()
        } else {
            BOT_NAMES_BLUE[team_slot_idx % BOT_NAMES_BLUE.len()].to_string()
        };

        let mut kcc = PbKccState::default();
        kcc.reset_at(spawn_pos);

        let body_color = if team == 0 {
            Color::srgb(0.84, 0.22, 0.20)
        } else {
            Color::srgb(0.08, 0.54, 0.84)
        };
        let body_mat = materials.add(StandardMaterial {
            base_color: body_color,
            perceptual_roughness: 0.55,
            metallic: 0.08,
            ..default()
        });
        let head_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.86, 0.72, 0.60),
            perceptual_roughness: 0.65,
            ..default()
        });
        let helmet_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.22, 0.26),
            perceptual_roughness: 0.45,
            metallic: 0.35,
            ..default()
        });

        let torso_mesh = meshes.add(Capsule3d::new(0.24, 0.68));
        let head_mesh = meshes.add(Sphere::new(0.165));
        let helmet_mesh = meshes.add(Sphere::new(0.195));
        let model_rel = chara_cat.resolve_model(chara_id, team);

        let bot_ent = commands
            .spawn((
                CombatWorldEntity,
                MatchWorldEntity,
                LocalBotEntity {
                    slot,
                    name,
                    team,
                    role,
                    chara_id,
                    weapon_id,
                    hp: diff.hp,
                    max_hp: diff.hp,
                    alive: true,
                    has_helmet: true,
                    helmet_popped: false,
                    invuln_until: now + 2.5,
                    respawn_timer: 0.0,
                    kcc,
                    yaw: spawn_yaw,
                    pitch: 0.0,
                    pose_seq: 1,
                    nav_path: Vec::new(),
                    nav_cursor: 0,
                    repath_timer: 0.1 * idx as f32,
                    fallback_target: Vec3::new((idx as f32 - 3.0) * 4.0, 0.0, 0.0),
                    fire_cooldown: 0.5,
                    react_timer: 0.0,
                    burst_left: 0,
                    c4_work_timer: 0.0,
                    c4_site_idx: idx % 2,
                    step_acc: 0.0,
                    step_idx: idx,
                    rng_state: 0x1337_BEEF_CAFE_0001_u64.wrapping_add((idx as u64 + 1) * 9973),
                },
                Transform::from_translation(spawn_pos).with_rotation(Quat::from_rotation_y(-spawn_yaw)),
                Visibility::Inherited,
            ))
            .with_children(|parent| {
                if has_assets {
                    let scene_h: Handle<Scene> =
                        asset_server.load(boot.resolve_bevy_asset_path(&format!("{model_rel}#Scene0")));
                    parent.spawn((
                        SceneRoot(scene_h),
                        Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
                    ));
                } else {
                    parent.spawn((
                        Mesh3d(torso_mesh),
                        MeshMaterial3d(body_mat),
                        Transform::from_xyz(0.0, 0.85, 0.0),
                    ));
                    parent.spawn((
                        Mesh3d(head_mesh),
                        MeshMaterial3d(head_mat),
                        Transform::from_xyz(0.0, 1.56, 0.0),
                    ));
                    parent.spawn((
                        HeadgearAccessoryEntity {
                            owner_slot: slot,
                            is_helmet: true,
                        },
                        Mesh3d(helmet_mesh),
                        MeshMaterial3d(helmet_mat),
                        Transform::from_xyz(0.0, 1.63, 0.0).with_scale(Vec3::new(1.0, 0.75, 1.05)),
                    ));
                }
            })
            .id();

        let _ = spawn_3pv_weapon_lod_child(
            &mut commands,
            bot_ent,
            weapon_id,
            &weapon_db,
            &boot,
            &asset_server,
            &mut meshes,
            &mut materials,
        );

        hitboxes.upsert_actor(
            slot,
            team,
            true,
            true,
            true,
            true,
            spawn_pos,
            spawn_yaw,
            false,
            1,
        );
    }
}

// ---------------------------------------------------------------------------
// 30 Hz Tactical Bot Simulation (`NavGraph` + Smoke/LOS + Combat + Bomb AI)
// ---------------------------------------------------------------------------

#[derive(bevy::ecs::system::SystemParam)]
pub struct BotSimEnv<'w> {
    time: Res<'w, Time>,
    room: Res<'w, RoomState>,
    boot: Res<'w, ClientBootConfig>,
    mov_cfg: Res<'w, MovementConfig>,
    coll_world: Res<'w, MapCollisionWorld>,
    smoke_field: Res<'w, ActiveSmokeField>,
    weapon_db: Res<'w, WeaponDbRes>,
    asset_server: Res<'w, AssetServer>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct BotSimState<'w> {
    acc: ResMut<'w, BotMatchAccumulator>,
    map_state: ResMut<'w, MapRuntimeState>,
    hitboxes: ResMut<'w, SplitHitboxWorld>,
    combat: ResMut<'w, PlayerCombatState>,
    bomb: ResMut<'w, BombModeState>,
    hud: ResMut<'w, MatchHudState>,
    banners: ResMut<'w, KillBannerFeedState>,
    audio_bank: ResMut<'w, MatchAudioBank>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

#[allow(clippy::too_many_arguments)]
pub fn update_local_bots_30hz(
    mut commands: Commands,
    env: BotSimEnv<'_>,
    state: BotSimState<'_>,
    mut bots_q: Query<(Entity, &mut LocalBotEntity, &mut Transform, &mut Visibility)>,
    cam_q: Query<&Transform, (With<MatchPlayerCamera>, Without<LocalBotEntity>)>,
    c4_q: Query<Entity, With<PlantedC4Entity>>,
) {
    let BotSimEnv {
        time,
        room,
        boot,
        mov_cfg,
        coll_world,
        smoke_field,
        weapon_db,
        asset_server,
    } = env;
    let BotSimState {
        mut acc,
        mut map_state,
        mut hitboxes,
        mut combat,
        mut bomb,
        mut hud,
        mut banners,
        mut audio_bank,
        mut meshes,
        mut materials,
    } = state;
    let dt_frame = time.delta_secs().min(0.05);
    acc.tick_30hz_acc += dt_frame;
    const STEP: f32 = 1.0 / 30.0;
    if acc.tick_30hz_acc < STEP {
        return;
    }
    let dt = STEP;
    acc.tick_30hz_acc -= STEP;

    if hud.pause_menu_open || hud.match_ended {
        return;
    }

    if map_state.spawns_from_json && map_state.collision_baked && !map_state.bots_snapped_to_map {
        for (_ent, mut bot, mut tf, _vis) in bots_q.iter_mut() {
            if bot.alive {
                let slot_offset = if bot.team == room.local_team {
                    ((bot.slot as usize).saturating_sub(120) + 1).max(1)
                } else {
                    (bot.slot as usize).saturating_sub(100)
                };
                let (mut spos, syaw) = map_state.pick_spawn(bot.team, slot_offset);
                if bot.team == room.local_team && spos.distance(combat.kcc.feet) < 2.2 {
                    let ang = (slot_offset as f32) * 1.4;
                    spos += Vec3::new(ang.cos() * 2.4, 0.0, ang.sin() * 2.4);
                }
                bot.kcc.reset_at(spos + Vec3::Y * 0.05);
                bot.yaw = syaw;
                tf.translation = spos + Vec3::Y * 0.05;
                tf.rotation = Quat::from_rotation_y(-syaw);
            }
        }
        map_state.bots_snapped_to_map = true;
    }

    let now = time.elapsed_secs_f64();
    let level = if room.bot_level > 0 {
        room.bot_level
    } else {
        boot.bot_level.clamp(1, 10)
    };
    let diff = BotDifficultyProfile::from_level(level);
    let listener_pos = cam_q
        .get_single()
        .map(|t| t.translation)
        .unwrap_or_else(|_| combat.eye_pos());

    // Snapshot positions & teams for peer-bot targeting + separation without double-borrowing Query
    #[derive(Clone, Copy)]
    struct BotSnapshot {
        slot: u16,
        team: u8,
        alive: bool,
        feet: Vec3,
    }
    let snapshots: Vec<BotSnapshot> = bots_q
        .iter()
        .map(|(_, b, _, _)| BotSnapshot {
            slot: b.slot,
            team: b.team,
            alive: b.alive,
            feet: b.kcc.feet,
        })
        .collect();

    // Collect occupied nav nodes for corridor crowd avoidance
    let mut occupied_nodes: Vec<usize> = Vec::new();
    if let Some(nav) = map_state.nav_graph.as_ref() {
        for s in &snapshots {
            if s.alive {
                if let Some(n) = nav.nearest(s.feet.to_array(), 2) {
                    occupied_nodes.push(n);
                }
            }
        }
    }

    // Determine closest alive Blue bot for C4 defuse assignment when bomb is planted
    let defuser_slot: Option<u16> = if bomb.active && bomb.planted {
        snapshots
            .iter()
            .filter(|s| s.alive && s.team == 1)
            .min_by(|a, b| {
                a.feet
                    .distance_squared(bomb.planted_pos)
                    .total_cmp(&b.feet.distance_squared(bomb.planted_pos))
            })
            .map(|s| s.slot)
    } else {
        None
    };

    for (_ent, mut bot, mut tf, mut vis) in bots_q.iter_mut() {
        if !bot.alive {
            *vis = Visibility::Hidden;
            bot.respawn_timer -= dt;
            if bot.respawn_timer <= 0.0 && !room.is_bomb_mission {
                let (spos, syaw) = map_state.pick_spawn(bot.team, (bot.slot as usize) % 6);
                bot.kcc.reset_at(spos);
                bot.yaw = syaw;
                bot.hp = bot.max_hp;
                bot.alive = true;
                bot.has_helmet = true;
                bot.helmet_popped = false;
                bot.invuln_until = now + 2.5;
                bot.pose_seq = bot.pose_seq.wrapping_add(1);
                tf.translation = spos;
                tf.rotation = Quat::from_rotation_y(-syaw);
                *vis = if (bot.kcc.feet + Vec3::Y * 1.2).distance(listener_pos) < 0.95 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
                hitboxes.upsert_actor(
                    bot.slot,
                    bot.team,
                    true,
                    true,
                    true,
                    true,
                    spos,
                    syaw,
                    false,
                    bot.pose_seq,
                );
            }
            continue;
        }

        *vis = if (bot.kcc.feet + Vec3::Y * 1.2).distance(listener_pos) < 0.95 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        bot.fire_cooldown = (bot.fire_cooldown - dt).max(0.0);
        bot.repath_timer -= dt;

        let bot_eye = bot.kcc.feet + Vec3::Y * 1.54;
        let bot_fwd = Vec3::new(-bot.yaw.sin(), 0.0, -bot.yaw.cos()).normalize_or_zero();

        // 1. Find nearest visible opposing target (player OR opposing bot), blocked by walls OR smoke!
        let mut best_target: Option<(Vec3, bool)> = None; // (eye_pos, is_local_player)
        let mut best_dist_sq = diff.max_range * diff.max_range;

        if combat.alive && room.local_team != bot.team {
            let p_eye = combat.eye_pos();
            let d_sq = bot_eye.distance_squared(p_eye);
            if d_sq < best_dist_sq {
                let to_p = (p_eye - bot_eye).normalize_or_zero();
                if (bot_fwd.dot(to_p) >= diff.fov_cos || d_sq < 64.0)
                    && coll_world.has_line_of_sight(bot_eye, p_eye)
                    && !smoke_field.is_smoke_occluded(bot_eye, p_eye)
                {
                    best_dist_sq = d_sq;
                    best_target = Some((p_eye, true));
                }
            }
        }

        for other in &snapshots {
            if !other.alive || other.team == bot.team || other.slot == bot.slot {
                continue;
            }
            let o_eye = other.feet + Vec3::Y * 1.5;
            let d_sq = bot_eye.distance_squared(o_eye);
            if d_sq < best_dist_sq {
                let to_o = (o_eye - bot_eye).normalize_or_zero();
                if (bot_fwd.dot(to_o) >= diff.fov_cos || d_sq < 64.0)
                    && coll_world.has_line_of_sight(bot_eye, o_eye)
                    && !smoke_field.is_smoke_occluded(bot_eye, o_eye)
                {
                    best_dist_sq = d_sq;
                    best_target = Some((o_eye, false));
                }
            }
        }

        // 2. Determine tactical goal (Bomb Mission AI OR Role patrol/push)
        let mut goal_pos = bot.fallback_target;
        let mut performing_c4 = false;

        if bomb.active {
            if bot.team == 0 && !bomb.planted && !map_state.bomb_sites.is_empty() && bot.role == BotRole::Rusher {
                let site = &map_state.bomb_sites[bot.c4_site_idx % map_state.bomb_sites.len()];
                goal_pos = site.center;
                if bot.kcc.feet.distance(site.center) <= site.radius.max(2.0) && best_target.is_none() {
                    performing_c4 = true;
                    bot.c4_work_timer += dt;
                    if bot.c4_work_timer >= 5.0 {
                        bot.c4_work_timer = 0.0;
                        trigger_c4_planted(
                            &mut commands,
                            &mut bomb,
                            &mut hud,
                            &mut audio_bank,
                            &asset_server,
                            &boot,
                            &mut meshes,
                            &mut materials,
                            site.name.clone(),
                            bot.kcc.feet + Vec3::Y * 0.06,
                            listener_pos,
                        );
                    }
                } else {
                    bot.c4_work_timer = 0.0;
                }
            } else if bot.team == 1 && bomb.planted && defuser_slot == Some(bot.slot) {
                goal_pos = bomb.planted_pos;
                if bot.kcc.feet.distance(bomb.planted_pos) <= 2.0 && best_target.is_none() {
                    performing_c4 = true;
                    bot.c4_work_timer += dt;
                    if bot.c4_work_timer >= 7.0 {
                        bot.c4_work_timer = 0.0;
                        trigger_c4_defused(
                            &mut commands,
                            &mut bomb,
                            &mut hud,
                            &mut audio_bank,
                            &asset_server,
                            &boot,
                            listener_pos,
                            &c4_q,
                        );
                    }
                } else {
                    bot.c4_work_timer = 0.0;
                }
            } else if !map_state.bomb_sites.is_empty() {
                let site = &map_state.bomb_sites[bot.c4_site_idx % map_state.bomb_sites.len()];
                goal_pos = site.center;
            }
        } else if let Some((t_pos, _)) = best_target {
            goal_pos = t_pos;
        } else {
            // Patrol between enemy spawn & flanking waypoints
            if bot.kcc.feet.distance(bot.fallback_target) < 2.5 || bot.repath_timer <= 0.0 {
                let enemy_team = if bot.team == 0 { 1 } else { 0 };
                let (epos, _) = map_state.pick_spawn(enemy_team, (bot.slot as usize) % 6);
                let flank_x = match bot.role {
                    BotRole::Flanker => if bot.slot % 2 == 0 { 10.0 } else { -10.0 },
                    BotRole::Anchor => if bot.slot % 2 == 0 { 5.0 } else { -5.0 },
                    BotRole::Rusher => 0.0,
                };
                bot.fallback_target = match bot.role {
                    BotRole::Anchor => (bot.kcc.feet * 0.4 + epos * 0.6) + Vec3::X * flank_x,
                    _ => epos + Vec3::X * flank_x,
                };
                goal_pos = bot.fallback_target;
            }
        }

        // 3. Pathfind via `pb_nav::NavGraph` with corridor crowd avoidance
        if !performing_c4 && bot.repath_timer <= 0.0 {
            bot.repath_timer = 0.65 + bot.next_rand_f32() * 0.35;
            if let Some(nav) = map_state.nav_graph.as_ref() {
                if let (Some(start), Some(goal)) = (
                    nav.nearest(bot.kcc.feet.to_array(), 3),
                    nav.nearest(goal_pos.to_array(), 4),
                ) {
                    if let Some(path) = nav.path(start, goal, &occupied_nodes, 4.0, 6.0) {
                        bot.nav_path = path;
                        bot.nav_cursor = if bot.nav_path.len() > 1 { 1 } else { 0 };
                    }
                }
            }
        }

        // Resolve steering vector
        let mut steer_target = goal_pos;
        if let Some(nav) = map_state.nav_graph.as_ref() {
            if let Some(&node_idx) = bot.nav_path.get(bot.nav_cursor) {
                if let Some(wp) = nav.node_pos(node_idx) {
                    let wp_v = Vec3::from_array(wp);
                    if Vec2::new(wp_v.x - bot.kcc.feet.x, wp_v.z - bot.kcc.feet.z).length() < 1.1 {
                        if bot.nav_cursor + 1 < bot.nav_path.len() {
                            bot.nav_cursor += 1;
                        }
                    }
                    if let Some(&cur_idx) = bot.nav_path.get(bot.nav_cursor) {
                        if let Some(cur_wp) = nav.node_pos(cur_idx) {
                            steer_target = Vec3::from_array(cur_wp);
                        }
                    }
                }
            }
        }

        let mut wish_xz = if performing_c4 {
            Vec2::ZERO
        } else {
            Vec2::new(steer_target.x - bot.kcc.feet.x, steer_target.z - bot.kcc.feet.z)
                .normalize_or_zero()
        };

        // Lateral peer separation so bots don't stack in doorways
        if !performing_c4 {
            for other in &snapshots {
                if other.alive && other.slot != bot.slot {
                    let diff_xz = Vec2::new(
                        bot.kcc.feet.x - other.feet.x,
                        bot.kcc.feet.z - other.feet.z,
                    );
                    let d = diff_xz.length();
                    if d > 0.001 && d < 1.25 {
                        wish_xz += (diff_xz / d) * ((1.25 - d) * 1.4);
                    }
                }
            }
            wish_xz = wish_xz.clamp_length_max(1.0);
        }

        // Engage visible enemy target
        let mut crouch_now = performing_c4;
        if let Some((t_eye, is_player)) = best_target {
            let aim_vec = t_eye - bot_eye;
            let desired_yaw = (-aim_vec.x).atan2(-aim_vec.z);
            let dyaw = wrap_angle(desired_yaw - bot.yaw);
            bot.yaw = wrap_angle(bot.yaw + dyaw.clamp(-6.5 * dt, 6.5 * dt));

            // Strafe / crouch in gunfight
            if best_dist_sq < 225.0 && !performing_c4 {
                crouch_now = bot.slot % 3 == 0;
                let strafe_dir = if (now * 1.4 + bot.slot as f64).sin() >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let right = Vec2::new(bot.yaw.cos(), -bot.yaw.sin());
                wish_xz = (right * strafe_dir * 0.65).clamp_length_max(1.0);
            }

            bot.react_timer += dt;
            if bot.react_timer >= diff.reaction_sec && bot.fire_cooldown <= 0.0 {
                let spec = weapon_db.get_or_default(bot.weapon_id, 0);
                bot.fire_cooldown = (spec.fire_delay * diff.fire_interval_mul).max(0.08);
                let aim_dir = (t_eye - bot_eye).normalize_or_zero();
                let rx = (bot.next_rand_f32() - 0.5) * 2.0 * diff.dev_rad;
                let ry = (bot.next_rand_f32() - 0.5) * 2.0 * diff.dev_rad;
                let right3 = Vec3::new(bot.yaw.cos(), 0.0, -bot.yaw.sin());
                let shot_dir = (aim_dir + right3 * rx + Vec3::Y * ry).normalize_or_zero();

                play_weapon_fire_sfx(
                    &mut commands,
                    &asset_server,
                    &boot,
                    &mut audio_bank,
                    &spec.family,
                    &spec.sfx_hint,
                    spec.is_silenced,
                    listener_pos,
                    Some(bot_eye),
                );

                // Visual tracer from bot
                let tracer_mat = materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    emissive: LinearRgba::rgb(1.4, 0.95, 0.35),
                    unlit: true,
                    ..default()
                });
                let tracer_end = bot_eye + shot_dir * best_dist_sq.sqrt().min(45.0);
                let mid = bot_eye.lerp(tracer_end, 0.5);
                let span = (tracer_end - bot_eye).length().max(0.2);
                let look = Transform::from_translation(mid)
                    .looking_at(tracer_end, Vec3::Y)
                    .rotation;
                commands.spawn((
                    CombatWorldEntity,
                    BulletTracerEntity { age: 0.0, life: 0.06 },
                    Mesh3d(meshes.add(Cuboid::new(0.012, 0.012, 1.0))),
                    MeshMaterial3d(tracer_mat),
                    Transform::from_translation(mid)
                        .with_rotation(look)
                        .with_scale(Vec3::new(1.0, 1.0, span)),
                ));

                if is_player && combat.alive && now >= combat.invuln_until {
                    let hit_roll = bot.next_rand_f32();
                    if hit_roll <= diff.hit_precision * 0.45 {
                        let raw_dmg = (spec.damage * 0.58).round() as i32;
                        let armor_absorb = (raw_dmg / 4).min(combat.armor);
                        combat.armor -= armor_absorb;
                        let net_dmg = (raw_dmg - armor_absorb).max(1);
                        combat.hp = (combat.hp - net_dmg).max(0);
                        combat.damage_dir_timer = 0.75;
                        combat.damage_dir_angle = (-bot_eye.x + combat.kcc.feet.x)
                            .atan2(-bot_eye.z + combat.kcc.feet.z)
                            - combat.yaw;

                        if combat.hp <= 0 {
                            combat.alive = false;
                            combat.respawn_timer = 4.0;
                            hud.deaths += 1;
                            if bot.team == 0 {
                                hud.red_score += 1;
                            } else {
                                hud.blue_score += 1;
                            }
                            let _ = banners.push_kill(
                                bot.name.clone(),
                                bot.team,
                                "Kamu".to_string(),
                                room.local_team,
                                spec.id,
                                spec.name.clone(),
                                false,
                                1,
                                false,
                                false,
                            );
                        }
                    }
                }
            }
        } else {
            bot.react_timer = 0.0;
            if wish_xz.length_squared() > 0.01 {
                let target_yaw = (-wish_xz.x).atan2(-wish_xz.y);
                let dyaw = wrap_angle(target_yaw - bot.yaw);
                bot.yaw = wrap_angle(bot.yaw + dyaw.clamp(-5.5 * dt, 5.5 * dt));
            }
        }

        let prev = bot.kcc.feet;
        let move_speed = if crouch_now {
            mov_cfg.crouch_speed
        } else {
            mov_cfg.run_speed * 0.92
        };
        let _ = kcc_step(
            &mut bot.kcc,
            &coll_world,
            &mov_cfg,
            wish_xz,
            move_speed,
            false,
            crouch_now,
            dt,
        );

        let moved = Vec2::new(bot.kcc.feet.x - prev.x, bot.kcc.feet.z - prev.z).length();
        if moved > 0.002 {
            bot.pose_seq = bot.pose_seq.wrapping_add(1);
            bot.step_acc += moved;
            if bot.step_acc >= 2.2 {
                bot.step_acc = 0.0;
                bot.step_idx = bot.step_idx.wrapping_add(1);
                play_footstep_sfx(
                    &mut commands,
                    &asset_server,
                    &boot,
                    &mut audio_bank,
                    bot.step_idx,
                    bot.kcc.feet,
                    listener_pos,
                    false,
                );
            }
        }

        tf.translation = bot.kcc.feet;
        tf.rotation = Quat::from_rotation_y(-bot.yaw);

        hitboxes.upsert_actor(
            bot.slot,
            bot.team,
            true,
            true,
            bot.has_helmet && !bot.helmet_popped,
            now < bot.invuln_until,
            bot.kcc.feet,
            bot.yaw,
            crouch_now,
            bot.pose_seq,
        );
    }
}

/// Applies `PendingBotHits`, awards kills/headshots, updates weapon-exclusive Glacier/Neon Kill Banners & audio.
#[allow(clippy::too_many_arguments)]
pub fn process_local_bot_hits(
    mut commands: Commands,
    weapon_db: Res<WeaponDbRes>,
    boot: Res<ClientBootConfig>,
    asset_server: Res<AssetServer>,
    room: Res<RoomState>,
    mut pending: ResMut<PendingBotHits>,
    mut combat: ResMut<PlayerCombatState>,
    mut hitboxes: ResMut<SplitHitboxWorld>,
    mut hud: ResMut<MatchHudState>,
    mut banners: ResMut<KillBannerFeedState>,
    mut audio_bank: ResMut<MatchAudioBank>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut bots_q: Query<(&mut LocalBotEntity, &mut Visibility)>,
) {
    if pending.events.is_empty() {
        return;
    }
    let events = std::mem::take(&mut pending.events);

    for ev in events {
        for (mut bot, mut vis) in bots_q.iter_mut() {
            if bot.slot != ev.bot_slot || !bot.alive {
                continue;
            }
            if ev.helmet_blocked {
                bot.helmet_popped = true;
            }
            bot.hp = (bot.hp - ev.damage).max(0);
            if bot.hp == 0 {
                bot.alive = false;
                bot.respawn_timer = 3.5;
                *vis = Visibility::Hidden;
                hitboxes.upsert_actor(
                    bot.slot,
                    bot.team,
                    true,
                    false,
                    false,
                    false,
                    bot.kcc.feet,
                    bot.yaw,
                    false,
                    bot.pose_seq.wrapping_add(1),
                );

                // Drop bot weapon on floor (`pbDrop.ts`)
                let spec = weapon_db.get_or_default(bot.weapon_id, 0);
                spawn_dropped_weapon(
                    &mut commands,
                    &weapon_db,
                    &boot,
                    &asset_server,
                    &mut meshes,
                    &mut materials,
                    0,
                    bot.weapon_id,
                    spec.clip_size,
                    spec.reserve_max / 2,
                    bot.kcc.feet + Vec3::Y * 0.9,
                    Vec3::new(0.4, 2.2, -0.3),
                );

                // Player kill reward & weapon-exclusive Glacier/Neon Kill Banner
                hud.kills += 1;
                if ev.headshot {
                    hud.headshots += 1;
                }
                if room.local_team == 0 {
                    hud.red_score += 1;
                } else {
                    hud.blue_score += 1;
                }

                combat.streak_kills += 1;
                combat.streak_window_left = 4.5;

                let banner_opt = banners.push_kill(
                    "Kamu".to_string(),
                    room.local_team,
                    bot.name.clone(),
                    bot.team,
                    ev.weapon_id,
                    ev.weapon_name.clone(),
                    ev.headshot,
                    combat.streak_kills,
                    ev.piercing,
                    true,
                );

                let mark_key = if ev.piercing {
                    "piercing"
                } else if combat.streak_kills >= 4 {
                    "chainKiller"
                } else if combat.streak_kills == 3 {
                    "tripleKill"
                } else if combat.streak_kills == 2 {
                    "doubleKill"
                } else if ev.headshot {
                    "headshot"
                } else {
                    "kill"
                };
                play_announce_sfx(
                    &mut commands,
                    &asset_server,
                    &boot,
                    &mut audio_bank,
                    mark_key,
                );
                let _ = (banner_opt, weapon_theme(ev.weapon_id, &ev.weapon_name));
            }
            break;
        }
    }
}

fn wrap_angle(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}
