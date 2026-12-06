use std::collections::HashMap;

use bevy::input::touch::TouchPhase;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::android_bridge::{BridgeFrameInput, send_pointer_command};
use crate::config::{HudControlRect, JoystickMode, MOBILE_HUD_CONTROLS, MobileHudLayout};
use crate::state::{GraphicsHudSettings, MatchHudState};

use super::weapons::{CombatWorldEntity, PlayerCombatState, TouchCombatInput};

// ---------------------------------------------------------------------------
// Cached Touch Layout + Finger State (`mobileHudLayout.ts` parity)
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct TouchHudRoot;

#[derive(Component)]
pub struct TouchControlNode {
    pub id: &'static str,
}

#[derive(Component)]
pub struct TouchJoystickKnobNode;

#[derive(Resource)]
pub struct TouchHudRuntime {
    pub enabled: bool,
    pub cached_view: Vec2,
    pub cached_rects: HashMap<&'static str, HudControlRect>,
    /// Cached joystick center so Fixed & Floating modes never recompute layout per frame.
    pub move_finger_id: Option<u64>,
    pub move_center: Vec2,
    pub move_knob_offset: Vec2,
    pub look_finger_id: Option<u64>,
    pub look_last: Vec2,
    pub button_fingers: HashMap<u64, &'static str>,
    pub last_pointer_locked_sent: Option<bool>,
}

impl Default for TouchHudRuntime {
    fn default() -> Self {
        Self {
            enabled: cfg!(target_os = "android"),
            cached_view: Vec2::ZERO,
            cached_rects: HashMap::new(),
            move_finger_id: None,
            move_center: Vec2::new(110.0, 290.0),
            move_knob_offset: Vec2::ZERO,
            look_finger_id: None,
            look_last: Vec2::ZERO,
            button_fingers: HashMap::new(),
            last_pointer_locked_sent: None,
        }
    }
}

