use bevy::prelude::*;

use crate::state::AccountState;
use crate::ui::theme::{
    spawn_action_btn, spawn_badge, spawn_labeled_input, BtnStyle, FocusedField, TextFieldId,
    UiAction, ACCENT_CYAN, ACCENT_CYAN_SOFT, BG_CARD, BG_ROOT, BORDER_SUBTLE, SEM_GREEN,
    SEM_GREEN_SOFT, SEM_RED, SEM_RED_SOFT, TEXT_MUTED, TEXT_PRIMARY,
};

pub fn build_login_screen(
    root: &mut ChildBuilder<'_>,
    account: &AccountState,
    focused: Option<TextFieldId>,
) {
    root.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            padding: UiRect::all(Val::Px(24.0)),
            ..default()
        },
        BackgroundColor(BG_ROOT),
    ))
    .with_children(|wrap| {
        wrap.spawn((
            Node {
                width: Val::Percent(100.0),
                max_width: Val::Px(500.0),
                padding: UiRect::all(Val::Px(28.0)),
                border: UiRect::all(Val::Px(1.5)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(16.0),
                ..default()
            },
            BackgroundColor(BG_CARD),
            BorderColor(BORDER_SUBTLE),
            BorderRadius::all(Val::Px(14.0)),
        ))
        .with_children(|card| {
            // Header
            card.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                row_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    Text::new("POINT BLANK NEON"),
                    TextFont {
                        font_size: 30.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                spawn_badge(
                    hdr,
                    "Pure Rust · WebGL2 & Native",
                    ACCENT_CYAN_SOFT,
                    ACCENT_CYAN,
                    TEXT_PRIMARY,
                );
            });

            card.spawn((
                Text::new(if account.register_mode {
                    "Buat akun baru untuk masuk ke arena pertempuran."
                } else {
                    "Masuk dengan akun Anda untuk melanjutkan."
                }),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(TEXT_MUTED),
            ));

            // Mode switch tabs
            card.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|tabs| {
                spawn_action_btn(
                    tabs,
                    "Masuk",
                    UiAction::SetAuthMode(false),
                    if !account.register_mode {
                        BtnStyle::Primary
                    } else {
                        BtnStyle::Secondary
                    },
                    Some(120.0),
                );
                spawn_action_btn(
                    tabs,
                    "Daftar Akun",
                    UiAction::SetAuthMode(true),
                    if account.register_mode {
                        BtnStyle::Primary
                    } else {
                        BtnStyle::Secondary
                    },
                    Some(140.0),
                );
            });

            // Inputs with labels above
            spawn_labeled_input(
                card,
                "Username",
                TextFieldId::LoginUsername,
                &account.login_username,
                "Masukkan username akun",
                false,
                focused,
                Val::Percent(100.0),
            );
            spawn_labeled_input(
                card,
                "Kata Sandi",
                TextFieldId::LoginPassword,
                &account.login_password,
                "Masukkan kata sandi",
                true,
                focused,
                Val::Percent(100.0),
            );
            if account.register_mode {
                spawn_labeled_input(
                    card,
                    "Email (Opsional)",
                    TextFieldId::LoginEmail,
                    &account.login_email,
                    "nama@contoh.com",
                    false,
                    focused,
                    Val::Percent(100.0),
                );
            }

            // Remember username toggle + Device ID display
            card.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                row_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|opts| {
                spawn_action_btn(
                    opts,
                    if account.remember_username {
                        "[✓] Ingat Username"
                    } else {
                        "[ ] Ingat Username"
                    },
                    UiAction::ToggleRememberUsername,
                    BtnStyle::Ghost,
                    None,
                );
                opts.spawn((
                    Text::new(format!("ID Perangkat: {}", account.device_id)),
                    TextFont {
                        font_size: 14.0,
                        ..default()
                    },
                    TextColor(TEXT_MUTED),
                ));
            });

            if let Some(err) = &account.auth_error {
                card.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(SEM_RED_SOFT),
                    BorderColor(SEM_RED),
                    BorderRadius::all(Val::Px(8.0)),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(format!("Gagal: {err}")),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));
                });
            }

            if let Some(st) = &account.auth_status {
                card.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(SEM_GREEN_SOFT),
                    BorderColor(SEM_GREEN),
                    BorderRadius::all(Val::Px(8.0)),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(format!("Status: {st}")),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));
                });
            }

            // Primary action at right, Offline Practice secondary at left
            card.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(12.0),
                ..default()
            })
            .with_children(|actions| {
                spawn_action_btn(
                    actions,
                    "Latihan Offline",
                    UiAction::StartOfflinePractice,
                    BtnStyle::Secondary,
                    Some(150.0),
                );
                let primary_lbl = if account.auth_busy {
                    "Memproses..."
                } else if account.register_mode {
                    "Daftar & Masuk"
                } else {
                    "Masuk ke Server"
                };
                spawn_action_btn(
                    actions,
                    primary_lbl,
                    UiAction::SubmitAuth,
                    BtnStyle::Primary,
                    Some(180.0),
                );
            });
        });
    });

    let _ = FocusedField::default;
}
