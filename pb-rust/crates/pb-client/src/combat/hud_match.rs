use bevy::prelude::*;

use crate::config::ClientBootConfig;
use crate::engine::audio::{MatchAudioBank, play_radio_sfx};
use crate::engine::character::{CrosshairEnemyTarget, RemoteAvatar};
use crate::engine::graphics::GraphicsRuntimeState;
use crate::engine::map_loader::MapRuntimeState;
use crate::net::MatchNetClient;
use crate::state::{AppScreen, GraphicsHudSettings, MatchHudState, RoomState};

use super::local_bots::LocalBotEntity;
use super::projectiles::{BombInteractionKind, BombModeState};
use super::shaders::{GlacierNeonMaterialHandles, KillBannerFeedState, WeaponTheme};
use super::weapons::{
    CombatWorldEntity, EquippedSlotRuntime, PlayerCombatState, ViewmodelPool, WeaponDbRes,
    ensure_slot_weapon_pooled,
};
use crate::engine::graphics::MatchPlayerCamera;

// ---------------------------------------------------------------------------
// Crosshair Palette (11 PB Colors + CrossDot Red Dot Preserved)
// ---------------------------------------------------------------------------

pub const CROSSHAIR_COLORS: &[Color] = &[
    Color::srgb(0.18, 0.96, 0.36), // 0: PB Classic Green
    Color::srgb(0.02, 0.71, 0.83), // 1: Calm Cyan
    Color::srgb(1.00, 1.00, 1.00), // 2: White
    Color::srgb(0.98, 0.80, 0.08), // 3: Amber Gold
    Color::srgb(0.95, 0.22, 0.22), // 4: Crimson Red
    Color::srgb(0.22, 0.65, 1.00), // 5: Sky Blue
    Color::srgb(1.00, 0.36, 0.78), // 6: Neon Pink
    Color::srgb(0.68, 0.96, 0.18), // 7: Lime
    Color::srgb(0.98, 0.45, 0.09), // 8: Orange
    Color::srgb(0.65, 0.42, 0.98), // 9: Violet
    Color::srgb(0.60, 0.95, 0.95), // 10: Glacier Ice
];

// ---------------------------------------------------------------------------
// Marker Components & Cached Dirty State
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct MatchHudRoot;

#[derive(Component)]
pub struct CrosshairArm {
    pub dir: Vec2,
}

#[derive(Component)]
pub struct CrosshairCenterDot;

#[derive(Component)]
pub struct CrosshairRingMarker;

#[derive(Component)]
pub struct HitmarkerTick;

#[derive(Component)]
pub struct SniperScopeOverlay;

#[derive(Component)]
pub struct FlashBlindOverlay;

#[derive(Component)]
pub struct DamageDirOverlay;

#[derive(Component)]
pub struct HpValueText;

#[derive(Component)]
pub struct ArmorValueText;

#[derive(Component)]
pub struct AmmoValueText;

#[derive(Component)]
pub struct WeaponNameText;

#[derive(Component)]
pub struct ScoreRedText;

#[derive(Component)]
pub struct ScoreBlueText;

#[derive(Component)]
pub struct RoundTimerText;

#[derive(Component)]
pub struct C4BannerNode;

#[derive(Component)]
pub struct C4BannerText;

#[derive(Component)]
pub struct C4ProgressBarNode;

#[derive(Component)]
pub struct C4ProgressFillNode;

#[derive(Component)]
pub struct C4ProgressLabelText;

#[derive(Component)]
pub struct KillBannerCardNode;

#[derive(Component)]
pub struct KillBannerTitleText;

#[derive(Component)]
pub struct KillFeedSlotNode(pub usize);

#[derive(Component)]
pub struct KillFeedSlotText(pub usize);

#[derive(Component)]
pub struct RadarMinimapContainer;

#[derive(Component)]
pub struct RadarBlip {
    pub idx: usize,
}

#[derive(Component)]
pub struct ScoreboardOverlayNode;

#[derive(Component)]
pub struct ScoreboardBodyText;

#[derive(Component)]
pub struct PauseMenuOverlayNode;

#[derive(Component)]
pub struct RespawnOverlayNode;

#[derive(Component)]
pub struct RespawnSearchText;

#[derive(Component)]
pub struct RespawnSlotTabBtn(pub usize);

#[derive(Component)]
pub struct RespawnWeaponBtn(pub usize);

#[derive(Component)]
pub struct RespawnWeaponBtnLabel(pub usize);

#[derive(Component)]
pub struct RadioMenuNode;

#[derive(Component)]
pub struct RadioMenuText;

#[derive(Component)]
pub struct RadioToastText;

#[derive(Component)]
pub struct VoteKickOverlayNode;

#[derive(Component)]
pub struct VoteKickTargetBtn(pub usize);

#[derive(Component)]
pub struct VoteKickTargetLabel(pub usize);

#[derive(Component)]
pub enum PauseAction {
    Resume,
    OpenRespawn,
    CycleQuality,
    OpenVoteKick,
    LeaveMatch,
}

#[derive(Resource, Default)]
pub struct MatchOverlayUiState {
    pub radio_group: Option<u8>,
    pub radio_toast: String,
    pub radio_toast_timer: f32,
    pub respawn_slot_tab: usize,
    pub respawn_search: String,
    pub respawn_visible_ids: Vec<u32>,
    pub vote_kick_slots: Vec<(u8, String)>,
    pub radar_timer: f32,
    // Dirty-checked values
    pub last_hp: i32,
    pub last_armor: i32,
    pub last_clip: u32,
    pub last_reserve: u32,
    pub last_wid: u32,
    pub last_red: u32,
    pub last_blue: u32,
    pub last_timer_sec: i32,
}

const RESPAWN_LIST_CAP: usize = 8;
const RADAR_BLIP_CAP: usize = 20;

// ---------------------------------------------------------------------------
// Build Match HUD Tree on Match Enter
// ---------------------------------------------------------------------------

