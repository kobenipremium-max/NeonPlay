pub use crate::cmess::write_connect_ack;
use crate::cmess::{
    build_server_frame, cmess_decrypt, next_session_seed, FrameDecoder, MODE_AUTH,
};
use crate::packet::Reader;
use axum::extract::ws::{Message, Utf8Bytes, WebSocket};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use rsa::traits::PublicKeyParts;
use rsa::RsaPrivateKey;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, Notify};

pub const MAX_FRAMES_PER_CHUNK: usize = 32;
pub const CRYPTO0: i32 = 29890;
pub const CRYPTO2: usize = 1360;
const OUT_QUEUE_CAP: usize = 128;
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Error, Clone)]
pub enum SessionError {
    #[error("rsa key generation failed: {0}")]
    Rsa(String),
}

struct BaseRsaKeypair {
    modulus: Vec<u8>,
    exponent: Vec<u8>,
}

static BASE_RSA: OnceLock<Result<BaseRsaKeypair, String>> = OnceLock::new();

pub fn generate_session_keys(session_id: u32) -> Result<(Vec<u8>, Vec<u8>), SessionError> {
    let base = BASE_RSA.get_or_init(|| {
        let mut rng = rand::thread_rng();
        let priv_key = RsaPrivateKey::new(&mut rng, CRYPTO2).map_err(|e| e.to_string())?;
        Ok(BaseRsaKeypair {
            modulus: priv_key.n().to_bytes_be(),
            exponent: priv_key.e().to_bytes_be(),
        })
    });
    let base = base.as_ref().map_err(|e| SessionError::Rsa(e.clone()))?;
    let mut modulus = base.modulus.clone();
    let exponent = base.exponent.clone();
    if modulus.len() >= 4 {
        let prefix = (session_id as i32).wrapping_add(CRYPTO0) as u32;
        modulus[0..4].copy_from_slice(&prefix.to_le_bytes());
    }
    Ok((modulus, exponent))
}

#[derive(Debug, Clone)]
pub struct TokenBucket {
    tokens: f64,
    burst: f64,
    rate: f64,
    last_ms: i64,
}

impl TokenBucket {
    pub fn new(burst: f64, rate: f64, now_ms: i64) -> Self {
        let b = if burst <= 0.0 { 60.0 } else { burst };
        let r = if rate <= 0.0 { 30.0 } else { rate };
        Self {
            tokens: b,
            burst: b,
            rate: r,
            last_ms: now_ms,
        }
    }

    pub fn take(&mut self, now_ms: i64) -> bool {
        let elapsed_sec = ((now_ms - self.last_ms).max(0) as f64) / 1000.0;
        self.tokens = (self.tokens + elapsed_sec * self.rate).min(self.burst);
        self.last_ms = now_ms;
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }
}

#[derive(Debug, Clone)]
pub struct SessionCryptoState {
    pub session_id: u32,
    pub session_seed: i32,
    pub next_seed: i32,
    pub client_key: [u8; 16],
    pub server_key: [u8; 16],
    pub first_pkt_id: u16,
    pub decoder: FrameDecoder,
    pub rate: TokenBucket,
}

impl SessionCryptoState {
    pub fn new(
        session_id: u32,
        session_seed: i32,
        modulus: &[u8],
        burst: f64,
        rate: f64,
        now_ms: i64,
    ) -> Self {
        let mut server_key = [0u8; 16];
        let mut client_key = [0u8; 16];
        if modulus.len() >= 32 {
            server_key.copy_from_slice(&modulus[..16]);
            client_key.copy_from_slice(&modulus[16..32]);
        }
        Self {
            session_id,
            session_seed,
            next_seed: session_seed,
            client_key,
            server_key,
            first_pkt_id: 0,
            decoder: FrameDecoder::default(),
            rate: TokenBucket::new(burst, rate, now_ms),
        }
    }

