use crate::{MatchServer, PeerHandle};
use bytes::Bytes;
use pb_proto_matchudp::datagram::read_header;
use serde::Deserialize;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use webrtc::api::setting_engine::SettingEngine;
use webrtc::api::{APIBuilder, API};
use webrtc::data_channel::data_channel_init::RTCDataChannelInit;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::data_channel::RTCDataChannel;
use webrtc::ice::network_type::NetworkType;
use webrtc::ice::udp_mux::{UDPMux, UDPMuxDefault, UDPMuxParams};
use webrtc::ice::udp_network::UDPNetwork;
use webrtc::ice_transport::ice_candidate::RTCIceCandidateInit;
use webrtc::ice_transport::ice_candidate_type::RTCIceCandidateType;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;

const RTC_REL_QUEUE_CAP: usize = 64;
const RTC_UNREL_QUEUE_CAP: usize = 8;
const RTC_UNREL_BACKPRESSURE_BYTES: usize = 16_384;

pub struct RtcEngine {
    local_addr: SocketAddr,
    udp_mux: Arc<dyn UDPMux + Send + Sync>,
    api: API,
}

#[derive(Clone)]
pub(crate) struct RtcChannels {
    pub rel_tx: mpsc::Sender<Bytes>,
    pub unrel_tx: mpsc::Sender<Bytes>,
}

#[derive(Default)]
pub(crate) struct PeerRtcState {
    pub pc: Option<Arc<RTCPeerConnection>>,
    pub pending_ice: Vec<RTCIceCandidateInit>,
    pub channels: Option<RtcChannels>,
    pub writer_task: Option<tokio::task::JoinHandle<()>>,
}

fn resolve_udp4_addr(raw: &str) -> Result<SocketAddr, String> {
    let trimmed = raw.trim();
    let normalized = if trimmed.starts_with(':') {
        format!("0.0.0.0{trimmed}")
    } else {
        trimmed.to_string()
    };
    let addrs = normalized
        .to_socket_addrs()
        .map_err(|e| format!("resolve udp {raw}: {e}"))?;
    addrs
        .into_iter()
        .find(|a| a.is_ipv4())
        .ok_or_else(|| format!("resolve udp {raw}: no IPv4 address"))
}

