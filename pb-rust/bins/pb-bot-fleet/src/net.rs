use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use pb_proto_matchudp::actions::{
    decode_actions, encode_user_action, ActionIn, ActionOut,
};
use pb_proto_matchudp::datagram::{
    build_game_data, build_handshake, decode_server_game_data, MatchHeader, RoomKey, OP_CONNECT,
    OP_PVE, OP_REGISTER,
};
use pb_proto_pb::cmess::{
    build_encrypted_frame, cmess_encrypt, next_session_seed, read_connect_ack, FrameDecoder,
    MODE_AUTH,
};
use pb_proto_pb::packet::{Reader, Writer};
use rand::RngCore;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

const DEFAULT_UFL: &str = "c9bb7c4f004ede8ed47e11ca58721167";

pub const WIRE_EMPTY: u8 = 0;
pub const WIRE_CLOSE: u8 = 1;
pub const WIRE_NORMAL: u8 = 12;
pub const WIRE_READY: u8 = 13;
pub const WIRE_LOAD: u8 = 14;

pub const ROOM_STATE_READY: u8 = 1;

#[derive(Debug, Clone)]
pub struct RoomInfo {
    pub room_id: i32,
    pub name: String,
    pub map_id: u8,
    pub rule: u8,
    pub stage: u8,
    pub room_type: u8,
    pub state: u8,
    pub players: u8,
    pub slots: u8,
    pub weapons_flag: u16,
    pub flag: u32,
}

#[derive(Debug, Clone)]
pub struct RoomSummary {
    pub room_id: i32,
    pub name: String,
    pub map_id: u8,
    pub rule: u8,
    pub stage: u8,
    pub room_type: u8,
    pub state: u8,
    pub players: u8,
    pub slot_count: u8,
    pub ping: u8,
    pub weapons_flag: u16,
    pub flag: u32,
    pub new_int: u32,
    pub leader_name: String,
    pub kill_time: u32,
    pub limit: u8,
    pub watch_rule_flag: u8,
    pub balance_type: u16,
    pub random_maps: [u8; 24],
    pub countdown: u8,
    pub leader_addr: [u8; 4],
    pub kill_cam: u8,
}

#[derive(Debug, Clone, Default)]
pub struct SlotInfo {
    pub slot: usize,
    pub state: u8,
    pub team: u8,
    pub nick: String,
    pub rank: u8,
}

