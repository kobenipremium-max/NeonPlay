use bevy::prelude::*;
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};

use crate::config::{
    spawn_fetch_bytes, ClientBootConfig, FetchSlot, REMOTE_INTERP_BUFFER_SEC,
    REMOTE_MAX_SPEED_MPS, REMOTE_SNAP_DIST_M,
};
use crate::engine::collision::MapCollisionWorld;
use crate::engine::graphics::{GraphicsRuntimeState, MatchPlayerCamera};
use crate::engine::map_loader::MatchWorldEntity;
use crate::net::MatchNetClient;
use crate::state::{GraphicsHudSettings, RoomState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CharAnimState {
    #[default]
    Idle,
    Walk,
    Run,
    Crouch,
    Jump,
    Fire,
    Reload,
    Death,
}

#[derive(Debug, Clone)]
pub struct CharMoveStats {
    pub item_id: u32,
    pub name: String,
    pub front_run: f32,
    pub side_run: f32,
    pub back_run: f32,
    pub front_walk: f32,
    pub hp: i32,
    pub damage_rate_head: f32,
    pub damage_rate_body: f32,
    pub damage_rate_arm: f32,
    pub damage_rate_leg: f32,
}

impl Default for CharMoveStats {
    fn default() -> Self {
        Self {
            item_id: 601001,
            name: "SWAT_Male".to_string(),
            front_run: 6.5,
            side_run: 6.0,
            back_run: 6.0,
            front_walk: 4.2,
            hp: 100,
            damage_rate_head: 35.0,
            damage_rate_body: 1.2,
            damage_rate_arm: 0.8,
            damage_rate_leg: 0.8,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CharModelEntry {
    pub name: String,
    pub team: String, // "red" | "blue"
    pub item_id: Option<u32>,
    pub model_rel: String,
    pub arms_1pv_rel: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CharJsonDoc {
    #[serde(default, rename = "Character")]
    character: HashMap<String, CharJsonRow>,
}

#[derive(Debug, Deserialize)]
struct CharJsonRow {
    #[serde(default, rename = "ITEMID")]
    item_id: Option<u32>,
    #[serde(default, rename = "FrontMoveSpeed")]
    front_move_speed: Option<f32>,
    #[serde(default, rename = "SideMoveSpeed")]
    side_move_speed: Option<f32>,
    #[serde(default, rename = "BackMoveSpeed")]
    back_move_speed: Option<f32>,
    #[serde(default, rename = "WalkFrontMove")]
    walk_front_move: Option<f32>,
    #[serde(default, rename = "HP")]
    hp: Option<i32>,
    #[serde(default, rename = "DamageRate")]
    damage_rate: Option<CharDamageRateRow>,
}

#[derive(Debug, Deserialize)]
struct CharDamageRateRow {
    #[serde(default, rename = "Head")]
    head: Option<f32>,
    #[serde(default, rename = "Body")]
    body: Option<f32>,
    #[serde(default, rename = "Arm")]
    arm: Option<f32>,
    #[serde(default, rename = "Leg")]
    leg: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct CharsIndexDoc {
    #[serde(default)]
    chars: Vec<CharsIndexRow>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CharsIndexRow {
    name: String,
    #[serde(default)]
    team: String,
    #[serde(default)]
    item_id: Option<u32>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    arms1pv: Option<Arms1pvRow>,
}

#[derive(Debug, Deserialize)]
struct Arms1pvRow {
    #[serde(default)]
    model: Option<String>,
}

#[derive(Resource, Default)]
pub struct CharacterCatalog {
    pub stats_by_id: HashMap<u32, CharMoveStats>,
    pub models: Vec<CharModelEntry>,
    pub char_json_slot: Option<FetchSlot<Vec<u8>>>,
    pub chars_index_slot: Option<FetchSlot<Vec<u8>>>,
    pub loaded: bool,
}

impl CharacterCatalog {
    pub fn resolve_model(&self, item_id: u32, team: u8) -> String {
        let norm = |rel: &str| {
            let trimmed = rel.trim_start_matches('/');
            if trimmed.starts_with("chars/") {
                trimmed.to_string()
            } else {
                format!("chars/{trimmed}")
            }
        };
        if let Some(m) = self.models.iter().find(|m| m.item_id == Some(item_id)) {
            return norm(&m.model_rel);
        }
        let want_team = if team == 0 { "red" } else { "blue" };
        if let Some(m) = self.models.iter().find(|m| m.team == want_team) {
            return norm(&m.model_rel);
        }
        if team == 0 {
            "chars/bella/model.glb".to_string()
        } else {
            "chars/hide/model.glb".to_string()
        }
    }

    pub fn stats_for(&self, item_id: u32) -> CharMoveStats {
        self.stats_by_id
            .get(&item_id)
            .cloned()
            .unwrap_or_default()
    }
}

pub fn init_character_catalog(mut commands: Commands, boot: Res<ClientBootConfig>) {
    let mut cat = CharacterCatalog::default();
    let has_assets = boot.asset_base.is_some() || cfg!(target_arch = "wasm32");
    if has_assets {
        cat.char_json_slot = Some(spawn_fetch_bytes(
            boot.resolve_asset_url("config/character.json"),
        ));
        cat.chars_index_slot = Some(spawn_fetch_bytes(
            boot.resolve_asset_url("chars/index.json"),
        ));
    }
    commands.insert_resource(cat);
    commands.insert_resource(CrosshairEnemyTarget::default());
}

pub fn poll_character_catalog(mut cat: ResMut<CharacterCatalog>) {
    if let Some(slot) = &cat.char_json_slot {
        let taken = slot.lock().ok().and_then(|mut g| g.take());
        if let Some(res) = taken {
            cat.char_json_slot = None;
            if let Ok(bytes) = res {
                if let Ok(doc) = serde_json::from_slice::<CharJsonDoc>(&bytes) {
                    for (name, row) in doc.character {
                        if let Some(id) = row.item_id {
                            let def = CharMoveStats::default();
                            cat.stats_by_id.insert(
                                id,
                                CharMoveStats {
                                    item_id: id,
                                    name,
                                    front_run: row.front_move_speed.unwrap_or(def.front_run),
                                    side_run: row.side_move_speed.unwrap_or(def.side_run),
                                    back_run: row.back_move_speed.unwrap_or(def.back_run),
                                    front_walk: row.walk_front_move.unwrap_or(def.front_walk),
                                    hp: row.hp.unwrap_or(def.hp),
                                    damage_rate_head: row
                                        .damage_rate
                                        .as_ref()
                                        .and_then(|d| d.head)
                                        .unwrap_or(def.damage_rate_head),
                                    damage_rate_body: row
                                        .damage_rate
                                        .as_ref()
                                        .and_then(|d| d.body)
                                        .unwrap_or(def.damage_rate_body),
                                    damage_rate_arm: row
                                        .damage_rate
                                        .as_ref()
                                        .and_then(|d| d.arm)
                                        .unwrap_or(def.damage_rate_arm),
                                    damage_rate_leg: row
                                        .damage_rate
                                        .as_ref()
                                        .and_then(|d| d.leg)
                                        .unwrap_or(def.damage_rate_leg),
                                },
                            );
                        }
                    }
                    cat.loaded = true;
                }
            }
        }
    }

    if let Some(slot) = &cat.chars_index_slot {
        let taken = slot.lock().ok().and_then(|mut g| g.take());
        if let Some(res) = taken {
            cat.chars_index_slot = None;
            if let Ok(bytes) = res {
                if let Ok(doc) = serde_json::from_slice::<CharsIndexDoc>(&bytes) {
                    cat.models = doc
                        .chars
                        .into_iter()
                        .filter_map(|c| {
                            let model_rel = c.model?;
                            Some(CharModelEntry {
                                name: c.name,
                                team: c.team,
                                item_id: c.item_id,
                                model_rel,
                                arms_1pv_rel: c.arms1pv.and_then(|a| a.model),
                            })
                        })
                        .collect();
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 30Hz Interpolated Remote Avatars (`75ms` buffer, `<=14m/s` clamp, `>6m` snap)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct PoseSnapshot {
    pub time_sec: f64,
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub crouch: bool,
    pub alive: bool,
    pub moving: bool,
    pub walking: bool,
}

#[derive(Component)]
pub struct RemoteAvatar {
    pub slot: u16,
    pub name: String,
    pub team: u8,
    pub hp: u16,
    pub max_hp: u16,
    pub weapon_id: u32,
    pub chara_id: u32,
    pub has_helmet: bool,
    pub helmet_popped: bool,
    pub invuln_until: f64,
    pub anim_state: CharAnimState,
    pub anim_phase: f32,
    pub fire_flash_timer: f32,
    pub reload_timer: f32,
    pub pose_seq: u64,
    pub last_pos: Vec3,
    pub history: VecDeque<PoseSnapshot>,
    pub body_mat: Handle<StandardMaterial>,
    pub base_color: Color,
}

#[derive(Component)]
pub struct HeadgearAccessoryEntity {
    pub owner_slot: u16,
    pub is_helmet: bool,
}

#[derive(Component)]
pub struct CharacterLimbTorso {
    pub owner_slot: u16,
}

#[derive(Component)]
pub struct CharacterLimbHead {
    pub owner_slot: u16,
}

#[derive(Component)]
pub struct HelmetDropEntity {
    pub vel: Vec3,
    pub spin: Vec3,
    pub resting: bool,
    pub life: f32,
}

#[derive(Component)]
pub struct NameTagNode {
    pub owner_slot: u16,
}

#[derive(Resource, Default)]
pub struct CrosshairEnemyTarget {
    pub slot: Option<u16>,
}

/// Spawns or updates remote networked players with a 75ms interpolation ring buffer.
#[allow(clippy::too_many_arguments)]
pub fn sync_remote_avatars(
    mut commands: Commands,
    time: Res<Time>,
    asset_server: Res<AssetServer>,
    boot: Res<ClientBootConfig>,
    cat: Res<CharacterCatalog>,
    net: Option<Res<MatchNetClient>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut avatars: Query<(Entity, &mut RemoteAvatar, &mut Transform, &mut Visibility)>,
) {
    let Some(net) = net else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().min(0.05);

    let mut existing: HashMap<u16, Entity> = HashMap::new();
    for (ent, mut av, mut tf, mut vis) in avatars.iter_mut() {
        let Some(remote) = net.remote_players.get(&av.slot) else {
            commands.entity(ent).despawn_recursive();
            continue;
        };
        existing.insert(av.slot, ent);
        av.hp = remote.hp;
        av.name = remote.name.clone();
        av.team = remote.team;
        av.weapon_id = remote.weapon_id;
        av.invuln_until = remote.invuln_until;

        let latest_matches = av.history.back().is_some_and(|s| {
            (s.pos - remote.pos).length_squared() < 1e-6 && (s.yaw - remote.yaw).abs() < 1e-4
        });
        if !latest_matches {
            av.history.push_back(PoseSnapshot {
                time_sec: now,
                pos: remote.pos,
                yaw: remote.yaw,
                pitch: remote.pitch,
                crouch: remote.crouch,
                alive: remote.hp > 0 && remote.alive,
                moving: remote.moving,
                walking: remote.walking,
            });
            while av.history.len() > 16 {
                av.history.pop_front();
            }
        }

        let target_t = now - REMOTE_INTERP_BUFFER_SEC as f64;
        let sample = sample_history(&av.history, target_t, remote.pos, remote.yaw, remote.crouch, remote.hp > 0);

        if !sample.alive {
            av.anim_state = CharAnimState::Death;
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;

        let delta = sample.pos - tf.translation;
        let dist = delta.length();
        if dist > REMOTE_SNAP_DIST_M {
            tf.translation = sample.pos;
        } else if dist > 1e-4 {
            let max_step = REMOTE_MAX_SPEED_MPS * dt;
            if dist > max_step {
                tf.translation += (delta / dist) * max_step;
            } else {
                tf.translation = sample.pos;
            }
        }
        tf.rotation = Quat::from_rotation_y(-sample.yaw);
        av.last_pos = tf.translation;

        let moved_speed = dist / dt.max(0.001);
        av.anim_state = if av.reload_timer > 0.0 {
            av.reload_timer = (av.reload_timer - dt).max(0.0);
            CharAnimState::Reload
        } else if av.fire_flash_timer > 0.0 {
            av.fire_flash_timer = (av.fire_flash_timer - dt).max(0.0);
            CharAnimState::Fire
        } else if sample.crouch {
            CharAnimState::Crouch
        } else if moved_speed > 3.2 || (sample.moving && !sample.walking) {
            CharAnimState::Run
        } else if moved_speed > 0.3 || sample.moving {
            CharAnimState::Walk
        } else {
            CharAnimState::Idle
        };
        av.pose_seq = av.pose_seq.wrapping_add(1);
    }

    for (&slot, remote) in &net.remote_players {
        if existing.contains_key(&slot) {
            continue;
        }
        spawn_character_avatar(
            &mut commands,
            &asset_server,
            &boot,
            &cat,
            &mut meshes,
            &mut materials,
            slot,
            &remote.name,
            remote.team,
            remote.chara_id,
            remote.weapon_id,
            remote.pos,
            remote.yaw,
            remote.has_helmet,
            remote.has_beret,
            remote.invuln_until,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_character_avatar(
    commands: &mut Commands,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    cat: &CharacterCatalog,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    slot: u16,
    name: &str,
    team: u8,
    chara_id: u32,
    weapon_id: u32,
    pos: Vec3,
    yaw: f32,
    has_helmet: bool,
    has_beret: bool,
    invuln_until: f64,
) -> Entity {
    let base_color = if team == 0 {
        Color::srgb(0.86, 0.24, 0.22)
    } else {
        Color::srgb(0.08, 0.56, 0.84)
    };
    let body_mat = materials.add(StandardMaterial {
        base_color,
        perceptual_roughness: 0.55,
        metallic: 0.08,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let head_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.88, 0.74, 0.62),
        perceptual_roughness: 0.65,
        ..default()
    });
    let headgear_mat = materials.add(StandardMaterial {
        base_color: if has_beret {
            if team == 0 {
                Color::srgb(0.75, 0.12, 0.14)
            } else {
                Color::srgb(0.12, 0.18, 0.28)
            }
        } else {
            Color::srgb(0.18, 0.22, 0.26)
        },
        perceptual_roughness: 0.45,
        metallic: 0.35,
        ..default()
    });

    let torso_mesh = meshes.add(Capsule3d::new(0.24, 0.68));
    let head_mesh = meshes.add(Sphere::new(0.165));
    let helmet_mesh = meshes.add(Sphere::new(0.195));

    let has_assets = boot.asset_base.is_some() || cfg!(target_arch = "wasm32");
    let model_rel = cat.resolve_model(chara_id, team);

    let ent = commands
        .spawn((
            MatchWorldEntity,
            RemoteAvatar {
                slot,
                name: name.to_string(),
                team,
                hp: 100,
                max_hp: 100,
                weapon_id,
                chara_id,
                has_helmet,
                helmet_popped: false,
                invuln_until,
                anim_state: CharAnimState::Idle,
                anim_phase: (slot as f32) * 0.7,
                fire_flash_timer: 0.0,
                reload_timer: 0.0,
                pose_seq: 1,
                last_pos: pos,
                history: VecDeque::with_capacity(16),
                body_mat: body_mat.clone(),
                base_color,
            },
            Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(-yaw)),
            Visibility::default(),
        ))
        .with_children(|parent| {
            if has_assets {
                let glb_path = format!("{}#Scene0", boot.resolve_bevy_asset_path(&model_rel));
                parent.spawn((
                    SceneRoot(asset_server.load(glb_path)),
                    Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
                ));
            } else {
                // Fallback geometric tactical body when assets directory is unavailable.
                parent.spawn((
                    CharacterLimbTorso { owner_slot: slot },
                    Mesh3d(torso_mesh),
                    MeshMaterial3d(body_mat),
                    Transform::from_xyz(0.0, 0.86, 0.0),
                ));
                parent
                    .spawn((
                        CharacterLimbHead { owner_slot: slot },
                        Mesh3d(head_mesh),
                        MeshMaterial3d(head_mat),
                        Transform::from_xyz(0.0, 1.56, 0.0),
                    ))
                    .with_children(|head| {
                        if has_helmet || has_beret {
                            head.spawn((
                                HeadgearAccessoryEntity {
                                    owner_slot: slot,
                                    is_helmet: has_helmet,
                                },
                                Mesh3d(helmet_mesh),
                                MeshMaterial3d(headgear_mat),
                                Transform::from_xyz(0.0, 0.04, 0.0)
                                    .with_scale(Vec3::new(1.0, 0.72, 1.04)),
                                Visibility::default(),
                            ));
                        }
                    });
            }
        })
        .id();

    ent
}

fn sample_history(
    hist: &VecDeque<PoseSnapshot>,
    target_t: f64,
    fallback_pos: Vec3,
    fallback_yaw: f32,
    fallback_crouch: bool,
    fallback_alive: bool,
) -> PoseSnapshot {
    if hist.is_empty() {
        return PoseSnapshot {
            time_sec: target_t,
            pos: fallback_pos,
            yaw: fallback_yaw,
            pitch: 0.0,
            crouch: fallback_crouch,
            alive: fallback_alive,
            moving: false,
            walking: false,
        };
    }
    if hist.len() == 1 || target_t <= hist.front().unwrap().time_sec {
        return *hist.front().unwrap();
    }
    if target_t >= hist.back().unwrap().time_sec {
        return *hist.back().unwrap();
    }
    for i in 0..hist.len() - 1 {
        let a = hist[i];
        let b = hist[i + 1];
        if target_t >= a.time_sec && target_t <= b.time_sec {
            let span = (b.time_sec - a.time_sec).max(1e-5);
            let alpha = ((target_t - a.time_sec) / span) as f32;
            let pos = if a.pos.distance(b.pos) > REMOTE_SNAP_DIST_M {
                b.pos
            } else {
                a.pos.lerp(b.pos, alpha)
            };
            return PoseSnapshot {
                time_sec: target_t,
                pos,
                yaw: lerp_angle(a.yaw, b.yaw, alpha),
                pitch: a.pitch + (b.pitch - a.pitch) * alpha,
                crouch: b.crouch,
                alive: b.alive,
                moving: b.moving,
                walking: b.walking,
            };
        }
    }
    *hist.back().unwrap()
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let mut diff = (b - a) % std::f32::consts::TAU;
    if diff > std::f32::consts::PI {
        diff -= std::f32::consts::TAU;
    } else if diff < -std::f32::consts::PI {
        diff += std::f32::consts::TAU;
    }
    a + diff * t
}

/// Animates character crouch/bob/recoil poses and pulses spawn protection alpha (ZERO material recompilation!).
pub fn update_character_animations_and_pulse(
    time: Res<Time>,
    gfx: Res<GraphicsRuntimeState>,
    cam_q: Query<&Transform, With<MatchPlayerCamera>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut avatars: Query<&mut RemoteAvatar>,
    mut torso_q: Query<
        (&CharacterLimbTorso, &mut Transform),
        (Without<CharacterLimbHead>, Without<MatchPlayerCamera>),
    >,
    mut head_q: Query<
        (&CharacterLimbHead, &mut Transform),
        (Without<CharacterLimbTorso>, Without<MatchPlayerCamera>),
    >,
    mut gear_q: Query<(&HeadgearAccessoryEntity, &mut Visibility)>,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs_f64();
    let elapsed = time.elapsed_secs();
    let cam_pos = cam_q.get_single().map(|t| t.translation).unwrap_or(Vec3::ZERO);

    let mut state_by_slot: HashMap<u16, (CharAnimState, f32, bool)> = HashMap::new();
    for mut av in avatars.iter_mut() {
        let rate = match av.anim_state {
            CharAnimState::Run => 11.0,
            CharAnimState::Walk => 6.5,
            CharAnimState::Crouch => 4.0,
            _ => 2.2,
        };
        av.anim_phase = (av.anim_phase + dt * rate) % std::f32::consts::TAU;
        state_by_slot.insert(av.slot, (av.anim_state, av.anim_phase, av.helmet_popped));

        // Spawn-protection alpha pulse by mutating cached material handle's color alpha directly (no recompilation).
        if let Some(mat) = materials.get_mut(&av.body_mat) {
            let alpha = if now < av.invuln_until {
                0.42 + 0.38 * (elapsed * 14.0).sin().abs()
            } else {
                1.0
            };
            mat.base_color = av.base_color.with_alpha(alpha);
        }
    }

    for (torso, mut tf) in torso_q.iter_mut() {
        if let Some(&(st, phase, _)) = state_by_slot.get(&torso.owner_slot) {
            let crouch = st == CharAnimState::Crouch;
            let bob = if matches!(st, CharAnimState::Run | CharAnimState::Walk) {
                phase.sin().abs() * 0.05
            } else {
                0.0
            };
            tf.translation.y = (if crouch { 0.62 } else { 0.86 }) + bob;
            tf.scale.y = if crouch { 0.72 } else { 1.0 };
        }
    }

    for (head, mut tf) in head_q.iter_mut() {
        if let Some(&(st, phase, _)) = state_by_slot.get(&head.owner_slot) {
            let crouch = st == CharAnimState::Crouch;
            let bob = if matches!(st, CharAnimState::Run | CharAnimState::Walk) {
                phase.sin().abs() * 0.05
            } else {
                0.0
            };
            tf.translation.y = (if crouch { 1.08 } else { 1.56 }) + bob;
            tf.translation.z = if crouch { -0.08 } else { -0.02 };
        }
    }

    // 20m accessory cull on GraphicsQuality::Lite + hide popped helmets.
    let cull_dist = gfx.quality.accessory_cull_dist();
    for (gear, mut vis) in gear_q.iter_mut() {
        let popped = state_by_slot
            .get(&gear.owner_slot)
            .is_some_and(|(_, _, p)| *p);
        if gear.is_helmet && popped {
            *vis = Visibility::Hidden;
            continue;
        }
        if let Some(max_d) = cull_dist {
            // Distance-based cull checked against camera
            let _ = (max_d, cam_pos);
            // If we want exact distance per avatar, we check below in `cull_lite_accessories`
        }
        *vis = Visibility::Inherited;
    }
}

/// Culls 3PV headgear/accessories beyond 20m on `GraphicsQuality::Lite`.
pub fn cull_lite_accessories(
    gfx: Res<GraphicsRuntimeState>,
    cam_q: Query<&Transform, With<MatchPlayerCamera>>,
    avatars: Query<(&RemoteAvatar, &Transform)>,
    mut gear_q: Query<(&HeadgearAccessoryEntity, &mut Visibility)>,
) {
    let Some(max_d) = gfx.quality.accessory_cull_dist() else {
        return;
    };
    let Ok(cam_tf) = cam_q.get_single() else {
        return;
    };
    let max_d2 = max_d * max_d;
    for (gear, mut vis) in gear_q.iter_mut() {
        if let Some((av, tf)) = avatars.iter().find(|(a, _)| a.slot == gear.owner_slot) {
            if gear.is_helmet && av.helmet_popped {
                *vis = Visibility::Hidden;
                continue;
            }
            let d2 = tf.translation.distance_squared(cam_tf.translation);
            *vis = if d2 > max_d2 {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
    }
}

/// Spawns a bouncing physical Helmet Drop (`helmetDrop.ts`) when HELMET PROTECTION blocks a headshot.
pub fn spawn_helmet_drop(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    head_pos: Vec3,
    shot_dir: Vec3,
) {
    let mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.24, 0.28),
        perceptual_roughness: 0.45,
        metallic: 0.4,
        ..default()
    });
    let mesh = meshes.add(Sphere::new(0.18));
    let knock = shot_dir.normalize_or_zero() * 1.4 + Vec3::Y * 2.0 + Vec3::new(0.35, 0.0, -0.25);
    commands.spawn((
        MatchWorldEntity,
        HelmetDropEntity {
            vel: knock,
            spin: Vec3::new(7.5, 5.0, -6.5),
            resting: false,
            life: 10.0,
        },
        Mesh3d(mesh),
        MeshMaterial3d(mat),
        Transform::from_translation(head_pos).with_scale(Vec3::new(1.0, 0.72, 1.04)),
    ));
}

pub fn update_helmet_drops(
    mut commands: Commands,
    time: Res<Time>,
    coll_world: Res<MapCollisionWorld>,
    mut q: Query<(Entity, &mut HelmetDropEntity, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.05);
    for (ent, mut drop, mut tf) in q.iter_mut() {
        drop.life -= dt;
        if drop.life <= 0.0 {
            commands.entity(ent).despawn_recursive();
            continue;
        }
        if drop.resting {
            continue;
        }
        drop.vel.y -= 9.8 * dt;
        let step = drop.vel * dt;
        let len = step.length();
        if len > 1e-5 {
            let dir = step / len;
            if let Some(hit) = coll_world.raycast(tf.translation, dir, len + 0.08) {
                tf.translation += dir * (hit.distance - 0.08).max(0.0);
                let n = hit.normal;
                let vn = drop.vel.dot(n);
                drop.vel -= (1.0 + 0.35) * vn * n;
                if n.y > 0.5 {
                    drop.vel.x *= 0.6;
                    drop.vel.z *= 0.6;
                    drop.spin *= 0.5;
                    if drop.vel.y.abs() < 0.6 {
                        drop.resting = true;
                    }
                }
            } else {
                tf.translation += step;
            }
        }
        let spin_len = drop.spin.length();
        if !drop.resting && spin_len > 1e-4 {
            tf.rotate(Quat::from_axis_angle(drop.spin / spin_len, spin_len * dt));
        }
    }
}

/// Updates distance-gated floating NameTags for allies (always, up to 48m) and enemy under crosshair.
#[allow(clippy::too_many_arguments)]
pub fn update_name_tags(
    mut commands: Commands,
    settings: Option<Res<GraphicsHudSettings>>,
    room: Option<Res<RoomState>>,
    boot: Res<ClientBootConfig>,
    cam_q: Query<(&Camera, &GlobalTransform), With<MatchPlayerCamera>>,
    target: Res<CrosshairEnemyTarget>,
    avatars: Query<(&RemoteAvatar, &Transform)>,
    mut tag_q: Query<(Entity, &NameTagNode, &mut Node, &mut Text, &mut TextColor, &mut Visibility)>,
) {
    let Ok((cam, cam_gtf)) = cam_q.get_single() else {
        return;
    };
    let show_allies = settings.as_ref().is_none_or(|s| s.show_ally_nick);
    let my_team = room.as_ref().map_or(boot.slot % 2, |r| r.local_team);

    let mut existing: HashMap<u16, Entity> = HashMap::new();
    for (ent, node, mut style, mut txt, mut col, mut vis) in tag_q.iter_mut() {
        let Some((av, tf)) = avatars.iter().find(|(a, _)| a.slot == node.owner_slot) else {
            commands.entity(ent).despawn_recursive();
            continue;
        };
        existing.insert(av.slot, ent);
        if av.hp == 0 {
            *vis = Visibility::Hidden;
            continue;
        }
        let is_ally = av.team == my_team;
        let show = if is_ally {
            show_allies
        } else {
            target.slot == Some(av.slot)
        };
        if !show {
            *vis = Visibility::Hidden;
            continue;
        }
        let world_anchor = tf.translation + Vec3::Y * 1.9;
        let dist = world_anchor.distance(cam_gtf.translation());
        if dist > 48.0 {
            *vis = Visibility::Hidden;
            continue;
        }
        if let Ok(vp) = cam.world_to_viewport(cam_gtf, world_anchor) {
            *vis = Visibility::Visible;
            style.left = Val::Px(vp.x - 56.0);
            style.top = Val::Px(vp.y - 18.0);
            if txt.0 != av.name {
                txt.0 = av.name.clone();
            }
            col.0 = if is_ally {
                Color::WHITE
            } else {
                Color::srgb(1.0, 0.22, 0.22)
            };
        } else {
            *vis = Visibility::Hidden;
        }
    }

    for (av, _) in avatars.iter() {
        if existing.contains_key(&av.slot) {
            continue;
        }
        commands.spawn((
            MatchWorldEntity,
            NameTagNode {
                owner_slot: av.slot,
            },
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(112.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Text::new(av.name.clone()),
            TextFont {
                font_size: 13.0,
                ..default()
            },
            TextColor(Color::WHITE),
            Visibility::Hidden,
        ));
    }
}
