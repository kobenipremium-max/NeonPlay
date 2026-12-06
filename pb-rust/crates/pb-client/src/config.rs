use bevy::prelude::*;
use pb_proto_matchudp::datagram::RoomKey;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Spatial culling chunk side (metres, XZ) matching `PBLabs` 36m culling cells.
pub const PB_CULL_DIST: f32 = 36.0;

/// Network ID base for breakable props (`0x8000+`).
pub const PROP_ID_BASE: u16 = 0x8000;

/// Default character 3PV accessory cull distance when GraphicsQuality::Lite is active.
pub const LITE_ACCESSORY_CULL_DIST: f32 = 20.0;

/// Remote actor interpolation buffer latency (seconds, 75 ms).
pub const REMOTE_INTERP_BUFFER_SEC: f32 = 0.075;

/// Remote actor speed clamp (m/s) and teleport snap threshold (m).
pub const REMOTE_MAX_SPEED_MPS: f32 = 14.0;
pub const REMOTE_SNAP_DIST_M: f32 = 6.0;

/// Mirrors `PBLabs/src/config.ts` `MovementConfig` + `pbConfig.ts` `PB_CHARA` / `PB_CAPSULE`.
#[derive(Debug, Clone, Resource)]
pub struct MovementConfig {
    pub walk_speed: f32,
    pub run_speed: f32,
    pub crouch_speed: f32,
    pub gravity: f32,
    pub jump_height: f32,
    pub eye_height_stand: f32,
    pub eye_height_crouch: f32,
    pub capsule_radius: f32,
    pub capsule_half_height_stand: f32,
    pub capsule_half_height_crouch: f32,
    pub max_step_height: f32,
    pub max_slope_climb_deg: f32,
    pub acceleration_time: f32,
    pub accel_rate_back_vs_front: f32,
    pub jump_time: f32,
    pub jump_delay: f32,
    pub jump_penalty_rate: f32,
    pub jump_penalty_time: f32,
    pub crouch_jump_height: f32,
    pub crouch_jump_check_time: f32,
    pub aiming_angle_min_deg: f32,
    pub aiming_angle_max_deg: f32,
    pub mouse_sensitivity: f32,
    pub pb_rad_per_count: f32,
}

impl Default for MovementConfig {
    fn default() -> Self {
        Self {
            walk_speed: 2.6,
            run_speed: 4.5,
            crouch_speed: 1.4,
            gravity: 9.8 * 1.8, // 17.64
            jump_height: 1.1,
            eye_height_stand: 1.7,
            eye_height_crouch: 1.0,
            capsule_radius: 0.39,
            capsule_half_height_stand: 0.325,
            capsule_half_height_crouch: 0.325,
            max_step_height: 0.35,
            max_slope_climb_deg: 45.0,
            acceleration_time: 0.2,
            accel_rate_back_vs_front: 0.0,
            jump_time: 0.55,
            jump_delay: 0.06,
            jump_penalty_rate: 0.15,
            jump_penalty_time: 0.5,
            crouch_jump_height: 1.15,
            crouch_jump_check_time: 0.5,
            aiming_angle_min_deg: -80.0,
            aiming_angle_max_deg: 80.0,
            mouse_sensitivity: 0.0022,
            pb_rad_per_count: 0.005,
        }
    }
}

#[derive(Debug, Clone, Resource)]
pub struct ClientBootConfig {
    pub map_id: String,
    pub map_label: String,
    pub asset_base: Option<String>,
    pub match_ws: Option<String>,
    pub api_base: Option<String>,
    pub room_key_str: String,
    pub room_key: RoomKey,
    pub slot: u8,
    pub account_id: u8,
    pub ticket: Option<String>,
    pub is_touch_device: bool,
    /// When true (e.g. direct `?map=` / `?match_ws=` launch), jumps straight into `InMatch`.
    pub auto_enter_match: bool,
    pub bot_count: u8,
    pub bot_level: u8,
}

impl Default for ClientBootConfig {
    fn default() -> Self {
        Self {
            map_id: "nstation".to_string(),
            map_label: "M. Station".to_string(),
            asset_base: None,
            match_ws: None,
            api_base: None,
            room_key_str: "100007-2401004".to_string(),
            room_key: RoomKey {
                unique_room_id: 0x00100007,
                room_seed: 0x02401004,
            },
            slot: 0,
            account_id: 1,
            ticket: None,
            is_touch_device: false,
            auto_enter_match: false,
            bot_count: 7,
            bot_level: 9,
        }
    }
}

