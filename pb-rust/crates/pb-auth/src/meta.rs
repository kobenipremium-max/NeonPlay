use crate::meta_packets::{
    announce_ack, get_chara_info_ack, get_inven_info_ack, get_option_ack, get_user_info_ack,
    season_challenge_info_ack, season_change_ack,
};
use chrono::Utc;
use dashmap::DashMap;
use parking_lot::Mutex;
use pb_config::Config;
use pb_db::Db;
use pb_shared::{
    check_game_events, config_now, discount_player_items, get_account_db, get_clan_db,
    limitation_index, load_player_inventory, load_player_missions, process_battlepass,
    validate_auth_level, validate_player_inventory_status, Account, DataStore, FriendModel,
    ShopStore, SqlParam, Translator,
};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use tracing::warn;

const ENABLE_BLOOD: bool = true;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Transport-agnostic handle to an authenticated or connecting PB session.
pub trait SessionSink: Send + Sync {
    fn session_id(&self) -> u32;
    fn ip(&self) -> &str;
    fn send(&self, payload: &[u8]);
    fn send_text_json(&self, value: &serde_json::Value);
    fn close(&self, destroy: bool);
}

pub type FriendInfoAckCb = Arc<
    dyn Fn(Vec<FriendModel>, bool) -> BoxFuture<'static, Result<Vec<u8>, String>> + Send + Sync,
>;
pub type NoteListAckCb =
    Arc<dyn Fn(i64) -> BoxFuture<'static, Result<Vec<u8>, String>> + Send + Sync>;
pub type ClanMemberInfoCb =
    Arc<dyn Fn(Arc<Account>) -> BoxFuture<'static, Vec<u8>> + Send + Sync>;
pub type RefreshAccountCb = Arc<dyn Fn(Arc<Account>, bool) -> BoxFuture<'static, ()> + Send + Sync>;

#[derive(Clone, Default)]
pub struct SocialCallbacks {
    pub friend_info_ack: Option<FriendInfoAckCb>,
    pub note_list_ack: Option<NoteListAckCb>,
    pub clan_member_info: Option<ClanMemberInfoCb>,
    pub refresh_account: Option<RefreshAccountCb>,
}

pub trait MetaHooks: Send + Sync {
    fn on_get_user_info<'a>(
        &'a self,
        sess: Arc<dyn SessionSink>,
        player_id: i64,
    ) -> BoxFuture<'a, ()>;
    fn on_get_inven_info<'a>(
        &'a self,
        sess: Arc<dyn SessionSink>,
        player_id: i64,
    ) -> BoxFuture<'a, ()>;
    fn on_get_option<'a>(
        &'a self,
        sess: Arc<dyn SessionSink>,
        player_id: i64,
    ) -> BoxFuture<'a, ()>;
    fn on_clan_member_info<'a>(
        &'a self,
        sess: Arc<dyn SessionSink>,
        player_id: i64,
        clan_id: i32,
    ) -> BoxFuture<'a, ()>;
    fn on_session_close(&self, session_id: u32);
}

pub struct MetaHandler {
    cfg: Arc<Config>,
    db: Arc<Db>,
    data: Arc<DataStore>,
    shop: Arc<ShopStore>,
    translator: Option<Arc<Translator>>,
    social: Mutex<SocialCallbacks>,
    accounts: DashMap<u32, Arc<Account>>,
}

impl MetaHandler {
    pub fn new(
        cfg: Arc<Config>,
        db: Arc<Db>,
        data: Arc<DataStore>,
        shop: Arc<ShopStore>,
        translator: Option<Arc<Translator>>,
        social: SocialCallbacks,
    ) -> Self {
        Self {
            cfg,
            db,
            data,
            shop,
            translator,
            social: Mutex::new(social),
            accounts: DashMap::new(),
        }
    }

    pub fn set_social_callbacks(&self, social: SocialCallbacks) {
        *self.social.lock() = social;
    }

    async fn get_or_load_account(&self, sess_id: u32, player_id: i64) -> Option<Arc<Account>> {
        if let Some(acc) = self.accounts.get(&sess_id) {
            if acc.player_id == player_id {
                return Some(Arc::clone(&acc));
            }
        }
        let now = Utc::now();
        let acc = match get_account_db(
            &self.db.pool,
            "player_id",
            SqlParam::I64(player_id),
            95 | 8159 | 16,
            true,
            now,
        )
        .await
        {
            Ok(Some(a)) => Arc::new(a),
            Ok(None) => return None,
            Err(e) => {
                warn!("[auth-rs] get_or_load_account({}) err: {}", player_id, e);
                return None;
            }
        };
        self.accounts.insert(sess_id, Arc::clone(&acc));
        Some(acc)
    }
}

