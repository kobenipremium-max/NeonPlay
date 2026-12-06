use bevy::asset::LoadState;
use bevy::gltf::{Gltf, GltfMesh, GltfNode};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, VertexAttributeValues};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

use crate::config::{
    spawn_fetch_bytes, ClientBootConfig, FetchSlot, PB_CULL_DIST, PROP_ID_BASE,
};
use crate::engine::collision::{BvhTree, MapCollisionWorld, WorldTri};
use crate::engine::graphics::{
    apply_lighting_json, spawn_sky_dome, GraphicsRuntimeState, MatchPlayerCamera, MatchSunLight,
    PbLightingJson,
};
use crate::state::RoomState;

/// Marker on every 3D entity spawned during `AppScreen::InMatch`.
/// Despawning all `MatchWorldEntity` on `OnExit(AppScreen::InMatch)` guarantees zero VRAM leak.
#[derive(Component)]
pub struct MatchWorldEntity;

/// Spatial culling chunk (`36m` x `36m` cell in XZ matching `PB_CULL_DIST`).
#[derive(Component, Debug, Clone, Copy)]
pub struct SpatialChunk {
    pub cx: i32,
    pub cz: i32,
}

#[derive(Component)]
pub struct VisualSceneRootMarker {
    pub partitioned: bool,
}

#[derive(Component)]
pub struct FallbackArenaMarker;

#[derive(Component)]
pub struct BreakablePropEntity {
    pub prop_index: usize,
    pub net_id: u16,
    pub life: f32,
    pub max_life: f32,
    pub broken: bool,
    pub explosion_damage: f32,
    pub explosion_range: f32,
    pub center: Vec3,
}

#[derive(Debug, Clone)]
pub struct BombSiteDef {
    pub area: u8, // 0 = A, 1 = B
    pub name: String,
    pub pos: Vec3,
    pub center: Vec3,
    pub radius: f32,
}

