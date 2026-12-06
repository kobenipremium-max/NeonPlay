use bevy::prelude::*;
use bevy::ui::FocusPolicy;

use crate::state::{
    GraphicsHudSettings, GraphicsQuality, HudOffset, MobileHudLayout, SettingsTab,
};
use crate::ui::theme::{
    spawn_action_btn, spawn_badge, spawn_modal_backdrop, BtnStyle, TextFieldId, UiAction, UiDirty,
    ACCENT_CYAN, ACCENT_CYAN_SOFT, BG_CARD, BG_CARD_ALT, BG_SURFACE, BORDER_ACTIVE, BORDER_SUBTLE,
    SEM_AMBER, SEM_AMBER_SOFT, SEM_GREEN, SEM_GREEN_SOFT, SEM_RED, SEM_RED_SOFT, TEXT_MUTED,
    TEXT_PRIMARY,
};

#[derive(Component)]
pub struct HudDragPad {
    pub id: String,
    pub base_left_pct: f32,
    pub base_top_pct: f32,
}

#[derive(Resource, Default)]
pub struct HudDragState {
    pub active_id: Option<String>,
    pub last_cursor_pos: Vec2,
}

#[derive(Clone, Copy)]
struct HudPadMeta {
    id: &'static str,
    label: &'static str,
    base_left_pct: f32,
    base_top_pct: f32,
    size_px: f32,
}

const HUD_PAD_METAS: &[HudPadMeta] = &[
    HudPadMeta {
        id: "joy",
        label: "Analog Gerak",
        base_left_pct: 8.0,
        base_top_pct: 62.0,
        size_px: 108.0,
    },
    HudPadMeta {
        id: "fire",
        label: "Tembak",
        base_left_pct: 82.0,
        base_top_pct: 62.0,
        size_px: 96.0,
    },
    HudPadMeta {
        id: "aim",
        label: "Keker",
        base_left_pct: 73.0,
        base_top_pct: 52.0,
        size_px: 72.0,
    },
    HudPadMeta {
        id: "reload",
        label: "Isi Peluru",
        base_left_pct: 74.0,
        base_top_pct: 76.0,
        size_px: 70.0,
    },
    HudPadMeta {
        id: "jump",
        label: "Lompat",
        base_left_pct: 88.0,
        base_top_pct: 46.0,
        size_px: 68.0,
    },
    HudPadMeta {
        id: "crouch",
        label: "Jongkok",
        base_left_pct: 88.0,
        base_top_pct: 79.0,
        size_px: 68.0,
    },
    HudPadMeta {
        id: "swap",
        label: "Ganti Senjata",
        base_left_pct: 46.0,
        base_top_pct: 82.0,
        size_px: 88.0,
    },
    HudPadMeta {
        id: "grenade",
        label: "Granat",
        base_left_pct: 62.0,
        base_top_pct: 78.0,
        size_px: 68.0,
    },
];

