use pb_match_core::RespawnSyncIn;
use pb_match_server::MatchServer;
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::warn;

const BRIDGE_SHARDS: usize = 8;
const BRIDGE_QUEUE_CAP: usize = 128;

pub trait MatchBridge: Send + Sync {
    fn respawn_sync_direct(&self, input: RespawnSyncIn);
    fn round_sync_direct(&self, unique_room_id: u32, room_seed: u32, round: i32, team_swap: bool);
    fn end_room_direct(&self, unique_room_id: u32, room_seed: u32);
    fn disconnect_slot_direct(&self, key: &str, slot: i32);
    fn kick_slot_direct(&self, key: &str, slot: i32);
    fn set_leader_slot_direct(&self, unique_room_id: u32, room_seed: u32, leader_slot: i32);
}

#[derive(Clone)]
pub struct InProcessMatchBridge(pub Arc<MatchServer>);

impl InProcessMatchBridge {
    pub fn new(srv: Arc<MatchServer>) -> Self {
        Self(srv)
    }
}

impl MatchBridge for InProcessMatchBridge {
    fn respawn_sync_direct(&self, input: RespawnSyncIn) {
        self.0.respawn_sync_direct(input);
    }

    fn round_sync_direct(&self, unique_room_id: u32, room_seed: u32, round: i32, team_swap: bool) {
        self.0
            .round_sync_direct(unique_room_id, room_seed, round, team_swap);
    }

    fn end_room_direct(&self, unique_room_id: u32, room_seed: u32) {
        self.0.end_room_direct(unique_room_id, room_seed);
    }

    fn disconnect_slot_direct(&self, key: &str, slot: i32) {
        self.0.disconnect_slot_direct(key, slot);
    }

    fn kick_slot_direct(&self, key: &str, slot: i32) {
        self.0.kick_slot_direct(key, slot);
    }

    fn set_leader_slot_direct(&self, unique_room_id: u32, room_seed: u32, leader_slot: i32) {
        self.0
            .set_leader_slot_direct(unique_room_id, room_seed, leader_slot);
    }
}

impl MatchBridge for MatchServer {
    fn respawn_sync_direct(&self, input: RespawnSyncIn) {
        MatchServer::respawn_sync_direct(self, input);
    }

    fn round_sync_direct(&self, unique_room_id: u32, room_seed: u32, round: i32, team_swap: bool) {
        MatchServer::round_sync_direct(self, unique_room_id, room_seed, round, team_swap);
    }

    fn end_room_direct(&self, unique_room_id: u32, room_seed: u32) {
        MatchServer::end_room_direct(self, unique_room_id, room_seed);
    }

    fn disconnect_slot_direct(&self, key: &str, slot: i32) {
        MatchServer::disconnect_slot_direct(self, key, slot);
    }

    fn kick_slot_direct(&self, key: &str, slot: i32) {
        MatchServer::kick_slot_direct(self, key, slot);
    }

    fn set_leader_slot_direct(&self, unique_room_id: u32, room_seed: u32, leader_slot: i32) {
        MatchServer::set_leader_slot_direct(self, unique_room_id, room_seed, leader_slot);
    }
}

#[derive(Debug)]
struct BridgeReq {
    path: &'static str,
    body: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RoundReq {
    unique_room_id: u32,
    room_seed: u32,
    round: i32,
    team_swap: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EndReq {
    unique_room_id: u32,
    room_seed: u32,
}

#[derive(Serialize)]
struct SlotReq<'a> {
    key: &'a str,
    slot: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LeaderReq {
    unique_room_id: u32,
    room_seed: u32,
    leader_slot: i32,
}

pub struct RemoteMatchClient {
    base_url: String,
    secret: String,
    client: reqwest::Client,
    shards: [mpsc::Sender<BridgeReq>; BRIDGE_SHARDS],
}

impl RemoteMatchClient {
    pub fn new(base_url: &str, secret: &str) -> Arc<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .pool_max_idle_per_host(32)
            .pool_idle_timeout(Duration::from_secs(90))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        let base_url = base_url.trim().trim_end_matches('/').to_string();
        let secret = secret.to_string();

        let mut txs = Vec::with_capacity(BRIDGE_SHARDS);
        let mut rxs = Vec::with_capacity(BRIDGE_SHARDS);
        for _ in 0..BRIDGE_SHARDS {
            let (tx, rx) = mpsc::channel(BRIDGE_QUEUE_CAP);
            txs.push(tx);
            rxs.push(rx);
        }

        let shards: [mpsc::Sender<BridgeReq>; BRIDGE_SHARDS] =
            txs.try_into().expect("exact shard count");

        let arc = Arc::new(Self {
            base_url,
            secret,
            client,
            shards,
        });

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            for mut rx in rxs {
                let me = Arc::clone(&arc);
                handle.spawn(async move {
                    while let Some(req) = rx.recv().await {
                        if let Err(err) = me.post_json(req.path, req.body).await {
                            warn!("[match-bridge] {err}");
                        }
                    }
                });
            }
        } else {
            warn!("[match-bridge] RemoteMatchClient created outside Tokio runtime; shard workers not started");
        }

        arc
    }