    pub fn decrypt_chunk(
        &mut self,
        chunk: &[u8],
        now_ms: i64,
        allowed_first: Option<&[u16]>,
    ) -> Result<Vec<(u16, Vec<u8>)>, &'static str> {
        let frames = self.decoder.push(chunk);
        if frames.len() > MAX_FRAMES_PER_CHUNK {
            return Err("too many frames in chunk");
        }
        let mut packets = Vec::with_capacity(frames.len());
        for f in frames {
            if !self.rate.take(now_ms) {
                return Err("packet rate exceeded");
            }
            if !f.encrypted {
                return Err("unencrypted frame rejected");
            }
            let Some(plain) = cmess_decrypt(&self.client_key, &f.payload, MODE_AUTH) else {
                return Err("CMessDecrypt failed");
            };
            if plain.len() < 4 {
                return Err("short plain packet");
            }
            let opcode = u16::from_le_bytes([plain[0], plain[1]]);
            let seed = u16::from_le_bytes([plain[2], plain[3]]) as i32;
            let mut matched = -1;
            let mut cur = self.next_seed;
            for _ in 0..16 {
                if seed == cur {
                    matched = cur;
                    break;
                }
                cur = next_session_seed(cur);
            }
            if matched < 0 {
                return Err("bad session seed");
            }
            self.next_seed = next_session_seed(matched);
            if self.first_pkt_id == 0 {
                self.first_pkt_id = opcode;
                if opcode == 0 {
                    return Err("zero first opcode");
                }
                if let Some(allowed) = allowed_first {
                    if !allowed.contains(&opcode) {
                        return Err("unexpected first opcode");
                    }
                }
            }
            packets.push((opcode, plain));
        }
        Ok(packets)
    }

    pub fn connect_ack_bytes(&self, modulus: &[u8], exponent: &[u8]) -> Vec<u8> {
        write_connect_ack(self.session_id, self.session_seed, modulus, exponent)
    }
}

#[derive(Debug, Clone, Default)]
pub struct SessionConfig {
    pub session_id: u32,
    pub remote_ip: String,
    /// `None` = Game rule (any non-zero first opcode); `Some` = Auth rule (allowlist).
    pub first_packet_ids: Option<Vec<u16>>,
    pub pkt_burst: f64,
    pub pkt_per_sec: f64,
    pub idle_kick_min: i32,
}

pub trait SessionHandler: Send + Sync {
    fn on_packet(&self, sess: &Arc<Session>, opcode: u16, r: &mut Reader<'_>, raw: &[u8]);
    fn on_text(&self, sess: &Arc<Session>, text: &[u8]) {
        let _ = (sess, text);
    }
    fn on_close(&self, sess: &Arc<Session>, destroy: bool) {
        let _ = (sess, destroy);
    }
    fn keep_idle(&self, sess: &Arc<Session>) -> bool {
        let _ = sess;
        false
    }
}

#[derive(Debug)]
enum OutFrame {
    Binary(Bytes),
    Text(Bytes),
    Close,
}

pub struct Session {
    pub session_id: u32,
    pub session_seed: i32,
    pub ip: String,
    pub client_key: [u8; 16],
    pub server_key: [u8; 16],

    cfg: SessionConfig,
    is_ws: bool,
    first_pkt_id: AtomicU16,
    last_activity: AtomicI64,
    last_input: AtomicI64,
    closed: AtomicBool,
    destroy_flag: AtomicBool,
    close_dispatched: AtomicBool,
    close_notify: Notify,
    out_tx: mpsc::Sender<OutFrame>,
    crypto: Mutex<SessionCryptoState>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl Session {
    fn new_with_keys(
        cfg: SessionConfig,
        is_ws: bool,
        modulus: &[u8],
    ) -> (Arc<Self>, mpsc::Receiver<OutFrame>) {
        let sid = cfg.session_id as i32;
        let span = (0x7fff - sid).max(1);
        let seed = sid + rand::thread_rng().gen_range(0..span);
        let now = now_ms();
        let crypto_state = SessionCryptoState::new(
            cfg.session_id,
            seed,
            modulus,
            cfg.pkt_burst,
            cfg.pkt_per_sec,
            now,
        );
        let client_key = crypto_state.client_key;
        let server_key = crypto_state.server_key;
        let (out_tx, out_rx) = mpsc::channel(OUT_QUEUE_CAP);
        let sess = Arc::new(Self {
            session_id: cfg.session_id,
            session_seed: seed,
            ip: cfg.remote_ip.clone(),
            client_key,
            server_key,
            cfg,
            is_ws,
            first_pkt_id: AtomicU16::new(0),
            last_activity: AtomicI64::new(now),
            last_input: AtomicI64::new(now),
            closed: AtomicBool::new(false),
            destroy_flag: AtomicBool::new(false),
            close_dispatched: AtomicBool::new(false),
            close_notify: Notify::new(),
            out_tx,
            crypto: Mutex::new(crypto_state),
        });
        (sess, out_rx)
    }

    pub fn first_pkt_id(&self) -> u16 {
        self.first_pkt_id.load(Ordering::Acquire)
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    pub fn destroy_flag(&self) -> bool {
        self.destroy_flag.load(Ordering::Acquire)
    }

    pub fn send(&self, payload: &[u8]) {
        if self.is_closed() || payload.is_empty() {
            return;
        }
        let frame = Bytes::from(build_server_frame(payload));
        let _ = self.out_tx.try_send(OutFrame::Binary(frame));
    }

    pub fn send_bytes(&self, payload: &[u8]) {
        self.send(payload);
    }

    pub fn send_text(&self, text: impl Into<String>) {
        if self.is_closed() || !self.is_ws {
            return;
        }
        let s: String = text.into();
        let _ = self
            .out_tx
            .try_send(OutFrame::Text(Bytes::from(s.into_bytes())));
    }

    pub fn send_json<T: serde::Serialize>(&self, value: &T) {
        if self.is_closed() || !self.is_ws {
            return;
        }
        if let Ok(vec) = serde_json::to_vec(value) {
            let _ = self.out_tx.try_send(OutFrame::Text(Bytes::from(vec)));
        }
    }

    pub fn close(&self, destroy: bool) {
        if self
            .closed
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            self.destroy_flag.store(destroy, Ordering::SeqCst);
            let _ = self.out_tx.try_send(OutFrame::Close);
            self.close_notify.notify_waiters();
        }
    }

    fn finish_close(self: &Arc<Self>, handler: &Arc<dyn SessionHandler>) {
        self.close(true);
        if self
            .close_dispatched
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            handler.on_close(self, self.destroy_flag());
        }
    }