pub fn setup_match_hud(
    mut commands: Commands,
    mut ui_state: ResMut<MatchOverlayUiState>,
    room: Res<RoomState>,
) {
    *ui_state = MatchOverlayUiState {
        last_hp: -1,
        last_armor: -1,
        last_clip: u32::MAX,
        last_reserve: u32::MAX,
        last_wid: u32::MAX,
        last_red: u32::MAX,
        last_blue: u32::MAX,
        last_timer_sec: -1,
        ..default()
    };
    if cfg!(target_arch = "wasm32") {
        // Pure Rust WASM DOM HUD (`ui_dom::match_hud`) renders the PB Neon In-Match HUD cleanly over WebGL2.
        return;
    }

    let bg_card = Color::srgba(0.043, 0.067, 0.125, 0.86);
    let accent_cyan = Color::srgb(0.024, 0.714, 0.831);
    let border_subtle = Color::srgba(0.58, 0.64, 0.72, 0.25);

    commands
        .spawn((
            CombatWorldEntity,
            MatchHudRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                ..default()
            },
            ZIndex(20),
        ))
        .with_children(|root| {
            // 1. Flashbang & Damage Vignette Overlays
            root.spawn((
                FlashBlindOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.0)),
                Visibility::Hidden,
                ZIndex(45),
            ));
            root.spawn((
                DamageDirOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    border: UiRect::all(Val::Px(12.0)),
                    ..default()
                },
                BorderColor(Color::srgba(0.95, 0.15, 0.15, 0.0)),
                Visibility::Hidden,
                ZIndex(40),
            ));

            // 2. Sniper Scope Overlay (vignette + crisp reticle lines)
            root.spawn((
                SniperScopeOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.42)),
                Visibility::Hidden,
                ZIndex(15),
            ))
            .with_children(|scope| {
                // Horizontal line
                scope.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Px(2.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.05, 0.05, 0.9)),
                ));
                // Vertical line
                scope.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Px(2.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.05, 0.05, 0.9)),
                ));
                // Center red pinpoint
                scope.spawn((
                    Node {
                        width: Val::Px(6.0),
                        height: Val::Px(6.0),
                        ..default()
                    },
                    BorderRadius::all(Val::Px(3.0)),
                    BackgroundColor(Color::srgb(0.98, 0.15, 0.15)),
                ));
            });

            // 3. Dynamic Crosshair + CrossDot Red Dot + Hitmarker
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                ZIndex(30),
            ))
            .with_children(|ch| {
                // 4 arms (Up, Down, Left, Right)
                for (dx, dy, w, h) in [
                    (0.0, -1.0, 2.0, 10.0),
                    (0.0, 1.0, 2.0, 10.0),
                    (-1.0, 0.0, 10.0, 2.0),
                    (1.0, 0.0, 10.0, 2.0),
                ] {
                    ch.spawn((
                        CrosshairArm {
                            dir: Vec2::new(dx, dy),
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Px(w),
                            height: Val::Px(h),
                            ..default()
                        },
                        BackgroundColor(CROSSHAIR_COLORS[0]),
                    ));
                }
                // Center Dot (CrossDot keeps RED DOT!)
                ch.spawn((
                    CrosshairCenterDot,
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Px(4.0),
                        height: Val::Px(4.0),
                        ..default()
                    },
                    BorderRadius::all(Val::Px(2.0)),
                    BackgroundColor(Color::srgb(0.95, 0.16, 0.16)),
                ));
                // Circle crosshair ring
                ch.spawn((
                    CrosshairRingMarker,
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Px(22.0),
                        height: Val::Px(22.0),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BorderRadius::all(Val::Px(11.0)),
                    BorderColor(CROSSHAIR_COLORS[0]),
                    Visibility::Hidden,
                ));
                // 4 Hitmarker diagonal ticks
                for (ox, oy) in [(-11.0, -11.0), (9.0, -11.0), (-11.0, 9.0), (9.0, 9.0)] {
                    ch.spawn((
                        HitmarkerTick,
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Px(5.0),
                            height: Val::Px(2.5),
                            margin: UiRect {
                                left: Val::Px(ox),
                                top: Val::Px(oy),
                                ..default()
                            },
                            ..default()
                        },
                        BackgroundColor(Color::srgb(1.0, 0.85, 0.2)),
                        Visibility::Hidden,
                    ));
                }
            });

            // 4. Top-Left 10 Hz Radar Minimap + Map Name
            root.spawn((
                RadarMinimapContainer,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(16.0),
                    top: Val::Px(16.0),
                    width: Val::Px(156.0),
                    height: Val::Px(156.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.11, 0.78)),
                BorderColor(Color::srgba(0.024, 0.714, 0.831, 0.45)),
                BorderRadius::all(Val::Px(6.0)),
            ))
            .with_children(|rad| {
                // Cross lines
                rad.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(77.5),
                        top: Val::Px(0.0),
                        width: Val::Px(1.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.12)),
                ));
                rad.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(77.5),
                        width: Val::Percent(100.0),
                        height: Val::Px(1.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.12)),
                ));
                // Map label header
                rad.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(6.0),
                        top: Val::Px(4.0),
                        ..default()
                    },
                    Text::new(crate::config::label_for_map(
                        crate::state::catalog_data::map_slug_by_id(room.map_id),
                    )),
                    TextFont {
                        font_size: 12.0,
                        ..default()
                    },
                    TextColor(Color::srgba(0.85, 0.92, 0.98, 0.85)),
                ));
                // Pre-allocated radar blips
                for i in 0..RADAR_BLIP_CAP {
                    rad.spawn((
                        RadarBlip { idx: i },
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Px(7.0),
                            height: Val::Px(7.0),
                            ..default()
                        },
                        BorderRadius::all(Val::Px(4.0)),
                        BackgroundColor(Color::WHITE),
                        Visibility::Hidden,
                    ));
                }
            });

            // 5. Top-Center Scoreboard Bar + C4 LCD Timer
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(14.0),
                    left: Val::Percent(50.0),
                    margin: UiRect::left(Val::Px(-145.0)),
                    width: Val::Px(290.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(6.0),
                    ..default()
                },
            ))
            .with_children(|top| {
                top.spawn((
                    Node {
                        width: Val::Px(290.0),
                        height: Val::Px(48.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        padding: UiRect::horizontal(Val::Px(14.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(bg_card),
                    BorderColor(border_subtle),
                    BorderRadius::all(Val::Px(8.0)),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        ScoreRedText,
                        Text::new("0"),
                        TextFont {
                            font_size: 24.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.96, 0.30, 0.28)),
                    ));
                    bar.spawn((
                        RoundTimerText,
                        Text::new("03:00"),
                        TextFont {
                            font_size: 20.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                    bar.spawn((
                        ScoreBlueText,
                        Text::new("0"),
                        TextFont {
                            font_size: 24.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.24, 0.72, 0.98)),
                    ));
                });

                // C4 LCD Banner (hidden unless planted)
                top.spawn((
                    C4BannerNode,
                    Node {
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.65, 0.08, 0.08, 0.9)),
                    BorderColor(Color::srgb(1.0, 0.42, 0.35)),
                    BorderRadius::all(Val::Px(6.0)),
                    Visibility::Hidden,
                ))
                .with_children(|c4b| {
                    c4b.spawn((
                        C4BannerText,
                        Text::new("C4 TERPASANG  42.0d"),
                        TextFont {
                            font_size: 16.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });

                // Glacier/Neon Weapon-Exclusive Kill Banner
                top.spawn((
                    KillBannerCardNode,
                    Node {
                        margin: UiRect::top(Val::Px(10.0)),
                        padding: UiRect::axes(Val::Px(22.0), Val::Px(8.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(bg_card),
                    BorderColor(accent_cyan),
                    BorderRadius::all(Val::Px(8.0)),
                    Visibility::Hidden,
                ))
                .with_children(|kb| {
                    kb.spawn((
                        KillBannerTitleText,
                        Text::new("HEADSHOT"),
                        TextFont {
                            font_size: 24.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });
            });

            // 6. Top-Right Weapon-Exclusive Kill Feed (5 slots)
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(16.0),
                    right: Val::Px(16.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: Val::Px(4.0),
                    ..default()
                },
            ))
            .with_children(|feed_col| {
                for i in 0..5 {
                    feed_col
                        .spawn((
                            KillFeedSlotNode(i),
                            Node {
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                                border: UiRect::left(Val::Px(3.0)),
                                ..default()
                            },
                            BackgroundColor(bg_card),
                            BorderColor(accent_cyan),
                            BorderRadius::all(Val::Px(4.0)),
                            Visibility::Hidden,
                        ))
                        .with_children(|row| {
                            row.spawn((
                                KillFeedSlotText(i),
                                Text::new(""),
                                TextFont {
                                    font_size: 14.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                }
            });

            // 7. Bottom-Left HP & Armor Panel (UI-RULES.md: >=14px label, ~28px metric)
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(18.0),
                    bottom: Val::Px(18.0),
                    padding: UiRect::axes(Val::Px(16.0), Val::Px(12.0)),
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(24.0),
                    border: UiRect::left(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(bg_card),
                BorderColor(accent_cyan),
                BorderRadius::all(Val::Px(8.0)),
            ))
            .with_children(|vitals| {
                vitals
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        ..default()
                    })
                    .with_children(|col| {
                        col.spawn((
                            Text::new("DARAH"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.68, 0.75, 0.84)),
                        ));
                        col.spawn((
                            HpValueText,
                            Text::new("100"),
                            TextFont {
                                font_size: 28.0,
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
                vitals
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        ..default()
                    })
                    .with_children(|col| {
                        col.spawn((
                            Text::new("PELINDUNG"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.68, 0.75, 0.84)),
                        ));
                        col.spawn((
                            ArmorValueText,
                            Text::new("100"),
                            TextFont {
                                font_size: 28.0,
                                ..default()
                            },
                            TextColor(accent_cyan),
                        ));
                    });
            });

            // 8. Bottom-Right Weapon Name & Ammo Panel
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(18.0),
                    bottom: Val::Px(18.0),
                    padding: UiRect::axes(Val::Px(16.0), Val::Px(12.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    border: UiRect::right(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(bg_card),
                BorderColor(accent_cyan),
                BorderRadius::all(Val::Px(8.0)),
            ))
            .with_children(|ammo| {
                ammo.spawn((
                    WeaponNameText,
                    Text::new("AUG A3 Glacier"),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.75, 0.88, 0.96)),
                ));
                ammo.spawn((
                    AmmoValueText,
                    Text::new("45 / 270"),
                    TextFont {
                        font_size: 28.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });

            // 9. C4 Plant/Defuse Hold Bar (Center-bottom)
            root.spawn((
                C4ProgressBarNode,
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(110.0),
                    left: Val::Percent(50.0),
                    margin: UiRect::left(Val::Px(-140.0)),
                    width: Val::Px(280.0),
                    padding: UiRect::all(Val::Px(10.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(bg_card),
                BorderColor(accent_cyan),
                BorderRadius::all(Val::Px(8.0)),
                Visibility::Hidden,
            ))
            .with_children(|c4p| {
                c4p.spawn((
                    C4ProgressLabelText,
                    Text::new("Memasang C4..."),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
                c4p.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(10.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14)),
                    BorderRadius::all(Val::Px(5.0)),
                ))
                .with_children(|track| {
                    track.spawn((
                        C4ProgressFillNode,
                        Node {
                            width: Val::Percent(0.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.95, 0.25, 0.25)),
                        BorderRadius::all(Val::Px(5.0)),
                    ));
                });
            });

            // 10. Radio Menu & Toast (Left-center)
            root.spawn((
                RadioMenuNode,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(18.0),
                    top: Val::Px(190.0),
                    padding: UiRect::all(Val::Px(12.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(bg_card),
                BorderColor(accent_cyan),
                BorderRadius::all(Val::Px(8.0)),
                Visibility::Hidden,
            ))
            .with_children(|r| {
                r.spawn((
                    RadioMenuText,
                    Text::new("Radio [1-3]:"),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });

            root.spawn((
                RadioToastText,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(18.0),
                    bottom: Val::Px(112.0),
                    ..default()
                },
                Text::new(""),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(Color::srgb(0.32, 0.92, 0.98)),
            ));

            // 11. Tab Scoreboard Overlay
            root.spawn((
                ScoreboardOverlayNode,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(640.0),
                    left: Val::Percent(50.0),
                    top: Val::Px(96.0),
                    margin: UiRect::left(Val::Px(-320.0)),
                    padding: UiRect::all(Val::Px(20.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.12, 0.94)),
                BorderColor(accent_cyan),
                BorderRadius::all(Val::Px(10.0)),
                Visibility::Hidden,
                ZIndex(55),
            ))
            .with_children(|sb| {
                sb.spawn((
                    Text::new("PAPAN SKOR PERTANDINGAN"),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(accent_cyan),
                ));
                sb.spawn((
                    ScoreboardBodyText,
                    Text::new(""),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });

            // 12. Respawn Weapon Switcher (`T`) with Search + A-Z Deterministic List
            root.spawn((
                RespawnOverlayNode,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(580.0),
                    left: Val::Percent(50.0),
                    top: Val::Px(72.0),
                    margin: UiRect::left(Val::Px(-290.0)),
                    padding: UiRect::all(Val::Px(18.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.12, 0.96)),
                BorderColor(accent_cyan),
                BorderRadius::all(Val::Px(10.0)),
                Visibility::Hidden,
                ZIndex(60),
            ))
            .with_children(|rw| {
                rw.spawn((
                    Text::new("Ganti Senjata [T]  (Ketik untuk mencari, A-Z)"),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
                rw.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(44.0),
                        padding: UiRect::horizontal(Val::Px(12.0)),
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.12, 0.22, 0.95)),
                    BorderColor(accent_cyan),
                    BorderRadius::all(Val::Px(6.0)),
                ))
                .with_children(|sbox| {
                    sbox.spawn((
                        RespawnSearchText,
                        Text::new("Cari senjata: (semua A-Z)"),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.85, 0.92, 0.98)),
                    ));
                });

                // Slot tabs (`Utama`, `Sekunder`, `Jarak Dekat`, `Granat`, `Spesial`)
                rw.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|tabs| {
                    for (idx, lbl) in ["Utama", "Sekunder", "Pisau", "Granat", "Spesial"]
                        .iter()
                        .enumerate()
                    {
                        tabs.spawn((
                            Button,
                            RespawnSlotTabBtn(idx),
                            Node {
                                height: Val::Px(44.0),
                                padding: UiRect::horizontal(Val::Px(12.0)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.11, 0.16, 0.26, 0.95)),
                            BorderRadius::all(Val::Px(6.0)),
                        ))
                        .with_child((
                            Text::new(*lbl),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    }
                });

                for idx in 0..RESPAWN_LIST_CAP {
                    rw.spawn((
                        Button,
                        RespawnWeaponBtn(idx),
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(44.0),
                            padding: UiRect::horizontal(Val::Px(14.0)),
                            align_items: AlignItems::Center,
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.08, 0.11, 0.20, 0.95)),
                        BorderColor(border_subtle),
                        BorderRadius::all(Val::Px(6.0)),
                    ))
                    .with_child((
                        RespawnWeaponBtnLabel(idx),
                        Text::new(""),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                }
            });

            // 13. Esc Pause Menu
            root.spawn((
                PauseMenuOverlayNode,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(360.0),
                    left: Val::Percent(50.0),
                    top: Val::Px(120.0),
                    margin: UiRect::left(Val::Px(-180.0)),
                    padding: UiRect::all(Val::Px(20.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.12, 0.96)),
                BorderColor(accent_cyan),
                BorderRadius::all(Val::Px(10.0)),
                Visibility::Hidden,
                ZIndex(70),
            ))
            .with_children(|pm| {
                pm.spawn((
                    Text::new("MENU PERTANDINGAN"),
                    TextFont {
                        font_size: 22.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
                for (action, label, is_primary) in [
                    (PauseAction::Resume, "Lanjutkan Pertandingan", true),
                    (PauseAction::OpenRespawn, "Ganti Senjata [T]", false),
                    (PauseAction::CycleQuality, "Ubah Kualitas Grafis", false),
                    (PauseAction::OpenVoteKick, "Vote Kick Pemain", false),
                    (PauseAction::LeaveMatch, "Keluar dari Pertandingan", false),
                ] {
                    let bg = if is_primary {
                        accent_cyan
                    } else {
                        Color::srgba(0.11, 0.15, 0.25, 0.95)
                    };
                    let fg = if is_primary {
                        Color::srgb(0.03, 0.05, 0.09)
                    } else {
                        Color::WHITE
                    };
                    pm.spawn((
                        Button,
                        action,
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(46.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(bg),
                        BorderRadius::all(Val::Px(8.0)),
                    ))
                    .with_child((
                        Text::new(label),
                        TextFont {
                            font_size: 16.0,
                            ..default()
                        },
                        TextColor(fg),
                    ));
                }
            });

            // 14. Vote Kick Overlay
            root.spawn((
                VoteKickOverlayNode,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(400.0),
                    left: Val::Percent(50.0),
                    top: Val::Px(120.0),
                    margin: UiRect::left(Val::Px(-200.0)),
                    padding: UiRect::all(Val::Px(18.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.12, 0.96)),
                BorderColor(Color::srgb(0.95, 0.35, 0.35)),
                BorderRadius::all(Val::Px(10.0)),
                Visibility::Hidden,
                ZIndex(75),
            ))
            .with_children(|vk| {
                vk.spawn((
                    Text::new("VOTE KICK PEMAIN"),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
                for idx in 0..8 {
                    vk.spawn((
                        Button,
                        VoteKickTargetBtn(idx),
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(44.0),
                            padding: UiRect::horizontal(Val::Px(12.0)),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.11, 0.15, 0.25, 0.95)),
                        BorderRadius::all(Val::Px(6.0)),
                    ))
                    .with_child((
                        VoteKickTargetLabel(idx),
                        Text::new(""),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                }
            });
        });

}

// ---------------------------------------------------------------------------
// Match HUD Update System (Dirty-Checked Text, 10 Hz Radar, Overlays)
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
#[derive(bevy::ecs::system::SystemParam)]
pub struct HudUpdateInput<'w> {
    time: Res<'w, Time>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    boot: Res<'w, ClientBootConfig>,
    asset_server: Res<'w, AssetServer>,
    room: Res<'w, RoomState>,
    settings: Res<'w, GraphicsHudSettings>,
    weapon_db: Res<'w, WeaponDbRes>,
    banners: Res<'w, KillBannerFeedState>,
    bomb: Res<'w, BombModeState>,
    map_state: Res<'w, MapRuntimeState>,
    crosshair_target: Res<'w, CrosshairEnemyTarget>,
    ext_handles: Option<Res<'w, GlacierNeonMaterialHandles>>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct HudUpdateState<'w> {
    gfx: ResMut<'w, GraphicsRuntimeState>,
    hud: ResMut<'w, MatchHudState>,
    ui_state: ResMut<'w, MatchOverlayUiState>,
    combat: ResMut<'w, PlayerCombatState>,
    pool: ResMut<'w, ViewmodelPool>,
    audio_bank: ResMut<'w, MatchAudioBank>,
    net: ResMut<'w, MatchNetClient>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    next_screen: ResMut<'w, NextState<AppScreen>>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct HudSceneQueries<'w, 's> {
    avatars_q: Query<'w, 's, &'static RemoteAvatar>,
    bots_q: Query<'w, 's, &'static LocalBotEntity>,
    cam_q: Query<'w, 's, Entity, With<MatchPlayerCamera>>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct HudCrosshairUi<'w, 's> {
    #[allow(clippy::type_complexity)]
    set: ParamSet<
        'w,
        's,
        (
            ParamSet<
                'w,
                's,
                (
                    Query<'w, 's, &'static mut Text, With<HpValueText>>,
                    Query<'w, 's, &'static mut Text, With<ArmorValueText>>,
                    Query<'w, 's, &'static mut Text, With<AmmoValueText>>,
                    Query<'w, 's, &'static mut Text, With<WeaponNameText>>,
                    Query<'w, 's, &'static mut Text, With<ScoreRedText>>,
                    Query<'w, 's, &'static mut Text, With<ScoreBlueText>>,
                    Query<'w, 's, &'static mut Text, With<RoundTimerText>>,
                ),
            >,
            Query<
                'w,
                's,
                (
                    &'static CrosshairArm,
                    &'static mut Node,
                    &'static mut BackgroundColor,
                    &'static mut Visibility,
                ),
            >,
            Query<'w, 's, (&'static mut BackgroundColor, &'static mut Visibility), With<CrosshairCenterDot>>,
            Query<'w, 's, (&'static mut BorderColor, &'static mut Visibility), With<CrosshairRingMarker>>,
            Query<'w, 's, (&'static mut BackgroundColor, &'static mut Visibility), With<HitmarkerTick>>,
            Query<'w, 's, &'static mut Visibility, With<SniperScopeOverlay>>,
            Query<'w, 's, (&'static mut BackgroundColor, &'static mut Visibility), With<FlashBlindOverlay>>,
            Query<'w, 's, (&'static mut BorderColor, &'static mut Visibility), With<DamageDirOverlay>>,
        ),
    >,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct HudOverlayUi<'w, 's> {
    #[allow(clippy::type_complexity)]
    set: ParamSet<
        'w,
        's,
        (
            ParamSet<
                'w,
                's,
                (
                    Query<'w, 's, (&'static mut Visibility, &'static mut BackgroundColor), With<C4BannerNode>>,
                    Query<'w, 's, &'static mut Text, With<C4BannerText>>,
                    Query<'w, 's, &'static mut Visibility, With<C4ProgressBarNode>>,
                    Query<'w, 's, &'static mut Node, With<C4ProgressFillNode>>,
                    Query<'w, 's, &'static mut Text, With<C4ProgressLabelText>>,
                ),
            >,
            ParamSet<
                'w,
                's,
                (
                    Query<'w, 's, (&'static mut Visibility, &'static mut BorderColor), With<KillBannerCardNode>>,
                    Query<'w, 's, &'static mut Text, With<KillBannerTitleText>>,
                    Query<'w, 's, (&'static KillFeedSlotNode, &'static mut Visibility, &'static mut BorderColor)>,
                    Query<'w, 's, (&'static KillFeedSlotText, &'static mut Text)>,
                ),
            >,
            Query<
                'w,
                's,
                (
                    &'static RadarBlip,
                    &'static mut Node,
                    &'static mut BackgroundColor,
                    &'static mut Visibility,
                ),
            >,
            ParamSet<
                'w,
                's,
                (
                    Query<'w, 's, &'static mut Visibility, With<ScoreboardOverlayNode>>,
                    Query<'w, 's, &'static mut Text, With<ScoreboardBodyText>>,
                    Query<'w, 's, &'static mut Visibility, With<PauseMenuOverlayNode>>,
                    Query<'w, 's, &'static mut Visibility, With<RespawnOverlayNode>>,
                    Query<'w, 's, &'static mut Visibility, With<RadioMenuNode>>,
                    Query<'w, 's, &'static mut Text, With<RadioMenuText>>,
                    Query<'w, 's, &'static mut Text, With<RadioToastText>>,
                    Query<'w, 's, &'static mut Visibility, With<VoteKickOverlayNode>>,
                ),
            >,
            ParamSet<
                'w,
                's,
                (
                    Query<'w, 's, (&'static PauseAction, &'static Interaction, &'static mut BackgroundColor), Changed<Interaction>>,
                    Query<'w, 's, (&'static RespawnSlotTabBtn, &'static Interaction, &'static mut BackgroundColor), Changed<Interaction>>,
                    Query<'w, 's, (&'static RespawnWeaponBtn, &'static Interaction, &'static mut Visibility)>,
                    Query<'w, 's, (&'static RespawnWeaponBtnLabel, &'static mut Text)>,
                    Query<'w, 's, &'static mut Text, With<RespawnSearchText>>,
                    Query<'w, 's, (&'static VoteKickTargetBtn, &'static Interaction, &'static mut Visibility)>,
                    Query<'w, 's, (&'static VoteKickTargetLabel, &'static mut Text)>,
                ),
            >,
        ),
    >,
}

#[allow(clippy::too_many_arguments)]
pub fn update_match_hud(
    mut commands: Commands,
    mut char_ev: EventReader<bevy::input::keyboard::KeyboardInput>,
    input: HudUpdateInput<'_>,
    state: HudUpdateState<'_>,
    scene_q: HudSceneQueries<'_, '_>,
    mut ui_sets: ParamSet<'_, '_, (HudCrosshairUi<'_, '_>, HudOverlayUi<'_, '_>)>,
) {
    let HudUpdateInput {
        time,
        keys,
        boot,
        asset_server,
        room,
        settings,
        weapon_db,
        banners,
        bomb,
        map_state,
        crosshair_target,
        ext_handles,
    } = input;
    let HudUpdateState {
        mut gfx,
        mut hud,
        mut ui_state,
        mut combat,
        mut pool,
        mut audio_bank,
        mut net,
        mut meshes,
        mut materials,
        mut next_screen,
    } = state;
    let HudSceneQueries {
        avatars_q,
        bots_q,
        cam_q,
    } = scene_q;
    let dt = time.delta_secs();

    // Key toggles: Esc Pause, Tab Scoreboard, T Respawn Switcher, Z/X/C Radio, F5 VoteKick
    if keys.just_pressed(KeyCode::Escape) {
        if hud.vote_kick_open {
            hud.vote_kick_open = false;
        } else if hud.respawn_menu_open {
            hud.respawn_menu_open = false;
        } else {
            hud.pause_menu_open = !hud.pause_menu_open;
        }
    }
    hud.scoreboard_open = keys.pressed(KeyCode::Tab);
    if keys.just_pressed(KeyCode::KeyT) && !hud.pause_menu_open {
        hud.respawn_menu_open = !hud.respawn_menu_open;
        if !hud.respawn_menu_open {
            ui_state.respawn_search.clear();
        }
    }

    // Radio toggle (Z/X/C -> groups 1/2/3, 1-3 select line)
    if !hud.respawn_menu_open && !hud.pause_menu_open {
        if keys.just_pressed(KeyCode::KeyZ) {
            ui_state.radio_group = if ui_state.radio_group == Some(1) { None } else { Some(1) };
        } else if keys.just_pressed(KeyCode::KeyX) {
            ui_state.radio_group = if ui_state.radio_group == Some(2) { None } else { Some(2) };
        } else if keys.just_pressed(KeyCode::KeyC) && !keys.pressed(KeyCode::ControlLeft) {
            ui_state.radio_group = if ui_state.radio_group == Some(3) { None } else { Some(3) };
        }
        if let Some(grp) = ui_state.radio_group {
            let pick = if keys.just_pressed(KeyCode::Digit1) {
                Some(1)
            } else if keys.just_pressed(KeyCode::Digit2) {
                Some(2)
            } else if keys.just_pressed(KeyCode::Digit3) {
                Some(3)
            } else {
                None
            };
            if let Some(idx) = pick {
                play_radio_sfx(&mut commands, &asset_server, &boot, &mut audio_bank, grp, idx);
                ui_state.radio_toast = format!("Radio: {}", radio_label(grp, idx));
                ui_state.radio_toast_timer = 3.0;
                ui_state.radio_group = None;
            }
        }
    }
    ui_state.radio_toast_timer = (ui_state.radio_toast_timer - dt).max(0.0);

    // 1. Dirty-Checked Vitals, Ammo, Score & Timer
    if combat.hp != ui_state.last_hp {
        ui_state.last_hp = combat.hp;
        let mut c0 = ui_sets.p0();
        let mut vitals = c0.set.p0();
        if let Ok(mut t) = vitals.p0().get_single_mut() {
            t.0 = format!("{}", combat.hp.max(0));
        }
    }
    if combat.armor != ui_state.last_armor {
        ui_state.last_armor = combat.armor;
        let mut c0 = ui_sets.p0();
        let mut vitals = c0.set.p0();
        if let Ok(mut t) = vitals.p1().get_single_mut() {
            t.0 = format!("{}", combat.armor.max(0));
        }
    }
    let s_idx = combat.active_slot.min(4);
    let slot_rt = &combat.slots[s_idx];
    if slot_rt.clip != ui_state.last_clip
        || slot_rt.reserve != ui_state.last_reserve
        || slot_rt.weapon_id != ui_state.last_wid
    {
        ui_state.last_clip = slot_rt.clip;
        ui_state.last_reserve = slot_rt.reserve;
        ui_state.last_wid = slot_rt.weapon_id;
        let spec = weapon_db.get_or_default(slot_rt.weapon_id, s_idx);
        let mut c0 = ui_sets.p0();
        let mut vitals = c0.set.p0();
        if let Ok(mut t) = vitals.p2().get_single_mut() {
            t.0 = if spec.is_melee() {
                "JARAK DEKAT".to_string()
            } else {
                format!("{} / {}", slot_rt.clip, slot_rt.reserve)
            };
        }
        if let Ok(mut t) = vitals.p3().get_single_mut() {
            t.0 = spec.name;
        }
    }
    if hud.red_score != ui_state.last_red {
        ui_state.last_red = hud.red_score;
        let mut c0 = ui_sets.p0();
        let mut vitals = c0.set.p0();
        if let Ok(mut t) = vitals.p4().get_single_mut() {
            t.0 = format!("{}", hud.red_score);
        }
    }
    if hud.blue_score != ui_state.last_blue {
        ui_state.last_blue = hud.blue_score;
        let mut c0 = ui_sets.p0();
        let mut vitals = c0.set.p0();
        if let Ok(mut t) = vitals.p5().get_single_mut() {
            t.0 = format!("{}", hud.blue_score);
        }
    }
    let sec_int = hud.time_left_sec.ceil() as i32;
    if sec_int != ui_state.last_timer_sec {
        ui_state.last_timer_sec = sec_int;
        let mut c0 = ui_sets.p0();
        let mut vitals = c0.set.p0();
        if let Ok(mut t) = vitals.p6().get_single_mut() {
            let mins = (sec_int / 60).max(0);
            let secs = (sec_int % 60).max(0);
            t.0 = format!("{mins:02}:{secs:02}");
        }
    }

    // 2. Crosshair (`Cross`, `CrossDot` red dot preserved, `Dot`, `Circle`), Scope & Hitmarker
    let spec = weapon_db.get_or_default(slot_rt.weapon_id, s_idx);
    let scoped_sniper = combat.scope_level > 0 && spec.is_sniper();
    if let Ok(mut vis) = ui_sets.p0().set.p5().get_single_mut() {
        *vis = if scoped_sniper {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }

    let base_color = CROSSHAIR_COLORS[settings.crosshair_color_idx % CROSSHAIR_COLORS.len()];
    let arm_color = if crosshair_target.slot.is_some() {
        Color::srgb(0.98, 0.20, 0.20)
    } else {
        base_color
    };
    let gap = (8.0 + combat.spread * 320.0).clamp(8.0, 34.0);
    let show_arms = !scoped_sniper && settings.crosshair_type != 2;
    for (arm, mut style, mut bg, mut vis) in ui_sets.p0().set.p1().iter_mut() {
        *vis = if show_arms {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        style.margin = UiRect {
            left: Val::Px(arm.dir.x * gap),
            top: Val::Px(arm.dir.y * gap),
            ..default()
        };
        bg.0 = arm_color;
    }
    if let Ok((mut bg, mut vis)) = ui_sets.p0().set.p2().get_single_mut() {
        let show_dot = !scoped_sniper && (settings.crosshair_type == 1 || settings.crosshair_type == 2);
        *vis = if show_dot {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        // CrossDot (type 1) ALWAYS preserves PB signature Red Dot!
        bg.0 = if settings.crosshair_type == 1 {
            Color::srgb(0.95, 0.16, 0.16)
        } else {
            arm_color
        };
    }
    if let Ok((mut bcol, mut vis)) = ui_sets.p0().set.p3().get_single_mut() {
        *vis = if !scoped_sniper && settings.crosshair_type == 3 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        bcol.0 = arm_color;
    }

    let hm_color = if combat.hitmarker_headshot {
        Color::srgb(1.0, 0.18, 0.18)
    } else if combat.hitmarker_armor {
        Color::srgb(0.45, 0.78, 1.0)
    } else {
        Color::srgb(1.0, 0.86, 0.24)
    };
    for (mut bg, mut vis) in ui_sets.p0().set.p4().iter_mut() {
        if combat.hitmarker_timer > 0.0 {
            *vis = Visibility::Visible;
            bg.0 = hm_color;
        } else {
            *vis = Visibility::Hidden;
        }
    }

    if let Ok((mut bg, mut vis)) = ui_sets.p0().set.p6().get_single_mut() {
        if combat.flash_blind_alpha > 0.01 {
            *vis = Visibility::Visible;
            bg.0 = Color::srgba(1.0, 1.0, 1.0, combat.flash_blind_alpha);
        } else {
            *vis = Visibility::Hidden;
        }
    }
    if let Ok((mut bcol, mut vis)) = ui_sets.p0().set.p7().get_single_mut() {
        if combat.damage_dir_timer > 0.01 {
            *vis = Visibility::Visible;
            bcol.0 = Color::srgba(0.95, 0.15, 0.15, (combat.damage_dir_timer * 0.7).min(0.65));
        } else {
            *vis = Visibility::Hidden;
        }
    }

    // 3. C4 LCD Timer & Plant/Defuse Progress Bar
    {
        let mut c1 = ui_sets.p1();
        let mut c4_ui_q = c1.set.p0();
        if let Ok((mut vis, mut bg)) = c4_ui_q.p0().get_single_mut() {
            if bomb.planted {
                *vis = Visibility::Inherited;
                let pulse = (time.elapsed_secs() * 5.0).sin().abs();
                bg.0 = Color::srgba(0.55 + pulse * 0.35, 0.06, 0.06, 0.92);
            } else {
                *vis = Visibility::Hidden;
            }
        }
        if bomb.planted {
            if let Ok(mut t) = c4_ui_q.p1().get_single_mut() {
                t.0 = format!("C4 SITE {}  |  {:.1}d", bomb.planted_site, bomb.fuse_left.max(0.0));
            }
        }
        let show_c4_bar = bomb.interaction != BombInteractionKind::None;
        if let Ok(mut vis) = c4_ui_q.p2().get_single_mut() {
            *vis = if show_c4_bar {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        if show_c4_bar {
            let pct = ((bomb.interaction_progress / bomb.interaction_duration.max(0.1)) * 100.0)
                .clamp(0.0, 100.0);
            if let Ok(mut fill) = c4_ui_q.p3().get_single_mut() {
                fill.width = Val::Percent(pct);
            }
            if let Ok(mut lbl) = c4_ui_q.p4().get_single_mut() {
                lbl.0 = match bomb.interaction {
                    BombInteractionKind::Planting => format!("Memasang C4... ({:.0}%)", pct),
                    BombInteractionKind::Defusing => format!("Menjinakkan C4... ({:.0}%)", pct),
                    BombInteractionKind::None => String::new(),
                };
            }
        }
    }

    // 4. Weapon-Exclusive Glacier/Neon Kill Banner & Kill Feed
    {
        let mut c1 = ui_sets.p1();
        let mut kill_ui_q = c1.set.p1();
        if let Some(banner) = &banners.current_banner {
            if let Ok((mut vis, mut bcol)) = kill_ui_q.p0().get_single_mut() {
                *vis = Visibility::Inherited;
                bcol.0 = theme_accent_color(banner.theme);
            }
            if let Ok(mut t) = kill_ui_q.p1().get_single_mut() {
                let prefix = match banner.theme {
                    WeaponTheme::Glacier => "[GLACIER] ",
                    WeaponTheme::Neon => "[NEON] ",
                    WeaponTheme::Standard => "",
                };
                t.0 = format!("{prefix}{}", banner.kind.label());
            }
        } else if let Ok((mut vis, _)) = kill_ui_q.p0().get_single_mut() {
            *vis = Visibility::Hidden;
        }

        for (slot, mut vis, mut bcol) in kill_ui_q.p2().iter_mut() {
            if let Some(entry) = banners.feed.get(slot.0) {
                *vis = Visibility::Inherited;
                bcol.0 = theme_accent_color(entry.theme);
            } else {
                *vis = Visibility::Hidden;
            }
        }
        for (slot, mut txt) in kill_ui_q.p3().iter_mut() {
            if let Some(entry) = banners.feed.get(slot.0) {
                let hs = if entry.headshot { " [HS]" } else { "" };
                txt.0 = format!("{}  [{}]{hs}  {}", entry.killer, entry.weapon_name, entry.victim);
            }
        }
    }

    // 5. 10 Hz Radar Minimap Update
    ui_state.radar_timer += dt;
    if ui_state.radar_timer >= 0.10 {
        ui_state.radar_timer = 0.0;
        let my_pos = combat.kcc.feet;
        let radar_scale = 2.0_f32; // pixels per meter
        let mut blips: Vec<(Vec2, Color)> = Vec::new();
        // Self at center (cyan)
        blips.push((Vec2::new(78.0, 78.0), Color::srgb(0.05, 0.92, 0.98)));
        // Bomb sites
        for site in &map_state.bomb_sites {
            if let Some(p) = project_radar(my_pos, combat.yaw, site.center, radar_scale) {
                blips.push((p, Color::srgb(0.98, 0.78, 0.14)));
            }
        }
        // Planted C4
        if bomb.planted {
            if let Some(p) = project_radar(my_pos, combat.yaw, bomb.planted_pos, radar_scale) {
                blips.push((p, Color::srgb(1.0, 0.2, 0.2)));
            }
        }
        // Allies & nearby bots/remotes
        for av in avatars_q.iter() {
            if av.hp > 0 && av.team == room.local_team {
                if let Some(p) = project_radar(my_pos, combat.yaw, av.last_pos, radar_scale) {
                    blips.push((p, Color::srgb(0.25, 0.92, 0.42)));
                }
            }
        }
        for bot in bots_q.iter() {
            if bot.alive {
                let is_ally = bot.team == room.local_team;
                if is_ally || bot.kcc.feet.distance(my_pos) < 22.0 {
                    if let Some(p) = project_radar(my_pos, combat.yaw, bot.kcc.feet, radar_scale) {
                        let c = if is_ally {
                            Color::srgb(0.25, 0.92, 0.42)
                        } else {
                            Color::srgb(0.96, 0.25, 0.25)
                        };
                        blips.push((p, c));
                    }
                }
            }
        }

        let mut c1 = ui_sets.p1();
        for (blip, mut style, mut bg, mut vis) in c1.set.p2().iter_mut() {
            if let Some(&(pos, color)) = blips.get(blip.idx) {
                *vis = Visibility::Visible;
                style.left = Val::Px((pos.x - 3.5).clamp(4.0, 148.0));
                style.top = Val::Px((pos.y - 3.5).clamp(4.0, 148.0));
                bg.0 = color;
            } else {
                *vis = Visibility::Hidden;
            }
        }
    }

    // 6. Scoreboard, Radio, Pause, VoteKick & Respawn Switcher Overlays
    {
        let mut c1 = ui_sets.p1();
        let mut overlay_vis_q = c1.set.p3();
        if let Ok(mut vis) = overlay_vis_q.p0().get_single_mut() {
            *vis = if hud.scoreboard_open {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        if hud.scoreboard_open {
            let mut lines = vec![format!(
                "{:<22} {:>6} {:>6} {:>6}",
                "Nama Pemain", "Kill", "Mati", "HS"
            )];
            lines.push(format!(
                "{:<22} {:>6} {:>6} {:>6}",
                "Kamu (Tim Aktif)", hud.kills, hud.deaths, hud.headshots
            ));
            for av in avatars_q.iter() {
                lines.push(format!(
                    "{:<22} {:>6} {:>6} {:>6}",
                    av.name,
                    if av.team == 0 { "RED" } else { "BLUE" },
                    av.hp,
                    "-"
                ));
            }
            for bot in bots_q.iter() {
                lines.push(format!(
                    "{:<22} {:>6} {:>6} {:>6}",
                    bot.name,
                    if bot.team == 0 { "RED" } else { "BLUE" },
                    bot.hp,
                    "BOT"
                ));
            }
            if let Ok(mut t) = overlay_vis_q.p1().get_single_mut() {
                t.0 = lines.join("\n");
            }
        }

        if let Ok(mut vis) = overlay_vis_q.p2().get_single_mut() {
            *vis = if hud.pause_menu_open {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        if let Ok(mut vis) = overlay_vis_q.p3().get_single_mut() {
            *vis = if hud.respawn_menu_open {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        if let Ok(mut vis) = overlay_vis_q.p4().get_single_mut() {
            *vis = if ui_state.radio_group.is_some() {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        if let Some(grp) = ui_state.radio_group {
            if let Ok(mut t) = overlay_vis_q.p5().get_single_mut() {
                t.0 = format!(
                    "Radio:\n[1] {}\n[2] {}\n[3] {}",
                    radio_label(grp, 1),
                    radio_label(grp, 2),
                    radio_label(grp, 3)
                );
            }
        }
        if let Ok(mut t) = overlay_vis_q.p6().get_single_mut() {
            t.0 = if ui_state.radio_toast_timer > 0.0 {
                ui_state.radio_toast.clone()
            } else {
                String::new()
            };
        }
        if let Ok(mut vis) = overlay_vis_q.p7().get_single_mut() {
            *vis = if hud.vote_kick_open {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
    }

    // Respawn Weapon Switcher search input & deterministic A-Z filtering
    if hud.respawn_menu_open {
        for ev in char_ev.read() {
            if !ev.state.is_pressed() {
                continue;
            }
            match &ev.logical_key {
                bevy::input::keyboard::Key::Backspace => {
                    ui_state.respawn_search.pop();
                }
                bevy::input::keyboard::Key::Character(s) => {
                    let ch_str = s.as_str();
                    if ch_str != "t" && ch_str != "T" || !ui_state.respawn_search.is_empty() {
                        if ui_state.respawn_search.len() < 24 {
                            ui_state.respawn_search.push_str(ch_str);
                        }
                    }
                }
                _ => {}
            }
        }

        let tab_idx = ui_state.respawn_slot_tab.min(4);
        let q_low = ui_state.respawn_search.to_ascii_lowercase();
        let filtered: Vec<u32> = weapon_db.sorted_ids_by_slot[tab_idx]
            .iter()
            .copied()
            .filter(|wid| {
                if q_low.is_empty() {
                    return true;
                }
                weapon_db
                    .get(*wid)
                    .is_some_and(|s| s.name.to_ascii_lowercase().contains(&q_low))
            })
            .take(RESPAWN_LIST_CAP)
            .collect();
        ui_state.respawn_visible_ids = filtered;

        let mut c1 = ui_sets.p1();
        let mut interactive_q = c1.set.p4();
        if let Ok(mut st) = interactive_q.p4().get_single_mut() {
            st.0 = if ui_state.respawn_search.is_empty() {
                "Cari senjata: (ketik nama, urutan A-Z)".to_string()
            } else {
                format!("Cari senjata: {}", ui_state.respawn_search)
            };
        }

        for (tab_btn, inter, mut bg) in interactive_q.p1().iter_mut() {
            if *inter == Interaction::Pressed {
                ui_state.respawn_slot_tab = tab_btn.0;
            }
            bg.0 = if tab_btn.0 == ui_state.respawn_slot_tab {
                Color::srgb(0.024, 0.714, 0.831)
            } else {
                Color::srgba(0.11, 0.16, 0.26, 0.95)
            };
        }

        let mut picked_weapon: Option<u32> = None;
        for (btn, inter, mut vis) in interactive_q.p2().iter_mut() {
            if btn.0 < ui_state.respawn_visible_ids.len() {
                *vis = Visibility::Inherited;
                if *inter == Interaction::Pressed {
                    picked_weapon = Some(ui_state.respawn_visible_ids[btn.0]);
                }
            } else {
                *vis = Visibility::Hidden;
            }
        }
        for (lbl, mut t) in interactive_q.p3().iter_mut() {
            if let Some(&wid) = ui_state.respawn_visible_ids.get(lbl.0) {
                if let Some(sp) = weapon_db.get(wid) {
                    t.0 = format!("{}  ({} | DMG {:.0})", sp.name, sp.family, sp.damage);
                }
            }
        }
        if let Some(new_wid) = picked_weapon {
            let slot_idx = ui_state.respawn_slot_tab.min(4);
            let spec = weapon_db.get_or_default(new_wid, slot_idx);
            if let Ok(cam_ent) = cam_q.get_single() {
                ensure_slot_weapon_pooled(
                    &mut commands,
                    cam_ent,
                    slot_idx,
                    &spec,
                    &mut pool,
                    &boot,
                    &asset_server,
                    ext_handles.as_deref(),
                    &mut meshes,
                    &mut materials,
                );
            }
            combat.slots[slot_idx] = EquippedSlotRuntime {
                weapon_id: spec.id,
                clip: spec.clip_size,
                reserve: spec.reserve_max,
                dual_active: spec.is_dual,
            };
            combat.active_slot = slot_idx;
            hud.respawn_menu_open = false;
        }
    } else {
        char_ev.clear();
    }

    // Pause Menu button handling
    {
        let mut c1 = ui_sets.p1();
        let mut interactive_q = c1.set.p4();
        for (act, inter, _) in interactive_q.p0().iter_mut() {
            if *inter != Interaction::Pressed {
                continue;
            }
            match act {
                PauseAction::Resume => {
                    hud.pause_menu_open = false;
                }
                PauseAction::OpenRespawn => {
                    hud.pause_menu_open = false;
                    hud.respawn_menu_open = true;
                }
                PauseAction::CycleQuality => {
                    gfx.quality = match gfx.quality {
                        crate::engine::graphics::GraphicsQuality::Lite => {
                            crate::engine::graphics::GraphicsQuality::Standar
                        }
                        crate::engine::graphics::GraphicsQuality::Standar => {
                            crate::engine::graphics::GraphicsQuality::Hd
                        }
                        crate::engine::graphics::GraphicsQuality::Hd => {
                            crate::engine::graphics::GraphicsQuality::Lite
                        }
                    };
                }
                PauseAction::OpenVoteKick => {
                    hud.pause_menu_open = false;
                    hud.vote_kick_open = true;
                }
                PauseAction::LeaveMatch => {
                    hud.pause_menu_open = false;
                    next_screen.set(AppScreen::ReadyRoom);
                }
            }
        }
    }

    // Vote Kick Overlay
    if hud.vote_kick_open {
        ui_state.vote_kick_slots.clear();
        for av in avatars_q.iter() {
            if av.team == room.local_team && av.slot != room.local_slot as u16 {
                ui_state.vote_kick_slots.push((av.slot as u8, av.name.clone()));
            }
        }
        let mut c1 = ui_sets.p1();
        let mut interactive_q = c1.set.p4();
        for (btn, inter, mut vis) in interactive_q.p5().iter_mut() {
            if let Some(&(target_slot, _)) = ui_state.vote_kick_slots.get(btn.0) {
                *vis = Visibility::Inherited;
                if *inter == Interaction::Pressed {
                    net.send_vote_kick(target_slot as u16);
                    hud.vote_kick_open = false;
                }
            } else {
                *vis = Visibility::Hidden;
            }
        }
        for (lbl, mut t) in interactive_q.p6().iter_mut() {
            if let Some((s, name)) = ui_state.vote_kick_slots.get(lbl.0) {
                t.0 = format!("Keluarkan {name} (Slot {s})");
            }
        }
    }
}

fn project_radar(my_pos: Vec3, yaw: f32, target: Vec3, scale: f32) -> Option<Vec2> {
    let dx = target.x - my_pos.x;
    let dz = target.z - my_pos.z;
    let cos_y = yaw.cos();
    let sin_y = yaw.sin();
    let local_x = dx * cos_y - dz * sin_y;
    let local_z = dx * sin_y + dz * cos_y;
    let px = 78.0 + local_x * scale;
    let py = 78.0 + local_z * scale;
    Some(Vec2::new(px.clamp(6.0, 150.0), py.clamp(6.0, 150.0)))
}

fn theme_accent_color(theme: WeaponTheme) -> Color {
    match theme {
        WeaponTheme::Glacier => Color::srgb(0.22, 0.74, 0.98),
        WeaponTheme::Neon => Color::srgb(1.0, 0.17, 0.84),
        WeaponTheme::Standard => Color::srgb(0.024, 0.714, 0.831),
    }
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
