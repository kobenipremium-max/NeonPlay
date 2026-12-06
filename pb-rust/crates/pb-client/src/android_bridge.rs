use bevy::prelude::*;
use std::sync::{Arc, Mutex};

use crate::config::{GyroMode, MobileHudLayout};

/// Accumulated hardware OTG mouse & 120Hz gyroscope input from Android `PointerBridge.kt` (`"pbmb-pointer"`).
#[derive(Debug, Default)]
pub struct BridgeQueue {
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub gyro_yaw: f32,
    pub gyro_pitch: f32,
    pub fire_down: bool,
    pub aim_down: bool,
    pub wheel_steps: i32,
    pub port_connected: bool,
}

#[derive(Resource, Clone, Default)]
pub struct AndroidBridgeState {
    pub queue: Arc<Mutex<BridgeQueue>>,
}

#[derive(Resource, Default)]
pub struct BridgeFrameInput {
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub gyro_yaw: f32,
    pub gyro_pitch: f32,
    pub fire_down: bool,
    pub aim_down: bool,
    pub wheel_steps: i32,
    pub port_connected: bool,
    prev_fire_down: bool,
    prev_aim_down: bool,
    pub fire_just_pressed: bool,
    pub aim_just_pressed: bool,
}

impl BridgeFrameInput {
    /// Returns calibrated gyroscope `(dyaw, dpitch)` honoring `MobileHudLayout` gyro mode and axis flags.
    pub fn calibrated_gyro(&self, layout: &MobileHudLayout, is_aiming: bool) -> (f32, f32) {
        let enabled = match layout.gyro_mode {
            GyroMode::Off => false,
            GyroMode::Scope => is_aiming,
            GyroMode::Always => true,
        };
        if !enabled {
            return (0.0, 0.0);
        }
        let (raw_y, raw_p) = if layout.gyro_swap_axes {
            (self.gyro_pitch, self.gyro_yaw)
        } else {
            (self.gyro_yaw, self.gyro_pitch)
        };
        let sx = if layout.gyro_invert_x { -1.0 } else { 1.0 };
        let sy = if layout.gyro_invert_y { -1.0 } else { 1.0 };
        (
            raw_y * layout.gyro_sensitivity * sx,
            raw_p * layout.gyro_sensitivity * sy,
        )
    }
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_bridge_message(msg: &str, q: &mut BridgeQueue) {
    let mut parts = msg.split(',');
    match parts.next() {
        Some("m") => {
            if let (Some(xs), Some(ys)) = (parts.next(), parts.next()) {
                if let (Ok(dx), Ok(dy)) = (xs.parse::<f32>(), ys.parse::<f32>()) {
                    q.mouse_dx += dx;
                    q.mouse_dy += dy;
                }
            }
        }
        Some("g") => {
            if let (Some(wxs), Some(wys), Some(_wzs), Some(dts)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            {
                if let (Ok(wx), Ok(wy), Ok(dt)) =
                    (wxs.parse::<f32>(), wys.parse::<f32>(), dts.parse::<f32>())
                {
                    let dt_clamped = dt.clamp(0.0, 0.05);
                    q.gyro_yaw += -wy * dt_clamped;
                    q.gyro_pitch += wx * dt_clamped;
                }
            }
        }
        Some("b") => {
            if let (Some(bs), Some(ds)) = (parts.next(), parts.next()) {
                if let (Ok(btn), Ok(down)) = (bs.parse::<i32>(), ds.parse::<i32>()) {
                    let is_down = down != 0;
                    if btn == 0 {
                        q.fire_down = is_down;
                    } else if btn == 2 {
                        q.aim_down = is_down;
                    }
                }
            }
        }
        Some("w") => {
            if let Some(ds) = parts.next() {
                if let Ok(dir) = ds.parse::<i32>() {
                    q.wheel_steps += dir;
                }
            }
        }
        Some("l") | Some("u") => {
            q.port_connected = true;
        }
        _ => {}
    }
}

pub fn setup_android_bridge(state: Res<AndroidBridgeState>) {
    #[cfg(target_arch = "wasm32")]
    {
        wasm_install_bridge(state.queue.clone());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = &state;
    }
}

pub fn drain_android_bridge(bridge: Res<AndroidBridgeState>, mut frame: ResMut<BridgeFrameInput>) {
    if let Ok(mut q) = bridge.queue.lock() {
        let prev_fire = frame.fire_down;
        let prev_aim = frame.aim_down;

        frame.mouse_dx = q.mouse_dx;
        frame.mouse_dy = q.mouse_dy;
        frame.gyro_yaw = q.gyro_yaw;
        frame.gyro_pitch = q.gyro_pitch;
        frame.fire_down = q.fire_down;
        frame.aim_down = q.aim_down;
        frame.wheel_steps = q.wheel_steps;
        frame.port_connected = q.port_connected;
        frame.prev_fire_down = prev_fire;
        frame.prev_aim_down = prev_aim;
        frame.fire_just_pressed = q.fire_down && !prev_fire;
        frame.aim_just_pressed = q.aim_down && !prev_aim;

        q.mouse_dx = 0.0;
        q.mouse_dy = 0.0;
        q.gyro_yaw = 0.0;
        q.gyro_pitch = 0.0;
        q.wheel_steps = 0;
    }
}

pub fn send_pointer_command(cmd: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(win) = web_sys::window() {
            if let Ok(port_val) = js_sys::Reflect::get(&win, &"__pbPointerPort".into()) {
                if !port_val.is_null() && !port_val.is_undefined() {
                    let port: web_sys::MessagePort = wasm_bindgen::JsCast::unchecked_into(port_val);
                    let _ = port.post_message(&wasm_bindgen::JsValue::from_str(cmd));
                }
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = cmd;
}

#[cfg(target_arch = "wasm32")]
fn wasm_install_bridge(queue: Arc<Mutex<BridgeQueue>>) {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;

    let Some(win) = web_sys::window() else {
        return;
    };

    if let Ok(q_val) = js_sys::Reflect::get(&win, &"__pbPointerQueue".into()) {
        if let Some(arr) = q_val.dyn_ref::<js_sys::Array>() {
            if let Ok(mut guard) = queue.lock() {
                for item in arr.iter() {
                    if let Some(s) = item.as_string() {
                        guard.port_connected = true;
                        parse_bridge_message(&s, &mut guard);
                    }
                }
            }
            arr.set_length(0);
        }
    }

    if let Ok(port_val) = js_sys::Reflect::get(&win, &"__pbPointerPort".into()) {
        if !port_val.is_null() && !port_val.is_undefined() {
            if let Ok(mut guard) = queue.lock() {
                guard.port_connected = true;
            }
        }
    }

    let q_clone = queue;
    let cb = Closure::wrap(Box::new(move |msg: String| {
        if let Ok(mut guard) = q_clone.lock() {
            guard.port_connected = true;
            parse_bridge_message(&msg, &mut guard);
        }
    }) as Box<dyn FnMut(String)>);

    let _ = js_sys::Reflect::set(
        &win,
        &"__pbOnPointerBridgeMsg".into(),
        cb.as_ref().unchecked_ref(),
    );
    cb.forget();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pointer_bridge_messages() {
        let mut q = BridgeQueue::default();
        parse_bridge_message("m,12,-8", &mut q);
        parse_bridge_message("g,0.2,0.4,0.0,0.01", &mut q);
        parse_bridge_message("b,0,1", &mut q);
        parse_bridge_message("w,-1", &mut q);
        parse_bridge_message("l", &mut q);
        assert_eq!(q.mouse_dx, 12.0);
        assert_eq!(q.mouse_dy, -8.0);
        assert!(q.fire_down);
        assert_eq!(q.wheel_steps, -1);
        assert!(q.port_connected);
    }
}