pub fn build_settings_overlay(parent: &mut ChildBuilder<'_>, settings: &GraphicsHudSettings) {
    if settings.hud_editor_open {
        build_hud_editor_overlay(parent, settings);
        return;
    }
    if !settings.settings_open {
        return;
    }

    spawn_modal_backdrop(parent, 780.0, |m| {
        m.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|hdr| {
            hdr.spawn((
                Text::new("Pengaturan Grafis, Kontrol & Cache Aset"),
                TextFont {
                    font_size: 26.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
            spawn_action_btn(
                hdr,
                "Tutup",
                UiAction::OpenSettings(false),
                BtnStyle::Secondary,
                None,
            );
        });

        // Tabs
        m.spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(8.0),
            row_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|tabs| {
            for (t, lbl) in [
                (SettingsTab::Control, "Kontrol & Sensitivitas"),
                (SettingsTab::Video, "Grafis & Kecerahan"),
                (SettingsTab::Audio, "Audio"),
                (SettingsTab::Hud, "Tata Letak HUD"),
                (SettingsTab::Cache, "Manajer Aset & Cache"),
            ] {
                spawn_action_btn(
                    tabs,
                    lbl,
                    UiAction::SetSettingsTab(t),
                    if settings.settings_tab == t {
                        BtnStyle::Primary
                    } else {
                        BtnStyle::Secondary
                    },
                    None,
                );
            }
        });

        if let Some(msg) = &settings.status_msg {
            m.spawn((
                Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(10.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(ACCENT_CYAN_SOFT),
                BorderColor(ACCENT_CYAN),
                BorderRadius::all(Val::Px(8.0)),
            ))
            .with_children(|b| {
                b.spawn((
                    Text::new(msg),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
            });
        }

        match settings.settings_tab {
            SettingsTab::Control => {
                build_stepper_row(
                    m,
                    "Sensitivitas Mouse",
                    &format!("{:.2}x", settings.mouse_sensitivity),
                    UiAction::StepMouseSens(-0.05),
                    UiAction::StepMouseSens(0.05),
                );
                build_stepper_row(
                    m,
                    "Sensitivitas Giroskop",
                    &format!("{:.2}x", settings.gyro_sensitivity),
                    UiAction::StepGyroSens(-0.10),
                    UiAction::StepGyroSens(0.10),
                );
                spawn_action_btn(
                    m,
                    "Simpan Kontrol",
                    UiAction::SaveGraphicsSettings,
                    BtnStyle::Primary,
                    Some(180.0),
                );
            }
            SettingsTab::Video => {
                m.spawn((
                    Text::new("Kualitas Grafis 3D"),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_MUTED),
                ));
                m.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(10.0),
                    flex_wrap: FlexWrap::Wrap,
                    ..default()
                })
                .with_children(|qrow| {
                    for (q, lbl) in [
                        (GraphicsQuality::Lite, "Lite (Hemat Baterai / Cepat)"),
                        (GraphicsQuality::Standar, "Standar (Seimbang)"),
                        (GraphicsQuality::HD, "HD (Detail Maksimal)"),
                    ] {
                        spawn_action_btn(
                            qrow,
                            lbl,
                            UiAction::SetGraphicsQuality(q),
                            if settings.quality == q {
                                BtnStyle::Primary
                            } else {
                                BtnStyle::Secondary
                            },
                            None,
                        );
                    }
                });
                build_stepper_row(
                    m,
                    "Kecerahan Layar (pbBrightness)",
                    &format!("{}%", (settings.brightness * 100.0).round() as u32),
                    UiAction::StepBrightness(-0.05),
                    UiAction::StepBrightness(0.05),
                );
                spawn_action_btn(
                    m,
                    "Simpan Grafis",
                    UiAction::SaveGraphicsSettings,
                    BtnStyle::Primary,
                    Some(180.0),
                );
            }
            SettingsTab::Audio => {
                build_stepper_row(
                    m,
                    "Volume Utama",
                    &format!("{}%", (settings.master_volume * 100.0).round() as u32),
                    UiAction::StepMasterVolume(-0.05),
                    UiAction::StepMasterVolume(0.05),
                );
                spawn_action_btn(
                    m,
                    "Simpan Audio",
                    UiAction::SaveGraphicsSettings,
                    BtnStyle::Primary,
                    Some(180.0),
                );
            }
            SettingsTab::Hud => {
                m.spawn((
                    Text::new("Atur posisi, ukuran, dan transparansi tombol sentuh secara interaktif (Seret & Lepas)."),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_MUTED),
                ));
                spawn_action_btn(
                    m,
                    "Buka Editor HUD Interaktif",
                    UiAction::OpenHudEditor(true),
                    BtnStyle::Primary,
                    Some(240.0),
                );
            }
            SettingsTab::Cache => {
                m.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        ..default()
                    },
                    BackgroundColor(BG_CARD),
                    BorderColor(BORDER_SUBTLE),
                    BorderRadius::all(Val::Px(8.0)),
                ))
                .with_children(|c| {
                    c.spawn((
                        Text::new(format!("Penggunaan Cache Lokal: {}", settings.cache_stats.label)),
                        TextFont {
                            font_size: 16.0,
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));
                    c.spawn((
                        Text::new("Membersihkan cache akan menghapus berkas model, tekstur, audio tersimpan di perangkat ini agar aset terbaru dapat diunduh ulang."),
                        TextFont {
                            font_size: 14.0,
                            ..default()
                        },
                        TextColor(TEXT_MUTED),
                    ));
                    c.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(10.0),
                        ..default()
                    })
                    .with_children(|btns| {
                        spawn_action_btn(
                            btns,
                            "Periksa Ukuran Cache",
                            UiAction::RefreshCacheStats,
                            BtnStyle::Secondary,
                            None,
                        );
                        if settings.cache_stats.confirm_clear_armed {
                            spawn_action_btn(
                                btns,
                                "Batal",
                                UiAction::CancelClearCache,
                                BtnStyle::Secondary,
                                None,
                            );
                            spawn_action_btn(
                                btns,
                                "Konfirmasi: Hapus Semua Cache Sekarang",
                                UiAction::ArmOrConfirmClearCache,
                                BtnStyle::Danger,
                                None,
                            );
                        } else {
                            spawn_action_btn(
                                btns,
                                "Bersihkan Cache Total",
                                UiAction::ArmOrConfirmClearCache,
                                BtnStyle::Danger,
                                None,
                            );
                        }
                    });
                });
            }
        }
    });
}

