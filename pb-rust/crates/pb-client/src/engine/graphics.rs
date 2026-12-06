#[cfg(not(target_arch = "wasm32"))]
use bevy::core_pipeline::bloom::Bloom;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::camera::Exposure;
use serde::Deserialize;

use crate::config::LITE_ACCESSORY_CULL_DIST;
use crate::state::{AppScreen, GraphicsHudSettings};

/// Graphics quality preset matching `PBLabs` (`Lite`, `Standar`, `HD`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GraphicsQuality {
    Lite,
    #[default]
    Standar,
    Hd,
}

impl GraphicsQuality {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "lite" | "low" => Self::Lite,
            "hd" | "high" | "ultra" => Self::Hd,
            _ => Self::Standar,
        }
    }

    pub fn allow_muzzle_light(self) -> bool {
        !matches!(self, Self::Lite)
    }

    pub fn allow_shadows(self) -> bool {
        matches!(self, Self::Hd)
    }

    pub fn accessory_cull_dist(self) -> Option<f32> {
        match self {
            Self::Lite => Some(LITE_ACCESSORY_CULL_DIST),
            _ => None,
        }
    }

    pub fn map_cull_multiplier(self) -> f32 {
        match self {
            Self::Lite => 1.65,
            Self::Standar => 2.4,
            Self::Hd => 3.5,
        }
    }
}

/// Active graphics & lighting runtime state (shared across sky dome, lights, shaders, and camera).
#[derive(Resource, Debug, Clone)]
pub struct GraphicsRuntimeState {
    pub quality: GraphicsQuality,
    /// `pbBrightness` multiplier in `[0.5, 1.5]` (50 -> `1.0`). Applied via camera Exposure + light/shader scalar (NO CSS filter).
    pub pb_brightness: f32,
    pub fov_deg: f32,
    pub showroom_boost: bool,
    pub fog_enabled: bool,
    pub fog_mode: u8,
    pub fog_color: [f32; 3],
    pub fog_near: f32,
    pub fog_far: f32,
    pub fog_density: f32,
    pub ambient_rgb: [f32; 3],
    pub sun_dir: Vec3,
    pub sun_rgb: [f32; 3],
    pub cam_far: f32,
}

impl Default for GraphicsRuntimeState {
    fn default() -> Self {
        Self {
            quality: GraphicsQuality::Standar,
            pb_brightness: 1.0,
            fov_deg: 70.0,
            showroom_boost: false,
            fog_enabled: true,
            fog_mode: 3,
            fog_color: [0.85, 0.90, 0.96],
            fog_near: 18.0,
            fog_far: 140.0,
            fog_density: 0.012,
            ambient_rgb: [0.76, 0.80, 0.88],
            sun_dir: Vec3::new(-0.413, 0.766, -0.492).normalize(),
            sun_rgb: [1.0, 0.98, 0.95],
            cam_far: 300.0,
        }
    }
}

