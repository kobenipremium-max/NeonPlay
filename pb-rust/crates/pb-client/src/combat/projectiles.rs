use bevy::prelude::*;

use crate::config::ClientBootConfig;
use crate::engine::audio::{
    MatchAudioBank, play_announce_sfx, play_c4_sfx, play_sound_3d,
};
use crate::engine::collision::MapCollisionWorld;
use crate::engine::graphics::MatchPlayerCamera;
use crate::engine::map_loader::{
    BreakablePropEntity, MapRuntimeState, damage_breakable_prop,
};
use crate::net::MatchNetClient;
use crate::state::{AccountState, MatchHudState, RoomState};

use super::hitbox::SplitHitboxWorld;
use super::weapons::{
    CombatWorldEntity, LocalBotHitEvent, PendingBotHits, PlayerCombatState, TouchCombatInput,
    WeaponDbRes,
};

// ---------------------------------------------------------------------------
// Throwables: Frag, Smoke, Flashbang, C5
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThrowableKind {
    Frag,
    Smoke,
    Flashbang,
    C5,
}

impl ThrowableKind {
    pub fn from_weapon(weapon_id: u32, name: &str) -> Self {
        let low = name.to_ascii_lowercase();
        if low.contains("smoke") || weapon_id == 501001 || weapon_id == 501003 {
            Self::Smoke
        } else if low.contains("flash") || weapon_id == 501002 || weapon_id == 501004 {
            Self::Flashbang
        } else if low.contains("c5") || low.contains("claymore") {
            Self::C5
        } else {
            Self::Frag
        }
    }
}

#[derive(Component)]
pub struct ThrownProjectileEntity {
    pub kind: ThrowableKind,
    pub weapon_id: u32,
    pub weapon_name: String,
    pub owner_slot: u16,
    pub owner_team: u8,
    pub vel: Vec3,
    pub fuse_left: f32,
    pub bounces: u8,
    pub stuck: bool,
}

#[derive(Component)]
pub struct ActiveSmokeCloud {
    pub center: Vec3,
    pub radius: f32,
    pub time_left: f32,
    pub total_life: f32,
}

#[derive(Component)]
pub struct FragBlastRing {
    pub age: f32,
    pub life: f32,
    pub max_radius: f32,
}

/// Resource tracking active smoke clouds for `O(N)` AI/bot LOS occlusion checks.
#[derive(Resource, Default)]
pub struct ActiveSmokeField {
    pub clouds: Vec<(Vec3, f32)>,
}

impl ActiveSmokeField {
    pub fn is_smoke_occluded(&self, a: Vec3, b: Vec3) -> bool {
        let ab = b - a;
        let ab_len_sq = ab.length_squared();
        if ab_len_sq < 1e-6 {
            return false;
        }
        for &(center, radius) in &self.clouds {
            let t = ((center - a).dot(ab) / ab_len_sq).clamp(0.0, 1.0);
            let closest = a + ab * t;
            if closest.distance_squared(center) <= radius * radius {
                return true;
            }
        }
        false
    }
}

// ---------------------------------------------------------------------------
// Bomb Mission C4 State (`bombMode.ts` parity)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BombInteractionKind {
    None,
    Planting,
    Defusing,
}

#[derive(Component)]
pub struct PlantedC4Entity {
    pub site_name: String,
    pub pos: Vec3,
}

#[derive(Resource)]
pub struct BombModeState {
    pub active: bool,
    pub planted: bool,
    pub exploded: bool,
    pub defused: bool,
    pub planted_site: String,
    pub planted_pos: Vec3,
    pub fuse_left: f32,
    pub beep_accum: f32,
    pub interaction: BombInteractionKind,
    pub interaction_progress: f32,
    pub interaction_duration: f32,
    pub active_site_name: Option<String>,
    pub c4_carrier_slot: u16,
}

impl Default for BombModeState {
    fn default() -> Self {
        Self {
            active: false,
            planted: false,
            exploded: false,
            defused: false,
            planted_site: String::new(),
            planted_pos: Vec3::ZERO,
            fuse_left: 42.0,
            beep_accum: 0.0,
            interaction: BombInteractionKind::None,
            interaction_progress: 0.0,
            interaction_duration: 5.0,
            active_site_name: None,
            c4_carrier_slot: 0,
        }
    }
}

