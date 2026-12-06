use std::collections::HashMap;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use pb_proto_matchudp::actions::{ActionOut, FireInfo, HitInfo, PosRot, WeaponSyncOut};

use crate::android_bridge::BridgeFrameInput;
use crate::config::{
    resolve_weapon_model_slug, ClientBootConfig, FetchSlot, MovementConfig, PROP_ID_BASE,
    spawn_fetch_bytes,
};
use crate::engine::audio::{
    MatchAudioBank, play_announce_sfx, play_footstep_sfx, play_sound_2d, play_sound_3d,
    play_weapon_fire_sfx,
};
use crate::engine::character::{
    CrosshairEnemyTarget, RemoteAvatar, spawn_helmet_drop,
};
use crate::engine::collision::{
    MapCollisionWorld, PbKccState, kcc_step, raycast_wall_penetration,
};
use crate::engine::graphics::{
    GraphicsQuality, GraphicsRuntimeState, MatchPlayerCamera,
};
use crate::engine::map_loader::{
    BreakablePropEntity, MapRuntimeState, damage_breakable_prop,
};
use crate::net::MatchNetClient;
use crate::state::{
    AccountState, GraphicsHudSettings, MatchHudState, RoomState,
};

use super::hitbox::{HitZone, SplitHitboxWorld, compute_pb_bullet_damage};
use super::shaders::{
    AUG_A3_NEON_ID, CHEYTAC_M200_NEON_ID, GLACIER_T77_DUAL_ID, GLACIER_T77_SINGLE_ID,
    GLACIER_WEAPON_IDS, GlacierNeonMaterialHandles, KARAMBIT_NEON_ID,
    KillBannerFeedState, NEON_WEAPON_IDS, P90_NEON_ID, WeaponTheme,
    spawn_switch_ring_burst, weapon_theme,
};

// ---------------------------------------------------------------------------
// Weapon Categories, Specs & Balance (`complete-cross.json` + `pbBalance.ts`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponCategory {
    Primary = 0,
    Secondary = 1,
    Melee = 2,
    Grenade = 3,
    Special = 4,
}

impl WeaponCategory {
    pub fn from_slot(slot: usize) -> Self {
        match slot {
            0 => Self::Primary,
            1 => Self::Secondary,
            2 => Self::Melee,
            3 => Self::Grenade,
            _ => Self::Special,
        }
    }

    pub fn from_json_str(s: &str, id: u32) -> Self {
        let up = s.to_ascii_uppercase();
        if up.contains("MELEE") || up.contains("KNIFE") || (300000..400000).contains(&id) && up.contains("KARAMBIT") {
            return Self::Melee;
        }
        if up.contains("HANDGUN") || up.contains("PISTOL") || up == "HG" || (200000..300000).contains(&id) {
            return Self::Secondary;
        }
        if up.contains("THROW") || up.contains("GRENADE") || (400000..500000).contains(&id) {
            return Self::Grenade;
        }
        if up.contains("SPECIAL") || up.contains("RPG") || (500000..800000).contains(&id) {
            if up.contains("KNIFE") || up.contains("MELEE") || id >= 700000 {
                return Self::Melee;
            }
            return Self::Special;
        }
        Self::Primary
    }
}

/// VIP / Limited / Glacier / Neon IDs eligible for +50% magazine & reserve boost (clip capped at 60).
pub const PREMIUM_AMMO_BOOST_IDS: &[u32] = &[
    105991, // AUG A3 Glacier
    103913, // P90 Ext Glacier
    104744, // T77 Glacier
    118974, // T77 Dual Glacier
    103914, // APC9 Glacier
    104120, // OA-93 Glacier
    105992, // SC-2010 Glacier
    301991, // Tactilite T2 Glacier
    106991, // M1887 Glacier
    P90_NEON_ID,
    AUG_A3_NEON_ID,
    CHEYTAC_M200_NEON_ID,
    KARAMBIT_NEON_ID,
];

#[derive(Debug, Clone)]
pub struct WeaponSpec {
    pub id: u32,
    pub name: String,
    pub category: WeaponCategory,
    pub family: String,
    pub damage: f32,
    pub fire_delay: f32,
    pub reload_duration: f32,
    pub clip_size: u32,
    pub reserve_max: u32,
    pub range_meters: f32,
    pub damage_decay_rate: f32,
    pub helmet_penetrate: f32,
    pub bullet_weight: f32,
    pub recoil_vert: f32,
    pub recoil_horiz: f32,
    pub spread_base: f32,
    pub spread_move: f32,
    pub spread_air: f32,
    pub spread_inc: f32,
    pub spread_max: f32,
    pub spread_decay: f32,
    pub speed_mult: f32,
    pub pellets: u32,
    pub is_auto: bool,
    pub has_scope: bool,
    pub fov_on_scope: f32,
    pub fov_on_scope2: f32,
    pub dual_partner_id: Option<u32>,
    pub is_dual: bool,
    pub is_silenced: bool,
    pub sfx_hint: String,
    pub model_slug: String,
    pub theme: WeaponTheme,
}

impl WeaponSpec {
    pub fn is_shotgun(&self) -> bool {
        self.family == "SG" || self.pellets > 1
    }

    pub fn is_sniper(&self) -> bool {
        self.family == "SR"
    }

    pub fn is_melee(&self) -> bool {
        self.category == WeaponCategory::Melee || self.family == "KNIFE"
    }

    pub fn is_throwable(&self) -> bool {
        self.category == WeaponCategory::Grenade
    }
}

#[derive(Resource)]
pub struct WeaponDbRes {
    pub specs: HashMap<u32, WeaponSpec>,
    pub sorted_ids_by_slot: [Vec<u32>; 5],
    pub fetch_slot: Option<FetchSlot<Vec<u8>>>,
    pub loaded_json: bool,
}

impl Default for WeaponDbRes {
    fn default() -> Self {
        let mut db = Self {
            specs: HashMap::new(),
            sorted_ids_by_slot: [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            fetch_slot: None,
            loaded_json: false,
        };
        db.seed_builtin_weapons();
        db.rebuild_sorted_indices();
        db
    }
}

impl WeaponDbRes {
    pub fn get(&self, id: u32) -> Option<&WeaponSpec> {
        self.specs.get(&id)
    }

    pub fn get_or_default(&self, id: u32, slot: usize) -> WeaponSpec {
        if let Some(s) = self.specs.get(&id) {
            return s.clone();
        }
        let fallback_id = match slot {
            0 => 103004,
            1 => 201001,
            2 => 301001,
            3 => 401001,
            _ => 501001,
        };
        self.specs
            .get(&fallback_id)
            .cloned()
            .unwrap_or_else(|| default_rifle_spec(id, "K-2"))
    }

    pub fn rebuild_sorted_indices(&mut self) {
        for slot_vec in &mut self.sorted_ids_by_slot {
            slot_vec.clear();
        }
        for spec in self.specs.values() {
            let idx = (spec.category as usize).min(4);
            self.sorted_ids_by_slot[idx].push(spec.id);
        }
        for slot_vec in &mut self.sorted_ids_by_slot {
            slot_vec.sort_by(|a, b| {
                let na = self.specs.get(a).map(|s| s.name.as_str()).unwrap_or("");
                let nb = self.specs.get(b).map(|s| s.name.as_str()).unwrap_or("");
                na.to_ascii_lowercase()
                    .cmp(&nb.to_ascii_lowercase())
                    .then_with(|| a.cmp(b))
            });
        }
    }