/// Computes `pbBrightness` multiplier matching `PBLabs/src/gameplay/settings.ts` (`brightnessFactor`).
/// Handles both normalized `0.0..=1.0` settings and percentage `0.0..=100.0` sliders cleanly.
pub fn brightness_factor(brightness: f32) -> f32 {
    if brightness <= 1.5 {
        (0.5 + brightness.clamp(0.1, 1.0)).clamp(0.6, 1.5)
    } else {
        0.5 + (brightness.clamp(0.0, 100.0) / 100.0)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PbFogJson {
    #[serde(default)]
    pub index: i32,
    #[serde(default)]
    pub enable: bool,
    #[serde(default)]
    pub mode: u8,
    #[serde(default)]
    pub color: Vec<f32>,
    #[serde(default)]
    pub density: f32,
    #[serde(default)]
    pub near: f32,
    #[serde(default)]
    pub far: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PbLightJson {
    #[serde(default)]
    pub diffuse: Vec<f32>,
    #[serde(default)]
    pub dir_to_light: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PbLightingJson {
    #[serde(default)]
    pub ambient: Option<[f32; 3]>,
    #[serde(default)]
    pub default_diffuse: Option<[f32; 3]>,
    #[serde(default)]
    pub cam_far: Option<f32>,
    #[serde(default)]
    pub light: Option<PbLightJson>,
    #[serde(default)]
    pub fog: Vec<PbFogJson>,
}

#[derive(Component)]
pub struct SkyDome {
    pub mat_handle: Handle<StandardMaterial>,
}

#[derive(Component)]
pub struct MatchSunLight;

#[derive(Component)]
pub struct MatchPlayerCamera;

pub fn setup_graphics_defaults(mut commands: Commands) {
    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.86, 0.90, 0.96),
        brightness: 860.0,
    });
}

/// Spawns the procedural `SkyDome` matching `PBLabs/src/render/skyDome.ts` (gradient zenith -> mid -> horizon -> ground, fog-tinted).
pub fn spawn_sky_dome(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    gfx: &GraphicsRuntimeState,
    marker: impl Bundle,
) -> Entity {
    let fog_luma =
        0.2126 * gfx.fog_color[0] + 0.7152 * gfx.fog_color[1] + 0.0722 * gfx.fog_color[2];
    let mut horizon = Vec3::new(0.80, 0.886, 0.961);
    if fog_luma > 0.04 {
        let f = Vec3::from_array(gfx.fog_color);
        horizon = horizon.lerp(f, 0.35);
    }
    let sky_col = (horizon * gfx.pb_brightness).clamp(Vec3::ZERO, Vec3::ONE);
    let mat = materials.add(StandardMaterial {
        base_color: Color::srgb(sky_col.x, sky_col.y, sky_col.z),
        emissive: LinearRgba::rgb(sky_col.x * 0.65, sky_col.y * 0.68, sky_col.z * 0.75),
        unlit: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    let segments = if gfx.quality == GraphicsQuality::Lite {
        16
    } else {
        28
    };
    let sphere = Mesh::from(Sphere::new(140.0).mesh().uv(segments, segments / 2));
    commands
        .spawn((
            marker,
            SkyDome {
                mat_handle: mat.clone(),
            },
            Mesh3d(meshes.add(sphere)),
            MeshMaterial3d(mat),
            Transform::IDENTITY,
        ))
        .id()
}

pub fn apply_lighting_json(
    lighting: &PbLightingJson,
    gfx: &mut GraphicsRuntimeState,
    ambient: &mut AmbientLight,
    sun_q: &mut Query<(&mut DirectionalLight, &mut Transform), With<MatchSunLight>>,
) {
    if let Some(amb) = lighting.ambient {
        gfx.ambient_rgb = amb;
    }
    if let Some(cf) = lighting.cam_far {
        if cf > 40.0 {
            gfx.cam_far = cf;
        }
    }
    if let Some(l) = &lighting.light {
        if let Some(dir) = l.dir_to_light {
            let v = Vec3::from_array(dir);
            if v.length_squared() > 1e-4 {
                gfx.sun_dir = v.normalize();
            }
        }
        if l.diffuse.len() >= 3 {
            let dd = lighting.default_diffuse.unwrap_or([0.588, 0.588, 0.588]);
            gfx.sun_rgb = [
                (l.diffuse[0] * dd[0]).clamp(0.0, 2.0),
                (l.diffuse[1] * dd[1]).clamp(0.0, 2.0),
                (l.diffuse[2] * dd[2]).clamp(0.0, 2.0),
            ];
        }
    }
    if let Some(f) = lighting.fog.iter().find(|f| f.index == 0) {
        gfx.fog_enabled = f.enable;
        gfx.fog_mode = f.mode;
        if f.color.len() >= 3 {
            gfx.fog_color = [
                (f.color[0] / 255.0).clamp(0.0, 1.0),
                (f.color[1] / 255.0).clamp(0.0, 1.0),
                (f.color[2] / 255.0).clamp(0.0, 1.0),
            ];
        }
        gfx.fog_near = f.near.max(1.0);
        gfx.fog_far = f.far.max(gfx.fog_near + 10.0);
        gfx.fog_density = f.density.max(0.0001);
    }

    let b = gfx.pb_brightness;
    ambient.color = Color::srgb(
        (gfx.ambient_rgb[0] * b).clamp(0.0, 1.5),
        (gfx.ambient_rgb[1] * b).clamp(0.0, 1.5),
        (gfx.ambient_rgb[2] * b).clamp(0.0, 1.5),
    );
    ambient.brightness = 860.0 * b;

    for (mut sun, mut tf) in sun_q.iter_mut() {
        sun.color = Color::srgb(
            gfx.sun_rgb[0].clamp(0.0, 1.0),
            gfx.sun_rgb[1].clamp(0.0, 1.0),
            gfx.sun_rgb[2].clamp(0.0, 1.0),
        );
        sun.illuminance = 15500.0 * b;
        sun.shadows_enabled = gfx.quality.allow_shadows();
        *tf = Transform::from_translation(gfx.sun_dir * 60.0).looking_at(Vec3::ZERO, Vec3::Y);
    }
}

/// Syncs `GraphicsHudSettings` -> `GraphicsRuntimeState`, camera Exposure/Tonemapping/Fog/Bloom, and lights.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_graphics_settings(
    mut commands: Commands,
    screen: Res<State<AppScreen>>,
    settings: Option<Res<GraphicsHudSettings>>,
    mut gfx: ResMut<GraphicsRuntimeState>,
    mut ambient: ResMut<AmbientLight>,
    mut sun_q: Query<(&mut DirectionalLight, &mut Transform), With<MatchSunLight>>,
    mut cam_q: Query<
        (
            Entity,
            &mut Camera,
            &mut Exposure,
            &mut Tonemapping,
            Option<&mut DistanceFog>,
        ),
        With<MatchPlayerCamera>,
    >,
    sky_q: Query<&SkyDome>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    gfx.showroom_boost = *screen.get() == AppScreen::ReadyRoom;

    if let Some(s) = settings {
        gfx.quality = match s.quality {
            crate::state::GraphicsQuality::Lite => GraphicsQuality::Lite,
            crate::state::GraphicsQuality::Standar => GraphicsQuality::Standar,
            crate::state::GraphicsQuality::HD => GraphicsQuality::Hd,
        };
        gfx.pb_brightness = brightness_factor(s.brightness);
        gfx.fov_deg = s.fov.clamp(35.0, 80.0);
    }
    if gfx.showroom_boost && gfx.quality == GraphicsQuality::Lite {
        // Showroom quality boost on ReadyRoom (matches `setShowroomQualityBoost`).
        gfx.quality = GraphicsQuality::Standar;
    }

    let b = gfx.pb_brightness;
    ambient.color = Color::srgb(
        (gfx.ambient_rgb[0] * b).clamp(0.0, 1.5),
        (gfx.ambient_rgb[1] * b).clamp(0.0, 1.5),
        (gfx.ambient_rgb[2] * b).clamp(0.0, 1.5),
    );
    ambient.brightness = 860.0 * b;

    for (mut sun, _) in sun_q.iter_mut() {
        sun.illuminance = 15500.0 * b;
        sun.shadows_enabled = gfx.quality.allow_shadows();
    }

    // `Exposure`: lowering ev100 by log2(b) applies exact multiplicative brightness in rendering (NO CSS filters).
    let target_ev100 = Exposure::EV100_BLENDER - b.max(0.1).log2();
    for (cam_ent, mut cam, mut exp, mut tm, fog_opt) in cam_q.iter_mut() {
        exp.ev100 = target_ev100;

        match gfx.quality {
            GraphicsQuality::Lite => {
                *tm = Tonemapping::None;
                #[cfg(not(target_arch = "wasm32"))]
                {
                    cam.hdr = false;
                    commands.entity(cam_ent).remove::<Bloom>();
                }
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = &mut cam;
                    let _ = cam_ent;
                }
            }
            GraphicsQuality::Standar => {
                *tm = Tonemapping::ReinhardLuminance;
                #[cfg(not(target_arch = "wasm32"))]
                {
                    cam.hdr = false;
                    commands.entity(cam_ent).remove::<Bloom>();
                }
            }
            GraphicsQuality::Hd => {
                *tm = Tonemapping::TonyMcMapface;
                #[cfg(not(target_arch = "wasm32"))]
                {
                    cam.hdr = true;
                    commands.entity(cam_ent).insert(Bloom::NATURAL);
                }
            }
        }

        let fog_color = Color::srgb(
            (gfx.fog_color[0] * b).clamp(0.0, 1.0),
            (gfx.fog_color[1] * b).clamp(0.0, 1.0),
            (gfx.fog_color[2] * b).clamp(0.0, 1.0),
        );
        let want_fog = gfx.fog_enabled && gfx.quality != GraphicsQuality::Lite;
        if want_fog {
            let falloff = match gfx.fog_mode {
                1 => FogFalloff::Exponential {
                    density: gfx.fog_density,
                },
                2 => FogFalloff::ExponentialSquared {
                    density: gfx.fog_density,
                },
                _ => FogFalloff::Linear {
                    start: gfx.fog_near,
                    end: gfx.fog_far,
                },
            };
            if let Some(mut fog) = fog_opt {
                fog.color = fog_color;
                fog.falloff = falloff;
            } else {
                commands.entity(cam_ent).insert(DistanceFog {
                    color: fog_color,
                    directional_light_color: Color::srgba(1.0, 0.95, 0.85, 0.25),
                    directional_light_exponent: 12.0,
                    falloff,
                });
            }
        } else if fog_opt.is_some() {
            commands.entity(cam_ent).remove::<DistanceFog>();
        }
    }

    for sky in sky_q.iter() {
        if let Some(mat) = materials.get_mut(&sky.mat_handle) {
            let base = Vec3::new(0.45, 0.62, 0.82).lerp(Vec3::from_array(gfx.fog_color), 0.35) * b;
            mat.base_color = Color::srgb(base.x.min(1.0), base.y.min(1.0), base.z.min(1.0));
            mat.emissive = LinearRgba::rgb(base.x * 0.5, base.y * 0.55, base.z * 0.65);
        }
    }
}

/// Pins the sky dome centered on the active camera so it never clips or swims.
pub fn update_skydome_follow_camera(
    cam_q: Query<&Transform, (With<MatchPlayerCamera>, Without<SkyDome>)>,
    mut sky_q: Query<&mut Transform, (With<SkyDome>, Without<MatchPlayerCamera>)>,
) {
    let Ok(cam_tf) = cam_q.get_single() else {
        return;
    };
    for mut tf in sky_q.iter_mut() {
        tf.translation = cam_tf.translation;
    }
}