#[derive(Debug, Clone)]
pub struct MatchEndpoint {
    pub slot: u8,
    pub unique_room_id: u32,
    pub room_seed: u32,
    pub signal_ticket: String,
    pub match_url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum BombNetEvent {
    Planted {
        slot: u32,
        zone: u8,
        pos: [f32; 3],
        fuse: Option<f32>,
    },
    Defused {
        slot: u32,
    },
}

#[derive(Debug, Clone)]
pub struct RoundStartEvent {
    pub round: u8,
    pub slots_flag: u32,
    pub swap: bool,
}

#[derive(Debug, Clone)]
pub struct RoundEndEvent {
    pub winner: u8,
    pub motive: u8,
}

#[derive(Debug, Clone)]
pub struct SignalInfo {
    pub ticket: String,
    pub match_mode: Option<String>,
    pub match_url: Option<String>,
}

pub struct PbWsConn {
    client_key: [u8; 16],
    seed: Mutex<i32>,
    out_tx: mpsc::UnboundedSender<Message>,
    pkt_tx: broadcast::Sender<(u16, Vec<u8>)>,
    enter_ticket: Arc<Mutex<Option<String>>>,
    signal_info: Arc<Mutex<Option<SignalInfo>>>,
    open: Arc<AtomicBool>,
}

impl PbWsConn {
    pub async fn connect(gw_ws: &str, target: &str) -> Result<Arc<Self>, String> {
        let url = format!("{}/tcp?target={target}", gw_ws.trim_end_matches('/'));
        let (ws_stream, _) = connect_async(&url)
            .await
            .map_err(|e| format!("{target}: connect {url}: {e}"))?;
        let (mut write, mut read) = ws_stream.split();

        let mut decoder = FrameDecoder::default();
        let connect_ack = tokio::time::timeout(Duration::from_secs(8), async {
            while let Some(msg) = read.next().await {
                match msg {
                    Ok(Message::Binary(chunk)) => {
                        for frame in decoder.push(&chunk) {
                            if !frame.encrypted && frame.payload.len() >= 2 {
                                let op = u16::from_le_bytes([frame.payload[0], frame.payload[1]]);
                                if op == 2306 {
                                    return read_connect_ack(&frame.payload)
                                        .map_err(|e| format!("bad 2306: {e}"));
                                }
                            }
                        }
                    }
                    Ok(Message::Close(_)) => return Err(format!("{target}: closed before 2306")),
                    Err(e) => return Err(format!("{target}: ws err: {e}")),
                    _ => {}
                }
            }
            Err(format!("{target}: eof before 2306"))
        })
        .await
        .map_err(|_| format!("{target}: timeout waiting 2306"))??;

        let mut client_key = [0u8; 16];
        if connect_ack.modulus.len() >= 32 {
            client_key.copy_from_slice(&connect_ack.modulus[16..32]);
        }

        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Message>();
        let (pkt_tx, _) = broadcast::channel::<(u16, Vec<u8>)>(256);
        let enter_ticket = Arc::new(Mutex::new(None));
        let signal_info = Arc::new(Mutex::new(None));
        let open = Arc::new(AtomicBool::new(true));

        let conn = Arc::new(Self {
            client_key,
            seed: Mutex::new(connect_ack.session_seed as i32),
            out_tx,
            pkt_tx: pkt_tx.clone(),
            enter_ticket: Arc::clone(&enter_ticket),
            signal_info: Arc::clone(&signal_info),
            open: Arc::clone(&open),
        });

        let open_w = Arc::clone(&open);
        tokio::spawn(async move {
            while let Some(msg) = out_rx.recv().await {
                if write.send(msg).await.is_err() {
                    break;
                }
            }
            open_w.store(false, Ordering::Release);
            let _ = write.close().await;
        });

        let open_r = Arc::clone(&open);
        tokio::spawn(async move {
            while let Some(msg) = read.next().await {
                match msg {
                    Ok(Message::Binary(chunk)) => {
                        for frame in decoder.push(&chunk) {
                            if frame.encrypted || frame.payload.len() < 2 {
                                continue;
                            }
                            let op = u16::from_le_bytes([frame.payload[0], frame.payload[1]]);
                            let _ = pkt_tx.send((op, frame.payload[2..].to_vec()));
                        }
                    }
                    Ok(Message::Text(txt)) => {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(txt.as_str()) {
                            match v.get("t").and_then(|x| x.as_str()) {
                                Some("enterTicket") => {
                                    if let Some(tok) = v.get("ticket").and_then(|x| x.as_str()) {
                                        *enter_ticket.lock() = Some(tok.to_string());
                                    }
                                }
                                Some("signalTicket") => {
                                    if let Some(tok) = v.get("ticket").and_then(|x| x.as_str()) {
                                        *signal_info.lock() = Some(SignalInfo {
                                            ticket: tok.to_string(),
                                            match_mode: v
                                                .get("matchMode")
                                                .and_then(|x| x.as_str())
                                                .map(ToOwned::to_owned),
                                            match_url: v
                                                .get("matchUrl")
                                                .and_then(|x| x.as_str())
                                                .map(ToOwned::to_owned),
                                        });
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    Ok(Message::Close(_)) | Err(_) => break,
                    _ => {}
                }
            }
            open_r.store(false, Ordering::Release);
        });

        // Keep-alive every 30s
        let weak = Arc::downgrade(&conn);
        tokio::spawn(async move {
            let mut iv = tokio::time::interval(Duration::from_secs(30));
            iv.tick().await;
            loop {
                iv.tick().await;
                let Some(c) = weak.upgrade() else { break };
                if !c.is_open() {
                    break;
                }
                c.send(2309, &[]);
            }
        });

        Ok(conn)
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<(u16, Vec<u8>)> {
        self.pkt_tx.subscribe()
    }

    pub fn send(&self, opcode: u16, body: &[u8]) {
        if !self.is_open() {
            return;
        }
        let next = {
            let mut s = self.seed.lock();
            *s = next_session_seed(*s);
            *s
        };
        let mut w = Writer::new(4 + body.len());
        w.write_h(opcode).write_h(next as u16).write_b(body);
        let plain = w.into_bytes();
        let enc = cmess_encrypt(&self.client_key, &plain, MODE_AUTH, None);
        let frame = build_encrypted_frame(&enc);
        let _ = self.out_tx.send(Message::Binary(frame.into()));
    }

    pub fn send_text(&self, val: &serde_json::Value) {
        if !self.is_open() {
            return;
        }
        if let Ok(s) = serde_json::to_string(val) {
            let _ = self.out_tx.send(Message::Text(s.into()));
        }
    }

    pub async fn wait_for(&self, opcode: u16, timeout_ms: u64) -> Result<Vec<u8>, String> {
        let mut rx = self.subscribe();
        tokio::time::timeout(Duration::from_millis(timeout_ms), async move {
            loop {
                match rx.recv().await {
                    Ok((op, body)) if op == opcode => return Ok(body),
                    Ok(_) => continue,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => return Err(format!("closed waiting for {opcode}")),
                }
            }
        })
        .await
        .map_err(|_| format!("timeout waiting for opcode {opcode}"))?
    }

    pub fn close(&self) {
        self.open.store(false, Ordering::Release);
        let _ = self.out_tx.send(Message::Close(None));
    }
}

pub struct AuthLoginOutput {
    pub player_id: i64,
    pub username: String,
    pub server_id: i32,
    pub enter_ticket: Option<String>,
}

pub async fn auth_login(
    gw_ws: &str,
    token_b64: &str,
    client_version: (u8, u8),
) -> Result<AuthLoginOutput, String> {
    let conn = PbWsConn::connect(gw_ws, "auth-bot").await?;
    let tok_bytes = B64
        .decode(token_b64.trim())
        .map_err(|e| format!("bad token base64: {e}"))?;
    let mut mac = [0u8; 6];
    rand::thread_rng().fill_bytes(&mut mac);
    mac[0] = (mac[0] & 0xfe) | 0x02;

    let mut login_body = Writer::new(128);
    login_body
        .write_b(&[0x00, 0x57, 0x45, 0x42])
        .write_b(&mac)
        .zeros(21)
        .write_h(1280)
        .write_h(720)
        .zeros(10)
        .write_c(DEFAULT_UFL.len() as u8)
        .write_s(DEFAULT_UFL, DEFAULT_UFL.len())
        .zeros(16)
        .write_c(9)
        .write_c(client_version.0)
        .write_c(client_version.1)
        .zeros(1)
        .write_h(tok_bytes.len() as u16)
        .write_b(&tok_bytes);

    let mut rx = conn.subscribe();
    conn.send(1281, &login_body.into_bytes());

    let ack_1283 = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match rx.recv().await {
                Ok((1283, b)) => return Ok(b),
                Ok(_) => continue,
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return Err("auth closed before 1283".to_string()),
            }
        }
    })
    .await
    .map_err(|_| "timeout waiting 1283".to_string())??;

    let mut r = Reader::new(&ack_1283, 0);
    let _ = r.read_h().map_err(|e| e.to_string())?;
    let _vkey = r.read_d().map_err(|e| e.to_string())?;
    r.skip(3 + 9 + 4 + 2 + 16).map_err(|e| e.to_string())?;
    let pid_len = r.read_c().map_err(|e| e.to_string())? as usize;
    let (player_id, username) = if pid_len > 0 {
        let _ = r.read_s(pid_len).map_err(|e| e.to_string())?;
        let _ = r.read_c().map_err(|e| e.to_string())?;
        let ulen = r.read_c().map_err(|e| e.to_string())? as usize;
        let u = r.read_s(ulen).map_err(|e| e.to_string())?;
        let pid = r.read_q().map_err(|e| e.to_string())?;
        (pid, u)
    } else {
        r.skip(10).map_err(|e| e.to_string())?;
        (0, String::new())
    };
    let err = r.read_d().map_err(|e| e.to_string())?;
    if err != 0 {
        conn.close();
        return Err(format!("auth login error 0x{err:08x}"));
    }

    // 2399 -> 2400 server list
    let srv_fut = conn.wait_for(2400, 5000);
    conn.send(2399, &[]);
    let srv_bytes = srv_fut.await?;
    let mut sr = Reader::new(&srv_bytes, 0);
    let _ = sr.read_h().map_err(|e| e.to_string())?;
    let cnt = sr.read_c().map_err(|e| e.to_string())? as usize;
    let mut server_id = 1i32;
    for i in 0..cnt {
        let _online = sr.read_d().map_err(|e| e.to_string())?;
        sr.skip(8).map_err(|e| e.to_string())?;
        let port = sr.read_h().map_err(|e| e.to_string())? as i32;
        sr.skip(1 + 2 + 4 + 11 + 4).map_err(|e| e.to_string())?;
        if i > 0 {
            let by_port = port - 39190;
            server_id = if by_port >= 1 { by_port } else { i as i32 };
            break;
        }
    }

    // 2328 -> 2329 USER_LEAVE
    let leave_fut = conn.wait_for(2329, 3000);
    conn.send(2328, &[]);
    let _ = leave_fut.await;
    let enter_ticket = conn.enter_ticket.lock().clone();
    conn.close();

    Ok(AuthLoginOutput {
        player_id,
        username,
        server_id,
        enter_ticket,
    })
}

pub struct BotGameClient {
    pub conn: Arc<PbWsConn>,
    pub username: String,
    pub player_id: i64,
    pub server_id: i32,
    pub state: Arc<Mutex<RoomSharedState>>,
}

#[derive(Default)]
pub struct RoomSharedState {
    pub room: Option<RoomSummary>,
    pub my_slot: i32,
    pub leader_slot: i32,
    pub slots: Vec<SlotInfo>,
    pub started: bool,
    pub battle_started: bool,
    pub ended: bool,
    pub kicked: bool,
    pub round: u8,
    pub round_start: Option<RoundStartEvent>,
    pub round_end: Option<RoundEndEvent>,
    pub bomb_events: Vec<BombNetEvent>,
    pub deaths: Vec<(u8, u32)>,
}

impl RoomSharedState {
    fn reset_slots() -> Vec<SlotInfo> {
        (0..18)
            .map(|i| SlotInfo {
                slot: i,
                state: 0,
                team: (i % 2) as u8,
                nick: String::new(),
                rank: 0,
            })
            .collect()
    }
}

impl BotGameClient {
    pub async fn enter(
        gw_ws: &str,
        auth: &AuthLoginOutput,
        channel_idx: u16,
    ) -> Result<Arc<Self>, String> {
        let target = format!("game{}", auth.server_id);
        let conn = PbWsConn::connect(gw_ws, &target).await?;
        if let Some(tok) = &auth.enter_ticket {
            conn.send_text(&serde_json::json!({ "t": "enter", "ticket": tok }));
        }

        let enter_ack = conn.wait_for(2331, 10_000);
        let mut ew = Writer::new(32);
        ew.write_c(auth.username.len() as u8)
            .write_s(&auth.username, auth.username.len())
            .write_q(auth.player_id as u64);
        conn.send(2330, &ew.into_bytes());
        let eb = enter_ack.await?;
        let mut er = Reader::new(&eb, 0);
        let err = er.read_d().map_err(|e| e.to_string())?;
        if err != 0 {
            conn.close();
            return Err(format!("USER_ENTER error 0x{err:08x}"));
        }

        // Brief wait for USER_ENTER pushes (up to 3082).
        let _ = conn.wait_for(3082, 2000).await;

        // SELECT_CHANNEL (2334 -> 2335)
        let ch_ack = conn.wait_for(2335, 5000);
        let mut cw = Writer::new(8);
        cw.write_d(auth.server_id as u32).write_h(channel_idx);
        conn.send(2334, &cw.into_bytes());
        let cb = ch_ack.await?;
        let mut cr = Reader::new(&cb, 0);
        let _ = cr.read_h().map_err(|e| e.to_string())?;
        let cerr = cr.read_d().map_err(|e| e.to_string())?;
        if cerr != 0 {
            conn.close();
            return Err(format!("SELECT_CHANNEL error 0x{cerr:08x}"));
        }

        // LOBBY_ENTER (2583 -> 2584)
        let lb_ack = conn.wait_for(2584, 5000);
        conn.send(2583, &[]);
        let lb = lb_ack.await?;
        let mut lr = Reader::new(&lb, 0);
        let lerr = lr.read_d().map_err(|e| e.to_string())?;
        if lerr != 0 {
            conn.close();
            return Err(format!("LOBBY_ENTER error 0x{lerr:08x}"));
        }

        let state = Arc::new(Mutex::new(RoomSharedState {
            my_slot: -1,
            leader_slot: -1,
            slots: RoomSharedState::reset_slots(),
            round: 1,
            ..Default::default()
        }));

        let client = Arc::new(Self {
            conn: Arc::clone(&conn),
            username: auth.username.clone(),
            player_id: auth.player_id,
            server_id: auth.server_id,
            state: Arc::clone(&state),
        });

        // Room event listener loop
        let mut rx = conn.subscribe();
        let st_clone = Arc::clone(&state);
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok((op, body)) => handle_room_push(&st_clone, op, &body),
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        });

        Ok(client)
    }

    pub async fn get_room_list(&self) -> Result<Vec<RoomInfo>, String> {
        let ack = self.conn.wait_for(2588, 2500);
        self.conn.send(2587, &[]);
        let bytes = ack.await?;
        let mut r = Reader::new(&bytes, 0);
        let _total = r.read_d().map_err(|e| e.to_string())?;
        let _page = r.read_d().map_err(|e| e.to_string())?;
        let cnt = r.read_d().map_err(|e| e.to_string())? as usize;
        let mut rooms = Vec::with_capacity(cnt);
        for _ in 0..cnt {
            let room_id = r.read_signed_d().map_err(|e| e.to_string())?;
            let name = r.read_u(46).map_err(|e| e.to_string())?;
            let map_id = r.read_c().map_err(|e| e.to_string())?;
            let rule = r.read_c().map_err(|e| e.to_string())?;
            let stage = r.read_c().map_err(|e| e.to_string())?;
            let room_type = r.read_c().map_err(|e| e.to_string())?;
            let state = r.read_c().map_err(|e| e.to_string())?;
            let players = r.read_c().map_err(|e| e.to_string())?;
            let slots = r.read_c().map_err(|e| e.to_string())?;
            let _ping = r.read_c().map_err(|e| e.to_string())?;
            let weapons_flag = r.read_h().map_err(|e| e.to_string())?;
            let flag = r.read_d().map_err(|e| e.to_string())?;
            r.skip(7).map_err(|e| e.to_string())?;
            rooms.push(RoomInfo {
                room_id,
                name,
                map_id,
                rule,
                stage,
                room_type,
                state,
                players,
                slots,
                weapons_flag,
                flag,
            });
        }
        Ok(rooms)
    }

    pub async fn create_room(
        &self,
        name: &str,
        map_id: u8,
        rule: u8,
        stage: u8,
        room_type: u8,
        slots: u8,
    ) -> Result<RoomSummary, String> {
        let mut w = Writer::new(256);
        w.write_d(0)
            .write_u(name, 46)
            .write_c(map_id)
            .write_c(rule)
            .write_c(stage)
            .write_c(room_type)
            .write_c(ROOM_STATE_READY)
            .write_c(0)
            .write_c(slots)
            .write_c(0)
            .write_h(0x1ff)
            .write_d(0)
            .write_h(0)
            .write_d(0)
            .write_h(0)
            .write_u("", 66)
            .write_d(0x31)
            .write_c(0)
            .write_c(0)
            .write_h(0)
            .zeros(24)
            .write_c(1)
            .zeros(4)
            .write_c(0)
            .write_h(0)
            .write_s("", 4)
            .zeros(68)
            .write_c(0)
            .write_c(0)
            .write_c(0);
        let payload = w.into_bytes();

        for attempt in 0..3 {
            let fut = self.conn.wait_for(3593, 2000);
            self.conn.send(3592, &payload);
            if let Ok(bytes) = fut.await {
                let mut r = Reader::new(&bytes, 0);
                let id_or_err = r.read_d().map_err(|e| e.to_string())?;
                if r.remaining() < 246 {
                    return Err(format!("CREATE_ROOM error 0x{id_or_err:08x}"));
                }
                let summary = parse_room_info_block(&mut r)?;
                let mut st = self.state.lock();
                st.room = Some(summary.clone());
                st.my_slot = 0;
                st.leader_slot = 0;
                st.slots = RoomSharedState::reset_slots();
                st.slots[0] = SlotInfo {
                    slot: 0,
                    state: WIRE_NORMAL,
                    team: 0,
                    nick: summary.leader_name.clone(),
                    rank: 0,
                };
                st.started = false;
                st.battle_started = false;
                st.ended = false;
                st.kicked = false;
                return Ok(summary);
            }
            if attempt < 2 {
                tokio::time::sleep(Duration::from_millis(2500)).await;
            }
        }
        Err("CREATE_ROOM timeout".to_string())
    }

    pub fn set_balance_count(&self) {
        let Some(rm) = self.state.lock().room.clone() else {
            return;
        };
        let mut w = Writer::new(260);
        w.write_d(rm.room_id as u32)
            .write_u(&rm.name, 46)
            .write_c(rm.map_id)
            .write_c(rm.rule)
            .write_c(rm.stage)
            .write_c(rm.room_type)
            .write_c(rm.state.max(ROOM_STATE_READY))
            .write_c(rm.players)
            .write_c(rm.slot_count)
            .write_c(rm.ping)
            .write_h(rm.weapons_flag)
            .write_d(rm.flag)
            .write_h(0)
            .write_d(rm.new_int)
            .write_h(0)
            .write_u(&rm.leader_name, 66)
            .write_d(rm.kill_time)
            .write_c(rm.limit)
            .write_c(rm.watch_rule_flag)
            .write_h(1) // balanceType = 1 (Count)
            .write_b(&rm.random_maps)
            .write_c(rm.countdown)
            .write_b(&rm.leader_addr)
            .write_c(rm.kill_cam)
            .write_h(0)
            .write_c(0)
            .write_c(0);
        self.conn.send(3640, &w.into_bytes());
    }

    pub async fn join_room(&self, room_id: i32) -> Result<i32, String> {
        let mut w = Writer::new(12);
        w.write_d(room_id as u32)
            .write_s("", 4)
            .write_c(0)
            .write_c(0);
        let fut = self.conn.wait_for(3586, 5000);
        self.conn.send(3585, &w.into_bytes());
        let bytes = fut.await?;
        let mut r = Reader::new(&bytes, 0);
        let _ = r.read_h().map_err(|e| e.to_string())?;
        let err = r.read_d().map_err(|e| e.to_string())?;
        if err != 0 {
            return Err(format!("JOIN_ROOM error 0x{err:08x}"));
        }
        let n_teams = r.read_c().map_err(|e| e.to_string())? as usize;
        let mut teams = Vec::with_capacity(n_teams);
        for _ in 0..n_teams {
            teams.push(r.read_c().map_err(|e| e.to_string())?);
        }
        let n_slots = r.read_c().map_err(|e| e.to_string())? as usize;
        let mut slots = RoomSharedState::reset_slots();
        for i in 0..n_slots {
            let team = teams.get(i).copied().unwrap_or((i % 2) as u8);
            let s = parse_slot_record(&mut r, team)?;
            let idx = s.slot;
            if idx < slots.len() {
                slots[idx] = s;
            }
        }
        r.skip(4).map_err(|e| e.to_string())?;
        let leader_slot = r.read_c().map_err(|e| e.to_string())? as i32;
        r.skip(6).map_err(|e| e.to_string())?;
        let opt = r.read_b(175).map_err(|e| e.to_string())?;
        let basic = r.read_b(71).map_err(|e| e.to_string())?;
        let mut blob = [0u8; 246];
        blob[..71].copy_from_slice(&basic);
        blob[71..].copy_from_slice(&opt);
        let summary = parse_room_info_block(&mut Reader::new(&blob, 0))?;
        let my_slot = r.read_c().map_err(|e| e.to_string())? as i32;

        let mut st = self.state.lock();
        st.room = Some(summary);
        st.slots = slots;
        st.leader_slot = leader_slot;
        st.my_slot = my_slot;
        st.started = false;
        st.battle_started = false;
        st.ended = false;
        st.kicked = false;
        Ok(my_slot)
    }

    pub fn change_team(&self, team: u8) -> bool {
        let st = self.state.lock();
        let max_slots = st.room.as_ref().map_or(16, |r| r.slot_count as usize);
        let target = st
            .slots
            .iter()
            .find(|s| (s.slot % 2) as u8 == team && s.state == WIRE_EMPTY && s.slot < max_slots)
            .map(|s| s.slot);
        drop(st);
        let Some(slot) = target else { return false };
        let mut w = Writer::new(5);
        w.write_d(team as u32).write_c(slot as u8);
        self.conn.send(3609, &w.into_bytes());
        true
    }

    pub fn ready(&self) {
        let mut w = Writer::new(5);
        w.write_c(0).write_d(0);
        self.conn.send(5123, &w.into_bytes());
    }

    pub async fn loading_start(&self) -> Result<(), String> {
        let map_id = self.state.lock().room.as_ref().map_or(4, |r| r.map_id);
        let name = match map_id {
            4 => "M. Station",
            7 => "Burning Hall",
            2 => "Red Rock",
            36 => "Metro",
            _ => "Map",
        };
        let mut w = Writer::new(1 + name.len());
        w.write_c(name.len() as u8).write_s(name, name.len());
        let ack = self.conn.wait_for(3659, 5000);
        self.conn.send(3657, &w.into_bytes());
        ack.await?;
        Ok(())
    }

    pub async fn pre_start(&self) -> Result<MatchEndpoint, String> {
        let (map_id, rule, stage, room_type, my_slot) = {
            let st = self.state.lock();
            let rm = st
                .room
                .as_ref()
                .ok_or_else(|| "no room for preStart".to_string())?;
            (rm.map_id, rm.rule, rm.stage, rm.room_type, st.my_slot)
        };
        let mut w = Writer::new(4);
        w.write_c(map_id)
            .write_c(rule)
            .write_c(stage)
            .write_c(room_type);
        let payload = w.into_bytes();

        let mut rx = self.conn.subscribe();
        self.conn.send(5129, &payload);

        let bytes = tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                match rx.recv().await {
                    Ok((5130, b)) => {
                        let mut r = Reader::new(&b, 0);
                        let ok = r.read_d().unwrap_or(0);
                        let slot = r.read_d().unwrap_or(my_slot as u32) as i32;
                        if ok == 1 && slot != my_slot {
                            continue;
                        }
                        return Ok(b);
                    }
                    Ok(_) => continue,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => return Err("closed during preStart".to_string()),
                }
            }
        })
        .await
        .map_err(|_| "PRESTARTBATTLE timeout".to_string())??;