fn build_stepper_row(
    parent: &mut ChildBuilder<'_>,
    label: &str,
    val_label: &str,
    minus: UiAction,
    plus: UiAction,
) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(12.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(BG_CARD),
            BorderColor(BORDER_SUBTLE),
            BorderRadius::all(Val::Px(8.0)),
        ))
        .with_children(|row| {
            row.spawn((
                Text::new(label),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
            row.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|ctrl| {
                spawn_action_btn(ctrl, "-", minus, BtnStyle::Secondary, Some(44.0));
                ctrl.spawn((
                    Text::new(val_label),
                    TextFont {
                        font_size: 16.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                spawn_action_btn(ctrl, "+", plus, BtnStyle::Secondary, Some(44.0));
            });
        });
}

fn build_hud_editor_overlay(parent: &mut ChildBuilder<'_>, settings: &GraphicsHudSettings) {
    let layout: &MobileHudLayout = &settings.mobile_hud_layout;
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.04, 0.09, 0.90)),
            FocusPolicy::Block,
        ))
        .with_children(|canvas| {
            // Draggable HUD elements
            for meta in HUD_PAD_METAS {
                let off = layout.offsets.get(meta.id).copied().unwrap_or(HudOffset {
                    x: 0.0,
                    y: 0.0,
                });
                let scale = layout
                    .scales
                    .get(meta.id)
                    .copied()
                    .unwrap_or(layout.scale)
                    .clamp(0.6, 1.6);
                let alpha = layout
                    .opacities
                    .get(meta.id)
                    .copied()
                    .unwrap_or(layout.opacity)
                    .clamp(0.25, 1.0);
                let sel = settings.hud_selected_id == meta.id;
                let sz = meta.size_px * scale;

                canvas
                    .spawn((
                        Button,
                        HudDragPad {
                            id: meta.id.to_string(),
                            base_left_pct: meta.base_left_pct,
                            base_top_pct: meta.base_top_pct,
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px((meta.base_left_pct * 12.8 + off.x).max(8.0)),
                            top: Val::Px((meta.base_top_pct * 7.2 + off.y).max(60.0)),
                            width: Val::Px(sz),
                            height: Val::Px(sz),
                            border: UiRect::all(Val::Px(if sel { 2.5 } else { 1.5 })),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.024, 0.714, 0.831, 0.25 * alpha)),
                        BorderColor(if sel { ACCENT_CYAN } else { BORDER_SUBTLE }),
                        BorderRadius::all(Val::Px(14.0)),
                    ))
                    .with_children(|pad| {
                        pad.spawn((
                            Text::new(meta.label),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(TEXT_PRIMARY),
                        ));
                    });
            }

            // Inspector panel (hidden automatically while settings.hud_dragging == true!)
            if !settings.hud_dragging {
                canvas
                    .spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(16.0),
                            top: Val::Px(16.0),
                            max_width: Val::Px(520.0),
                            padding: UiRect::all(Val::Px(14.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(10.0),
                            ..default()
                        },
                        BackgroundColor(BG_SURFACE),
                        BorderColor(BORDER_ACTIVE),
                        BorderRadius::all(Val::Px(12.0)),
                    ))
                    .with_children(|panel| {
                        panel
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|hdr| {
                                hdr.spawn((
                                    Text::new("Editor Tata Letak HUD Sentuh"),
                                    TextFont {
                                        font_size: 20.0,
                                        ..default()
                                    },
                                    TextColor(TEXT_PRIMARY),
                                ));
                                spawn_action_btn(
                                    hdr,
                                    if settings.hud_panel_collapsed {
                                        "Buka Panel"
                                    } else {
                                        "Perkecil"
                                    },
                                    UiAction::ToggleHudEditorCollapse,
                                    BtnStyle::Ghost,
                                    None,
                                );
                            });

                        if !settings.hud_panel_collapsed {
                            let sel_name = HUD_PAD_METAS
                                .iter()
                                .find(|m| m.id == settings.hud_selected_id)
                                .map(|m| m.label)
                                .unwrap_or("Tombol");
                            let sel_scale = layout
                                .scales
                                .get(&settings.hud_selected_id)
                                .copied()
                                .unwrap_or(layout.scale);
                            let sel_alpha = layout
                                .opacities
                                .get(&settings.hud_selected_id)
                                .copied()
                                .unwrap_or(layout.opacity);

                            panel.spawn((
                                Text::new(format!(
                                    "Seret tombol langsung di layar atau sesuaikan '{sel_name}' (Skala {sel_scale:.2}x · Opasitas {:.0}%)",
                                    sel_alpha * 100.0
                                )),
                                TextFont {
                                    font_size: 14.0,
                                    ..default()
                                },
                                TextColor(TEXT_MUTED),
                            ));

                            panel
                                .spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    flex_wrap: FlexWrap::Wrap,
                                    column_gap: Val::Px(8.0),
                                    row_gap: Val::Px(8.0),
                                    ..default()
                                })
                                .with_children(|ctrl| {
                                    spawn_action_btn(
                                        ctrl,
                                        "Ukuran -",
                                        UiAction::StepSelectedHudScale(-0.1),
                                        BtnStyle::Secondary,
                                        None,
                                    );
                                    spawn_action_btn(
                                        ctrl,
                                        "Ukuran +",
                                        UiAction::StepSelectedHudScale(0.1),
                                        BtnStyle::Secondary,
                                        None,
                                    );
                                    spawn_action_btn(
                                        ctrl,
                                        "Transparansi -",
                                        UiAction::StepSelectedHudAlpha(-0.1),
                                        BtnStyle::Secondary,
                                        None,
                                    );
                                    spawn_action_btn(
                                        ctrl,
                                        "Transparansi +",
                                        UiAction::StepSelectedHudAlpha(0.1),
                                        BtnStyle::Secondary,
                                        None,
                                    );
                                });
                        }

                        panel
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(8.0),
                                ..default()
                            })
                            .with_children(|acts| {
                                spawn_action_btn(
                                    acts,
                                    if settings.hud_reset_armed {
                                        "Konfirmasi Reset Default"
                                    } else {
                                        "Reset Default"
                                    },
                                    UiAction::ResetHudLayout,
                                    BtnStyle::Danger,
                                    None,
                                );
                                spawn_action_btn(
                                    acts,
                                    "Selesai & Tutup",
                                    UiAction::OpenHudEditor(false),
                                    BtnStyle::Secondary,
                                    None,
                                );
                                spawn_action_btn(
                                    acts,
                                    "Simpan Tata Letak",
                                    UiAction::SaveHudLayout,
                                    BtnStyle::Primary,
                                    None,
                                );
                            });
                    });
            }
        });
    let _ = (
        BG_CARD_ALT,
        SEM_AMBER,
        SEM_AMBER_SOFT,
        SEM_GREEN,
        SEM_GREEN_SOFT,
        SEM_RED,
        SEM_RED_SOFT,
        TextFieldId::ShopSearch,
    );
}

