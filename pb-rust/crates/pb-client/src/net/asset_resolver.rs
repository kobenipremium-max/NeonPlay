use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::config::ClientBootConfig;
use crate::state::{CacheManagerStats, GraphicsHudSettings, MobileHudLayout};

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AssetMapJson {
    #[serde(default)]
    pub v: u32,
    #[serde(default)]
    pub dirs: HashMap<String, HashMap<String, String>>,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct AssetResolver {
    pub base_url: Option<String>,
    pub map_loaded: bool,
    pub dirs: HashMap<String, HashMap<String, String>>,
    pub folded: HashMap<String, String>,
}

impl AssetResolver {
    pub fn from_json(&mut self, base: Option<String>, json: AssetMapJson) {
        self.base_url = base.map(|b| b.trim_end_matches('/').to_string());
        self.dirs = json.dirs;
        self.folded.clear();
        for (dir, files) in &self.dirs {
            for (name, val) in files {
                let published = format_published_name(dir, name, val);
                self.folded
                    .insert(format!("{dir}/{name}").to_ascii_lowercase(), published);
            }
        }
        self.map_loaded = true;
    }

    pub fn resolve_url(&self, logical: &str) -> String {
        if logical.is_empty()
            || logical.starts_with("data:")
            || logical.starts_with("blob:")
            || logical.starts_with("http://")
            || logical.starts_with("https://")
        {
            return logical.to_string();
        }
        let trimmed = logical.trim_start_matches('/');
        if !trimmed.starts_with("assets/") {
            return logical.to_string();
        }
        let mapped = if let Some((dir, name)) = trimmed.rsplit_once('/') {
            if let Some(val) = self.dirs.get(dir).and_then(|m| m.get(name)) {
                format_published_name(dir, name, val)
            } else if let Some(hit) = self.folded.get(&trimmed.to_ascii_lowercase()) {
                hit.clone()
            } else {
                trimmed.to_string()
            }
        } else {
            trimmed.to_string()
        };

        if let Some(base) = self.base_url.as_ref().filter(|b| !b.is_empty()) {
            format!("{}/{}", base.trim_end_matches('/'), mapped)
        } else {
            format!("/{mapped}")
        }
    }

    /// Returns `.ogg` first and `.wav` fallback for audio assets (`PBLabs/src/audioUrl.ts`).
    pub fn audio_candidates(&self, logical_url: &str) -> (String, Option<String>) {
        let lower = logical_url.to_ascii_lowercase();
        if lower.ends_with(".wav") {
            let stem = &logical_url[..logical_url.len() - 4];
            let ogg = self.resolve_url(&format!("{stem}.ogg"));
            let wav = self.resolve_url(logical_url);
            (ogg, Some(wav))
        } else if lower.ends_with(".ogg") {
            let stem = &logical_url[..logical_url.len() - 4];
            let ogg = self.resolve_url(logical_url);
            let wav = self.resolve_url(&format!("{stem}.wav"));
            (ogg, Some(wav))
        } else {
            (self.resolve_url(logical_url), None)
        }
    }
}

fn format_published_name(dir: &str, name: &str, v: &str) -> String {
    if v.contains('.') {
        format!("{dir}/{v}")
    } else if let Some((stem, ext)) = name.rsplit_once('.') {
        format!("{dir}/{stem}.{v}.{ext}")
    } else {
        format!("{dir}/{name}.{v}")
    }
}

#[derive(Resource, Clone, Default)]
pub struct AssetBridgeInbox {
    pub cache_stats: Arc<Mutex<Option<CacheManagerStats>>>,
    pub asset_map: Arc<Mutex<Option<AssetMapJson>>>,
}

pub fn init_asset_resolver(
    mut resolver: ResMut<AssetResolver>,
    inbox: Res<AssetBridgeInbox>,
    boot: Res<ClientBootConfig>,
    mut gfx: ResMut<GraphicsHudSettings>,
) {
    resolver.base_url = boot.asset_base.clone();

    // Load saved graphics & HUD config from browser localStorage (when on WASM)
    if let Some(saved_hud) = load_local_storage("pb.vkm.hud.v1") {
        if let Ok(parsed) = serde_json::from_str::<MobileHudLayout>(&saved_hud) {
            gfx.mobile_hud_layout = parsed;
        }
    }
    if let Some(saved_br) = load_local_storage("pb.brightness") {
        if let Ok(v) = saved_br.parse::<f32>() {
            gfx.brightness = v.clamp(0.0, 1.0);
        }
    }
    apply_brightness_css(gfx.brightness);

    #[cfg(target_arch = "wasm32")]
    {
        let map_url = match boot.asset_base.as_ref() {
            Some(b) if !b.is_empty() => format!("{}/asset-map.json", b.trim_end_matches('/')),
            _ => "/asset-map.json".to_string(),
        };
        let map_slot = inbox.asset_map.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(resp) = reqwest::get(&map_url).await {
                if resp.status().is_success() {
                    if let Ok(parsed) = resp.json::<AssetMapJson>().await {
                        if let Ok(mut g) = map_slot.lock() {
                            *g = Some(parsed);
                        }
                    }
                }
            }
        });
        request_cache_stats_refresh(&inbox);
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (&mut resolver, &inbox);
        gfx.cache_stats = CacheManagerStats {
            bytes: 0,
            label: "0 MB (Native)".to_string(),
            native_files: None,
            confirm_clear_armed: false,
        };
    }
}