        let mut r = Reader::new(&bytes, 0);
        let ok = r.read_d().map_err(|e| e.to_string())?;
        if ok != 1 {
            return Err("PRESTARTBATTLE rejected".to_string());
        }
        let slot = r.read_d().map_err(|e| e.to_string())? as u8;
        let _udp_type = r.read_c().map_err(|e| e.to_string())?;
        r.skip(8).map_err(|e| e.to_string())?;
        let _port = r.read_h().map_err(|e| e.to_string())?;
        let unique_room_id = r.read_d().map_err(|e| e.to_string())?;
        let room_seed = r.read_d().map_err(|e| e.to_string())?;
        let sig = self
            .conn
            .signal_info
            .lock()
            .clone()
            .ok_or_else(|| "missing signalTicket".to_string())?;
        Ok(MatchEndpoint {
            slot,
            unique_room_id,
            room_seed,
            signal_ticket: sig.ticket,
            match_url: sig.match_url,
        })
    }

    pub fn start_battle(&self) {
        self.conn.send(5131, &[]);
    }

    pub fn send_respawn(&self, equip_ids: &[i32; 18], weapons_flag: u16) {
        let mut w = Writer::new(160);
        for (i, &item_id) in equip_ids.iter().enumerate() {
            let id = if (5..=7).contains(&i) { 0 } else { item_id };
            w.write_d(id as u32).write_d(0);
        }
        w.write_h(weapons_flag).write_d(0).write_d(0);
        self.conn.send(5137, &w.into_bytes());
    }

    pub fn report_kill(
        &self,
        my_slot: u8,
        victim_slot: u8,
        weapon_id: i32,
        headshot: bool,
        killer_pos: [f32; 3],
        victim_pos: [f32; 3],
    ) {
        let mut w = Writer::new(64);
        w.write_c(0)
            .write_c(1)
            .write_c(my_slot)
            .write_d(weapon_id as u32)
            .write_t(killer_pos[0])
            .write_t(killer_pos[1])
            .write_t(killer_pos[2])
            .write_c(0)
            .write_c(0);
        let death_type: u8 = if headshot { 3 } else { 1 };
        w.write_c(victim_slot)
            .write_c(((weapon_id / 100_000) % 100) as u8)
            .write_c((death_type << 4) | (victim_slot & 15))
            .write_h(0)
            .write_c(0)
            .write_t(victim_pos[0])
            .write_t(victim_pos[1])
            .write_t(victim_pos[2])
            .write_c(my_slot)
            .zeros(4);
        self.conn.send(5135, &w.into_bytes());
    }

    pub fn bomb_install(&self, slot: u8, zone: u8, pos: [f32; 3]) {
        let mut w = Writer::new(24);
        w.write_d(slot as u32)
            .write_c(zone)
            .write_d(0)
            .write_t(pos[0])
            .write_t(pos[1])
            .write_t(pos[2]);
        self.conn.send(5156, &w.into_bytes());
    }

    pub fn bomb_uninstall(&self, slot: u8) {
        let mut w = Writer::new(8);
        w.write_d(slot as u32);
        self.conn.send(5158, &w.into_bytes());
    }

    pub fn timer_sync(&self, time_remaining_s: i32) {
        let round = self.state.lock().round;
        let mut w = Writer::new(16);
        w.write_d(time_remaining_s.max(0) as u32)
            .write_t(0.0)
            .write_c(round)
            .write_c(5)
            .write_c(0)
            .write_h(30);
        self.conn.send(5168, &w.into_bytes());
    }

    pub fn give_up(&self) {
        let mut w = Writer::new(4);
        w.write_d(0);
        self.conn.send(5133, &w.into_bytes());
    }

    pub async fn leave_room(&self) {
        let ack = self.conn.wait_for(2584, 2000);
        self.conn.send(2583, &[]);
        let _ = ack.await;
        let mut st = self.state.lock();
        st.room = None;
        st.my_slot = -1;
    }
}

