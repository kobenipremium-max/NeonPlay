pub mod asset_resolver;
pub mod match_link;
pub mod rest;
pub mod ws_pb;
pub mod zlib;

pub use match_link::MatchLinkClient as MatchNetClient;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use pb_proto_matchudp::actions::ActionOut;
use pb_proto_pb::packet::Writer;
use std::collections::HashSet;

use crate::net::asset_resolver::{
    apply_brightness_css, clear_total_cache, init_asset_resolver, poll_asset_resolver,
    request_cache_stats_refresh, save_local_storage, AssetBridgeInbox, AssetResolver,
};
use crate::net::match_link::{
    connect_match_link, disconnect_match_link, poll_match_link, queue_match_action,
    MatchLinkClient, MatchLinkTransport, MatchNetStatus,
};
use crate::net::rest::{
    clear_saved_session, decode_token_b64, default_ws_base, load_saved_session, remember_username,
    remembered_username, save_session, RestClient, RestOutcome,
};
use crate::net::ws_pb::{
    build_change_room_info_req, build_char_change_equip_req, build_create_room_req,
    build_respawn_req, op, poll_pb_websockets, PbConnPhase, PbSessionManager, PbWsTransport,
};
use crate::state::{
    AccountState, AppScreen, ClanMarkParts, ClanState, ClanTab, GraphicsHudSettings,
    InventoryState, LobbyPage, LobbyState, MatchHudState, ProfileMissionState, RankingSort,
    RoomState, ShopState, SocialState, ToastMessage, UseItemKind,
};

#[derive(Event, Debug, Clone)]
pub enum NetCommand {
    // Auth & Session
    Login {
        username: String,
        password: String,
    },
    Register {
        username: String,
        password: String,
        email: String,
    },
    Logout,
    TryAutoLogin,

    // Server / Channel selection
    RefreshChannels,
    SelectServer {
        server_idx: usize,
    },
    SelectChannel {
        channel_id: u16,
    },

    // Lobby & Rooms
    RefreshRoomList,
    EnterLobbyPage(LobbyPage),
    CreateRoom,
    JoinRoom {
        room_id: i32,
        password: String,
        stealth: bool,
    },
    SendLobbyChat {
        channel_type: u8,
        text: String,
    },
    SendWhisper {
        target_nick: String,
        text: String,
    },
    RefreshRanking(RankingSort),
    RefreshLiveMatches,
    RefreshReports,
    SubmitBugReport {
        category: String,
        target_nick: String,
        map_name: String,
        description: String,
    },

    // Private Hub
    FetchPrivateStatus,
    ClaimDailyBonus,
    ClaimFreeCoin,
    FetchPlaytime {
        claim: bool,
    },
    BuyVipTier(u8),
    BuyVipItem(u32),
    BuyMedals(String),
    RedeemCode(String),

    // Ready Room & Battle
    LeaveRoom,
    ToggleReady {
        gm_observer: bool,
    },
    SwapTeam {
        target_team: u8,
    },
    ChangeSlot {
        target_slot: u8,
    },
    TransferHost {
        target_slot: u8,
    },
    KickRoomSlot {
        target_slot: u8,
    },
    InspectRoomSlot {
        target_slot: u8,
    },
    ApplyRoomSettings,
    StartPracticeMatch,
    GiveUpMatch,
    RequestRespawn,
    QueueMatchAction(ActionOut),
    SendVoteKickStart {
        target_slot: u8,
        reason: u8,
    },
    SendVoteKickCast(bool),
    SendVoteLeaderStart {
        target_slot: u8,
    },
    SendVoteLeaderCast(bool),

    // Shop & Inventory & 1052 Coupons
    RequestShopCatalog,
    BuyShopGood {
        good_id: u32,
        use_cash: bool,
    },
    GiftShopGood {
        good_id: u32,
        use_cash: bool,
        target_nick: String,
        message: String,
    },
    EquipSingleItem {
        object_id: u32,
        slot: u8,
    },
    EquipCharaSlot {
        chara_slot: u8,
    },
    DeleteInventoryItem {
        object_id: u32,
    },
    UseCouponItemStr {
        object_id: u32,
        text: String,
    },
    UseCouponItemArg {
        object_id: u32,
        arg: u32,
    },
    UseCouponItemByte {
        object_id: u32,
        value: u8,
    },
    UsePbInspector {
        object_id: u32,
        target_slot: u8,
    },
    CreateChara {
        good_id: u32,
        use_cash: bool,
        name: String,
    },
    DeleteChara {
        slot: u8,
    },

    // Clan & Clan War
    EnterClanHall,
    RefreshClanList,
    RefreshClanDetail,
    CreateClan {
        name: String,
        intro: String,
        mark: ClanMarkParts,
    },
    JoinClan {
        clan_id: u32,
        note: String,
    },
    CancelClanJoin,
    LeaveClan,
    SendClanChat(String),
    UpdateClanNotice(String),
    UpdateClanIntro(String),
    AcceptClanApplicant(u64),
    DenyClanApplicant(u64),
    PromoteClanStaff(u64),
    DemoteClanRegular(u64),
    TransferClanMaster(u64),
    DeportClanMember(u64),
    InviteToClan(u64),
    RefreshClanWarTeams,
    CreateClanWarTeam {
        max_players: u8,
    },
    JoinClanWarTeam(u16),
    LeaveClanWarTeam,
    StartClanWarMatchmaking,
    CancelClanWarMatchmaking,

    // Friends & Notes
    InviteFriend(String),
    AcceptFriend(u8),
    DeleteFriend(u8),
    SendNote {
        to_nick: String,
        text: String,
    },
    MarkNoteRead(u32),
    DeleteNote(u32),

    // Missions & Titles
    SelectMissionSlot(u8),
    BuyMissionCardSet(u8),
    DeleteMissionCardSet(u8),
    AcquireTitle(u8),
    EquipTitle {
        slot: u8,
        title_id: u8,
    },
    ReleaseTitle {
        slot: u8,
        title_id: u8,
    },

    // Settings & Cache & HUD Config
    SaveGraphicsSettings,
    SaveMobileHudLayout,
    LoadMobileHudLayout,
    RefreshCacheStats,
    ClearAllCache,
}

#[derive(Resource, Default)]
pub struct NetCommandQueue {
    pub queue: Vec<NetCommand>,
}

impl NetCommandQueue {
    pub fn push(&mut self, cmd: NetCommand) {
        self.queue.push(cmd);
    }
}

#[derive(Resource, Default)]
pub struct NetRuntime {
    pub last_screen: Option<AppScreen>,
    pub tried_auto_login: bool,
    pub hud_loaded_for_token: String,
    pub last_http_ping_sec: f64,
}

pub struct NetPlugin;

