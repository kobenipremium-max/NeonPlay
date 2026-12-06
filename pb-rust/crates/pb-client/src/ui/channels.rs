use bevy::prelude::*;

use crate::state::{AccountState, LobbyState};
use crate::ui::theme::{
    rank_badge_label, spawn_action_btn, spawn_badge, BtnStyle, ScrollContainer, UiAction,
    ACCENT_CYAN, ACCENT_CYAN_SOFT, BG_CARD, BG_ROOT, BG_SURFACE, BORDER_ACTIVE, BORDER_SUBTLE,
    SEM_AMBER, SEM_AMBER_SOFT, SEM_GREEN, SEM_GREEN_SOFT, SEM_RED, SEM_RED_SOFT, TEXT_MUTED,
    TEXT_PRIMARY,
};

pub fn build_channels_screen(
    root: &mut ChildBuilder<'_>,
    account: &AccountState,
    lobby: &LobbyState,
) {
    root.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(20.0)),
            row_gap: Val::Px(16.0),
            overflow: Overflow::scroll_y(),
            ..default()
        },
        ScrollContainer,
        BackgroundColor(BG_ROOT),
    ))
    .with_children(|col| {
        // Header bar
        col.spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(18.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                row_gap: Val::Px(10.0),
                ..default()
            },
            BackgroundColor(BG_SURFACE),
            BorderColor(BORDER_SUBTLE),
            BorderRadius::all(Val::Px(12.0)),
        ))
        .with_children(|hdr| {
            hdr.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                ..default()
            })
            .with_children(|title| {
                title.spawn((
                    Text::new("Pilih Server & Kanal"),
                    TextFont {
                        font_size: 28.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                let nick = if account.nickname.is_empty() {
                    account.username.as_str()
                } else {
                    account.nickname.as_str()
                };
                title.spawn((
                    Text::new(format!(
                        "Pemain: {nick} · {} · Point {} · Cash {}",
                        rank_badge_label(account.rank),
                        account.gold,
                        account.cash
                    )),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_MUTED),
                ));
            });

            hdr.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|acts| {
                if let Some(ms) = lobby.server_ping_ms {
                    spawn_badge(
                        acts,
                        format!("Latensi {ms} ms"),
                        SEM_GREEN_SOFT,
                        SEM_GREEN,
                        TEXT_PRIMARY,
                    );
                }
                spawn_action_btn(
                    acts,
                    "Segarkan",
                    UiAction::RefreshChannels,
                    BtnStyle::Secondary,
                    None,
                );
                spawn_action_btn(acts, "Keluar", UiAction::Logout, BtnStyle::Danger, None);
            });
        });

        if let Some(err) = &lobby.error_banner {
            col.spawn((
                Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(14.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(SEM_RED_SOFT),
                BorderColor(SEM_RED),
                BorderRadius::all(Val::Px(10.0)),
            ))
            .with_children(|b| {
                b.spawn((
                    Text::new(format!("Kendala Koneksi: {err}")),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
            });
        }

        // Two-column layout: Servers (left) + Channels (right)
        col.spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(16.0),
            row_gap: Val::Px(16.0),
            align_items: AlignItems::FlexStart,
            ..default()
        })
        .with_children(|grid| {
            // Server column
            grid.spawn((
                Node {
                    flex_grow: 1.0,
                    min_width: Val::Px(320.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    ..default()
                },
                BackgroundColor(BG_CARD),
                BorderColor(BORDER_SUBTLE),
                BorderRadius::all(Val::Px(12.0)),
            ))
            .with_children(|scol| {
                scol.spawn((
                    Text::new("Daftar Server"),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                if lobby.servers.is_empty() {
                    scol.spawn((
                        Text::new("Menunggu daftar server dari Auth Server..."),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(TEXT_MUTED),
                    ));
                }
                for (idx, srv) in lobby.servers.iter().enumerate() {
                    let selected = lobby.selected_server == Some(idx);
                    let online = srv.online;
                    let (type_label, type_bg, type_brd) = match srv.server_type {
                        2 => ("Mobile", SEM_AMBER_SOFT, SEM_AMBER),
                        3 | 4 => ("Cross-Play", SEM_GREEN_SOFT, SEM_GREEN),
                        _ => ("PC", ACCENT_CYAN_SOFT, ACCENT_CYAN),
                    };
                    scol.spawn((
                        Button,
                        UiAction::SelectServer(idx),
                        Node {
                            width: Val::Percent(100.0),
                            min_height: Val::Px(54.0),
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                            border: UiRect::all(Val::Px(if selected { 2.0 } else { 1.0 })),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(10.0),
                            ..default()
                        },
                        BackgroundColor(if selected {
                            ACCENT_CYAN_SOFT
                        } else {
                            BG_SURFACE
                        }),
                        BorderColor(if selected {
                            BORDER_ACTIVE
                        } else {
                            BORDER_SUBTLE
                        }),
                        BorderRadius::all(Val::Px(8.0)),
                    ))
                    .with_children(|row| {
                        row.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(2.0),
                            ..default()
                        })
                        .with_children(|l| {
                            let label = if srv.name.is_empty() {
                                format!("Server #{}", srv.index + 1)
                            } else {
                                srv.name.clone()
                            };
                            l.spawn((
                                Text::new(label),
                                TextFont {
                                    font_size: 16.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                            l.spawn((
                                Text::new(format!(
                                    "Pemain: {}/{}",
                                    srv.players, srv.max_players
                                )),
                                TextFont {
                                    font_size: 14.0,
                                    ..default()
                                },
                                TextColor(TEXT_MUTED),
                            ));
                        });
                        row.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|r| {
                            spawn_badge(r, type_label, type_bg, type_brd, TEXT_PRIMARY);
                            spawn_badge(
                                r,
                                if online { "Aktif" } else { "Offline" },
                                if online { SEM_GREEN_SOFT } else { SEM_RED_SOFT },
                                if online { SEM_GREEN } else { SEM_RED },
                                TEXT_PRIMARY,
                            );
                        });
                    });
                }
            });

            // Channel column
            grid.spawn((
                Node {
                    flex_grow: 2.0,
                    min_width: Val::Px(360.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    ..default()
                },
                BackgroundColor(BG_CARD),
                BorderColor(BORDER_SUBTLE),
                BorderRadius::all(Val::Px(12.0)),
            ))
            .with_children(|ccol| {
                ccol.spawn((
                    Text::new("Daftar Kanal (Pilih untuk Masuk Lobi)"),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                if lobby.channels.is_empty() {
                    ccol.spawn((
                        Text::new("Pilih salah satu Server di sebelah kiri untuk memuat daftar kanal."),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(TEXT_MUTED),
                    ));
                }
                for ch in &lobby.channels {
                    let full = ch.players >= lobby.max_per_channel && lobby.max_per_channel > 0;
                    let (mode_lbl, bg, brd) = match ch.channel_type {
                        4 => ("Klan", SEM_AMBER_SOFT, SEM_AMBER),
                        3 => ("Expert", ACCENT_CYAN_SOFT, ACCENT_CYAN),
                        2 => ("Pemula", SEM_GREEN_SOFT, SEM_GREEN),
                        _ => ("Publik / Cross-Play", SEM_GREEN_SOFT, SEM_GREEN),
                    };
                    ccol.spawn((
                        Button,
                        UiAction::SelectChannel(ch.index),
                        Node {
                            width: Val::Percent(100.0),
                            min_height: Val::Px(52.0),
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(10.0),
                            ..default()
                        },
                        BackgroundColor(BG_SURFACE),
                        BorderColor(BORDER_SUBTLE),
                        BorderRadius::all(Val::Px(8.0)),
                    ))
                    .with_children(|row| {
                        row.spawn((
                            Text::new(&ch.title),
                            TextFont {
                                font_size: 16.0,
                                ..default()
                            },
                            TextColor(TEXT_PRIMARY),
                        ));
                        row.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(10.0),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|r| {
                            r.spawn((
                                Text::new(format!("{}/{}", ch.players, lobby.max_per_channel)),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_MUTED),
                            ));
                            spawn_badge(r, mode_lbl, bg, brd, TEXT_PRIMARY);
                            if full {
                                spawn_badge(r, "Penuh", SEM_RED_SOFT, SEM_RED, TEXT_PRIMARY);
                            }
                        });
                    });
                }
            });
        });
    });
}