impl ClientBootConfig {
    /// Resolves a relative asset path (e.g. `maps/nstation/visual.glb` or `/assets/weapons/complete-cross.json`)
    /// into a full URL or Bevy asset path.
    pub fn resolve_asset_url(&self, rel: &str) -> String {
        let trimmed = rel.trim_start_matches('/');
        let path = if trimmed.starts_with("assets/") {
            trimmed.to_string()
        } else {
            format!("assets/{trimmed}")
        };
        match &self.asset_base {
            Some(base) => format!("{}/{}", base.trim_end_matches('/'), path),
            None => format!("/{path}"),
        }
    }

    /// Resolves an asset path suitable for Bevy `AssetServer::load`.
    /// Always returns the asset-root-relative path (`maps/nstation/visual.glb`) because
    /// Bevy's `AssetPlugin` already roots fetches at `<origin>/assets/`.
    pub fn resolve_bevy_asset_path(&self, rel: &str) -> String {
        let trimmed = rel.trim_start_matches('/');
        trimmed.strip_prefix("assets/").unwrap_or(trimmed).to_string()
    }
}

pub fn label_for_map(id: &str) -> String {
    match id {
        "nstation" => "M. Station",
        "metro" => "Metro",
        "blowcity" => "Blow City",
        "sewerage" => "Sewerage",
        "luxville" => "Luxville",
        "downtown" => "Downtown",
        "midtown" => "Midtown",
        "sandstorm" => "Sandstorm",
        "library" => "Library",
        "redrock" => "Red Rock",
        "easternroad" => "Eastern Road",
        "trainingcamp" => "Training Camp",
        "hospital" => "Hospital",
        "safehouse" => "Safe House",
        "provence" => "Provence",
        "outpost" => "Outpost",
        "cargoship" => "Cargo Ship",
        "desertcamp" => "Desert Camp",
        "burninghall" => "Burning Hall",
        "blackpanther" => "Black Panther",
        other => other,
    }
    .to_string()
}

pub fn parse_room_key(s: &str) -> Option<RoomKey> {
    let (a, b) = s.split_once('-')?;
    let uid = u32::from_str_radix(a, 16).ok()?;
    let seed = u32::from_str_radix(b, 16).ok()?;
    Some(RoomKey {
        unique_room_id: uid,
        room_seed: seed,
    })
}

