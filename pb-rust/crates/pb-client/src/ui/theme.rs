use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::MouseWheel;
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::ui::FocusPolicy;

use crate::net::asset_resolver::format_id_num;
use crate::state::catalog_data::{nickname_color_hex, rank_name};
use crate::state::{
    AccountState, ClanTab, CurrencyFilter, GraphicsQuality, ItemFilter, ItemTab, LobbyPage,
    LobbyState, PrivateHubTab, ProfileTab, RankingSort, RoomFilter, RoomSortKey, SettingsTab,
    ShopTab, SocialTab, UseItemKind,
};

// High-contrast dark slate + single calm cyan accent (`#06B6D4`) per UI-RULES.md
pub const BG_ROOT: Color = Color::srgb(0.043, 0.067, 0.125); // #0B1120
pub const BG_SURFACE: Color = Color::srgba(0.067, 0.102, 0.180, 0.96); // #111A2E
pub const BG_CARD: Color = Color::srgba(0.086, 0.129, 0.220, 0.98); // #162138
pub const BG_CARD_ALT: Color = Color::srgba(0.102, 0.153, 0.255, 0.98);
pub const BG_INPUT: Color = Color::srgb(0.031, 0.051, 0.098);
pub const BG_BACKDROP: Color = Color::srgba(0.015, 0.025, 0.055, 0.84);

pub const BORDER_SUBTLE: Color = Color::srgba(0.18, 0.25, 0.36, 0.95);
pub const BORDER_ACTIVE: Color = Color::srgb(0.024, 0.714, 0.831); // #06B6D4

pub const ACCENT_CYAN: Color = Color::srgb(0.024, 0.714, 0.831); // #06B6D4
pub const ACCENT_CYAN_SOFT: Color = Color::srgba(0.024, 0.714, 0.831, 0.18);
pub const ACCENT_CYAN_TEXT: Color = Color::srgb(0.03, 0.07, 0.12);

pub const SEM_GREEN: Color = Color::srgb(0.133, 0.773, 0.369); // #22C55E
pub const SEM_GREEN_SOFT: Color = Color::srgba(0.133, 0.773, 0.369, 0.18);
pub const SEM_AMBER: Color = Color::srgb(0.961, 0.620, 0.043); // #F59E0B
pub const SEM_AMBER_SOFT: Color = Color::srgba(0.961, 0.620, 0.043, 0.18);
pub const SEM_RED: Color = Color::srgb(0.937, 0.267, 0.267); // #EF4444
pub const SEM_RED_SOFT: Color = Color::srgba(0.937, 0.267, 0.267, 0.18);
pub const SEM_NEUTRAL_SOFT: Color = Color::srgba(0.39, 0.46, 0.56, 0.20);

pub const TEXT_PRIMARY: Color = Color::srgb(0.973, 0.980, 0.988);
pub const TEXT_MUTED: Color = Color::srgb(0.67, 0.74, 0.83);

#[derive(Component)]
pub struct UiScreenRoot;

#[derive(Component)]
pub struct ScrollContainer;

#[derive(Component)]
pub struct UiTextValue {
    pub field: TextFieldId,
    pub masked: bool,
    pub placeholder: String,
}

#[derive(Resource, Default)]
pub struct UiDirty {
    pub dirty: bool,
    pub last_toast_text: Option<String>,
}

