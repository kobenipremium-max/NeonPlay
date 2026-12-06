use chrono::DateTime;
use chrono_tz::Tz;
use deadpool_postgres::Pool;
use parking_lot::{Mutex, RwLock};
use pb_db::DB;
use pb_shared::{
    as_int, discount_player_items, query_one_map, update1, update_db, Account, DataStore, SqlParam,
};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::warn;

pub const DB_WORKER_QUEUE_CAP: usize = 2048;

pub type AccountHandle = Arc<Mutex<Account>>;
pub type DbAsyncJob = Box<dyn FnOnce(Pool) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

pub enum DbJob {
    UpdateDb {
        table: &'static str,
        key_col: &'static str,
        key_val: SqlParam,
        cols: Vec<&'static str>,
        vals: Vec<SqlParam>,
    },
    Update1 {
        table: &'static str,
        col: &'static str,
        val: SqlParam,
        key_col: &'static str,
        key_val: SqlParam,
    },
    SetAccountOnline {
        player_id: i64,
        online: bool,
    },
    SetAccountIpAndOnline {
        player_id: i64,
        ip: String,
    },
    PostMatchClanExp {
        clan_id: i32,
        add_exp: i32,
        clan_rank_need: Arc<RwLock<HashMap<i32, i32>>>,
        members: Vec<AccountHandle>,
    },
    DiscountPlayerItems {
        player: AccountHandle,
        data: Option<Arc<DataStore>>,
        now: DateTime<Tz>,
    },
    Custom(DbAsyncJob),
}

#[derive(Clone)]
pub struct DbWorker {
    tx: Option<mpsc::Sender<DbJob>>,
}

impl DbWorker {
    pub fn new(db: Option<Arc<DB>>) -> Self {
        let Some(db) = db else {
            return Self { tx: None };
        };
        let (tx, mut rx) = mpsc::channel::<DbJob>(DB_WORKER_QUEUE_CAP);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let pool = db.pool.clone();
            handle.spawn(async move {
                while let Some(job) = rx.recv().await {
                    run_job(&pool, job).await;
                }
            });
            Self { tx: Some(tx) }
        } else {
            warn!("[db-worker] created outside Tokio runtime; write-behind disabled");
            Self { tx: None }
        }
    }

    pub fn noop() -> Self {
        Self { tx: None }
    }

    pub fn is_active(&self) -> bool {
        self.tx.is_some()
    }

    pub fn enqueue(&self, job: DbJob) {
        let Some(tx) = &self.tx else {
            return;
        };
        if let Err(err) = tx.try_send(job) {
            warn!("[db-worker] failed to enqueue DB job: {err}");
        }
    }

    pub fn update_db(
        &self,
        table: &'static str,
        key_col: &'static str,
        key_val: impl Into<SqlParam>,
        cols: Vec<&'static str>,
        vals: Vec<SqlParam>,
    ) {
        self.enqueue(DbJob::UpdateDb {
            table,
            key_col,
            key_val: key_val.into(),
            cols,
            vals,
        });
    }

    pub fn update1(
        &self,
        table: &'static str,
        col: &'static str,
        val: impl Into<SqlParam>,
        key_col: &'static str,
        key_val: impl Into<SqlParam>,
    ) {
        self.enqueue(DbJob::Update1 {
            table,
            col,
            val: val.into(),
            key_col,
            key_val: key_val.into(),
        });
    }

    pub fn spawn_job<F, Fut>(&self, f: F)
    where
        F: FnOnce(Pool) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        self.enqueue(DbJob::Custom(Box::new(move |pool| Box::pin(f(pool)))));
    }

    pub fn set_account_online(&self, player_id: i64, online: bool) {
        self.enqueue(DbJob::SetAccountOnline { player_id, online });
    }

    pub fn set_account_ip_and_online(&self, player_id: i64, ip: String) {
        self.enqueue(DbJob::SetAccountIpAndOnline { player_id, ip });
    }
}

async fn run_job(pool: &Pool, job: DbJob) {
    match job {
        DbJob::UpdateDb {
            table,
            key_col,
            key_val,
            cols,
            vals,
        } => {
            update_db(pool, table, key_col, key_val, &cols, &vals).await;
        }
        DbJob::Update1 {
            table,
            col,
            val,
            key_col,
            key_val,
        } => {
            update1(pool, table, col, val, key_col, key_val).await;
        }
        DbJob::SetAccountOnline { player_id, online } => {
            if let Ok(client) = pool.get().await {
                if let Err(e) = client
                    .execute(
                        "UPDATE accounts SET online = $1 WHERE player_id = $2",
                        &[&online, &player_id],
                    )
                    .await
                {
                    warn!("[db-worker] SetAccountOnline({player_id}): {e}");
                }
            }
        }
        DbJob::SetAccountIpAndOnline { player_id, ip } => {
            if let Ok(client) = pool.get().await {
                if let Err(e) = client
                    .execute(
                        "UPDATE accounts SET ip4_address = $1, online = true WHERE player_id = $2",
                        &[&ip, &player_id],
                    )
                    .await
                {
                    warn!("[db-worker] SetAccountIpAndOnline({player_id}): {e}");
                }
            }
        }
        DbJob::PostMatchClanExp {
            clan_id,
            add_exp,
            clan_rank_need,
            members,
        } => {
            if add_exp <= 0 || clan_id <= 0 {
                return;
            }
            let Ok(client) = pool.get().await else {
                return;
            };
            let Ok(row) = client
                .query_one(
                    "UPDATE system_clan SET exp = exp + $1 WHERE id = $2 RETURNING exp, rank",
                    &[&add_exp, &clan_id],
                )
                .await
            else {
                return;
            };
            let new_exp: i32 = row.get(0);
            let cur_rank: i32 = row.get(1);
            let cached = { clan_rank_need.read().get(&cur_rank).copied() };
            let need = match cached {
                Some(n) if n > 0 => Some(n),
                _ => {
                    if let Ok(Some(r)) = query_one_map(
                        pool,
                        "SELECT on_next_level, on_all_exp FROM system_clan_ranks WHERE id = $1",
                        &[&cur_rank],
                    )
                    .await
                    {
                        let n = as_int(r.get("on_next_level")) + as_int(r.get("on_all_exp"));
                        if n > 0 {
                            Some(n)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
            };
            let mut next_rank = cur_rank;
            if let Some(n) = need {
                if new_exp >= n {
                    next_rank = (cur_rank + 1) & 0xff;
                    let _ = client
                        .execute(
                            "UPDATE system_clan SET rank = $1 WHERE id = $2",
                            &[&next_rank, &clan_id],
                        )
                        .await;
                }
            }
            for ma in members {
                let mut acc = ma.lock();
                acc.clan.exp = new_exp;
                acc.clan.rank = next_rank;
            }
        }
        DbJob::DiscountPlayerItems { player, data, now } => {
            let mut acc_copy = { player.lock().clone() };
            let changed =
                discount_player_items(Some(pool), data.as_deref(), &now, &mut acc_copy).await;
            if changed {
                let mut guard = player.lock();
                guard.inventory = acc_copy.inventory;
                guard.character = acc_copy.character;
                guard.equipment = acc_copy.equipment;
                guard.bonus = acc_copy.bonus;
                guard.effects = acc_copy.effects;
                guard.nick_color = acc_copy.nick_color;
                guard.nickname = acc_copy.nickname;
            }
        }
        DbJob::Custom(f) => f(pool.clone()).await,
    }
}