fn handle_room_push(st_arc: &Mutex<RoomSharedState>, op: u16, bytes: &[u8]) {
    let mut r = Reader::new(bytes, 0);
    let mut st = st_arc.lock();
    match op {
        3601 => {
            if let Ok(summary) = parse_room_info_block(&mut r) {
                st.room = Some(summary);
            }
        }
        3595 => {
            if let Ok(leader) = r.read_c() {
                st.leader_slot = leader as i32;
                let mut states = Vec::with_capacity(18);
                for _ in 0..18 {
                    let base = r.pos();
                    if r.read_h().is_err() {
                        break;
                    }
                    let state = r.read_c().unwrap_or(0);
                    let rank = r.read_c().unwrap_or(0);
                    r.set_pos((base + 2 + 36).min(bytes.len()));
                    let clan_len = r.read_c().unwrap_or(0) as usize;
                    r.set_pos((base + 2 + 37 + clan_len).min(bytes.len()));
                    states.push((state, rank));
                }
                for (i, &(state, rank)) in states.iter().enumerate() {
                    let team = r.read_c().unwrap_or_else(|_| st.slots[i].team);
                    if i < st.slots.len() {
                        st.slots[i].state = state;
                        st.slots[i].rank = rank;
                        st.slots[i].team = team;
                        if state == 0 || state == 1 {
                            st.slots[i].nick.clear();
                        }
                    }
                }
            }
        }
        3588 => {
            if r.read_h().is_ok() {
                if let Ok(team) = r.read_c() {
                    if let Ok(slot_info) = parse_slot_record(&mut r, team) {
                        let idx = slot_info.slot;
                        if idx < st.slots.len() {
                            st.slots[idx] = slot_info;
                        }
                    }
                }
            }
        }
        3622 => {
            if r.read_c().is_ok() {
                if let Ok(leader) = r.read_c() {
                    st.leader_slot = leader as i32;
                    let n = r.read_c().unwrap_or(0) as usize;
                    for _ in 0..n {
                        let Ok(old_s) = r.read_c() else { break };
                        let Ok(new_s) = r.read_c() else { break };
                        let _ = r.skip(2);
                        let old_idx = old_s as usize;
                        let new_idx = new_s as usize;
                        if old_idx < st.slots.len() && new_idx < st.slots.len() {
                            let mut moved = st.slots[old_idx].clone();
                            moved.slot = new_idx;
                            moved.team = (new_idx % 2) as u8;
                            st.slots[new_idx] = moved;
                            st.slots[old_idx] = SlotInfo {
                                slot: old_idx,
                                state: 0,
                                team: (old_idx % 2) as u8,
                                nick: String::new(),
                                rank: 0,
                            };
                            if st.my_slot == old_idx as i32 {
                                st.my_slot = new_idx as i32;
                            }
                        }
                    }
                }
            }
        }
        5127 => st.started = true,
        5132 => st.battle_started = true,
        5140 => st.ended = true,
        5149 => {
            if let Ok(l) = r.read_signed_d() {
                if (0..18).contains(&l) {
                    st.leader_slot = l;
                }
            }
        }
        5153 => {
            if let (Ok(round), Ok(_tl), Ok(slots_flag), Ok(swap)) =
                (r.read_c(), r.read_d(), r.read_d(), r.read_c())
            {
                st.round = round;
                st.round_start = Some(RoundStartEvent {
                    round,
                    slots_flag,
                    swap: swap != 0,
                });
            }
        }
        5155 => {
            if let (Ok(winner), Ok(motive)) = (r.read_c(), r.read_c()) {
                st.round_end = Some(RoundEndEvent { winner, motive });
            }
        }
        5157 => {
            if let (Ok(slot), Ok(zone), Ok(h16), Ok(px), Ok(py), Ok(pz)) = (
                r.read_d(),
                r.read_c(),
                r.read_h(),
                r.read_t(),
                r.read_t(),
                r.read_t(),
            ) {
                let fuse = if (h16 & 0x8000) != 0 {
                    Some(((h16 & 0x7fff) as f32) / 10.0)
                } else {
                    None
                };
                st.bomb_events.push(BombNetEvent::Planted {
                    slot,
                    zone,
                    pos: [px, py, pz],
                    fuse,
                });
            }
        }
        5159 => {
            if let Ok(slot) = r.read_d() {
                st.bomb_events.push(BombNetEvent::Defused { slot });
            }
        }
        5136 => {
            if let (Ok(_kt), Ok(count), Ok(killer), Ok(wid)) =
                (r.read_c(), r.read_c(), r.read_c(), r.read_d())
            {
                let _ = (count, wid);
                st.deaths.push((killer, wid));
            }
        }
        3075 | 3076 => st.kicked = true,
        _ => {}
    }
}