pub fn handle_hud_editor_drag(
    mouse_btn: Res<ButtonInput<MouseButton>>,
    mut cursor_ev: EventReader<CursorMoved>,
    mut drag_state: ResMut<HudDragState>,
    mut settings: ResMut<GraphicsHudSettings>,
    mut dirty: ResMut<UiDirty>,
    mut pad_q: Query<(&HudDragPad, &Interaction, &mut Node)>,
) {
    if !settings.hud_editor_open {
        drag_state.active_id = None;
        settings.hud_dragging = false;
        cursor_ev.clear();
        return;
    }

    if mouse_btn.just_pressed(MouseButton::Left) {
        for (pad, interaction, _) in &pad_q {
            if *interaction == Interaction::Pressed || *interaction == Interaction::Hovered {
                drag_state.active_id = Some(pad.id.clone());
                settings.hud_selected_id = pad.id.clone();
                settings.hud_dragging = true;
                dirty.mark();
                break;
            }
        }
    }

    let mut delta = Vec2::ZERO;
    for ev in cursor_ev.read() {
        if drag_state.last_cursor_pos != Vec2::ZERO {
            delta += ev.position - drag_state.last_cursor_pos;
        }
        drag_state.last_cursor_pos = ev.position;
    }

    if let Some(active_id) = drag_state.active_id.as_ref() {
        if mouse_btn.pressed(MouseButton::Left) && delta.length_squared() > 0.0 {
            let entry = settings
                .mobile_hud_layout
                .offsets
                .entry(active_id.clone())
                .or_insert(HudOffset { x: 0.0, y: 0.0 });
            entry.x = (entry.x + delta.x).clamp(-500.0, 500.0);
            entry.y = (entry.y + delta.y).clamp(-350.0, 350.0);
            let off_x = entry.x;
            let off_y = entry.y;
            for (pad, _, mut node) in &mut pad_q {
                if &pad.id == active_id {
                    node.left = Val::Px((pad.base_left_pct * 12.8 + off_x).max(8.0));
                    node.top = Val::Px((pad.base_top_pct * 7.2 + off_y).max(60.0));
                }
            }
        } else if mouse_btn.just_released(MouseButton::Left) {
            drag_state.active_id = None;
            settings.hud_dragging = false;
            dirty.mark();
        }
    }
}