pub fn load_boot_config() -> ClientBootConfig {
    let mut cfg = ClientBootConfig::default();

    #[cfg(target_arch = "wasm32")]
    {
        if let Some(win) = web_sys::window() {
            if let Ok(search) = win.location().search() {
                apply_query_string(&mut cfg, &search);
            }
            if let Ok(val) = js_sys::Reflect::get(&win, &"ontouchstart".into()) {
                if !val.is_undefined() {
                    cfg.is_touch_device = true;
                }
            }
            if let Ok(origin) = win.location().origin() {
                if cfg.asset_base.is_none() && !origin.is_empty() && origin != "null" {
                    cfg.asset_base = Some(origin);
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Ok(v) = std::env::var("PB_MAP") {
            if !v.trim().is_empty() {
                cfg.map_id = v.trim().to_ascii_lowercase();
                cfg.auto_enter_match = true;
            }
        }
        if let Ok(v) = std::env::var("PB_ASSET_BASE") {
            let t = v.trim().trim_end_matches('/');
            if !t.is_empty() {
                cfg.asset_base = Some(t.to_string());
            }
        }
        if let Ok(v) = std::env::var("PB_MATCH_WS") {
            let t = v.trim();
            if !t.is_empty() {
                cfg.match_ws = Some(t.to_string());
                cfg.auto_enter_match = true;
            }
        }
        if let Ok(v) = std::env::var("PB_API_BASE") {
            let t = v.trim().trim_end_matches('/');
            if !t.is_empty() {
                cfg.api_base = Some(t.to_string());
            }
        }
        if let Ok(v) = std::env::var("PB_ROOM") {
            if let Some(rk) = parse_room_key(v.trim()) {
                cfg.room_key_str = v.trim().to_string();
                cfg.room_key = rk;
            }
        }
        if let Ok(v) = std::env::var("PB_SLOT") {
            if let Ok(s) = v.trim().parse::<u8>() {
                if s <= 17 {
                    cfg.slot = s;
                }
            }
        }
        if let Ok(v) = std::env::var("PB_TICKET") {
            if !v.trim().is_empty() {
                cfg.ticket = Some(v.trim().to_string());
            }
        }
        if let Ok(v) = std::env::var("PB_BOT_LEVEL") {
            if let Ok(lv) = v.trim().parse::<u8>() {
                cfg.bot_level = lv.clamp(1, 10);
            }
        }
        if let Ok(v) = std::env::var("PB_BOTS") {
            if let Ok(n) = v.trim().parse::<u8>() {
                cfg.bot_count = n.min(15);
            }
        }
    }

    cfg.map_label = label_for_map(&cfg.map_id);
    cfg
}

#[allow(dead_code)]
fn apply_query_string(cfg: &mut ClientBootConfig, search: &str) {
    let q = search.strip_prefix('?').unwrap_or(search);
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let val = percent_decode(v);
        match k {
            "map" if !val.is_empty() => {
                cfg.map_id = val.to_ascii_lowercase();
                cfg.auto_enter_match = true;
            }
            "asset_base" if !val.is_empty() => {
                cfg.asset_base = Some(val.trim_end_matches('/').to_string());
            }
            "match_ws" if !val.is_empty() => {
                cfg.match_ws = Some(val);
                cfg.auto_enter_match = true;
            }
            "api_base" if !val.is_empty() => {
                cfg.api_base = Some(val.trim_end_matches('/').to_string());
            }
            "room" => {
                if let Some(rk) = parse_room_key(&val) {
                    cfg.room_key_str = val;
                    cfg.room_key = rk;
                }
            }
            "slot" => {
                if let Ok(s) = val.parse::<u8>() {
                    if s <= 17 {
                        cfg.slot = s;
                    }
                }
            }
            "account_id" => {
                if let Ok(a) = val.parse::<u8>() {
                    cfg.account_id = a;
                }
            }
            "ticket" if !val.is_empty() => cfg.ticket = Some(val),
            "touch" => cfg.is_touch_device = val == "1" || val == "true",
            "bot_level" => {
                if let Ok(lv) = val.parse::<u8>() {
                    cfg.bot_level = lv.clamp(1, 10);
                }
            }
            "bots" => {
                if let Ok(n) = val.parse::<u8>() {
                    cfg.bot_count = n.min(15);
                }
            }
            "autostart" => cfg.auto_enter_match = val == "1" || val == "true",
            _ => {}
        }
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex_str, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// Mobile HUD Layout (`mobileHudLayout.ts` & `mobileHudConfig.ts` parity)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum GyroMode {
    #[default]
    Off,
    Scope,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum JoystickMode {
    #[default]
    Fixed,
    Floating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum HudStyle {
    #[default]
    Gold,
    Neon,
    Simple,
}

/// Resolve a canonical weapon GLB model slug (`weapons/models/<slug>.glb`) verified against `staged-assets-mobile/assets/weapons/models/`.
pub fn resolve_weapon_model_slug(id: u32, name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    let is_neon = lower.contains("neon");
    if lower.contains("kar98") {
        return if is_neon { "kar98k_pbic2024_neon" } else { "kar98k_tsr" }.to_string();
    }
    if lower.contains("ss3") || lower.contains("pindad") {
        return "pindad_ss3_silence".to_string();
    }
    if lower.contains("zombie") {
        return "zombieslayer".to_string();
    }
    if lower.contains("aug") {
        return if is_neon { "aug_a3_neon" } else { "aug_a3" }.to_string();
    }
    if lower.contains("kriss") {
        return "krisssuperv".to_string();
    }
    if lower.contains("p90") {
        return "p90_ext".to_string();
    }
    if lower.contains("mp7") {
        return "mp7_camo".to_string();
    }
    if lower.contains("ak") && (lower.contains("47") || lower.contains("sopmod")) {
        return "ak_47_sopmod".to_string();
    }
    if lower.contains("m4") {
        return "m4a1_elite".to_string();
    }
    if lower.contains("cheytac") || lower.contains("m200") || lower.contains("tactilite") {
        return if is_neon { "cheytac_m200_neon" } else { "cheytac_m200" }.to_string();
    }
    if lower.contains("l115") {
        return "l115a1".to_string();
    }
    if lower.contains("spas") {
        return "spas15".to_string();
    }
    if lower.contains("m1887") {
        return "m1887".to_string();
    }
    if lower.contains("oa-93") || lower.contains("oa93") {
        return "oa_93".to_string();
    }
    if lower.contains("sc-2010") || lower.contains("sc2010") {
        return "sc_2010".to_string();
    }
    if lower.contains("glock") {
        return "glock18_ex_br_camo".to_string();
    }
    if lower.contains("deagle") || lower.contains("desert eagle") {
        return "deserteagle".to_string();
    }
    if lower.contains("k-5") || lower.contains("k5") {
        return "k5".to_string();
    }
    if lower.contains("butterfly") {
        return "butterfly_knife_pbic2024_neon".to_string();
    }
    if lower.contains("karambit") {
        return if is_neon { "karambit_neon" } else { "karambit" }.to_string();
    }
    if lower.contains("amok") || lower.contains("kukri") {
        return "kukrii".to_string();
    }
    if lower.contains("fang") {
        return "fangblade".to_string();
    }
    if lower.contains("m-7") || lower.contains("m7") {
        return "m_7knife".to_string();
    }
    if lower.contains("k-413") || lower.contains("k413") {
        return "k_413".to_string();
    }
    if lower.contains("k-400") || lower.contains("k400") || lower.contains("smoke") || lower.contains("flash") {
        return "k_400".to_string();
    }
    if lower.contains("c-5") || lower.contains("c5") {
        return "c5".to_string();
    }
    let _ = id;
    "ak_47_sopmod".to_string()
}

#[derive(Debug, Clone, Copy)]
pub struct MobileHudControlSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub right: bool,
    pub bottom: bool,
    pub center: bool,
}

pub const HUD_REFERENCE_WIDTH: f32 = 844.0;
pub const HUD_REFERENCE_HEIGHT: f32 = 390.0;

pub const MOBILE_HUD_CONTROLS: &[MobileHudControlSpec] = &[
    MobileHudControlSpec { id: "menu", label: "Setting", x: 82.0, y: 2.0, w: 36.0, h: 36.0, right: false, bottom: false, center: false },
    MobileHudControlSpec { id: "chat", label: "Chat", x: 122.0, y: 2.0, w: 36.0, h: 36.0, right: false, bottom: false, center: false },
    MobileHudControlSpec { id: "score", label: "Skor", x: 162.0, y: 2.0, w: 36.0, h: 36.0, right: false, bottom: false, center: false },
    MobileHudControlSpec { id: "weap-menu", label: "Senjata T", x: 2.0, y: 88.0, w: 42.0, h: 42.0, right: false, bottom: false, center: false },
    MobileHudControlSpec { id: "weap-5", label: "Khusus 5", x: 2.0, y: 136.0, w: 42.0, h: 42.0, right: false, bottom: false, center: false },
    MobileHudControlSpec { id: "joy", label: "Analog", x: 26.0, y: 14.0, w: 122.0, h: 122.0, right: false, bottom: true, center: false },
    MobileHudControlSpec { id: "fire-left", label: "Tembak Kiri", x: 56.0, y: 120.0, w: 56.0, h: 56.0, right: false, bottom: false, center: false },
    MobileHudControlSpec { id: "radio", label: "Radio", x: 0.0, y: 2.0, w: 222.0, h: 28.0, right: false, bottom: true, center: true },
    MobileHudControlSpec { id: "swap", label: "Ganti", x: 188.0, y: 26.0, w: 34.0, h: 34.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "weap-1", label: "1 Utama", x: 126.0, y: 26.0, w: 58.0, h: 32.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "weap-2", label: "2 Pistol", x: 64.0, y: 26.0, w: 58.0, h: 32.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "weap-3", label: "3 Pisau", x: 2.0, y: 26.0, w: 58.0, h: 32.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "weap-4", label: "4 Granat", x: 126.0, y: 62.0, w: 58.0, h: 24.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "laser", label: "Dual/Laser", x: 64.0, y: 62.0, w: 58.0, h: 24.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "weap-6", label: "6 C4", x: 2.0, y: 62.0, w: 58.0, h: 24.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "reload", label: "Reload", x: 2.0, y: 92.0, w: 44.0, h: 44.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "jump", label: "Lompat", x: 2.0, y: 142.0, w: 44.0, h: 44.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "walk", label: "Jalan", x: 2.0, y: 192.0, w: 44.0, h: 44.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "crouch", label: "Jongkok", x: 2.0, y: 242.0, w: 44.0, h: 44.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "aim", label: "Bidik", x: 54.0, y: 92.0, w: 46.0, h: 46.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "fire", label: "Tembak", x: 54.0, y: 150.0, w: 74.0, h: 74.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "drop", label: "Buang G", x: 54.0, y: 236.0, w: 44.0, h: 44.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "action", label: "Ambil", x: 136.0, y: 164.0, w: 44.0, h: 44.0, right: true, bottom: false, center: false },
    MobileHudControlSpec { id: "turn180", label: "180", x: 106.0, y: 236.0, w: 44.0, h: 44.0, right: true, bottom: false, center: false },
];

#[derive(Debug, Clone, Copy)]
pub struct HudControlRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl HudControlRect {
    pub fn center(&self) -> Vec2 {
        Vec2::new(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h
    }
}

#[derive(Debug, Clone, Resource, Serialize, Deserialize)]
pub struct MobileHudLayout {
    pub scale: f32,
    pub opacity: f32,
    pub show_fire_left: bool,
    pub joystick_mode: JoystickMode,
    pub hud_style: HudStyle,
    pub auto_sprint: bool,
    pub walk_threshold: f32,
    pub stand_on_move: bool,
    pub touch_sensitivity: f32,
    pub gyro_mode: GyroMode,
    pub gyro_sensitivity: f32,
    pub gyro_invert_x: bool,
    pub gyro_invert_y: bool,
    pub gyro_swap_axes: bool,
    pub offsets: HashMap<String, [f32; 2]>,
    pub scales: HashMap<String, f32>,
    pub opacities: HashMap<String, f32>,
    pub hidden_ids: Vec<String>,
}

impl Default for MobileHudLayout {
    fn default() -> Self {
        Self {
            scale: 1.0,
            opacity: 0.88,
            show_fire_left: false,
            joystick_mode: JoystickMode::Fixed,
            hud_style: HudStyle::Gold,
            auto_sprint: false,
            walk_threshold: 0.6,
            stand_on_move: true,
            touch_sensitivity: 1.0,
            gyro_mode: GyroMode::Off,
            gyro_sensitivity: 1.2,
            gyro_invert_x: false,
            gyro_invert_y: false,
            gyro_swap_axes: false,
            offsets: HashMap::new(),
            scales: HashMap::new(),
            opacities: HashMap::new(),
            hidden_ids: Vec::new(),
        }
    }
}

impl MobileHudLayout {
    pub fn item_scale(&self, id: &str) -> f32 {
        self.scales
            .get(id)
            .copied()
            .unwrap_or(1.0)
            .clamp(0.55, 1.8)
    }

    pub fn item_opacity(&self, id: &str) -> f32 {
        self.opacities
            .get(id)
            .copied()
            .unwrap_or(self.opacity)
            .clamp(0.25, 1.0)
    }

    pub fn is_hidden(&self, id: &str) -> bool {
        if id == "menu" || id == "joy" {
            return false;
        }
        self.hidden_ids.iter().any(|h| h == id)
    }

    pub fn rect_for(&self, spec: &MobileHudControlSpec, view_w: f32, view_h: f32, use_offsets: bool) -> HudControlRect {
        let rx = (view_w / HUD_REFERENCE_WIDTH).max(0.5);
        let ry = (view_h / HUD_REFERENCE_HEIGHT).max(0.5);
        let compact = (view_h / HUD_REFERENCE_HEIGHT).min(1.0);
        let scale = self.item_scale(spec.id);
        let base_w = if spec.id == "joy" { 135.0 } else { spec.w };
        let base_h = if spec.id == "joy" { 135.0 } else { spec.h };
        let w = base_w * scale * compact;
        let h = base_h * scale * compact;
        let spacing = self.scale * compact;
        let off = if use_offsets {
            self.offsets.get(spec.id).copied().unwrap_or([0.0, 0.0])
        } else {
            [0.0, 0.0]
        };
        let pad = 4.0;
        let x = if spec.center {
            (view_w - w) * 0.5
        } else if spec.right {
            view_w - pad - spec.x * spacing - w
        } else {
            pad + spec.x * spacing
        } + (off[0] * rx).round();
        let y = if spec.bottom {
            view_h - pad - spec.y * spacing - h
        } else {
            pad + spec.y * spacing
        } + (off[1] * ry).round();
        HudControlRect {
            x: x.clamp(2.0, (view_w - w - 2.0).max(2.0)),
            y: y.clamp(2.0, (view_h - h - 2.0).max(2.0)),
            w,
            h,
        }
    }

    pub fn compute_rects(&self, view_w: f32, view_h: f32) -> HashMap<&'static str, HudControlRect> {
        let mut map = HashMap::with_capacity(MOBILE_HUD_CONTROLS.len());
        for spec in MOBILE_HUD_CONTROLS {
            map.insert(spec.id, self.rect_for(spec, view_w, view_h, true));
        }
        // Avoid overlap for `walk` and `crouch` just like `mobileHudRects`.
        for id in ["walk", "crouch"] {
            let Some(cur) = map.get(id).copied() else {
                continue;
            };
            let covered = |x: f32, y: f32| -> bool {
                let c = Vec2::new(x + cur.w * 0.5, y + cur.h * 0.5);
                for (&other_id, other) in &map {
                    if other_id == id
                        || other_id == "weap-6"
                        || (other_id == "fire-left" && !self.show_fire_left)
                    {
                        continue;
                    }
                    if other.contains(c) {
                        return true;
                    }
                }
                false
            };
            if covered(cur.x, cur.y) {
                if let Some(spec) = MOBILE_HUD_CONTROLS.iter().find(|s| s.id == id) {
                    let fb = self.rect_for(spec, view_w, view_h, false);
                    for col in 0..4 {
                        let nx = (fb.x - (col as f32) * (cur.w + 6.0)).max(4.0);
                        if !covered(nx, fb.y) {
                            if let Some(entry) = map.get_mut(id) {
                                entry.x = nx;
                                entry.y = fb.y;
                            }
                            break;
                        }
                    }
                }
            }
        }
        map
    }
}

// ---------------------------------------------------------------------------
// Cross-platform non-blocking asset/JSON/binary fetch helper (WASM + Native)
// ---------------------------------------------------------------------------

pub type FetchSlot<T> = Arc<Mutex<Option<Result<T, String>>>>;

pub fn spawn_fetch_bytes(url: String) -> FetchSlot<Vec<u8>> {
    let slot: FetchSlot<Vec<u8>> = Arc::new(Mutex::new(None));
    let out = slot.clone();

    #[cfg(target_arch = "wasm32")]
    {
        wasm_bindgen_futures::spawn_local(async move {
            let res = async {
                let resp = reqwest::Client::new()
                    .get(&url)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                if !resp.status().is_success() {
                    return Err(format!("HTTP {} for {url}", resp.status()));
                }
                let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
                Ok(bytes.to_vec())
            }
            .await;
            if let Ok(mut g) = out.lock() {
                *g = Some(res);
            }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::spawn(move || {
            let res = if url.starts_with("http://") || url.starts_with("https://") {
                match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt.block_on(async {
                        let resp = reqwest::get(&url).await.map_err(|e| e.to_string())?;
                        if !resp.status().is_success() {
                            return Err(format!("HTTP {} for {url}", resp.status()));
                        }
                        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
                        Ok(bytes.to_vec())
                    }),
                    Err(e) => Err(e.to_string()),
                }
            } else {
                let rel = url.trim_start_matches('/');
                let candidates = [
                    std::path::PathBuf::from(rel),
                    std::path::PathBuf::from("assets").join(rel.strip_prefix("assets/").unwrap_or(rel)),
                    std::path::PathBuf::from("..")
                        .join("staged-assets-mobile")
                        .join("assets")
                        .join(rel.strip_prefix("assets/").unwrap_or(rel)),
                    std::path::PathBuf::from("..")
                        .join("..")
                        .join("staged-assets-mobile")
                        .join("assets")
                        .join(rel.strip_prefix("assets/").unwrap_or(rel)),
                ];
                let mut loaded = Err(format!("Asset file not found locally: {url}"));
                for p in candidates {
                    if let Ok(b) = std::fs::read(&p) {
                        loaded = Ok(b);
                        break;
                    }
                }
                loaded
            };
            if let Ok(mut g) = out.lock() {
                *g = Some(res);
            }
        });
    }

    slot
}