fn parse_room_info_block(r: &mut Reader<'_>) -> Result<RoomSummary, String> {
    let start = r.pos();
    let room_id = r.read_signed_d().map_err(|e| e.to_string())?;
    let name = r.read_u(46).map_err(|e| e.to_string())?;
    let map_id = r.read_c().map_err(|e| e.to_string())?;
    let rule = r.read_c().map_err(|e| e.to_string())?;
    let stage = r.read_c().map_err(|e| e.to_string())?;
    let room_type = r.read_c().map_err(|e| e.to_string())?;
    let state = r.read_c().map_err(|e| e.to_string())?;
    let players = r.read_c().map_err(|e| e.to_string())?;
    let slot_count = r.read_c().map_err(|e| e.to_string())?;
    let ping = r.read_c().map_err(|e| e.to_string())?;
    let weapons_flag = r.read_h().map_err(|e| e.to_string())?;
    let flag = r.read_d().map_err(|e| e.to_string())?;
    let _ = r.read_h().map_err(|e| e.to_string())?;
    let new_int = r.read_d().map_err(|e| e.to_string())?;
    let _ = r.read_h().map_err(|e| e.to_string())?;
    let leader_name = r.read_u(66).map_err(|e| e.to_string())?;
    let kill_time = r.read_d().map_err(|e| e.to_string())?;

    let mut limit = 0;
    let mut watch_rule_flag = 0;
    let mut balance_type = 0;
    let mut random_maps = [0u8; 24];
    let mut countdown = 5;
    let mut leader_addr = [0u8; 4];
    let mut kill_cam = 0;
    if r.remaining() >= 34 {
        limit = r.read_c().unwrap_or(0);
        watch_rule_flag = r.read_c().unwrap_or(0);
        balance_type = r.read_h().unwrap_or(0);
        if let Ok(rm) = r.read_b(24) {
            random_maps.copy_from_slice(&rm);
        }
        countdown = r.read_c().unwrap_or(5);
        if let Ok(la) = r.read_b(4) {
            leader_addr.copy_from_slice(&la);
        }
        kill_cam = r.read_c().unwrap_or(0);
    }
    let target_pos = (start + 246).min(start + r.remaining() + (r.pos() - start));
    r.set_pos(target_pos);

    Ok(RoomSummary {
        room_id,
        name,
        map_id,
        rule,
        stage,
        room_type,
        state,
        players,
        slot_count,
        ping,
        weapons_flag,
        flag,
        new_int,
        leader_name,
        kill_time,
        limit,
        watch_rule_flag,
        balance_type,
        random_maps,
        countdown,
        leader_addr,
        kill_cam,
    })
}