    fn on_chunk(self: &Arc<Self>, chunk: &[u8], handler: &Arc<dyn SessionHandler>) {
        if self.is_closed() {
            return;
        }
        let now = now_ms();
        let packets = {
            let mut st = self.crypto.lock().unwrap();
            match st.decrypt_chunk(chunk, now, self.cfg.first_packet_ids.as_deref()) {
                Ok(pkts) => {
                    if st.first_pkt_id != 0 {
                        self.first_pkt_id.store(st.first_pkt_id, Ordering::Release);
                    }
                    pkts
                }
                Err(reason) => {
                    tracing::debug!("session {} dropped: {reason}", self.session_id);
                    drop(st);
                    self.close(true);
                    return;
                }
            }
        };
        for (opcode, plain) in packets {
            if self.is_closed() {
                return;
            }
            let pkt_now = now_ms();
            self.last_activity.store(pkt_now, Ordering::Relaxed);
            if opcode != 2309 && opcode != 2587 {
                self.last_input.store(pkt_now, Ordering::Relaxed);
            }
            let mut reader = Reader::new(&plain, 4);
            handler.on_packet(self, opcode, &mut reader, &plain);
        }
    }
}

fn handle_fast_text_ping(sess: &Arc<Session>, data: &[u8]) -> bool {
    if !data.windows(6).any(|w| w == b"\"ping\"") {
        return false;
    }
    #[derive(serde::Deserialize)]
    struct PingMsg {
        t: String,
        #[serde(default)]
        t0: Option<f64>,
    }
    let Ok(msg) = serde_json::from_slice::<PingMsg>(data) else {
        return false;
    };
    if msg.t != "ping" {
        return false;
    }
    sess.last_activity.store(now_ms(), Ordering::Relaxed);
    match msg.t0 {
        Some(t0) => sess.send_text(format!("{{\"t\":\"pong\",\"t0\":{t0}}}")),
        None => sess.send_text(r#"{"t":"pong"}"#),
    }
    true
}

fn spawn_idle_watcher(
    sess: Arc<Session>,
    handler: Arc<dyn SessionHandler>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let first_timer = tokio::time::sleep(Duration::from_secs(10));
        tokio::pin!(first_timer);
        let mut first_checked = false;
        let mut idle_tick = tokio::time::interval(Duration::from_secs(10));
        idle_tick.tick().await;

        loop {
            tokio::select! {
                _ = sess.close_notify.notified() => return,
                _ = &mut first_timer, if !first_checked => {
                    first_checked = true;
                    if sess.first_pkt_id() == 0 && !sess.is_closed() {
                        sess.close(true);
                        return;
                    }
                }
                _ = idle_tick.tick() => {
                    if sess.is_closed() {
                        return;
                    }
                    let now = now_ms();
                    if sess.cfg.idle_kick_min > 0
                        && now - sess.last_input.load(Ordering::Relaxed)
                            >= (sess.cfg.idle_kick_min as i64) * 60_000
                    {
                        if handler.keep_idle(&sess) {
                            sess.last_input.store(now, Ordering::Relaxed);
                        } else {
                            sess.close(true);
                            return;
                        }
                    }
                    if now - sess.last_activity.load(Ordering::Relaxed) >= 600_000 {
                        if handler.keep_idle(&sess) {
                            sess.last_activity.store(now - 300_000, Ordering::Relaxed);
                        } else {
                            sess.close(true);
                            return;
                        }
                    }
                }
            }
        }
    })
}