#[derive(Debug, Clone)]
pub struct SpawnPointDef {
    pub team: u8, // 0 = Red (FR), 1 = Blue (CT)
    pub pos: Vec3,
    pub yaw_rad: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CollisionRespawnJson {
    pos: [f32; 3],
    #[serde(default)]
    yaw_deg: f32,
    #[serde(default)]
    team: String,
    #[serde(default)]
    floor_y: Option<f32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CollisionBoundsJson {
    min: [f32; 3],
    max: [f32; 3],
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CollisionJsonDoc {
    #[serde(default)]
    bounds: Option<CollisionBoundsJson>,
    #[serde(default)]
    spawn_suggestion: Option<[f32; 3]>,
    #[serde(default)]
    respawns: Vec<CollisionRespawnJson>,
    #[serde(default)]
    bombs: Vec<[f32; 3]>,
}

#[derive(Debug, Deserialize)]
struct SurfacesJsonDoc {
    #[serde(default)]
    terrain: Vec<[i32; 2]>,
    #[serde(default, rename = "byIndex")]
    by_index: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PropBoxJson {
    center: [f32; 3],
    quat: [f32; 4],
    half: [f32; 3],
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PropCollisionJson {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    boxes: Vec<PropBoxJson>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PropExplosionJson {
    #[serde(default)]
    damage: f32,
    #[serde(default)]
    range: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PropObjectJson {
    #[serde(default)]
    life: Option<f32>,
    #[serde(default)]
    breakable: bool,
    #[serde(default)]
    glb: Option<String>,
    #[serde(default)]
    collision: Option<PropCollisionJson>,
    #[serde(default)]
    explosion: Option<PropExplosionJson>,
}

#[derive(Debug, Deserialize)]
struct PropInstanceJson {
    #[serde(default)]
    object: String,
    pos: [f32; 3],
    quat: [f32; 4],
    scale: [f32; 3],
}

#[derive(Debug, Deserialize)]
struct PropsJsonDoc {
    #[serde(default)]
    objects: HashMap<String, PropObjectJson>,
    #[serde(default)]
    props: Vec<PropInstanceJson>,
}

#[derive(Resource, Default)]
pub struct MapRuntimeState {
    pub active_map_id: String,
    pub visual_gltf: Option<Handle<Gltf>>,
    pub collision_gltf: Option<Handle<Gltf>>,
    pub visual_spawned: bool,
    pub collision_baked: bool,
    pub fallback_spawned: bool,
    pub collision_json_slot: Option<FetchSlot<Vec<u8>>>,
    pub lighting_json_slot: Option<FetchSlot<Vec<u8>>>,
    pub surfaces_json_slot: Option<FetchSlot<Vec<u8>>>,
    pub props_json_slot: Option<FetchSlot<Vec<u8>>>,
    pub navgraph_bin_slot: Option<FetchSlot<Vec<u8>>>,
    pub surfaces: Option<Vec<(i32, i32)>>,
    pub prop_tris: Vec<WorldTri>,
    pub props_parsed: bool,
    pub spawns_from_json: bool,
    pub player_snapped_to_map: bool,
    pub bots_snapped_to_map: bool,
    pub spawns: Vec<SpawnPointDef>,
    pub bomb_sites: Vec<BombSiteDef>,
    pub nav_graph: Option<pb_nav::NavGraph>,
    pub last_cull_chunk: Option<(i32, i32)>,
}

impl MapRuntimeState {
    pub fn pick_spawn(&self, team: u8, slot_idx: usize) -> (Vec3, f32) {
        let team_spawns: Vec<&SpawnPointDef> =
            self.spawns.iter().filter(|s| s.team == team).collect();
        if !team_spawns.is_empty() {
            let s = team_spawns[slot_idx % team_spawns.len()];
            return (s.pos, s.yaw_rad);
        }
        if !self.spawns.is_empty() {
            let s = &self.spawns[slot_idx % self.spawns.len()];
            return (s.pos, s.yaw_rad);
        }
        if team == 0 {
            (Vec3::new(0.0, 0.0, -18.0), std::f32::consts::PI)
        } else {
            (Vec3::new(0.0, 0.0, 18.0), 0.0)
        }
    }
}

pub fn enter_match_map(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    boot: Res<ClientBootConfig>,
    room: Option<Res<RoomState>>,
    gfx: Res<GraphicsRuntimeState>,
    mut map_state: ResMut<MapRuntimeState>,
    mut coll_world: ResMut<MapCollisionWorld>,
) {
    *map_state = MapRuntimeState::default();
    *coll_world = MapCollisionWorld::default();

    let map_id = room
        .as_ref()
        .filter(|r| r.room_id > 0)
        .map(|r| crate::state::catalog_data::map_slug_by_id(r.map_id))
        .filter(|s| !s.is_empty())
        .unwrap_or(&boot.map_id)
        .to_ascii_lowercase();
    map_state.active_map_id = map_id.clone();
    map_state.bomb_sites = default_bomb_sites_for_map(&map_id);
    map_state.spawns = default_arena_spawns();

    // Sun + SkyDome
    commands.spawn((
        MatchWorldEntity,
        MatchSunLight,
        DirectionalLight {
            color: Color::srgb(0.96, 0.98, 1.0),
            illuminance: 15500.0 * gfx.pb_brightness,
            shadows_enabled: gfx.quality.allow_shadows(),
            ..default()
        },
        Transform::from_translation(gfx.sun_dir * 60.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    spawn_sky_dome(
        &mut commands,
        &mut meshes,
        &mut materials,
        &gfx,
        MatchWorldEntity,
    );

    let has_assets = boot.asset_base.is_some() || cfg!(target_arch = "wasm32");
    if has_assets {
        let vis_path = boot.resolve_bevy_asset_path(&format!("maps/{map_id}/visual.glb"));
        let col_path = boot.resolve_bevy_asset_path(&format!("maps/{map_id}/collision.glb"));
        map_state.visual_gltf = Some(asset_server.load(vis_path));
        map_state.collision_gltf = Some(asset_server.load(col_path));

        map_state.collision_json_slot = Some(spawn_fetch_bytes(
            boot.resolve_asset_url(&format!("maps/{map_id}/collision.json")),
        ));
        map_state.lighting_json_slot = Some(spawn_fetch_bytes(
            boot.resolve_asset_url(&format!("maps/{map_id}/lighting.json")),
        ));
        map_state.surfaces_json_slot = Some(spawn_fetch_bytes(
            boot.resolve_asset_url(&format!("maps/{map_id}/surfaces.json")),
        ));
        map_state.props_json_slot = Some(spawn_fetch_bytes(
            boot.resolve_asset_url(&format!("maps/{map_id}/props.json")),
        ));
        map_state.navgraph_bin_slot = Some(spawn_fetch_bytes(
            boot.resolve_asset_url(&format!("maps/{map_id}/navgraph.bin")),
        ));
    } else {
        spawn_fallback_tactical_arena(
            &mut commands,
            &mut meshes,
            &mut materials,
            &mut coll_world,
        );
        map_state.fallback_spawned = true;
    }
}

pub fn exit_match_map(
    mut commands: Commands,
    entities: Query<Entity, With<MatchWorldEntity>>,
    mut map_state: ResMut<MapRuntimeState>,
    mut coll_world: ResMut<MapCollisionWorld>,
) {
    for ent in entities.iter() {
        commands.entity(ent).despawn_recursive();
    }
    *map_state = MapRuntimeState::default();
    *coll_world = MapCollisionWorld::default();
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct MapPollAssets<'w> {
    asset_server: Res<'w, AssetServer>,
    gltfs: Res<'w, Assets<Gltf>>,
    gltf_meshes: Res<'w, Assets<GltfMesh>>,
    gltf_nodes: Res<'w, Assets<GltfNode>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    boot: Res<'w, ClientBootConfig>,
    gfx: ResMut<'w, GraphicsRuntimeState>,
    ambient: ResMut<'w, AmbientLight>,
}

#[allow(clippy::too_many_arguments)]
pub fn poll_map_assets(
    mut commands: Commands,
    assets: MapPollAssets<'_>,
    mut sun_q: Query<(&mut DirectionalLight, &mut Transform), With<MatchSunLight>>,
    mut map_state: ResMut<MapRuntimeState>,
    mut coll_world: ResMut<MapCollisionWorld>,
    visual_root_q: Query<(Entity, &Children), With<VisualSceneRootMarker>>,
    mut vis_marker_q: Query<&mut VisualSceneRootMarker>,
    global_tf_q: Query<&GlobalTransform>,
    mesh_entity_q: Query<(Entity, &GlobalTransform), With<Mesh3d>>,
    children_q: Query<&Children>,
) {
    let MapPollAssets {
        asset_server,
        gltfs,
        gltf_meshes,
        gltf_nodes,
        mut meshes,
        mut materials,
        boot,
        mut gfx,
        mut ambient,
    } = assets;
    // 1. Poll lighting.json
    if let Some(slot) = &map_state.lighting_json_slot {
        let taken = slot.lock().ok().and_then(|mut g| g.take());
        if let Some(res) = taken {
            map_state.lighting_json_slot = None;
            if let Ok(bytes) = res {
                if let Ok(doc) = serde_json::from_slice::<PbLightingJson>(&bytes) {
                    apply_lighting_json(&doc, &mut gfx, &mut ambient, &mut sun_q);
                }
            }
        }
    }

    // 2. Poll collision.json
    if let Some(slot) = &map_state.collision_json_slot {
        let taken = slot.lock().ok().and_then(|mut g| g.take());
        if let Some(res) = taken {
            map_state.collision_json_slot = None;
            if let Ok(bytes) = res {
                if let Ok(doc) = serde_json::from_slice::<CollisionJsonDoc>(&bytes) {
                    if let Some(b) = doc.bounds {
                        coll_world.bounds_min = Vec3::from_array(b.min);
                        coll_world.bounds_max = Vec3::from_array(b.max);
                    }
                    if !doc.respawns.is_empty() {
                        map_state.spawns = doc
                            .respawns
                            .into_iter()
                            .map(|r| {
                                let team = if r.team.eq_ignore_ascii_case("red") {
                                    0
                                } else {
                                    1
                                };
                                let y = r.floor_y.unwrap_or(r.pos[1]);
                                let pos = Vec3::new(r.pos[0], y, r.pos[2]);
                                let yaw_rad = if pos.x.abs() + pos.z.abs() > 0.1 {
                                    pos.x.atan2(pos.z)
                                } else {
                                    r.yaw_deg.to_radians()
                                };
                                SpawnPointDef {
                                    team,
                                    pos,
                                    yaw_rad,
                                }
                            })
                            .collect();
                        map_state.spawns_from_json = true;
                    } else if let Some(sp) = doc.spawn_suggestion {
                        let pos = Vec3::from_array(sp);
                        let yaw_rad = pos.x.atan2(pos.z);
                        map_state.spawns = vec![SpawnPointDef {
                            team: 1,
                            pos,
                            yaw_rad,
                        }];
                        map_state.spawns_from_json = true;
                    }
                    let parsed_bombs: Vec<BombSiteDef> = doc
                        .bombs
                        .into_iter()
                        .enumerate()
                        .filter(|(_, p)| p[0] != 0.0 || p[1] != 0.0 || p[2] != 0.0)
                        .map(|(i, p)| {
                            let pos = Vec3::from_array(p);
                            BombSiteDef {
                                area: i as u8,
                                name: if i == 0 {
                                    "A".to_string()
                                } else {
                                    "B".to_string()
                                },
                                pos,
                                center: pos,
                                radius: 2.5,
                            }
                        })
                        .collect();
                    if !parsed_bombs.is_empty() {
                        map_state.bomb_sites = parsed_bombs;
                    }
                }
            }
        }
    }

    // 3. Poll surfaces.json
    if let Some(slot) = &map_state.surfaces_json_slot {
        let taken = slot.lock().ok().and_then(|mut g| g.take());
        if let Some(res) = taken {
            map_state.surfaces_json_slot = None;
            if let Ok(bytes) = res {
                if let Ok(doc) = serde_json::from_slice::<SurfacesJsonDoc>(&bytes) {
                    let _ = doc.by_index;
                    map_state.surfaces = Some(
                        doc.terrain
                            .into_iter()
                            .map(|pair| (pair[0], pair[1]))
                            .collect(),
                    );
                }
            }
        }
    }

    // 4. Poll props.json -> breakable props (`0x8000+`) + collider boxes
    if let Some(slot) = &map_state.props_json_slot {
        let taken = slot.lock().ok().and_then(|mut g| g.take());
        if let Some(res) = taken {
            map_state.props_json_slot = None;
            if let Ok(bytes) = res {
                if let Ok(doc) = serde_json::from_slice::<PropsJsonDoc>(&bytes) {
                    spawn_map_props(
                        &mut commands,
                        &asset_server,
                        &boot,
                        &doc,
                        &mut map_state.prop_tris,
                    );
                    map_state.props_parsed = true;
                }
            }
        }
    }

    // 5. Poll navgraph.bin -> `pb_nav::NavGraph`
    if let Some(slot) = &map_state.navgraph_bin_slot {
        let taken = slot.lock().ok().and_then(|mut g| g.take());
        if let Some(res) = taken {
            map_state.navgraph_bin_slot = None;
            if let Ok(bytes) = res {
                if let Ok(ng) = pb_nav::NavGraph::from_bytes(&bytes) {
                    map_state.nav_graph = Some(ng);
                }
            }
        }
    }

    // 6. Spawn visual.glb (or fallback if LoadState::Failed)
    if !map_state.visual_spawned && !map_state.fallback_spawned {
        if let Some(handle) = map_state.visual_gltf.clone() {
            match asset_server.get_load_state(&handle) {
                Some(LoadState::Loaded) => {
                    if let Some(gltf) = gltfs.get(&handle) {
                        if let Some(scene_h) = gltf
                            .default_scene
                            .clone()
                            .or_else(|| gltf.scenes.first().cloned())
                        {
                            commands.spawn((
                                MatchWorldEntity,
                                VisualSceneRootMarker { partitioned: false },
                                SceneRoot(scene_h),
                                Transform::IDENTITY,
                            ));
                            map_state.visual_spawned = true;
                        }
                    }
                }
                Some(LoadState::Failed(_)) => {
                    spawn_fallback_tactical_arena(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        &mut coll_world,
                    );
                    map_state.fallback_spawned = true;
                }
                _ => {}
            }
        }
    }

    // 7. Partition spawned visual scene meshes into `36m` spatial culling chunks (`PB_CULL_DIST`)
    for (root_ent, _children) in visual_root_q.iter() {
        let Ok(mut marker) = vis_marker_q.get_mut(root_ent) else {
            continue;
        };
        if marker.partitioned {
            continue;
        }
        let mut stack = vec![root_ent];
        let mut count = 0usize;
        while let Some(e) = stack.pop() {
            if let Ok((mesh_ent, gtf)) = mesh_entity_q.get(e) {
                let pos = gtf.translation();
                let cx = (pos.x / PB_CULL_DIST).floor() as i32;
                let cz = (pos.z / PB_CULL_DIST).floor() as i32;
                commands.entity(mesh_ent).insert(SpatialChunk { cx, cz });
                count += 1;
            }
            if let Ok(ch) = children_q.get(e) {
                for &child in ch.iter() {
                    stack.push(child);
                }
            }
        }
        if count > 0 {
            let _ = global_tf_q.get(root_ent);
            marker.partitioned = true;
        }
    }

    // 8. Bake BVH from collision.glb + prop colliders once loaded
    if !map_state.collision_baked {
        if let Some(col_h) = map_state.collision_gltf.clone() {
            match asset_server.get_load_state(&col_h) {
                Some(LoadState::Loaded) => {
                    if let Some(gltf) = gltfs.get(&col_h) {
                        let mut tris = extract_gltf_collision_tris(
                            gltf,
                            &gltf_meshes,
                            &gltf_nodes,
                            &meshes,
                            map_state.surfaces.as_deref(),
                        );
                        tris.extend(map_state.prop_tris.iter().copied());
                        if !tris.is_empty() {
                            coll_world.bvh = BvhTree::build(tris);
                        }
                        map_state.collision_baked = true;
                    }
                }
                Some(LoadState::Failed(_)) => {
                    if !map_state.prop_tris.is_empty() {
                        coll_world.bvh = BvhTree::build(map_state.prop_tris.clone());
                    }
                    map_state.collision_baked = true;
                }
                _ => {}
            }
        }
    }
}

/// Spatial `36m` chunk culling (`PB_CULL_DIST`), hiding chunks beyond quality distance threshold.
pub fn update_spatial_culling(
    gfx: Res<GraphicsRuntimeState>,
    cam_q: Query<&Transform, With<MatchPlayerCamera>>,
    mut map_state: ResMut<MapRuntimeState>,
    mut chunk_q: Query<(&SpatialChunk, &mut Visibility)>,
) {
    let Ok(cam_tf) = cam_q.get_single() else {
        return;
    };
    let cam_cx = (cam_tf.translation.x / PB_CULL_DIST).floor() as i32;
    let cam_cz = (cam_tf.translation.z / PB_CULL_DIST).floor() as i32;
    if map_state.last_cull_chunk == Some((cam_cx, cam_cz)) {
        return;
    }
    map_state.last_cull_chunk = Some((cam_cx, cam_cz));

    let max_cell_dist = (gfx.quality.map_cull_multiplier()).ceil() as i32;
    for (chunk, mut vis) in chunk_q.iter_mut() {
        let dx = (chunk.cx - cam_cx).abs();
        let dz = (chunk.cz - cam_cz).abs();
        let want = if dx <= max_cell_dist && dz <= max_cell_dist {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
    }
}

/// Applies bullet/blast damage to a breakable prop (`0x8000+`), hiding it & disabling its BVH triangles when broken.
pub fn damage_breakable_prop(
    prop_index: usize,
    dmg: f32,
    coll_world: &mut MapCollisionWorld,
    props_q: &mut Query<(&mut BreakablePropEntity, &mut Visibility)>,
) -> Option<(Vec3, f32, f32)> {
    for (mut prop, mut vis) in props_q.iter_mut() {
        if prop.prop_index == prop_index && !prop.broken {
            prop.life -= dmg;
            if prop.life <= 0.0 {
                prop.life = 0.0;
                prop.broken = true;
                *vis = Visibility::Hidden;
                coll_world.broken_props.insert(prop_index);
                if prop.explosion_damage > 0.0 && prop.explosion_range > 0.0 {
                    return Some((prop.center, prop.explosion_range, prop.explosion_damage));
                }
            }
            break;
        }
    }
    None
}

fn spawn_map_props(
    commands: &mut Commands,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    doc: &PropsJsonDoc,
    out_tris: &mut Vec<WorldTri>,
) {
    for (idx, inst) in doc.props.iter().enumerate() {
        let Some(def) = doc.objects.get(&inst.object) else {
            continue;
        };
        let pos = Vec3::from_array(inst.pos);
        let rot = Quat::from_xyzw(inst.quat[0], inst.quat[1], inst.quat[2], inst.quat[3]);
        let scale = Vec3::from_array(inst.scale);
        let mat4 = Mat4::from_scale_rotation_translation(scale, rot, pos);

        let is_breakable = def.breakable && def.life.unwrap_or(0.0) > 0.0;
        let prop_opt = if is_breakable { Some(idx) } else { None };

        if let Some(coll) = &def.collision {
            if coll.kind == "boxes" {
                for b in &coll.boxes {
                    let b_pos = Vec3::from_array(b.center);
                    let b_rot = Quat::from_xyzw(b.quat[0], b.quat[1], b.quat[2], b.quat[3]);
                    let b_half = Vec3::from_array(b.half);
                    let box_mat = mat4 * Mat4::from_rotation_translation(b_rot, b_pos);
                    push_obb_tris(box_mat, b_half, 14, 50, prop_opt, out_tris);
                }
            }
        }

        let mut ent = commands.spawn((
            MatchWorldEntity,
            Transform::from_matrix(mat4),
            Visibility::default(),
            SpatialChunk {
                cx: (pos.x / PB_CULL_DIST).floor() as i32,
                cz: (pos.z / PB_CULL_DIST).floor() as i32,
            },
        ));
        if is_breakable {
            let max_life = def.life.unwrap_or(100.0);
            ent.insert(BreakablePropEntity {
                prop_index: idx,
                net_id: PROP_ID_BASE.saturating_add(idx as u16),
                life: max_life,
                max_life,
                broken: false,
                explosion_damage: def.explosion.as_ref().map_or(0.0, |e| e.damage),
                explosion_range: def.explosion.as_ref().map_or(0.0, |e| e.range),
                center: pos,
            });
        }
        if let Some(glb_rel) = &def.glb {
            let scene_url = boot.resolve_bevy_asset_path(glb_rel);
            ent.insert(SceneRoot(asset_server.load(format!("{scene_url}#Scene0"))));
        }
    }
}

fn push_obb_tris(
    mat: Mat4,
    h: Vec3,
    terrain_type: i32,
    thickness: i32,
    prop_index: Option<usize>,
    out: &mut Vec<WorldTri>,
) {
    let corners = [
        mat.transform_point3(Vec3::new(-h.x, -h.y, -h.z)),
        mat.transform_point3(Vec3::new(h.x, -h.y, -h.z)),
        mat.transform_point3(Vec3::new(h.x, h.y, -h.z)),
        mat.transform_point3(Vec3::new(-h.x, h.y, -h.z)),
        mat.transform_point3(Vec3::new(-h.x, -h.y, h.z)),
        mat.transform_point3(Vec3::new(h.x, -h.y, h.z)),
        mat.transform_point3(Vec3::new(h.x, h.y, h.z)),
        mat.transform_point3(Vec3::new(-h.x, h.y, h.z)),
    ];
    let faces: [[usize; 4]; 6] = [
        [0, 1, 2, 3],
        [5, 4, 7, 6],
        [4, 0, 3, 7],
        [1, 5, 6, 2],
        [3, 2, 6, 7],
        [4, 5, 1, 0],
    ];
    for f in faces {
        out.push(WorldTri::new(
            corners[f[0]],
            corners[f[1]],
            corners[f[2]],
            terrain_type,
            thickness,
            false,
            prop_index,
        ));
        out.push(WorldTri::new(
            corners[f[0]],
            corners[f[2]],
            corners[f[3]],
            terrain_type,
            thickness,
            false,
            prop_index,
        ));
    }
}

fn extract_gltf_collision_tris(
    gltf: &Gltf,
    gltf_meshes: &Assets<GltfMesh>,
    gltf_nodes: &Assets<GltfNode>,
    meshes: &Assets<Mesh>,
    surfaces: Option<&[(i32, i32)]>,
) -> Vec<WorldTri> {
    let mut out = Vec::with_capacity(4096);
    let mut visited = HashSet::new();

    for (node_idx, node_h) in gltf.nodes.iter().enumerate() {
        let Some(node) = gltf_nodes.get(node_h) else {
            continue;
        };
        if !visited.insert(node_h.id()) {
            continue;
        }
        let Some(mesh_h) = &node.mesh else {
            continue;
        };
        let Some(gmesh) = gltf_meshes.get(mesh_h) else {
            continue;
        };
        let mat = node.transform.compute_matrix();
        let name_upper = node.name.to_ascii_uppercase();
        let walk_one_sided = name_upper.starts_with("WR_") || name_upper.contains("TH_");
        let (terrain_type, thickness) = surfaces
            .and_then(|s| s.get(gmesh.index).copied())
            .or_else(|| surfaces.and_then(|s| s.get(node_idx).copied()))
            .unwrap_or_else(|| {
                if name_upper.starts_with("GLASS") || name_upper.starts_with("TH_") {
                    (14, 30)
                } else {
                    (1, 0)
                }
            });

        for prim in &gmesh.primitives {
            let Some(mesh) = meshes.get(&prim.mesh) else {
                continue;
            };
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                continue;
            };
            let world_verts: Vec<Vec3> = positions
                .iter()
                .map(|p| mat.transform_point3(Vec3::from_array(*p)))
                .collect();

            match mesh.indices() {
                Some(Indices::U32(idx)) => {
                    for tri in idx.chunks_exact(3) {
                        out.push(WorldTri::new(
                            world_verts[tri[0] as usize],
                            world_verts[tri[1] as usize],
                            world_verts[tri[2] as usize],
                            terrain_type,
                            thickness,
                            walk_one_sided,
                            None,
                        ));
                    }
                }
                Some(Indices::U16(idx)) => {
                    for tri in idx.chunks_exact(3) {
                        out.push(WorldTri::new(
                            world_verts[tri[0] as usize],
                            world_verts[tri[1] as usize],
                            world_verts[tri[2] as usize],
                            terrain_type,
                            thickness,
                            walk_one_sided,
                            None,
                        ));
                    }
                }
                None => {
                    for tri in world_verts.chunks_exact(3) {
                        out.push(WorldTri::new(
                            tri[0],
                            tri[1],
                            tri[2],
                            terrain_type,
                            thickness,
                            walk_one_sided,
                            None,
                        ));
                    }
                }
            }
        }
    }
    out
}

fn spawn_fallback_tactical_arena(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    coll_world: &mut MapCollisionWorld,
) {
    let floor_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.14, 0.19),
        perceptual_roughness: 0.88,
        metallic: 0.08,
        ..default()
    });
    let wall_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.22, 0.29),
        perceptual_roughness: 0.78,
        metallic: 0.12,
        ..default()
    });
    let cover_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.29, 0.36),
        perceptual_roughness: 0.72,
        metallic: 0.18,
        ..default()
    });
    let cyan_accent = materials.add(StandardMaterial {
        base_color: Color::srgb(0.02, 0.71, 0.83),
        emissive: LinearRgba::rgb(0.04, 1.1, 1.4),
        perceptual_roughness: 0.35,
        ..default()
    });
    let rebel_accent = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.35, 0.24),
        emissive: LinearRgba::rgb(1.0, 0.24, 0.12),
        perceptual_roughness: 0.4,
        ..default()
    });

    let mut tris = Vec::new();
    // Main floor box
    let floor_center = Vec3::new(0.0, -0.2, 0.0);
    let floor_size = Vec3::new(36.0, 0.4, 48.0);
    push_obb_tris(
        Mat4::from_translation(floor_center),
        floor_size * 0.5,
        1,
        0,
        None,
        &mut tris,
    );
    commands.spawn((
        MatchWorldEntity,
        FallbackArenaMarker,
        SpatialChunk { cx: 0, cz: 0 },
        Mesh3d(meshes.add(Cuboid::new(floor_size.x, floor_size.y, floor_size.z))),
        MeshMaterial3d(floor_mat),
        Transform::from_translation(floor_center),
    ));

    // Bomb Site A & B tactical markers
    let pad_mesh = meshes.add(Cuboid::new(4.0, 0.03, 4.0));
    commands.spawn((
        MatchWorldEntity,
        FallbackArenaMarker,
        SpatialChunk { cx: 0, cz: 0 },
        Mesh3d(pad_mesh.clone()),
        MeshMaterial3d(rebel_accent),
        Transform::from_xyz(-8.5, 0.015, -6.0),
    ));
    commands.spawn((
        MatchWorldEntity,
        FallbackArenaMarker,
        SpatialChunk { cx: 0, cz: 0 },
        Mesh3d(pad_mesh),
        MeshMaterial3d(cyan_accent),
        Transform::from_xyz(8.5, 0.015, -6.0),
    ));

    let blocks: &[(Vec3, Vec3, bool)] = &[
        (Vec3::new(0.0, 2.0, -24.0), Vec3::new(36.0, 4.0, 0.8), true),
        (Vec3::new(0.0, 2.0, 24.0), Vec3::new(36.0, 4.0, 0.8), true),
        (Vec3::new(-18.0, 2.0, 0.0), Vec3::new(0.8, 4.0, 48.0), true),
        (Vec3::new(18.0, 2.0, 0.0), Vec3::new(0.8, 4.0, 48.0), true),
        (Vec3::new(-6.5, 1.1, 0.0), Vec3::new(3.2, 2.2, 2.4), false),
        (Vec3::new(6.5, 1.1, 0.0), Vec3::new(3.2, 2.2, 2.4), false),
        (Vec3::new(0.0, 0.65, 6.5), Vec3::new(4.2, 1.3, 1.4), false),
        (Vec3::new(0.0, 0.65, -6.5), Vec3::new(4.2, 1.3, 1.4), false),
        (Vec3::new(-10.5, 1.2, 10.0), Vec3::new(2.6, 2.4, 4.0), false),
        (Vec3::new(10.5, 1.2, 10.0), Vec3::new(2.6, 2.4, 4.0), false),
        (Vec3::new(-10.5, 1.2, -10.0), Vec3::new(2.6, 2.4, 4.0), false),
        (Vec3::new(10.5, 1.2, -10.0), Vec3::new(2.6, 2.4, 4.0), false),
    ];

    for &(center, size, is_wall) in blocks {
        push_obb_tris(
            Mat4::from_translation(center),
            size * 0.5,
            if is_wall { 1 } else { 14 },
            if is_wall { 0 } else { 40 },
            None,
            &mut tris,
        );
        commands.spawn((
            MatchWorldEntity,
            FallbackArenaMarker,
            SpatialChunk {
                cx: (center.x / PB_CULL_DIST).floor() as i32,
                cz: (center.z / PB_CULL_DIST).floor() as i32,
            },
            Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
            MeshMaterial3d(if is_wall {
                wall_mat.clone()
            } else {
                cover_mat.clone()
            }),
            Transform::from_translation(center),
        ));
    }

    coll_world.bounds_min = Vec3::new(-18.0, -0.5, -24.0);
    coll_world.bounds_max = Vec3::new(18.0, 5.0, 24.0);
    coll_world.bvh = BvhTree::build(tris);
}