    fn seed_builtin_weapons(&mut self) {
        let builtins = vec![
            // Standard Assault Rifles & SMGs
            default_rifle_spec(103004, "AUG A3"),
            default_rifle_spec(103001, "K-2"),
            default_rifle_spec(103015, "SC-2010"),
            WeaponSpec {
                id: 104006,
                name: "P90 Ext".into(),
                family: "SMG".into(),
                damage: 25.0,
                fire_delay: 0.068,
                reload_duration: 2.1,
                clip_size: 50,
                reserve_max: 250,
                speed_mult: 0.96,
                has_scope: true,
                fov_on_scope: 55.0,
                ..default_rifle_spec(104006, "P90 Ext")
            },
            WeaponSpec {
                id: 104013,
                name: "Kriss S.V".into(),
                family: "SMG".into(),
                damage: 26.0,
                fire_delay: 0.068,
                reload_duration: 1.9,
                clip_size: 30,
                reserve_max: 180,
                speed_mult: 0.96,
                dual_partner_id: Some(118001),
                ..default_rifle_spec(104013, "Kriss S.V")
            },
            WeaponSpec {
                id: 118001,
                name: "Kriss S.V Dual".into(),
                family: "SMG".into(),
                damage: 22.0,
                fire_delay: 0.048,
                reload_duration: 2.3,
                clip_size: 60,
                reserve_max: 240,
                speed_mult: 0.94,
                dual_partner_id: Some(104013),
                is_dual: true,
                ..default_rifle_spec(118001, "Kriss S.V Dual")
            },
            WeaponSpec {
                id: 104054,
                name: "OA-93".into(),
                family: "SMG".into(),
                damage: 27.0,
                fire_delay: 0.065,
                reload_duration: 1.95,
                clip_size: 30,
                reserve_max: 180,
                speed_mult: 0.97,
                dual_partner_id: Some(104055),
                ..default_rifle_spec(104054, "OA-93")
            },
            WeaponSpec {
                id: 104055,
                name: "OA-93 Dual".into(),
                family: "SMG".into(),
                damage: 23.0,
                fire_delay: 0.046,
                reload_duration: 2.35,
                clip_size: 60,
                reserve_max: 240,
                speed_mult: 0.95,
                dual_partner_id: Some(104054),
                is_dual: true,
                ..default_rifle_spec(104055, "OA-93 Dual")
            },
            // All 8 Glacier Weapons + Dual Variant
            WeaponSpec {
                id: 105991,
                name: "AUG A3 Glacier".into(),
                theme: WeaponTheme::Glacier,
                ..default_rifle_spec(105991, "AUG A3 Glacier")
            },
            WeaponSpec {
                id: 103913,
                name: "P90 Ext Glacier".into(),
                family: "SMG".into(),
                damage: 27.0,
                fire_delay: 0.065,
                reload_duration: 2.0,
                clip_size: 50,
                reserve_max: 250,
                speed_mult: 0.96,
                has_scope: true,
                fov_on_scope: 55.0,
                theme: WeaponTheme::Glacier,
                ..default_rifle_spec(103913, "P90 Ext Glacier")
            },
            WeaponSpec {
                id: GLACIER_T77_SINGLE_ID,
                name: "T77 Glacier".into(),
                family: "SMG".into(),
                damage: 26.0,
                fire_delay: 0.062,
                reload_duration: 1.9,
                clip_size: 30,
                reserve_max: 180,
                speed_mult: 0.97,
                dual_partner_id: Some(GLACIER_T77_DUAL_ID),
                theme: WeaponTheme::Glacier,
                ..default_rifle_spec(GLACIER_T77_SINGLE_ID, "T77 Glacier")
            },
            WeaponSpec {
                id: GLACIER_T77_DUAL_ID,
                name: "T77 Glacier Dual".into(),
                family: "SMG".into(),
                damage: 22.0,
                fire_delay: 0.045,
                reload_duration: 2.3,
                clip_size: 60,
                reserve_max: 240,
                speed_mult: 0.95,
                dual_partner_id: Some(GLACIER_T77_SINGLE_ID),
                is_dual: true,
                theme: WeaponTheme::Glacier,
                ..default_rifle_spec(GLACIER_T77_DUAL_ID, "T77 Glacier Dual")
            },
            WeaponSpec {
                id: 103914,
                name: "APC9 Glacier".into(),
                family: "SMG".into(),
                damage: 28.0,
                fire_delay: 0.070,
                reload_duration: 1.9,
                clip_size: 30,
                reserve_max: 180,
                speed_mult: 0.96,
                theme: WeaponTheme::Glacier,
                ..default_rifle_spec(103914, "APC9 Glacier")
            },
            WeaponSpec {
                id: 104120,
                name: "OA-93 Glacier".into(),
                family: "SMG".into(),
                damage: 27.0,
                fire_delay: 0.064,
                reload_duration: 1.9,
                clip_size: 30,
                reserve_max: 180,
                speed_mult: 0.97,
                theme: WeaponTheme::Glacier,
                ..default_rifle_spec(104120, "OA-93 Glacier")
            },
            WeaponSpec {
                id: 105992,
                name: "SC-2010 Glacier".into(),
                family: "AR".into(),
                damage: 34.0,
                fire_delay: 0.095,
                reload_duration: 2.1,
                clip_size: 30,
                reserve_max: 180,
                has_scope: true,
                fov_on_scope: 54.0,
                theme: WeaponTheme::Glacier,
                ..default_rifle_spec(105992, "SC-2010 Glacier")
            },
            WeaponSpec {
                id: 301991,
                name: "Tactilite T2 Glacier".into(),
                family: "SR".into(),
                damage: 102.0,
                fire_delay: 1.25,
                reload_duration: 2.6,
                clip_size: 10,
                reserve_max: 40,
                range_meters: 160.0,
                damage_decay_rate: 0.08,
                helmet_penetrate: 90.0,
                bullet_weight: 2.2,
                recoil_vert: 3.4,
                spread_base: 0.002,
                spread_move: 0.04,
                speed_mult: 0.88,
                is_auto: false,
                has_scope: true,
                fov_on_scope: 34.0,
                fov_on_scope2: 14.0,
                theme: WeaponTheme::Glacier,
                ..default_rifle_spec(301991, "Tactilite T2 Glacier")
            },
            WeaponSpec {
                id: 106991,
                name: "M1887 Glacier".into(),
                family: "SG".into(),
                damage: 20.0,
                fire_delay: 0.85,
                reload_duration: 2.3,
                clip_size: 8,
                reserve_max: 40,
                range_meters: 26.0,
                damage_decay_rate: 0.65,
                helmet_penetrate: 25.0,
                recoil_vert: 2.6,
                spread_base: 0.055,
                spread_move: 0.07,
                speed_mult: 0.92,
                pellets: 9,
                is_auto: false,
                has_scope: false,
                theme: WeaponTheme::Glacier,
                ..default_rifle_spec(106991, "M1887 Glacier")
            },
            // All 4 Neon Weapons
            WeaponSpec {
                id: P90_NEON_ID,
                name: "P90 Neon".into(),
                family: "SMG".into(),
                damage: 27.0,
                fire_delay: 0.065,
                reload_duration: 2.0,
                clip_size: 50,
                reserve_max: 250,
                speed_mult: 0.96,
                has_scope: true,
                fov_on_scope: 55.0,
                theme: WeaponTheme::Neon,
                ..default_rifle_spec(P90_NEON_ID, "P90 Neon")
            },
            WeaponSpec {
                id: AUG_A3_NEON_ID,
                name: "AUG A3 Neon".into(),
                theme: WeaponTheme::Neon,
                ..default_rifle_spec(AUG_A3_NEON_ID, "AUG A3 Neon")
            },
            WeaponSpec {
                id: CHEYTAC_M200_NEON_ID,
                name: "CheyTac M200 Neon".into(),
                family: "SR".into(),
                damage: 106.0,
                fire_delay: 1.30,
                reload_duration: 2.7,
                clip_size: 7,
                reserve_max: 35,
                range_meters: 170.0,
                damage_decay_rate: 0.06,
                helmet_penetrate: 95.0,
                bullet_weight: 2.5,
                recoil_vert: 3.6,
                spread_base: 0.002,
                spread_move: 0.045,
                speed_mult: 0.87,
                is_auto: false,
                has_scope: true,
                fov_on_scope: 32.0,
                fov_on_scope2: 14.0,
                theme: WeaponTheme::Neon,
                ..default_rifle_spec(CHEYTAC_M200_NEON_ID, "CheyTac M200 Neon")
            },
            WeaponSpec {
                id: KARAMBIT_NEON_ID,
                name: "Karambit Neon".into(),
                category: WeaponCategory::Melee,
                family: "KNIFE".into(),
                damage: 68.0,
                fire_delay: 0.42,
                reload_duration: 0.0,
                clip_size: 0,
                reserve_max: 0,
                range_meters: 2.4,
                speed_mult: 1.04,
                is_auto: false,
                has_scope: false,
                theme: WeaponTheme::Neon,
                ..default_rifle_spec(KARAMBIT_NEON_ID, "Karambit Neon")
            },
            // Standard Snipers & Shotguns
            WeaponSpec {
                id: 301005,
                name: "CheyTac M200".into(),
                family: "SR".into(),
                damage: 100.0,
                fire_delay: 1.32,
                reload_duration: 2.8,
                clip_size: 7,
                reserve_max: 35,
                range_meters: 165.0,
                damage_decay_rate: 0.08,
                helmet_penetrate: 92.0,
                bullet_weight: 2.4,
                recoil_vert: 3.5,
                spread_base: 0.002,
                spread_move: 0.045,
                speed_mult: 0.87,
                is_auto: false,
                has_scope: true,
                fov_on_scope: 32.0,
                fov_on_scope2: 14.0,
                ..default_rifle_spec(301005, "CheyTac M200")
            },
            WeaponSpec {
                id: 106002,
                name: "M1887".into(),
                family: "SG".into(),
                damage: 19.0,
                fire_delay: 0.88,
                reload_duration: 2.4,
                clip_size: 8,
                reserve_max: 32,
                range_meters: 25.0,
                damage_decay_rate: 0.68,
                helmet_penetrate: 22.0,
                recoil_vert: 2.6,
                spread_base: 0.055,
                spread_move: 0.075,
                speed_mult: 0.92,
                pellets: 9,
                is_auto: false,
                has_scope: false,
                ..default_rifle_spec(106002, "M1887")
            },
            // Secondaries
            WeaponSpec {
                id: 201001,
                name: "K-5".into(),
                category: WeaponCategory::Secondary,
                family: "HG".into(),
                damage: 29.0,
                fire_delay: 0.16,
                reload_duration: 1.75,
                clip_size: 12,
                reserve_max: 60,
                range_meters: 55.0,
                speed_mult: 0.99,
                is_auto: false,
                has_scope: false,
                ..default_rifle_spec(201001, "K-5")
            },
            WeaponSpec {
                id: 202003,
                name: "Desert Eagle".into(),
                category: WeaponCategory::Secondary,
                family: "HG".into(),
                damage: 52.0,
                fire_delay: 0.28,
                reload_duration: 1.9,
                clip_size: 7,
                reserve_max: 35,
                range_meters: 65.0,
                helmet_penetrate: 65.0,
                recoil_vert: 2.2,
                speed_mult: 0.98,
                is_auto: false,
                has_scope: false,
                ..default_rifle_spec(202003, "Desert Eagle")
            },
            // Melee
            WeaponSpec {
                id: 301001,
                name: "M-7".into(),
                category: WeaponCategory::Melee,
                family: "KNIFE".into(),
                damage: 58.0,
                fire_delay: 0.46,
                reload_duration: 0.0,
                clip_size: 0,
                reserve_max: 0,
                range_meters: 2.3,
                speed_mult: 1.03,
                is_auto: false,
                has_scope: false,
                ..default_rifle_spec(301001, "M-7")
            },
            // Grenades & Special
            WeaponSpec {
                id: 401001,
                name: "K-400".into(),
                category: WeaponCategory::Grenade,
                family: "THROW".into(),
                damage: 115.0,
                fire_delay: 0.85,
                reload_duration: 0.0,
                clip_size: 1,
                reserve_max: 0,
                range_meters: 12.0,
                speed_mult: 1.0,
                is_auto: false,
                has_scope: false,
                ..default_rifle_spec(401001, "K-400")
            },
            WeaponSpec {
                id: 501001,
                name: "Smoke".into(),
                category: WeaponCategory::Special,
                family: "THROW".into(),
                damage: 0.0,
                fire_delay: 0.85,
                reload_duration: 0.0,
                clip_size: 1,
                reserve_max: 0,
                range_meters: 9.0,
                speed_mult: 1.0,
                is_auto: false,
                has_scope: false,
                ..default_rifle_spec(501001, "Smoke")
            },
            WeaponSpec {
                id: 501002,
                name: "FlashBang".into(),
                category: WeaponCategory::Special,
                family: "THROW".into(),
                damage: 0.0,
                fire_delay: 0.85,
                reload_duration: 0.0,
                clip_size: 1,
                reserve_max: 0,
                range_meters: 16.0,
                speed_mult: 1.0,
                is_auto: false,
                has_scope: false,
                ..default_rifle_spec(501002, "FlashBang")
            },
        ];

        for mut spec in builtins {
            apply_authentic_pb_balance(&mut spec);
            self.specs.insert(spec.id, spec);
        }
    }