impl RtcEngine {
    pub fn new(udp_addr: &str, public_ip: &str) -> Result<Option<Self>, String> {
        let addr = udp_addr.trim();
        if addr.is_empty() || addr.eq_ignore_ascii_case("off") || addr.eq_ignore_ascii_case("none")
        {
            return Ok(None);
        }

        let bind_addr = resolve_udp4_addr(addr)?;
        let std_sock = std::net::UdpSocket::bind(bind_addr)
            .map_err(|e| format!("listen udp {bind_addr}: {e}"))?;
        std_sock
            .set_nonblocking(true)
            .map_err(|e| format!("nonblocking udp {bind_addr}: {e}"))?;

        let sock_ref = socket2::SockRef::from(&std_sock);
        let _ = sock_ref.set_recv_buffer_size(4 * 1024 * 1024);
        let _ = sock_ref.set_send_buffer_size(4 * 1024 * 1024);

        let udp_socket = tokio::net::UdpSocket::from_std(std_sock)
            .map_err(|e| format!("tokio udp {bind_addr}: {e}"))?;
        let local_addr = udp_socket
            .local_addr()
            .map_err(|e| format!("local_addr udp {bind_addr}: {e}"))?;

        let udp_mux = UDPMuxDefault::new(UDPMuxParams::new(udp_socket));
        let udp_mux_dyn: Arc<dyn UDPMux + Send + Sync> = udp_mux;

        let mut se = SettingEngine::default();
        se.set_udp_network(UDPNetwork::Muxed(Arc::clone(&udp_mux_dyn)));
        se.set_network_types(vec![NetworkType::Udp4]);
        if local_addr.ip().is_loopback() {
            se.set_include_loopback_candidate(true);
        }
        let pub_ip = public_ip.trim();
        if !pub_ip.is_empty() {
            se.set_nat_1to1_ips(vec![pub_ip.to_string()], RTCIceCandidateType::Host);
        }
        se.set_ice_timeouts(
            Some(Duration::from_secs(6)),
            Some(Duration::from_secs(15)),
            Some(Duration::from_secs(2)),
        );

        let api = APIBuilder::new().with_setting_engine(se).build();
        Ok(Some(Self {
            local_addr,
            udp_mux: udp_mux_dyn,
            api,
        }))
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub async fn close(&self) {
        let _ = self.udp_mux.close().await;
    }
}

fn is_current_pc(peer: &PeerHandle, pc: &Arc<RTCPeerConnection>) -> bool {
    peer.rtc
        .lock()
        .pc
        .as_ref()
        .is_some_and(|cur| Arc::ptr_eq(cur, pc))
}

fn mark_dc_bit(peer: &PeerHandle, pc: &Arc<RTCPeerConnection>, bit: u8, up: bool) {
    if !is_current_pc(peer, pc) {
        return;
    }
    loop {
        let cur = peer.dc_open_mask.load(Ordering::Acquire);
        let next = if up { cur | bit } else { cur & !bit };
        if peer
            .dc_open_mask
            .compare_exchange(cur, next, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            let active = next == 3 && !peer.closed.load(Ordering::Acquire);
            peer.rtc_active.store(active, Ordering::Release);
            return;
        }
    }
}

fn wire_data_channel(
    srv: Arc<MatchServer>,
    peer: Arc<PeerHandle>,
    pc: Arc<RTCPeerConnection>,
    dc: Arc<RTCDataChannel>,
    dc_unrel: Arc<RTCDataChannel>,
    bit: u8,
) {
    let peer_open = Arc::clone(&peer);
    let pc_open = Arc::clone(&pc);
    dc.on_open(Box::new(move || {
        let peer_open = Arc::clone(&peer_open);
        let pc_open = Arc::clone(&pc_open);
        Box::pin(async move {
            mark_dc_bit(&peer_open, &pc_open, bit, true);
        })
    }));

    let peer_close = Arc::clone(&peer);
    let pc_close = Arc::clone(&pc);
    dc.on_close(Box::new(move || {
        let peer_close = Arc::clone(&peer_close);
        let pc_close = Arc::clone(&pc_close);
        Box::pin(async move {
            mark_dc_bit(&peer_close, &pc_close, bit, false);
        })
    }));

    let dc_self = Arc::clone(&dc);
    dc.on_message(Box::new(move |msg: DataChannelMessage| {
        let srv = Arc::clone(&srv);
        let peer = Arc::clone(&peer);
        let dc_self = Arc::clone(&dc_self);
        let dc_unrel = Arc::clone(&dc_unrel);
        Box::pin(async move {
            if peer.closed.load(Ordering::Relaxed) {
                return;
            }
            if msg.is_string {
                #[derive(Deserialize)]
                struct PingMsg {
                    t: String,
                    #[serde(default)]
                    t0: f64,
                }
                if let Ok(pm) = serde_json::from_slice::<PingMsg>(&msg.data) {
                    if pm.t == "ping" {
                        let pong = format!("{{\"t\":\"pong\",\"t0\":{}}}", pm.t0);
                        if (peer.dc_open_mask.load(Ordering::Acquire) & 2) != 0 {
                            let _ = dc_unrel.send_text(pong).await;
                        } else {
                            let _ = dc_self.send_text(pong).await;
                        }
                    }
                }
                return;
            }
            if msg.data.len() < 22 {
                return;
            }
            if let Some(h) = read_header(&msg.data) {
                if h.slot as i32 == peer.slot {
                    srv.engine
                        .receive_in_room(peer.room_id_key, &peer.id, &msg.data);
                }
            }
        })
    }));
}

pub(crate) async fn handle_rtc_offer(
    srv: Arc<MatchServer>,
    peer: Arc<PeerHandle>,
    offer_sdp: String,
) {
    let Some(rtc) = srv.rtc.as_ref() else {
        return;
    };
    if peer.closed.load(Ordering::Acquire) || offer_sdp.is_empty() {
        return;
    }

    let pc = match rtc
        .api
        .new_peer_connection(RTCConfiguration::default())
        .await
    {
        Ok(pc) => Arc::new(pc),
        Err(e) => {
            tracing::warn!("[match-rtc] {} new PeerConnection error: {e}", peer.id);
            return;
        }
    };

    let dc_rel = match pc
        .create_data_channel(
            "rel",
            Some(RTCDataChannelInit {
                negotiated: Some(0),
                ordered: Some(true),
                ..Default::default()
            }),
        )
        .await
    {
        Ok(dc) => dc,
        Err(_) => {
            let _ = pc.close().await;
            return;
        }
    };

    let dc_unrel = match pc
        .create_data_channel(
            "unrel",
            Some(RTCDataChannelInit {
                negotiated: Some(1),
                ordered: Some(false),
                max_retransmits: Some(0),
                ..Default::default()
            }),
        )
        .await
    {
        Ok(dc) => dc,
        Err(_) => {
            let _ = pc.close().await;
            return;
        }
    };

    let (rel_tx, mut rel_rx) = mpsc::channel::<Bytes>(RTC_REL_QUEUE_CAP);
    let (unrel_tx, mut unrel_rx) = mpsc::channel::<Bytes>(RTC_UNREL_QUEUE_CAP);
    let dc_rel_w = Arc::clone(&dc_rel);
    let dc_unrel_w = Arc::clone(&dc_unrel);
    let peer_w = Arc::clone(&peer);
    let writer_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                biased;
                rel = rel_rx.recv() => {
                    let Some(data) = rel else { break };
                    if dc_rel_w.send(&data).await.is_err() {
                        peer_w.rtc_active.store(false, Ordering::Release);
                        break;
                    }
                }
                unrel = unrel_rx.recv() => {
                    let Some(data) = unrel else { break };
                    if dc_unrel_w.buffered_amount().await > RTC_UNREL_BACKPRESSURE_BYTES {
                        continue;
                    }
                    if dc_unrel_w.send(&data).await.is_err() {
                        peer_w.rtc_active.store(false, Ordering::Release);
                        break;
                    }
                }
            }
        }
    });

    let (old_pc, old_writer, pending) = {
        let mut st = peer.rtc.lock();
        let old_pc = st.pc.replace(Arc::clone(&pc));
        let old_writer = st.writer_task.replace(writer_task);
        st.channels = Some(RtcChannels { rel_tx, unrel_tx });
        peer.dc_open_mask.store(0, Ordering::Release);
        peer.rtc_active.store(false, Ordering::Release);
        let pending = std::mem::take(&mut st.pending_ice);
        (old_pc, old_writer, pending)
    };
    if let Some(w) = old_writer {
        w.abort();
    }
    if let Some(old) = old_pc {
        let _ = old.close().await;
    }

    wire_data_channel(
        Arc::clone(&srv),
        Arc::clone(&peer),
        Arc::clone(&pc),
        Arc::clone(&dc_rel),
        Arc::clone(&dc_unrel),
        1,
    );
    wire_data_channel(
        Arc::clone(&srv),
        Arc::clone(&peer),
        Arc::clone(&pc),
        Arc::clone(&dc_unrel),
        Arc::clone(&dc_unrel),
        2,
    );

    let peer_state = Arc::clone(&peer);
    let pc_state = Arc::clone(&pc);
    pc.on_peer_connection_state_change(Box::new(move |st: RTCPeerConnectionState| {
        let peer_state = Arc::clone(&peer_state);
        let pc_state = Arc::clone(&pc_state);
        Box::pin(async move {
            if !is_current_pc(&peer_state, &pc_state) {
                return;
            }
            if matches!(
                st,
                RTCPeerConnectionState::Failed
                    | RTCPeerConnectionState::Disconnected
                    | RTCPeerConnectionState::Closed
            ) {
                peer_state.rtc_active.store(false, Ordering::Release);
            }
        })
    }));

    let offer = match RTCSessionDescription::offer(offer_sdp) {
        Ok(o) => o,
        Err(e) => {
            tracing::warn!("[match-rtc] {} invalid offer SDP: {e}", peer.id);
            let _ = pc.close().await;
            return;
        }
    };
    if let Err(e) = pc.set_remote_description(offer).await {
        tracing::warn!("[match-rtc] {} SetRemoteDescription error: {e}", peer.id);
        let _ = pc.close().await;
        return;
    }

    for cand in pending {
        let _ = pc.add_ice_candidate(cand).await;
    }

    let answer = match pc.create_answer(None).await {
        Ok(a) => a,
        Err(e) => {
            tracing::warn!("[match-rtc] {} CreateAnswer error: {e}", peer.id);
            let _ = pc.close().await;
            return;
        }
    };

    let mut gather_done = pc.gathering_complete_promise().await;
    if let Err(e) = pc.set_local_description(answer).await {
        tracing::warn!("[match-rtc] {} SetLocalDescription error: {e}", peer.id);
        let _ = pc.close().await;
        return;
    }

    let _ = tokio::time::timeout(Duration::from_secs(2), gather_done.recv()).await;

    if peer.closed.load(Ordering::Acquire) {
        let _ = pc.close().await;
        return;
    }
    let Some(ld) = pc.local_description().await else {
        return;
    };
    let resp = serde_json::json!({
        "t": "rtc_answer",
        "sdp": ld.sdp,
    })
    .to_string();
    peer.enqueue_control(resp);
}