impl UiDirty {
    pub fn mark(&mut self) {
        self.dirty = true;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextFieldId {
    LoginUsername,
    LoginPassword,
    LoginEmail,
    LobbyRoomSearch,
    LobbyPlayerSearch,
    LobbyChatDraft,
    LobbyRoomPasswordDraft,
    CreateRoomTitle,
    CreateRoomPassword,
    PrivateRedeemCode,
    ReportTargetNick,
    ReportMapName,
    ReportDescription,
    ShopSearch,
    ShopGiftNick,
    ShopGiftMsg,
    InventorySearch,
    UseItemText,
    ClanBrowserSearch,
    ClanMemberSearch,
    ClanCreateName,
    ClanCreateIntro,
    ClanNoticeDraft,
    ClanIntroDraft,
    ClanChatDraft,
    ClanJoinNote,
    SocialSearch,
    SocialAddFriendNick,
    SocialNoteToNick,
    SocialNoteText,
    RoomSettingsTitle,
    RoomSettingsPassword,
    RoomChatDraft,
}

#[derive(Resource, Default)]
pub struct FocusedField {
    pub active: Option<TextFieldId>,
}

#[derive(Component, Clone, Debug)]
pub enum UiAction {
    FocusField(TextFieldId),

    // Login / Register
    SetAuthMode(bool),
    ToggleRememberUsername,
    SubmitAuth,
    ClearAuthError,

    // Channels
    SelectServer(usize),
    SelectChannel(u16),
    RefreshChannels,
    Logout,

    // Top Nav & Lobby
    NavPage(LobbyPage),
    OpenSettings(bool),
    OpenRanking(bool),
    OpenPrivateHub(bool),
    SetPrivateHubTab(PrivateHubTab),
    OpenCreateRoom(bool),
    SetRoomFilter(RoomFilter),
    SetRoomSort(RoomSortKey),
    ResetLobbyFilters,
    SelectLobbyRoom(i32),
    JoinSelectedRoom,
    JoinRoomId(i32),
    SubmitRoomPasswordJoin,
    CancelRoomPasswordModal,
    RefreshRooms,
    SetChatChannel(u8),
    SendLobbyChat,
    SetRankingSort(RankingSort),
    ClaimDailyBonus,
    ClaimFreeCoin,
    ClaimPlaytimeReward,
    BuyVipTier(u8),
    BuyVipItem(u32),
    BuyMedals(String),
    SubmitRedeemCode,
    SetReportCategory(String),
    SubmitReport,
    StartOfflinePractice,

    // Create Room draft controls
    CycleCreateMap(i32),
    CycleCreateMode(i32),
    CycleCreateMaxPlayers,
    ToggleCreateAiMode,
    StepCreateBotCount(i8),
    StepCreateBotDifficulty(i8),
    SubmitCreateRoom,

    // Ready Room
    LeaveRoom,
    ToggleReady(bool),
    SwapTeam(u8),
    ClickRoomSlot(u8),
    OpenRoomSettings(bool),
    CycleRoomMap(i32),
    CycleRoomMode(i32),
    CycleRoomTime(i32),
    CycleRoomKillLimit(i32),
    ToggleRoomWeaponFlag(u16),
    StepRoomBotCount(i8),
    StepRoomBotDiff(i8),
    ApplyRoomSettings,
    SendRoomChat,
    ClosePlayerModal,
    ModalAddFriend(String),
    ModalWhisper(String),
    ModalInviteClan(u64),
    ModalTransferHost(u8),
    ModalKickSlot(u8),
    ModalInspectSlot(u8),

    // Shop
    SetShopTab(ShopTab),
    SetShopSubFilter(ItemFilter),
    SetShopCurrency(CurrencyFilter),
    ToggleShopSort,
    ResetShopFilters,
    RefreshShopCatalog,
    SelectShopGood(u32),
    OpenShopBuyModal(bool),
    OpenShopGiftModal(bool),
    SetShopUseCash(bool),
    ConfirmShopBuy,
    ConfirmShopGift,

    // Inventory & 1052 Coupons
    SetInventoryTab(ItemTab),
    SetInventoryFilter(ItemFilter),
    ToggleInventorySort,
    ResetInventoryFilters,
    ToggleInventoryTeamPreview,
    SelectInventoryItem(u32),
    EquipInventoryItem(u32, u8),
    EquipCharaSlot(u8),
    DeleteInventoryItem(u32),
    OpenUseCouponModal(u32),
    CloseUseCouponModal,
    SetUseCouponColor(u8),
    StepUseCouponFakeRank(i8),
    StepUseCouponInspectorSlot(i8),
    StepClanMarkBg(i8),
    StepClanMarkFg(i8),
    StepClanMarkBgColor(i8),
    StepClanMarkFgColor(i8),
    ConfirmUseCoupon,

    // Clan
    SetClanTab(ClanTab),
    RefreshClanList,
    RefreshClanDetail,
    OpenCreateClanModal(bool),
    StepCreateClanMarkBg(i8),
    StepCreateClanMarkFg(i8),
    StepCreateClanMarkBgColor(i8),
    StepCreateClanMarkFgColor(i8),
    SubmitCreateClan,
    JoinClan(u32),
    CancelClanJoin,
    LeaveClan,
    SendClanChat,
    UpdateClanNotice,
    UpdateClanIntro,
    AcceptClanApplicant(u64),
    DenyClanApplicant(u64),
    PromoteClanStaff(u64),
    DemoteClanRegular(u64),
    TransferClanMaster(u64),
    DeportClanMember(u64),
    CreateClanWarTeam(u8),
    JoinClanWarTeam(u16),
    LeaveClanWarTeam,
    StartClanWarMatchmaking,
    CancelClanWarMatchmaking,

    // Social (Friends & Notes)
    SetSocialTab(SocialTab),
    ResetSocialSearch,
    SendFriendInvite,
    AcceptFriend(u8),
    DeleteFriend(u8),
    SetWhisperTarget(String),
    OpenComposeNoteModal(bool),
    ReplyToSender(String),
    SubmitNote,
    ReadNote(u32),
    DeleteNote(u32),

    // Profile, Missions & Titles
    SetProfileTab(ProfileTab),
    SelectMissionSlot(u8),
    BuyMissionCardSet(u8),
    DeleteMissionCardSet(u8),
    SelectTitle(u8),
    SelectTitleSlot(u8),
    AcquireTitle(u8),
    EquipTitle,
    ReleaseTitle,

    // Settings, Cache & HUD Editor
    SetSettingsTab(SettingsTab),
    SetGraphicsQuality(GraphicsQuality),
    StepBrightness(f32),
    StepMouseSens(f32),
    StepGyroSens(f32),
    StepMasterVolume(f32),
    SaveGraphicsSettings,
    RefreshCacheStats,
    ArmOrConfirmClearCache,
    CancelClearCache,
    OpenHudEditor(bool),
    SelectHudElement(String),
    StepSelectedHudScale(f32),
    StepSelectedHudAlpha(f32),
    NudgeSelectedHud(f32, f32),
    ToggleHudEditorCollapse,
    ResetHudLayout,
    SaveHudLayout,
}

pub fn text_color_from_hex(hex: &str) -> Color {
    let h = hex.trim_start_matches('#');
    if h.len() >= 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Color::srgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        }
    }
    TEXT_PRIMARY
}

