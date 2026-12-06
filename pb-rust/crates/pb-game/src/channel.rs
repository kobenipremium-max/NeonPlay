use crate::db_worker::AccountHandle;
use crate::room_model::Room;
use deadpool_postgres::Pool;
use parking_lot::Mutex;
use pb_auth::packets::{parse_enum, CHANNEL_TYPE};
use pb_db::DbError;
use pb_shared::{as_int, as_str, query_maps};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerSession {
    pub session_id: u32,
    pub player_id: i64,
}

pub struct ChannelInner {
    pub players: Vec<PlayerSession>,
    pub rooms: Vec<(i32, Arc<Mutex<Room>>)>,
    pub last_empty_room_sweep: Option<Instant>,
}

impl Default for ChannelInner {
    fn default() -> Self {
        Self {
            players: Vec::new(),
            rooms: Vec::new(),
            last_empty_room_sweep: None,
        }
    }
}

pub struct Channel {
    pub id: i32,
    pub channel_type: i32,
    pub server_id: i32,
    pub max_rooms: i32,
    pub exp_bonus: i32,
    pub gold_bonus: i32,
    pub cash_bonus: i32,
    pub password: String,
    pub inner: Mutex<ChannelInner>,
    pub lobby: Mutex<Vec<AccountHandle>>,
}

pub type ChannelModel = Channel;

impl Channel {
    pub fn new(server_id: i32, id: i32, channel_type: i32, max_rooms: i32) -> Self {
        Self {
            id,
            channel_type,
            server_id,
            max_rooms,
            exp_bonus: 0,
            gold_bonus: 0,
            cash_bonus: 0,
            password: String::new(),
            inner: Mutex::new(ChannelInner::default()),
            lobby: Mutex::new(Vec::new()),
        }
    }

    pub fn add_player(&self, s: PlayerSession, a: &AccountHandle) -> bool {
        {
            let mut inner = self.inner.lock();
            if inner
                .players
                .iter()
                .any(|ex| ex.session_id == s.session_id && ex.player_id == s.player_id)
            {
                return false;
            }
            inner.players.push(s);
        }
        self.add_to_lobby(a);
        true
    }

    pub fn remove_player(&self, a: &AccountHandle) -> bool {
        let (sid, pid) = {
            let mut acc = a.lock();
            let sid = acc.session_id;
            let pid = acc.player_id;
            acc.channel_id = -1;
            acc.server_id = -1;
            (sid, pid)
        };
        if sid == 0 {
            return false;
        }
        let mut inner = self.inner.lock();
        let mut ok = false;
        if let Some(pos) = inner
            .players
            .iter()
            .position(|ps| ps.session_id == sid && ps.player_id == pid)
        {
            inner.players.remove(pos);
            ok = true;
        }
        drop(inner);
        self.remove_from_lobby(a);
        ok
    }

    pub fn remove_from_lobby(&self, a: &AccountHandle) {
        let mut lobby = self.lobby.lock();
        lobby.retain(|lp| !Arc::ptr_eq(lp, a));
    }

    pub fn add_to_lobby(&self, a: &AccountHandle) {
        let mut lobby = self.lobby.lock();
        if !lobby.iter().any(|lp| Arc::ptr_eq(lp, a)) {
            lobby.push(Arc::clone(a));
        }
    }

    pub fn lobby_snapshot(&self) -> Vec<AccountHandle> {
        self.lobby.lock().clone()
    }

    pub fn rooms_snapshot(&self) -> Vec<Arc<Mutex<Room>>> {
        let mut entries = self.inner.lock().rooms.clone();
        entries.sort_by_key(|(id, _)| *id);
        entries.into_iter().map(|(_, rm)| rm).collect()
    }

    pub fn players_len(&self) -> usize {
        self.inner.lock().players.len()
    }

    pub fn get_room(&self, id: i32) -> Option<Arc<Mutex<Room>>> {
        let inner = self.inner.lock();
        inner
            .rooms
            .iter()
            .find(|(rid, _)| *rid == id)
            .map(|(_, rm)| Arc::clone(rm))
    }

    pub fn next_free_room_id_locked(inner: &ChannelInner, max_rooms: i32) -> i32 {
        Self::next_free_room_id_from_locked(inner, max_rooms, 0)
    }

    pub fn next_free_room_id_from_locked(
        inner: &ChannelInner,
        max_rooms: i32,
        min_id: i32,
    ) -> i32 {
        let is_used = |id: i32| -> bool { inner.rooms.iter().any(|(rid, _)| *rid == id) };
        let min_id = min_id.max(0);
        for id in min_id..max_rooms {
            if !is_used(id) {
                return id;
            }
        }
        for id in 0..min_id.min(max_rooms) {
            if !is_used(id) {
                return id;
            }
        }
        -1
    }

    pub fn next_free_room_id(&self) -> i32 {
        let inner = self.inner.lock();
        Self::next_free_room_id_locked(&inner, self.max_rooms)
    }

    pub fn add_room_locked(inner: &mut ChannelInner, room_id: i32, rm: Arc<Mutex<Room>>) {
        inner.rooms.push((room_id, rm));
    }

    pub fn remove_room(&self, id: i32) {
        let mut inner = self.inner.lock();
        if let Some(pos) = inner.rooms.iter().position(|(rid, _)| *rid == id) {
            inner.rooms.remove(pos);
        }
    }

    pub fn remove_empty_rooms(&self, interval: Duration) {
        let snapshot: Vec<Arc<Mutex<Room>>> = {
            let mut inner = self.inner.lock();
            let now = Instant::now();
            if let Some(prev) = inner.last_empty_room_sweep {
                if now.duration_since(prev) < interval {
                    return;
                }
            }
            inner.last_empty_room_sweep = Some(now);
            inner.rooms.iter().map(|(_, rm)| Arc::clone(rm)).collect()
        };
        let empty_ptrs: Vec<usize> = snapshot
            .into_iter()
            .filter(|r| r.lock().get_count_players() < 1)
            .map(|r| Arc::as_ptr(&r) as usize)
            .collect();
        if empty_ptrs.is_empty() {
            return;
        }
        let mut inner = self.inner.lock();
        inner
            .rooms
            .retain(|(_, r)| !empty_ptrs.contains(&(Arc::as_ptr(r) as usize)));
    }
}

#[derive(Debug, Clone)]
pub struct ServerInfo {
    pub id: i32,
    pub channel_players: i32,
    pub max_players: i32,
}

pub async fn load_channels(pool: &Pool, server_id: i32) -> Result<Vec<Arc<Channel>>, DbError> {
    let rows = query_maps(
        pool,
        "SELECT server_id, id, type, max_rooms, exp_bonus, gold_bonus, cash_bonus, COALESCE(password,'') AS password
           FROM system_channels WHERE server_id=$1 ORDER BY server_id ASC, id ASC",
        &[&server_id],
    )
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for x in rows {
        let sid = as_int(x.get("server_id"));
        let id = as_int(x.get("id"));
        let typ_str = as_str(x.get("type"));
        let ch_type = parse_enum(CHANNEL_TYPE, &typ_str).unwrap_or(0);
        out.push(Arc::new(Channel {
            id,
            channel_type: ch_type,
            server_id: sid,
            max_rooms: as_int(x.get("max_rooms")),
            exp_bonus: as_int(x.get("exp_bonus")),
            gold_bonus: as_int(x.get("gold_bonus")),
            cash_bonus: as_int(x.get("cash_bonus")),
            password: as_str(x.get("password")),
            inner: Mutex::new(ChannelInner::default()),
            lobby: Mutex::new(Vec::new()),
        }));
    }
    Ok(out)
}
