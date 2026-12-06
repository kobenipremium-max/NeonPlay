use bevy::input::mouse::MouseMotion;
use bevy::prelude::*;

use crate::config::ClientBootConfig;
use crate::engine::character::CharacterCatalog;
use crate::state::{AccountState, InventoryState};

/// Marker on every entity, light, and camera spawned for the `ReadyRoom` 3D Showroom.
/// Cleanly despawned when entering `InMatch` and respawned upon returning to `ReadyRoom`.
#[derive(Component)]
pub struct ShowroomEntity;

#[derive(Component)]
pub struct ShowroomPivot {
    pub yaw: f32,
}

#[derive(Resource, Default)]
pub struct ShowroomState {
    pub last_chara_id: u32,
    pub last_primary_id: u32,
    pub yaw: f32,
}

pub fn spawn_showroom(
    mut commands: Commands,
    existing: Query<Entity, With<ShowroomEntity>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    boot: Res<ClientBootConfig>,
    cat: Res<CharacterCatalog>,
    account: Option<Res<AccountState>>,
    inventory: Option<Res<InventoryState>>,
    mut state: ResMut<ShowroomState>,
    mut ambient: ResMut<AmbientLight>,
) {
    if !existing.is_empty() {
        return;
    }
    let team_preview = inventory.as_ref().map_or(0, |i| i.team_preview);
    let chara_id = if team_preview == 1 {
        602001
    } else {
        account.as_ref().map_or(601001, |a| a.chara_red)
    };
    let weapon_id = account.as_ref().map_or(104120, |a| a.equipped_primary);
    state.last_chara_id = chara_id;
    state.last_primary_id = weapon_id;

    ambient.color = Color::srgb(0.92, 0.96, 1.0);
    ambient.brightness = 920.0;

    // Showroom camera framed on the left column (.neon-showroom-col) matching PBLabs CrossShowroom
    commands.spawn((
        ShowroomEntity,
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 40.1_f32.to_radians(),
            near: 0.1,
            far: 200.0,
            ..default()
        }),
        Transform::from_xyz(1.14, 1.33, 2.89).looking_at(Vec3::new(1.05, 1.02, 0.0), Vec3::Y),
    ));

    // Studio key + cyan rim + front fill lights
    commands.spawn((
        ShowroomEntity,
        DirectionalLight {
            color: Color::srgb(0.98, 0.99, 1.0),
            illuminance: 12000.0,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(2.5, 4.5, 4.5).looking_at(Vec3::new(0.45, 0.9, 0.0), Vec3::Y),
    ));
    commands.spawn((
        ShowroomEntity,
        PointLight {
            color: Color::srgb(0.14, 0.85, 0.98),
            intensity: 520_000.0,
            range: 14.0,
            ..default()
        },
        Transform::from_xyz(-1.4, 2.1, -1.6),
    ));

    let has_assets = boot.asset_base.is_some() || cfg!(target_arch = "wasm32");
    if has_assets {
        let room_glb = format!(
            "{}#Scene0",
            boot.resolve_bevy_asset_path("ui/cross/showroom/showroom.glb")
        );
        commands.spawn((
            ShowroomEntity,
            SceneRoot(asset_server.load(room_glb)),
            Transform::IDENTITY,
        ));
    } else {
        // Fallback tactical showroom pedestal when static assets are unavailable.
        let pad_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.08, 0.11, 0.16),
            metallic: 0.6,
            perceptual_roughness: 0.35,
            ..default()
        });
        let ring_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.02, 0.72, 0.85),
            emissive: LinearRgba::rgb(0.04, 1.25, 1.6),
            ..default()
        });
        commands.spawn((
            ShowroomEntity,
            Mesh3d(meshes.add(Cylinder::new(0.88, 0.12))),
            MeshMaterial3d(pad_mat),
            Transform::from_xyz(0.453, -0.06, 0.0),
        ));
        commands.spawn((
            ShowroomEntity,
            Mesh3d(meshes.add(Torus::new(0.82, 0.87))),
            MeshMaterial3d(ring_mat),
            Transform::from_xyz(0.453, 0.01, 0.0),
        ));
    }

    spawn_showroom_character_rig(
        &mut commands,
        &mut meshes,
        &mut materials,
        &asset_server,
        &boot,
        &cat,
        chara_id,
        weapon_id,
        state.yaw,
    );
}