#[derive(Clone, Copy)]
pub enum BtnStyle {
    Primary,
    Secondary,
    Danger,
    Success,
    Ghost,
}

pub fn spawn_action_btn<'a>(
    parent: &'a mut ChildBuilder<'_>,
    label: impl Into<String>,
    action: UiAction,
    style: BtnStyle,
    min_w: Option<f32>,
) -> Entity {
    let (bg, border, txt_col) = match style {
        BtnStyle::Primary => (ACCENT_CYAN, ACCENT_CYAN, ACCENT_CYAN_TEXT),
        BtnStyle::Secondary => (BG_CARD_ALT, BORDER_SUBTLE, TEXT_PRIMARY),
        BtnStyle::Danger => (SEM_RED_SOFT, SEM_RED, TEXT_PRIMARY),
        BtnStyle::Success => (SEM_GREEN_SOFT, SEM_GREEN, TEXT_PRIMARY),
        BtnStyle::Ghost => (Color::NONE, BORDER_SUBTLE, TEXT_MUTED),
    };
    parent
        .spawn((
            Button,
            action,
            Node {
                min_height: Val::Px(44.0),
                min_width: min_w.map(Val::Px).unwrap_or(Val::Auto),
                padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.5)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(bg),
            BorderColor(border),
            BorderRadius::all(Val::Px(8.0)),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label.into()),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(txt_col),
            ));
        })
        .id()
}

pub fn spawn_badge<'a>(
    parent: &'a mut ChildBuilder<'_>,
    label: impl Into<String>,
    bg: Color,
    border: Color,
    text_col: Color,
) {
    parent
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(bg),
            BorderColor(border),
            BorderRadius::all(Val::Px(999.0)),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label.into()),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(text_col),
            ));
        });
}