pub fn setup_touch_hud(
    mut commands: Commands,
    layout: Res<MobileHudLayout>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut rt: ResMut<TouchHudRuntime>,
) {
    let view = windows
        .get_single()
        .map(|w| Vec2::new(w.width().max(320.0), w.height().max(240.0)))
        .unwrap_or(Vec2::new(844.0, 390.0));
    rt.cached_view = view;
    rt.cached_rects = layout.compute_rects(view.x, view.y);
    if let Some(joy) = rt.cached_rects.get("joy") {
        rt.move_center = joy.center();
    }
    rt.move_finger_id = None;
    rt.look_finger_id = None;
    rt.button_fingers.clear();

    let border_col = match layout.hud_style {
        crate::config::HudStyle::Gold => Color::srgba(0.95, 0.78, 0.24, 0.75),
        crate::config::HudStyle::Simple | crate::config::HudStyle::Neon => {
            Color::srgba(0.024, 0.714, 0.831, 0.75)
        }
    };

    let init_vis = if rt.enabled {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    commands
        .spawn((
            CombatWorldEntity,
            TouchHudRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            init_vis,
            ZIndex(25),
        ))
        .with_children(|root| {
            for spec in MOBILE_HUD_CONTROLS {
                let rect = rt.cached_rects.get(spec.id).copied().unwrap_or(HudControlRect {
                    x: 20.0,
                    y: 20.0,
                    w: spec.w.max(44.0),
                    h: spec.h.max(44.0),
                });
                let alpha = layout.item_opacity(spec.id) * 0.45;
                let bg = if spec.id == "fire" || spec.id == "fireLeft" {
                    Color::srgba(0.88, 0.20, 0.20, alpha)
                } else {
                    Color::srgba(0.04, 0.07, 0.13, alpha)
                };
                let visible = !layout.is_hidden(spec.id)
                    && (spec.id != "fireLeft" || layout.show_fire_left);

                let mut ent = root.spawn((
                    TouchControlNode { id: spec.id },
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(rect.x),
                        top: Val::Px(rect.y),
                        width: Val::Px(rect.w),
                        height: Val::Px(rect.h),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(1.5)),
                        ..default()
                    },
                    BackgroundColor(bg),
                    BorderColor(border_col),
                    BorderRadius::all(Val::Px(rect.w.min(rect.h) * 0.5)),
                    if visible {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                ));

                if spec.id == "joy" {
                    ent.with_child((
                        TouchJoystickKnobNode,
                        Node {
                            width: Val::Px(46.0),
                            height: Val::Px(46.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.024, 0.714, 0.831, 0.72)),
                        BorderRadius::all(Val::Px(23.0)),
                    ));
                } else {
                    ent.with_child((
                        Text::new(spec.label),
                        TextFont {
                            font_size: 13.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                }
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub fn update_touch_hud(
    mut touch_ev: EventReader<TouchInput>,
    windows: Query<&Window, With<PrimaryWindow>>,
    layout: Res<MobileHudLayout>,
    settings: Res<GraphicsHudSettings>,
    bridge: Res<BridgeFrameInput>,
    mut hud: ResMut<MatchHudState>,
    mut combat: ResMut<PlayerCombatState>,
    mut touch_input: ResMut<TouchCombatInput>,
    mut rt: ResMut<TouchHudRuntime>,
    mut root_q: Query<&mut Visibility, With<TouchHudRoot>>,
    mut ctrl_q: Query<
        (&TouchControlNode, &mut Node, &mut Visibility),
        (Without<TouchHudRoot>, Without<TouchJoystickKnobNode>),
    >,
    mut knob_q: Query<&mut Node, (With<TouchJoystickKnobNode>, Without<TouchControlNode>)>,
) {
    // Clear single-frame edge triggers
    touch_input.fire_just_pressed = false;
    touch_input.aim_just_pressed = false;
    touch_input.jump_just_pressed = false;
    touch_input.reload_just_pressed = false;
    touch_input.quick_switch_just_pressed = false;
    touch_input.drop_just_pressed = false;

    // Sync `"pbmb-pointer"` WebMessagePort cursor lock state when overlays open/close
    let should_lock_pointer = !hud.pause_menu_open
        && !hud.respawn_menu_open
        && !hud.vote_kick_open
        && !hud.match_ended;
    if bridge.port_connected && rt.last_pointer_locked_sent != Some(should_lock_pointer) {
        rt.last_pointer_locked_sent = Some(should_lock_pointer);
        send_pointer_command(if should_lock_pointer {
            "lock"
        } else {
            "unlock"
        });
    }

    // Recompute cached rects only when viewport dimensions change
    if let Ok(win) = windows.get_single() {
        let view = Vec2::new(win.width().max(320.0), win.height().max(240.0));
        if (view - rt.cached_view).length_squared() > 1.0 {
            rt.cached_view = view;
            rt.cached_rects = layout.compute_rects(view.x, view.y);
            if let Some(joy) = rt.cached_rects.get("joy") {
                if rt.move_finger_id.is_none() {
                    rt.move_center = joy.center();
                }
            }
            for (ctrl, mut style, mut vis) in ctrl_q.iter_mut() {
                if let Some(r) = rt.cached_rects.get(ctrl.id) {
                    style.left = Val::Px(r.x);
                    style.top = Val::Px(r.y);
                    style.width = Val::Px(r.w);
                    style.height = Val::Px(r.h);
                }
                let visible = !layout.is_hidden(ctrl.id)
                    && (ctrl.id != "fireLeft" || layout.show_fire_left);
                *vis = if visible {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
        }
    }

    let joy_radius = rt
        .cached_rects
        .get("joy")
        .map(|r| r.w * 0.45)
        .unwrap_or(56.0)
        .max(28.0);

    for ev in touch_ev.read() {
        rt.enabled = true;
        let pos = ev.position;
        match ev.phase {
            TouchPhase::Started => {
                // Hit-test cached control rectangles first
                let mut matched_btn: Option<&'static str> = None;
                for spec in MOBILE_HUD_CONTROLS {
                    if spec.id == "joy" || layout.is_hidden(spec.id) {
                        continue;
                    }
                    if spec.id == "fireLeft" && !layout.show_fire_left {
                        continue;
                    }
                    if let Some(rect) = rt.cached_rects.get(spec.id) {
                        if rect.contains(pos) {
                            matched_btn = Some(spec.id);
                            break;
                        }
                    }
                }

                if let Some(id) = matched_btn {
                    rt.button_fingers.insert(ev.id, id);
                    match id {
                        "fire" | "fireLeft" => {
                            touch_input.fire_held = true;
                            touch_input.fire_just_pressed = true;
                        }
                        "aim" => touch_input.aim_just_pressed = true,
                        "jump" => touch_input.jump_just_pressed = true,
                        "crouch" => touch_input.crouch_toggled = !touch_input.crouch_toggled,
                        "reload" => touch_input.reload_just_pressed = true,
                        "switch" => touch_input.quick_switch_just_pressed = true,
                        "action" => {
                            touch_input.c4_hold_active = true;
                            touch_input.drop_just_pressed = false;
                        }
                        "turn180" => {
                            combat.yaw += std::f32::consts::PI;
                        }
                        "menu" => {
                            hud.pause_menu_open = !hud.pause_menu_open;
                        }
                        _ => {}
                    }
                } else if rt.move_finger_id.is_none()
                    && (rt.cached_rects.get("joy").is_some_and(|r| r.contains(pos))
                        || (layout.joystick_mode == JoystickMode::Floating
                            && pos.x < rt.cached_view.x * 0.45))
                {
                    rt.move_finger_id = Some(ev.id);
                    if layout.joystick_mode == JoystickMode::Floating {
                        rt.move_center = pos;
                    } else if let Some(joy) = rt.cached_rects.get("joy") {
                        rt.move_center = joy.center();
                    }
                    update_joystick_axis(
                        pos,
                        rt.move_center,
                        joy_radius,
                        &mut rt.move_knob_offset,
                        &mut touch_input.move_axis,
                    );
                } else if rt.look_finger_id.is_none() {
                    rt.look_finger_id = Some(ev.id);
                    rt.look_last = pos;
                }
            }
            TouchPhase::Moved => {
                if rt.move_finger_id == Some(ev.id) {
                    update_joystick_axis(
                        pos,
                        rt.move_center,
                        joy_radius,
                        &mut rt.move_knob_offset,
                        &mut touch_input.move_axis,
                    );
                } else if rt.look_finger_id == Some(ev.id) {
                    let delta = pos - rt.look_last;
                    rt.look_last = pos;
                    if should_lock_pointer && combat.alive {
                        let sens =
                            settings.mouse_sensitivity.max(0.1) * layout.touch_sensitivity.max(0.2);
                        let scope_mul = if combat.scope_level > 0 { 0.45 } else { 1.0 };
                        let inv = if settings.invert_mouse_y { -1.0 } else { 1.0 };
                        combat.yaw -= delta.x * 0.0045 * sens * scope_mul;
                        combat.pitch = (combat.pitch - delta.y * 0.0045 * sens * scope_mul * inv)
                            .clamp(-1.42, 1.42);
                    }
                }
            }
            TouchPhase::Ended | TouchPhase::Canceled => {
                if rt.move_finger_id == Some(ev.id) {
                    rt.move_finger_id = None;
                    rt.move_knob_offset = Vec2::ZERO;
                    touch_input.move_axis = Vec2::ZERO;
                    if let Some(joy) = rt.cached_rects.get("joy") {
                        rt.move_center = joy.center();
                    }
                }
                if rt.look_finger_id == Some(ev.id) {
                    rt.look_finger_id = None;
                }
                if let Some(btn_id) = rt.button_fingers.remove(&ev.id) {
                    match btn_id {
                        "fire" | "fireLeft" => {
                            let still_firing = rt
                                .button_fingers
                                .values()
                                .any(|&v| v == "fire" || v == "fireLeft");
                            touch_input.fire_held = still_firing;
                        }
                        "action" => {
                            touch_input.c4_hold_active = false;
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    if let Ok(mut vis) = root_q.get_single_mut() {
        *vis = if rt.enabled && should_lock_pointer {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }

    if let Ok(mut knob) = knob_q.get_single_mut() {
        knob.margin = UiRect {
            left: Val::Px(rt.move_knob_offset.x),
            top: Val::Px(rt.move_knob_offset.y),
            ..default()
        };
    }
}

fn update_joystick_axis(
    pos: Vec2,
    center: Vec2,
    radius: f32,
    out_offset: &mut Vec2,
    out_axis: &mut Vec2,
) {
    let delta = pos - center;
    let len = delta.length();
    let clamped = if len > radius && len > 1e-4 {
        (delta / len) * radius
    } else {
        delta
    };
    *out_offset = clamped;
    // Screen Y grows downward -> positive forward move_axis.y is upward (-clamped.y)
    let norm = clamped / radius.max(1.0);
    *out_axis = if norm.length() < 0.08 {
        Vec2::ZERO
    } else {
        Vec2::new(norm.x, -norm.y)
    };
}