fn parse_slot_record(r: &mut Reader<'_>, team: u8) -> Result<SlotInfo, String> {
    let base = r.pos();
    let state = r.read_c().map_err(|e| e.to_string())?;
    let rank = r.read_c().map_err(|e| e.to_string())?;
    r.set_pos(base + 36);
    let _clan = r.read_u(34).map_err(|e| e.to_string())?;
    let slot = r.read_c().map_err(|e| e.to_string())? as usize;
    let nick = r.read_u(66).map_err(|e| e.to_string())?;
    r.set_pos(base + 142);
    Ok(SlotInfo {
        slot,
        state,
        team,
        nick,
        rank,
    })
}

#[derive(Deserialize)]
struct MatchReadyMsg {
    t: String,
}

pub struct MatchWsLink {
    pub slot: u8,
    pub account_id: u8,
    pub room_key: RoomKey,
    out_tx: mpsc::UnboundedSender<Vec<u8>>,
    pub incoming_rx: Mutex<mpsc::UnboundedReceiver<ActionIn>>,
    pub registered: Arc<AtomicBool>,
    pub open: Arc<AtomicBool>,
}

impl MatchWsLink {
    pub async fn connect(
        default_gw_ws: &str,
        ep: &MatchEndpoint,
        account_id: u8,
    ) -> Result<Arc<Self>, String> {
        let base_ws = ep
            .match_url
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(default_gw_ws)
            .trim_end_matches('/');
        let key_str = format!("{:x}-{:x}", ep.unique_room_id, ep.room_seed);
        let url = format!("{base_ws}/match?room={key_str}&slot={}", ep.slot);
        let (ws_stream, _) = connect_async(&url)
            .await
            .map_err(|e| format!("match connect {url}: {e}"))?;
        let (mut write, mut read) = ws_stream.split();

        let auth_json = serde_json::json!({
            "t": "auth",
            "ticket": ep.signal_ticket,
        })
        .to_string();
        write
            .send(Message::Text(auth_json.into()))
            .await
            .map_err(|e| format!("match auth send: {e}"))?;

        tokio::time::timeout(Duration::from_secs(8), async {
            while let Some(msg) = read.next().await {
                match msg {
                    Ok(Message::Text(txt)) => {
                        if let Ok(m) = serde_json::from_str::<MatchReadyMsg>(txt.as_str()) {
                            if m.t == "ready" {
                                return Ok(());
                            }
                        }
                    }
                    Ok(Message::Close(_)) => return Err("match closed before ready".to_string()),
                    Err(e) => return Err(format!("match ws err: {e}")),
                    _ => {}
                }
            }
            Err("match eof before ready".to_string())
        })
        .await
        .map_err(|_| "match ready timeout".to_string())??;

        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();
        let (in_tx, in_rx) = mpsc::unbounded_channel::<ActionIn>();
        let registered = Arc::new(AtomicBool::new(false));
        let open = Arc::new(AtomicBool::new(true));
        let room_key = RoomKey {
            unique_room_id: ep.unique_room_id,
            room_seed: ep.room_seed,
        };

        let (ready_tx, ready_rx) = oneshot::channel::<()>();
        let mut ready_tx = Some(ready_tx);

        let open_w = Arc::clone(&open);
        tokio::spawn(async move {
            while let Some(bin) = out_rx.recv().await {
                if write.send(Message::Binary(bin.into())).await.is_err() {
                    break;
                }
            }
            open_w.store(false, Ordering::Release);
            let _ = write.close().await;
        });

        let reg_r = Arc::clone(&registered);
        let open_r = Arc::clone(&open);
        let my_slot = ep.slot as u16;
        tokio::spawn(async move {
            while let Some(msg) = read.next().await {
                match msg {
                    Ok(Message::Binary(data)) => {
                        if data.is_empty() {
                            continue;
                        }
                        if data[0] == OP_CONNECT {
                            reg_r.store(true, Ordering::Release);
                            if let Some(tx) = ready_tx.take() {
                                let _ = tx.send(());
                            }
                        } else if data[0] == OP_PVE {
                            if let Some((_hdr, raw_actions)) = decode_server_game_data(&data) {
                                for act in decode_actions(&raw_actions) {
                                    if act.slot == my_slot {
                                        continue;
                                    }
                                    let _ = in_tx.send(act);
                                }
                            }
                        }
                    }
                    Ok(Message::Close(_)) | Err(_) => break,
                    _ => {}
                }
            }
            open_r.store(false, Ordering::Release);
        });

        // Register handshake (retry until OP_CONNECT)
        let reg_pkt = build_handshake(OP_REGISTER, ep.slot, account_id, room_key, None);
        let _ = out_tx.send(reg_pkt.clone());
        let reg_wait = tokio::time::timeout(Duration::from_secs(6), async {
            let mut iv = tokio::time::interval(Duration::from_millis(600));
            iv.tick().await;
            tokio::pin!(ready_rx);
            loop {
                tokio::select! {
                    _ = &mut ready_rx => return Ok(()),
                    _ = iv.tick() => {
                        if !open.load(Ordering::Acquire) {
                            return Err("match closed before OP_CONNECT".to_string());
                        }
                        let _ = out_tx.send(reg_pkt.clone());
                    }
                }
            }
        })
        .await;
        if reg_wait.is_err() {
            open.store(false, Ordering::Release);
            return Err("timeout waiting OP_CONNECT".to_string());
        }

        Ok(Arc::new(Self {
            slot: ep.slot,
            account_id,
            room_key,
            out_tx,
            incoming_rx: Mutex::new(in_rx),
            registered,
            open,
        }))
    }

    pub fn send_action(&self, time_s: f32, round: u8, respawn: u8, action: &ActionOut) {
        if !self.open.load(Ordering::Acquire) || !self.registered.load(Ordering::Acquire) {
            return;
        }
        let act_bytes = encode_user_action(self.slot as u16, action);
        let dg = build_game_data(
            MatchHeader {
                slot: self.slot,
                time: time_s,
                round,
                respawn,
                account_id: self.account_id,
                ..Default::default()
            },
            &act_bytes,
            self.room_key,
            None,
        );
        let _ = self.out_tx.send(dg);
    }

    pub fn drain_incoming(&self) -> Vec<ActionIn> {
        let mut out = Vec::new();
        let mut rx = self.incoming_rx.lock();
        while let Ok(item) = rx.try_recv() {
            out.push(item);
        }
        out
    }

    pub fn close(&self) {
        self.open.store(false, Ordering::Release);
    }
}
