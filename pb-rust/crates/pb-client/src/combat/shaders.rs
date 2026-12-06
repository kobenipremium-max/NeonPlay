use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderRef};
use std::collections::VecDeque;

use crate::engine::graphics::GraphicsRuntimeState;
use crate::engine::map_loader::MatchWorldEntity;

/// Embedded WGSL shader handle for `GlacierNeonExtension` (compatible with WebGL2 + Native).
pub const GLACIER_NEON_SHADER_HANDLE: Handle<Shader> =
    Handle::weak_from_u128(0x9a11_7f30_4c21_4d8a_9f22_0000_0001_0001);

pub const GLACIER_NEON_WGSL: &str = r#"
#import bevy_pbr::{
    pbr_types,
    pbr_functions::alpha_discard,
    pbr_fragment::pbr_input_from_standard_material,
}

#ifdef PREPASS_PIPELINE
#import bevy_pbr::{
    prepass_io::{VertexOutput, FragmentOutput},
    pbr_deferred_functions::deferred_output,
}
#else
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
}
#endif

struct GlacierNeonUniform {
    // x = mode (0 = standard, 1 = glacier, 2 = neon), y = time, z = pbBrightness, w = pulse
    params: vec4<f32>,
    // rgb = accent color A
    color_a: vec4<f32>,
    // rgb = accent color B
    color_b: vec4<f32>,
}

@group(2) @binding(100)
var<uniform> gn_ext: GlacierNeonUniform;

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(pbr_input.material, pbr_input.material.base_color);

    let mode = gn_ext.params.x;
    let t = gn_ext.params.y;
    let bright = gn_ext.params.z;
    let pulse = gn_ext.params.w;

    if mode > 0.5 && mode < 1.5 {
        // Glacier crystal-frost Fresnel + diagonal ice shimmer
        let view_dir = normalize(pbr_input.V);
        let nrm = normalize(pbr_input.world_normal);
        let fresnel = pow(1.0 - max(dot(view_dir, nrm), 0.0), 2.4);
        let shimmer = 0.5 + 0.5 * sin(in.world_position.x * 18.0 + in.world_position.y * 14.0 - t * 3.8);
        let frost = mix(gn_ext.color_a.rgb, gn_ext.color_b.rgb, shimmer);
        pbr_input.material.emissive = vec4<f32>(
            pbr_input.material.emissive.rgb + frost * (0.45 + fresnel * 1.45) * pulse,
            1.0
        );
    } else if mode >= 1.5 {
        // Cyber Neon dual-tone Cyan-Magenta circuit pulse
        let view_dir = normalize(pbr_input.V);
        let nrm = normalize(pbr_input.world_normal);
        let fresnel = pow(1.0 - max(dot(view_dir, nrm), 0.0), 2.0);
        let scan = 0.5 + 0.5 * sin(in.world_position.z * 22.0 - t * 5.2);
        let dual_col = mix(gn_ext.color_a.rgb, gn_ext.color_b.rgb, scan);
        pbr_input.material.emissive = vec4<f32>(
            pbr_input.material.emissive.rgb + dual_col * (0.55 + fresnel * 1.65) * pulse,
            1.0
        );
    }

#ifdef PREPASS_PIPELINE
    let out = deferred_output(in, pbr_input);
#else
    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    out.color = vec4<f32>(clamp(out.color.rgb * bright, vec3<f32>(0.0), vec3<f32>(1.0)), out.color.a);
#endif
    return out;
}
"#;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct GlacierNeonExtension {
    #[uniform(100)]
    pub params: Vec4,
    #[uniform(101)]
    pub color_a: Vec4,
    #[uniform(102)]
    pub color_b: Vec4,
}

impl Default for GlacierNeonExtension {
    fn default() -> Self {
        Self {
            params: Vec4::new(0.0, 0.0, 1.0, 1.0),
            color_a: Vec4::new(0.18, 0.78, 1.0, 1.0),
            color_b: Vec4::new(0.88, 0.97, 1.0, 1.0),
        }
    }
}

impl MaterialExtension for GlacierNeonExtension {
    fn fragment_shader() -> ShaderRef {
        GLACIER_NEON_SHADER_HANDLE.into()
    }
}