pub fn spawn_labeled_input(
    parent: &mut ChildBuilder<'_>,
    label: &str,
    field: TextFieldId,
    current_value: &str,
    placeholder: &str,
    masked: bool,
    focused: Option<TextFieldId>,
    width: Val,
) {
    let is_focused = focused == Some(field);
    let shown = if current_value.is_empty() {
        placeholder.to_string()
    } else if masked {
        "*".repeat(current_value.chars().count())
    } else {
        current_value.to_string()
    };
    let text_col = if current_value.is_empty() {
        TEXT_MUTED
    } else {
        TEXT_PRIMARY
    };
    parent
        .spawn(Node {
            width,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|col| {
            col.spawn((
                Text::new(label),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(TEXT_MUTED),
            ));
            col.spawn((
                Button,
                UiAction::FocusField(field),
                Node {
                    width: Val::Percent(100.0),
                    min_height: Val::Px(44.0),
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                    border: UiRect::all(Val::Px(if is_focused { 2.0 } else { 1.0 })),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                },
                BackgroundColor(BG_INPUT),
                BorderColor(if is_focused {
                    BORDER_ACTIVE
                } else {
                    BORDER_SUBTLE
                }),
                BorderRadius::all(Val::Px(8.0)),
            ))
            .with_children(|btn| {
                btn.spawn((
                    UiTextValue {
                        field,
                        masked,
                        placeholder: placeholder.to_string(),
                    },
                    Text::new(if is_focused && !current_value.is_empty() {
                        format!("{shown}|")
                    } else if is_focused {
                        "|".to_string()
                    } else {
                        shown
                    }),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(text_col),
                ));
            });
        });
}

pub fn spawn_top_nav(
    parent: &mut ChildBuilder<'_>,
    account: &AccountState,
    lobby: &LobbyState,
    active_page: LobbyPage,
    unread_notes: usize,
) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                border: UiRect::bottom(Val::Px(1.0)),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                row_gap: Val::Px(8.0),
                column_gap: Val::Px(12.0),
                ..default()
            },
            BackgroundColor(BG_SURFACE),
            BorderColor(BORDER_SUBTLE),
        ))
        .with_children(|bar| {
            // Left: Brand + Page Tabs
            bar.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|left| {
                left.spawn((
                    Text::new("POINT BLANK NEON"),
                    TextFont {
                        font_size: 18.0,
                        ..default()
                    },
                    TextColor(ACCENT_CYAN),
                ));

                let tabs = [
                    (LobbyPage::Main, "Lobi".to_string()),
                    (LobbyPage::Shop, "Toko".to_string()),
                    (LobbyPage::Inventory, "Inventaris".to_string()),
                    (LobbyPage::Clan, "Klan".to_string()),
                    (
                        LobbyPage::Social,
                        if unread_notes > 0 {
                            format!("Sosial ({unread_notes})")
                        } else {
                            "Sosial".to_string()
                        },
                    ),
                    (LobbyPage::Profile, "Profil & Misi".to_string()),
                ];
                for (page, title) in tabs {
                    let style = if page == active_page {
                        BtnStyle::Primary
                    } else {
                        BtnStyle::Secondary
                    };
                    spawn_action_btn(left, title, UiAction::NavPage(page), style, None);
                }
            });

            // Right: Player stats (no truncation!) + Ping + Private Hub + Settings
            bar.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(10.0),
                row_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|right| {
                let nick = if !account.fake_nick.is_empty() {
                    account.fake_nick.as_str()
                } else if !account.nickname.is_empty() {
                    account.nickname.as_str()
                } else {
                    account.username.as_str()
                };
                let effective_rank = if account.fake_rank > 0 {
                    account.fake_rank
                } else {
                    account.rank
                };
                let nick_col = text_color_from_hex(nickname_color_hex(account.nick_color));
                right
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexEnd,
                        ..default()
                    })
                    .with_children(|info| {
                        info.spawn((
                            Text::new(format!("{nick} · {}", rank_name(effective_rank))),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(nick_col),
                        ));
                        info.spawn((
                            Text::new(format!(
                                "Point: {}   |   Cash: {}",
                                format_id_num(account.gold),
                                format_id_num(account.cash)
                            )),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(TEXT_MUTED),
                        ));
                    });

                if account.vip_tier > 0 {
                    spawn_badge(
                        right,
                        format!("VIP {}", account.vip_tier),
                        SEM_AMBER_SOFT,
                        SEM_AMBER,
                        TEXT_PRIMARY,
                    );
                }
                if let Some(ms) = lobby.server_ping_ms {
                    let (bg, brd) = if ms <= 60 {
                        (SEM_GREEN_SOFT, SEM_GREEN)
                    } else if ms <= 120 {
                        (SEM_AMBER_SOFT, SEM_AMBER)
                    } else {
                        (SEM_RED_SOFT, SEM_RED)
                    };
                    spawn_badge(right, format!("Ping {ms} ms"), bg, brd, TEXT_PRIMARY);
                }

                spawn_action_btn(
                    right,
                    "Bonus & VIP",
                    UiAction::OpenPrivateHub(true),
                    BtnStyle::Secondary,
                    None,
                );
                spawn_action_btn(
                    right,
                    "Pengaturan",
                    UiAction::OpenSettings(true),
                    BtnStyle::Secondary,
                    None,
                );
            });
        });

    if let Some(toast) = &lobby.toast {
        let (bg, brd) = if toast.is_error {
            (SEM_RED_SOFT, SEM_RED)
        } else {
            (SEM_GREEN_SOFT, SEM_GREEN)
        };
        parent
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                    border: UiRect::bottom(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(bg),
                BorderColor(brd),
            ))
            .with_children(|t| {
                t.spawn((
                    Text::new(format!(
                        "{}: {}",
                        if toast.is_error { "Perhatian" } else { "Sukses" },
                        toast.text
                    )),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
            });
    }
}