#[allow(clippy::too_many_arguments)]
fn spawn_showroom_character_rig(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    cat: &CharacterCatalog,
    chara_id: u32,
    weapon_id: u32,
    yaw: f32,
) {
    let body_mat = materials.add(StandardMaterial {
        base_color: if (chara_id / 1000) == 602 {
            Color::srgb(0.10, 0.48, 0.82)
        } else {
            Color::srgb(0.76, 0.22, 0.22)
        },
        perceptual_roughness: 0.52,
        metallic: 0.12,
        ..default()
    });
    let head_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.72, 0.60),
        perceptual_roughness: 0.65,
        ..default()
    });
    let gun_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.18, 0.26),
        emissive: LinearRgba::rgb(0.03, 0.45, 0.65),
        metallic: 0.72,
        perceptual_roughness: 0.28,
        ..default()
    });

    let team = if (chara_id / 1000) == 602 { 1 } else { 0 };
    let has_assets = boot.asset_base.is_some() || cfg!(target_arch = "wasm32");
    let model_rel = cat.resolve_model(chara_id, team);

    commands
        .spawn((
            ShowroomEntity,
            ShowroomPivot { yaw },
            Transform::from_xyz(0.453, 0.0, 0.0)
                .with_rotation(Quat::from_rotation_y(yaw + 0.35)),
            Visibility::default(),
        ))
        .with_children(|root| {
            if has_assets {
                let glb = format!("{}#Scene0", boot.resolve_bevy_asset_path(&model_rel));
                root.spawn((SceneRoot(asset_server.load(glb)), Transform::IDENTITY));
            } else {
                // Fallback preview character when static assets are unavailable.
                root.spawn((
                    Mesh3d(meshes.add(Capsule3d::new(0.24, 0.70))),
                    MeshMaterial3d(body_mat),
                    Transform::from_xyz(0.0, 0.88, 0.0),
                ));
                root.spawn((
                    Mesh3d(meshes.add(Sphere::new(0.165))),
                    MeshMaterial3d(head_mat),
                    Transform::from_xyz(0.0, 1.56, 0.0),
                ));
                root.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.07, 0.11, 0.62))),
                    MeshMaterial3d(gun_mat),
                    Transform::from_xyz(0.16, 1.06, 0.24)
                        .with_rotation(Quat::from_euler(EulerRot::YXZ, 0.45, -0.1, 0.0)),
                ));
            }
            let _ = weapon_id;
        });
}

#[allow(clippy::too_many_arguments)]
pub fn update_showroom(
    mut commands: Commands,
    time: Res<Time>,
    mouse_btns: Res<ButtonInput<MouseButton>>,
    mut mouse_motion: EventReader<MouseMotion>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    boot: Res<ClientBootConfig>,
    cat: Res<CharacterCatalog>,
    account: Option<Res<AccountState>>,
    inventory: Option<Res<InventoryState>>,
    mut state: ResMut<ShowroomState>,
    mut pivot_q: Query<(Entity, &mut ShowroomPivot, &mut Transform)>,
) {
    let dt = time.delta_secs();
    let mut drag_dx = 0.0;
    for ev in mouse_motion.read() {
        if mouse_btns.pressed(MouseButton::Left) {
            drag_dx += ev.delta.x;
        }
    }
    if drag_dx.abs() > 0.01 {
        state.yaw += drag_dx * 0.01;
    } else {
        state.yaw += dt * 0.16;
    }

    let team_preview = inventory.as_ref().map_or(0, |i| i.team_preview);
    let chara_id = if team_preview == 1 {
        602001
    } else {
        account.as_ref().map_or(state.last_chara_id, |a| a.chara_red)
    };
    let weapon_id = account
        .as_ref()
        .map_or(state.last_primary_id, |a| a.equipped_primary);

    if chara_id != state.last_chara_id || weapon_id != state.last_primary_id {
        state.last_chara_id = chara_id;
        state.last_primary_id = weapon_id;
        for (ent, _, _) in pivot_q.iter() {
            commands.entity(ent).despawn_recursive();
        }
        spawn_showroom_character_rig(
            &mut commands,
            &mut meshes,
            &mut materials,
            &asset_server,
            &boot,
            &cat,
            chara_id,
            weapon_id,
            state.yaw,
        );
        return;
    }

    for (_, mut piv, mut tf) in pivot_q.iter_mut() {
        piv.yaw = state.yaw;
        tf.rotation = Quat::from_rotation_y(state.yaw + 0.35);
    }
}

pub fn despawn_showroom(
    mut commands: Commands,
    q: Query<Entity, With<ShowroomEntity>>,
) {
    for ent in q.iter() {
        commands.entity(ent).despawn_recursive();
    }
}
