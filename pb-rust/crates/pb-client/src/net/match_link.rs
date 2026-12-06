use bevy::prelude::*;
use ewebsock::{WsEvent, WsMessage, WsReceiver, WsSender};
use pb_proto_matchudp::actions::{
    decode_actions, encode_user_action, ActionIn, ActionOut, DeathEvent, DroppedWeaponInfo,
    FireInfo, GrenadeSyncInfo, HitInfo, RadioInfo, WeaponDropInfo,
};
use pb_proto_matchudp::datagram::{
    build_game_data, build_handshake, build_ping, decode_server_game_data, MatchHeader, RoomKey,
    OP_CONNECT, OP_PVE, OP_PVP, OP_REGISTER, OP_UNREGISTER,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use web_time::Instant;

use crate::config::parse_room_key;
use crate::net::ws_pb::{op, PbWsTransport};
use crate::state::{AppScreen, MatchHudState, RoomState};

/// Base sender-clock jitter delay (ms), adapted between 40..95ms.
pub const DEFAULT_INTERP_DELAY_MS: f64 = 75.0;
pub const MIN_INTERP_DELAY_MS: f64 = 40.0;
pub const MAX_INTERP_DELAY_MS: f64 = 95.0;
/// Maximum horizontal speed clamp in m/s between two interpolated samples.
pub const MAX_REMOTE_SPEED_MPS: f32 = 14.0;
/// Distance threshold (m) that immediately snaps instead of interpolating (respawn / teleport).
pub const SNAP_DISTANCE_M: f32 = 6.0;
/// Max extrapolation horizon past the newest packet (ms).
pub const MAX_EXTRAPOLATION_MS: f64 = 80.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MatchNetStatus {
    #[default]
    Disconnected,
    Connecting,
    Authenticating,
    Registering,
    ConnectedWs,
    ConnectedRtc,
    Reconnecting,
}

impl MatchNetStatus {
    pub fn route_label(self) -> &'static str {
        match self {
            Self::ConnectedRtc => "UDP",
            Self::ConnectedWs => "SRV",
            Self::Connecting | Self::Authenticating | Self::Registering => "SYNC",
            Self::Reconnecting => "RECONN",
            Self::Disconnected => "OFF",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClockSnapshot {
    pub sender_time_sec: f64,
    pub local_rx_sec: f64,
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub hp: u16,
    pub posture: u8,
    pub weapon_id: u32,
    pub torso_action: u8,
    pub airborne: bool,
    pub moving: bool,
    pub running: bool,
}

#[derive(Debug, Clone)]
pub struct InterpolatedRemotePlayer {
    pub slot: u16,
    pub name: String,
    pub team: u8,
    pub chara_id: u32,
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub hp: u16,
    pub weapon_id: u32,
    pub invuln_until: f64,
    pub has_helmet: bool,
    pub has_beret: bool,
    pub crouch: bool,
    pub alive: bool,
    pub walking: bool,
    pub posture: u8,
    pub torso_action: u8,
    pub airborne: bool,
    pub moving: bool,
    pub running: bool,
    pub is_bot: bool,
    pub last_rx_sec: f64,
}

#[derive(Debug, Clone)]
pub struct SlotJitterTrack {
    pub samples: VecDeque<ClockSnapshot>,
    /// Exponential moving average of `(local_rx_sec - sender_time_sec)`.
    pub clock_offset_sec: Option<f64>,
    pub jitter_ms: f64,
    pub last_arrival_delta_ms: Option<f64>,
    pub last_rx_sec: f64,
    pub current_pos: Vec3,
    pub current_yaw: f32,
    pub current_pitch: f32,
    pub current_hp: u16,
    pub current_weapon_id: u32,
    pub posture: u8,
    pub torso_action: u8,
    pub airborne: bool,
    pub moving: bool,
    pub running: bool,
    pub is_bot: bool,
}

impl Default for SlotJitterTrack {
    fn default() -> Self {
        Self {
            samples: VecDeque::with_capacity(16),
            clock_offset_sec: None,
            jitter_ms: 8.0,
            last_arrival_delta_ms: None,
            last_rx_sec: 0.0,
            current_pos: Vec3::ZERO,
            current_yaw: 0.0,
            current_pitch: 0.0,
            current_hp: 100,
            current_weapon_id: 0,
            posture: 0,
            torso_action: 0,
            airborne: false,
            moving: false,
            running: false,
            is_bot: false,
        }
    }
}

/// 30Hz phase-locked sender-clock jitter buffer (`75ms` nominal delay, `40..95ms` adaptive,
/// `<= 14 m/s` velocity clamp, `> 6m` respawn snap, `<= 80ms` extrapolation).
#[derive(Debug, Clone)]
pub struct JitterBuffer {
    pub target_delay_ms: f64,
    pub tracks: HashMap<u16, SlotJitterTrack>,
}

impl Default for JitterBuffer {
    fn default() -> Self {
        Self {
            target_delay_ms: DEFAULT_INTERP_DELAY_MS,
            tracks: HashMap::new(),
        }
    }
}

impl JitterBuffer {
    pub fn clear(&mut self) {
        self.target_delay_ms = DEFAULT_INTERP_DELAY_MS;
        self.tracks.clear();
    }

    pub fn push_action(&mut self, act: &ActionIn, sender_time_sec: f64, local_rx_sec: f64) {
        let track = self.tracks.entry(act.slot).or_default();
        if act.pos_rot.is_some() {
            if let Some(prev_rx) = track.last_rx_sec.gt(&0.0).then_some(track.last_rx_sec) {
                let dt_ms = ((local_rx_sec - prev_rx) * 1000.0).max(1.0);
                // 30Hz nominal spacing is ~33.3ms; track arrival deviation for adaptive 40..95ms.
                let dev_ms = (dt_ms - 33.33).abs();
                track.jitter_ms = track.jitter_ms * 0.85 + dev_ms * 0.15;
                track.last_arrival_delta_ms = Some(dt_ms);
            }
            let sample_offset = local_rx_sec - sender_time_sec;
            track.clock_offset_sec = Some(match track.clock_offset_sec {
                Some(prev) => {
                    // Rapidly correct if sender restarted or jumped >350ms, otherwise phase-lock smoothly.
                    if (sample_offset - prev).abs() > 0.35 {
                        sample_offset
                    } else {
                        prev * 0.92 + sample_offset * 0.08
                    }
                }
                None => sample_offset,
            });
            track.last_rx_sec = local_rx_sec;
        }

        if let Some(w_id) = act.weapon_id {
            if w_id > 0 {
                track.current_weapon_id = w_id;
            }
        }
        if let Some(hp) = act.hp {
            track.current_hp = hp;
        }
        if let Some(st) = act.action_state {
            track.posture = (st.action & 0x03) as u8;
            track.airborne = (st.action & (1 << 8)) != 0;
            track.torso_action = ((st.action >> 10) & 0x0F) as u8;
            track.moving = (st.action & (1 << 14)) != 0;
            track.running = (st.action & (1 << 15)) != 0;
        }
        if let Some(pr) = act.pos_rot {
            let new_pos = Vec3::new(pr.x, pr.y, pr.z);
            let snap = ClockSnapshot {
                sender_time_sec,
                local_rx_sec,
                pos: new_pos,
                yaw: pr.yaw as f32,
                pitch: pr.pitch as f32,
                hp: track.current_hp,
                posture: track.posture,
                weapon_id: track.current_weapon_id,
                torso_action: track.torso_action,
                airborne: track.airborne,
                moving: track.moving,
                running: track.running,
            };
            if let Some(last) = track.samples.back() {
                if (sender_time_sec - last.sender_time_sec).abs() < 0.0005 {
                    *track.samples.back_mut().unwrap() = snap;
                } else {
                    track.samples.push_back(snap);
                }
            } else {
                track.current_pos = new_pos;
                track.current_yaw = pr.yaw as f32;
                track.current_pitch = pr.pitch as f32;
                track.samples.push_back(snap);
            }
            while track.samples.len() > 24 {
                track.samples.pop_front();
            }
        }
    }

    pub fn sample_all(
        &mut self,
        now_sec: f64,
        dt_sec: f32,
    ) -> HashMap<u16, InterpolatedRemotePlayer> {
        let mut max_jitter = 6.0_f64;
        for tr in self.tracks.values() {
            if tr.jitter_ms > max_jitter {
                max_jitter = tr.jitter_ms;
            }
        }
        let adapted = (42.0 + max_jitter * 1.4).clamp(MIN_INTERP_DELAY_MS, MAX_INTERP_DELAY_MS);
        // Nominal 75ms floor when jitter is normal, adapt inside 40..95ms.
        self.target_delay_ms = (self.target_delay_ms * 0.9 + adapted.max(68.0) * 0.1)
            .clamp(MIN_INTERP_DELAY_MS, MAX_INTERP_DELAY_MS);
        let delay_sec = self.target_delay_ms / 1000.0;

        let mut out = HashMap::with_capacity(self.tracks.len());
        for (&slot, tr) in &mut self.tracks {
            if let Some(offset) = tr.clock_offset_sec {
                let render_local = now_sec - delay_sec;
                let render_sender = render_local - offset;
                if let Some((target_pos, target_yaw, target_pitch, snap_immediate)) =
                    evaluate_track(&tr.samples, render_sender)
                {
                    if snap_immediate || (target_pos - tr.current_pos).length() > SNAP_DISTANCE_M {
                        tr.current_pos = target_pos;
                    } else if dt_sec > 0.0 {
                        let delta = target_pos - tr.current_pos;
                        let horiz = Vec2::new(delta.x, delta.z);
                        let max_step = MAX_REMOTE_SPEED_MPS * dt_sec.min(0.1);
                        if horiz.length() > max_step && max_step > 0.0001 {
                            let clamped = horiz.normalize() * max_step;
                            tr.current_pos.x += clamped.x;
                            tr.current_pos.z += clamped.y;
                            tr.current_pos.y = target_pos.y;
                        } else {
                            tr.current_pos = target_pos;
                        }
                    } else {
                        tr.current_pos = target_pos;
                    }
                    tr.current_yaw = target_yaw;
                    tr.current_pitch = target_pitch;
                }
            }
            out.insert(
                slot,
                InterpolatedRemotePlayer {
                    slot,
                    name: format!("Player {}", slot),
                    team: (slot % 2) as u8,
                    chara_id: 0,
                    pos: tr.current_pos,
                    yaw: tr.current_yaw,
                    pitch: tr.current_pitch,
                    hp: tr.current_hp,
                    weapon_id: tr.current_weapon_id,
                    invuln_until: 0.0,
                    has_helmet: true,
                    has_beret: false,
                    crouch: (tr.posture & 0x01) != 0,
                    alive: tr.current_hp > 0,
                    walking: tr.moving && !tr.running,
                    posture: tr.posture,
                    torso_action: tr.torso_action,
                    airborne: tr.airborne,
                    moving: tr.moving,
                    running: tr.running,
                    is_bot: tr.is_bot,
                    last_rx_sec: tr.last_rx_sec,
                },
            );
        }
        out
    }
}

fn evaluate_track(
    samples: &VecDeque<ClockSnapshot>,
    render_sender_sec: f64,
) -> Option<(Vec3, f32, f32, bool)> {
    if samples.is_empty() {
        return None;
    }
    if samples.len() == 1 {
        let s = &samples[0];
        return Some((s.pos, s.yaw, s.pitch, true));
    }
    let first = &samples[0];
    if render_sender_sec <= first.sender_time_sec {
        return Some((first.pos, first.yaw, first.pitch, false));
    }
    for i in 0..(samples.len() - 1) {
        let a = &samples[i];
        let b = &samples[i + 1];
        if render_sender_sec >= a.sender_time_sec && render_sender_sec <= b.sender_time_sec {
            let span = (b.sender_time_sec - a.sender_time_sec).max(0.0001);
            let t = ((render_sender_sec - a.sender_time_sec) / span).clamp(0.0, 1.0) as f32;
            if (b.pos - a.pos).length() > SNAP_DISTANCE_M {
                return Some((b.pos, b.yaw, b.pitch, true));
            }
            let pos = a.pos.lerp(b.pos, t);
            let yaw = lerp_angle(a.yaw, b.yaw, t);
            let pitch = a.pitch + (b.pitch - a.pitch) * t;
            return Some((pos, yaw, pitch, false));
        }
    }
    let prev = &samples[samples.len() - 2];
    let last = &samples[samples.len() - 1];
    let ext_sec = (render_sender_sec - last.sender_time_sec).clamp(0.0, MAX_EXTRAPOLATION_MS / 1000.0);
    let span = (last.sender_time_sec - prev.sender_time_sec).max(0.005);
    let mut vel = (last.pos - prev.pos) / (span as f32);
    let horiz = Vec2::new(vel.x, vel.z);
    if horiz.length() > MAX_REMOTE_SPEED_MPS {
        let c = horiz.normalize() * MAX_REMOTE_SPEED_MPS;
        vel.x = c.x;
        vel.z = c.y;
    }
    let pos = last.pos + vel * (ext_sec as f32);
    Some((pos, last.yaw, last.pitch, false))
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let two_pi = std::f32::consts::TAU;
    let mut diff = (b - a) % two_pi;
    if diff > std::f32::consts::PI {
        diff -= two_pi;
    } else if diff < -std::f32::consts::PI {
        diff += two_pi;
    }
    a + diff * t
}

#[derive(Debug, Clone)]
pub enum RemoteActionEvent {
    Fire {
        slot: u16,
        info: FireInfo,
    },
    Hits {
        attacker_slot: u16,
        hits: Vec<HitInfo>,
    },
    Death {
        victim_slot: u16,
        death: DeathEvent,
    },
    Radio {
        slot: u16,
        radio: RadioInfo,
    },
    Drop {
        slot: u16,
        drop: WeaponDropInfo,
    },
    Pickup {
        slot: u16,
        pickup: WeaponDropInfo,
    },
    Grenade {
        slot: u16,
        grenade: GrenadeSyncInfo,
    },
    DroppedWeapon {
        slot: u16,
        dropped: DroppedWeaponInfo,
    },
}

#[derive(Default)]
pub struct MatchLinkTransport {
    sender: Option<WsSender>,
    receiver: Option<WsReceiver>,
    rtc_active: bool,
    rtc_session_key: String,
}

#[derive(Resource)]
pub struct MatchLinkClient {
    pub status: MatchNetStatus,
    pub status_label: String,
    pub match_ws_url: String,
    pub room_key_str: String,
    pub room_key: RoomKey,
    pub slot: u8,
    pub account_id: u8,
    pub signal_ticket: String,
    pub respawn: u8,
    pub round: u8,
    pub rtt_ms: Option<u32>,
    pub route_tag: String,
    pub registered: bool,
    pub rx_packets: u64,
    pub tx_packets: u64,
    pub jitter: JitterBuffer,
    pub remote_players: HashMap<u16, InterpolatedRemotePlayer>,
    pub incoming_events: VecDeque<RemoteActionEvent>,
    pub outgoing_actions: VecDeque<ActionOut>,
    pub pending_bomb_plants: VecDeque<(usize, [f32; 3])>,
    pub pending_bomb_defuse: bool,
    pub pending_vote_kicks: VecDeque<u16>,
    pub reconnect_attempt: u32,
    pub next_reconnect_sec: f64,
    boot_at: Instant,
    last_reg_tx_sec: f64,
    last_ping_tx_sec: f64,
    ping_samples: VecDeque<u32>,
    last_death_report_key: HashMap<u16, u8>,
}

impl Default for MatchLinkClient {
    fn default() -> Self {
        Self {
            status: MatchNetStatus::Disconnected,
            status_label: "OFFLINE".to_string(),
            match_ws_url: String::new(),
            room_key_str: String::new(),
            room_key: RoomKey::default(),
            slot: 0,
            account_id: 0,
            signal_ticket: String::new(),
            respawn: 0,
            round: 0,
            rtt_ms: None,
            route_tag: "OFF".to_string(),
            registered: false,
            rx_packets: 0,
            tx_packets: 0,
            jitter: JitterBuffer::default(),
            remote_players: HashMap::new(),
            incoming_events: VecDeque::new(),
            outgoing_actions: VecDeque::new(),
            pending_bomb_plants: VecDeque::new(),
            pending_bomb_defuse: false,
            pending_vote_kicks: VecDeque::new(),
            reconnect_attempt: 0,
            next_reconnect_sec: 0.0,
            boot_at: Instant::now(),
            last_reg_tx_sec: 0.0,
            last_ping_tx_sec: 0.0,
            ping_samples: VecDeque::with_capacity(5),
            last_death_report_key: HashMap::new(),
        }
    }
}

impl MatchLinkClient {
    pub fn link_time_sec(&self) -> f32 {
        self.boot_at.elapsed().as_secs_f32()
    }

    pub fn queue_player_action(&mut self, action: ActionOut) {
        self.outgoing_actions.push_back(action);
    }

    pub fn send_bomb_plant(&mut self, site_idx: usize, pos: [f32; 3]) {
        self.pending_bomb_plants.push_back((site_idx, pos));
    }

    pub fn send_bomb_defuse(&mut self) {
        self.pending_bomb_defuse = true;
    }

    pub fn send_vote_kick(&mut self, target_slot: u16) {
        self.pending_vote_kicks.push_back(target_slot);
    }

    fn record_rtt(&mut self, rtt_ms: u32, route: &str) {
        self.ping_samples.push_back(rtt_ms.max(1));
        while self.ping_samples.len() > 5 {
            self.ping_samples.pop_front();
        }
        let mut sorted: Vec<u32> = self.ping_samples.iter().copied().collect();
        sorted.sort_unstable();
        let med = sorted[sorted.len() / 2];
        self.rtt_ms = Some(med);
        self.route_tag = route.to_string();
        self.status_label = format!("{} · {} ms", route, med);
    }
}

pub fn queue_match_action(link: &mut MatchLinkClient, action: ActionOut) {
    link.outgoing_actions.push_back(action);
}

pub fn sample_remote_players(link: &MatchLinkClient) -> &HashMap<u16, InterpolatedRemotePlayer> {
    &link.remote_players
}

pub fn connect_match_link(
    link: &mut MatchLinkClient,
    transport: &mut MatchLinkTransport,
    match_ws_base: &str,
    room_key_str: &str,
    slot: u8,
    account_id: u8,
    signal_ticket: &str,
) {
    disconnect_match_link(link, transport);

    let Some(rk) = parse_room_key(room_key_str) else {
        link.status = MatchNetStatus::Disconnected;
        link.status_label = "KUNCI ROOM TIDAK VALID".to_string();
        return;
    };

    link.match_ws_url = match_ws_base.trim().to_string();
    link.room_key_str = room_key_str.to_string();
    link.room_key = rk;
    link.slot = slot;
    link.account_id = account_id;
    link.signal_ticket = signal_ticket.to_string();
    link.reconnect_attempt = 0;
    link.next_reconnect_sec = 0.0;
    open_match_socket(link, transport);
}

fn open_match_socket(link: &mut MatchLinkClient, transport: &mut MatchLinkTransport) {
    let url = resolve_match_ws_url(&link.match_ws_url, &link.room_key_str, link.slot);
    if url.is_empty() {
        link.status = MatchNetStatus::Disconnected;
        link.status_label = "LATIHAN OFFLINE".to_string();
        return;
    }
    match ewebsock::connect(&url, ewebsock::Options::default()) {
        Ok((sender, receiver)) => {
            transport.sender = Some(sender);
            transport.receiver = Some(receiver);
            transport.rtc_active = false;
            transport.rtc_session_key = format!("{}-{}", link.room_key_str, link.slot);
            link.registered = false;
            link.status = MatchNetStatus::Connecting;
            link.status_label = "MENGHUBUNGKAN MATCH...".to_string();
            link.last_reg_tx_sec = 0.0;
            link.last_ping_tx_sec = 0.0;
        }
        Err(err) => {
            schedule_reconnect(link, &format!("GAGAL MATCH WS: {err}"));
        }
    }
}

pub fn disconnect_match_link(link: &mut MatchLinkClient, transport: &mut MatchLinkTransport) {
    if link.registered {
        let pkt = build_handshake(
            OP_UNREGISTER,
            link.slot,
            link.account_id,
            link.room_key,
            None,
        );
        send_raw_packet(transport, pkt, true);
    }
    rtc_bridge_stop();
    transport.sender = None;
    transport.receiver = None;
    transport.rtc_active = false;
    link.status = MatchNetStatus::Disconnected;
    link.status_label = "TERPUTUS".to_string();
    link.registered = false;
    link.rtt_ms = None;
    link.route_tag = "OFF".to_string();
    link.jitter.clear();
    link.remote_players.clear();
    link.outgoing_actions.clear();
    link.incoming_events.clear();
    link.ping_samples.clear();
}

fn schedule_reconnect(link: &mut MatchLinkClient, reason: &str) {
    let now_sec = link.boot_at.elapsed().as_secs_f64();
    let shift = link.reconnect_attempt.min(4);
    let backoff_sec = (0.5 * (1u32 << shift) as f64).min(5.0);
    link.reconnect_attempt = link.reconnect_attempt.saturating_add(1);
    link.next_reconnect_sec = now_sec + backoff_sec;
    link.status = MatchNetStatus::Reconnecting;
    link.registered = false;
    link.status_label = format!("RECONNECT ({backoff_sec:.1}s): {reason}");
}

#[derive(Deserialize)]
struct MatchSignalMsg {
    t: String,
    #[serde(default)]
    t0: Option<f64>,
    #[serde(default)]
    rtc: Option<bool>,
    #[serde(default, rename = "iceServers")]
    ice_servers: Option<serde_json::Value>,
    #[serde(default)]
    sdp: Option<String>,
    #[serde(default)]
    candidate: Option<serde_json::Value>,
    #[serde(default)]
    route: Option<String>,
    #[serde(default)]
    data_b64: Option<String>,
}

#[derive(Serialize)]
struct AuthSignalOut<'a> {
    t: &'a str,
    ticket: &'a str,
}

pub fn poll_match_link(
    time: Res<Time>,
    screen: Res<State<AppScreen>>,
    mut link: ResMut<MatchLinkClient>,
    mut transport: NonSendMut<MatchLinkTransport>,
    mut pb_ws: NonSendMut<PbWsTransport>,
    room: Res<RoomState>,
    mut hud: ResMut<MatchHudState>,
) {
    let now_sec = link.boot_at.elapsed().as_secs_f64();
    let dt_sec = time.delta_secs();

    if *screen.get() != AppScreen::InMatch {
        if link.status != MatchNetStatus::Disconnected {
            disconnect_match_link(&mut link, &mut transport);
        }
        return;
    }

    if hud.local_practice_mode {
        link.status = MatchNetStatus::Disconnected;
        link.status_label = "LATIHAN OFFLINE".to_string();
        return;
    }

    // Handle backoff reconnection if socket dropped mid-match.
    if link.status == MatchNetStatus::Reconnecting
        && !link.match_ws_url.is_empty()
        && now_sec >= link.next_reconnect_sec
    {
        open_match_socket(&mut link, &mut transport);
    }

    // Drain JS WebRTC bridge events on WASM (`rtc_offer`, `rtc_ice`, `rtc_open`, `rtc_close`, `rtc_pong`, `rtc_data`).
    for msg_json in rtc_bridge_poll() {
        handle_rtc_bridge_event(&msg_json, now_sec, &mut link, &mut transport);
    }

    // Drain WebSocket events.
    let mut events = Vec::new();
    if let Some(rx) = transport.receiver.as_ref() {
        while let Some(ev) = rx.try_recv() {
            events.push(ev);
        }
    }

    let mut dropped_reason: Option<String> = None;
    for ev in events {
        match ev {
            WsEvent::Opened => {
                link.status = MatchNetStatus::Authenticating;
                link.status_label = "AUTENTIKASI MATCH...".to_string();
                link.reconnect_attempt = 0;
                if let Some(tx) = transport.sender.as_mut() {
                    let payload = serde_json::to_string(&AuthSignalOut {
                        t: "auth",
                        ticket: &link.signal_ticket,
                    })
                    .unwrap_or_default();
                    tx.send(WsMessage::Text(payload));
                }
            }
            WsEvent::Message(WsMessage::Text(txt)) => {
                if let Ok(msg) = serde_json::from_str::<MatchSignalMsg>(&txt) {
                    match msg.t.as_str() {
                        "ready" => {
                            link.status = MatchNetStatus::Registering;
                            link.status_label = "MENDAFTAR SLOT...".to_string();
                            link.last_reg_tx_sec = 0.0;
                            if msg.rtc.unwrap_or(false) {
                                let ice_json = msg
                                    .ice_servers
                                    .map(|v| v.to_string())
                                    .unwrap_or_else(|| "[]".to_string());
                                rtc_bridge_start(&transport.rtc_session_key, &ice_json);
                            }
                        }
                        "pong" => {
                            if let Some(t0) = msg.t0 {
                                let rtt = ((now_sec * 1000.0) - t0).max(1.0).round() as u32;
                                let route = if transport.rtc_active { "UDP" } else { "SRV" };
                                link.record_rtt(rtt, route);
                            }
                        }
                        "rtc_answer" => {
                            if let Some(sdp) = msg.sdp {
                                rtc_bridge_remote_answer(&sdp);
                            }
                        }
                        "rtc_ice" => {
                            if let Some(cand) = msg.candidate {
                                rtc_bridge_remote_ice(&cand.to_string());
                            }
                        }
                        _ => {}
                    }
                }
            }
            WsEvent::Message(WsMessage::Binary(data)) => {
                handle_match_binary(
                    &data,
                    now_sec,
                    &mut link,
                    &mut transport,
                    &mut pb_ws,
                    &room,
                    &mut hud,
                );
            }
            WsEvent::Message(_) => {}
            WsEvent::Error(e) => {
                dropped_reason = Some(e);
            }
            WsEvent::Closed => {
                dropped_reason = Some("WS ditutup".to_string());
            }
        }
    }

    if let Some(reason) = dropped_reason {
        if !transport.rtc_active {
            rtc_bridge_stop();
            transport.sender = None;
            transport.receiver = None;
            schedule_reconnect(&mut link, &reason);
        }
    }

    // Retry OP_REGISTER every 700ms until OP_CONNECT (66) arrives.
    if link.status == MatchNetStatus::Registering && now_sec - link.last_reg_tx_sec >= 0.70 {
        let pkt = build_handshake(
            OP_REGISTER,
            link.slot,
            link.account_id,
            link.room_key,
            None,
        );
        send_raw_packet(&mut transport, pkt, true);
        link.last_reg_tx_sec = now_sec;
    }

    // Keep-alive UDP ping (every 2.0s) and header OP_PING (every 3.0s) while registered.
    if link.registered && now_sec - link.last_ping_tx_sec >= 2.0 {
        let ping_json = serde_json::json!({ "t": "ping", "t0": now_sec * 1000.0 }).to_string();
        if transport.rtc_active {
            if !rtc_bridge_send_text(&ping_json) {
                transport.rtc_active = false;
                if let Some(tx) = transport.sender.as_mut() {
                    tx.send(WsMessage::Text(ping_json));
                }
            }
        } else if let Some(tx) = transport.sender.as_mut() {
            tx.send(WsMessage::Text(ping_json));
        }

        let udp_ping = build_ping(
            link.slot,
            link.account_id,
            link.room_key,
            link.link_time_sec(),
        );
        send_raw_packet(&mut transport, udp_ping, false);
        link.last_ping_tx_sec = now_sec;
    }

    // Flush queued outgoing game actions (`ActionOut`).
    if link.registered && !link.outgoing_actions.is_empty() {
        let mut reliable = false;
        let mut combined = Vec::new();
        while let Some(act) = link.outgoing_actions.pop_front() {
            if !act.hits.is_empty()
                || act.drop.is_some()
                || act.pickup.is_some()
                || act.radio.is_some()
                || act.weapon.is_some()
            {
                reliable = true;
            }
            let enc = encode_user_action(link.slot as u16, &act);
            combined.extend_from_slice(&enc);
        }
        if !combined.is_empty() {
            let hdr = MatchHeader {
                opcode: OP_PVP,
                slot: link.slot,
                time: link.link_time_sec(),
                round: link.round,
                length: 0,
                respawn: link.respawn,
                round_number: 0,
                account_id: link.account_id,
                unk1: 0,
                unk2: 0,
            };
            let pkt = build_game_data(hdr, &combined, link.room_key, None);
            send_raw_packet(&mut transport, pkt, reliable);
            link.tx_packets = link.tx_packets.saturating_add(1);
        }
    }

    // Flush queued mission/vote control messages onto the PB Game WS.
    if pb_ws.game.connected_ack {
        while let Some((site_idx, pos)) = link.pending_bomb_plants.pop_front() {
            let mut w = pb_proto_pb::packet::Writer::new(32);
            w.write_d(link.slot as u32)
                .write_c(site_idx as u8)
                .write_d(0)
                .write_t(pos[0])
                .write_t(pos[1])
                .write_t(pos[2]);
            pb_ws
                .game
                .send_packet(op::BATTLE_MISSION_BOMB_INSTALL_REQ, Some(&w.into_bytes()));
        }
        if link.pending_bomb_defuse {
            link.pending_bomb_defuse = false;
            let mut w = pb_proto_pb::packet::Writer::new(8);
            w.write_d(link.slot as u32);
            pb_ws
                .game
                .send_packet(op::BATTLE_MISSION_BOMB_UNINSTALL_REQ, Some(&w.into_bytes()));
        }
        while let Some(target_slot) = link.pending_vote_kicks.pop_front() {
            let mut w = pb_proto_pb::packet::Writer::new(8);
            w.write_c(target_slot as u8).write_c(0);
            pb_ws
                .game
                .send_packet(op::VOTE_KICK_START_REQ, Some(&w.into_bytes()));
        }
    }

    // Phase-locked jitter interpolation step.
    link.remote_players = link.jitter.sample_all(now_sec, dt_sec);
    hud.match_ping_ms = link.rtt_ms;
    hud.match_route_tag = link.route_tag.clone();
}

fn handle_match_binary(
    data: &[u8],
    now_sec: f64,
    link: &mut MatchLinkClient,
    transport: &mut MatchLinkTransport,
    pb_ws: &mut PbWsTransport,
    room: &RoomState,
    hud: &mut MatchHudState,
) {
    if data.is_empty() {
        return;
    }
    let op_byte = data[0];
    if op_byte == OP_CONNECT {
        link.registered = true;
        link.status = if transport.rtc_active {
            MatchNetStatus::ConnectedRtc
        } else {
            MatchNetStatus::ConnectedWs
        };
        if link.rtt_ms.is_none() {
            link.route_tag = link.status.route_label().to_string();
            link.status_label = format!("{} · SINKRON", link.route_tag);
        }
        return;
    }

    // Dedicated relay replies with OP_PVE (4) or encrypted broadcast 132.
    if op_byte == OP_PVE || op_byte == 132 {
        let Some((hdr, raw_actions)) = decode_server_game_data(data) else {
            return;
        };
        link.rx_packets = link.rx_packets.saturating_add(1);
        let actions = decode_actions(&raw_actions);
        let sender_time_sec = hdr.time as f64;
        for act in actions {
            if act.slot == link.slot as u16 {
                continue;
            }
            link.jitter.push_action(&act, sender_time_sec, now_sec);

            if let Some(fire) = act.fire {
                link.incoming_events.push_back(RemoteActionEvent::Fire {
                    slot: act.slot,
                    info: fire,
                });
            }
            if !act.hits.is_empty() {
                link.incoming_events.push_back(RemoteActionEvent::Hits {
                    attacker_slot: act.slot,
                    hits: act.hits.clone(),
                });
            }
            if let Some(death) = act.death {
                link.incoming_events.push_back(RemoteActionEvent::Death {
                    victim_slot: act.slot,
                    death,
                });
            }
            if let Some(radio) = act.radio {
                link.incoming_events.push_back(RemoteActionEvent::Radio {
                    slot: act.slot,
                    radio,
                });
            }
            if let Some(drop) = act.drop {
                link.incoming_events.push_back(RemoteActionEvent::Drop {
                    slot: act.slot,
                    drop,
                });
            }
            if let Some(pickup) = act.pickup {
                link.incoming_events
                    .push_back(RemoteActionEvent::Pickup {
                        slot: act.slot,
                        pickup,
                    });
            }
            if let Some(grenade) = act.grenade {
                link.incoming_events
                    .push_back(RemoteActionEvent::Grenade {
                        slot: act.slot,
                        grenade,
                    });
            }
            if let Some(dropped) = act.dropped {
                link.incoming_events
                    .push_back(RemoteActionEvent::DroppedWeapon {
                        slot: act.slot,
                        dropped,
                    });
            }

            // Killer reports death kill-confirmation to Game server via TCP BATTLE_DEATH_REQ (4099)
            // when victim marks itself dead (`hp == 0`, `action_state.value = killer+1 | (hs ? 0x80 : 0)`).
            if let (Some(hp), Some(st)) = (act.hp, act.action_state) {
                if hp == 0 && st.value > 0 {
                    let killer_slot = (st.value & 0x7F).saturating_sub(1);
                    let is_hs = (st.value & 0x80) != 0;
                    if killer_slot == link.slot {
                        let prev_mark = link.last_death_report_key.get(&act.slot).copied();
                        if prev_mark != Some(st.value) {
                            link.last_death_report_key.insert(act.slot, st.value);
                            send_battle_death_req(
                                pb_ws,
                                room,
                                hud,
                                killer_slot,
                                act.slot as u8,
                                is_hs,
                            );
                        }
                    }
                } else if hp > 0 {
                    link.last_death_report_key.remove(&act.slot);
                }
            }
        }
    }
}

fn send_battle_death_req(
    pb_ws: &mut PbWsTransport,
    room: &RoomState,
    hud: &MatchHudState,
    killer_slot: u8,
    victim_slot: u8,
    headshot: bool,
) {
    let weapon_id = if hud.weapon_id > 0 {
        hud.weapon_id
    } else {
        100003001
    };
    let mut w = pb_proto_pb::packet::Writer::new(32);
    w.write_c(1) // 1 kill entry
        .write_c(killer_slot)
        .write_c(victim_slot)
        .write_d(weapon_id)
        .write_c(if headshot { 1 } else { 0 })
        .write_c(0);
    if room.room_id > 0 {
        pb_ws
            .game
            .send_packet(op::BATTLE_DEATH_REQ, Some(&w.into_bytes()));
    }
}

fn handle_rtc_bridge_event(
    json_str: &str,
    now_sec: f64,
    link: &mut MatchLinkClient,
    transport: &mut MatchLinkTransport,
) {
    let Ok(msg) = serde_json::from_str::<MatchSignalMsg>(json_str) else {
        return;
    };
    match msg.t.as_str() {
        "rtc_offer" => {
            if let (Some(sdp), Some(tx)) = (msg.sdp, transport.sender.as_mut()) {
                let out = serde_json::json!({ "t": "rtc_offer", "sdp": sdp }).to_string();
                tx.send(WsMessage::Text(out));
            }
        }
        "rtc_ice" => {
            if let (Some(cand), Some(tx)) = (msg.candidate, transport.sender.as_mut()) {
                let out = serde_json::json!({ "t": "rtc_ice", "candidate": cand }).to_string();
                tx.send(WsMessage::Text(out));
            }
        }
        "rtc_open" => {
            transport.rtc_active = true;
            link.ping_samples.clear();
            if link.registered {
                link.status = MatchNetStatus::ConnectedRtc;
            }
            link.route_tag = "UDP".to_string();
            link.last_ping_tx_sec = 0.0;
        }
        "rtc_close" => {
            if transport.rtc_active {
                transport.rtc_active = false;
                link.ping_samples.clear();
                if link.registered {
                    link.status = MatchNetStatus::ConnectedWs;
                }
                link.route_tag = "SRV".to_string();
                link.last_ping_tx_sec = 0.0;
            }
        }
        "rtc_pong" => {
            if let Some(t0) = msg.t0 {
                let rtt = ((now_sec * 1000.0) - t0).max(1.0).round() as u32;
                let route = msg.route.as_deref().unwrap_or("UDP");
                link.record_rtt(rtt, route);
            }
        }
        "rtc_data" => {
            if let Some(b64) = msg.data_b64 {
                use base64::Engine as _;
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                    // Note: Match actions decoded identically regardless of channel.
                    if !bytes.is_empty() && bytes[0] == OP_CONNECT {
                        link.registered = true;
                        link.status = MatchNetStatus::ConnectedRtc;
                        link.route_tag = "UDP".to_string();
                    } else if !bytes.is_empty() && (bytes[0] == OP_PVE || bytes[0] == 132) {
                        if let Some((hdr, raw_actions)) = decode_server_game_data(&bytes) {
                            link.rx_packets = link.rx_packets.saturating_add(1);
                            let sender_time_sec = hdr.time as f64;
                            for act in decode_actions(&raw_actions) {
                                if act.slot != link.slot as u16 {
                                    link.jitter.push_action(&act, sender_time_sec, now_sec);
                                }
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

fn send_raw_packet(transport: &mut MatchLinkTransport, bytes: Vec<u8>, reliable: bool) {
    if transport.rtc_active {
        if rtc_bridge_send_bytes(&bytes, reliable) {
            return;
        }
        transport.rtc_active = false;
    }
    if let Some(tx) = transport.sender.as_mut() {
        tx.send(WsMessage::Binary(bytes));
    }
}

pub fn resolve_match_ws_url(base_raw: &str, room_key_str: &str, slot: u8) -> String {
    let trimmed = base_raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut base = trimmed
        .replace("https://", "wss://")
        .replace("http://", "ws://");
    if !base.starts_with("ws://") && !base.starts_with("wss://") {
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(w) = web_sys::window() {
                if let (Ok(proto), Ok(host)) = (w.location().protocol(), w.location().host()) {
                    let ws_proto = if proto == "https:" { "wss:" } else { "ws:" };
                    base = format!("{ws_proto}//{host}{}", if base.starts_with('/') { base } else { format!("/{base}") });
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if base.starts_with('/') {
                base = format!("ws://127.0.0.1:8090{base}");
            } else {
                base = format!("ws://{base}");
            }
        }
    }
    let clean = base
        .trim_end_matches('/')
        .trim_end_matches("/tcp")
        .trim_end_matches('/');
    let path_base = if clean.ends_with("/match") {
        clean.to_string()
    } else {
        format!("{clean}/match")
    };
    format!("{path_base}?room={room_key_str}&slot={slot}")
}

#[cfg(target_arch = "wasm32")]
fn get_rtc_bridge() -> Option<js_sys::Object> {
    let w = web_sys::window()?;
    let val = js_sys::Reflect::get(&w, &wasm_bindgen::JsValue::from_str("__pbRtcBridge")).ok()?;
    if val.is_null() || val.is_undefined() {
        None
    } else {
        Some(js_sys::Object::from(val))
    }
}

#[cfg(target_arch = "wasm32")]
fn rtc_bridge_start(session_key: &str, ice_servers_json: &str) {
    if let Some(bridge) = get_rtc_bridge() {
        if let Ok(f_val) = js_sys::Reflect::get(&bridge, &wasm_bindgen::JsValue::from_str("start")) {
            if let Some(func) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&f_val) {
                let _ = func.call2(
                    &bridge,
                    &wasm_bindgen::JsValue::from_str(session_key),
                    &wasm_bindgen::JsValue::from_str(ice_servers_json),
                );
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn rtc_bridge_start(_session_key: &str, _ice_servers_json: &str) {}

#[cfg(target_arch = "wasm32")]
fn rtc_bridge_stop() {
    if let Some(bridge) = get_rtc_bridge() {
        if let Ok(f_val) = js_sys::Reflect::get(&bridge, &wasm_bindgen::JsValue::from_str("stop")) {
            if let Some(func) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&f_val) {
                let _ = func.call0(&bridge);
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn rtc_bridge_stop() {}

#[cfg(target_arch = "wasm32")]
fn rtc_bridge_remote_answer(sdp: &str) {
    if let Some(bridge) = get_rtc_bridge() {
        if let Ok(f_val) =
            js_sys::Reflect::get(&bridge, &wasm_bindgen::JsValue::from_str("setRemoteAnswer"))
        {
            if let Some(func) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&f_val) {
                let _ = func.call1(&bridge, &wasm_bindgen::JsValue::from_str(sdp));
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn rtc_bridge_remote_answer(_sdp: &str) {}

#[cfg(target_arch = "wasm32")]
fn rtc_bridge_remote_ice(candidate_json: &str) {
    if let Some(bridge) = get_rtc_bridge() {
        if let Ok(f_val) =
            js_sys::Reflect::get(&bridge, &wasm_bindgen::JsValue::from_str("addRemoteIce"))
        {
            if let Some(func) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&f_val) {
                let _ = func.call1(&bridge, &wasm_bindgen::JsValue::from_str(candidate_json));
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn rtc_bridge_remote_ice(_candidate_json: &str) {}

#[cfg(target_arch = "wasm32")]
fn rtc_bridge_send_bytes(bytes: &[u8], reliable: bool) -> bool {
    if let Some(bridge) = get_rtc_bridge() {
        if let Ok(f_val) =
            js_sys::Reflect::get(&bridge, &wasm_bindgen::JsValue::from_str("sendBytes"))
        {
            if let Some(func) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&f_val) {
                let arr = js_sys::Uint8Array::from(bytes);
                if let Ok(res) = func.call2(&bridge, &arr, &wasm_bindgen::JsValue::from_bool(reliable))
                {
                    return res.as_bool().unwrap_or(false);
                }
            }
        }
    }
    false
}

#[cfg(not(target_arch = "wasm32"))]
fn rtc_bridge_send_bytes(_bytes: &[u8], _reliable: bool) -> bool {
    false
}

#[cfg(target_arch = "wasm32")]
fn rtc_bridge_send_text(text: &str) -> bool {
    if let Some(bridge) = get_rtc_bridge() {
        if let Ok(f_val) =
            js_sys::Reflect::get(&bridge, &wasm_bindgen::JsValue::from_str("sendText"))
        {
            if let Some(func) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&f_val) {
                if let Ok(res) = func.call1(&bridge, &wasm_bindgen::JsValue::from_str(text)) {
                    return res.as_bool().unwrap_or(false);
                }
            }
        }
    }
    false
}

#[cfg(not(target_arch = "wasm32"))]
fn rtc_bridge_send_text(_text: &str) -> bool {
    false
}

#[cfg(target_arch = "wasm32")]
fn rtc_bridge_poll() -> Vec<String> {
    let mut out = Vec::new();
    if let Some(bridge) = get_rtc_bridge() {
        if let Ok(f_val) =
            js_sys::Reflect::get(&bridge, &wasm_bindgen::JsValue::from_str("drainEvents"))
        {
            if let Some(func) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&f_val) {
                if let Ok(arr_val) = func.call0(&bridge) {
                    let arr = js_sys::Array::from(&arr_val);
                    for i in 0..arr.length() {
                        if let Some(s) = arr.get(i).as_string() {
                            out.push(s);
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn rtc_bridge_poll() -> Vec<String> {
    Vec::new()
}