impl Plugin for NetPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<NetCommand>()
            .init_resource::<RestClient>()
            .init_resource::<PbSessionManager>()
            .init_non_send_resource::<PbWsTransport>()
            .init_resource::<MatchLinkClient>()
            .init_non_send_resource::<MatchLinkTransport>()
            .init_resource::<AssetResolver>()
            .init_resource::<AssetBridgeInbox>()
            .init_resource::<NetCommandQueue>()
            .init_resource::<NetRuntime>()
            .add_systems(Startup, (init_asset_resolver, startup_net_runtime).chain())
            .add_systems(
                Update,
                (
                    process_rest_outcomes,
                    process_net_commands,
                    poll_pb_websockets,
                    poll_match_link,
                    poll_asset_resolver,
                    sync_screen_and_timers,
                ),
            );
    }
}

fn startup_net_runtime(
    mut account: ResMut<AccountState>,
    mut settings: ResMut<GraphicsHudSettings>,
    rest: Res<RestClient>,
    mut net_q: ResMut<NetCommandQueue>,
    cache_inbox: Res<AssetBridgeInbox>,
) {
    account.device_id = rest.device_id.clone();
    let rem = remembered_username();
    if !rem.is_empty() {
        account.login_username = rem;
        account.remember_username = true;
    }
    if let Some(raw_hud) = crate::net::asset_resolver::load_local_storage("pb_mobile_hud_layout_v1")
    {
        if let Ok(layout) = serde_json::from_str(&raw_hud) {
            settings.mobile_hud_layout = layout;
        }
    }
    if let Some(raw_gfx) = crate::net::asset_resolver::load_local_storage("pb_graphics_settings_v1")
    {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw_gfx) {
            if let Some(q) = v.get("quality").and_then(|x| x.as_str()) {
                settings.quality = match q {
                    "Lite" => crate::state::GraphicsQuality::Lite,
                    "HD" => crate::state::GraphicsQuality::HD,
                    _ => crate::state::GraphicsQuality::Standar,
                };
            }
            if let Some(b) = v.get("brightness").and_then(|x| x.as_f64()) {
                settings.brightness = (b as f32).clamp(0.2, 1.0);
            }
            if let Some(s) = v.get("mouse_sensitivity").and_then(|x| x.as_f64()) {
                settings.mouse_sensitivity = (s as f32).clamp(0.1, 3.0);
            }
            if let Some(g) = v.get("gyro_sensitivity").and_then(|x| x.as_f64()) {
                settings.gyro_sensitivity = (g as f32).clamp(0.0, 3.0);
            }
            if let Some(m) = v.get("master_volume").and_then(|x| x.as_f64()) {
                settings.master_volume = (m as f32).clamp(0.0, 1.0);
            }
        }
    }
    apply_brightness_css(settings.brightness);
    request_cache_stats_refresh(&cache_inbox);
    rest.fetch_nodes();
    rest.fetch_live_matches();
    rest.fetch_ranking(RankingSort::Exp);
    net_q.push(NetCommand::TryAutoLogin);
}

#[allow(clippy::too_many_arguments)]
fn sync_screen_and_timers(
    time: Res<Time>,
    screen: Res<State<AppScreen>>,
    mut runtime: ResMut<NetRuntime>,
    account: Res<AccountState>,
    room: Res<RoomState>,
    match_hud: Res<MatchHudState>,
    rest: Res<RestClient>,
    mut mgr: ResMut<PbSessionManager>,
    mut link: ResMut<MatchLinkClient>,
    mut match_tr: NonSendMut<MatchLinkTransport>,
) {
    let cur = *screen.get();
    if runtime.last_screen != Some(cur) {
        let prev = runtime.last_screen;
        runtime.last_screen = Some(cur);

        if prev == Some(AppScreen::InMatch) && cur != AppScreen::InMatch {
            mgr.notify_match_exited();
            disconnect_match_link(&mut link, &mut match_tr);
        }
        if cur == AppScreen::InMatch && !match_hud.local_practice_mode {
            let base = room
                .match_ws_url
                .clone()
                .unwrap_or_else(|| default_ws_base(&rest.base_url));
            let slot = room.my_slot.max(0) as u8;
            let acc_byte = (account.player_id & 0xFF) as u8;
            let ticket = room.signal_ticket.as_deref().unwrap_or("");
            if !room.room_key.is_empty() && link.status == MatchNetStatus::Disconnected {
                connect_match_link(
                    &mut link,
                    &mut match_tr,
                    &base,
                    &room.room_key,
                    slot,
                    acc_byte,
                    ticket,
                );
            }
        }
        if cur == AppScreen::Lobby && account.logged_in {
            rest.fetch_live_matches();
            rest.fetch_ranking(RankingSort::Exp);
            if !account.token_b64.is_empty() {
                rest.fetch_private_status(&account.token_b64);
                rest.fetch_or_claim_playtime(&account.token_b64, false);
                if runtime.hud_loaded_for_token != account.token_b64 {
                    runtime.hud_loaded_for_token = account.token_b64.clone();
                    rest.load_hud_config(&account.token_b64);
                }
            }
        }
    }

    let now_sec = time.elapsed_secs_f64();
    if cur == AppScreen::Channels && now_sec - runtime.last_http_ping_sec >= 5.0 {
        runtime.last_http_ping_sec = now_sec;
        rest.sample_http_ping();
    }
}

