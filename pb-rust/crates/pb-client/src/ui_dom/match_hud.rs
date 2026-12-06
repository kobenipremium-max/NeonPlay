use bevy::prelude::{Vec2, Vec3};

use crate::combat::hud_match::MatchOverlayUiState;
use crate::combat::local_bots::LocalBotEntity;
use crate::combat::projectiles::{BombInteractionKind, BombModeState};
use crate::combat::shaders::{KillBannerFeedState, WeaponTheme};
use crate::combat::weapons::{PlayerCombatState, WeaponDbRes};
use crate::engine::character::{CrosshairEnemyTarget, RemoteAvatar};
use crate::engine::graphics::GraphicsRuntimeState;
use crate::engine::map_loader::MapRuntimeState;
use crate::state::catalog_data::CROSSHAIR_COLORS;
use crate::state::{GraphicsHudSettings, MatchHudState, RoomState};
use crate::ui_dom::helpers::{esc_html, DomIconCatalog};

pub struct HudBotView {
    pub slot: u16,
    pub name: String,
    pub team: u8,
    pub hp: i32,
    pub alive: bool,
    pub feet: Vec3,
}

pub struct HudAvatarView {
    pub slot: u16,
    pub name: String,
    pub team: u8,
    pub hp: i32,
    pub pos: Vec3,
}

fn project_radar(my_pos: Vec3, yaw: f32, target: Vec3, scale: f32) -> (f32, f32) {
    let dx = target.x - my_pos.x;
    let dz = target.z - my_pos.z;
    let cos_y = yaw.cos();
    let sin_y = yaw.sin();
    let local_x = dx * cos_y - dz * sin_y;
    let local_z = dx * sin_y + dz * cos_y;
    let px = (73.0 + local_x * scale).clamp(6.0, 140.0);
    let py = (73.0 + local_z * scale).clamp(6.0, 140.0);
    (px, py)
}