pub type GlacierNeonMaterial = ExtendedMaterial<StandardMaterial, GlacierNeonExtension>;

// ---------------------------------------------------------------------------
// Glacier & Neon Series Weapon Tables (`glacierSeries.ts` & `neonSeries.ts`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeaponTheme {
    #[default]
    Standard,
    Glacier,
    Neon,
}

pub const GLACIER_T77_SINGLE_ID: u32 = 104744;
pub const GLACIER_T77_DUAL_ID: u32 = 118974;

pub const P90_NEON_ID: u32 = 104078;
pub const AUG_A3_NEON_ID: u32 = 103699;
pub const CHEYTAC_M200_NEON_ID: u32 = 105995;
pub const KARAMBIT_NEON_ID: u32 = 301995;

/// All 8 Glacier Series weapons (including T77 Dual/Single pair = 9 IDs).
pub const GLACIER_WEAPON_IDS: &[u32] = &[
    105991, // Kar98k TSR Glacier
    103913, // Pindad SS3 Silence Glacier
    104744, // T77 Glacier (Dual Mode)
    118974, // T77 Glacier Single
    103914, // AUG A3 Glacier
    104120, // P90 Silence Glacier
    105992, // Tactilite T2 Glacier
    301991, // Butterfly Knife Glacier
    106991, // M1887 Glacier
];

/// All 4 Neon Series weapons.
pub const NEON_WEAPON_IDS: &[u32] = &[
    P90_NEON_ID,          // P90 Neon
    AUG_A3_NEON_ID,       // AUG A3 Neon
    CHEYTAC_M200_NEON_ID, // Cheytac M200 Neon
    KARAMBIT_NEON_ID,     // Karambit Neon
];

pub fn weapon_theme(weapon_id: u32, name: &str) -> WeaponTheme {
    if GLACIER_WEAPON_IDS.contains(&weapon_id)
        || name.to_ascii_lowercase().contains("glacier")
    {
        WeaponTheme::Glacier
    } else if NEON_WEAPON_IDS.contains(&weapon_id)
        || name.to_ascii_lowercase().contains("neon")
    {
        WeaponTheme::Neon
    } else {
        WeaponTheme::Standard
    }
}

#[derive(Resource)]
pub struct GlacierNeonMaterialHandles {
    pub glacier_body: Handle<GlacierNeonMaterial>,
    pub glacier_crystal: Handle<GlacierNeonMaterial>,
    pub neon_body: Handle<GlacierNeonMaterial>,
    pub neon_circuit: Handle<GlacierNeonMaterial>,
}

pub fn register_glacier_neon_shaders(app: &mut App) {
    app.add_plugins(MaterialPlugin::<GlacierNeonMaterial>::default())
        .init_resource::<KillBannerFeedState>();
}

pub fn setup_glacier_neon_materials(
    mut commands: Commands,
    mut shaders: ResMut<Assets<Shader>>,
    mut ext_mats: ResMut<Assets<GlacierNeonMaterial>>,
) {
    shaders.insert(
        &GLACIER_NEON_SHADER_HANDLE,
        Shader::from_wgsl(GLACIER_NEON_WGSL, "pb_glacier_neon.wgsl"),
    );

    let glacier_body = ext_mats.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::srgb(0.14, 0.28, 0.42),
            metallic: 0.72,
            perceptual_roughness: 0.22,
            ..default()
        },
        extension: GlacierNeonExtension {
            params: Vec4::new(1.0, 0.0, 1.0, 0.85),
            color_a: Vec4::new(0.12, 0.72, 0.98, 1.0),
            color_b: Vec4::new(0.85, 0.97, 1.0, 1.0),
        },
    });
    let glacier_crystal = ext_mats.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::srgb(0.32, 0.88, 1.0),
            emissive: LinearRgba::rgb(0.18, 0.95, 1.45),
            metallic: 0.35,
            perceptual_roughness: 0.14,
            ..default()
        },
        extension: GlacierNeonExtension {
            params: Vec4::new(1.0, 0.0, 1.0, 1.25),
            color_a: Vec4::new(0.22, 0.85, 1.0, 1.0),
            color_b: Vec4::new(1.0, 1.0, 1.0, 1.0),
        },
    });
    let neon_body = ext_mats.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::srgb(0.06, 0.08, 0.14),
            metallic: 0.85,
            perceptual_roughness: 0.25,
            ..default()
        },
        extension: GlacierNeonExtension {
            params: Vec4::new(2.0, 0.0, 1.0, 0.8),
            color_a: Vec4::new(0.0, 0.96, 1.0, 1.0),
            color_b: Vec4::new(1.0, 0.17, 0.84, 1.0),
        },
    });
    let neon_circuit = ext_mats.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::srgb(0.0, 0.96, 1.0),
            emissive: LinearRgba::rgb(0.10, 1.15, 1.45),
            metallic: 0.4,
            perceptual_roughness: 0.18,
            ..default()
        },
        extension: GlacierNeonExtension {
            params: Vec4::new(2.0, 0.0, 1.0, 1.35),
            color_a: Vec4::new(0.0, 0.96, 1.0, 1.0),
            color_b: Vec4::new(1.0, 0.17, 0.84, 1.0),
        },
    });

    commands.insert_resource(GlacierNeonMaterialHandles {
        glacier_body,
        glacier_crystal,
        neon_body,
        neon_circuit,
    });
}

