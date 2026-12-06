use serde::Deserialize;
use std::collections::HashMap;

use crate::combat::weapons::WeaponDbRes;
use crate::state::catalog_data::{
    exp_progress_pct, is_glacier_item, is_neon_item, item_display_name, map_slug_by_id,
    rank_name, RANK_EXP,
};
use crate::state::{
    AccountState, CurrencyFilter, InventoryItem, InventoryState, ItemFilter, ItemTab, LobbyState,
    ShopCatalogEntry, ShopSortMode, ShopState, ShopTab, UseItemKind,
};
use crate::ui::inventory::detect_coupon_kind;

pub const BRAND_LOGO_URL: &str = "/assets/ui/cross/brand/logo.png";
pub const RANK_ATLAS_URL: &str = "/assets/ui/cross/atlas/interface_level_icon.png";
pub const TITLE_ATLAS_URL: &str = "/assets/ui/cross/atlas/interface_name_icon.png";
pub const BADGE_ATLAS_URL: &str = "/assets/ui/cross/atlas/main_ui_source02.png";
pub const MAP_FALLBACK_IMG: &str = "/assets/ui/cross/loading/loading.png";

#[derive(Debug, Clone, Deserialize)]
pub struct CrossAtlasInfo {
    pub sheet: String,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CrossIconRect {
    pub sheet: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    #[serde(default)]
    pub atlas: String,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CrossIconIndexDoc {
    #[serde(default)]
    pub atlases: HashMap<String, CrossAtlasInfo>,
    #[serde(default)]
    pub icons: HashMap<String, CrossIconRect>,
    #[serde(default)]
    pub goods: HashMap<String, CrossIconRect>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct V12IconEntry {
    pub p: String,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct V12IconMapDoc {
    #[serde(default)]
    pub icons: HashMap<String, V12IconEntry>,
    #[serde(default)]
    pub goods: HashMap<String, V12IconEntry>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CrossRadarEntry {
    #[serde(default)]
    pub png: Option<String>,
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub h: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CrossHudIndexDoc {
    #[serde(default)]
    pub radar: HashMap<String, CrossRadarEntry>,
    #[serde(default)]
    pub minimaps: HashMap<String, CrossRadarEntry>,
}

#[derive(Debug, Clone, Default)]
pub struct DomIconCatalog {
    pub loaded: bool,
    pub index: CrossIconIndexDoc,
    pub v12: V12IconMapDoc,
    pub hud: CrossHudIndexDoc,
}

impl DomIconCatalog {
    pub fn canonical_id(&self, item_id: u32) -> u32 {
        let legacy = match item_id {
            104055 => 104054,
            301040 => 315005,
            103914 => 103010,
            104120 => 104006,
            105991 => 105018,
            106270 => 106026,
            202180 => 202003,
            301499 => 301017,
            103623 => 103010,
            106271 => 106026,
            103915 => 103010,
            104121 => 104006,
            105992 => 105018,
            _ => item_id,
        };
        let key = legacy.to_string();
        if self.index.icons.contains_key(&key)
            || self.index.goods.contains_key(&key)
            || self.v12.icons.contains_key(&key)
            || self.v12.goods.contains_key(&key)
        {
            return legacy;
        }
        let orig = item_id.to_string();
        if self.index.icons.contains_key(&orig)
            || self.index.goods.contains_key(&orig)
            || self.v12.icons.contains_key(&orig)
            || self.v12.goods.contains_key(&orig)
        {
            return item_id;
        }
        legacy
    }

    pub fn lookup(&self, item_id: u32) -> Option<ResolvedIcon> {
        if !self.loaded || item_id == 0 {
            return None;
        }
        let cid = self.canonical_id(item_id);
        let key = cid.to_string();
        if let Some(r) = self.index.icons.get(&key).or_else(|| self.index.goods.get(&key)) {
            let atlas = self.index.atlases.get(&r.atlas);
            return Some(ResolvedIcon {
                url: format!("/assets/ui/{}", r.sheet.trim_start_matches('/')),
                x: r.x,
                y: r.y,
                w: r.w.max(1),
                h: r.h.max(1),
                sheet_w: atlas.map(|a| a.w).unwrap_or(1024),
                sheet_h: atlas.map(|a| a.h).unwrap_or(1024),
            });
        }
        if cid / 100_000 == 17 {
            let fn_id = 1_600_000 + (cid % 1000);
            if fn_id != cid {
                return self.lookup(fn_id);
            }
        }
        if let Some(v) = self.v12.icons.get(&key).or_else(|| self.v12.goods.get(&key)) {
            let p = v.p.trim_start_matches('/');
            let url = if p.starts_with("assets/") {
                format!("/{p}")
            } else {
                format!("/assets/ui/{p}")
            };
            return Some(ResolvedIcon {
                url,
                x: 0,
                y: 0,
                w: v.w.max(1),
                h: v.h.max(1),
                sheet_w: v.w.max(1),
                sheet_h: v.h.max(1),
            });
        }
        None
    }

    pub fn lookup_radar(&self, map_id: &str) -> Option<String> {
        let low = map_id.trim().to_ascii_lowercase();
        let entry = self
            .hud
            .radar
            .iter()
            .chain(self.hud.minimaps.iter())
            .find(|(k, _)| k.to_ascii_lowercase() == low)
            .map(|(_, v)| v)?;
        let png = entry.png.as_deref()?;
        Some(format!("/assets/ui/cross-hud/{}", png.trim_start_matches('/')))
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedIcon {
    pub url: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub sheet_w: u32,
    pub sheet_h: u32,
}

pub fn esc_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn fmt_int(n: i64) -> String {
    let neg = n < 0;
    let abs = n.unsigned_abs().to_string();
    let b = abs.as_bytes();
    let mut out = String::with_capacity(b.len() + b.len() / 3 + 1);
    if neg {
        out.push('-');
    }
    for (i, &c) in b.iter().enumerate() {
        if i > 0 && (b.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c as char);
    }
    out
}

pub fn brand_logo_html(height_px: u32) -> String {
    let fb = ((height_px as f32) * 0.62).round().max(15.0) as u32;
    format!(
        r#"<img src="{BRAND_LOGO_URL}" class="neon-brand-logo" style="height:{height_px}px;" alt="NEON PLAY" onerror="this.outerHTML='<span class=\'neon-logo orange\' style=\'font-size:{fb}px;\'>NEON <em>PLAY</em></span>'">"#
    )
}

pub fn rank_icon_html(rank: u32, size: u32) -> String {
    let r = rank.min(55);
    let col = r % 10;
    let row = r / 10;
    let scale = (size as f32) / 24.0;
    let bg = 256.0 * scale;
    let x = (col as f32) * 24.0 * scale;
    let y = (row as f32) * 24.0 * scale;
    let title = esc_html(rank_name(r));
    format!(
        r#"<span class="neon-rank-ico" title="{title}" style="width:{size}px;height:{size}px;background-image:url('{RANK_ATLAS_URL}');background-size:{bg:.2}px {bg:.2}px;background-position:-{x:.2}px -{y:.2}px;"></span>"#
    )
}

pub fn title_icon_html(title_id: u8, size: u32, set_idx: u8, label: &str) -> String {
    let idx = (set_idx.saturating_sub(1)).min(43) as u32;
    let _ = title_id;
    let col = idx % 9;
    let row = idx / 9;
    let u = col * 55;
    let v = 132 + row * 51;
    let w = size;
    let h = ((size as f32) * (50.0 / 54.0)).round() as u32;
    let scale = (w as f32) / 54.0;
    let bg = 512.0 * scale;
    let x = (u as f32) * scale;
    let y = (v as f32) * scale;
    let ttl = esc_html(label);
    format!(
        r#"<span class="neon-title-sprite" title="{ttl}" style="display:inline-block;vertical-align:middle;width:{w}px;height:{h}px;background-image:url('{TITLE_ATLAS_URL}');background-size:{bg:.2}px {bg:.2}px;background-position:-{x:.2}px -{y:.2}px;"></span>"#
    )
}

pub fn badge_icon_html(kind: usize, size: u32) -> String {
    const UVS: [(u32, u32, u32, u32); 4] = [
        (166, 460, 46, 15),
        (214, 447, 52, 47),
        (258, 447, 52, 47),
        (306, 447, 52, 47),
    ];
    let (u, v, rw, rh) = UVS[kind.min(3)];
    let scale = (size as f32) / (rw.max(rh) as f32);
    let w = ((rw as f32) * scale).round().max(10.0) as u32;
    let h = ((rh as f32) * scale).round().max(8.0) as u32;
    let bg = 512.0 * scale;
    let x = (u as f32) * scale;
    let y = (v as f32) * scale;
    format!(
        r#"<span class="neon-badge-sprite" style="display:inline-block;vertical-align:middle;width:{w}px;height:{h}px;background-image:url('{BADGE_ATLAS_URL}');background-size:{bg:.2}px {bg:.2}px;background-position:-{x:.2}px -{y:.2}px;"></span>"#
    )
}

pub fn map_thumb_url(map_id: u8) -> String {
    let raw = map_slug_by_id(map_id);
    match raw {
        "blowcity" | "burninghall" | "crackdown" | "downtown" | "library" | "luxville"
        | "nport" | "nstation" | "sandstorm" => format!("/assets/loading-neon/{raw}.jpg"),
        "portakaba" => "/assets/loading-neon/nport.jpg".to_string(),
        "construction" | "redrock" => "/assets/loading-neon/default.jpg".to_string(),
        other => format!("/assets/ui/cross/loading/{other}_red.png"),
    }
}

pub fn render_signal_html(ping_ms: Option<u32>) -> String {
    let ms = ping_ms.unwrap_or(0);
    let cls = if ms == 0 || ms < 55 {
        "good"
    } else if ms < 110 {
        "mid"
    } else {
        "bad"
    };
    let bars = if ms == 0 || ms < 45 {
        4
    } else if ms < 80 {
        3
    } else if ms < 130 {
        2
    } else {
        1
    };
    let mut spans = String::new();
    for i in 1..=4 {
        if i <= bars {
            spans.push_str(r#"<span class="on"></span>"#);
        } else {
            spans.push_str("<span></span>");
        }
    }
    let label = if ms > 0 {
        format!("{ms} ms")
    } else {
        "Stabil".to_string()
    };
    format!(r#"<span class="neon-sig {cls}">{spans}</span><span class="neon-num">{label}</span>"#)
}

pub fn exp_info(exp: u64, rank: u32) -> (u8, String, String) {
    let pct = exp_progress_pct(exp, rank);
    let r = (rank as usize).min(51);
    if r >= 51 {
        return (100, format!("Total EXP {}", fmt_int(exp as i64)), "MAX".to_string());
    }
    let base = RANK_EXP[r];
    let next = RANK_EXP[r + 1];
    let need = next.saturating_sub(base).max(1);
    let cur = exp.saturating_sub(base);
    (
        pct,
        format!("{} / {}", fmt_int(cur as i64), fmt_int(need as i64)),
        format!("{pct}%"),
    )
}

pub fn render_player_status_card_html(
    account: &AccountState,
    wins: u32,
    loses: u32,
    kills: u32,
    deaths: u32,
    headshots: u32,
    sub_note: Option<&str>,
) -> String {
    let (pct, exp_txt, pct_lbl) = exp_info(account.exp, account.rank);
    let r_name = esc_html(rank_name(account.rank));
    let nick = esc_html(if account.nickname.is_empty() {
        if account.username.is_empty() {
            "Prajurit"
        } else {
            &account.username
        }
    } else {
        &account.nickname
    });
    let hs_pct = if kills > 0 {
        ((headshots * 100) / kills).min(100)
    } else {
        0
    };
    let clan_badge = if !account.clan_name.is_empty() {
        format!(
            r#"<span class="neon-badge-ready">[{}]</span>"#,
            esc_html(&account.clan_name)
        )
    } else {
        String::new()
    };
    let sub_html = sub_note
        .map(|s| format!(r#"<div class="neon-ps-subnote">{}</div>"#, esc_html(s)))
        .unwrap_or_default();

    format!(
        r#"<div class="neon-player-chip neon-player-status">
  <div class="neon-ps-head">
    {rank_ico}
    <div class="neon-ps-head-text">
      <div class="neon-ps-title-row">
        <span class="neon-ps-nick">{nick}</span>
        {clan_badge}
      </div>
      <div class="neon-ps-rank">{r_name}</div>
    </div>
  </div>
  <div class="neon-ps-exp-block">
    <div class="neon-ps-exp-row">
      <span class="neon-ps-exp-lbl">EXP</span>
      <span class="neon-ps-exp-val neon-num">{exp_txt} · <strong>{pct_lbl}</strong></span>
    </div>
    <div class="neon-exp-bar"><div class="neon-exp-fill" style="width:{pct}%;"></div></div>
  </div>
  <div class="neon-stat-row neon-num">
    <span class="neon-stat-pill"><span>M/K</span><strong>{wins}M / {loses}K</strong></span>
    <span class="neon-stat-pill"><span>K/D</span><strong>{kills}/{deaths}</strong></span>
    <span class="neon-stat-pill"><span>HS</span><strong>{hs_pct}%</strong></span>
  </div>
  {sub_html}
</div>"#,
        rank_ico = rank_icon_html(account.rank, 28),
    )
}

pub fn item_tier_tag_and_style(item_id: u32) -> (&'static str, &'static str) {
    if is_glacier_item(item_id) {
        (
            r#"<span class="neon-glacier-tag">❄ GLACIER</span>"#,
            "border-color:rgba(120,216,255,0.78);box-shadow:inset 0 0 18px rgba(56,189,248,0.22),0 0 12px rgba(120,216,255,0.24);",
        )
    } else if is_neon_item(item_id) {
        (
            r#"<span class="neon-series-tag">⚡ NEON</span>"#,
            "border-color:rgba(0,245,255,0.78);box-shadow:inset 0 0 18px rgba(0,245,255,0.22),0 0 12px rgba(255,43,214,0.28);",
        )
    } else {
        ("", "")
    }
}

pub fn no_icon_label(item_id: u32) -> &'static str {
    match item_id / 100_000 {
        6 => "Karakter",
        7 => "Helm",
        8 => "Topeng",
        9..=14 => "Bagian",
        15 => "Dino",
        16 => "Maintenance",
        17 => "Sekali Pakai",
        18 => "Kupon",
        27 => "Baret",
        _ => "Item",
    }
}

pub fn render_item_icon_html(icons: &DomIconCatalog, item_id: u32, max_w: u32, max_h: u32) -> String {
    if item_id == 0 {
        return r#"<span style="font-size:11px;color:var(--neon-dim);">-</span>"#.to_string();
    }
    if let Some(ic) = icons.lookup(item_id) {
        let sx = (max_w as f32) / (ic.w as f32);
        let sy = (max_h as f32) / (ic.h as f32);
        let sc = sx.min(sy).min(1.35);
        let dw = ((ic.w as f32) * sc).round().max(12.0) as u32;
        let dh = ((ic.h as f32) * sc).round().max(10.0) as u32;
        let bw = (ic.sheet_w as f32) * sc;
        let bh = (ic.sheet_h as f32) * sc;
        let bx = (ic.x as f32) * sc;
        let by = (ic.y as f32) * sc;
        format!(
            r#"<div style="width:{dw}px;height:{dh}px;background-image:url('{url}');background-size:{bw:.2}px {bh:.2}px;background-position:-{bx:.2}px -{by:.2}px;background-repeat:no-repeat;flex-shrink:0;" title="{name}"></div>"#,
            url = esc_html(&ic.url),
            name = esc_html(&item_display_name(item_id)),
        )
    } else {
        format!(
            r#"<span class="pbui-noicon" style="font-size:11px;font-weight:700;color:var(--neon-muted);padding:4px 8px;border:1px dashed rgba(148,179,200,0.28);border-radius:4px;">{}</span>"#,
            no_icon_label(item_id)
        )
    }
}

pub fn render_item_stats_card_html(
    item_id: u32,
    subline_html: &str,
    badge_html: &str,
    weapon_db: &WeaponDbRes,
) -> String {
    if item_id == 0 {
        return String::new();
    }
    let name = esc_html(&item_display_name(item_id));
    let stats_html = if let Some(sp) = weapon_db.get(item_id) {
        let dmg_pct = (sp.damage.clamp(0.0, 120.0) / 1.2).min(100.0);
        let rof_pct = if sp.fire_delay > 0.01 {
            ((1.0 / sp.fire_delay) * 6.5).clamp(15.0, 100.0)
        } else {
            60.0
        };
        let rng_pct = (sp.range_meters.clamp(5.0, 160.0) / 1.6).min(100.0);
        format!(
            r#"<div style="display:grid;grid-template-columns:1fr 1fr;gap:4px 10px;font-size:11px;margin-top:6px;">
  <div><div style="display:flex;justify-content:space-between;"><span>Damage</span><strong class="neon-num">{:.0}</strong></div><div style="height:4px;background:rgba(255,255,255,0.08);border-radius:3px;"><div style="height:100%;width:{dmg_pct:.0}%;background:var(--neon-orange);border-radius:3px;"></div></div></div>
  <div><div style="display:flex;justify-content:space-between;"><span>Fire Rate</span><strong class="neon-num">{:.0}%</strong></div><div style="height:4px;background:rgba(255,255,255,0.08);border-radius:3px;"><div style="height:100%;width:{rof_pct:.0}%;background:var(--neon-cyan);border-radius:3px;"></div></div></div>
  <div><div style="display:flex;justify-content:space-between;"><span>Jarak</span><strong class="neon-num">{:.0}m</strong></div><div style="height:4px;background:rgba(255,255,255,0.08);border-radius:3px;"><div style="height:100%;width:{rng_pct:.0}%;background:#38BDF8;border-radius:3px;"></div></div></div>
  <div><div style="display:flex;justify-content:space-between;"><span>Peluru</span><strong class="neon-num">{}/{}</strong></div><div style="height:4px;background:rgba(255,255,255,0.08);border-radius:3px;"><div style="height:100%;width:85%;background:#22C55E;border-radius:3px;"></div></div></div>
</div>"#,
            sp.damage, rof_pct, sp.range_meters, sp.clip_size, sp.reserve_max
        )
    } else {
        String::new()
    };

    format!(
        r#"<div class="neon-panel" style="padding:10px 12px;">
  <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
    <strong style="font-size:14px;color:#fff;">{name}</strong>
    {badge_html}
  </div>
  <div style="font-size:12px;color:var(--neon-muted);margin-top:2px;">{subline_html}</div>
  {stats_html}
</div>"#
    )
}

pub fn filtered_shop_entries(shop: &ShopState) -> Vec<ShopCatalogEntry> {
    let q = shop.search_query.trim().to_ascii_lowercase();
    let mut rows: Vec<ShopCatalogEntry> = shop
        .catalog_entries
        .iter()
        .filter(|e| match shop.category_tab {
            ShopTab::Limited => e.is_limited || e.is_glacier || e.is_neon,
            ShopTab::Vip => e.price_cash > 0 && (e.is_glacier || e.is_neon || e.is_limited || e.tag >= 1),
            ShopTab::Weapon => e.item_id < 600_000,
            ShopTab::Chara => (600_000..1_200_000).contains(&e.item_id) || e.item_id / 100_000 == 27,
            ShopTab::Item => e.item_id >= 1_200_000 && e.item_id / 100_000 != 27,
        })
        .filter(|e| match shop.sub_filter {
            ItemFilter::All => true,
            ItemFilter::Primary => (100_000..200_000).contains(&e.item_id) || e.item_id >= 100_000_000,
            ItemFilter::Secondary => (200_000..300_000).contains(&e.item_id),
            ItemFilter::Melee => (300_000..400_000).contains(&e.item_id),
            ItemFilter::Throw => (400_000..500_000).contains(&e.item_id),
            ItemFilter::Special => (500_000..600_000).contains(&e.item_id),
            ItemFilter::Chara => (600_000..700_000).contains(&e.item_id),
            ItemFilter::Head => (700_000..800_000).contains(&e.item_id),
            ItemFilter::Face => (800_000..900_000).contains(&e.item_id),
            ItemFilter::Beret => e.item_id / 100_000 == 27,
            ItemFilter::Parts => (900_000..1_200_000).contains(&e.item_id),
            ItemFilter::Maintenance => e.item_id / 100_000 == 16,
            ItemFilter::Expendable => e.item_id >= 1_700_000,
        })
        .filter(|e| match shop.currency_filter {
            CurrencyFilter::All => true,
            CurrencyFilter::Gold => e.price_gold > 0,
            CurrencyFilter::Cash => e.price_cash > 0,
        })
        .filter(|e| q.is_empty() || e.name.to_ascii_lowercase().contains(&q))
        .cloned()
        .collect();

    rows.sort_by(|a, b| match shop.sort_mode {
        ShopSortMode::NameAsc => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
        ShopSortMode::NameDesc => b.name.to_ascii_lowercase().cmp(&a.name.to_ascii_lowercase()),
        ShopSortMode::PriceAsc => {
            let ap = if a.price_cash > 0 { a.price_cash } else { a.price_gold };
            let bp = if b.price_cash > 0 { b.price_cash } else { b.price_gold };
            ap.cmp(&bp)
        }
        ShopSortMode::PriceDesc => {
            let ap = if a.price_cash > 0 { a.price_cash } else { a.price_gold };
            let bp = if b.price_cash > 0 { b.price_cash } else { b.price_gold };
            bp.cmp(&ap)
        }
        ShopSortMode::Featured => {
            let af = (a.is_glacier as u8) * 3 + (a.is_neon as u8) * 2 + (a.is_limited as u8);
            let bf = (b.is_glacier as u8) * 3 + (b.is_neon as u8) * 2 + (b.is_limited as u8);
            bf.cmp(&af).then_with(|| a.name.cmp(&b.name))
        }
    });
    rows
}

pub fn filtered_inventory_items(inv: &InventoryState) -> Vec<InventoryItem> {
    let q = inv.search_query.trim().to_ascii_lowercase();
    let mut rows: Vec<InventoryItem> = inv
        .owned_items
        .iter()
        .filter(|it| match inv.category_tab {
            ItemTab::Weapon => it.item_id < 600_000 || it.item_id >= 100_000_000,
            ItemTab::Chara => {
                (600_000..1_200_000).contains(&it.item_id) || it.item_id / 100_000 == 27
            }
            ItemTab::Item => {
                it.item_id >= 1_200_000
                    && it.item_id < 100_000_000
                    && it.item_id / 100_000 != 27
            }
        })
        .filter(|it| match inv.sub_filter {
            ItemFilter::All => true,
            ItemFilter::Primary => (100_000..200_000).contains(&it.item_id) || it.item_id >= 100_000_000,
            ItemFilter::Secondary => (200_000..300_000).contains(&it.item_id),
            ItemFilter::Melee => (300_000..400_000).contains(&it.item_id),
            ItemFilter::Throw => (400_000..500_000).contains(&it.item_id),
            ItemFilter::Special => (500_000..600_000).contains(&it.item_id),
            ItemFilter::Chara => (600_000..700_000).contains(&it.item_id),
            ItemFilter::Head => (700_000..800_000).contains(&it.item_id),
            ItemFilter::Face => (800_000..900_000).contains(&it.item_id),
            ItemFilter::Beret => it.item_id / 100_000 == 27,
            ItemFilter::Parts => (900_000..1_200_000).contains(&it.item_id),
            ItemFilter::Maintenance => it.item_id / 100_000 == 16 || it.equip == 2,
            ItemFilter::Expendable => detect_coupon_kind(it.item_id).is_some(),
        })
        .filter(|it| q.is_empty() || item_display_name(it.item_id).to_ascii_lowercase().contains(&q))
        .cloned()
        .collect();

    rows.sort_by(|a, b| {
        let an = item_display_name(a.item_id).to_ascii_lowercase();
        let bn = item_display_name(b.item_id).to_ascii_lowercase();
        if inv.sort_az {
            an.cmp(&bn)
        } else {
            bn.cmp(&an)
        }
    });
    rows
}

pub fn coupon_kind_label(kind: UseItemKind) -> &'static str {
    match kind {
        UseItemKind::ChangeNick => "Ganti Nickname",
        UseItemKind::ChangeClanName => "Ganti Nama Klan",
        UseItemKind::FakeNick => "Samarkan Nickname",
        UseItemKind::FakeRank => "Pangkat Samaran",
        UseItemKind::NickColor => "Warna Nickname",
        UseItemKind::CrosshairColor => "Warna Crosshair",
        UseItemKind::NickBorderColor => "Warna Border Nick",
        UseItemKind::MuzzleFlashColor => "Warna Kilatan Tembakan",
        UseItemKind::ClanNameColor => "Warna Nama Klan",
        UseItemKind::ClanMarkPicker => "Ubah Lambang Klan",
        UseItemKind::StatReset => "Reset Statistik",
        UseItemKind::PbInspector => "Inspector Perlengkapan",
    }
}

pub fn lobby_subtitle(lobby: &LobbyState) -> String {
    let srv_name = lobby
        .selected_server
        .and_then(|idx| lobby.servers.get(idx))
        .filter(|s| s.row_id > 0)
        .or_else(|| lobby.servers.iter().find(|s| s.row_id > 0))
        .map(|s| {
            let t = s.name.trim();
            if t.is_empty() {
                format!("Server {}", s.row_id.max(1))
            } else {
                t.to_string()
            }
        })
        .unwrap_or_default();
    if let Some(ch_id) = lobby.selected_channel {
        let ch_name = lobby
            .channels
            .iter()
            .find(|c| c.index == ch_id)
            .map(|c| c.title.clone())
            .unwrap_or_else(|| format!("Channel {:02}", ch_id + 1));
        if srv_name.is_empty() {
            ch_name
        } else {
            format!("{srv_name} · {ch_name}")
        }
    } else {
        srv_name
    }
}