pub fn spawn_modal_backdrop<'a>(
    parent: &'a mut ChildBuilder<'_>,
    max_width_px: f32,
    content_fn: impl FnOnce(&mut ChildBuilder<'_>),
) {
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(20.0)),
                ..default()
            },
            BackgroundColor(BG_BACKDROP),
            FocusPolicy::Block,
        ))
        .with_children(|backdrop| {
            backdrop
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        max_width: Val::Px(max_width_px),
                        max_height: Val::Percent(92.0),
                        padding: UiRect::all(Val::Px(22.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(14.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    ScrollContainer,
                    BackgroundColor(BG_SURFACE),
                    BorderColor(BORDER_ACTIVE),
                    BorderRadius::all(Val::Px(12.0)),
                ))
                .with_children(content_fn);
        });
}

fn read_field_value<'a>(
    field: TextFieldId,
    account: &'a AccountState,
    lobby: &'a LobbyState,
    room: &'a crate::state::RoomState,
    shop: &'a crate::state::ShopState,
    inventory: &'a crate::state::InventoryState,
    clan: &'a crate::state::ClanState,
    social: &'a crate::state::SocialState,
) -> String {
    match field {
        TextFieldId::LoginUsername => account.login_username.clone(),
        TextFieldId::LoginPassword => account.login_password.clone(),
        TextFieldId::LoginEmail => account.login_email.clone(),
        TextFieldId::LobbyRoomSearch => lobby.room_search.clone(),
        TextFieldId::LobbyPlayerSearch => lobby.player_search.clone(),
        TextFieldId::LobbyChatDraft => lobby.chat_draft.clone(),
        TextFieldId::LobbyRoomPasswordDraft => lobby.room_password_draft.clone(),
        TextFieldId::CreateRoomTitle => lobby.create_room_draft.name.clone(),
        TextFieldId::CreateRoomPassword => lobby.create_room_draft.password.clone(),
        TextFieldId::PrivateRedeemCode => lobby.redeem_code_draft.clone(),
        TextFieldId::ReportTargetNick => lobby.report_target_nick.clone(),
        TextFieldId::ReportMapName => lobby.report_map_name.clone(),
        TextFieldId::ReportDescription => lobby.report_description.clone(),
        TextFieldId::ShopSearch => shop.search_query.clone(),
        TextFieldId::ShopGiftNick => shop.gift_target_nick.clone(),
        TextFieldId::ShopGiftMsg => shop.gift_message.clone(),
        TextFieldId::InventorySearch => inventory.search_query.clone(),
        TextFieldId::UseItemText => inventory
            .use_modal
            .as_ref()
            .map(|m| m.text_input.clone())
            .unwrap_or_default(),
        TextFieldId::ClanBrowserSearch => clan.browser_search.clone(),
        TextFieldId::ClanMemberSearch => clan.member_search.clone(),
        TextFieldId::ClanCreateName => clan.create_name_draft.clone(),
        TextFieldId::ClanCreateIntro => clan.create_intro_draft.clone(),
        TextFieldId::ClanNoticeDraft => clan.notice_draft.clone(),
        TextFieldId::ClanIntroDraft => clan.intro_draft.clone(),
        TextFieldId::ClanChatDraft => clan.chat_draft.clone(),
        TextFieldId::ClanJoinNote => clan.join_note_draft.clone(),
        TextFieldId::SocialSearch => social.search_query.clone(),
        TextFieldId::SocialAddFriendNick => social.add_friend_nick.clone(),
        TextFieldId::SocialNoteToNick => social.note_to_nick.clone(),
        TextFieldId::SocialNoteText => social.note_text.clone(),
        TextFieldId::RoomSettingsTitle => room.title.clone(),
        TextFieldId::RoomSettingsPassword => room.password.clone(),
        TextFieldId::RoomChatDraft => room.chat_draft.clone(),
    }
}