    fn shard_idx(room_key: &str) -> usize {
        // FNV-1a 32-bit matching Go bridgeShardIdx
        let mut hash: u32 = 2_166_136_261;
        for &b in room_key.as_bytes() {
            hash ^= u32::from(b);
            hash = hash.wrapping_mul(16_777_619);
        }
        (hash as usize) % BRIDGE_SHARDS
    }

    fn enqueue<T: Serialize>(&self, room_key: &str, path: &'static str, payload: &T) {
        let Ok(body) = serde_json::to_string(payload) else {
            return;
        };
        let tx = &self.shards[Self::shard_idx(room_key)];
        if let Err(mpsc::error::TrySendError::Full(req)) = tx.try_send(BridgeReq { path, body }) {
            let base = self.base_url.clone();
            let secret = self.secret.clone();
            let client = self.client.clone();
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    if let Err(err) = post_json_raw(&client, &base, &secret, req.path, req.body).await {
                        warn!("[match-bridge] {err}");
                    }
                });
            }
        }
    }

    async fn post_json(&self, path: &str, body: String) -> Result<(), String> {
        post_json_raw(&self.client, &self.base_url, &self.secret, path, body).await
    }
}

async fn post_json_raw(
    client: &reqwest::Client,
    base_url: &str,
    secret: &str,
    path: &str,
    body: String,
) -> Result<(), String> {
    let url = format!("{base_url}{path}");
    let mut rb = client
        .post(&url)
        .header("Content-Type", "application/json")
        .body(body);
    if !secret.is_empty() {
        rb = rb.header("X-PB-Node", secret);
    }
    let resp = rb.send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("remote match {path} status {}", status.as_u16()));
    }
    Ok(())
}

impl MatchBridge for RemoteMatchClient {
    fn respawn_sync_direct(&self, input: RespawnSyncIn) {
        let key = format!("{:x}-{:x}", input.unique_room_id, input.room_seed);
        self.enqueue(&key, "/internal/respawn", &input);
    }

    fn round_sync_direct(&self, unique_room_id: u32, room_seed: u32, round: i32, team_swap: bool) {
        let key = format!("{unique_room_id:x}-{room_seed:x}");
        self.enqueue(
            &key,
            "/internal/round",
            &RoundReq {
                unique_room_id,
                room_seed,
                round,
                team_swap,
            },
        );
    }

    fn end_room_direct(&self, unique_room_id: u32, room_seed: u32) {
        let key = format!("{unique_room_id:x}-{room_seed:x}");
        self.enqueue(
            &key,
            "/internal/end",
            &EndReq {
                unique_room_id,
                room_seed,
            },
        );
    }

    fn disconnect_slot_direct(&self, key: &str, slot: i32) {
        self.enqueue(key, "/internal/disconnect", &SlotReq { key, slot });
    }

    fn kick_slot_direct(&self, key: &str, slot: i32) {
        self.enqueue(key, "/internal/kick", &SlotReq { key, slot });
    }

    fn set_leader_slot_direct(&self, unique_room_id: u32, room_seed: u32, leader_slot: i32) {
        let key = format!("{unique_room_id:x}-{room_seed:x}");
        self.enqueue(
            &key,
            "/internal/leader",
            &LeaderReq {
                unique_room_id,
                room_seed,
                leader_slot,
            },
        );
    }
}