fn default_arena_spawns() -> Vec<SpawnPointDef> {
    vec![
        SpawnPointDef {
            team: 0,
            pos: Vec3::new(-4.0, 0.0, -18.0),
            yaw_rad: std::f32::consts::PI,
        },
        SpawnPointDef {
            team: 0,
            pos: Vec3::new(0.0, 0.0, -18.0),
            yaw_rad: std::f32::consts::PI,
        },
        SpawnPointDef {
            team: 0,
            pos: Vec3::new(4.0, 0.0, -18.0),
            yaw_rad: std::f32::consts::PI,
        },
        SpawnPointDef {
            team: 1,
            pos: Vec3::new(-4.0, 0.0, 18.0),
            yaw_rad: 0.0,
        },
        SpawnPointDef {
            team: 1,
            pos: Vec3::new(0.0, 0.0, 18.0),
            yaw_rad: 0.0,
        },
        SpawnPointDef {
            team: 1,
            pos: Vec3::new(4.0, 0.0, 18.0),
            yaw_rad: 0.0,
        },
    ]
}

fn site_def(area: u8, pos: Vec3) -> BombSiteDef {
    BombSiteDef {
        area,
        name: if area == 0 {
            "A".to_string()
        } else {
            "B".to_string()
        },
        pos,
        center: pos,
        radius: 2.5,
    }
}

fn default_bomb_sites_for_map(map_id: &str) -> Vec<BombSiteDef> {
    match map_id {
        "downtown" => vec![
            site_def(0, Vec3::new(22.0, 2.0, 10.0)),
            site_def(1, Vec3::new(-24.0, 2.0, -6.0)),
        ],
        "luxville" => vec![
            site_def(0, Vec3::new(14.0, 0.0, -8.0)),
            site_def(1, Vec3::new(-14.0, 0.0, 8.0)),
        ],
        "blowcity" => vec![
            site_def(0, Vec3::new(16.0, 0.0, 6.0)),
            site_def(1, Vec3::new(-16.0, 0.0, -6.0)),
        ],
        _ => vec![
            site_def(0, Vec3::new(-8.5, 0.0, -6.0)),
            site_def(1, Vec3::new(8.5, 0.0, -6.0)),
        ],
    }
}
