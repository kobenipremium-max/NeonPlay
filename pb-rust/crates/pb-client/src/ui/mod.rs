pub mod channels;
pub mod clan;
pub mod inventory;
pub mod lobby;
pub mod login;
pub mod profile;
pub mod ready_room;
pub mod settings;
pub mod shop;
pub mod social;
pub mod theme;

use bevy::prelude::*;

use crate::net::{NetCommand, NetCommandQueue};
use crate::state::catalog_data::{
    AVAILABLE_MAPS, KILLS_TABLE, ROOM_MODES, TIMES_MIN_TABLE,
};
use crate::state::{
    AccountState, AppScreen, ClanMarkParts, ClanState, ClanTab, CurrencyFilter,
    GraphicsHudSettings, InventoryState, ItemFilter, LobbyPage, LobbyState, MatchHudState,
    ProfileMissionState, RoomSortKey, RoomState, ShopSortMode, ShopState, SocialState, SocialTab,
    ToastMessage, UseItemKind, UseItemModalState,
};
use crate::ui::channels::build_channels_screen;
use crate::ui::clan::build_clan_screen;
use crate::ui::inventory::{build_inventory_screen, detect_coupon_kind};
use crate::ui::lobby::build_lobby_main_view;
use crate::ui::login::build_login_screen;
use crate::ui::profile::build_profile_screen;
use crate::ui::ready_room::build_ready_room_screen;
use crate::ui::settings::{build_settings_overlay, handle_hud_editor_drag, HudDragState};
use crate::ui::shop::build_shop_screen;
use crate::ui::social::build_social_screen;
use crate::ui::theme::{
    handle_keyboard_text_input, handle_scroll_wheel, FocusedField, UiAction, UiDirty, UiScreenRoot,
};

#[derive(Component)]
pub struct UiOverlayCamera;

pub struct PbUiPlugin;

impl Plugin for PbUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FocusedField>()
            .init_resource::<UiDirty>()
            .init_resource::<HudDragState>()
            .add_systems(Startup, mark_ui_dirty_startup)
            .add_systems(
                Update,
                (
                    sync_ui_camera_clear_color,
                    handle_ui_button_actions,
                    handle_keyboard_text_input,
                    handle_scroll_wheel,
                    handle_hud_editor_drag,
                    tick_toast_and_change_detection,
                    rebuild_ui_when_dirty,
                )
                    .chain(),
            );
    }
}

fn mark_ui_dirty_startup(mut commands: Commands, mut dirty: ResMut<UiDirty>) {
    dirty.mark();
    commands.spawn((
        UiOverlayCamera,
        Camera2d,
        Camera {
            order: 10,
            clear_color: ClearColorConfig::Default,
            ..default()
        },
        IsDefaultUiCamera,
    ));
}

fn sync_ui_camera_clear_color(
    screen: Res<State<AppScreen>>,
    mut cam_q: Query<&mut Camera, With<UiOverlayCamera>>,
) {
    let want_none = matches!(
        *screen.get(),
        AppScreen::Channels | AppScreen::Lobby | AppScreen::ReadyRoom | AppScreen::InMatch
    );
    for mut cam in cam_q.iter_mut() {
        cam.clear_color = if want_none {
            ClearColorConfig::None
        } else {
            ClearColorConfig::Default
        };
    }
}