pub fn enter_bomb_mode(
    mut bomb: ResMut<BombModeState>,
    mut smoke_field: ResMut<ActiveSmokeField>,
    room: Res<RoomState>,
) {
    *bomb = BombModeState::default();
    bomb.active = room.is_bomb_mission;
    bomb.c4_carrier_slot = room.local_slot as u16;
    smoke_field.clouds.clear();
}

pub fn exit_bomb_mode(
    mut bomb: ResMut<BombModeState>,
    mut smoke_field: ResMut<ActiveSmokeField>,
) {
    *bomb = BombModeState::default();
    smoke_field.clouds.clear();
}

/// Spawns thrown grenades queued by player firing OR local AI bots.
#[allow(clippy::too_many_arguments)]
pub fn process_pending_throwables(
    mut commands: Commands,
    weapon_db: Res<WeaponDbRes>,
    room: Res<RoomState>,
    mut combat: ResMut<PlayerCombatState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(pending) = combat.pending_throw.take() else {
        return;
    };
    let spec = weapon_db.get_or_default(pending.weapon_id, pending.slot_idx);
    let kind = ThrowableKind::from_weapon(spec.id, &spec.name);
    spawn_throwable_projectile(
        &mut commands,
        &mut meshes,
        &mut materials,
        kind,
        spec.id,
        spec.name,
        room.local_slot as u16,
        room.local_team,
        pending.origin,
        pending.dir,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_throwable_projectile(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    kind: ThrowableKind,
    weapon_id: u32,
    weapon_name: String,
    owner_slot: u16,
    owner_team: u8,
    origin: Vec3,
    dir: Vec3,
) {
    let color = match kind {
        ThrowableKind::Frag => Color::srgb(0.24, 0.34, 0.22),
        ThrowableKind::Smoke => Color::srgb(0.55, 0.58, 0.62),
        ThrowableKind::Flashbang => Color::srgb(0.75, 0.78, 0.85),
        ThrowableKind::C5 => Color::srgb(0.22, 0.22, 0.25),
    };
    let fuse = match kind {
        ThrowableKind::Frag => 2.5,
        ThrowableKind::Smoke => 1.6,
        ThrowableKind::Flashbang => 1.5,
        ThrowableKind::C5 => 4.5,
    };
    let speed = match kind {
        ThrowableKind::C5 => 10.5,
        _ => 17.5,
    };

    let mat = materials.add(StandardMaterial {
        base_color: color,
        metallic: 0.45,
        perceptual_roughness: 0.45,
        ..default()
    });
    let mesh = meshes.add(Sphere::new(0.08));
    commands.spawn((
        CombatWorldEntity,
        ThrownProjectileEntity {
            kind,
            weapon_id,
            weapon_name,
            owner_slot,
            owner_team,
            vel: dir.normalize_or_zero() * speed + Vec3::Y * 3.2,
            fuse_left: fuse,
            bounces: 0,
            stuck: false,
        },
        Mesh3d(mesh),
        MeshMaterial3d(mat),
        Transform::from_translation(origin),
    ));
}

#[allow(clippy::too_many_arguments)]
#[derive(bevy::ecs::system::SystemParam)]
pub struct ThrowSimRes<'w> {
    time: Res<'w, Time>,
    coll_world: ResMut<'w, MapCollisionWorld>,
    hitboxes: Res<'w, SplitHitboxWorld>,
    room: Res<'w, RoomState>,
    combat: ResMut<'w, PlayerCombatState>,
    pending_hits: ResMut<'w, PendingBotHits>,
    audio_bank: ResMut<'w, MatchAudioBank>,
    asset_server: Res<'w, AssetServer>,
    boot: Res<'w, ClientBootConfig>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    smoke_field: ResMut<'w, ActiveSmokeField>,
}

#[allow(clippy::too_many_arguments)]
pub fn update_throwables_and_smoke(
    mut commands: Commands,
    res: ThrowSimRes<'_>,
    mut coll_world_mut_props: Query<(&mut BreakablePropEntity, &mut Visibility)>,
    mut proj_q: Query<(Entity, &mut ThrownProjectileEntity, &mut Transform)>,
    mut smoke_q: Query<(Entity, &mut ActiveSmokeCloud, &mut Transform), Without<ThrownProjectileEntity>>,
    mut blast_q: Query<
        (Entity, &mut FragBlastRing, &mut Transform),
        (Without<ThrownProjectileEntity>, Without<ActiveSmokeCloud>),
    >,
    cam_q: Query<&Transform, (With<MatchPlayerCamera>, Without<ThrownProjectileEntity>, Without<ActiveSmokeCloud>, Without<FragBlastRing>)>,
) {
    let ThrowSimRes {
        time,
        mut coll_world,
        hitboxes,
        room,
        mut combat,
        mut pending_hits,
        mut audio_bank,
        asset_server,
        boot,
        mut meshes,
        mut materials,
        mut smoke_field,
    } = res;
    let dt = time.delta_secs().min(0.05);
    let listener_pos = cam_q
        .get_single()
        .map(|t| t.translation)
        .unwrap_or_else(|_| combat.eye_pos());
    let listener_fwd = cam_q
        .get_single()
        .map(|t| t.forward().as_vec3())
        .unwrap_or(Vec3::NEG_Z);

    let mut detonate_list: Vec<(Entity, ThrowableKind, u32, String, u16, u8, Vec3)> = Vec::new();

    for (ent, mut proj, mut tf) in proj_q.iter_mut() {
        proj.fuse_left -= dt;
        if proj.fuse_left <= 0.0 {
            detonate_list.push((
                ent,
                proj.kind,
                proj.weapon_id,
                proj.weapon_name.clone(),
                proj.owner_slot,
                proj.owner_team,
                tf.translation,
            ));
            continue;
        }
        if proj.stuck {
            continue;
        }

        proj.vel.y -= 15.5 * dt;
        let step = proj.vel * dt;
        let step_len = step.length();
        if step_len > 1e-5 {
            let dir = step / step_len;
            if let Some(hit) = coll_world.raycast(tf.translation, dir, step_len + 0.09) {
                tf.translation = hit.point + hit.normal * 0.09;
                if proj.kind == ThrowableKind::C5 {
                    proj.vel = Vec3::ZERO;
                    proj.stuck = true;
                } else {
                    let vn = proj.vel.dot(hit.normal);
                    if vn < 0.0 {
                        proj.vel = (proj.vel - 1.55 * vn * hit.normal) * 0.62;
                    }
                    proj.bounces = proj.bounces.saturating_add(1);
                }
            } else {
                tf.translation += step;
            }
        }
        if tf.translation.y < 0.08 {
            tf.translation.y = 0.08;
            if proj.vel.y < 0.0 {
                proj.vel.y = -proj.vel.y * 0.48;
                proj.vel.x *= 0.72;
                proj.vel.z *= 0.72;
            }
        }
    }

    for (ent, kind, weapon_id, weapon_name, owner_slot, owner_team, pos) in detonate_list {
        commands.entity(ent).despawn_recursive();
        match kind {
            ThrowableKind::Frag | ThrowableKind::C5 => {
                play_sound_3d(
                    &mut commands,
                    &asset_server,
                    &boot,
                    &mut audio_bank,
                    "sfx/explosion/Explosion_01",
                    pos,
                    listener_pos,
                    6.0,
                    70.0,
                    1.0,
                );
                // Expanding blast sphere visual
                let mat = materials.add(StandardMaterial {
                    base_color: Color::srgba(1.0, 0.58, 0.16, 0.78),
                    emissive: LinearRgba::rgb(2.2, 0.95, 0.2),
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    ..default()
                });
                let mesh = meshes.add(Sphere::new(1.0));
                commands.spawn((
                    CombatWorldEntity,
                    FragBlastRing {
                        age: 0.0,
                        life: 0.28,
                        max_radius: 5.5,
                    },
                    Mesh3d(mesh),
                    MeshMaterial3d(mat),
                    Transform::from_translation(pos).with_scale(Vec3::splat(0.4)),
                ));

                // Splash damage to local player
                let player_center = combat.kcc.feet + Vec3::Y * 0.9;
                let pdist = pos.distance(player_center);
                if pdist <= 8.5 && combat.alive {
                    if coll_world
                        .has_line_of_sight(pos + Vec3::Y * 0.2, player_center)
                    {
                        let falloff = (1.0 - pdist / 8.5).clamp(0.0, 1.0);
                        let self_mul = if owner_slot == room.local_slot as u16 { 0.65 } else { 1.0 };
                        let dmg = (115.0 * falloff * self_mul).round() as i32;
                        combat.hp = (combat.hp - dmg).max(0);
                        combat.damage_dir_timer = 0.85;
                    }
                }

                // Splash damage to bots/enemies
                for (slot, set) in &hitboxes.actors {
                    if !set.alive || (set.team == owner_team && *slot != owner_slot) {
                        continue;
                    }
                    let dist = pos.distance(set.torso.a);
                    if dist <= 8.5
                        && coll_world.has_line_of_sight(pos + Vec3::Y * 0.2, set.torso.a)
                    {
                        let falloff = (1.0 - dist / 8.5).clamp(0.0, 1.0);
                        let dmg = (115.0 * falloff).round() as i32;
                        if set.is_bot && dmg > 0 {
                            pending_hits.events.push(LocalBotHitEvent {
                                bot_slot: *slot,
                                damage: dmg,
                                headshot: false,
                                helmet_blocked: false,
                                zone: super::hitbox::HitZone::Torso,
                                weapon_id,
                                weapon_name: weapon_name.clone(),
                                hit_point: set.torso.a,
                                shot_dir: (set.torso.a - pos).normalize_or_zero(),
                                piercing: false,
                            });
                        }
                    }
                }

                // Nearby breakable props
                let mut prop_indices: Vec<usize> = Vec::new();
                for (prop, _) in coll_world_mut_props.iter() {
                    if !prop.broken && prop.center.distance(pos) <= 7.5 {
                        prop_indices.push(prop.prop_index);
                    }
                }
                for pidx in prop_indices {
                    let _ = damage_breakable_prop(
                        pidx,
                        120.0,
                        &mut coll_world,
                        &mut coll_world_mut_props,
                    );
                }
            }
            ThrowableKind::Smoke => {
                play_sound_3d(
                    &mut commands,
                    &asset_server,
                    &boot,
                    &mut audio_bank,
                    "weapons/sfx/Common/Smoke",
                    pos,
                    listener_pos,
                    4.0,
                    45.0,
                    0.85,
                );
                let mat = materials.add(StandardMaterial {
                    base_color: Color::srgba(0.76, 0.79, 0.84, 0.72),
                    alpha_mode: AlphaMode::Blend,
                    perceptual_roughness: 1.0,
                    ..default()
                });
                let mesh = meshes.add(Sphere::new(1.0));
                commands.spawn((
                    CombatWorldEntity,
                    ActiveSmokeCloud {
                        center: pos + Vec3::Y * 1.4,
                        radius: 4.5,
                        time_left: 14.0,
                        total_life: 14.0,
                    },
                    Mesh3d(mesh),
                    MeshMaterial3d(mat),
                    Transform::from_translation(pos + Vec3::Y * 1.4).with_scale(Vec3::splat(4.5)),
                ));
            }
            ThrowableKind::Flashbang => {
                play_sound_3d(
                    &mut commands,
                    &asset_server,
                    &boot,
                    &mut audio_bank,
                    "weapons/sfx/Common/Flash",
                    pos,
                    listener_pos,
                    6.0,
                    55.0,
                    0.95,
                );
                let dist = pos.distance(listener_pos);
                if dist <= 18.0 && coll_world.has_line_of_sight(pos + Vec3::Y * 0.2, listener_pos)
                {
                    let to_flash = (pos - listener_pos).normalize_or_zero();
                    let look_dot = listener_fwd.dot(to_flash).clamp(-0.2, 1.0);
                    let dist_factor = (1.0 - dist / 18.0).clamp(0.15, 1.0);
                    let angle_factor = if look_dot > 0.2 { 1.0 } else { 0.35 };
                    combat.flash_blind_alpha =
                        combat.flash_blind_alpha.max((dist_factor * angle_factor).clamp(0.25, 1.0));
                }
            }
        }
    }

    // Update active smoke clouds + refresh ActiveSmokeField
    smoke_field.clouds.clear();
    for (ent, mut cloud, mut tf) in smoke_q.iter_mut() {
        cloud.time_left -= dt;
        if cloud.time_left <= 0.0 {
            commands.entity(ent).despawn_recursive();
            continue;
        }
        let fade = (cloud.time_left / 2.0).min(1.0);
        let r = cloud.radius * (0.45 + 0.55 * fade);
        tf.scale = Vec3::splat(r);
        smoke_field.clouds.push((cloud.center, r));
    }

    // Update explosion visual rings
    for (ent, mut ring, mut tf) in blast_q.iter_mut() {
        ring.age += dt;
        let u = (ring.age / ring.life).clamp(0.0, 1.0);
        if u >= 1.0 {
            commands.entity(ent).despawn_recursive();
            continue;
        }
        tf.scale = Vec3::splat(0.5 + u * ring.max_radius);
    }
}

/// Runs Bomb Mission C4 plant/defuse (`E` / touch hold), 42s fuse countdown, and accelerating beeps.
#[allow(clippy::too_many_arguments)]
#[derive(bevy::ecs::system::SystemParam)]
pub struct BombC4Inputs<'w> {
    time: Res<'w, Time>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    touch: Res<'w, TouchCombatInput>,
    account: Res<'w, AccountState>,
    room: Res<'w, RoomState>,
    map_state: Res<'w, MapRuntimeState>,
    combat: Res<'w, PlayerCombatState>,
    asset_server: Res<'w, AssetServer>,
    boot: Res<'w, ClientBootConfig>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct BombC4State<'w> {
    bomb: ResMut<'w, BombModeState>,
    hud: ResMut<'w, MatchHudState>,
    audio_bank: ResMut<'w, MatchAudioBank>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    net: ResMut<'w, MatchNetClient>,
}

pub fn update_bomb_mode_c4(
    mut commands: Commands,
    inputs: BombC4Inputs<'_>,
    state: BombC4State<'_>,
    c4_q: Query<Entity, With<PlantedC4Entity>>,
) {
    let BombC4Inputs {
        time,
        keys,
        touch,
        account,
        room,
        map_state,
        combat,
        asset_server,
        boot,
    } = inputs;
    let BombC4State {
        mut bomb,
        mut hud,
        mut audio_bank,
        mut meshes,
        mut materials,
        mut net,
    } = state;
    let dt = time.delta_secs().min(0.05);

    // Match round timer always ticks when match active
    if !hud.match_ended {
        hud.time_left_sec = (hud.time_left_sec - dt).max(0.0);
    }

    if !bomb.active {
        return;
    }

    let listener_pos = combat.eye_pos();
    let hold_e = keys.pressed(KeyCode::KeyE) || touch.c4_hold_active;

    // 1. Tick planted C4 fuse (42s) + accelerating beep SFX
    if bomb.planted && !bomb.exploded && !bomb.defused {
        bomb.fuse_left = (bomb.fuse_left - dt).max(0.0);
        hud.bomb_planted = true;
        hud.bomb_fuse_sec = bomb.fuse_left;

        let beep_interval = if bomb.fuse_left < 5.0 {
            0.22
        } else if bomb.fuse_left < 12.0 {
            0.45
        } else if bomb.fuse_left < 25.0 {
            0.75
        } else {
            1.0
        };
        bomb.beep_accum += dt;
        if bomb.beep_accum >= beep_interval {
            bomb.beep_accum = 0.0;
            play_c4_sfx(
                &mut commands,
                &asset_server,
                &boot,
                &mut audio_bank,
                "beep",
                bomb.planted_pos,
                listener_pos,
            );
        }

        if bomb.fuse_left <= 0.0 {
            bomb.exploded = true;
            hud.red_score += 1;
            hud.round_number += 1;
            play_c4_sfx(
                &mut commands,
                &asset_server,
                &boot,
                &mut audio_bank,
                "explode",
                bomb.planted_pos,
                listener_pos,
            );
            play_announce_sfx(
                &mut commands,
                &asset_server,
                &boot,
                &mut audio_bank,
                "bombExploded",
            );
        }
    }

    // 2. Local Player Planting (Red team) or Defusing (Blue team) within 2.0m reach
    bomb.active_site_name = None;
    if !combat.alive || bomb.exploded || bomb.defused {
        bomb.interaction = BombInteractionKind::None;
        bomb.interaction_progress = 0.0;
        return;
    }

    let p = combat.kcc.feet;
    if !bomb.planted && room.local_team == 0 {
        for site in &map_state.bomb_sites {
            let horiz = Vec2::new(p.x - site.center.x, p.z - site.center.z).length();
            let dy = (p.y - site.center.y).abs();
            if horiz <= site.radius.max(2.0) && dy <= 1.2 {
                bomb.active_site_name = Some(site.name.clone());
                break;
            }
        }
        if hold_e && bomb.active_site_name.is_some() {
            let dur = if account.c4_speed_kit { 3.0 } else { 5.0 };
            bomb.interaction = BombInteractionKind::Planting;
            bomb.interaction_duration = dur;
            bomb.interaction_progress += dt;
            if bomb.interaction_progress >= dur {
                let site_name = bomb.active_site_name.clone().unwrap_or_else(|| "A".into());
                let site_idx = if site_name.eq_ignore_ascii_case("B") { 1 } else { 0 };
                trigger_c4_planted(
                    &mut commands,
                    &mut bomb,
                    &mut hud,
                    &mut audio_bank,
                    &asset_server,
                    &boot,
                    &mut meshes,
                    &mut materials,
                    site_name,
                    p + Vec3::Y * 0.06,
                    listener_pos,
                );
                if !room.is_offline_practice {
                    net.send_bomb_plant(site_idx, bomb.planted_pos.to_array());
                }
            }
        } else {
            bomb.interaction = BombInteractionKind::None;
            bomb.interaction_progress = 0.0;
        }
    } else if bomb.planted && room.local_team == 1 {
        let horiz = Vec2::new(p.x - bomb.planted_pos.x, p.z - bomb.planted_pos.z).length();
        let dy = (p.y - bomb.planted_pos.y).abs();
        if horiz <= 2.0 && dy <= 1.2 {
            bomb.active_site_name = Some(bomb.planted_site.clone());
            if hold_e {
                let dur = if account.c4_speed_kit { 5.0 } else { 7.0 };
                bomb.interaction = BombInteractionKind::Defusing;
                bomb.interaction_duration = dur;
                bomb.interaction_progress += dt;
                if bomb.interaction_progress >= dur {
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
                    if !room.is_offline_practice {
                        net.send_bomb_defuse();
                    }
                }
            } else {
                bomb.interaction = BombInteractionKind::None;
                bomb.interaction_progress = 0.0;
            }
        } else {
            bomb.interaction = BombInteractionKind::None;
            bomb.interaction_progress = 0.0;
        }
    } else {
        bomb.interaction = BombInteractionKind::None;
        bomb.interaction_progress = 0.0;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn trigger_c4_planted(
    commands: &mut Commands,
    bomb: &mut BombModeState,
    hud: &mut MatchHudState,
    audio_bank: &mut MatchAudioBank,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    site_name: String,
    pos: Vec3,
    listener_pos: Vec3,
) {
    bomb.planted = true;
    bomb.exploded = false;
    bomb.defused = false;
    bomb.planted_site = site_name.clone();
    bomb.planted_pos = pos;
    bomb.fuse_left = 42.0;
    bomb.beep_accum = 0.0;
    bomb.interaction = BombInteractionKind::None;
    bomb.interaction_progress = 0.0;

    hud.bomb_planted = true;
    hud.bomb_fuse_sec = 42.0;

    let body_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.28, 0.22),
        metallic: 0.35,
        perceptual_roughness: 0.55,
        ..default()
    });
    let led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.15, 0.12),
        emissive: LinearRgba::rgb(2.5, 0.2, 0.1),
        unlit: true,
        ..default()
    });
    let body_mesh = meshes.add(Cuboid::new(0.28, 0.09, 0.20));
    let led_mesh = meshes.add(Cuboid::new(0.08, 0.02, 0.05));

    commands
        .spawn((
            CombatWorldEntity,
            PlantedC4Entity { site_name, pos },
            Transform::from_translation(pos),
            Visibility::Inherited,
        ))
        .with_children(|p| {
            p.spawn((Mesh3d(body_mesh), MeshMaterial3d(body_mat)));
            p.spawn((
                Mesh3d(led_mesh),
                MeshMaterial3d(led_mat),
                Transform::from_xyz(0.0, 0.055, 0.0),
            ));
        });

    play_c4_sfx(
        commands,
        asset_server,
        boot,
        audio_bank,
        "plant",
        pos,
        listener_pos,
    );
    play_announce_sfx(commands, asset_server, boot, audio_bank, "bombPlanted");
}

#[allow(clippy::too_many_arguments)]
pub fn trigger_c4_defused(
    commands: &mut Commands,
    bomb: &mut BombModeState,
    hud: &mut MatchHudState,
    audio_bank: &mut MatchAudioBank,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    listener_pos: Vec3,
    c4_q: &Query<Entity, With<PlantedC4Entity>>,
) {
    bomb.defused = true;
    bomb.planted = false;
    bomb.interaction = BombInteractionKind::None;
    bomb.interaction_progress = 0.0;

    hud.bomb_planted = false;
    hud.blue_score += 1;
    hud.round_number += 1;

    for ent in c4_q.iter() {
        commands.entity(ent).despawn_recursive();
    }
    play_c4_sfx(
        commands,
        asset_server,
        boot,
        audio_bank,
        "defuse",
        bomb.planted_pos,
        listener_pos,
    );
    play_announce_sfx(commands, asset_server, boot, audio_bank, "bombRemoved");
}