impl MetaHooks for MetaHandler {
    fn on_session_close(&self, session_id: u32) {
        self.accounts.remove(&session_id);
    }

    fn on_get_user_info<'a>(
        &'a self,
        sess: Arc<dyn SessionSink>,
        player_id: i64,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let Some(acc_arc) = self.get_or_load_account(sess.session_id(), player_id).await
            else {
                warn!("[auth-rs] OnGetUserInfo load player {} failed", player_id);
                return;
            };
            if !acc_arc.inventory.items.is_empty() {
                return;
            }

            let mut p = (*acc_arc).clone();
            let now_tz = config_now(Some(&self.cfg));
            let now = now_tz.with_timezone(&Utc);
            validate_auth_level(Some(&self.db.pool), &mut p).await;
            load_player_inventory(&self.db.pool, &mut p).await;
            load_player_missions(&self.db.pool, Some(&self.data), &now_tz, &mut p).await;
            validate_player_inventory_status(Some(&self.db.pool), Some(&self.data), &now_tz, &mut p)
                .await;
            discount_player_items(Some(&self.db.pool), Some(&self.data), &now_tz, &mut p).await;

            if check_game_events(
                &self.db.pool,
                &self.cfg,
                &self.data,
                Some(&self.shop),
                &now_tz,
                &mut p,
            )
            .await
            {
                let msg = self
                    .translator
                    .as_ref()
                    .map(|t| t.get_label("LoginGiftMessage", &[]))
                    .unwrap_or_else(|| "LoginGiftMessage".to_string());
                sess.send(&announce_ack(&msg));
            }

            let clan = get_clan_db(&self.db.pool, p.clan_id).await;
            let visit = self.data.running_visit_event(&now_tz);
            match get_user_info_ack(
                &p,
                &clan,
                Some(&self.data),
                Some(&self.shop),
                visit.as_ref(),
                ENABLE_BLOOD,
                now,
            ) {
                Ok(pkt) => sess.send(&pkt),
                Err(e) => {
                    warn!("[auth-rs] GetUserInfoAck err: {}", e);
                    return;
                }
            }
            if !p.my_configs_loaded {
                sess.send(&get_option_ack(&p.config));
            }
            sess.send(&get_chara_info_ack(&p));
            process_battlepass(&self.db.pool, &self.data, &now_tz, &mut p).await;
            sess.send(&season_change_ack());
            sess.send(&season_challenge_info_ack(Some(&self.data), Some(&p)));

            let updated = Arc::new(p);
            self.accounts
                .insert(sess.session_id(), Arc::clone(&updated));

            let refresh = self.social.lock().refresh_account.clone();
            if let Some(cb) = refresh {
                cb(updated, true).await;
            }
        })
    }

    fn on_get_inven_info<'a>(
        &'a self,
        sess: Arc<dyn SessionSink>,
        player_id: i64,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let Some(p) = self.get_or_load_account(sess.session_id(), player_id).await else {
                return;
            };
            let items = limitation_index(&p, &p.inventory.items);
            if items.is_empty() {
                return;
            }
            let mut count = self.data.snapshot().basics.len();
            if self.data.get_pc_cafe(p.cafe_pc).is_some() {
                count += self.data.get_pc_cafe_rewards(p.cafe_pc).len();
            }
            sess.send(&get_inven_info_ack(&items, count));
        })
    }

    fn on_get_option<'a>(
        &'a self,
        sess: Arc<dyn SessionSink>,
        player_id: i64,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let Some(p) = self.get_or_load_account(sess.session_id(), player_id).await else {
                return;
            };
            let social = self.social.lock().clone();
            if !p.my_configs_loaded && !p.friends.is_empty() {
                if let Some(cb) = social.friend_info_ack {
                    if let Ok(pkt) = cb(p.friends.clone(), true).await {
                        if !pkt.is_empty() {
                            sess.send(&pkt);
                        }
                    }
                }
            }
            if let Some(cb) = social.note_list_ack {
                if let Ok(notes) = cb(p.player_id).await {
                    if !notes.is_empty() {
                        sess.send(&notes);
                    }
                }
            }
        })
    }

    fn on_clan_member_info<'a>(
        &'a self,
        sess: Arc<dyn SessionSink>,
        player_id: i64,
        clan_id: i32,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            if clan_id <= 0 {
                return;
            }
            let cb = self.social.lock().clan_member_info.clone();
            let Some(cb) = cb else {
                return;
            };
            let Some(p) = self.get_or_load_account(sess.session_id(), player_id).await else {
                return;
            };
            let pkt = cb(p).await;
            if !pkt.is_empty() {
                sess.send(&pkt);
            }
        })
    }
}