pub fn poll_asset_resolver(
    inbox: Res<AssetBridgeInbox>,
    boot: Res<ClientBootConfig>,
    mut resolver: ResMut<AssetResolver>,
    mut gfx: ResMut<GraphicsHudSettings>,
) {
    if let Ok(mut guard) = inbox.asset_map.lock() {
        if let Some(map_json) = guard.take() {
            resolver.from_json(boot.asset_base.clone(), map_json);
        }
    }
    if let Ok(mut guard) = inbox.cache_stats.lock() {
        if let Some(stats) = guard.take() {
            let armed = gfx.cache_stats.confirm_clear_armed;
            gfx.cache_stats = stats;
            gfx.cache_stats.confirm_clear_armed = armed;
        }
    }
}

pub fn request_cache_stats_refresh(inbox: &AssetBridgeInbox) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let slot = inbox.cache_stats.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let Some(win) = web_sys::window() else { return };
            let Ok(mgr) = js_sys::Reflect::get(&win, &"__pbCacheManager".into()) else { return };
            if mgr.is_null() || mgr.is_undefined() {
                return;
            }
            let Ok(fn_val) = js_sys::Reflect::get(&mgr, &"getUsage".into()) else { return };
            let Some(func) = fn_val.dyn_ref::<js_sys::Function>() else { return };
            let Ok(promise_val) = func.call0(&mgr) else { return };
            let promise: js_sys::Promise = promise_val.unchecked_into();
            if let Ok(res) = wasm_bindgen_futures::JsFuture::from(promise).await {
                let bytes = js_sys::Reflect::get(&res, &"bytes".into())
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
                    .max(0.0) as u64;
                let label = js_sys::Reflect::get(&res, &"label".into())
                    .ok()
                    .and_then(|v| v.as_string())
                    .unwrap_or_else(|| "0 MB".to_string());
                let native_files = js_sys::Reflect::get(&res, &"nativeFiles".into())
                    .ok()
                    .and_then(|v| v.as_f64())
                    .map(|n| n.max(0.0) as u32);
                if let Ok(mut g) = slot.lock() {
                    *g = Some(CacheManagerStats {
                        bytes,
                        label,
                        native_files,
                        confirm_clear_armed: false,
                    });
                }
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = inbox;
}

pub fn clear_total_cache() {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        if let Some(win) = web_sys::window() {
            if let Ok(mgr) = js_sys::Reflect::get(&win, &"__pbCacheManager".into()) {
                if let Ok(fn_val) = js_sys::Reflect::get(&mgr, &"clearAllAndReload".into()) {
                    if let Some(func) = fn_val.dyn_ref::<js_sys::Function>() {
                        let _ = func.call0(&mgr);
                    }
                }
            }
        }
    }
}

pub fn apply_brightness_css(brightness: f32) {
    let clamped = brightness.clamp(0.0, 1.0);
    save_local_storage("pb.brightness", &format!("{clamped:.2}"));
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        if let Some(win) = web_sys::window() {
            if let Ok(fn_val) = js_sys::Reflect::get(&win, &"__pbSetBrightness".into()) {
                if let Some(func) = fn_val.dyn_ref::<js_sys::Function>() {
                    let _ = func.call1(&win, &wasm_bindgen::JsValue::from_f64(clamped as f64));
                }
            }
        }
    }
}

pub fn save_local_storage(key: &str, value: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(win) = web_sys::window() {
            if let Ok(Some(st)) = win.local_storage() {
                let _ = st.set_item(key, value);
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (key, value);
}

pub fn load_local_storage(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(win) = web_sys::window() {
            if let Ok(Some(st)) = win.local_storage() {
                return st.get_item(key).ok().flatten();
            }
        }
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = key;
        None
    }
}

pub fn save_session_storage(key: &str, value: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(win) = web_sys::window() {
            if let Ok(Some(st)) = win.session_storage() {
                let _ = st.set_item(key, value);
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (key, value);
}

pub fn load_session_storage(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(win) = web_sys::window() {
            if let Ok(Some(st)) = win.session_storage() {
                return st.get_item(key).ok().flatten();
            }
        }
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = key;
        None
    }
}

pub fn remove_session_storage(key: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(win) = web_sys::window() {
            if let Ok(Some(st)) = win.session_storage() {
                let _ = st.remove_item(key);
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = key;
}

pub fn format_id_num(n: u32) -> String {
    crate::state::fmt_id(n as u64)
}