pub fn update_glacier_neon_shaders(
    time: Res<Time>,
    gfx: Res<GraphicsRuntimeState>,
    handles: Option<Res<GlacierNeonMaterialHandles>>,
    mut ext_mats: ResMut<Assets<GlacierNeonMaterial>>,
) {
    let Some(h) = handles else {
        return;
    };
    let t = time.elapsed_secs();
    let bright = gfx.pb_brightness;
    for (mat_h, pulse) in [
        (&h.glacier_body, 0.85),
        (&h.glacier_crystal, 1.25),
        (&h.neon_body, 0.80),
        (&h.neon_circuit, 1.35),
    ] {
        if let Some(m) = ext_mats.get_mut(mat_h) {
            m.extension.params.y = t;
            m.extension.params.z = bright;
            m.extension.params.w = pulse;
        }
    }
}

// ---------------------------------------------------------------------------
// Orbital Switch Ring Burst (3D visual burst on switching to Glacier/Neon)
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct OrbitalSwitchRingBurst {
    pub age: f32,
    pub life: f32,
    pub mat: Handle<StandardMaterial>,
    pub base_color: LinearRgba,
}

pub fn spawn_switch_ring_burst(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    camera_ent: Entity,
    theme: WeaponTheme,
) {
    if theme == WeaponTheme::Standard {
        return;
    }
    let (color, emissive) = match theme {
        WeaponTheme::Glacier => (
            Color::srgba(0.45, 0.92, 1.0, 0.9),
            LinearRgba::rgb(0.35, 1.5, 2.2),
        ),
        WeaponTheme::Neon => (
            Color::srgba(1.0, 0.22, 0.86, 0.9),
            LinearRgba::rgb(0.15, 1.4, 2.0),
        ),
        WeaponTheme::Standard => return,
    };
    let mat = materials.add(StandardMaterial {
        base_color: color,
        emissive,
        unlit: true,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    let ring = meshes.add(Torus::new(0.08, 0.095));
    commands.entity(camera_ent).with_children(|cam| {
        cam.spawn((
            MatchWorldEntity,
            OrbitalSwitchRingBurst {
                age: 0.0,
                life: 0.36,
                mat: mat.clone(),
                base_color: emissive,
            },
            Mesh3d(ring),
            MeshMaterial3d(mat),
            Transform::from_xyz(0.15, -0.13, -0.36)
                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        ));
    });
}

pub fn update_switch_ring_bursts(
    mut commands: Commands,
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(Entity, &mut OrbitalSwitchRingBurst, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (ent, mut burst, mut tf) in q.iter_mut() {
        burst.age += dt;
        let u = (burst.age / burst.life).clamp(0.0, 1.0);
        if u >= 1.0 {
            commands.entity(ent).despawn_recursive();
            continue;
        }
        let s = 0.65 + u * 2.4;
        tf.scale = Vec3::splat(s);
        tf.rotate_local_y(dt * 8.5);
        if let Some(m) = materials.get_mut(&burst.mat) {
            let fade = 1.0 - u;
            m.emissive = LinearRgba::rgb(
                burst.base_color.red * fade,
                burst.base_color.green * fade,
                burst.base_color.blue * fade,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Weapon-Exclusive Glacier & Neon Kill Banners + Kill Feed Styling
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillBannerKind {
    Headshot,
    DoubleKill,
    TripleKill,
    UltraKill,
    ChainHeadshot,
    PiercingKill,
    MassKill,
    HelmetProtection,
}

impl KillBannerKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Headshot => "HEADSHOT",
            Self::DoubleKill => "DOUBLE KILL",
            Self::TripleKill => "TRIPLE KILL",
            Self::UltraKill => "ULTRA KILL",
            Self::ChainHeadshot => "CHAIN HEADSHOT",
            Self::PiercingKill => "PIERCING KILL",
            Self::MassKill => "MASS KILL",
            Self::HelmetProtection => "HELMET PROTECTION",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActiveKillBanner {
    pub kind: KillBannerKind,
    pub theme: WeaponTheme,
    pub time_left: f32,
    pub scale: f32,
}

#[derive(Debug, Clone)]
pub struct KillFeedEntry {
    pub killer: String,
    pub killer_team: u8,
    pub victim: String,
    pub victim_team: u8,
    pub weapon_name: String,
    pub theme: WeaponTheme,
    pub headshot: bool,
    pub multi_tag: Option<&'static str>,
    pub mine: bool,
    pub time_left: f32,
}

#[derive(Resource, Default)]
pub struct KillBannerFeedState {
    pub banner_queue: VecDeque<ActiveKillBanner>,
    pub current_banner: Option<ActiveKillBanner>,
    pub feed: VecDeque<KillFeedEntry>,
}

impl KillBannerFeedState {
    pub fn push_kill(
        &mut self,
        killer: String,
        killer_team: u8,
        victim: String,
        victim_team: u8,
        weapon_id: u32,
        weapon_name: String,
        headshot: bool,
        streak_kills: u32,
        piercing: bool,
        mine: bool,
    ) -> Option<KillBannerKind> {
        // Weapon-exclusive: ONLY Glacier weapons trigger Glacier theme, ONLY Neon weapons trigger Neon theme.
        let theme = weapon_theme(weapon_id, &weapon_name);

        let multi_tag = if streak_kills >= 4 {
            Some("ULTRA KILL")
        } else if streak_kills == 3 {
            Some("TRIPLE KILL")
        } else if streak_kills == 2 {
            Some("DOUBLE KILL")
        } else {
            None
        };

        self.feed.push_front(KillFeedEntry {
            killer,
            killer_team,
            victim,
            victim_team,
            weapon_name,
            theme,
            headshot,
            multi_tag,
            mine,
            time_left: 5.5,
        });
        while self.feed.len() > 5 {
            self.feed.pop_back();
        }

        if !mine {
            return None;
        }

        let banner_kind = if piercing {
            Some(KillBannerKind::PiercingKill)
        } else if streak_kills >= 4 {
            Some(KillBannerKind::UltraKill)
        } else if streak_kills == 3 {
            Some(KillBannerKind::TripleKill)
        } else if streak_kills == 2 {
            Some(KillBannerKind::DoubleKill)
        } else if headshot {
            Some(KillBannerKind::Headshot)
        } else {
            None
        };

        if let Some(kind) = banner_kind {
            if self.banner_queue.len() < 5 {
                self.banner_queue.push_back(ActiveKillBanner {
                    kind,
                    theme,
                    time_left: 1.5,
                    scale: 1.5,
                });
            }
        }
        banner_kind
    }

    pub fn tick(&mut self, dt: f32) {
        for item in self.feed.iter_mut() {
            item.time_left -= dt;
        }
        while self.feed.back().is_some_and(|e| e.time_left <= 0.0) {
            self.feed.pop_back();
        }

        if let Some(cur) = self.current_banner.as_mut() {
            cur.time_left -= dt;
            cur.scale = (cur.scale - dt * 5.0).max(1.0);
            if cur.time_left <= 0.0 {
                self.current_banner = None;
            }
        }
        if self.current_banner.is_none() {
            self.current_banner = self.banner_queue.pop_front();
        }
    }
}