fn mutate_field_value(
    field: TextFieldId,
    f: impl FnOnce(&mut String),
    account: &mut AccountState,
    lobby: &mut LobbyState,
    room: &mut crate::state::RoomState,
    shop: &mut crate::state::ShopState,
    inventory: &mut crate::state::InventoryState,
    clan: &mut crate::state::ClanState,
    social: &mut crate::state::SocialState,
) {
    match field {
        TextFieldId::LoginUsername => f(&mut account.login_username),
        TextFieldId::LoginPassword => f(&mut account.login_password),
        TextFieldId::LoginEmail => f(&mut account.login_email),
        TextFieldId::LobbyRoomSearch => f(&mut lobby.room_search),
        TextFieldId::LobbyPlayerSearch => f(&mut lobby.player_search),
        TextFieldId::LobbyChatDraft => f(&mut lobby.chat_draft),
        TextFieldId::LobbyRoomPasswordDraft => f(&mut lobby.room_password_draft),
        TextFieldId::CreateRoomTitle => f(&mut lobby.create_room_draft.name),
        TextFieldId::CreateRoomPassword => f(&mut lobby.create_room_draft.password),
        TextFieldId::PrivateRedeemCode => f(&mut lobby.redeem_code_draft),
        TextFieldId::ReportTargetNick => f(&mut lobby.report_target_nick),
        TextFieldId::ReportMapName => f(&mut lobby.report_map_name),
        TextFieldId::ReportDescription => f(&mut lobby.report_description),
        TextFieldId::ShopSearch => f(&mut shop.search_query),
        TextFieldId::ShopGiftNick => f(&mut shop.gift_target_nick),
        TextFieldId::ShopGiftMsg => f(&mut shop.gift_message),
        TextFieldId::InventorySearch => f(&mut inventory.search_query),
        TextFieldId::UseItemText => {
            if let Some(m) = inventory.use_modal.as_mut() {
                f(&mut m.text_input);
            }
        }
        TextFieldId::ClanBrowserSearch => f(&mut clan.browser_search),
        TextFieldId::ClanMemberSearch => f(&mut clan.member_search),
        TextFieldId::ClanCreateName => f(&mut clan.create_name_draft),
        TextFieldId::ClanCreateIntro => f(&mut clan.create_intro_draft),
        TextFieldId::ClanNoticeDraft => f(&mut clan.notice_draft),
        TextFieldId::ClanIntroDraft => f(&mut clan.intro_draft),
        TextFieldId::ClanChatDraft => f(&mut clan.chat_draft),
        TextFieldId::ClanJoinNote => f(&mut clan.join_note_draft),
        TextFieldId::SocialSearch => f(&mut social.search_query),
        TextFieldId::SocialAddFriendNick => f(&mut social.add_friend_nick),
        TextFieldId::SocialNoteToNick => f(&mut social.note_to_nick),
        TextFieldId::SocialNoteText => f(&mut social.note_text),
        TextFieldId::RoomSettingsTitle => f(&mut room.title),
        TextFieldId::RoomSettingsPassword => f(&mut room.password),
        TextFieldId::RoomChatDraft => f(&mut room.chat_draft),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn handle_keyboard_text_input(
    mut keys: EventReader<KeyboardInput>,
    mut focused: ResMut<FocusedField>,
    mut account: ResMut<AccountState>,
    mut lobby: ResMut<LobbyState>,
    mut room: ResMut<crate::state::RoomState>,
    mut shop: ResMut<crate::state::ShopState>,
    mut inventory: ResMut<crate::state::InventoryState>,
    mut clan: ResMut<crate::state::ClanState>,
    mut social: ResMut<crate::state::SocialState>,
    mut dirty: ResMut<UiDirty>,
    mut net_q: ResMut<crate::net::NetCommandQueue>,
    mut text_q: Query<(&UiTextValue, &mut Text, &mut TextColor)>,
) {
    let Some(field) = focused.active else {
        keys.clear();
        return;
    };

    let mut changed = false;
    let mut submit = false;
    let mut blur = false;

    for ev in keys.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match &ev.logical_key {
            Key::Backspace => {
                mutate_field_value(
                    field,
                    |s| {
                        s.pop();
                    },
                    &mut account,
                    &mut lobby,
                    &mut room,
                    &mut shop,
                    &mut inventory,
                    &mut clan,
                    &mut social,
                );
                changed = true;
            }
            Key::Space => {
                mutate_field_value(
                    field,
                    |s| s.push(' '),
                    &mut account,
                    &mut lobby,
                    &mut room,
                    &mut shop,
                    &mut inventory,
                    &mut clan,
                    &mut social,
                );
                changed = true;
            }
            Key::Enter => {
                submit = true;
            }
            Key::Escape => {
                blur = true;
            }
            Key::Character(txt) => {
                let clean: String = txt.chars().filter(|c| !c.is_control()).collect();
                if !clean.is_empty() {
                    mutate_field_value(
                        field,
                        |s| {
                            if s.chars().count() < 120 {
                                s.push_str(&clean);
                            }
                        },
                        &mut account,
                        &mut lobby,
                        &mut room,
                        &mut shop,
                        &mut inventory,
                        &mut clan,
                        &mut social,
                    );
                    changed = true;
                }
            }
            _ => {}
        }
    }

    if blur {
        focused.active = None;
        dirty.mark();
        return;
    }

    if submit {
        match field {
            TextFieldId::LoginUsername | TextFieldId::LoginPassword | TextFieldId::LoginEmail => {
                if account.register_mode {
                    net_q.push(crate::net::NetCommand::Register {
                        username: account.login_username.clone(),
                        password: account.login_password.clone(),
                        email: account.login_email.clone(),
                    });
                } else {
                    net_q.push(crate::net::NetCommand::Login {
                        username: account.login_username.clone(),
                        password: account.login_password.clone(),
                    });
                }
            }
            TextFieldId::LobbyChatDraft => {
                let text = lobby.chat_draft.trim().to_string();
                if !text.is_empty() {
                    let ch = match lobby.chat_tab {
                        crate::state::ChatChannel::All | crate::state::ChatChannel::System => 1,
                        crate::state::ChatChannel::Team => 5,
                        crate::state::ChatChannel::Clan => 7,
                        crate::state::ChatChannel::Whisper => 1,
                    };
                    net_q.push(crate::net::NetCommand::SendLobbyChat {
                        channel_type: ch,
                        text,
                    });
                    lobby.chat_draft.clear();
                }
            }
            TextFieldId::RoomChatDraft => {
                let text = room.chat_draft.trim().to_string();
                if !text.is_empty() {
                    net_q.push(crate::net::NetCommand::SendLobbyChat {
                        channel_type: 1,
                        text,
                    });
                    room.chat_draft.clear();
                }
            }
            TextFieldId::ClanChatDraft => {
                let text = clan.chat_draft.trim().to_string();
                if !text.is_empty() {
                    net_q.push(crate::net::NetCommand::SendClanChat(text));
                    clan.chat_draft.clear();
                }
            }
            TextFieldId::LobbyRoomPasswordDraft => {
                if let Some(rid) = lobby.password_prompt_room_id {
                    net_q.push(crate::net::NetCommand::JoinRoom {
                        room_id: rid,
                        password: lobby.room_password_draft.clone(),
                        stealth: false,
                    });
                }
            }
            TextFieldId::PrivateRedeemCode => {
                let code = lobby.redeem_code_draft.trim().to_string();
                if !code.is_empty() {
                    net_q.push(crate::net::NetCommand::RedeemCode(code));
                }
            }
            _ => {}
        }
        dirty.mark();
        return;
    }

    if changed {
        // Search fields filter lists dynamically so rebuild cleanly; text-entry fields update in-place!
        let is_search_filter = matches!(
            field,
            TextFieldId::LobbyRoomSearch
                | TextFieldId::LobbyPlayerSearch
                | TextFieldId::ShopSearch
                | TextFieldId::InventorySearch
                | TextFieldId::ClanBrowserSearch
                | TextFieldId::ClanMemberSearch
                | TextFieldId::SocialSearch
                | TextFieldId::UseItemText
        );
        if is_search_filter {
            dirty.mark();
            return;
        }
        let val = read_field_value(
            field, &account, &lobby, &room, &shop, &inventory, &clan, &social,
        );
        for (tv, mut text, mut color) in &mut text_q {
            if tv.field == field {
                if val.is_empty() {
                    text.0 = "|".to_string();
                    color.0 = TEXT_MUTED;
                } else if tv.masked {
                    text.0 = format!("{}|", "*".repeat(val.chars().count()));
                    color.0 = TEXT_PRIMARY;
                } else {
                    text.0 = format!("{val}|");
                    color.0 = TEXT_PRIMARY;
                }
            }
        }
    }
}

pub fn handle_scroll_wheel(
    mut wheel: EventReader<MouseWheel>,
    mut scroll_q: Query<(&Interaction, &mut ScrollPosition), With<ScrollContainer>>,
) {
    let mut delta_y = 0.0;
    for ev in wheel.read() {
        delta_y += match ev.unit {
            bevy::input::mouse::MouseScrollUnit::Line => ev.y * 34.0,
            bevy::input::mouse::MouseScrollUnit::Pixel => ev.y,
        };
    }
    if delta_y.abs() < 0.01 {
        return;
    }
    for (interaction, mut pos) in &mut scroll_q {
        if *interaction == Interaction::Hovered {
            pos.offset_y = (pos.offset_y - delta_y).max(0.0);
        }
    }
}

pub fn rank_badge_label(rank: u32) -> String {
    format!("Lv.{rank:02} {}", rank_name(rank))
}

pub fn coupon_effect_summary(kind: UseItemKind) -> &'static str {
    match kind {
        UseItemKind::ChangeNick => "Mengubah nickname akun secara permanen di server.",
        UseItemKind::ChangeClanName => "Mengganti nama klan aktif (khusus Ketua Klan).",
        UseItemKind::FakeNick => "Menampilkan nickname samaran saat di lobi dan pertandingan.",
        UseItemKind::FakeRank => "Menampilkan pangkat samaran untuk menyamarkan level asli.",
        UseItemKind::NickColor => "Mengubah warna tampilan nickname Anda di lobi & room.",
        UseItemKind::CrosshairColor => "Mengganti warna crosshair saat bertanding.",
        UseItemKind::NickBorderColor => "Menambahkan garis tepi berwarna pada nickname.",
        UseItemKind::MuzzleFlashColor => "Mengubah warna efek kilatan tembakan senjata.",
        UseItemKind::ClanNameColor => "Mengubah warna nama klan Anda.",
        UseItemKind::ClanMarkPicker => "Mengatur lambang 2-lapisan & warna klan kustom.",
        UseItemKind::StatReset => "Mengatur ulang statistik Kill/Death & Win/Loss akun.",
        UseItemKind::PbInspector => "Mengintip perlengkapan lengkap pemain pada slot room.",
    }
}