pub async fn run_ws_session(
    mut ws: WebSocket,
    cfg: SessionConfig,
    handler: Arc<dyn SessionHandler>,
) {
    let (modulus, exponent) = match generate_session_keys(cfg.session_id) {
        Ok(k) => k,
        Err(e) => {
            tracing::error!("session {} keygen error: {e}", cfg.session_id);
            let _ = ws.close().await;
            return;
        }
    };
    let (sess, mut out_rx) = Session::new_with_keys(cfg, true, &modulus);
    let ack = write_connect_ack(sess.session_id, sess.session_seed, &modulus, &exponent);
    sess.send(&ack);

    let (mut ws_tx, mut ws_rx) = ws.split();
    let sess_w = sess.clone();
    let writer_task = tokio::spawn(async move {
        while let Some(frame) = out_rx.recv().await {
            match frame {
                OutFrame::Binary(b) => {
                    if tokio::time::timeout(WRITE_TIMEOUT, ws_tx.send(Message::Binary(b)))
                        .await
                        .is_err()
                    {
                        sess_w.close(true);
                        break;
                    }
                }
                OutFrame::Text(b) => {
                    let Ok(txt) = Utf8Bytes::try_from(b) else {
                        continue;
                    };
                    if tokio::time::timeout(WRITE_TIMEOUT, ws_tx.send(Message::Text(txt)))
                        .await
                        .is_err()
                    {
                        sess_w.close(true);
                        break;
                    }
                }
                OutFrame::Close => {
                    let _ = tokio::time::timeout(Duration::from_secs(1), ws_tx.close()).await;
                    break;
                }
            }
        }
    });

    let idle_task = spawn_idle_watcher(sess.clone(), handler.clone());

    while !sess.is_closed() {
        tokio::select! {
            biased;
            _ = sess.close_notify.notified() => break,
            msg = ws_rx.next() => {
                let Some(Ok(msg)) = msg else { break };
                match msg {
                    Message::Text(txt) => {
                        let bytes = txt.as_bytes();
                        if !handle_fast_text_ping(&sess, bytes) {
                            handler.on_text(&sess, bytes);
                        }
                    }
                    Message::Binary(data) => {
                        sess.on_chunk(&data, &handler);
                    }
                    Message::Close(_) => break,
                    Message::Ping(_) | Message::Pong(_) => {}
                }
            }
        }
    }

    sess.finish_close(&handler);
    idle_task.abort();
    let _ = tokio::time::timeout(Duration::from_secs(1), writer_task).await;
}