#[allow(clippy::too_many_arguments)]
fn tick_toast_and_change_detection(
    time: Res<Time>,
    screen: Res<State<AppScreen>>,
    account: Res<AccountState>,
    mut lobby: ResMut<LobbyState>,
    room: Res<RoomState>,
    shop: Res<ShopState>,
    inventory: Res<InventoryState>,
    clan: Res<ClanState>,
    social: Res<SocialState>,
    profile: Res<ProfileMissionState>,
    settings: Res<GraphicsHudSettings>,
    focused: Res<FocusedField>,
    mut dirty: ResMut<UiDirty>,
) {
    if let Some(toast) = lobby.toast.as_mut() {
        toast.ttl_sec -= time.delta_secs();
        if toast.ttl_sec <= 0.0 {
            lobby.toast = None;
            dirty.mark();
        }
    }

    if screen.is_changed()
        || account.is_changed()
        || room.is_changed()
        || shop.is_changed()
        || inventory.is_changed()
        || clan.is_changed()
        || social.is_changed()
        || profile.is_changed()
        || settings.is_changed()
        || focused.is_changed()
    {
        dirty.mark();
    } else if lobby.is_changed() {
        // Avoid full rebuild if only toast timer ticked down
        let cur_toast = lobby.toast.as_ref().map(|t| t.text.clone());
        if cur_toast != dirty.last_toast_text || !lobby.is_added() {
            dirty.last_toast_text = cur_toast;
            dirty.mark();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn rebuild_ui_when_dirty(
    mut commands: Commands,
    mut dirty: ResMut<UiDirty>,
    screen: Res<State<AppScreen>>,
    existing: Query<Entity, With<UiScreenRoot>>,
    account: Res<AccountState>,
    lobby: Res<LobbyState>,
    room: Res<RoomState>,
    shop: Res<ShopState>,
    inventory: Res<InventoryState>,
    clan: Res<ClanState>,
    social: Res<SocialState>,
    profile: Res<ProfileMissionState>,
    settings: Res<GraphicsHudSettings>,
    focused: Res<FocusedField>,
) {
    if !dirty.dirty {
        return;
    }
    dirty.dirty = false;

    for e in &existing {
        commands.entity(e).despawn_recursive();
    }

    if cfg!(target_arch = "wasm32") {
        // Pure Rust WASM DOM UI (`ui_dom`) renders PB Neon screens directly over the Bevy canvas.
        return;
    }

    let cur_screen = *screen.get();
    if cur_screen == AppScreen::InMatch && !settings.settings_open && !settings.hud_editor_open {
        return;
    }

    let unread_notes = social.notes.iter().filter(|n| n.is_unread()).count();

    commands
        .spawn((
            UiScreenRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
        ))
        .with_children(|root| {
            match cur_screen {
                AppScreen::Login => build_login_screen(root, &account, focused.active),
                AppScreen::Channels => build_channels_screen(root, &account, &lobby),
                AppScreen::Lobby => match lobby.active_page {
                    LobbyPage::Main => {
                        build_lobby_main_view(root, &account, &lobby, unread_notes, focused.active)
                    }
                    LobbyPage::Shop => build_shop_screen(
                        root,
                        &account,
                        &lobby,
                        &shop,
                        unread_notes,
                        focused.active,
                    ),
                    LobbyPage::Inventory => build_inventory_screen(
                        root,
                        &account,
                        &lobby,
                        &inventory,
                        unread_notes,
                        focused.active,
                    ),
                    LobbyPage::Clan => build_clan_screen(
                        root,
                        &account,
                        &lobby,
                        &clan,
                        unread_notes,
                        focused.active,
                    ),
                    LobbyPage::Social => {
                        build_social_screen(root, &account, &lobby, &social, focused.active)
                    }
                    LobbyPage::Profile => {
                        build_profile_screen(root, &account, &lobby, &profile, unread_notes)
                    }
                    LobbyPage::Settings => {
                        build_lobby_main_view(root, &account, &lobby, unread_notes, focused.active)
                    }
                },
                AppScreen::ReadyRoom => build_ready_room_screen(
                    root,
                    &account,
                    &room,
                    &lobby.chat_log,
                    focused.active,
                ),
                AppScreen::InMatch => {}
            }

            if settings.settings_open || settings.hud_editor_open {
                build_settings_overlay(root, &settings);
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn handle_ui_button_actions(
    interactions: Query<(&Interaction, &UiAction), Changed<Interaction>>,
    mut focused: ResMut<FocusedField>,
    mut dirty: ResMut<UiDirty>,
    mut account: ResMut<AccountState>,
    mut lobby: ResMut<LobbyState>,
    mut room: ResMut<RoomState>,
    mut shop: ResMut<ShopState>,
    mut inventory: ResMut<InventoryState>,
    mut clan: ResMut<ClanState>,
    mut social: ResMut<SocialState>,
    mut profile: ResMut<ProfileMissionState>,
    mut settings: ResMut<GraphicsHudSettings>,
    mut _match_hud: ResMut<MatchHudState>,
    mut net_q: ResMut<NetCommandQueue>,
) {
    for (interaction, action) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        dirty.mark();
        match action.clone() {
            UiAction::FocusField(field) => {
                focused.active = Some(field);
            }
            UiAction::SetAuthMode(reg) => {
                account.register_mode = reg;
                account.auth_error = None;
            }
            UiAction::ToggleRememberUsername => {
                account.remember_username = !account.remember_username;
            }
            UiAction::SubmitAuth => {
                if account.register_mode {
                    net_q.push(NetCommand::Register {
                        username: account.login_username.clone(),
                        password: account.login_password.clone(),
                        email: account.login_email.clone(),
                    });
                } else {
                    net_q.push(NetCommand::Login {
                        username: account.login_username.clone(),
                        password: account.login_password.clone(),
                    });
                }
            }
            UiAction::ClearAuthError => {
                account.auth_error = None;
            }
            UiAction::SelectServer(idx) => {
                net_q.push(NetCommand::SelectServer { server_idx: idx });
            }
            UiAction::SelectChannel(ch) => {
                net_q.push(NetCommand::SelectChannel { channel_id: ch });
            }
            UiAction::RefreshChannels => {
                net_q.push(NetCommand::RefreshChannels);
            }
            UiAction::Logout => {
                net_q.push(NetCommand::Logout);
            }
            UiAction::NavPage(page) => {
                net_q.push(NetCommand::EnterLobbyPage(page));
            }
            UiAction::OpenSettings(open) => {
                settings.settings_open = open;
                if open {
                    net_q.push(NetCommand::RefreshCacheStats);
                }
            }
            UiAction::OpenRanking(open) => {
                lobby.ranking_modal_open = open;
                if open {
                    net_q.push(NetCommand::RefreshRanking(lobby.ranking_sort));
                }
            }
            UiAction::OpenPrivateHub(open) => {
                lobby.private_hub_open = open;
                if open {
                    net_q.push(NetCommand::FetchPrivateStatus);
                }
            }
            UiAction::SetPrivateHubTab(tab) => {
                lobby.private_hub_tab = tab;
                if tab == crate::state::PrivateHubTab::Reports {
                    net_q.push(NetCommand::RefreshReports);
                }
            }
            UiAction::OpenCreateRoom(open) => {
                lobby.create_room_open = open;
            }
            UiAction::SetRoomFilter(f) => {
                lobby.room_filter = f;
            }
            UiAction::SetRoomSort(key) => {
                if lobby.room_sort_key == key {
                    lobby.room_sort_desc = !lobby.room_sort_desc;
                } else {
                    lobby.room_sort_key = key;
                    lobby.room_sort_desc = false;
                }
            }
            UiAction::ResetLobbyFilters => {
                lobby.room_search.clear();
                lobby.room_filter = crate::state::RoomFilter::All;
                lobby.room_sort_key = RoomSortKey::RoomId;
                lobby.room_sort_desc = false;
            }
            UiAction::SelectLobbyRoom(rid) => {
                lobby.selected_room_id = Some(rid);
            }
            UiAction::JoinSelectedRoom => {
                if let Some(rid) = lobby.selected_room_id {
                    try_join_room(&mut lobby, &mut net_q, rid);
                }
            }
            UiAction::JoinRoomId(rid) => {
                lobby.selected_room_id = Some(rid);
                try_join_room(&mut lobby, &mut net_q, rid);
            }
            UiAction::SubmitRoomPasswordJoin => {
                if let Some(rid) = lobby.password_prompt_room_id {
                    net_q.push(NetCommand::JoinRoom {
                        room_id: rid,
                        password: lobby.room_password_draft.clone(),
                        stealth: false,
                    });
                }
            }
            UiAction::CancelRoomPasswordModal => {
                lobby.password_prompt_room_id = None;
                lobby.room_password_draft.clear();
            }
            UiAction::RefreshRooms => {
                net_q.push(NetCommand::RefreshRoomList);
            }
            UiAction::SetChatChannel(code) => {
                lobby.chat_tab = match code {
                    5 => crate::state::ChatChannel::Team,
                    7 => crate::state::ChatChannel::Clan,
                    _ => crate::state::ChatChannel::All,
                };
            }
            UiAction::SendLobbyChat => {
                let text = lobby.chat_draft.trim().to_string();
                if !text.is_empty() {
                    let ch = match lobby.chat_tab {
                        crate::state::ChatChannel::All | crate::state::ChatChannel::System => 1,
                        crate::state::ChatChannel::Team => 5,
                        crate::state::ChatChannel::Clan => 7,
                        crate::state::ChatChannel::Whisper => 1,
                    };
                    net_q.push(NetCommand::SendLobbyChat {
                        channel_type: ch,
                        text,
                    });
                    lobby.chat_draft.clear();
                }
            }
            UiAction::SetRankingSort(s) => {
                net_q.push(NetCommand::RefreshRanking(s));
            }
            UiAction::ClaimDailyBonus => {
                net_q.push(NetCommand::ClaimDailyBonus);
            }
            UiAction::ClaimFreeCoin => {
                net_q.push(NetCommand::ClaimFreeCoin);
            }
            UiAction::ClaimPlaytimeReward => {
                net_q.push(NetCommand::FetchPlaytime { claim: true });
            }
            UiAction::BuyVipTier(tier) => {
                net_q.push(NetCommand::BuyVipTier(tier));
            }
            UiAction::BuyVipItem(item_id) => {
                net_q.push(NetCommand::BuyVipItem(item_id));
            }
            UiAction::BuyMedals(pack_id) => {
                net_q.push(NetCommand::BuyMedals(pack_id));
            }
            UiAction::SubmitRedeemCode => {
                let c = lobby.redeem_code_draft.trim().to_string();
                if !c.is_empty() {
                    net_q.push(NetCommand::RedeemCode(c));
                }
            }
            UiAction::SetReportCategory(cat) => {
                lobby.report_category = cat;
            }
            UiAction::SubmitReport => {
                net_q.push(NetCommand::SubmitBugReport {
                    category: lobby.report_category.clone(),
                    target_nick: lobby.report_target_nick.clone(),
                    map_name: lobby.report_map_name.clone(),
                    description: lobby.report_description.clone(),
                });
            }
            UiAction::StartOfflinePractice => {
                net_q.push(NetCommand::StartPracticeMatch);
            }
            UiAction::CycleCreateMap(dir) => {
                let cur = AVAILABLE_MAPS
                    .iter()
                    .position(|m| m.map_id == lobby.create_room_draft.map_id)
                    .unwrap_or(0) as isize;
                let n = AVAILABLE_MAPS.len() as isize;
                let next = (cur + dir as isize).rem_euclid(n) as usize;
                lobby.create_room_draft.map_id = AVAILABLE_MAPS[next].map_id;
            }
            UiAction::CycleCreateMode(dir) => {
                let n = ROOM_MODES.len() as isize;
                let cur = lobby.create_room_draft.mode_index as isize;
                let next = (cur + dir as isize).rem_euclid(n) as usize;
                lobby.create_room_draft.mode_index = next;
                let m = &ROOM_MODES[next];
                lobby.create_room_draft.ai_mode = m.stage == 2 || m.stage == 4 || m.stage == 6;
            }
            UiAction::CycleCreateMaxPlayers => {
                lobby.create_room_draft.max_players = match lobby.create_room_draft.max_players {
                    4 => 8,
                    8 => 10,
                    10 => 16,
                    _ => 4,
                };
            }
            UiAction::ToggleCreateAiMode => {
                lobby.create_room_draft.ai_mode = !lobby.create_room_draft.ai_mode;
            }
            UiAction::StepCreateBotCount(d) => {
                let v = (lobby.create_room_draft.bot_count as i16 + d as i16).clamp(1, 8) as u8;
                lobby.create_room_draft.bot_count = v;
            }
            UiAction::StepCreateBotDifficulty(d) => {
                let v =
                    (lobby.create_room_draft.bot_difficulty as i16 + d as i16).clamp(1, 10) as u8;
                lobby.create_room_draft.bot_difficulty = v;
            }
            UiAction::SubmitCreateRoom => {
                net_q.push(NetCommand::CreateRoom);
            }
            UiAction::LeaveRoom => {
                net_q.push(NetCommand::LeaveRoom);
            }
            UiAction::ToggleReady(gm_obs) => {
                net_q.push(NetCommand::ToggleReady {
                    gm_observer: gm_obs,
                });
            }
            UiAction::SwapTeam(team) => {
                net_q.push(NetCommand::SwapTeam { target_team: team });
            }
            UiAction::ClickRoomSlot(slot_idx) => {
                let s = &room.slots[slot_idx as usize];
                if !s.nick.is_empty() && s.state >= 3 {
                    net_q.push(NetCommand::InspectRoomSlot {
                        target_slot: slot_idx,
                    });
                } else if room.is_host && slot_idx < 16 {
                    net_q.push(NetCommand::ChangeSlot {
                        target_slot: slot_idx,
                    });
                }
            }
            UiAction::OpenRoomSettings(open) => {
                room.room_settings_open = open;
            }
            UiAction::CycleRoomMap(dir) => {
                let cur = AVAILABLE_MAPS
                    .iter()
                    .position(|m| m.map_id == room.map_id)
                    .unwrap_or(0) as isize;
                let n = AVAILABLE_MAPS.len() as isize;
                room.map_id = AVAILABLE_MAPS[(cur + dir as isize).rem_euclid(n) as usize].map_id;
            }
            UiAction::CycleRoomMode(dir) => {
                let cur = ROOM_MODES
                    .iter()
                    .position(|m| {
                        m.rule == room.rule && m.stage == room.stage && m.room_type == room.room_type
                    })
                    .unwrap_or(0) as isize;
                let n = ROOM_MODES.len() as isize;
                let m = &ROOM_MODES[(cur + dir as isize).rem_euclid(n) as usize];
                room.rule = m.rule;
                room.stage = m.stage;
                room.room_type = m.room_type;
            }
            UiAction::CycleRoomTime(dir) => {
                let cur = TIMES_MIN_TABLE
                    .iter()
                    .position(|&v| v == room.time_limit as u16)
                    .unwrap_or(2) as isize;
                let n = TIMES_MIN_TABLE.len() as isize;
                room.time_limit = TIMES_MIN_TABLE[(cur + dir as isize).rem_euclid(n) as usize] as u8;
            }
            UiAction::CycleRoomKillLimit(dir) => {
                let cur = KILLS_TABLE
                    .iter()
                    .position(|&v| v == room.kill_limit as u16)
                    .unwrap_or(0) as isize;
                let n = KILLS_TABLE.len() as isize;
                room.kill_limit = KILLS_TABLE[(cur + dir as isize).rem_euclid(n) as usize] as u8;
            }
            UiAction::ToggleRoomWeaponFlag(bit) => {
                room.weapon_flags ^= bit;
            }
            UiAction::StepRoomBotCount(d) => {
                room.bot_count = (room.bot_count as i16 + d as i16).clamp(1, 8) as u8;
            }
            UiAction::StepRoomBotDiff(d) => {
                room.bot_difficulty = (room.bot_difficulty as i16 + d as i16).clamp(1, 10) as u8;
            }
            UiAction::ApplyRoomSettings => {
                net_q.push(NetCommand::ApplyRoomSettings);
            }
            UiAction::SendRoomChat => {
                let text = room.chat_draft.trim().to_string();
                if !text.is_empty() {
                    net_q.push(NetCommand::SendLobbyChat {
                        channel_type: 1,
                        text,
                    });
                    room.chat_draft.clear();
                }
            }
            UiAction::ClosePlayerModal => {
                room.selected_player_modal.open = false;
            }
            UiAction::ModalAddFriend(nick) => {
                net_q.push(NetCommand::InviteFriend(nick));
                room.selected_player_modal.open = false;
            }
            UiAction::ModalWhisper(nick) => {
                social.whisper_target = nick.clone();
                social.note_to_nick = nick;
                social.compose_note_open = true;
                room.selected_player_modal.open = false;
                lobby.active_page = LobbyPage::Social;
                social.active_tab = SocialTab::Notes;
            }
            UiAction::ModalInviteClan(pid) => {
                net_q.push(NetCommand::InviteToClan(pid));
                room.selected_player_modal.open = false;
            }
            UiAction::ModalTransferHost(slot) => {
                net_q.push(NetCommand::TransferHost { target_slot: slot });
                room.selected_player_modal.open = false;
            }
            UiAction::ModalKickSlot(slot) => {
                net_q.push(NetCommand::KickRoomSlot { target_slot: slot });
                room.selected_player_modal.open = false;
            }
            UiAction::ModalInspectSlot(slot) => {
                net_q.push(NetCommand::InspectRoomSlot { target_slot: slot });
            }
            UiAction::SetShopTab(t) => {
                shop.category_tab = t;
            }
            UiAction::SetShopSubFilter(f) => {
                shop.sub_filter = f;
            }
            UiAction::SetShopCurrency(c) => {
                shop.currency_filter = c;
            }
            UiAction::ToggleShopSort => {
                shop.sort_mode = match shop.sort_mode {
                    ShopSortMode::NameAsc => ShopSortMode::NameDesc,
                    ShopSortMode::NameDesc => ShopSortMode::PriceAsc,
                    ShopSortMode::PriceAsc => ShopSortMode::PriceDesc,
                    ShopSortMode::PriceDesc => ShopSortMode::Featured,
                    ShopSortMode::Featured => ShopSortMode::NameAsc,
                };
            }
            UiAction::ResetShopFilters => {
                shop.search_query.clear();
                shop.sub_filter = ItemFilter::All;
                shop.currency_filter = CurrencyFilter::All;
                shop.sort_mode = ShopSortMode::NameAsc;
            }
            UiAction::RefreshShopCatalog => {
                net_q.push(NetCommand::RequestShopCatalog);
            }
            UiAction::SelectShopGood(gid) => {
                shop.selected_good_id = Some(gid);
                if let Some(e) = shop.catalog_entries.iter().find(|x| x.good_id == gid) {
                    shop.buy_with_cash = e.price_cash > 0;
                }
            }
            UiAction::OpenShopBuyModal(open) => {
                shop.buy_modal_open = open;
            }
            UiAction::OpenShopGiftModal(open) => {
                shop.gift_modal_open = open;
            }
            UiAction::SetShopUseCash(cash) => {
                shop.buy_with_cash = cash;
            }
            UiAction::ConfirmShopBuy => {
                if let Some(gid) = shop.selected_good_id {
                    net_q.push(NetCommand::BuyShopGood {
                        good_id: gid,
                        use_cash: shop.buy_with_cash,
                    });
                }
            }
            UiAction::ConfirmShopGift => {
                if let Some(gid) = shop.selected_good_id {
                    net_q.push(NetCommand::GiftShopGood {
                        good_id: gid,
                        use_cash: shop.buy_with_cash,
                        target_nick: shop.gift_target_nick.clone(),
                        message: shop.gift_message.clone(),
                    });
                }
            }
            UiAction::SetInventoryTab(t) => {
                inventory.category_tab = t;
            }
            UiAction::SetInventoryFilter(f) => {
                inventory.sub_filter = f;
            }
            UiAction::ToggleInventorySort => {
                inventory.sort_az = !inventory.sort_az;
            }
            UiAction::ResetInventoryFilters => {
                inventory.search_query.clear();
                inventory.sub_filter = ItemFilter::All;
                inventory.sort_az = true;
            }
            UiAction::ToggleInventoryTeamPreview => {
                inventory.team_preview = if inventory.team_preview == 0 { 1 } else { 0 };
            }
            UiAction::SelectInventoryItem(oid) => {
                inventory.selected_object_id = Some(oid);
            }
            UiAction::EquipInventoryItem(oid, slot) => {
                net_q.push(NetCommand::EquipSingleItem {
                    object_id: oid,
                    slot,
                });
            }
            UiAction::EquipCharaSlot(cslot) => {
                net_q.push(NetCommand::EquipCharaSlot { chara_slot: cslot });
            }
            UiAction::DeleteInventoryItem(oid) => {
                net_q.push(NetCommand::DeleteInventoryItem { object_id: oid });
            }
            UiAction::OpenUseCouponModal(oid) => {
                if let Some(item) = inventory.owned_items.iter().find(|i| i.object_id == oid) {
                    if let Some(kind) = detect_coupon_kind(item.item_id) {
                        inventory.use_modal = Some(UseItemModalState {
                            object_id: item.object_id,
                            item_id: item.item_id,
                            title: crate::state::catalog_data::item_display_name(item.item_id),
                            kind,
                            text_input: String::new(),
                            color_index: 1,
                            fake_rank: (account.fake_rank.max(1) as u8).clamp(1, 55),
                            inspector_slot: 0,
                            clan_mark: ClanMarkParts::decode(account.clan_logo).unwrap_or_default(),
                            availability_msg: None,
                            feedback: None,
                            busy: false,
                        });
                    }
                }
            }
            UiAction::CloseUseCouponModal => {
                inventory.use_modal = None;
            }
            UiAction::SetUseCouponColor(idx) => {
                if let Some(m) = inventory.use_modal.as_mut() {
                    m.color_index = idx;
                }
            }
            UiAction::StepUseCouponFakeRank(d) => {
                if let Some(m) = inventory.use_modal.as_mut() {
                    m.fake_rank = (m.fake_rank as i16 + d as i16).clamp(0, 55) as u8;
                }
            }
            UiAction::StepUseCouponInspectorSlot(d) => {
                if let Some(m) = inventory.use_modal.as_mut() {
                    m.inspector_slot = (m.inspector_slot as i16 + d as i16).rem_euclid(16) as u8;
                }
            }
            UiAction::StepClanMarkBg(d) => {
                if let Some(m) = inventory.use_modal.as_mut() {
                    m.clan_mark.back_image =
                        (m.clan_mark.back_image as i16 + d as i16).clamp(1, 30) as u8;
                }
            }
            UiAction::StepClanMarkFg(d) => {
                if let Some(m) = inventory.use_modal.as_mut() {
                    m.clan_mark.shape_image =
                        (m.clan_mark.shape_image as i16 + d as i16).clamp(1, 30) as u8;
                }
            }
            UiAction::StepClanMarkBgColor(d) => {
                if let Some(m) = inventory.use_modal.as_mut() {
                    m.clan_mark.back_color =
                        (m.clan_mark.back_color as i16 + d as i16).clamp(1, 10) as u8;
                }
            }
            UiAction::StepClanMarkFgColor(d) => {
                if let Some(m) = inventory.use_modal.as_mut() {
                    m.clan_mark.shape_color =
                        (m.clan_mark.shape_color as i16 + d as i16).clamp(1, 10) as u8;
                }
            }
            UiAction::ConfirmUseCoupon => {
                if let Some(m) = inventory.use_modal.clone() {
                    match m.kind {
                        UseItemKind::ChangeNick
                        | UseItemKind::ChangeClanName
                        | UseItemKind::FakeNick => {
                            net_q.push(NetCommand::UseCouponItemStr {
                                object_id: m.object_id,
                                text: m.text_input,
                            });
                        }
                        UseItemKind::FakeRank => {
                            net_q.push(NetCommand::UseCouponItemArg {
                                object_id: m.object_id,
                                arg: m.fake_rank as u32,
                            });
                        }
                        UseItemKind::NickColor
                        | UseItemKind::MuzzleFlashColor
                        | UseItemKind::ClanNameColor => {
                            net_q.push(NetCommand::UseCouponItemArg {
                                object_id: m.object_id,
                                arg: m.color_index as u32,
                            });
                        }
                        UseItemKind::CrosshairColor | UseItemKind::NickBorderColor => {
                            net_q.push(NetCommand::UseCouponItemByte {
                                object_id: m.object_id,
                                value: m.color_index,
                            });
                        }
                        UseItemKind::ClanMarkPicker => {
                            net_q.push(NetCommand::UseCouponItemArg {
                                object_id: m.object_id,
                                arg: m.clan_mark.encode(),
                            });
                        }
                        UseItemKind::StatReset => {
                            net_q.push(NetCommand::UseCouponItemByte {
                                object_id: m.object_id,
                                value: 1,
                            });
                        }
                        UseItemKind::PbInspector => {
                            net_q.push(NetCommand::UsePbInspector {
                                object_id: m.object_id,
                                target_slot: m.inspector_slot,
                            });
                        }
                    }
                }
            }
            UiAction::SetClanTab(t) => {
                clan.active_tab = t;
                if t == ClanTab::ClanWar {
                    net_q.push(NetCommand::RefreshClanWarTeams);
                } else if t == ClanTab::Browser {
                    net_q.push(NetCommand::RefreshClanList);
                }
            }
            UiAction::RefreshClanList => {
                net_q.push(NetCommand::RefreshClanList);
            }
            UiAction::RefreshClanDetail => {
                net_q.push(NetCommand::RefreshClanDetail);
            }
            UiAction::OpenCreateClanModal(open) => {
                clan.create_modal_open = open;
            }
            UiAction::StepCreateClanMarkBg(d) => {
                clan.create_mark.back_image =
                    (clan.create_mark.back_image as i16 + d as i16).clamp(1, 30) as u8;
            }
            UiAction::StepCreateClanMarkFg(d) => {
                clan.create_mark.shape_image =
                    (clan.create_mark.shape_image as i16 + d as i16).clamp(1, 30) as u8;
            }
            UiAction::StepCreateClanMarkBgColor(d) => {
                clan.create_mark.back_color =
                    (clan.create_mark.back_color as i16 + d as i16).clamp(1, 10) as u8;
            }
            UiAction::StepCreateClanMarkFgColor(d) => {
                clan.create_mark.shape_color =
                    (clan.create_mark.shape_color as i16 + d as i16).clamp(1, 10) as u8;
            }
            UiAction::SubmitCreateClan => {
                net_q.push(NetCommand::CreateClan {
                    name: clan.create_name_draft.clone(),
                    intro: clan.create_intro_draft.clone(),
                    mark: clan.create_mark,
                });
            }
            UiAction::JoinClan(cid) => {
                net_q.push(NetCommand::JoinClan {
                    clan_id: cid,
                    note: clan.join_note_draft.clone(),
                });
            }
            UiAction::CancelClanJoin => {
                net_q.push(NetCommand::CancelClanJoin);
            }
            UiAction::LeaveClan => {
                net_q.push(NetCommand::LeaveClan);
            }
            UiAction::SendClanChat => {
                let t = clan.chat_draft.trim().to_string();
                if !t.is_empty() {
                    net_q.push(NetCommand::SendClanChat(t));
                    clan.chat_draft.clear();
                }
            }
            UiAction::UpdateClanNotice => {
                net_q.push(NetCommand::UpdateClanNotice(clan.notice_draft.clone()));
            }
            UiAction::UpdateClanIntro => {
                net_q.push(NetCommand::UpdateClanIntro(clan.intro_draft.clone()));
            }
            UiAction::AcceptClanApplicant(pid) => {
                net_q.push(NetCommand::AcceptClanApplicant(pid));
            }
            UiAction::DenyClanApplicant(pid) => {
                net_q.push(NetCommand::DenyClanApplicant(pid));
            }
            UiAction::PromoteClanStaff(pid) => {
                net_q.push(NetCommand::PromoteClanStaff(pid));
            }
            UiAction::DemoteClanRegular(pid) => {
                net_q.push(NetCommand::DemoteClanRegular(pid));
            }
            UiAction::TransferClanMaster(pid) => {
                net_q.push(NetCommand::TransferClanMaster(pid));
            }
            UiAction::DeportClanMember(pid) => {
                net_q.push(NetCommand::DeportClanMember(pid));
            }
            UiAction::CreateClanWarTeam(max_p) => {
                net_q.push(NetCommand::CreateClanWarTeam { max_players: max_p });
            }
            UiAction::JoinClanWarTeam(mid) => {
                net_q.push(NetCommand::JoinClanWarTeam(mid));
            }
            UiAction::LeaveClanWarTeam => {
                net_q.push(NetCommand::LeaveClanWarTeam);
            }
            UiAction::StartClanWarMatchmaking => {
                net_q.push(NetCommand::StartClanWarMatchmaking);
            }
            UiAction::CancelClanWarMatchmaking => {
                net_q.push(NetCommand::CancelClanWarMatchmaking);
            }
            UiAction::SetSocialTab(t) => {
                social.active_tab = t;
            }
            UiAction::ResetSocialSearch => {
                social.search_query.clear();
            }
            UiAction::SendFriendInvite => {
                net_q.push(NetCommand::InviteFriend(social.add_friend_nick.clone()));
            }
            UiAction::AcceptFriend(idx) => {
                net_q.push(NetCommand::AcceptFriend(idx));
            }
            UiAction::DeleteFriend(idx) => {
                net_q.push(NetCommand::DeleteFriend(idx));
            }
            UiAction::SetWhisperTarget(n) => {
                social.whisper_target = n;
            }
            UiAction::OpenComposeNoteModal(open) => {
                social.compose_note_open = open;
            }
            UiAction::ReplyToSender(sender) => {
                social.note_to_nick = sender;
                social.compose_note_open = true;
            }
            UiAction::SubmitNote => {
                net_q.push(NetCommand::SendNote {
                    to_nick: social.note_to_nick.clone(),
                    text: social.note_text.clone(),
                });
            }
            UiAction::ReadNote(nid) => {
                net_q.push(NetCommand::MarkNoteRead(nid));
            }
            UiAction::DeleteNote(nid) => {
                net_q.push(NetCommand::DeleteNote(nid));
            }
            UiAction::SetProfileTab(t) => {
                profile.active_tab = t;
            }
            UiAction::SelectMissionSlot(s) => {
                net_q.push(NetCommand::SelectMissionSlot(s));
            }
            UiAction::BuyMissionCardSet(sid) => {
                net_q.push(NetCommand::BuyMissionCardSet(sid));
            }
            UiAction::DeleteMissionCardSet(s) => {
                net_q.push(NetCommand::DeleteMissionCardSet(s));
            }
            UiAction::SelectTitle(tid) => {
                profile.selected_title_id = tid;
            }
            UiAction::SelectTitleSlot(s) => {
                profile.selected_title_slot = s.min(2);
            }
            UiAction::AcquireTitle(tid) => {
                net_q.push(NetCommand::AcquireTitle(tid));
            }
            UiAction::EquipTitle => {
                net_q.push(NetCommand::EquipTitle {
                    slot: profile.selected_title_slot,
                    title_id: profile.selected_title_id,
                });
            }
            UiAction::ReleaseTitle => {
                let s = profile.selected_title_slot.min(2) as usize;
                let tid = profile.equipped_titles[s];
                if tid > 0 {
                    net_q.push(NetCommand::ReleaseTitle {
                        slot: profile.selected_title_slot,
                        title_id: tid,
                    });
                }
            }
            UiAction::SetSettingsTab(t) => {
                settings.settings_tab = t;
                if t == crate::state::SettingsTab::Cache {
                    net_q.push(NetCommand::RefreshCacheStats);
                }
            }
            UiAction::SetGraphicsQuality(q) => {
                settings.quality = q;
            }
            UiAction::StepBrightness(d) => {
                settings.brightness = (settings.brightness + d).clamp(0.2, 1.0);
                crate::net::asset_resolver::apply_brightness_css(settings.brightness);
            }
            UiAction::StepMouseSens(d) => {
                settings.mouse_sensitivity = (settings.mouse_sensitivity + d).clamp(0.1, 3.0);
            }
            UiAction::StepGyroSens(d) => {
                settings.gyro_sensitivity = (settings.gyro_sensitivity + d).clamp(0.0, 3.0);
            }
            UiAction::StepMasterVolume(d) => {
                settings.master_volume = (settings.master_volume + d).clamp(0.0, 1.0);
            }
            UiAction::SaveGraphicsSettings => {
                net_q.push(NetCommand::SaveGraphicsSettings);
            }
            UiAction::RefreshCacheStats => {
                net_q.push(NetCommand::RefreshCacheStats);
            }
            UiAction::ArmOrConfirmClearCache => {
                if settings.cache_stats.confirm_clear_armed {
                    net_q.push(NetCommand::ClearAllCache);
                } else {
                    settings.cache_stats.confirm_clear_armed = true;
                }
            }
            UiAction::CancelClearCache => {
                settings.cache_stats.confirm_clear_armed = false;
            }
            UiAction::OpenHudEditor(open) => {
                settings.hud_editor_open = open;
                settings.hud_dragging = false;
                settings.hud_reset_armed = false;
            }
            UiAction::SelectHudElement(id) => {
                settings.hud_selected_id = id;
            }
            UiAction::StepSelectedHudScale(d) => {
                let id = settings.hud_selected_id.clone();
                let base = settings.mobile_hud_layout.scale;
                let entry = settings
                    .mobile_hud_layout
                    .scales
                    .entry(id)
                    .or_insert(base);
                *entry = (*entry + d).clamp(0.6, 1.6);
            }
            UiAction::StepSelectedHudAlpha(d) => {
                let id = settings.hud_selected_id.clone();
                let base = settings.mobile_hud_layout.opacity;
                let entry = settings
                    .mobile_hud_layout
                    .opacities
                    .entry(id)
                    .or_insert(base);
                *entry = (*entry + d).clamp(0.25, 1.0);
            }
            UiAction::NudgeSelectedHud(dx, dy) => {
                let id = settings.hud_selected_id.clone();
                let entry = settings
                    .mobile_hud_layout
                    .offsets
                    .entry(id)
                    .or_insert(crate::state::HudOffset { x: 0.0, y: 0.0 });
                entry.x = (entry.x + dx).clamp(-500.0, 500.0);
                entry.y = (entry.y + dy).clamp(-350.0, 350.0);
            }
            UiAction::ToggleHudEditorCollapse => {
                settings.hud_panel_collapsed = !settings.hud_panel_collapsed;
            }
            UiAction::ResetHudLayout => {
                if settings.hud_reset_armed {
                    settings.mobile_hud_layout = crate::state::MobileHudLayout::default();
                    settings.hud_reset_armed = false;
                } else {
                    settings.hud_reset_armed = true;
                }
            }
            UiAction::SaveHudLayout => {
                net_q.push(NetCommand::SaveMobileHudLayout);
            }
        }
    }
}

fn try_join_room(lobby: &mut LobbyState, net_q: &mut NetCommandQueue, room_id: i32) {
    let Some(r) = lobby.rooms.iter().find(|r| r.room_id == room_id).cloned() else {
        return;
    };
    if (r.flag & 4) != 0 {
        lobby.password_prompt_room_id = Some(room_id);
        lobby.room_password_draft.clear();
        return;
    }
    if r.players >= r.slots {
        lobby.toast = Some(ToastMessage {
            text: "Room sudah penuh.".to_string(),
            is_error: true,
            ttl_sec: 3.5,
        });
        return;
    }
    net_q.push(NetCommand::JoinRoom {
        room_id,
        password: String::new(),
        stealth: false,
    });
}