pub(crate) async fn handle_rtc_ice(
    srv: Arc<MatchServer>,
    peer: Arc<PeerHandle>,
    raw_cand: serde_json::Value,
) {
    if srv.rtc.is_none() || peer.closed.load(Ordering::Acquire) {
        return;
    }
    let Ok(cand) = serde_json::from_value::<RTCIceCandidateInit>(raw_cand) else {
        return;
    };
    if cand.candidate.is_empty() {
        return;
    }
    let pc_opt = peer.rtc.lock().pc.clone();
    if let Some(pc) = pc_opt {
        if pc.remote_description().await.is_some() {
            let _ = pc.add_ice_candidate(cand).await;
            return;
        }
    }
    let mut st = peer.rtc.lock();
    if st.pending_ice.len() < 32 {
        st.pending_ice.push(cand);
    }
}

pub(crate) async fn close_peer_rtc(peer: Arc<PeerHandle>) {
    peer.rtc_active.store(false, Ordering::Release);
    peer.dc_open_mask.store(0, Ordering::Release);
    let (pc, writer) = {
        let mut st = peer.rtc.lock();
        st.channels = None;
        st.pending_ice.clear();
        (st.pc.take(), st.writer_task.take())
    };
    if let Some(w) = writer {
        w.abort();
    }
    if let Some(pc) = pc {
        let _ = pc.close().await;
    }
}