pub async fn run_tcp_session(
    stream: TcpStream,
    cfg: SessionConfig,
    handler: Arc<dyn SessionHandler>,
) {
    let _ = stream.set_nodelay(true);
    let (modulus, exponent) = match generate_session_keys(cfg.session_id) {
        Ok(k) => k,
        Err(e) => {
            tracing::error!("session {} keygen error: {e}", cfg.session_id);
            return;
        }
    };
    let (sess, mut out_rx) = Session::new_with_keys(cfg, false, &modulus);
    let ack = write_connect_ack(sess.session_id, sess.session_seed, &modulus, &exponent);
    sess.send(&ack);

    let (mut rd, mut wr) = tokio::io::split(stream);
    let sess_w = sess.clone();
    let writer_task = tokio::spawn(async move {
        while let Some(frame) = out_rx.recv().await {
            match frame {
                OutFrame::Binary(b) => {
                    if tokio::time::timeout(WRITE_TIMEOUT, wr.write_all(&b))
                        .await
                        .is_err()
                    {
                        sess_w.close(true);
                        break;
                    }
                }
                OutFrame::Text(_) => {}
                OutFrame::Close => {
                    let _ = tokio::time::timeout(Duration::from_secs(1), wr.shutdown()).await;
                    break;
                }
            }
        }
    });

    let idle_task = spawn_idle_watcher(sess.clone(), handler.clone());
    let mut buf = [0u8; 8192];

    while !sess.is_closed() {
        tokio::select! {
            biased;
            _ = sess.close_notify.notified() => break,
            res = rd.read(&mut buf) => {
                match res {
                    Ok(0) | Err(_) => break,
                    Ok(n) => sess.on_chunk(&buf[..n], &handler),
                }
            }
        }
    }

    sess.finish_close(&handler);
    idle_task.abort();
    let _ = tokio::time::timeout(Duration::from_secs(1), writer_task).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmess::{build_encrypted_frame, cmess_encrypt, read_connect_ack};
    use crate::packet::Writer;
    use tokio::net::TcpListener;

    #[test]
    fn rsa_1360_and_connect_ack() {
        let (mod_bytes, exp_bytes) = generate_session_keys(42).expect("RSA 1360");
        assert!(mod_bytes.len() >= 160);
        assert!(!exp_bytes.is_empty());
        // Verify OnceLock reuse patches modulus[0..4] cleanly per session_id
        let (mod2, exp2) = generate_session_keys(99).expect("RSA 1360 cached");
        assert_eq!(exp_bytes, exp2);
        assert_eq!(&mod_bytes[4..], &mod2[4..]);
        assert_eq!(
            u32::from_le_bytes(mod2[0..4].try_into().unwrap()),
            (99 + CRYPTO0) as u32
        );
        let ack = write_connect_ack(42, 1234, &mod_bytes, &exp_bytes);
        assert_eq!(u16::from_le_bytes([ack[0], ack[1]]), 2306);
    }

    #[tokio::test]
    async fn tcp_session_handshake_and_packet_roundtrip() {
        struct EchoHandler {
            got_op: Mutex<Option<u16>>,
            closed: AtomicBool,
            done: Notify,
        }
        impl SessionHandler for EchoHandler {
            fn on_packet(
                &self,
                sess: &Arc<Session>,
                opcode: u16,
                _r: &mut Reader<'_>,
                _raw: &[u8],
            ) {
                *self.got_op.lock().unwrap() = Some(opcode);
                let mut w = Writer::new(8);
                w.write_h(2562).write_d(0);
                sess.send(&w.into_bytes());
                sess.close(false);
            }
            fn on_close(&self, _sess: &Arc<Session>, _destroy: bool) {
                self.closed.store(true, Ordering::SeqCst);
                self.done.notify_waiters();
            }
        }

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handler = Arc::new(EchoHandler {
            got_op: Mutex::new(None),
            closed: AtomicBool::new(false),
            done: Notify::new(),
        });
        let h_srv = handler.clone();
        let srv_task = tokio::spawn(async move {
            let (stream, peer) = listener.accept().await.unwrap();
            run_tcp_session(
                stream,
                SessionConfig {
                    session_id: 7,
                    remote_ip: peer.ip().to_string(),
                    first_packet_ids: Some(vec![2561]),
                    pkt_burst: 60.0,
                    pkt_per_sec: 30.0,
                    idle_kick_min: 0,
                },
                h_srv,
            )
            .await;
        });

        let mut client = TcpStream::connect(addr).await.unwrap();
        let mut buf = [0u8; 1024];
        let mut dec = FrameDecoder::default();
        let mut frames = Vec::new();
        while frames.is_empty() {
            let n = client.read(&mut buf).await.unwrap();
            assert!(n > 0);
            frames = dec.push(&buf[..n]);
        }
        let ack = read_connect_ack(&frames[0].payload).unwrap();
        let client_key = &ack.modulus[16..32];

        let mut pw = Writer::new(8);
        pw.write_h(2561).write_h(ack.session_seed);
        let ct = cmess_encrypt(client_key, &pw.into_bytes(), MODE_AUTH, None);
        let wire = build_encrypted_frame(&ct);
        client.write_all(&wire).await.unwrap();

        let mut resp_frames = Vec::new();
        while resp_frames.is_empty() {
            let n = client.read(&mut buf).await.unwrap();
            assert!(n > 0);
            resp_frames = dec.push(&buf[..n]);
        }
        assert_eq!(
            u16::from_le_bytes([resp_frames[0].payload[0], resp_frames[0].payload[1]]),
            2562
        );
        srv_task.await.unwrap();
        assert_eq!(*handler.got_op.lock().unwrap(), Some(2561));
        assert!(handler.closed.load(Ordering::SeqCst));
    }
}