fn radio_label(grp: u8, idx: u8) -> &'static str {
    match (grp, idx) {
        (1, 1) => "Serang Target!",
        (1, 2) => "Ikuti Aku",
        (1, 3) => "Mundur!",
        (2, 1) => "Butuh Bantuan!",
        (2, 2) => "Sektor Aman",
        (2, 3) => "Musuh Terlihat!",
        (3, 1) => "Kerja Bagus!",
        (3, 2) => "Siap!",
        _ => "Tetap Formasi!",
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_match_hud_html(
    hud: &MatchHudState,
    ui_state: &MatchOverlayUiState,
    combat: &PlayerCombatState,
    bomb: &BombModeState,
    banners: &KillBannerFeedState,
    room: &RoomState,
    settings: &GraphicsHudSettings,
    gfx: &GraphicsRuntimeState,
    weapon_db: &WeaponDbRes,
    map_state: &MapRuntimeState,
    crosshair_target: &CrosshairEnemyTarget,
    icons: &DomIconCatalog,
    bots: &[HudBotView],
    avatars: &[HudAvatarView],
    pointer_locked: bool,
) -> String {
    let interactive_open = hud.pause_menu_open
        || hud.respawn_menu_open
        || hud.vote_kick_open
        || hud.scoreboard_open;
    let root_cls = if interactive_open {
        "interactive-open"
    } else {
        ""
    };

    // 1. Flash & Damage vignette
    let flash_html = if combat.flash_blind_alpha > 0.01 {
        format!(
            r#"<div class="pbhud-flash" style="opacity:{:.2};"></div>"#,
            combat.flash_blind_alpha.clamp(0.0, 0.96)
        )
    } else {
        String::new()
    };
    let dmg_html = if combat.damage_dir_timer > 0.01 {
        let a = (combat.damage_dir_timer * 1.4).clamp(0.0, 0.85);
        format!(r#"<div class="pbhud-damage-ring" style="opacity:{a:.2};"></div>"#)
    } else {
        String::new()
    };

    // 2. Scope overlay
    let scope_html = if combat.scope_level > 0 {
        r#"<div class="pbhud-scope"><div class="pbhud-scope-h"></div><div class="pbhud-scope-v"></div><div class="pbhud-scope-dot"></div></div>"#
    } else {
        ""
    };

    // 3. Dynamic Crosshair + Hitmarker + Enemy Hover Name
    let ch_rgb = CROSSHAIR_COLORS
        .get(settings.crosshair_color_idx.min(CROSSHAIR_COLORS.len().saturating_sub(1)))
        .copied()
        .unwrap_or([34, 229, 245]);
    let enemy_hover = crosshair_target.slot.and_then(|s| {
        bots.iter()
            .find(|b| b.slot == s && b.alive && b.team != room.local_team)
            .map(|b| b.name.as_str())
            .or_else(|| {
                avatars
                    .iter()
                    .find(|a| a.slot == s && a.hp > 0 && a.team != room.local_team)
                    .map(|a| a.name.as_str())
            })
    });
    let ch_color = if enemy_hover.is_some() {
        "#EF4444".to_string()
    } else {
        format!("rgb({},{},{})", ch_rgb[0], ch_rgb[1], ch_rgb[2])
    };
    let gap = (6.0 + combat.spread * 260.0).clamp(5.0, 26.0);
    let hit_html = if combat.hitmarker_timer > 0.01 {
        let border_c = if combat.hitmarker_headshot {
            "#EF4444"
        } else {
            "#FF6B00"
        };
        format!(r#"<div class="pbhud-hitmarker" style="border-color:{border_c};"></div>"#)
    } else {
        String::new()
    };
    let crosshair_html = if combat.scope_level == 0 {
        format!(
            r#"<div class="pbhud-crosshair">
  <div class="pbhud-ch-arm" style="width:2px;height:10px;left:-1px;top:-{top:.1}px;background:{ch_color};"></div>
  <div class="pbhud-ch-arm" style="width:2px;height:10px;left:-1px;top:{gap:.1}px;background:{ch_color};"></div>
  <div class="pbhud-ch-arm" style="width:10px;height:2px;top:-1px;left:-{top:.1}px;background:{ch_color};"></div>
  <div class="pbhud-ch-arm" style="width:10px;height:2px;top:-1px;left:{gap:.1}px;background:{ch_color};"></div>
  <div class="pbhud-ch-dot" style="background:{ch_color};"></div>
  {hit_html}
</div>"#,
            top = gap + 10.0,
        )
    } else {
        String::new()
    };
    let enemy_tag_html = if let Some(nm) = enemy_hover {
        format!(r#"<div class="pbhud-enemy-tag">{}</div>"#, esc_html(nm))
    } else {
        String::new()
    };

    // 4. Authentic Point Blank Cross Top-Center DashPanel (Hud.png)
    let secs = hud.time_left_sec.max(0.0) as u32;
    let mm = secs / 60;
    let ss = secs % 60;
    let goal_str = if bomb.active || room.is_bomb_mission {
        format!("{}R", room.kill_limit.max(5))
    } else {
        format!("{}", room.kill_limit.max(60))
    };
    let plate_html = if room.local_team == 1 {
        r#"<div class="pbhud-dash-plate-blue"></div>"#
    } else {
        r#"<div class="pbhud-dash-plate-red"></div>"#
    };

    let c4_banner_html = if bomb.defused {
        r#"<div class="pbhud-c4-banner defused">BOM DIJINAKKAN — CT MENANG</div>"#.to_string()
    } else if bomb.exploded {
        r#"<div class="pbhud-c4-banner">C4 MELEDAK — FR MENANG</div>"#.to_string()
    } else if bomb.planted {
        format!(
            r#"<div class="pbhud-c4-banner">⚠ C4 TERPASANG ({}) · {:04.1}s</div>"#,
            esc_html(&bomb.planted_site),
            bomb.fuse_left.max(0.0)
        )
    } else {
        String::new()
    };
    let c4_progress_html = match bomb.interaction {
        BombInteractionKind::Planting | BombInteractionKind::Defusing => {
            let pct = if bomb.interaction_duration > 0.01 {
                ((bomb.interaction_progress / bomb.interaction_duration) * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };
            let lbl = if bomb.interaction == BombInteractionKind::Planting {
                "Memasang C4..."
            } else {
                "Menjinakkan C4..."
            };
            format!(
                r#"<div class="pbhud-c4-progress"><div class="pbhud-c4-progress-lbl">{lbl}</div><div class="pbhud-c4-track"><div class="pbhud-c4-fill" style="width:{pct:.0}%;"></div></div></div>"#
            )
        }
        BombInteractionKind::None => String::new(),
    };

    // 5. Authentic Top-Left Radar Minimap with map PNG from cross-hud/index.json
    let radar_bg_style = icons
        .lookup_radar(&map_state.active_map_id)
        .map(|u| format!(r#"style="background-image:url('{}');""#, esc_html(&u)))
        .unwrap_or_default();
    let my_pos = combat.kcc.feet;
    let radar_scale = 2.0_f32;
    let mut blips = vec![r#"<div class="pbhud-radar-blip" style="left:73px;top:73px;background:#22E5F5;box-shadow:0 0 6px #22E5F5;"></div>"#.to_string()];
    for site in &map_state.bomb_sites {
        let (x, y) = project_radar(my_pos, combat.yaw, site.center, radar_scale);
        blips.push(format!(
            r#"<div class="pbhud-radar-blip" style="left:{x:.0}px;top:{y:.0}px;background:#FACC15;border-radius:2px;"></div>"#
        ));
    }
    if bomb.planted {
        let (x, y) = project_radar(my_pos, combat.yaw, bomb.planted_pos, radar_scale);
        blips.push(format!(
            r#"<div class="pbhud-radar-blip" style="left:{x:.0}px;top:{y:.0}px;background:#EF4444;box-shadow:0 0 8px #EF4444;"></div>"#
        ));
    }
    for av in avatars {
        if av.hp > 0 && av.team == room.local_team {
            let (x, y) = project_radar(my_pos, combat.yaw, av.pos, radar_scale);
            blips.push(format!(
                r#"<div class="pbhud-radar-blip" style="left:{x:.0}px;top:{y:.0}px;background:#22C55E;"></div>"#
            ));
        }
    }
    for bot in bots {
        if bot.alive {
            let ally = bot.team == room.local_team;
            if ally || bot.feet.distance(my_pos) < 28.0 {
                let (x, y) = project_radar(my_pos, combat.yaw, bot.feet, radar_scale);
                let col = if ally { "#22C55E" } else { "#EF4444" };
                blips.push(format!(
                    r#"<div class="pbhud-radar-blip" style="left:{x:.0}px;top:{y:.0}px;background:{col};"></div>"#
                ));
            }
        }
    }
    let radar_blips_html = blips.join("");

    // 6. Kill Feed & Center Kill Banner
    let killfeed_html = banners
        .feed
        .iter()
        .take(4)
        .map(|entry| {
            let cls = match entry.theme {
                WeaponTheme::Glacier => "pbhud-kf-row glacier",
                WeaponTheme::Neon => "pbhud-kf-row neon",
                WeaponTheme::Standard => "pbhud-kf-row",
            };
            let kc = if entry.killer_team == 0 { "#FCA5A5" } else { "#7DD3FC" };
            let vc = if entry.victim_team == 0 { "#FCA5A5" } else { "#7DD3FC" };
            let hs = if entry.headshot { " 🎯" } else { "" };
            format!(
                r#"<div class="{cls}"><span style="color:{kc};">{k}</span><span style="color:#CBD5E1;font-size:11px;">[{w}{hs}]</span><span style="color:{vc};">{v}</span></div>"#,
                k = esc_html(&entry.killer),
                w = esc_html(&entry.weapon_name),
                v = esc_html(&entry.victim),
            )
        })
        .collect::<Vec<_>>()
        .join("");

    let banner_html = if let Some(b) = &banners.current_banner {
        let cls = match b.theme {
            WeaponTheme::Glacier => "pbhud-killbanner glacier",
            WeaponTheme::Neon => "pbhud-killbanner neon",
            WeaponTheme::Standard => "pbhud-killbanner",
        };
        format!(r#"<div class="{cls}">{}</div>"#, b.kind.label())
    } else {
        String::new()
    };

    // 7. Authentic Point Blank Bottom-Right CharaPanel (Hud.png sprites)
    let hp_val = combat.hp.max(0);
    let armor_val = combat.armor.max(0);
    let hp_cls = if hp_val <= 30 {
        "pbhud-chara-hp low"
    } else {
        "pbhud-chara-hp"
    };
    let pose_cls = if combat.kcc.crouching {
        "pbhud-chara-pose crouch"
    } else {
        "pbhud-chara-pose"
    };

    let s_idx = combat.active_slot.min(4);
    let slot_rt = &combat.slots[s_idx];
    let spec = weapon_db.get_or_default(slot_rt.weapon_id, s_idx);
    let ammo_str = if spec.is_melee() {
        "MELEE".to_string()
    } else if s_idx >= 3 {
        format!("{:03}", slot_rt.clip)
    } else {
        format!("{:03}/{:03}", slot_rt.clip, slot_rt.reserve)
    };
    let bullet_cells = slot_rt.clip.min(21) * 4;
    let bar_html = if spec.is_melee() || s_idx >= 3 {
        String::new()
    } else {
        format!(
            r#"<div class="pbhud-chara-bar-bg"></div><div class="pbhud-chara-bar-fill" style="width:{bullet_cells}px;"></div>"#
        )
    };
    let helmet_cls = if armor_val > 0 {
        "pbhud-chara-helmet"
    } else {
        "pbhud-chara-helmet lost"
    };
    let grenade_slot_html = if combat.slots[3].clip > 0 {
        r#"<div class="pbhud-chara-grenade"></div>"#
    } else {
        ""
    };

    // 8. Click-to-Play Pointer Lock bar
    let pointer_cta = if !pointer_locked && !interactive_open {
        r#"<div class="pbhud-pointer-cta">
  <span style="font-size:12px;font-weight:700;color:#FDE68A;">Klik untuk mengunci bidik FPS</span>
  <button type="button" class="pbhud-btn primary" style="min-height:32px;padding:0 12px;font-size:12px;" data-act="hud_lock_pointer">Kunci Bidik</button>
  <button type="button" class="pbhud-btn" style="min-height:32px;padding:0 10px;font-size:12px;" data-act="hud_open_pause">Menu (Esc)</button>
</div>"#
    } else {
        ""
    };

    // 9. Radio menu & toast
    let radio_menu = if let Some(grp) = ui_state.radio_group {
        format!(
            r#"<div class="pbhud-radio-box"><strong>Radio Taktis:</strong><br/>[1] {}<br/>[2] {}<br/>[3] {}</div>"#,
            radio_label(grp, 1),
            radio_label(grp, 2),
            radio_label(grp, 3),
        )
    } else {
        String::new()
    };
    let radio_toast = if ui_state.radio_toast_timer > 0.01 && !ui_state.radio_toast.is_empty() {
        format!(
            r#"<div class="pbhud-radio-toast">{}</div>"#,
            esc_html(&ui_state.radio_toast)
        )
    } else {
        String::new()
    };

    // 10. Interactive Overlays
    let scoreboard_overlay = if hud.scoreboard_open {
        let mut rows = vec![format!(
            r#"<tr><td><strong>{}</strong> (Kamu)</td><td>{}</td><td class="pbhud-num">{}</td><td class="pbhud-num">{}</td><td class="pbhud-num">{}</td></tr>"#,
            "Prajurit Aktif",
            if room.local_team == 0 { "RED" } else { "BLUE" },
            hud.kills,
            hud.deaths,
            hud.headshots
        )];
        for a in avatars {
            rows.push(format!(
                r#"<tr><td>{}</td><td>{}</td><td class="pbhud-num">HP {}</td><td class="pbhud-num">-</td><td class="pbhud-num">-</td></tr>"#,
                esc_html(&a.name),
                if a.team == 0 { "RED" } else { "BLUE" },
                a.hp.max(0),
            ));
        }
        for b in bots {
            rows.push(format!(
                r#"<tr><td>{} <span style="color:#94B3C8;font-size:11px;">[BOT]</span></td><td>{}</td><td class="pbhud-num">HP {}</td><td class="pbhud-num">-</td><td class="pbhud-num">-</td></tr>"#,
                esc_html(&b.name),
                if b.team == 0 { "RED" } else { "BLUE" },
                b.hp.max(0),
            ));
        }
        format!(
            r#"<div class="pbhud-overlay"><div class="pbhud-card">
  <h3>Papan Skor Pertempuran</h3>
  <table class="pbhud-table">
    <thead><tr><th>Pemain</th><th>Tim</th><th class="pbhud-num">Kill / HP</th><th class="pbhud-num">Mati</th><th class="pbhud-num">HS</th></tr></thead>
    <tbody>{}</tbody>
  </table>
</div></div>"#,
            rows.join("")
        )
    } else {
        String::new()
    };

    let pause_overlay = if hud.pause_menu_open {
        let q_lbl = match gfx.quality {
            crate::engine::graphics::GraphicsQuality::Lite => "Lite",
            crate::engine::graphics::GraphicsQuality::Standar => "Standar",
            crate::engine::graphics::GraphicsQuality::Hd => "HD",
        };
        format!(
            r#"<div class="pbhud-overlay"><div class="pbhud-card pbhud-card-sm" style="display:flex;flex-direction:column;gap:10px;">
  <h3>Menu Pertempuran</h3>
  <button type="button" class="pbhud-btn primary" data-act="hud_resume">Lanjutkan Pertempuran</button>
  <button type="button" class="pbhud-btn" data-act="hud_open_respawn">Ganti Senjata Respawn (T)</button>
  <button type="button" class="pbhud-btn" data-act="hud_cycle_quality">Kualitas Grafis: {q_lbl}</button>
  <button type="button" class="pbhud-btn" data-act="hud_open_votekick">Vote Kick Pemain (F5)</button>
  <button type="button" class="pbhud-btn danger" data-act="hud_leave_match">Keluar Pertempuran</button>
</div></div>"#
        )
    } else {
        String::new()
    };

    let respawn_overlay = if hud.respawn_menu_open {
        let tab_idx = ui_state.respawn_slot_tab.min(4);
        let tabs = ["Utama", "Sekunder", "Pisau", "Granat", "Spesial"]
            .iter()
            .enumerate()
            .map(|(i, lbl)| {
                let cls = if i == tab_idx { "pbhud-btn primary" } else { "pbhud-btn" };
                format!(r#"<button type="button" class="{cls}" style="min-height:36px;padding:0 12px;" data-act="hud_respawn_tab" data-val="{i}">{lbl}</button>"#)
            })
            .collect::<Vec<_>>()
            .join("");

        let q = ui_state.respawn_search.trim().to_ascii_lowercase();
        let list_btns = weapon_db.sorted_ids_by_slot[tab_idx]
            .iter()
            .copied()
            .filter(|wid| {
                q.is_empty()
                    || weapon_db
                        .get(*wid)
                        .is_some_and(|s| s.name.to_ascii_lowercase().contains(&q))
            })
            .take(12)
            .filter_map(|wid| weapon_db.get(wid))
            .map(|sp| {
                format!(
                    r#"<button type="button" class="pbhud-btn" style="display:flex;justify-content:space-between;align-items:center;" data-act="hud_pick_weapon" data-val="{id}"><span>{nm}</span><span style="font-size:12px;color:#7DD3FC;">DMG {dmg:.0}</span></button>"#,
                    id = sp.id,
                    nm = esc_html(&sp.name),
                    dmg = sp.damage
                )
            })
            .collect::<Vec<_>>()
            .join("");

        format!(
            r#"<div class="pbhud-overlay"><div class="pbhud-card" style="display:flex;flex-direction:column;gap:10px;">
  <div style="display:flex;justify-content:space-between;align-items:center;">
    <h3 style="margin:0;">Pilih Senjata Respawn (A-Z)</h3>
    <button type="button" class="pbhud-btn" style="min-height:36px;" data-act="hud_close_respawn">Tutup</button>
  </div>
  <input class="neon-input" type="text" placeholder="Cari senjata (urutan A-Z)..." value="{sq}" data-bind="hud_respawn_search" />
  <div style="display:flex;gap:6px;flex-wrap:wrap;">{tabs}</div>
  <div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;max-height:320px;overflow-y:auto;">{list_btns}</div>
</div></div>"#,
            sq = esc_html(&ui_state.respawn_search),
        )
    } else {
        String::new()
    };

    let votekick_overlay = if hud.vote_kick_open {
        let targets = avatars
            .iter()
            .filter(|a| a.team == room.local_team && a.slot != room.local_slot as u16)
            .map(|a| {
                format!(
                    r#"<button type="button" class="pbhud-btn danger" data-act="hud_votekick_slot" data-val="{s}">Keluarkan {n} (Slot {s})</button>"#,
                    s = a.slot,
                    n = esc_html(&a.name)
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let body = if targets.is_empty() {
            r#"<p style="color:#94B3C8;margin:0;">Tidak ada rekan tim manusia yang bisa di-votekick saat ini.</p>"#.to_string()
        } else {
            targets
        };
        format!(
            r#"<div class="pbhud-overlay"><div class="pbhud-card pbhud-card-sm" style="display:flex;flex-direction:column;gap:10px;">
  <div style="display:flex;justify-content:space-between;align-items:center;">
    <h3 style="margin:0;">Vote Kick Pemain</h3>
    <button type="button" class="pbhud-btn" style="min-height:34px;" data-act="hud_close_votekick">Tutup</button>
  </div>
  {body}
</div></div>"#
        )
    } else {
        String::new()
    };

    format!(
        r#"<div id="pb-neon-hud" class="{root_cls}">
  {flash_html}
  {dmg_html}
  {scope_html}
  {crosshair_html}
  {enemy_tag_html}

  <div class="pbhud-dash">
    <div class="pbhud-dash-bg"></div>
    {plate_html}
    <div class="pbhud-dash-timerbox"></div>
    <div class="pbhud-dash-score-red">{red}</div>
    <div class="pbhud-dash-goal">{goal_str}</div>
    <div class="pbhud-dash-score-blue">{blue}</div>
    <div class="pbhud-dash-clock">{mm:02} : {ss:02}</div>
  </div>

  <div class="pbhud-c4-stack">
    {c4_banner_html}
    {c4_progress_html}
  </div>

  <div class="pbhud-radar">
    <div class="pbhud-radar-head"><span>{map_lbl}</span><span style="color:#22E5F5;">[T] Senjata</span></div>
    <div class="pbhud-radar-canvas" {radar_bg_style}>{radar_blips_html}</div>
  </div>

  <div class="pbhud-killfeed">{killfeed_html}</div>
  {banner_html}
  {pointer_cta}
  {radio_menu}
  {radio_toast}

  <div class="pbhud-chara-armor">Armor <strong>{armor_val}</strong> · [1-5] Slot · [R] Reload · [Tab] Skor · [Esc] Menu</div>

  <div class="pbhud-chara">
    <div class="pbhud-chara-frame"></div>
    <div class="{pose_cls}"></div>
    <div class="{helmet_cls}"></div>
    {grenade_slot_html}
    <div class="{hp_cls}">{hp_val:03}</div>
    <div class="pbhud-chara-wname">{wname}</div>
    <div class="pbhud-chara-ammo">{ammo_str}</div>
    {bar_html}
  </div>

  {scoreboard_overlay}
  {pause_overlay}
  {respawn_overlay}
  {votekick_overlay}
</div>"#,
        red = hud.red_score,
        blue = hud.blue_score,
        map_lbl = esc_html(&map_state.active_map_id.to_ascii_uppercase()),
        wname = esc_html(&spec.name),
    )
}

pub fn collect_radar_entities(
    bots_q: &bevy::prelude::Query<&LocalBotEntity>,
    avatars_q: &bevy::prelude::Query<&RemoteAvatar>,
) -> (Vec<HudBotView>, Vec<HudAvatarView>) {
    let bots = bots_q
        .iter()
        .map(|b| HudBotView {
            slot: b.slot,
            name: b.name.clone(),
            team: b.team,
            hp: b.hp,
            alive: b.alive,
            feet: b.kcc.feet,
        })
        .collect();
    let avatars = avatars_q
        .iter()
        .map(|a| HudAvatarView {
            slot: a.slot,
            name: a.name.clone(),
            team: a.team,
            hp: a.hp as i32,
            pos: a.last_pos,
        })
        .collect();
    (bots, avatars)
}

#[allow(dead_code)]
fn _keep_vec2_imported(_: Vec2) {}