    pub fn parse_complete_cross_json(&mut self, bytes: &[u8]) {
        let Ok(root) = serde_json::from_slice::<serde_json::Value>(bytes) else {
            return;
        };

        let items: Vec<serde_json::Value> = if let Some(arr) = root.as_array() {
            arr.clone()
        } else if let Some(arr) = root.get("weapons").and_then(|v| v.as_array()) {
            arr.clone()
        } else if let Some(obj) = root.as_object() {
            obj.values().cloned().collect()
        } else {
            return;
        };

        for item in items {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let id = json_u32(obj, &["id", "weaponId", "ItemId", "itemId"]).unwrap_or(0);
            if id == 0 {
                continue;
            }
            let name = json_str(obj, &["name", "Name", "label"])
                .unwrap_or_else(|| format!("Weapon {id}"));
            let cat_str = json_str(obj, &["category", "Category", "slotName"]).unwrap_or_default();
            let family_raw = json_str(obj, &["family", "Family", "subType", "type"])
                .unwrap_or_else(|| infer_family(&name, id));

            let mut spec = self.specs.get(&id).cloned().unwrap_or_else(|| WeaponSpec {
                id,
                name: name.clone(),
                category: WeaponCategory::from_json_str(&cat_str, id),
                family: normalize_family(&family_raw, &name, id),
                model_slug: resolve_weapon_model_slug(id, &name),
                theme: weapon_theme(id, &name),
                ..default_rifle_spec(id, &name)
            });

            spec.name = name.clone();
            spec.theme = weapon_theme(id, &name);
            spec.model_slug = json_str(obj, &["model", "modelSlug", "glb"])
                .map(|s| {
                    s.trim_end_matches(".glb")
                        .trim_start_matches("weapons/models/")
                        .to_string()
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| resolve_weapon_model_slug(id, &name));

            if let Some(d) = json_f32(obj, &["damage", "Damage"]) {
                if d > 0.0 {
                    spec.damage = d;
                }
            }
            if let Some(fd) = json_f32(obj, &["fireDelay", "FireDelay", "fire_delay"]) {
                if fd > 0.01 {
                    spec.fire_delay = fd;
                }
            } else if let Some(rpm) = json_f32(obj, &["rpm", "RPM"]) {
                if rpm > 1.0 {
                    spec.fire_delay = 60.0 / rpm;
                }
            }
            if let Some(rt) = json_f32(obj, &["reloadDuration", "ReloadTime", "reloadTime"]) {
                if rt > 0.1 {
                    spec.reload_duration = rt;
                }
            }
            if let Some(clip) = json_u32(obj, &["clipSize", "LoadBullet", "clip", "magSize"]) {
                if clip > 0 {
                    spec.clip_size = clip;
                }
            }
            if let Some(res) = json_u32(obj, &["maxBullet", "MaxBullet", "reserveMax", "reserve"]) {
                if res > 0 {
                    spec.reserve_max = res;
                }
            }
            if let Some(rng) = json_f32(obj, &["range", "Range", "rangeMeters"]) {
                if rng > 0.5 {
                    spec.range_meters = rng;
                }
            }
            if let Some(fov) = json_f32(obj, &["fovOnScope", "FovOnScope"]) {
                if fov > 5.0 {
                    spec.has_scope = true;
                    spec.fov_on_scope = fov;
                }
            }
            if let Some(fov2) = json_f32(obj, &["fovOnScope2", "FovOnScope2"]) {
                if fov2 > 3.0 {
                    spec.fov_on_scope2 = fov2;
                }
            }
            if let Some(pellets) = json_u32(obj, &["pellets", "FireBulletCount", "shotgunPellets"]) {
                if pellets > 1 {
                    spec.pellets = pellets;
                }
            }
            if let Some(sfx) = json_str(obj, &["sfxFire", "fireSound", "sound"]) {
                spec.sfx_hint = sfx;
            }
            if let Some(dual_id) = json_u32(obj, &["dualPartnerId", "dualId"]) {
                if dual_id != 0 && dual_id != id {
                    spec.dual_partner_id = Some(dual_id);
                }
            }
            if spec.dual_partner_id.is_none() {
                spec.dual_partner_id = known_dual_partner(id);
            }
            spec.is_dual = spec.name.to_ascii_lowercase().contains("dual")
                || id == GLACIER_T77_DUAL_ID
                || id == 118001
                || id == 104055;

            apply_authentic_pb_balance(&mut spec);
            self.specs.insert(id, spec);
        }

        // Preserve Karambit Neon as melee if JSON parsed 301995 generically
        if let Some(k) = self.specs.get_mut(&KARAMBIT_NEON_ID) {
            if k.name.to_ascii_lowercase().contains("karambit") {
                k.category = WeaponCategory::Melee;
                k.family = "KNIFE".into();
            }
        }
        self.rebuild_sorted_indices();
        self.loaded_json = true;
    }
}

fn known_dual_partner(id: u32) -> Option<u32> {
    match id {
        GLACIER_T77_SINGLE_ID => Some(GLACIER_T77_DUAL_ID),
        GLACIER_T77_DUAL_ID => Some(GLACIER_T77_SINGLE_ID),
        104013 => Some(118001),
        118001 => Some(104013),
        104054 => Some(104055),
        104055 => Some(104054),
        _ => None,
    }
}

/// Applies `pbBalance.ts` + +50% mag/reserve boost (clip capped at 60) for VIP/Limited/Glacier/Neon.
pub fn apply_authentic_pb_balance(spec: &mut WeaponSpec) {
    let is_premium = spec.theme != WeaponTheme::Standard
        || PREMIUM_AMMO_BOOST_IDS.contains(&spec.id)
        || GLACIER_WEAPON_IDS.contains(&spec.id)
        || NEON_WEAPON_IDS.contains(&spec.id);

    if is_premium && !spec.is_melee() && !spec.is_throwable() && spec.clip_size > 0 {
        let boosted_clip = ((spec.clip_size as f32) * 1.5).round() as u32;
        spec.clip_size = boosted_clip.min(60);
        spec.reserve_max = ((spec.reserve_max as f32) * 1.5).round() as u32;
    }

    if spec.family == "SG" && spec.pellets < 8 {
        spec.pellets = 9;
    }
    if spec.family == "SR" && spec.fov_on_scope <= 0.1 {
        spec.has_scope = true;
        spec.fov_on_scope = 32.0;
        spec.fov_on_scope2 = 14.0;
    }
}

fn default_rifle_spec(id: u32, name: &str) -> WeaponSpec {
    WeaponSpec {
        id,
        name: name.to_string(),
        category: WeaponCategory::Primary,
        family: "AR".to_string(),
        damage: 32.0,
        fire_delay: 0.092,
        reload_duration: 2.15,
        clip_size: 30,
        reserve_max: 180,
        range_meters: 95.0,
        damage_decay_rate: 0.25,
        helmet_penetrate: 45.0,
        bullet_weight: 1.0,
        recoil_vert: 1.15,
        recoil_horiz: 0.45,
        spread_base: 0.008,
        spread_move: 0.028,
        spread_air: 0.065,
        spread_inc: 0.006,
        spread_max: 0.085,
        spread_decay: 0.18,
        speed_mult: 0.92,
        pellets: 1,
        is_auto: true,
        has_scope: true,
        fov_on_scope: 54.0,
        fov_on_scope2: 0.0,
        dual_partner_id: known_dual_partner(id),
        is_dual: false,
        is_silenced: name.to_ascii_lowercase().contains("silenc"),
        sfx_hint: String::new(),
        model_slug: resolve_weapon_model_slug(id, name),
        theme: weapon_theme(id, name),
    }
}

fn infer_family(name: &str, id: u32) -> String {
    let low = name.to_ascii_lowercase();
    if low.contains("cheytac") || low.contains("tactilite") || low.contains("awp") || low.contains("l115") || (300000..302000).contains(&id) && !low.contains("karambit") {
        if low.contains("m-7") || low.contains("karambit") {
            return "KNIFE".into();
        }
        return "SR".into();
    }
    if low.contains("m1887") || low.contains("spas") || low.contains("870") {
        return "SG".into();
    }
    if low.contains("p90") || low.contains("kriss") || low.contains("oa-93") || low.contains("t77") || low.contains("apc9") || low.contains("mp7") {
        return "SMG".into();
    }
    if (200000..300000).contains(&id) || low.contains("glock") || low.contains("eagle") || low.contains("k-5") {
        return "HG".into();
    }
    if low.contains("karambit") || low.contains("knife") || low.contains("fang") || low.contains("m-7") {
        return "KNIFE".into();
    }
    if (400000..600000).contains(&id) {
        return "THROW".into();
    }
    "AR".into()
}

fn normalize_family(raw: &str, name: &str, id: u32) -> String {
    let up = raw.to_ascii_uppercase();
    if up.contains("SNIPER") || up == "SR" {
        "SR".into()
    } else if up.contains("SHOTGUN") || up == "SG" {
        "SG".into()
    } else if up.contains("SMG") || up.contains("SUB") {
        "SMG".into()
    } else if up.contains("HG") || up.contains("PISTOL") || up.contains("HANDGUN") {
        "HG".into()
    } else if up.contains("KNIFE") || up.contains("MELEE") {
        "KNIFE".into()
    } else if up.contains("THROW") || up.contains("GRENADE") {
        "THROW".into()
    } else if up == "AR" || up.contains("ASSAULT") {
        "AR".into()
    } else {
        infer_family(name, id)
    }
}

fn json_u32(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<u32> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(n) = v.as_u64() {
                return Some(n as u32);
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<u32>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn json_f32(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<f32> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(n) = v.as_f64() {
                return Some(n as f32);
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<f32>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn json_str(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub fn init_weapon_db(boot: Res<ClientBootConfig>, mut db: ResMut<WeaponDbRes>) {
    if db.fetch_slot.is_none() && !db.loaded_json {
        db.fetch_slot = Some(spawn_fetch_bytes(
            boot.resolve_asset_url("weapons/complete-cross.json"),
        ));
    }
}

pub fn poll_weapon_db_fetch(mut db: ResMut<WeaponDbRes>) {
    let bytes_opt = db
        .fetch_slot
        .as_mut()
        .and_then(|s| s.lock().ok().and_then(|mut g| g.take()));
    if let Some(Ok(bytes)) = bytes_opt {
        db.parse_complete_cross_json(&bytes);
    }
}

// ---------------------------------------------------------------------------
// Pre-Warmed O(1) 1PV Viewmodel Pool + 3PV LOD Attachments
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct CombatWorldEntity;

#[derive(Component)]
pub struct ViewmodelSlotEntity {
    pub slot: usize,
    pub weapon_id: u32,
}

#[derive(Component)]
pub struct ViewmodelMuzzleFlash {
    pub timer: f32,
    pub has_light: bool,
}

#[derive(Component)]
pub struct BulletTracerEntity {
    pub age: f32,
    pub life: f32,
}

#[derive(Component)]
pub struct ImpactDecalEntity {
    pub age: f32,
    pub life: f32,
}

#[derive(Component)]
pub struct DroppedWeaponEntity {
    pub slot_idx: usize,
    pub weapon_id: u32,
    pub clip: u32,
    pub reserve: u32,
    pub vel: Vec3,
    pub grounded: bool,
    pub age: f32,
    pub max_idle: f32,
    pub fade_dur: f32,
}

#[derive(Resource, Default)]
pub struct ViewmodelPool {
    /// Maps `(slot, weapon_id) -> pre-warmed child Entity` for O(1) Visibility toggle on `Q-Q` / `B`.
    pub entities: HashMap<(usize, u32), Entity>,
    pub active_entity: Option<Entity>,
    pub muzzle_flash_entity: Option<Entity>,
}

// ---------------------------------------------------------------------------
// Local Combat Runtime State + Touch/Bot Events
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct EquippedSlotRuntime {
    pub weapon_id: u32,
    pub clip: u32,
    pub reserve: u32,
    pub dual_active: bool,
}

impl Default for EquippedSlotRuntime {
    fn default() -> Self {
        Self {
            weapon_id: 103004,
            clip: 30,
            reserve: 180,
            dual_active: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PendingThrowAction {
    pub weapon_id: u32,
    pub slot_idx: usize,
    pub origin: Vec3,
    pub dir: Vec3,
}

#[derive(Debug, Clone)]
pub struct LocalBotHitEvent {
    pub bot_slot: u16,
    pub damage: i32,
    pub headshot: bool,
    pub helmet_blocked: bool,
    pub zone: HitZone,
    pub weapon_id: u32,
    pub weapon_name: String,
    pub hit_point: Vec3,
    pub shot_dir: Vec3,
    pub piercing: bool,
}

#[derive(Resource, Default)]
pub struct PendingBotHits {
    pub events: Vec<LocalBotHitEvent>,
}

/// Filled by `touch_hud.rs` on mobile/WebView so combat & movement share unified input.
#[derive(Resource, Default)]
pub struct TouchCombatInput {
    pub move_axis: Vec2,
    pub fire_held: bool,
    pub fire_just_pressed: bool,
    pub aim_just_pressed: bool,
    pub jump_just_pressed: bool,
    pub crouch_toggled: bool,
    pub reload_just_pressed: bool,
    pub quick_switch_just_pressed: bool,
    pub drop_just_pressed: bool,
    pub c4_hold_active: bool,
}

#[derive(Resource)]
pub struct PlayerCombatState {
    pub kcc: PbKccState,
    pub yaw: f32,
    pub pitch: f32,
    pub recoil_pitch: f32,
    pub recoil_yaw: f32,
    pub active_slot: usize,
    pub prev_slot: usize,
    pub slots: [EquippedSlotRuntime; 5],
    pub fire_cooldown: f32,
    pub reload_timer: f32,
    pub equip_timer: f32,
    pub scope_level: u8,
    pub scope_sway_t: f32,
    pub optic_kick: f32,
    pub spread: f32,
    pub hp: i32,
    pub armor: i32,
    pub alive: bool,
    pub respawn_timer: f32,
    pub invuln_until: f64,
    pub streak_kills: u32,
    pub streak_window_left: f32,
    pub last_net_sync_time: f64,
    pub step_dist_acc: f32,
    pub step_idx: usize,
    pub hitmarker_timer: f32,
    pub hitmarker_headshot: bool,
    pub hitmarker_armor: bool,
    pub damage_dir_timer: f32,
    pub damage_dir_angle: f32,
    pub flash_blind_alpha: f32,
    pub viewmodel_recoil_z: f32,
    pub viewmodel_bob_t: f32,
    pub pickup_scan_timer: f32,
    pub pending_throw: Option<PendingThrowAction>,
    pub rng_state: u64,
}

impl Default for PlayerCombatState {
    fn default() -> Self {
        Self {
            kcc: PbKccState::default(),
            yaw: 0.0,
            pitch: 0.0,
            recoil_pitch: 0.0,
            recoil_yaw: 0.0,
            active_slot: 0,
            prev_slot: 1,
            slots: [
                EquippedSlotRuntime {
                    weapon_id: 105991,
                    clip: 45,
                    reserve: 270,
                    dual_active: false,
                },
                EquippedSlotRuntime {
                    weapon_id: 201001,
                    clip: 12,
                    reserve: 60,
                    dual_active: false,
                },
                EquippedSlotRuntime {
                    weapon_id: 301001,
                    clip: 0,
                    reserve: 0,
                    dual_active: false,
                },
                EquippedSlotRuntime {
                    weapon_id: 401001,
                    clip: 1,
                    reserve: 0,
                    dual_active: false,
                },
                EquippedSlotRuntime {
                    weapon_id: 501001,
                    clip: 1,
                    reserve: 0,
                    dual_active: false,
                },
            ],
            fire_cooldown: 0.0,
            reload_timer: 0.0,
            equip_timer: 0.0,
            scope_level: 0,
            scope_sway_t: 0.0,
            optic_kick: 0.0,
            spread: 0.0,
            hp: 100,
            armor: 100,
            alive: true,
            respawn_timer: 0.0,
            invuln_until: 0.0,
            streak_kills: 0,
            streak_window_left: 0.0,
            last_net_sync_time: 0.0,
            step_dist_acc: 0.0,
            step_idx: 0,
            hitmarker_timer: 0.0,
            hitmarker_headshot: false,
            hitmarker_armor: false,
            damage_dir_timer: 0.0,
            damage_dir_angle: 0.0,
            flash_blind_alpha: 0.0,
            viewmodel_recoil_z: 0.0,
            viewmodel_bob_t: 0.0,
            pickup_scan_timer: 0.0,
            pending_throw: None,
            rng_state: 0x517C_C1B7_2722_0A95,
        }
    }
}

impl PlayerCombatState {
    pub fn next_rand_f32(&mut self) -> f32 {
        let mut x = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        self.rng_state = x;
        ((x >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub fn eye_pos(&self) -> Vec3 {
        let eye_h = if self.kcc.crouching { 1.05 } else { 1.56 };
        self.kcc.feet + Vec3::Y * eye_h
    }

    pub fn active_weapon_id(&self) -> u32 {
        self.slots[self.active_slot.min(4)].weapon_id
    }

    pub fn current_fov(&self, base_fov: f32, db: &WeaponDbRes) -> f32 {
        if self.scope_level == 0 {
            return base_fov;
        }
        let wid = self.active_weapon_id();
        let spec = db.get_or_default(wid, self.active_slot);
        if self.scope_level == 2 && spec.fov_on_scope2 > 3.0 {
            spec.fov_on_scope2
        } else if spec.fov_on_scope > 5.0 {
            spec.fov_on_scope
        } else {
            (base_fov * 0.72).max(28.0)
        }
    }
}

// ---------------------------------------------------------------------------
// Match Enter / Exit + Pre-Warmed O(1) Viewmodel Pool Setup
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
#[derive(bevy::ecs::system::SystemParam)]
pub struct EnterCombatInputs<'w> {
    time: Res<'w, Time>,
    account: Res<'w, AccountState>,
    room: Res<'w, RoomState>,
    map_state: Res<'w, MapRuntimeState>,
    weapon_db: Res<'w, WeaponDbRes>,
    boot: Res<'w, ClientBootConfig>,
    asset_server: Res<'w, AssetServer>,
    gfx: Res<'w, GraphicsRuntimeState>,
    ext_handles: Option<Res<'w, GlacierNeonMaterialHandles>>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct EnterCombatState<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    combat: ResMut<'w, PlayerCombatState>,
    pool: ResMut<'w, ViewmodelPool>,
    banners: ResMut<'w, KillBannerFeedState>,
    hud: ResMut<'w, MatchHudState>,
    pending_hits: ResMut<'w, PendingBotHits>,
}

pub fn enter_match_combat(
    mut commands: Commands,
    inputs: EnterCombatInputs<'_>,
    state: EnterCombatState<'_>,
    cam_q: Query<Entity, With<MatchPlayerCamera>>,
) {
    let EnterCombatInputs {
        time,
        account,
        room,
        map_state,
        weapon_db,
        boot,
        asset_server,
        gfx,
        ext_handles,
    } = inputs;
    let EnterCombatState {
        mut meshes,
        mut materials,
        mut combat,
        mut pool,
        mut banners,
        mut hud,
        mut pending_hits,
    } = state;
    let (spawn_pos, spawn_yaw) = map_state.pick_spawn(room.local_team, room.local_slot as usize);

    *combat = PlayerCombatState::default();
    combat.kcc.reset_at(spawn_pos);
    combat.yaw = spawn_yaw;
    combat.invuln_until = time.elapsed_secs_f64() + 3.0;

    let equipped = [
        account.equipped_primary,
        account.equipped_secondary,
        account.equipped_melee,
        account.equipped_grenade,
        account.equipped_special,
    ];
    for (idx, wid) in equipped.iter().enumerate() {
        let id = if *wid != 0 {
            *wid
        } else {
            combat.slots[idx].weapon_id
        };
        let spec = weapon_db.get_or_default(id, idx);
        combat.slots[idx] = EquippedSlotRuntime {
            weapon_id: spec.id,
            clip: spec.clip_size,
            reserve: spec.reserve_max,
            dual_active: spec.is_dual,
        };
    }

    *banners = KillBannerFeedState::default();
    pending_hits.events.clear();
    hud.kills = 0;
    hud.deaths = 0;
    hud.assists = 0;
    hud.headshots = 0;
    hud.red_score = 0;
    hud.blue_score = 0;
    hud.round_number = 1;
    hud.time_left_sec = if room.round_time_secs > 10.0 {
        room.round_time_secs
    } else if room.is_bomb_mission {
        180.0
    } else {
        600.0
    };
    hud.bomb_planted = false;
    hud.bomb_fuse_sec = 42.0;
    hud.match_ended = false;
    hud.pause_menu_open = false;
    hud.scoreboard_open = false;
    hud.respawn_menu_open = false;
    hud.vote_kick_open = false;

    pool.entities.clear();
    pool.active_entity = None;
    pool.muzzle_flash_entity = None;

    let cam_ent = match cam_q.get_single() {
        Ok(e) => e,
        Err(_) => commands
            .spawn((
                crate::engine::map_loader::MatchWorldEntity,
                MatchPlayerCamera,
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: gfx.fov_deg.clamp(45.0, 90.0).to_radians(),
                    near: 0.02,
                    far: gfx.cam_far.max(250.0),
                    ..default()
                }),
                Transform::from_translation(spawn_pos + Vec3::Y * 1.62),
                bevy::render::camera::Exposure::default(),
                bevy::core_pipeline::tonemapping::Tonemapping::ReinhardLuminance,
            ))
            .id(),
    };
    {
        // Pre-warm viewmodels for all 5 equipped slots + any Dual partner so Q-Q & B toggle Visibility in O(1)
        for slot_idx in 0..5 {
            let wid = combat.slots[slot_idx].weapon_id;
            let spec = weapon_db.get_or_default(wid, slot_idx);
            let visible = slot_idx == combat.active_slot;
            let ent = spawn_viewmodel_slot(
                &mut commands,
                cam_ent,
                slot_idx,
                &spec,
                visible,
                &boot,
                &asset_server,
                ext_handles.as_deref(),
                &mut meshes,
                &mut materials,
            );
            pool.entities.insert((slot_idx, spec.id), ent);
            if visible {
                pool.active_entity = Some(ent);
            }
            if let Some(dual_id) = spec.dual_partner_id {
                let dual_spec = weapon_db.get_or_default(dual_id, slot_idx);
                let dual_ent = spawn_viewmodel_slot(
                    &mut commands,
                    cam_ent,
                    slot_idx,
                    &dual_spec,
                    false,
                    &boot,
                    &asset_server,
                    ext_handles.as_deref(),
                    &mut meshes,
                    &mut materials,
                );
                pool.entities.insert((slot_idx, dual_spec.id), dual_ent);
            }
        }

        // Pre-warm single muzzle flash mesh (with optional PointLight disabled on Lite preset)
        let flash_mat = materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.85, 0.35, 0.9),
            emissive: LinearRgba::rgb(2.4, 1.4, 0.35),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            ..default()
        });
        let flash_mesh = meshes.add(Sphere::new(0.055));
        let mut flash_cmd = commands.spawn((
            CombatWorldEntity,
            ViewmodelMuzzleFlash {
                timer: 0.0,
                has_light: gfx.quality != GraphicsQuality::Lite,
            },
            Mesh3d(flash_mesh),
            MeshMaterial3d(flash_mat),
            Transform::from_xyz(0.18, -0.14, -0.58).with_scale(Vec3::new(1.0, 1.0, 1.8)),
            Visibility::Hidden,
        ));
        if gfx.quality != GraphicsQuality::Lite {
            flash_cmd.with_child((
                PointLight {
                    color: Color::srgb(1.0, 0.78, 0.35),
                    intensity: 45_000.0,
                    range: 7.5,
                    shadows_enabled: false,
                    ..default()
                },
                Transform::default(),
            ));
        }
        let flash_ent = flash_cmd.id();
        commands.entity(cam_ent).add_child(flash_ent);
        pool.muzzle_flash_entity = Some(flash_ent);
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_viewmodel_slot(
    commands: &mut Commands,
    cam_ent: Entity,
    slot_idx: usize,
    spec: &WeaponSpec,
    visible: bool,
    boot: &ClientBootConfig,
    asset_server: &AssetServer,
    ext_handles: Option<&GlacierNeonMaterialHandles>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Entity {
    let vis = if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let root_tf = if spec.is_melee() {
        Transform::from_xyz(0.14, -0.15, -0.30)
    } else if spec.is_throwable() || spec.category == WeaponCategory::Special {
        Transform::from_xyz(0.13, -0.15, -0.29)
    } else if spec.is_dual {
        Transform::from_xyz(0.0, -0.14, -0.34)
    } else {
        Transform::from_xyz(0.145, -0.125, -0.32)
    };

    let has_assets = boot.asset_base.is_some() || cfg!(target_arch = "wasm32");
    let glb_path = boot.resolve_bevy_asset_path(&format!("weapons/models/{}.glb#Scene0", spec.model_slug));
    let scene_h: Handle<Scene> = asset_server.load(glb_path.clone());

    let parent_ent = commands
        .spawn((
            CombatWorldEntity,
            ViewmodelSlotEntity {
                slot: slot_idx,
                weapon_id: spec.id,
            },
            root_tf,
            vis,
        ))
        .with_children(|parent| {
            if has_assets {
                // Real 1PV `.glb` Scene (full-scale tactical orientation + dedicated fill light)
                let aim_rot = Quat::from_euler(EulerRot::YXZ, std::f32::consts::PI + 0.04, 0.02, 0.0);
                parent.spawn((
                    SceneRoot(scene_h.clone()),
                    Transform::from_rotation(aim_rot).with_scale(Vec3::splat(0.90)),
                ));
                if spec.is_dual {
                    parent.spawn((
                        SceneRoot(scene_h),
                        Transform::from_xyz(-0.30, 0.0, 0.0)
                            .with_rotation(aim_rot)
                            .with_scale(Vec3::splat(0.90)),
                    ));
                }
                parent.spawn((
                    PointLight {
                        color: Color::srgb(0.95, 0.98, 1.0),
                        intensity: 1800.0,
                        range: 2.5,
                        shadows_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.05, 0.18, 0.22),
                ));
            } else {
                let (body_mesh, body_scale) = if spec.is_melee() {
                    (meshes.add(Cuboid::new(0.03, 0.04, 0.24)), Vec3::ONE)
                } else if spec.is_throwable() || spec.category == WeaponCategory::Special {
                    (meshes.add(Sphere::new(0.05)), Vec3::new(0.85, 1.1, 0.85))
                } else if spec.is_sniper() {
                    (meshes.add(Cuboid::new(0.055, 0.08, 0.56)), Vec3::ONE)
                } else {
                    (meshes.add(Cuboid::new(0.055, 0.09, 0.42)), Vec3::ONE)
                };
                match spec.theme {
                    WeaponTheme::Glacier => {
                        if let Some(h) = ext_handles {
                            parent.spawn((
                                Mesh3d(body_mesh.clone()),
                                MeshMaterial3d(h.glacier_body.clone()),
                                Transform::from_scale(body_scale * 0.92),
                            ));
                            parent.spawn((
                                Mesh3d(meshes.add(Cuboid::new(0.02, 0.03, 0.22))),
                                MeshMaterial3d(h.glacier_crystal.clone()),
                                Transform::from_xyz(0.0, 0.048, -0.04),
                            ));
                        }
                    }
                    WeaponTheme::Neon => {
                        if let Some(h) = ext_handles {
                            parent.spawn((
                                Mesh3d(body_mesh.clone()),
                                MeshMaterial3d(h.neon_body.clone()),
                                Transform::from_scale(body_scale * 0.92),
                            ));
                            parent.spawn((
                                Mesh3d(meshes.add(Cuboid::new(0.018, 0.016, 0.28))),
                                MeshMaterial3d(h.neon_circuit.clone()),
                                Transform::from_xyz(0.0, 0.045, -0.02),
                            ));
                        }
                    }
                    WeaponTheme::Standard => {
                        let std_mat = materials.add(StandardMaterial {
                            base_color: Color::srgb(0.18, 0.20, 0.23),
                            metallic: 0.65,
                            perceptual_roughness: 0.35,
                            ..default()
                        });
                        parent.spawn((
                            Mesh3d(body_mesh),
                            MeshMaterial3d(std_mat),
                            Transform::from_scale(body_scale * 0.85),
                        ));
                    }
                }
                if spec.is_dual {
                    let left_mat = materials.add(StandardMaterial {
                        base_color: match spec.theme {
                            WeaponTheme::Glacier => Color::srgb(0.24, 0.72, 0.95),
                            WeaponTheme::Neon => Color::srgb(0.08, 0.92, 1.0),
                            WeaponTheme::Standard => Color::srgb(0.20, 0.22, 0.26),
                        },
                        metallic: 0.7,
                        perceptual_roughness: 0.28,
                        ..default()
                    });
                    parent.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.05, 0.08, 0.32))),
                        MeshMaterial3d(left_mat),
                        Transform::from_xyz(-0.32, 0.0, 0.0),
                    ));
                }
            }
        })
        .id();

    commands.entity(cam_ent).add_child(parent_ent);
    parent_ent
}

/// Ensures newly chosen weapon ID from Respawn Weapon Switcher (`T`) is pooled in `O(1)`.
#[allow(clippy::too_many_arguments)]
pub fn ensure_slot_weapon_pooled(
    commands: &mut Commands,
    cam_ent: Entity,
    slot_idx: usize,
    spec: &WeaponSpec,
    pool: &mut ViewmodelPool,
    boot: &ClientBootConfig,
    asset_server: &AssetServer,
    ext_handles: Option<&GlacierNeonMaterialHandles>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    if !pool.entities.contains_key(&(slot_idx, spec.id)) {
        let ent = spawn_viewmodel_slot(
            commands,
            cam_ent,
            slot_idx,
            spec,
            false,
            boot,
            asset_server,
            ext_handles,
            meshes,
            materials,
        );
        pool.entities.insert((slot_idx, spec.id), ent);
    }
}

pub fn exit_match_combat(
    mut commands: Commands,
    mut pool: ResMut<ViewmodelPool>,
    world_ents: Query<Entity, With<CombatWorldEntity>>,
) {
    for ent in world_ents.iter() {
        commands.entity(ent).despawn_recursive();
    }
    pool.entities.clear();
    pool.active_entity = None;
    pool.muzzle_flash_entity = None;
}

// ---------------------------------------------------------------------------
// 30 Hz Local Movement, KCC Physics, Look / Gyro / Touch, Footsteps
// ---------------------------------------------------------------------------

#[derive(bevy::ecs::system::SystemParam)]
pub struct MoveLookInputs<'w> {
    time: Res<'w, Time>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    bridge: Res<'w, BridgeFrameInput>,
    touch: Res<'w, TouchCombatInput>,
    mov_cfg: Res<'w, MovementConfig>,
    hud_settings: Res<'w, GraphicsHudSettings>,
    hud_state: Res<'w, MatchHudState>,
    layout: Res<'w, crate::config::MobileHudLayout>,
    weapon_db: Res<'w, WeaponDbRes>,
    coll_world: Res<'w, MapCollisionWorld>,
    room: Res<'w, RoomState>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct MoveLookState<'w> {
    audio_bank: ResMut<'w, MatchAudioBank>,
    asset_server: Res<'w, AssetServer>,
    boot: Res<'w, ClientBootConfig>,
    combat: ResMut<'w, PlayerCombatState>,
    map_state: ResMut<'w, MapRuntimeState>,
}

#[allow(clippy::too_many_arguments)]
pub fn handle_local_movement_and_look(
    mut commands: Commands,
    mut mouse_ev: EventReader<bevy::input::mouse::MouseMotion>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    inputs: MoveLookInputs<'_>,
    state: MoveLookState<'_>,
    mut cam_q: Query<&mut Transform, With<MatchPlayerCamera>>,
) {
    let MoveLookInputs {
        time,
        keys,
        bridge,
        touch,
        mov_cfg,
        hud_settings,
        hud_state,
        layout,
        weapon_db,
        coll_world,
        room,
    } = inputs;
    let MoveLookState {
        mut audio_bank,
        asset_server,
        boot,
        mut combat,
        mut map_state,
    } = state;
    let dt = time.delta_secs().min(0.05);

    if map_state.spawns_from_json && map_state.collision_baked && !map_state.player_snapped_to_map {
        let (spawn_pos, spawn_yaw) = map_state.pick_spawn(room.local_team, room.local_slot as usize);
        combat.kcc.reset_at(spawn_pos + Vec3::Y * 0.05);
        combat.yaw = spawn_yaw;
        combat.pitch = 0.0;
        map_state.player_snapped_to_map = true;
    }

    // Cursor lock management (Pause / Scoreboard / Respawn / VoteKick release mouse)
    let menu_blocking = hud_state.pause_menu_open
        || hud_state.respawn_menu_open
        || hud_state.vote_kick_open
        || hud_state.match_ended;

    if let Ok(mut win) = windows.get_single_mut() {
        if menu_blocking {
            win.cursor_options.grab_mode = bevy::window::CursorGrabMode::None;
            win.cursor_options.visible = true;
        }
    }

    if !combat.alive {
        combat.respawn_timer -= dt;
        if combat.respawn_timer <= 0.0 && !room.is_bomb_mission {
            let (spawn_pos, spawn_yaw) =
                map_state.pick_spawn(room.local_team, room.local_slot as usize);
            combat.kcc.reset_at(spawn_pos);
            combat.yaw = spawn_yaw;
            combat.pitch = 0.0;
            combat.hp = 100;
            combat.armor = 100;
            combat.alive = true;
            combat.invuln_until = time.elapsed_secs_f64() + 3.0;
            combat.scope_level = 0;
        }
        return;
    }

    if menu_blocking {
        mouse_ev.clear();
        return;
    }

    // Look delta: mouse + Android touch drag + calibrated gyro
    let mut raw_dx = 0.0_f32;
    let mut raw_dy = 0.0_f32;
    for ev in mouse_ev.read() {
        raw_dx += ev.delta.x;
        raw_dy += ev.delta.y;
    }
    raw_dx += bridge.mouse_dx;
    raw_dy += bridge.mouse_dy;

    let sens_base = if combat.scope_level > 0 {
        hud_settings.aim_sensitivity.max(0.05) * 0.45
    } else {
        hud_settings.mouse_sensitivity.max(0.05)
    };
    let (gyro_dx, gyro_dy) = bridge.calibrated_gyro(&layout, combat.scope_level > 0);
    let invert = if hud_settings.invert_mouse_y { -1.0 } else { 1.0 };

    combat.yaw -= (raw_dx * 0.0022 * sens_base) + gyro_dx;
    combat.pitch = (combat.pitch - ((raw_dy * 0.0022 * sens_base) + gyro_dy) * invert)
        .clamp(-1.42, 1.42);

    // Recoil spring recovery
    let rec_decay = (10.0 * dt).min(1.0);
    combat.recoil_pitch = combat.recoil_pitch.lerp(0.0, rec_decay);
    combat.recoil_yaw = combat.recoil_yaw.lerp(0.0, rec_decay);

    // Movement input (WASD + Touch virtual stick)
    let mut fwd = 0.0_f32;
    let mut right = 0.0_f32;
    if keys.pressed(KeyCode::KeyW) {
        fwd += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) {
        fwd -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) {
        right += 1.0;
    }
    if keys.pressed(KeyCode::KeyA) {
        right -= 1.0;
    }

    fwd += touch.move_axis.y;
    right += touch.move_axis.x;

    let forward_xz = Vec2::new(-combat.yaw.sin(), -combat.yaw.cos());
    let right_xz = Vec2::new(combat.yaw.cos(), -combat.yaw.sin());
    let wish = (forward_xz * fwd + right_xz * right).clamp_length_max(1.0);

    let active_spec = weapon_db.get_or_default(combat.active_weapon_id(), combat.active_slot);
    let mut want_crouch = keys.pressed(KeyCode::ControlLeft)
        || keys.pressed(KeyCode::KeyC)
        || touch.crouch_toggled;
    if layout.stand_on_move && wish.length() > 0.75 && touch.crouch_toggled {
        want_crouch = false;
    }
    let want_walk = keys.pressed(KeyCode::ShiftLeft)
        || (!layout.auto_sprint && touch.move_axis.length() > 0.01 && touch.move_axis.length() < layout.walk_threshold);
    let want_jump = keys.just_pressed(KeyCode::Space) || touch.jump_just_pressed;

    let base_speed = if want_crouch {
        mov_cfg.crouch_speed
    } else if want_walk {
        mov_cfg.walk_speed
    } else {
        mov_cfg.run_speed
    };
    let max_speed = base_speed * active_spec.speed_mult.clamp(0.75, 1.12);

    let prev_feet = combat.kcc.feet;
    let _step_res = kcc_step(
        &mut combat.kcc,
        &coll_world,
        &mov_cfg,
        wish,
        max_speed,
        want_jump,
        want_crouch,
        dt,
    );

    let moved_xz = Vec2::new(
        combat.kcc.feet.x - prev_feet.x,
        combat.kcc.feet.z - prev_feet.z,
    )
    .length();

    // Footstep SFX (only when running & grounded, suppressed while Shift-walking/crouching)
    if combat.kcc.grounded && !want_walk && !combat.kcc.crouching && moved_xz > 0.001 {
        combat.step_dist_acc += moved_xz;
        combat.viewmodel_bob_t += dt * 11.0;
        if combat.step_dist_acc >= 2.05 {
            combat.step_dist_acc = 0.0;
            combat.step_idx = combat.step_idx.wrapping_add(1);
            let eye = combat.eye_pos();
            play_footstep_sfx(
                &mut commands,
                &asset_server,
                &boot,
                &mut audio_bank,
                combat.step_idx,
                combat.kcc.feet,
                eye,
                true,
            );
        }
    }

    // Sniper breathing sway + optic kick decay
    combat.scope_sway_t += dt;
    combat.optic_kick = (combat.optic_kick - dt * 5.0).max(0.0);
    let (sway_yaw, sway_pitch) = if combat.scope_level > 0 && active_spec.is_sniper() {
        let amp = if combat.kcc.crouching { 0.0012 } else { 0.0024 };
        (
            (combat.scope_sway_t * 1.15).sin() * amp,
            (combat.scope_sway_t * 1.75).cos() * amp,
        )
    } else {
        (0.0, 0.0)
    };

    if let Ok(mut cam_tf) = cam_q.get_single_mut() {
        cam_tf.translation = combat.eye_pos();
        cam_tf.rotation = Quat::from_euler(
            EulerRot::YXZ,
            combat.yaw + combat.recoil_yaw + sway_yaw,
            (combat.pitch + combat.recoil_pitch + sway_pitch + combat.optic_kick).clamp(-1.45, 1.45),
            0.0,
        );
    }
}

// ---------------------------------------------------------------------------
// Weapons: Quick-Change O(1), Dual B, Scope, Shotgun 9-pellet, Melee, Drops
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
#[derive(bevy::ecs::system::SystemParam)]
pub struct WeaponActionInputs<'w> {
    time: Res<'w, Time>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    mouse_btn: Res<'w, ButtonInput<MouseButton>>,
    bridge: Res<'w, BridgeFrameInput>,
    touch: Res<'w, TouchCombatInput>,
    account: Res<'w, AccountState>,
    room: Res<'w, RoomState>,
    hud_state: Res<'w, MatchHudState>,
    gfx: Res<'w, GraphicsRuntimeState>,
    weapon_db: Res<'w, WeaponDbRes>,
    hitboxes: Res<'w, SplitHitboxWorld>,
    ext_handles: Option<Res<'w, GlacierNeonMaterialHandles>>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct WeaponActionState<'w> {
    coll_world: ResMut<'w, MapCollisionWorld>,
    audio_bank: ResMut<'w, MatchAudioBank>,
    asset_server: Res<'w, AssetServer>,
    boot: Res<'w, ClientBootConfig>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    combat: ResMut<'w, PlayerCombatState>,
    pool: ResMut<'w, ViewmodelPool>,
    banners: ResMut<'w, KillBannerFeedState>,
    pending_hits: ResMut<'w, PendingBotHits>,
    crosshair_target: ResMut<'w, CrosshairEnemyTarget>,
    net: ResMut<'w, MatchNetClient>,
}

pub fn handle_weapon_actions_and_firing(
    mut commands: Commands,
    mut wheel_ev: EventReader<bevy::input::mouse::MouseWheel>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    inputs: WeaponActionInputs<'_>,
    state: WeaponActionState<'_>,
    mut props_q: Query<(&mut BreakablePropEntity, &mut Visibility)>,
    cam_q: Query<(Entity, &Transform), With<MatchPlayerCamera>>,
    mut flash_q: Query<&mut ViewmodelMuzzleFlash>,
    mut drops_q: Query<(Entity, &mut DroppedWeaponEntity, &Transform)>,
) {
    let WeaponActionInputs {
        time,
        keys,
        mouse_btn,
        bridge,
        touch,
        account,
        room,
        hud_state,
        gfx,
        weapon_db,
        hitboxes,
        ext_handles,
    } = inputs;
    let WeaponActionState {
        mut coll_world,
        mut audio_bank,
        asset_server,
        boot,
        mut meshes,
        mut materials,
        mut combat,
        mut pool,
        mut banners,
        mut pending_hits,
        mut crosshair_target,
        mut net,
    } = state;
    let dt = time.delta_secs().min(0.05);
    let now = time.elapsed_secs_f64();

    // Update active timers
    combat.fire_cooldown = (combat.fire_cooldown - dt).max(0.0);
    combat.equip_timer = (combat.equip_timer - dt).max(0.0);
    combat.hitmarker_timer = (combat.hitmarker_timer - dt).max(0.0);
    combat.damage_dir_timer = (combat.damage_dir_timer - dt).max(0.0);
    combat.flash_blind_alpha = (combat.flash_blind_alpha - dt * 0.45).max(0.0);
    combat.viewmodel_recoil_z = (combat.viewmodel_recoil_z - dt * 0.35).max(0.0);
    if combat.streak_window_left > 0.0 {
        combat.streak_window_left -= dt;
        if combat.streak_window_left <= 0.0 {
            combat.streak_kills = 0;
        }
    }

    // Grab mouse pointer on left click inside match when no overlay menu is open
    let menu_blocking = hud_state.pause_menu_open
        || hud_state.respawn_menu_open
        || hud_state.vote_kick_open
        || hud_state.match_ended;

    if !menu_blocking && mouse_btn.just_pressed(MouseButton::Left) {
        if let Ok(mut win) = windows.get_single_mut() {
            win.cursor_options.grab_mode = bevy::window::CursorGrabMode::Locked;
            win.cursor_options.visible = false;
        }
    }

    if !combat.alive || menu_blocking {
        wheel_ev.clear();
        return;
    }

    let Ok((cam_ent, cam_tf)) = cam_q.get_single() else {
        return;
    };
    let cam_origin = cam_tf.translation;
    let cam_forward = cam_tf.forward().as_vec3();

    // Crosshair Enemy Target scan (distance-gated enemy NameTag reveal)
    let enemy_aim = hitboxes
        .raycast_enemies(cam_origin, cam_forward, 80.0, room.local_team, false)
        .into_iter()
        .find(|h| {
            coll_world
                .raycast(cam_origin, cam_forward, h.distance)
                .is_none()
        });
    crosshair_target.slot = enemy_aim.map(|h| h.actor_slot);

    // Reload completion
    if combat.reload_timer > 0.0 {
        combat.reload_timer -= dt;
        if combat.reload_timer <= 0.0 {
            combat.reload_timer = 0.0;
            let active_slot = combat.active_slot.min(4);
            let spec = weapon_db.get_or_default(combat.slots[active_slot].weapon_id, active_slot);
            let slot_rt = &mut combat.slots[active_slot];
            let needed = spec.clip_size.saturating_sub(slot_rt.clip);
            let take = needed.min(slot_rt.reserve);
            slot_rt.clip += take;
            slot_rt.reserve -= take;
        }
    }

    // Slot Switching (1-5, Q Quick-Change, MouseWheel)
    let mut requested_slot: Option<usize> = None;
    if keys.just_pressed(KeyCode::Digit1) {
        requested_slot = Some(0);
    } else if keys.just_pressed(KeyCode::Digit2) {
        requested_slot = Some(1);
    } else if keys.just_pressed(KeyCode::Digit3) {
        requested_slot = Some(2);
    } else if keys.just_pressed(KeyCode::Digit4) {
        requested_slot = Some(3);
    } else if keys.just_pressed(KeyCode::Digit5) {
        requested_slot = Some(4);
    } else if keys.just_pressed(KeyCode::KeyQ) || touch.quick_switch_just_pressed {
        requested_slot = Some(combat.prev_slot.min(4));
    }

    let mut wheel_steps: i32 = bridge.wheel_steps;
    for w in wheel_ev.read() {
        if w.y > 0.1 {
            wheel_steps += 1;
        } else if w.y < -0.1 {
            wheel_steps -= 1;
        }
    }
    if wheel_steps != 0 && requested_slot.is_none() {
        let next = ((combat.active_slot as i32 - wheel_steps).rem_euclid(5)) as usize;
        requested_slot = Some(next);
    }

    if let Some(target_slot) = requested_slot {
        if target_slot != combat.active_slot {
            combat.prev_slot = combat.active_slot;
            combat.active_slot = target_slot;
            combat.reload_timer = 0.0;
            combat.scope_level = 0;
            let quick_mul = if account.quick_change_weapon { 0.55 } else { 1.0 };
            combat.equip_timer = 0.34 * quick_mul;
            let wid = combat.active_weapon_id();
            let spec = weapon_db.get_or_default(wid, target_slot);
            spawn_switch_ring_burst(
                &mut commands,
                &mut meshes,
                &mut materials,
                cam_ent,
                spec.theme,
            );
            play_sound_2d(
                &mut commands,
                &asset_server,
                &boot,
                &mut audio_bank,
                "sfx/ui/UI_Equip",
                0.55,
            );
        }
    }

    // Dual Mode Toggle (`B` key for T77 Glacier / Kriss S.V / OA-93)
    if keys.just_pressed(KeyCode::KeyB) {
        let s_idx = combat.active_slot.min(4);
        let wid = combat.slots[s_idx].weapon_id;
        let spec = weapon_db.get_or_default(wid, s_idx);
        if let Some(partner_id) = spec.dual_partner_id {
            let partner_spec = weapon_db.get_or_default(partner_id, s_idx);
            ensure_slot_weapon_pooled(
                &mut commands,
                cam_ent,
                s_idx,
                &partner_spec,
                &mut pool,
                &boot,
                &asset_server,
                ext_handles.as_deref(),
                &mut meshes,
                &mut materials,
            );
            combat.slots[s_idx].weapon_id = partner_spec.id;
            combat.slots[s_idx].dual_active = partner_spec.is_dual;
            if combat.slots[s_idx].clip > partner_spec.clip_size {
                combat.slots[s_idx].clip = partner_spec.clip_size;
            }
            combat.scope_level = 0;
            combat.reload_timer = 0.0;
            combat.equip_timer = 0.28;
            spawn_switch_ring_burst(
                &mut commands,
                &mut meshes,
                &mut materials,
                cam_ent,
                partner_spec.theme,
            );
        }
    }

    // Weapon Drop (`G` key or touch drop) for Primary/Secondary slots
    if keys.just_pressed(KeyCode::KeyG) || touch.drop_just_pressed {
        let s_idx = combat.active_slot.min(4);
        if s_idx == 0 || s_idx == 1 {
            let wid = combat.slots[s_idx].weapon_id;
            let clip = combat.slots[s_idx].clip;
            let reserve = combat.slots[s_idx].reserve;
            if wid != 0 {
                // Limit DropField to 32 items by despawning oldest if >= 32
                let mut existing: Vec<(Entity, f32)> =
                    drops_q.iter().map(|(e, d, _)| (e, d.age)).collect();
                if existing.len() >= 32 {
                    existing.sort_by(|a, b| b.1.total_cmp(&a.1));
                    if let Some((oldest, _)) = existing.first() {
                        commands.entity(*oldest).despawn_recursive();
                    }
                }
                let drop_pos = cam_origin + cam_forward * 0.7 - Vec3::Y * 0.25;
                let drop_vel = cam_forward * 4.5 + Vec3::Y * 1.6;
                spawn_dropped_weapon(
                    &mut commands,
                    &weapon_db,
                    &boot,
                    &asset_server,
                    &mut meshes,
                    &mut materials,
                    s_idx,
                    wid,
                    clip,
                    reserve,
                    drop_pos,
                    drop_vel,
                );
                // Fallback to knife when dropping held firearm
                combat.slots[s_idx] = EquippedSlotRuntime {
                    weapon_id: 0,
                    clip: 0,
                    reserve: 0,
                    dual_active: false,
                };
                combat.prev_slot = s_idx;
                combat.active_slot = 2;
                combat.scope_level = 0;
            }
        }
    }

    // Pickup Dropped Weapon scan (`0.25s` cadence within `1.0m`)
    combat.pickup_scan_timer += dt;
    if combat.pickup_scan_timer >= 0.25 {
        combat.pickup_scan_timer = 0.0;
        let player_center = combat.kcc.feet + Vec3::Y * 0.9;
        for (drop_ent, mut drop, drop_tf) in drops_q.iter_mut() {
            if drop.age < 0.6 {
                continue;
            }
            if drop_tf.translation.distance(player_center) <= 1.0 {
                let s_idx = drop.slot_idx.min(1);
                if combat.slots[s_idx].weapon_id == 0 {
                    let spec = weapon_db.get_or_default(drop.weapon_id, s_idx);
                    ensure_slot_weapon_pooled(
                        &mut commands,
                        cam_ent,
                        s_idx,
                        &spec,
                        &mut pool,
                        &boot,
                        &asset_server,
                        ext_handles.as_deref(),
                        &mut meshes,
                        &mut materials,
                    );
                    combat.slots[s_idx] = EquippedSlotRuntime {
                        weapon_id: drop.weapon_id,
                        clip: drop.clip,
                        reserve: drop.reserve,
                        dual_active: spec.is_dual,
                    };
                    combat.active_slot = s_idx;
                    drop.age = 999.0;
                    commands.entity(drop_ent).despawn_recursive();
                    break;
                }
            }
        }
    }

    let s_idx = combat.active_slot.min(4);
    let active_id = combat.slots[s_idx].weapon_id;
    let active_spec = weapon_db.get_or_default(active_id, s_idx);

    // Spread recovery
    let move_speed_xz = Vec2::new(combat.kcc.vel.x, combat.kcc.vel.z).length();
    let target_base_spread = if !combat.kcc.grounded {
        active_spec.spread_air
    } else if move_speed_xz > 1.0 {
        active_spec.spread_move
    } else if combat.kcc.crouching {
        active_spec.spread_base * 0.7
    } else {
        active_spec.spread_base
    };
    combat.spread = combat
        .spread
        .lerp(target_base_spread, (active_spec.spread_decay * 25.0 * dt).clamp(0.0, 1.0));

    // Reload trigger (`R`)
    if (keys.just_pressed(KeyCode::KeyR) || touch.reload_just_pressed)
        && combat.reload_timer <= 0.0
        && !active_spec.is_melee()
        && !active_spec.is_throwable()
        && active_spec.category != WeaponCategory::Special
    {
        let slot_rt = &combat.slots[s_idx];
        if slot_rt.clip < active_spec.clip_size && slot_rt.reserve > 0 {
            let reload_mul = if account.quick_change_reload { 0.65 } else { 1.0 };
            combat.reload_timer = active_spec.reload_duration * reload_mul;
            combat.scope_level = 0;
            play_sound_2d(
                &mut commands,
                &asset_server,
                &boot,
                &mut audio_bank,
                "weapons/sfx/Common/Reload",
                0.65,
            );
        }
    }

    // Scope / Secondary Attack (RMB)
    let rmb_just = mouse_btn.just_pressed(MouseButton::Right)
        || bridge.aim_just_pressed
        || touch.aim_just_pressed;
    let mut melee_heavy = false;
    if rmb_just {
        if active_spec.is_melee() {
            melee_heavy = true;
        } else if active_spec.has_scope && combat.reload_timer <= 0.0 {
            let max_levels = if active_spec.fov_on_scope2 > 3.0 { 2 } else { 1 };
            combat.scope_level = (combat.scope_level + 1) % (max_levels + 1);
            play_sound_2d(
                &mut commands,
                &asset_server,
                &boot,
                &mut audio_bank,
                "sfx/ui/UI_Click",
                0.35,
            );
        }
    }

    // Fire Trigger (LMB / Touch Fire / Bridge Fire)
    let lmb_pressed = mouse_btn.pressed(MouseButton::Left) || touch.fire_held || bridge.fire_down;
    let lmb_just = mouse_btn.just_pressed(MouseButton::Left)
        || touch.fire_just_pressed
        || bridge.fire_just_pressed;

    let want_fire = if melee_heavy {
        true
    } else if active_spec.is_auto {
        lmb_pressed
    } else {
        lmb_just
    };

    if want_fire && combat.fire_cooldown <= 0.0 && combat.equip_timer <= 0.0 && combat.reload_timer <= 0.0
    {
        if active_spec.is_throwable() || active_spec.category == WeaponCategory::Special {
            if combat.slots[s_idx].clip > 0 {
                combat.slots[s_idx].clip -= 1;
                combat.fire_cooldown = active_spec.fire_delay;
                combat.pending_throw = Some(PendingThrowAction {
                    weapon_id: active_spec.id,
                    slot_idx: s_idx,
                    origin: cam_origin + cam_forward * 0.45,
                    dir: (cam_forward + Vec3::Y * 0.16).normalize_or_zero(),
                });
                play_sound_2d(
                    &mut commands,
                    &asset_server,
                    &boot,
                    &mut audio_bank,
                    "weapons/sfx/Common/Throw",
                    0.7,
                );
            }
        } else if active_spec.is_melee() {
            combat.fire_cooldown = if melee_heavy {
                active_spec.fire_delay * 1.45
            } else {
                active_spec.fire_delay
            };
            combat.viewmodel_recoil_z = 0.09;
            play_weapon_fire_sfx(
                &mut commands,
                &asset_server,
                &boot,
                &mut audio_bank,
                "KNIFE",
                &active_spec.sfx_hint,
                false,
                cam_origin,
                None,
            );

            let reach = if melee_heavy { 2.55 } else { 2.15 };
            let melee_dmg = if melee_heavy {
                active_spec.damage * 1.55
            } else {
                active_spec.damage
            };

            let wall_dist = coll_world
                .raycast(cam_origin, cam_forward, reach)
                .map(|w| w.distance)
                .unwrap_or(reach);

            let enemy_hits = hitboxes.raycast_enemies(
                cam_origin,
                cam_forward,
                wall_dist,
                room.local_team,
                false,
            );
            if let Some(hit) = enemy_hits.first() {
                let is_hs = hit.zone.is_head();
                let final_dmg = if is_hs {
                    (melee_dmg * 1.45).round() as i32
                } else {
                    melee_dmg.round() as i32
                };
                combat.hitmarker_timer = 0.16;
                combat.hitmarker_headshot = is_hs;
                combat.hitmarker_armor = false;
                if hit.is_bot {
                    pending_hits.events.push(LocalBotHitEvent {
                        bot_slot: hit.actor_slot,
                        damage: final_dmg,
                        headshot: is_hs,
                        helmet_blocked: false,
                        zone: hit.zone,
                        weapon_id: active_spec.id,
                        weapon_name: active_spec.name.clone(),
                        hit_point: hit.point,
                        shot_dir: cam_forward,
                        piercing: false,
                    });
                } else if !room.room_key.is_empty() {
                    net.queue_player_action(ActionOut {
                        hits: vec![HitInfo {
                            start: cam_origin.to_array(),
                            end: hit.point.to_array(),
                            victim_slot: hit.actor_slot,
                            damage: final_dmg.max(0) as u32,
                            part: hit.zone as u32,
                            object_type: 1,
                            weapon_id: active_spec.id,
                        }],
                        ..default()
                    });
                }
            } else if let Some(w) = coll_world.raycast(cam_origin, cam_forward, reach) {
                if let Some(prop_idx) = w.prop_index {
                    let _ = damage_breakable_prop(prop_idx, melee_dmg, &mut coll_world, &mut props_q);
                }
            }
        } else if combat.slots[s_idx].clip > 0 {
            combat.slots[s_idx].clip -= 1;
            combat.fire_cooldown = active_spec.fire_delay;
            combat.viewmodel_recoil_z = if active_spec.is_sniper() { 0.085 } else { 0.038 };

            if active_spec.is_sniper() && combat.scope_level > 0 {
                combat.optic_kick = 0.048;
                combat.scope_level = 0; // Authentic PB sniper bolt un-scope after shot
            }

            // Trigger single muzzle flash
            if let Some(f_ent) = pool.muzzle_flash_entity {
                if let Ok(mut f) = flash_q.get_mut(f_ent) {
                    f.timer = 0.045;
                }
            }

            // Single weapon fire audio call (also batched for 8-12 shotgun pellets!)
            play_weapon_fire_sfx(
                &mut commands,
                &asset_server,
                &boot,
                &mut audio_bank,
                &active_spec.family,
                &active_spec.sfx_hint,
                active_spec.is_silenced,
                cam_origin,
                None,
            );

            let pellet_count = if active_spec.is_shotgun() {
                active_spec.pellets.clamp(8, 12)
            } else {
                1
            };

            let cam_right = cam_tf.right().as_vec3();
            let cam_up = cam_tf.up().as_vec3();

            // Shared tracer/decal material handles to avoid per-pellet asset spam
            let tracer_color = match active_spec.theme {
                WeaponTheme::Glacier => LinearRgba::rgb(0.4, 1.4, 2.2),
                WeaponTheme::Neon => LinearRgba::rgb(0.2, 1.5, 2.1),
                WeaponTheme::Standard => LinearRgba::rgb(1.6, 1.25, 0.5),
            };
            let tracer_mat = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                emissive: tracer_color,
                unlit: true,
                ..default()
            });
            let decal_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(0.08, 0.08, 0.09),
                perceptual_roughness: 0.95,
                ..default()
            });
            let tracer_mesh = meshes.add(Cuboid::new(0.012, 0.012, 1.0));
            let decal_mesh = meshes.add(Cuboid::new(0.075, 0.075, 0.015));

            let mut batched_hit_damage: HashMap<u16, (i32, bool, bool, HitZone, Vec3, bool)> =
                HashMap::new();
            let mut batched_prop_damage: HashMap<usize, f32> = HashMap::new();

            for _p in 0..pellet_count {
                let rx = (combat.next_rand_f32() - 0.5) * 2.0;
                let ry = (combat.next_rand_f32() - 0.5) * 2.0;
                let spread_ang = combat.spread * if combat.scope_level > 0 { 0.2 } else { 1.0 };
                let dir = (cam_forward + cam_right * (rx * spread_ang) + cam_up * (ry * spread_ang))
                    .normalize_or_zero();

                let roll = (combat.next_rand_f32() * 100.0) as i32;
                let wall_res = raycast_wall_penetration(
                    &coll_world,
                    cam_origin,
                    dir,
                    active_spec.range_meters,
                    active_spec.helmet_penetrate,
                    active_spec.bullet_weight,
                    active_spec.is_shotgun(),
                    roll,
                );

                let enemy_hits = hitboxes.raycast_enemies(
                    cam_origin,
                    dir,
                    wall_res.effective_max_dist,
                    room.local_team,
                    active_spec.is_sniper(),
                );

                let end_dist = enemy_hits
                    .first()
                    .map(|h| h.distance)
                    .unwrap_or_else(|| wall_res.wall_hits.last().map(|w| w.distance).unwrap_or(active_spec.range_meters));
                let end_point = cam_origin + dir * end_dist;

                // Visual tracer (skipped on Lite for non-snipers to preserve mobile fillrate, always shown for sniper/pellet)
                if gfx.quality != GraphicsQuality::Lite || active_spec.is_sniper() || _p < 4 {
                    let muzzle_pt = cam_origin + cam_right * 0.16 - cam_up * 0.12 + cam_forward * 0.55;
                    let span = (end_point - muzzle_pt).length().max(0.2);
                    let mid = muzzle_pt.lerp(end_point, 0.5);
                    let look_rot = Transform::from_translation(mid)
                        .looking_at(end_point, Vec3::Y)
                        .rotation;
                    commands.spawn((
                        CombatWorldEntity,
                        BulletTracerEntity { age: 0.0, life: 0.07 },
                        Mesh3d(tracer_mesh.clone()),
                        MeshMaterial3d(tracer_mat.clone()),
                        Transform::from_translation(mid)
                            .with_rotation(look_rot)
                            .with_scale(Vec3::new(1.0, 1.0, span)),
                    ));
                }

                // Wall decal + breakable prop accumulation
                if let Some(wh) = wall_res.wall_hits.first() {
                    if enemy_hits.is_empty() || wh.distance < enemy_hits[0].distance {
                        if let Some(prop_idx) = wh.prop_index {
                            *batched_prop_damage.entry(prop_idx).or_insert(0.0) += active_spec.damage;
                        }
                        if gfx.quality != GraphicsQuality::Lite {
                            let rot = Quat::from_rotation_arc(Vec3::Z, wh.normal.normalize_or_zero());
                            commands.spawn((
                                CombatWorldEntity,
                                ImpactDecalEntity { age: 0.0, life: 8.0 },
                                Mesh3d(decal_mesh.clone()),
                                MeshMaterial3d(decal_mat.clone()),
                                Transform::from_translation(wh.point + wh.normal * 0.008)
                                    .with_rotation(rot),
                            ));
                        }
                    }
                }

                // Accumulate hit damage across pellets/piercing hits
                let piercing = enemy_hits.len() > 1;
                for eh in enemy_hits {
                    let roll_hs = combat.next_rand_f32() * 100.0;
                    let outcome = compute_pb_bullet_damage(
                        active_spec.damage,
                        active_spec.range_meters,
                        active_spec.damage_decay_rate,
                        active_spec.helmet_penetrate,
                        eh.zone,
                        eh.distance,
                        wall_res.penetrated_thickness,
                        eh.has_helmet,
                        eh.is_bot,
                        roll_hs,
                    );
                    if eh.invulnerable {
                        continue;
                    }
                    let entry = batched_hit_damage.entry(eh.actor_slot).or_insert((
                        0,
                        false,
                        false,
                        eh.zone,
                        eh.point,
                        piercing,
                    ));
                    entry.0 += outcome.dealt;
                    entry.1 |= outcome.headshot;
                    entry.2 |= outcome.helmet_blocked;
                    if outcome.helmet_blocked {
                        spawn_helmet_drop(&mut commands, &mut meshes, &mut materials, eh.head_center, dir);
                        play_announce_sfx(
                            &mut commands,
                            &asset_server,
                            &boot,
                            &mut audio_bank,
                            "helmetProtection",
                        );
                    }
                }
            }

            // Apply batched breakable prop damage (e.g., exploding barrels `0x8000+`)
            for (prop_idx, pdmg) in batched_prop_damage {
                if let Some((boom_pos, boom_range, boom_dmg)) =
                    damage_breakable_prop(prop_idx, pdmg, &mut coll_world, &mut props_q)
                {
                    play_sound_3d(
                        &mut commands,
                        &asset_server,
                        &boot,
                        &mut audio_bank,
                        "sfx/explosion/Explosion_01",
                        boom_pos,
                        cam_origin,
                        6.0,
                        65.0,
                        1.0,
                    );
                    let dist = boom_pos.distance(combat.kcc.feet);
                    if dist <= boom_range {
                        let splash = (boom_dmg * (1.0 - dist / boom_range)).round() as i32;
                        combat.hp = (combat.hp - splash).max(0);
                    }
                }
            }

            // Emit batched actor hits (local bot OR MatchNetClient HitInfo)
            for (slot, (dmg, hs, blocked, zone, pt, piercing)) in batched_hit_damage {
                if dmg <= 0 {
                    continue;
                }
                combat.hitmarker_timer = 0.16;
                combat.hitmarker_headshot = hs;
                combat.hitmarker_armor = blocked;

                if hitboxes.actors.get(&slot).is_some_and(|a| a.is_bot) {
                    pending_hits.events.push(LocalBotHitEvent {
                        bot_slot: slot,
                        damage: dmg,
                        headshot: hs,
                        helmet_blocked: blocked,
                        zone,
                        weapon_id: active_spec.id,
                        weapon_name: active_spec.name.clone(),
                        hit_point: pt,
                        shot_dir: cam_forward,
                        piercing,
                    });
                } else if !room.room_key.is_empty() {
                    net.queue_player_action(ActionOut {
                        fire: Some(FireInfo {
                            effect: 1,
                            part: zone as u8,
                            index: slot,
                            weapon_id: active_spec.id,
                            x: pt.x,
                            y: pt.y,
                            z: pt.z,
                        }),
                        hits: vec![HitInfo {
                            start: cam_origin.to_array(),
                            end: pt.to_array(),
                            victim_slot: slot,
                            damage: dmg.max(0) as u32,
                            part: zone as u32,
                            object_type: 1,
                            weapon_id: active_spec.id,
                        }],
                        ..default()
                    });
                }
            }

            // Apply weapon recoil + spread bloom
            let rec_k = if combat.kcc.crouching { 0.72 } else { 1.0 };
            combat.recoil_pitch += active_spec.recoil_vert * 0.015 * rec_k;
            let side = (combat.next_rand_f32() - 0.5) * 2.0;
            combat.recoil_yaw += side * active_spec.recoil_horiz * 0.015 * rec_k;
            combat.spread = (combat.spread + active_spec.spread_inc).min(active_spec.spread_max);
        } else if combat.slots[s_idx].reserve > 0 {
            // Auto-reload on dry trigger
            let reload_mul = if account.quick_change_reload { 0.65 } else { 1.0 };
            combat.reload_timer = active_spec.reload_duration * reload_mul;
            combat.scope_level = 0;
        }
    }