#[allow(clippy::too_many_arguments)]
fn process_rest_outcomes(
    rest: Res<RestClient>,
    mut account: ResMut<AccountState>,
    mut lobby: ResMut<LobbyState>,
    mut profile: ResMut<ProfileMissionState>,
    mut settings: ResMut<GraphicsHudSettings>,
    mut mgr: ResMut<PbSessionManager>,
    mut ws: NonSendMut<PbWsTransport>,
) {
    for out in rest.drain() {
        match out {
            RestOutcome::AuthOk { username, result } => {
                account.auth_busy = false;
                account.auth_error = None;
                account.auth_status = Some("Menghubungkan ke server autentikasi PB...".to_string());
                account.username = username.clone();
                if !result.nickname.is_empty() {
                    account.nickname = result.nickname.clone();
                }
                if let Ok(pid) = result.player_id.parse::<u64>() {
                    account.player_id = pid;
                }
                account.token_b64 = result.token.clone();
                account.token = decode_token_b64(&result.token);
                if account.remember_username {
                    remember_username(&username);
                }
                save_session(&result, &username);

                let ws_base = default_ws_base(&rest.base_url);
                mgr.ws_base = ws_base.clone();
                mgr.phase = PbConnPhase::AuthConnecting;
                if let Err(err) = ws.auth.open(&ws_base, "auth") {
                    account.auth_error = Some(format!("Gagal membuka Auth WS: {err}"));
                    account.auth_status = None;
                    mgr.phase = PbConnPhase::Disconnected;
                }
            }
            RestOutcome::AuthErr(msg) => {
                account.auth_busy = false;
                account.auth_status = None;
                account.auth_error = Some(msg);
                clear_saved_session();
            }
            RestOutcome::Nodes(nodes) => {
                if !nodes.is_empty() && lobby.servers.is_empty() {
                    lobby.servers = nodes
                        .into_iter()
                        .map(|n| crate::state::GameServerInfo {
                            index: n.id as usize,
                            row_id: n.id,
                            online: true,
                            ip: n.gateway.clone(),
                            port: 0,
                            server_type: if n.category.eq_ignore_ascii_case("mobile") {
                                2
                            } else {
                                1
                            },
                            max_players: 500,
                            players: 0,
                            channel_types: vec![1, 2, 3],
                            name: n.name,
                            category: n.category,
                            gateway: n.gateway,
                        })
                        .collect();
                }
            }
            RestOutcome::Ranking(rows) => {
                lobby.ranking = rows;
            }
            RestOutcome::LiveMatches(rows) => {
                lobby.live_matches = rows;
            }
            RestOutcome::Reports(rows) => {
                lobby.community_reports = rows;
            }
            RestOutcome::ReportSubmitted(msg) => {
                lobby.toast = Some(ToastMessage {
                    text: msg,
                    is_error: false,
                    ttl_sec: 4.5,
                });
                lobby.report_description.clear();
                if !account.token_b64.is_empty() {
                    rest.fetch_reports(&account.token_b64);
                }
            }
            RestOutcome::PrivateStatus(st) => {
                lobby.private_status = Some(st);
            }
            RestOutcome::PrivateActionOk {
                message,
                gold,
                cash,
                vip_tier,
            } => {
                if let Some(g) = gold {
                    account.gold = g;
                }
                if let Some(c) = cash {
                    account.cash = c;
                }
                if let Some(v) = vip_tier {
                    account.vip_tier = v;
                }
                lobby.toast = Some(ToastMessage {
                    text: message,
                    is_error: false,
                    ttl_sec: 4.5,
                });
                if !account.token_b64.is_empty() {
                    rest.fetch_private_status(&account.token_b64);
                }
            }
            RestOutcome::PrivateActionErr(err) => {
                lobby.toast = Some(ToastMessage {
                    text: err,
                    is_error: true,
                    ttl_sec: 4.5,
                });
            }
            RestOutcome::Playtime(pt) => {
                profile.playtime = pt;
            }
            RestOutcome::HudConfigLoaded(layout) => {
                settings.mobile_hud_layout = layout.clone();
                if let Ok(json) = serde_json::to_string(&layout) {
                    save_local_storage("pb_mobile_hud_layout_v1", &json);
                }
            }
            RestOutcome::HudConfigSaved => {
                settings.status_msg = Some("Tata letak HUD tersimpan ke server & lokal.".to_string());
            }
            RestOutcome::HttpPingMs(ms) => {
                lobby.server_ping_ms = Some(ms);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[derive(SystemParam)]
struct NetUiStates<'w> {
    account: ResMut<'w, AccountState>,
    lobby: ResMut<'w, LobbyState>,
    room: ResMut<'w, RoomState>,
    shop: ResMut<'w, ShopState>,
    inventory: ResMut<'w, InventoryState>,
    clan: ResMut<'w, ClanState>,
    social: ResMut<'w, SocialState>,
    profile: ResMut<'w, ProfileMissionState>,
    settings: ResMut<'w, GraphicsHudSettings>,
    match_hud: ResMut<'w, MatchHudState>,
}

fn process_net_commands(
    mut ev_reader: EventReader<NetCommand>,
    mut cmd_queue: ResMut<NetCommandQueue>,
    mut runtime: ResMut<NetRuntime>,
    rest: Res<RestClient>,
    mut mgr: ResMut<PbSessionManager>,
    mut ws: NonSendMut<PbWsTransport>,
    mut match_link: ResMut<MatchLinkClient>,
    mut match_tr: NonSendMut<MatchLinkTransport>,
    states: NetUiStates<'_>,
    cache_inbox: Res<AssetBridgeInbox>,
    mut next_screen: ResMut<NextState<AppScreen>>,
) {
    let NetUiStates {
        mut account,
        mut lobby,
        mut room,
        mut shop,
        mut inventory,
        mut clan,
        mut social,
        mut profile,
        mut settings,
        mut match_hud,
    } = states;
    let mut cmds: Vec<NetCommand> = ev_reader.read().cloned().collect();
    if !cmd_queue.queue.is_empty() {
        cmds.append(&mut cmd_queue.queue);
    }
    if cmds.is_empty() {
        return;
    }

    for cmd in cmds {
        match cmd {
            NetCommand::TryAutoLogin => {
                if runtime.tried_auto_login {
                    continue;
                }
                runtime.tried_auto_login = true;
                rest.fetch_nodes();
                if let Some((uname, saved)) = load_saved_session() {
                    if !saved.token.is_empty() {
                        account.auth_busy = true;
                        account.auth_status = Some("Melanjutkan sesi tersimpan...".to_string());
                        rest.inbox.lock().unwrap().push(RestOutcome::AuthOk {
                            username: uname,
                            result: saved,
                        });
                    }
                }
            }
            NetCommand::Login { username, password } => {
                let u = username.trim().to_string();
                if u.is_empty() || password.is_empty() {
                    account.auth_error = Some("Username dan kata sandi wajib diisi.".to_string());
                    continue;
                }
                account.auth_busy = true;
                account.auth_error = None;
                account.auth_status = Some("Memeriksa akun...".to_string());
                rest.login(u, password);
            }
            NetCommand::Register {
                username,
                password,
                email,
            } => {
                let u = username.trim().to_string();
                if u.len() < 3 || password.len() < 4 {
                    account.auth_error = Some(
                        "Username minimal 3 karakter dan kata sandi minimal 4 karakter.".to_string(),
                    );
                    continue;
                }
                account.auth_busy = true;
                account.auth_error = None;
                account.auth_status = Some("Mendaftarkan akun baru...".to_string());
                rest.register(u, password, email.trim().to_string());
            }
            NetCommand::Logout => {
                if ws.game.connected_ack {
                    ws.game.send_packet(op::BASE_USER_LEAVE_REQ, None);
                    ws.game.flush();
                }
                ws.auth.close();
                ws.game.close();
                disconnect_match_link(&mut match_link, &mut match_tr);
                clear_saved_session();
                mgr.phase = PbConnPhase::Disconnected;
                account.logged_in = false;
                account.token.clear();
                account.token_b64.clear();
                account.auth_busy = false;
                account.auth_status = None;
                account.auth_error = None;
                next_screen.set(AppScreen::Login);
            }
            NetCommand::RefreshChannels => {
                if ws.auth.connected_ack {
                    ws.auth.send_packet(op::BASE_GAME_SERVER_STATE_REQ, None);
                }
                if ws.game.connected_ack {
                    let mut w = Writer::new(4);
                    w.write_d(
                        lobby
                            .servers
                            .get(lobby.selected_server.unwrap_or(0))
                            .map(|s| s.row_id as u32)
                            .unwrap_or(0),
                    );
                    ws.game
                        .send_packet(op::BASE_GET_CHANNELLIST_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::SelectServer { server_idx } => {
                lobby.selected_server = Some(server_idx);
                if ws.auth.connected_ack {
                    if let Some(srv) = lobby.servers.get(server_idx) {
                        let mut w = Writer::new(4);
                        w.write_d(srv.row_id as u32);
                        ws.auth
                            .send_packet(op::BASE_GET_CHANNELLIST_REQ, Some(&w.into_bytes()));
                    }
                } else if let Some(srv) = lobby.servers.get(server_idx) {
                    let target = format!("game{}", srv.row_id.max(1));
                    let ws_base = if mgr.ws_base.is_empty() {
                        default_ws_base(&rest.base_url)
                    } else {
                        mgr.ws_base.clone()
                    };
                    mgr.pending_server_idx = Some(server_idx);
                    mgr.pending_enter_game = true;
                    mgr.phase = PbConnPhase::GameConnecting;
                    if let Err(err) = ws.game.open(&ws_base, &target) {
                        lobby.error_banner = Some(format!("Gagal menyambung ke server game: {err}"));
                        mgr.phase = PbConnPhase::ChannelSelect;
                    }
                }
            }
            NetCommand::SelectChannel { channel_id } => {
                lobby.selected_channel = Some(channel_id);
                mgr.pending_channel_idx = Some(channel_id);
                if ws.game.connected_ack {
                    let srv_id = lobby
                        .servers
                        .get(lobby.selected_server.unwrap_or(0))
                        .map(|s| s.row_id as u32)
                        .unwrap_or(0);
                    let mut w = Writer::new(6);
                    w.write_d(srv_id).write_h(channel_id);
                    ws.game
                        .send_packet(op::BASE_SELECT_CHANNEL_REQ, Some(&w.into_bytes()));
                } else {
                    let srv_idx = lobby
                        .selected_server
                        .filter(|&i| lobby.servers.get(i).is_some_and(|s| s.row_id > 0))
                        .or_else(|| lobby.servers.iter().position(|s| s.online && s.row_id > 0));
                    if let Some(idx) = srv_idx {
                        if mgr.ws_base.is_empty() {
                            mgr.ws_base = default_ws_base(&rest.base_url);
                        }
                        mgr.pending_server_idx = Some(idx);
                        mgr.pending_enter_game = true;
                        mgr.phase = PbConnPhase::GameConnecting;
                        if ws.auth.connected_ack {
                            ws.auth.send_packet(op::BASE_USER_LEAVE_REQ, None);
                        } else if let Some(srv) = lobby.servers.get(idx) {
                            let target = format!("game{}", srv.row_id.max(1));
                            let base = if srv.gateway.is_empty() {
                                mgr.ws_base.clone()
                            } else {
                                srv.gateway.clone()
                            };
                            if let Err(err) = ws.game.open(&base, &target) {
                                lobby.error_banner =
                                    Some(format!("Gagal menyambung ke server game: {err}"));
                                mgr.phase = PbConnPhase::ChannelSelect;
                            }
                        }
                    }
                }
            }
            NetCommand::RefreshRoomList => {
                if ws.game.connected_ack {
                    ws.game.send_packet(op::LOBBY_GET_ROOMLIST_REQ, None);
                }
            }
            NetCommand::EnterLobbyPage(page) => {
                lobby.active_page = page;
                if page == LobbyPage::Shop && !shop.catalog_loaded && ws.game.connected_ack {
                    let w = Writer::new(32);
                    ws.game
                        .send_packet(op::SHOP_GET_SAILLIST_REQ, Some(&w.into_bytes()));
                } else if page == LobbyPage::Clan && ws.game.connected_ack {
                    ws.game.send_packet(op::CLAN_ENTER_REQ, None);
                }
            }
            NetCommand::CreateRoom => {
                if !ws.game.connected_ack {
                    lobby.toast = Some(ToastMessage {
                        text: "Belum terhubung ke server game.".to_string(),
                        is_error: true,
                        ttl_sec: 3.5,
                    });
                    continue;
                }
                let body = build_create_room_req(&lobby);
                mgr.pending_create_bot_count = if lobby.create_room_draft.ai_mode {
                    lobby.create_room_draft.bot_count
                } else {
                    0
                };
                mgr.pending_create_bot_diff = lobby.create_room_draft.bot_difficulty;
                ws.game.send_packet(op::ROOM_CREATE_REQ, Some(&body));
                lobby.create_room_open = false;
            }
            NetCommand::JoinRoom {
                room_id,
                password,
                stealth,
            } => {
                if !ws.game.connected_ack {
                    continue;
                }
                let mut w = Writer::new(10);
                w.write_d(room_id as u32)
                    .write_s(&password, 4)
                    .write_c(0)
                    .write_c(if stealth { 1 } else { 0 });
                ws.game.send_packet(op::ROOM_JOIN_REQ, Some(&w.into_bytes()));
            }
            NetCommand::SendLobbyChat { channel_type, text } => {
                let msg = text.trim();
                if msg.is_empty() || !ws.game.connected_ack {
                    continue;
                }
                let chars: Vec<u16> = msg.encode_utf16().take(120).collect();
                let char_len = chars.len() + 1;
                let mut w = Writer::new(6 + char_len * 2);
                w.write_h(channel_type as u16).write_h(char_len as u16);
                for ch in chars {
                    w.write_h(ch);
                }
                w.write_h(0);
                ws.game.send_packet(op::CHAT_REQ, Some(&w.into_bytes()));
            }
            NetCommand::SendWhisper { target_nick, text } => {
                let nick = target_nick.trim();
                let msg = text.trim();
                if nick.is_empty() || msg.is_empty() || !ws.game.connected_ack {
                    continue;
                }
                let msg_chars: Vec<u16> = msg.encode_utf16().take(120).collect();
                let mut w = Writer::new(2 + 66 + msg_chars.len() * 2 + 2);
                w.write_u(nick, 66).write_h((msg_chars.len() + 1) as u16);
                for ch in msg_chars {
                    w.write_h(ch);
                }
                w.write_h(0);
                ws.game
                    .send_packet(op::WHISPER_NICK_REQ, Some(&w.into_bytes()));
            }
            NetCommand::RefreshRanking(sort) => {
                lobby.ranking_sort = sort;
                rest.fetch_ranking(sort);
            }
            NetCommand::RefreshLiveMatches => {
                rest.fetch_live_matches();
            }
            NetCommand::RefreshReports => {
                if !account.token_b64.is_empty() {
                    rest.fetch_reports(&account.token_b64);
                }
            }
            NetCommand::SubmitBugReport {
                category,
                target_nick,
                map_name,
                description,
            } => {
                let desc = description.trim().to_string();
                if desc.is_empty() {
                    lobby.toast = Some(ToastMessage {
                        text: "Mohon isi deskripsi laporan terlebih dahulu.".to_string(),
                        is_error: true,
                        ttl_sec: 3.5,
                    });
                    continue;
                }
                if !account.token_b64.is_empty() {
                    rest.submit_report(
                        &account.token_b64,
                        category.clone(),
                        target_nick.clone(),
                        map_name.clone(),
                        desc.clone(),
                    );
                }
                if ws.game.connected_ack {
                    let text = format!("[{category}] {target_nick} @ {map_name}: {desc}");
                    let chars: Vec<u16> = text.encode_utf16().take(200).collect();
                    let mut w = Writer::new(4 + chars.len() * 2 + 2);
                    w.write_c(0).write_h((chars.len() + 1) as u16);
                    for ch in chars {
                        w.write_h(ch);
                    }
                    w.write_h(0);
                    ws.game
                        .send_packet(op::BUG_REPORT_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::FetchPrivateStatus => {
                if !account.token_b64.is_empty() {
                    rest.fetch_private_status(&account.token_b64);
                }
            }
            NetCommand::ClaimDailyBonus => {
                if !account.token_b64.is_empty() {
                    rest.claim_daily_bonus(&account.token_b64);
                }
            }
            NetCommand::ClaimFreeCoin => {
                if !account.token_b64.is_empty() {
                    rest.claim_free_coin(&account.token_b64);
                }
            }
            NetCommand::FetchPlaytime { claim } => {
                if !account.token_b64.is_empty() {
                    rest.fetch_or_claim_playtime(&account.token_b64, claim);
                }
            }
            NetCommand::BuyVipTier(tier) => {
                if !account.token_b64.is_empty() {
                    rest.buy_vip_tier(&account.token_b64, tier);
                }
            }
            NetCommand::BuyVipItem(item_id) => {
                if !account.token_b64.is_empty() {
                    rest.buy_vip_item(&account.token_b64, item_id);
                }
            }
            NetCommand::BuyMedals(pack_id) => {
                if !account.token_b64.is_empty() {
                    rest.buy_medals(&account.token_b64, pack_id);
                }
            }
            NetCommand::RedeemCode(code) => {
                let c = code.trim().to_string();
                if c.is_empty() {
                    continue;
                }
                if !account.token_b64.is_empty() {
                    rest.redeem_code(&account.token_b64, c);
                }
            }
            NetCommand::LeaveRoom => {
                if ws.game.connected_ack {
                    ws.game.send_packet(op::LOBBY_ENTER_REQ, None);
                    ws.game.send_packet(op::LOBBY_GET_ROOMLIST_REQ, None);
                }
                room.room_id = -1;
                next_screen.set(AppScreen::Lobby);
            }
            NetCommand::ToggleReady { gm_observer } => {
                if ws.game.connected_ack {
                    let mode: u8 = if gm_observer || room.hidden_gm || (room.is_gm && room.my_slot >= 16)
                    {
                        2
                    } else {
                        0
                    };
                    room.gm_observer_mode = mode == 2;
                    let mut w = Writer::new(5);
                    w.write_c(mode).write_d(0);
                    ws.game
                        .send_packet(op::BATTLE_READYBATTLE_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::SwapTeam { target_team } => {
                if !ws.game.connected_ack {
                    continue;
                }
                if let Some(empty_slot) = room
                    .slots
                    .iter()
                    .find(|s| {
                        (s.slot % 2) == target_team
                            && s.state == 0
                            && s.slot < room.max_players
                    })
                    .map(|s| s.slot)
                {
                    let mut w = Writer::new(5);
                    w.write_d(target_team as u32).write_c(empty_slot);
                    ws.game.send_packet(
                        op::ROOM_PERSONAL_TEAM_CHANGE_REQ,
                        Some(&w.into_bytes()),
                    );
                } else {
                    lobby.toast = Some(ToastMessage {
                        text: "Tidak ada slot kosong di tim tujuan.".to_string(),
                        is_error: true,
                        ttl_sec: 3.0,
                    });
                }
            }
            NetCommand::ChangeSlot { target_slot } => {
                if !ws.game.connected_ack || !room.is_host {
                    continue;
                }
                let mut w = Writer::new(4);
                w.write_d(target_slot as u32);
                ws.game
                    .send_packet(op::ROOM_CHANGE_SLOT_REQ, Some(&w.into_bytes()));
            }
            NetCommand::TransferHost { target_slot } => {
                if !ws.game.connected_ack || !room.is_host {
                    continue;
                }
                let mut w = Writer::new(4);
                w.write_d(target_slot as u32);
                ws.game
                    .send_packet(op::ROOM_REQUEST_MAIN_CHANGE_WHO_REQ, Some(&w.into_bytes()));
            }
            NetCommand::KickRoomSlot { target_slot } => {
                if !ws.game.connected_ack || !room.is_host {
                    continue;
                }
                let mut w = Writer::new(5);
                w.write_c(target_slot).write_d(0);
                ws.game
                    .send_packet(op::SERVER_KICK_PLAYER_ACK, Some(&w.into_bytes()));
            }
            NetCommand::InspectRoomSlot { target_slot } => {
                room.selected_player_modal.open = true;
                room.selected_player_modal.target_slot = target_slot;
                room.selected_player_modal.loading_info = true;
                room.selected_player_modal.info = None;
                if ws.game.connected_ack {
                    let mut w = Writer::new(4);
                    w.write_d(target_slot as u32);
                    ws.game
                        .send_packet(op::ROOM_GET_PLAYERINFO_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::ApplyRoomSettings => {
                if ws.game.connected_ack && room.is_host {
                    let body = build_change_room_info_req(&room, &lobby);
                    ws.game.send_packet(op::ROOM_CHANGE_ROOMINFO_REQ, Some(&body));
                    room.room_settings_open = false;
                }
            }
            NetCommand::StartPracticeMatch => {
                disconnect_match_link(&mut match_link, &mut match_tr);
                match_hud.local_practice_mode = true;
                match_hud.hp = match_hud.max_hp;
                match_hud.pause_menu_open = false;
                room.is_offline_practice = true;
                room.sync_combat_fields();
                next_screen.set(AppScreen::InMatch);
            }
            NetCommand::GiveUpMatch => {
                disconnect_match_link(&mut match_link, &mut match_tr);
                mgr.notify_match_exited();
                match_hud.pause_menu_open = false;
                room.is_offline_practice = false;
                if match_hud.local_practice_mode {
                    match_hud.local_practice_mode = false;
                    next_screen.set(if room.room_id > 0 {
                        AppScreen::ReadyRoom
                    } else {
                        AppScreen::Lobby
                    });
                } else if ws.game.connected_ack {
                    ws.game.send_packet(op::BATTLE_GIVEUPBATTLE_REQ, None);
                } else {
                    next_screen.set(AppScreen::Lobby);
                }
            }
            NetCommand::RequestRespawn => {
                if ws.game.connected_ack && !match_hud.local_practice_mode {
                    let body = build_respawn_req(&account, room.weapon_flags);
                    ws.game.send_packet(op::BATTLE_RESPAWN_REQ, Some(&body));
                } else {
                    match_hud.hp = match_hud.max_hp;
                    match_hud.respawn_menu_open = false;
                }
            }
            NetCommand::QueueMatchAction(action) => {
                queue_match_action(&mut match_link, action);
            }
            NetCommand::SendVoteKickStart {
                target_slot,
                reason,
            } => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(4);
                    w.write_c(target_slot).write_c(reason);
                    ws.game
                        .send_packet(op::VOTE_KICK_START_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::SendVoteKickCast(yes) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(4);
                    w.write_c(if yes { 0 } else { 1 });
                    ws.game
                        .send_packet(op::VOTE_KICK_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::SendVoteLeaderStart { target_slot } => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(4);
                    w.write_c(target_slot);
                    ws.game
                        .send_packet(op::VOTE_LEADER_START_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::SendVoteLeaderCast(yes) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(4);
                    w.write_c(if yes { 0 } else { 1 });
                    ws.game
                        .send_packet(op::VOTE_LEADER_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::RequestShopCatalog => {
                if ws.game.connected_ack {
                    let w = Writer::new(32);
                    ws.game
                        .send_packet(op::SHOP_GET_SAILLIST_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::BuyShopGood { good_id, use_cash } => {
                if !ws.game.connected_ack {
                    continue;
                }
                shop.busy = true;
                let buy_type = if use_cash { 2u8 } else { 1u8 };
                let mut w = Writer::new(16);
                w.write_c(1)
                    .write_c(0)
                    .write_d(good_id)
                    .write_c(buy_type)
                    .write_c(0)
                    .write_q(0);
                ws.game
                    .send_packet(op::SHOP_GOODS_BUY_REQ, Some(&w.into_bytes()));
            }
            NetCommand::GiftShopGood {
                good_id,
                use_cash,
                target_nick,
                message,
            } => {
                if !ws.game.connected_ack {
                    continue;
                }
                let nick = target_nick.trim();
                if nick.is_empty() {
                    shop.feedback = Some("Masukkan nickname penerima hadiah.".to_string());
                    continue;
                }
                shop.busy = true;
                let buy_type = if use_cash { 2u8 } else { 1u8 };
                let msg_trim: String = message.chars().take(60).collect();
                let mut w = Writer::new(140);
                w.write_c(1)
                    .write_d(good_id)
                    .write_c(buy_type)
                    .write_c((nick.chars().count() * 2) as u8)
                    .write_u(nick, nick.chars().count() * 2)
                    .write_c((msg_trim.chars().count() * 2) as u8)
                    .write_u(&msg_trim, msg_trim.chars().count() * 2);
                ws.game
                    .send_packet(op::SHOP_GOODS_GIFT_REQ, Some(&w.into_bytes()));
            }
            NetCommand::EquipSingleItem { object_id, slot } => {
                if let Some(inv_item) = inventory
                    .owned_items
                    .iter()
                    .find(|x| x.object_id == object_id)
                    .cloned()
                {
                    let slot_idx = slot as usize;
                    if inv_item.item_id >= 600_000 && inv_item.item_id < 700_000 {
                        account.equipped_loadout.chara.item_id = inv_item.item_id;
                        account.equipped_loadout.chara.object_id = inv_item.object_id;
                    } else if slot_idx < 5 {
                        account.equipped_loadout.weapons[slot_idx].item_id = inv_item.item_id;
                        account.equipped_loadout.weapons[slot_idx].object_id = inv_item.object_id;
                    }
                    account.sync_equipped_shortcuts();
                    if ws.game.connected_ack {
                        let mut w1 = Writer::new(5);
                        w1.write_d(object_id).write_c(slot);
                        ws.game
                            .send_packet(op::EQUIP_SINGLE_REQ, Some(&w1.into_bytes()));
                        let body = build_char_change_equip_req(&account);
                        ws.game
                            .send_packet(op::CHAR_CHANGE_EQUIP_REQ, Some(&body));
                    }
                }
            }
            NetCommand::EquipCharaSlot { chara_slot } => {
                if let Some(ch) = inventory.characters.iter().find(|c| c.slot == chara_slot).cloned()
                {
                    account.equipped_loadout.chara.item_id = ch.item_id;
                    account.equipped_loadout.chara.object_id = ch.object_id;
                    if account.equipped_loadout.chara_slots.is_empty() {
                        account.equipped_loadout.chara_slots.push(ch.slot);
                    } else {
                        account.equipped_loadout.chara_slots[0] = ch.slot;
                    }
                    account.sync_equipped_shortcuts();
                    if ws.game.connected_ack {
                        let body = build_char_change_equip_req(&account);
                        ws.game
                            .send_packet(op::CHAR_CHANGE_EQUIP_REQ, Some(&body));
                    }
                }
            }
            NetCommand::DeleteInventoryItem { object_id } => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(4);
                    w.write_d(object_id);
                    ws.game
                        .send_packet(op::SHOP_DELETE_ITEM_ACK, Some(&w.into_bytes()));
                }
            }
            NetCommand::UseCouponItemStr { object_id, text } => {
                let clean = text.trim().to_string();
                let chars: Vec<u16> = clean.encode_utf16().collect();
                let byte_len = chars.len() * 2;
                if byte_len == 0 || byte_len > 255 {
                    if let Some(m) = inventory.use_modal.as_mut() {
                        m.feedback = Some("Panjang teks tidak valid (1..120 karakter).".to_string());
                    }
                    continue;
                }
                if let Some(m) = inventory.use_modal.as_ref() {
                    mgr.pending_use_item = Some((object_id, m.item_id));
                    match m.kind {
                        UseItemKind::ChangeNick => account.nickname = clean.clone(),
                        UseItemKind::FakeNick => account.fake_nick = clean.clone(),
                        UseItemKind::ChangeClanName => account.clan_name = clean.clone(),
                        _ => {}
                    }
                }
                if ws.game.connected_ack {
                    let mut w = Writer::new(5 + byte_len);
                    w.write_d(object_id).write_c(byte_len as u8);
                    for c in chars {
                        w.write_h(c);
                    }
                    ws.game.send_packet(op::USE_ITEM_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::UseCouponItemArg { object_id, arg } => {
                if let Some(m) = inventory.use_modal.as_ref() {
                    mgr.pending_use_item = Some((object_id, m.item_id));
                    match m.kind {
                        UseItemKind::FakeRank => account.fake_rank = arg,
                        UseItemKind::NickColor => account.nick_color = arg as u8,
                        UseItemKind::MuzzleFlashColor => account.muzzle_color = arg as u16,
                        UseItemKind::ClanNameColor => account.clan_name_color = arg as u8,
                        UseItemKind::ClanMarkPicker => account.clan_logo = arg,
                        _ => {}
                    }
                }
                if ws.game.connected_ack {
                    let mut w = Writer::new(9);
                    w.write_d(object_id).write_c(4).write_d(arg);
                    ws.game.send_packet(op::USE_ITEM_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::UseCouponItemByte { object_id, value } => {
                if let Some(m) = inventory.use_modal.as_ref() {
                    mgr.pending_use_item = Some((object_id, m.item_id));
                    match m.kind {
                        UseItemKind::CrosshairColor => account.crosshair_color = value as u16,
                        UseItemKind::NickBorderColor => account.nick_border_color = value,
                        UseItemKind::FakeRank => account.fake_rank = value as u32,
                        _ => {}
                    }
                }
                if ws.game.connected_ack {
                    let mut w = Writer::new(6);
                    w.write_d(object_id).write_c(1).write_c(value);
                    ws.game.send_packet(op::USE_ITEM_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::UsePbInspector {
                object_id,
                target_slot,
            } => {
                mgr.pending_inspect_slot = Some(target_slot);
                if let Some(m) = inventory.use_modal.as_ref() {
                    mgr.pending_use_item = Some((object_id, m.item_id));
                }
                if ws.game.connected_ack {
                    let mut w = Writer::new(6);
                    w.write_d(object_id).write_c(1).write_c(target_slot);
                    ws.game.send_packet(op::USE_ITEM_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::CreateChara {
                good_id,
                use_cash,
                name,
            } => {
                if ws.game.connected_ack {
                    let nm: String = name.chars().take(32).collect();
                    let char_cnt = nm.encode_utf16().count();
                    let mut w = Writer::new(12 + char_cnt * 2);
                    w.write_c(0)
                        .write_c(char_cnt as u8)
                        .write_u(&nm, char_cnt * 2)
                        .write_c(0)
                        .write_d(good_id)
                        .write_c(if use_cash { 2 } else { 1 })
                        .write_c(0);
                    ws.game
                        .send_packet(op::CHAR_CREATE_CHARA_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::DeleteChara { slot } => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(1);
                    w.write_c(slot);
                    ws.game
                        .send_packet(op::CHAR_DELETE_CHARA_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::EnterClanHall => {
                if ws.game.connected_ack {
                    ws.game.send_packet(op::CLAN_ENTER_REQ, None);
                }
            }
            NetCommand::RefreshClanList => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(4);
                    w.write_d(0);
                    ws.game.send_packet(op::CLAN_LIST_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::RefreshClanDetail => {
                if ws.game.connected_ack && clan.clan_id > 0 {
                    let mut w = Writer::new(5);
                    w.write_d(clan.clan_id).write_c(0);
                    ws.game
                        .send_packet(op::CLAN_DETAIL_REQ, Some(&w.into_bytes()));
                    ws.game.send_packet(op::CLAN_MEMBER_CTX_REQ, None);
                    ws.game.send_packet(op::CLAN_REQ_CTX_REQ, None);
                }
            }
            NetCommand::CreateClan { name, intro, mark } => {
                let nm: String = name.trim().chars().take(16).collect();
                let it: String = intro.trim().chars().take(120).collect();
                if nm.len() < 2 {
                    clan.feedback = Some("Nama klan minimal 2 karakter.".to_string());
                    continue;
                }
                if ws.game.connected_ack {
                    let nm_len = (nm.encode_utf16().count() + 1) as u8;
                    let it_len = (it.encode_utf16().count() + 1) as u8;
                    let mut w = Writer::new(260);
                    w.write_c(nm_len)
                        .write_c(it_len)
                        .write_c(0)
                        .write_u(&nm, (nm_len as usize) * 2)
                        .write_u(&it, (it_len as usize) * 2)
                        .write_d(mark.encode());
                    ws.game
                        .send_packet(op::CLAN_CREATE_REQ, Some(&w.into_bytes()));
                    clan.create_modal_open = false;
                }
            }
            NetCommand::JoinClan { clan_id, note } => {
                if ws.game.connected_ack {
                    let nt: String = note.trim().chars().take(120).collect();
                    let nt_len = (nt.encode_utf16().count() + 1) as u8;
                    let mut w = Writer::new(8 + (nt_len as usize) * 2);
                    w.write_d(clan_id)
                        .write_c(nt_len)
                        .write_u(&nt, (nt_len as usize) * 2);
                    ws.game.send_packet(op::CLAN_JOIN_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::CancelClanJoin => {
                if ws.game.connected_ack {
                    ws.game.send_packet(op::CLAN_CANCEL_REQ, None);
                }
            }
            NetCommand::LeaveClan => {
                if ws.game.connected_ack {
                    ws.game.send_packet(op::CLAN_SECEDE_REQ, None);
                }
            }
            NetCommand::SendClanChat(text) => {
                let msg = text.trim();
                if !msg.is_empty() && ws.game.connected_ack {
                    let len = (msg.encode_utf16().count() + 1) as u8;
                    let mut w = Writer::new(4 + (len as usize) * 2);
                    w.write_c(len).write_u(msg, (len as usize) * 2);
                    ws.game.send_packet(op::CLAN_CHAT_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::UpdateClanNotice(notice) => {
                if ws.game.connected_ack {
                    let clean: String = notice.trim().chars().take(120).collect();
                    let len = (clean.encode_utf16().count() + 1) as u8;
                    let mut w = Writer::new(4 + (len as usize) * 2);
                    w.write_c(len).write_u(&clean, (len as usize) * 2);
                    ws.game
                        .send_packet(op::CLAN_NOTICE_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::UpdateClanIntro(intro) => {
                if ws.game.connected_ack {
                    let clean: String = intro.trim().chars().take(120).collect();
                    let len = (clean.encode_utf16().count() + 1) as u8;
                    let mut w = Writer::new(4 + (len as usize) * 2);
                    w.write_c(len).write_u(&clean, (len as usize) * 2);
                    ws.game
                        .send_packet(op::CLAN_INTRO_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::AcceptClanApplicant(pid) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(9);
                    w.write_c(1).write_q(pid);
                    ws.game
                        .send_packet(op::CLAN_ACCEPT_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::DenyClanApplicant(pid) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(9);
                    w.write_c(1).write_q(pid);
                    ws.game
                        .send_packet(op::CLAN_DENY_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::PromoteClanStaff(pid) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(9);
                    w.write_c(1).write_q(pid);
                    ws.game
                        .send_packet(op::CLAN_STAFF_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::DemoteClanRegular(pid) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(9);
                    w.write_c(1).write_q(pid);
                    ws.game
                        .send_packet(op::CLAN_REGULAR_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::TransferClanMaster(pid) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(8);
                    w.write_q(pid);
                    ws.game
                        .send_packet(op::CLAN_MASTER_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::DeportClanMember(pid) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(9);
                    w.write_c(1).write_q(pid);
                    ws.game
                        .send_packet(op::CLAN_DEPORT_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::InviteToClan(pid) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(8);
                    w.write_q(pid);
                    ws.game
                        .send_packet(op::CLAN_INVITE_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::RefreshClanWarTeams => {
                clan.active_tab = ClanTab::ClanWar;
                if ws.game.connected_ack {
                    let mut w = Writer::new(4);
                    w.write_h(0);
                    ws.game
                        .send_packet(op::CW_LIST_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::CreateClanWarTeam { max_players } => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(1);
                    w.write_c(max_players.clamp(4, 8));
                    ws.game
                        .send_packet(op::CW_CREATE_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::JoinClanWarTeam(match_id) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(4);
                    w.write_d(match_id as u32);
                    ws.game
                        .send_packet(op::CW_JOIN_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::LeaveClanWarTeam => {
                if ws.game.connected_ack {
                    ws.game.send_packet(op::CW_LEAVE_REQ, None);
                }
            }
            NetCommand::StartClanWarMatchmaking => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(1);
                    w.write_c(1);
                    ws.game
                        .send_packet(op::CW_MATCHMAKING_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::CancelClanWarMatchmaking => {
                if ws.game.connected_ack {
                    ws.game.send_packet(op::CW_CANCEL_REQ, None);
                }
            }
            NetCommand::InviteFriend(nick) => {
                let clean = nick.trim();
                if clean.is_empty() {
                    continue;
                }
                if ws.game.connected_ack {
                    let mut w = Writer::new(66);
                    w.write_u(clean, 66);
                    ws.game
                        .send_packet(op::FRIEND_INVITE_REQ, Some(&w.into_bytes()));
                    social.add_friend_nick.clear();
                    social.feedback = Some(format!("Permintaan teman dikirim ke {clean}."));
                }
            }
            NetCommand::AcceptFriend(idx) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(1);
                    w.write_c(idx);
                    ws.game
                        .send_packet(op::FRIEND_ACCEPT_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::DeleteFriend(idx) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(1);
                    w.write_c(idx);
                    ws.game
                        .send_packet(op::FRIEND_DELETE_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::SendNote { to_nick, text } => {
                let nick = to_nick.trim();
                let body = text.trim();
                if nick.is_empty() || body.is_empty() {
                    social.feedback = Some("Penerima dan isi pesan wajib diisi.".to_string());
                    continue;
                }
                if ws.game.connected_ack {
                    let n_len = (nick.encode_utf16().count() + 1) as u8;
                    let b_len = (body.encode_utf16().count() + 1) as u8;
                    let mut w = Writer::new(2 + (n_len as usize + b_len as usize) * 2);
                    w.write_c(n_len)
                        .write_c(b_len)
                        .write_u(nick, (n_len as usize) * 2)
                        .write_u(body, (b_len as usize) * 2);
                    ws.game.send_packet(op::NOTE_SEND_REQ, Some(&w.into_bytes()));
                    social.note_text.clear();
                    social.compose_note_open = false;
                }
            }
            NetCommand::MarkNoteRead(note_id) => {
                if let Some(n) = social.notes.iter_mut().find(|n| n.id == note_id) {
                    n.state = 0;
                }
                if ws.game.connected_ack {
                    let mut w = Writer::new(5);
                    w.write_c(1).write_d(note_id);
                    ws.game.send_packet(op::NOTE_READ_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::DeleteNote(note_id) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(5);
                    w.write_c(1).write_d(note_id);
                    ws.game
                        .send_packet(op::NOTE_DELETE_REQ, Some(&w.into_bytes()));
                }
                social.notes.retain(|n| n.id != note_id);
            }
            NetCommand::SelectMissionSlot(slot_idx) => {
                let idx = (slot_idx as usize).min(3);
                profile.active_mission_slot = idx as u8;
                if ws.game.connected_ack {
                    let card = profile.mission_slots[idx].current_card;
                    let flags = profile.mission_slots[idx]
                        .flags
                        .get(card as usize)
                        .copied()
                        .unwrap_or(0);
                    let mut w = Writer::new(4);
                    w.write_c(idx as u8).write_c(card).write_h(flags);
                    ws.game
                        .send_packet(op::MISSION_ACTIVE_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::BuyMissionCardSet(set_id) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(1);
                    w.write_c(set_id);
                    ws.game
                        .send_packet(op::MISSION_BUY_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::DeleteMissionCardSet(slot_idx) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(1);
                    w.write_c(slot_idx.min(3));
                    ws.game
                        .send_packet(op::MISSION_DELETE_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::AcquireTitle(title_id) => {
                if ws.game.connected_ack {
                    let mut w = Writer::new(1);
                    w.write_c(title_id);
                    ws.game
                        .send_packet(op::TITLE_CHANGE_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::EquipTitle { slot, title_id } => {
                let s = (slot as usize).min(2);
                profile.equipped_titles[s] = title_id;
                if ws.game.connected_ack {
                    let mut w = Writer::new(2);
                    w.write_c(s as u8).write_c(title_id);
                    ws.game
                        .send_packet(op::TITLE_EQUIP_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::ReleaseTitle { slot, title_id } => {
                let s = (slot as usize).min(2);
                profile.equipped_titles[s] = 0;
                if ws.game.connected_ack {
                    let mut w = Writer::new(2);
                    w.write_c(s as u8).write_c(title_id);
                    ws.game
                        .send_packet(op::TITLE_RELEASE_REQ, Some(&w.into_bytes()));
                }
            }
            NetCommand::SaveGraphicsSettings => {
                apply_brightness_css(settings.brightness);
                let q_str = match settings.quality {
                    crate::state::GraphicsQuality::Lite => "Lite",
                    crate::state::GraphicsQuality::Standar => "Standar",
                    crate::state::GraphicsQuality::HD => "HD",
                };
                let json = serde_json::json!({
                    "quality": q_str,
                    "brightness": settings.brightness,
                    "mouse_sensitivity": settings.mouse_sensitivity,
                    "gyro_sensitivity": settings.gyro_sensitivity,
                    "master_volume": settings.master_volume,
                })
                .to_string();
                save_local_storage("pb_graphics_settings_v1", &json);
                settings.status_msg = Some("Pengaturan grafis & kontrol tersimpan.".to_string());
            }
            NetCommand::SaveMobileHudLayout => {
                if let Ok(json) = serde_json::to_string(&settings.mobile_hud_layout) {
                    save_local_storage("pb_mobile_hud_layout_v1", &json);
                }
                if !account.token_b64.is_empty() {
                    rest.save_hud_config(&account.token_b64, settings.mobile_hud_layout.clone());
                } else {
                    settings.status_msg = Some("Tata letak HUD tersimpan secara lokal.".to_string());
                }
            }
            NetCommand::LoadMobileHudLayout => {
                if !account.token_b64.is_empty() {
                    rest.load_hud_config(&account.token_b64);
                }
            }
            NetCommand::RefreshCacheStats => {
                request_cache_stats_refresh(&cache_inbox);
            }
            NetCommand::ClearAllCache => {
                clear_total_cache();
                settings.cache_stats.confirm_clear_armed = false;
                settings.cache_stats.label = "Membersihkan cache...".to_string();
                settings.status_msg = Some("Permintaan pembersihan cache total dijalankan.".to_string());
                request_cache_stats_refresh(&cache_inbox);
            }
        }
    }

    // Keep unused imports warning-free on native/wasm
    let _ = HashSet::<u32>::new();
    let _ = AssetResolver::default;
}