    // 30 Hz MatchNetClient sync for online multiplayer
    if !room.is_offline_practice && now - combat.last_net_sync_time >= (1.0 / 30.0) {
        combat.last_net_sync_time = now;
        if !room.room_key.is_empty() {
            net.queue_player_action(ActionOut {
                pos_rot: Some(PosRot {
                    x: combat.kcc.feet.x,
                    y: combat.kcc.feet.y,
                    z: combat.kcc.feet.z,
                    yaw: combat.yaw as f64,
                    pitch: combat.pitch as f64,
                    area: 0,
                }),
                weapon: Some(WeaponSyncOut {
                    weapon_id: active_spec.id,
                    accessory: s_idx as u8,
                    extensions: if combat.slots[s_idx].dual_active { 1 } else { 0 },
                }),
                ..default()
            });
        }
    }

    banners.tick(dt);
    let _ = PROP_ID_BASE;
}

#[allow(clippy::too_many_arguments)]
pub fn update_viewmodel_pool_and_effects(
    mut commands: Commands,
    time: Res<Time>,
    combat: Res<PlayerCombatState>,
    mut pool: ResMut<ViewmodelPool>,
    mut vm_q: Query<(Entity, &ViewmodelSlotEntity, &mut Visibility, &mut Transform)>,
    mut flash_q: Query<(&mut ViewmodelMuzzleFlash, &mut Visibility, &mut Transform), Without<ViewmodelSlotEntity>>,
    mut tracer_q: Query<(Entity, &mut BulletTracerEntity)>,
    mut decal_q: Query<(Entity, &mut ImpactDecalEntity)>,
    coll_world: Res<MapCollisionWorld>,
    mut drop_q: Query<
        (Entity, &mut DroppedWeaponEntity, &mut Transform),
        (Without<ViewmodelSlotEntity>, Without<ViewmodelMuzzleFlash>),
    >,
) {
    let dt = time.delta_secs();
    let active_slot = combat.active_slot.min(4);
    let active_wid = combat.slots[active_slot].weapon_id;

    // O(1) Viewmodel visibility swap & procedural recoil/reload/bob transform
    let hide_for_scope = combat.scope_level > 0;
    for (ent, vm, mut vis, mut tf) in vm_q.iter_mut() {
        let is_active = combat.alive && !hide_for_scope && vm.slot == active_slot && vm.weapon_id == active_wid;
        *vis = if is_active {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if is_active {
            pool.active_entity = Some(ent);
            let bob_x = combat.viewmodel_bob_t.sin() * 0.006;
            let bob_y = (combat.viewmodel_bob_t * 2.0).cos() * 0.005;
            let reload_dip = if combat.reload_timer > 0.0 { -0.14 } else { 0.0 };
            let equip_dip = -combat.equip_timer * 0.35;
            let base_x = if vm.slot == 2 { 0.14 } else { 0.145 };
            tf.translation = Vec3::new(
                base_x + bob_x,
                -0.125 + bob_y + reload_dip + equip_dip,
                -0.32 + combat.viewmodel_recoil_z,
            );
            let reload_tilt = if combat.reload_timer > 0.0 { -0.45 } else { 0.0 };
            tf.rotation = Quat::from_rotation_x(reload_tilt + combat.viewmodel_recoil_z * 2.2);
        }
    }

    for (mut flash, mut vis, mut tf) in flash_q.iter_mut() {
        if flash.timer > 0.0 {
            flash.timer -= dt;
            *vis = Visibility::Inherited;
            tf.rotate_z(dt * 42.0);
        } else {
            *vis = Visibility::Hidden;
        }
    }

    for (ent, mut tr) in tracer_q.iter_mut() {
        tr.age += dt;
        if tr.age >= tr.life {
            commands.entity(ent).despawn_recursive();
        }
    }

    for (ent, mut dec) in decal_q.iter_mut() {
        dec.age += dt;
        if dec.age >= dec.life {
            commands.entity(ent).despawn_recursive();
        }
    }

    // DropField physics + 10s idle + 1s fade despawn (`pbDrop.ts`)
    for (ent, mut drop, mut tf) in drop_q.iter_mut() {
        drop.age += dt;
        if drop.age >= drop.max_idle + drop.fade_dur {
            commands.entity(ent).despawn_recursive();
            continue;
        }
        if !drop.grounded {
            drop.vel.y -= 14.0 * dt;
            let next = tf.translation + drop.vel * dt;
            if let Some(hit) = coll_world.raycast(tf.translation, Vec3::NEG_Y, 0.35) {
                if next.y <= hit.point.y + 0.08 {
                    tf.translation.y = hit.point.y + 0.08;
                    drop.vel = Vec3::ZERO;
                    drop.grounded = true;
                } else {
                    tf.translation = next;
                }
            } else if next.y <= 0.08 {
                tf.translation.y = 0.08;
                drop.vel = Vec3::ZERO;
                drop.grounded = true;
            } else {
                tf.translation = next;
            }
        }
        if drop.age > drop.max_idle {
            let fade = 1.0 - ((drop.age - drop.max_idle) / drop.fade_dur).clamp(0.0, 1.0);
            tf.scale = Vec3::splat(fade.max(0.05));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_dropped_weapon(
    commands: &mut Commands,
    weapon_db: &WeaponDbRes,
    boot: &ClientBootConfig,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    slot_idx: usize,
    weapon_id: u32,
    clip: u32,
    reserve: u32,
    pos: Vec3,
    vel: Vec3,
) {
    let spec = weapon_db.get_or_default(weapon_id, slot_idx);
    let lod_path = boot.resolve_bevy_asset_path(&format!("weapons/models_lod/{}.glb#Scene0", spec.model_slug));
    let lod_scene: Handle<Scene> = asset_server.load(lod_path);
    let mat = materials.add(StandardMaterial {
        base_color: match spec.theme {
            WeaponTheme::Glacier => Color::srgb(0.28, 0.85, 1.0),
            WeaponTheme::Neon => Color::srgb(0.0, 0.96, 1.0),
            WeaponTheme::Standard => Color::srgb(0.22, 0.24, 0.28),
        },
        metallic: 0.6,
        perceptual_roughness: 0.35,
        ..default()
    });
    let mesh = meshes.add(Cuboid::new(0.12, 0.12, 0.55));
    commands
        .spawn((
            CombatWorldEntity,
            DroppedWeaponEntity {
                slot_idx,
                weapon_id,
                clip,
                reserve,
                vel,
                grounded: false,
                age: 0.0,
                max_idle: 10.0,
                fade_dur: 1.0,
            },
            Transform::from_translation(pos),
            Visibility::Inherited,
        ))
        .with_children(|p| {
            p.spawn((SceneRoot(lod_scene), Transform::from_scale(Vec3::splat(0.45))));
            p.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(mat),
                Transform::from_scale(Vec3::splat(0.7)),
            ));
        });
}

/// Spawns a 3PV LOD weapon attachment under a remote avatar or local bot.
pub fn spawn_3pv_weapon_lod_child(
    commands: &mut Commands,
    parent: Entity,
    weapon_id: u32,
    weapon_db: &WeaponDbRes,
    boot: &ClientBootConfig,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Entity {
    let spec = weapon_db.get_or_default(weapon_id, 0);
    let lod_path = boot.resolve_bevy_asset_path(&format!("weapons/models_lod/{}.glb#Scene0", spec.model_slug));
    let lod_scene: Handle<Scene> = asset_server.load(lod_path);
    let mat = materials.add(StandardMaterial {
        base_color: match spec.theme {
            WeaponTheme::Glacier => Color::srgb(0.30, 0.86, 1.0),
            WeaponTheme::Neon => Color::srgb(0.0, 0.96, 1.0),
            WeaponTheme::Standard => Color::srgb(0.18, 0.19, 0.22),
        },
        metallic: 0.65,
        perceptual_roughness: 0.35,
        ..default()
    });
    let fallback_mesh = meshes.add(Cuboid::new(0.07, 0.09, 0.52));
    let ent = commands
        .spawn((
            CombatWorldEntity,
            Transform::from_xyz(0.24, 1.18, -0.28),
            Visibility::Inherited,
        ))
        .with_children(|p| {
            p.spawn((SceneRoot(lod_scene), Transform::from_scale(Vec3::splat(0.45))));
            p.spawn((
                Mesh3d(fallback_mesh),
                MeshMaterial3d(mat),
                Transform::from_scale(Vec3::splat(0.65)),
            ));
        })
        .id();
    commands.entity(parent).add_child(ent);
    ent
}

/// Keeps `RemoteAvatar` synced cleanly without unused import warnings if queried by bots/UI.
pub fn count_alive_remotes(avatars: &Query<&RemoteAvatar>) -> (u32, u32) {
    let mut red = 0;
    let mut blue = 0;
    for a in avatars.iter() {
        if a.hp > 0 {
            if a.team == 0 {
                red += 1;
            } else {
                blue += 1;
            }
        }
    }
    (red, blue)
}
