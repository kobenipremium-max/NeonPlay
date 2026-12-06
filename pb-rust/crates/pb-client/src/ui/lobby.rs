use bevy::prelude::*;

use crate::net::asset_resolver::format_id_num;
use crate::state::catalog_data::{
    map_name_by_id, nick_border_css, nickname_color_hex, rank_name, room_mode_by_parts,
    AVAILABLE_MAPS, ROOM_MODES,
};
use crate::state::{
    AccountState, ChatChannel, LobbyPage, LobbyState, PrivateHubTab, RankingSort, RoomFilter,
    RoomSortKey, RoomSummary,
};
use crate::ui::theme::{
    spawn_action_btn, spawn_badge, spawn_labeled_input, spawn_modal_backdrop, spawn_top_nav,
    text_color_from_hex, BtnStyle, ScrollContainer, TextFieldId, UiAction, ACCENT_CYAN,
    ACCENT_CYAN_SOFT, BG_CARD, BG_CARD_ALT, BG_ROOT, BG_SURFACE, BORDER_ACTIVE, BORDER_SUBTLE,
    SEM_AMBER, SEM_AMBER_SOFT, SEM_GREEN, SEM_GREEN_SOFT, SEM_NEUTRAL_SOFT, TEXT_MUTED,
    TEXT_PRIMARY,
};

pub fn build_lobby_main_view(
    root: &mut ChildBuilder<'_>,
    account: &AccountState,
    lobby: &LobbyState,
    unread_notes: usize,
    focused: Option<TextFieldId>,
) {
    root.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        BackgroundColor(BG_ROOT),
    ))
    .with_children(|page| {
        spawn_top_nav(page, account, lobby, LobbyPage::Main, unread_notes);

        // Main content area
        page.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            padding: UiRect::all(Val::Px(16.0)),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(16.0),
            row_gap: Val::Px(16.0),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|body| {
            // Left column: Room Filters + Room Table + Action Footer
            body.spawn((
                Node {
                    flex_grow: 2.0,
                    min_width: Val::Px(540.0),
                    height: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(12.0),
                    ..default()
                },
                BackgroundColor(BG_CARD),
                BorderColor(BORDER_SUBTLE),
                BorderRadius::all(Val::Px(12.0)),
            ))
            .with_children(|left| {
                // Header row
                left.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    flex_wrap: FlexWrap::Wrap,
                    row_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("Daftar Room Pertempuran"),
                        TextFont {
                            font_size: 28.0,
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(8.0),
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    })
                    .with_children(|btns| {
                        spawn_action_btn(
                            btns,
                            "Peringkat",
                            UiAction::OpenRanking(true),
                            BtnStyle::Secondary,
                            None,
                        );
                        spawn_action_btn(
                            btns,
                            "Segarkan",
                            UiAction::RefreshRooms,
                            BtnStyle::Secondary,
                            None,
                        );
                        spawn_action_btn(
                            btns,
                            "Buat Room",
                            UiAction::OpenCreateRoom(true),
                            BtnStyle::Primary,
                            Some(130.0),
                        );
                    });
                });

                // Search + Mode Filter + Sort + Reset grouped cleanly BEFORE table
                left.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        align_items: AlignItems::FlexEnd,
                        column_gap: Val::Px(10.0),
                        row_gap: Val::Px(10.0),
                        ..default()
                    },
                    BackgroundColor(BG_SURFACE),
                    BorderColor(BORDER_SUBTLE),
                    BorderRadius::all(Val::Px(10.0)),
                ))
                .with_children(|bar| {
                    spawn_labeled_input(
                        bar,
                        "Cari Room / Map / Host",
                        TextFieldId::LobbyRoomSearch,
                        &lobby.room_search,
                        "Ketik judul room atau map...",
                        false,
                        focused,
                        Val::Px(240.0),
                    );

                    for (flt, lbl) in [
                        (RoomFilter::All, "Semua"),
                        (RoomFilter::Open, "Siap Masuk"),
                        (RoomFilter::TeamDeathmatch, "Deathmatch"),
                        (RoomFilter::BombMission, "Bom"),
                        (RoomFilter::AiBot, "Mode Bot"),
                    ] {
                        spawn_action_btn(
                            bar,
                            lbl,
                            UiAction::SetRoomFilter(flt),
                            if lobby.room_filter == flt {
                                BtnStyle::Primary
                            } else {
                                BtnStyle::Secondary
                            },
                            None,
                        );
                    }

                    spawn_action_btn(
                        bar,
                        if lobby.room_sort_key == RoomSortKey::Title {
                            if lobby.room_sort_desc {
                                "Urut: Z-A"
                            } else {
                                "Urut: A-Z"
                            }
                        } else {
                            "Urut: A-Z"
                        },
                        UiAction::SetRoomSort(RoomSortKey::Title),
                        if lobby.room_sort_key == RoomSortKey::Title {
                            BtnStyle::Primary
                        } else {
                            BtnStyle::Secondary
                        },
                        None,
                    );
                    spawn_action_btn(
                        bar,
                        "Reset Filter",
                        UiAction::ResetLobbyFilters,
                        BtnStyle::Ghost,
                        None,
                    );
                });

                let filtered = filtered_sorted_rooms(lobby);

                // Count bar (left) + selected join button (right)
                left.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|meta| {
                    meta.spawn((
                        Text::new(format!(
                            "Menampilkan {} dari {} room aktif",
                            filtered.len(),
                            lobby.rooms.len()
                        )),
                        TextFont {
                            font_size: 14.0,
                            ..default()
                        },
                        TextColor(TEXT_MUTED),
                    ));
                    if lobby.selected_room_id.is_some() {
                        spawn_action_btn(
                            meta,
                            "Masuk Room Terpilih",
                            UiAction::JoinSelectedRoom,
                            BtnStyle::Primary,
                            Some(180.0),
                        );
                    }
                });

                // Scrollable room list table
                left.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    ScrollContainer,
                ))
                .with_children(|list| {
                    if filtered.is_empty() {
                        list.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::all(Val::Px(24.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(10.0),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(BG_SURFACE),
                            BorderColor(BORDER_SUBTLE),
                            BorderRadius::all(Val::Px(10.0)),
                        ))
                        .with_children(|empty| {
                            empty.spawn((
                                Text::new("Belum ada room yang cocok dengan filter Anda."),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_MUTED),
                            ));
                            spawn_action_btn(
                                empty,
                                "Buat Room Baru",
                                UiAction::OpenCreateRoom(true),
                                BtnStyle::Primary,
                                None,
                            );
                        });
                    }

                    for (idx, r) in filtered.iter().enumerate() {
                        let is_sel = lobby.selected_room_id == Some(r.room_id);
                        let row_bg = if is_sel {
                            ACCENT_CYAN_SOFT
                        } else if idx % 2 == 0 {
                            BG_SURFACE
                        } else {
                            BG_CARD_ALT
                        };
                        let mode_name = room_mode_by_parts(r.rule, r.stage, r.room_type).label;
                        let map_name = map_name_by_id(r.map_id);
                        let playing = r.state >= 2;
                        let locked = (r.flag & 4) != 0;

                        list.spawn((
                            Button,
                            UiAction::SelectLobbyRoom(r.room_id),
                            Node {
                                width: Val::Percent(100.0),
                                min_height: Val::Px(56.0),
                                padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                                border: UiRect::all(Val::Px(if is_sel { 2.0 } else { 1.0 })),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                flex_wrap: FlexWrap::Wrap,
                                row_gap: Val::Px(6.0),
                                column_gap: Val::Px(12.0),
                                ..default()
                            },
                            BackgroundColor(row_bg),
                            BorderColor(if is_sel { BORDER_ACTIVE } else { BORDER_SUBTLE }),
                            BorderRadius::all(Val::Px(8.0)),
                        ))
                        .with_children(|row| {
                            row.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(3.0),
                                ..default()
                            })
                            .with_children(|info| {
                                let title = if r.name.trim().is_empty() {
                                    format!("Room #{:03}", r.room_id + 1)
                                } else {
                                    r.name.clone()
                                };
                                info.spawn((
                                    Text::new(format!("#{:03}  {}", r.room_id + 1, title)),
                                    TextFont {
                                        font_size: 16.0,
                                        ..default()
                                    },
                                    TextColor(TEXT_PRIMARY),
                                ));
                                info.spawn((
                                    Text::new(format!(
                                        "Map: {map_name}   |   Mode: {mode_name}   |   Host: {}",
                                        if r.leader_name.is_empty() {
                                            "-"
                                        } else {
                                            r.leader_name.as_str()
                                        }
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
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(10.0),
                                ..default()
                            })
                            .with_children(|right| {
                                if locked {
                                    spawn_badge(
                                        right,
                                        "Terkunci",
                                        SEM_AMBER_SOFT,
                                        SEM_AMBER,
                                        TEXT_PRIMARY,
                                    );
                                }
                                spawn_badge(
                                    right,
                                    if playing { "Bermain" } else { "Menunggu" },
                                    if playing {
                                        SEM_AMBER_SOFT
                                    } else {
                                        SEM_GREEN_SOFT
                                    },
                                    if playing { SEM_AMBER } else { SEM_GREEN },
                                    TEXT_PRIMARY,
                                );
                                right.spawn((
                                    Text::new(format!("{}/{}", r.players, r.slots)),
                                    TextFont {
                                        font_size: 15.0,
                                        ..default()
                                    },
                                    TextColor(TEXT_PRIMARY),
                                ));
                                spawn_action_btn(
                                    right,
                                    "Gabung",
                                    UiAction::JoinRoomId(r.room_id),
                                    BtnStyle::Primary,
                                    Some(96.0),
                                );
                            });
                        });
                    }
                });
            });

            // Right column: Waiting Players + Live Matches + Lobby Chat
            body.spawn(Node {
                flex_grow: 1.0,
                min_width: Val::Px(340.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(14.0),
                ..default()
            })
            .with_children(|right| {
                // Waiting Players card
                right
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            max_height: Val::Percent(45.0),
                            padding: UiRect::all(Val::Px(14.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(8.0),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        ScrollContainer,
                        BackgroundColor(BG_CARD),
                        BorderColor(BORDER_SUBTLE),
                        BorderRadius::all(Val::Px(12.0)),
                    ))
                    .with_children(|pbox| {
                        pbox.spawn((
                            Text::new(format!("Pemain di Lobi ({})", lobby.waiting_players.len())),
                            TextFont {
                                font_size: 18.0,
                                ..default()
                            },
                            TextColor(TEXT_PRIMARY),
                        ));
                        spawn_labeled_input(
                            pbox,
                            "Cari Pemain",
                            TextFieldId::LobbyPlayerSearch,
                            &lobby.player_search,
                            "Nama pemain atau klan...",
                            false,
                            focused,
                            Val::Percent(100.0),
                        );
                        let q = lobby.player_search.trim().to_lowercase();
                        let mut players: Vec<_> = lobby
                            .waiting_players
                            .iter()
                            .filter(|p| {
                                q.is_empty()
                                    || p.nickname.to_lowercase().contains(&q)
                                    || p.clan_name.to_lowercase().contains(&q)
                            })
                            .collect();
                        players.sort_by(|a, b| {
                            a.nickname
                                .to_lowercase()
                                .cmp(&b.nickname.to_lowercase())
                        });
                        for p in players {
                            let col = text_color_from_hex(nickname_color_hex(p.nick_color));
                            pbox.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    flex_direction: FlexDirection::Row,
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(BG_SURFACE),
                                BorderColor(BORDER_SUBTLE),
                                BorderRadius::all(Val::Px(6.0)),
                            ))
                            .with_children(|row| {
                                row.spawn((
                                    Text::new(if p.clan_name.is_empty() {
                                        p.nickname.clone()
                                    } else {
                                        format!("[{}] {}", p.clan_name, p.nickname)
                                    }),
                                    TextFont {
                                        font_size: 15.0,
                                        ..default()
                                    },
                                    TextColor(col),
                                ));
                                row.spawn((
                                    Text::new(rank_name(p.rank as u32)),
                                    TextFont {
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(TEXT_MUTED),
                                ));
                            });
                        }
                    });

                // Live Chat card
                right
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_grow: 1.0,
                            padding: UiRect::all(Val::Px(14.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(8.0),
                            ..default()
                        },
                        BackgroundColor(BG_CARD),
                        BorderColor(BORDER_SUBTLE),
                        BorderRadius::all(Val::Px(12.0)),
                    ))
                    .with_children(|chat| {
                        chat.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|hdr| {
                            hdr.spawn((
                                Text::new("Obrolan Lobi"),
                                TextFont {
                                    font_size: 18.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                            hdr.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(6.0),
                                ..default()
                            })
                            .with_children(|tabs| {
                                for (code, tab, lbl) in [
                                    (1u8, ChatChannel::All, "Umum"),
                                    (7u8, ChatChannel::Clan, "Klan"),
                                ] {
                                    spawn_action_btn(
                                        tabs,
                                        lbl,
                                        UiAction::SetChatChannel(code),
                                        if lobby.chat_tab == tab {
                                            BtnStyle::Primary
                                        } else {
                                            BtnStyle::Secondary
                                        },
                                        None,
                                    );
                                }
                            });
                        });

                        chat.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_grow: 1.0,
                                padding: UiRect::all(Val::Px(10.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(4.0),
                                overflow: Overflow::scroll_y(),
                                ..default()
                            },
                            ScrollContainer,
                            BackgroundColor(BG_SURFACE),
                            BorderColor(BORDER_SUBTLE),
                            BorderRadius::all(Val::Px(8.0)),
                        ))
                        .with_children(|log| {
                            if lobby.chat_log.is_empty() {
                                log.spawn((
                                    Text::new("Belum ada pesan obrolan."),
                                    TextFont {
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(TEXT_MUTED),
                                ));
                            }
                            for line in lobby.chat_log.iter().rev().take(40).rev() {
                                let col = if line.channel == ChatChannel::Whisper {
                                    ACCENT_CYAN
                                } else {
                                    text_color_from_hex(nickname_color_hex(line.color_idx))
                                };
                                log.spawn((
                                    Text::new(format!("{}: {}", line.sender, line.text)),
                                    TextFont {
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(col),
                                ));
                            }
                        });

                        chat.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::FlexEnd,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|inp| {
                            spawn_labeled_input(
                                inp,
                                "Kirim Pesan",
                                TextFieldId::LobbyChatDraft,
                                &lobby.chat_draft,
                                "Tulis pesan lalu Enter...",
                                false,
                                focused,
                                Val::Percent(74.0),
                            );
                            spawn_action_btn(
                                inp,
                                "Kirim",
                                UiAction::SendLobbyChat,
                                BtnStyle::Primary,
                                Some(90.0),
                            );
                        });
                    });
            });
        });

        // Modals
        if lobby.create_room_open {
            build_create_room_modal(page, lobby, focused);
        }
        if let Some(pid) = lobby.password_prompt_room_id {
            spawn_modal_backdrop(page, 440.0, |m| {
                m.spawn((
                    Text::new(format!("Masukkan Kata Sandi Room #{:03}", pid + 1)),
                    TextFont {
                        font_size: 22.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                spawn_labeled_input(
                    m,
                    "Kata Sandi Room",
                    TextFieldId::LobbyRoomPasswordDraft,
                    &lobby.room_password_draft,
                    "Maksimal 4 karakter",
                    true,
                    focused,
                    Val::Percent(100.0),
                );
                m.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|acts| {
                    spawn_action_btn(
                        acts,
                        "Batal",
                        UiAction::CancelRoomPasswordModal,
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        acts,
                        "Masuk Room",
                        UiAction::SubmitRoomPasswordJoin,
                        BtnStyle::Primary,
                        None,
                    );
                });
            });
        }
        if lobby.ranking_modal_open {
            build_ranking_modal(page, lobby);
        }
        if lobby.private_hub_open {
            build_private_hub_modal(page, account, lobby, focused);
        }
    });

    let _ = nick_border_css;
}

fn filtered_sorted_rooms(lobby: &LobbyState) -> Vec<RoomSummary> {
    let q = lobby.room_search.trim().to_lowercase();
    let mut rows: Vec<RoomSummary> = lobby
        .rooms
        .iter()
        .filter(|r| match lobby.room_filter {
            RoomFilter::All => true,
            RoomFilter::Open => r.state < 2 && r.players < r.slots,
            RoomFilter::TeamDeathmatch => r.stage == 1,
            RoomFilter::BombMission => r.stage == 5,
            RoomFilter::AiBot => r.stage == 2 || r.stage == 4 || r.stage == 6,
        })
        .filter(|r| {
            q.is_empty()
                || r.name.to_lowercase().contains(&q)
                || r.leader_name.to_lowercase().contains(&q)
                || map_name_by_id(r.map_id).to_lowercase().contains(&q)
        })
        .cloned()
        .collect();

    rows.sort_by(|a, b| {
        let ord = match lobby.room_sort_key {
            RoomSortKey::RoomId => a.room_id.cmp(&b.room_id),
            RoomSortKey::Title => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            RoomSortKey::Players => a.players.cmp(&b.players),
            RoomSortKey::State => a.state.cmp(&b.state),
        };
        if lobby.room_sort_desc {
            ord.reverse()
        } else {
            ord
        }
    });
    rows
}

fn build_create_room_modal(
    parent: &mut ChildBuilder<'_>,
    lobby: &LobbyState,
    focused: Option<TextFieldId>,
) {
    let d = &lobby.create_room_draft;
    let map_name = AVAILABLE_MAPS
        .iter()
        .find(|m| m.map_id == d.map_id)
        .map(|m| m.name)
        .unwrap_or("M. Station");
    let mode_name = ROOM_MODES
        .get(d.mode_index)
        .map(|m| m.label)
        .unwrap_or("Deathmatch");

    spawn_modal_backdrop(parent, 640.0, |m| {
        m.spawn((
            Text::new("Buat Room Baru"),
            TextFont {
                font_size: 26.0,
                ..default()
            },
            TextColor(TEXT_PRIMARY),
        ));
        spawn_labeled_input(
            m,
            "Judul Room",
            TextFieldId::CreateRoomTitle,
            &d.name,
            "Contoh: Ayo Mabar Santai!",
            false,
            focused,
            Val::Percent(100.0),
        );

        m.spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(12.0),
            row_gap: Val::Px(10.0),
            ..default()
        })
        .with_children(|grid| {
            // Map selector
            spawn_stepper_card(
                grid,
                "Peta Pertempuran",
                map_name,
                UiAction::CycleCreateMap(-1),
                UiAction::CycleCreateMap(1),
            );
            // Mode selector
            spawn_stepper_card(
                grid,
                "Mode Permainan",
                mode_name,
                UiAction::CycleCreateMode(-1),
                UiAction::CycleCreateMode(1),
            );
        });

        m.spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(12.0),
            row_gap: Val::Px(10.0),
            align_items: AlignItems::FlexEnd,
            ..default()
        })
        .with_children(|row| {
            spawn_action_btn(
                row,
                format!("Kapasitas: {} Pemain", d.max_players),
                UiAction::CycleCreateMaxPlayers,
                BtnStyle::Secondary,
                Some(200.0),
            );
            spawn_action_btn(
                row,
                if d.ai_mode {
                    "Mode Bot AI: Aktif"
                } else {
                    "Mode Bot AI: Nonaktif"
                },
                UiAction::ToggleCreateAiMode,
                if d.ai_mode {
                    BtnStyle::Primary
                } else {
                    BtnStyle::Secondary
                },
                Some(190.0),
            );
            spawn_labeled_input(
                row,
                "Kata Sandi (Opsional)",
                TextFieldId::CreateRoomPassword,
                &d.password,
                "Kosongkan untuk publik",
                false,
                focused,
                Val::Px(210.0),
            );
        });

        if d.ai_mode {
            m.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(12.0),
                ..default()
            })
            .with_children(|ai| {
                spawn_stepper_card(
                    ai,
                    "Jumlah Bot Musuh",
                    &format!("{} Bot", d.bot_count),
                    UiAction::StepCreateBotCount(-1),
                    UiAction::StepCreateBotCount(1),
                );
                spawn_stepper_card(
                    ai,
                    "Tingkat Kesulitan Bot",
                    &format!("Level {}/10", d.bot_difficulty),
                    UiAction::StepCreateBotDifficulty(-1),
                    UiAction::StepCreateBotDifficulty(1),
                );
            });
        }

        m.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|acts| {
            spawn_action_btn(
                acts,
                "Batal",
                UiAction::OpenCreateRoom(false),
                BtnStyle::Secondary,
                None,
            );
            spawn_action_btn(
                acts,
                "Buat & Masuk Room",
                UiAction::SubmitCreateRoom,
                BtnStyle::Primary,
                Some(200.0),
            );
        });
    });
}

fn spawn_stepper_card(
    parent: &mut ChildBuilder<'_>,
    label: &str,
    value_lbl: &str,
    prev_act: UiAction,
    next_act: UiAction,
) {
    parent
        .spawn((
            Node {
                min_width: Val::Px(270.0),
                flex_grow: 1.0,
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(BG_CARD),
            BorderColor(BORDER_SUBTLE),
            BorderRadius::all(Val::Px(8.0)),
        ))
        .with_children(|c| {
            c.spawn((
                Text::new(label),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(TEXT_MUTED),
            ));
            c.spawn(Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                spawn_action_btn(row, "<", prev_act, BtnStyle::Secondary, Some(44.0));
                row.spawn((
                    Text::new(value_lbl),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                spawn_action_btn(row, ">", next_act, BtnStyle::Secondary, Some(44.0));
            });
        });
}

fn build_ranking_modal(parent: &mut ChildBuilder<'_>, lobby: &LobbyState) {
    spawn_modal_backdrop(parent, 780.0, |m| {
        m.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|hdr| {
            hdr.spawn((
                Text::new("Papan Peringkat & Pertandingan Live"),
                TextFont {
                    font_size: 24.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
            spawn_action_btn(
                hdr,
                "Tutup",
                UiAction::OpenRanking(false),
                BtnStyle::Secondary,
                None,
            );
        });

        m.spawn(Node {
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(8.0),
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|sorts| {
            for (s, lbl) in [
                (RankingSort::Exp, "EXP Tertinggi"),
                (RankingSort::Kills, "Eliminasi"),
                (RankingSort::Wins, "Kemenangan"),
                (RankingSort::Headshots, "Headshot"),
            ] {
                spawn_action_btn(
                    sorts,
                    lbl,
                    UiAction::SetRankingSort(s),
                    if lobby.ranking_sort == s {
                        BtnStyle::Primary
                    } else {
                        BtnStyle::Secondary
                    },
                    None,
                );
            }
        });

        for (i, row) in lobby.ranking.iter().take(25).enumerate() {
            m.spawn((
                Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(if i % 2 == 0 { BG_CARD } else { BG_CARD_ALT }),
                BorderColor(BORDER_SUBTLE),
                BorderRadius::all(Val::Px(6.0)),
            ))
            .with_children(|r| {
                r.spawn((
                    Text::new(format!(
                        "#{:02}  {}  ({})",
                        i + 1,
                        row.nickname,
                        rank_name(row.rank)
                    )),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                r.spawn((
                    Text::new(format!(
                        "EXP {}  |  K/D {}/{}  |  Menang {}",
                        format_id_num(row.exp as u32),
                        row.kills,
                        row.deaths,
                        row.wins
                    )),
                    TextFont {
                        font_size: 14.0,
                        ..default()
                    },
                    TextColor(TEXT_MUTED),
                ));
            });
        }
    });
}

fn build_private_hub_modal(
    parent: &mut ChildBuilder<'_>,
    account: &AccountState,
    lobby: &LobbyState,
    focused: Option<TextFieldId>,
) {
    spawn_modal_backdrop(parent, 820.0, |m| {
        m.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|hdr| {
            hdr.spawn((
                Text::new("Pusat VIP, Bonus Harian & Komunitas"),
                TextFont {
                    font_size: 24.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
            spawn_action_btn(
                hdr,
                "Tutup",
                UiAction::OpenPrivateHub(false),
                BtnStyle::Secondary,
                None,
            );
        });

        m.spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|tabs| {
            for (tab, lbl) in [
                (PrivateHubTab::Bonus, "Bonus & Tukar Kode"),
                (PrivateHubTab::Vip, "Paket VIP"),
                (PrivateHubTab::VipCatalog, "Item VIP & Medali"),
                (PrivateHubTab::Reports, "Lapor Bug / Cheat"),
            ] {
                spawn_action_btn(
                    tabs,
                    lbl,
                    UiAction::SetPrivateHubTab(tab),
                    if lobby.private_hub_tab == tab {
                        BtnStyle::Primary
                    } else {
                        BtnStyle::Secondary
                    },
                    None,
                );
            }
        });

        match lobby.private_hub_tab {
            PrivateHubTab::Bonus => {
                m.spawn((
                    Text::new(format!(
                        "Saldo Saat Ini: {} Point · {} Cash · VIP Tier {}",
                        format_id_num(account.gold),
                        format_id_num(account.cash),
                        account.vip_tier
                    )),
                    TextFont {
                        font_size: 16.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                m.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|btns| {
                    spawn_action_btn(
                        btns,
                        "Klaim Bonus Harian",
                        UiAction::ClaimDailyBonus,
                        BtnStyle::Primary,
                        None,
                    );
                    spawn_action_btn(
                        btns,
                        "Ambil Koin Gratis",
                        UiAction::ClaimFreeCoin,
                        BtnStyle::Success,
                        None,
                    );
                });

                m.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexEnd,
                    column_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|rd| {
                    spawn_labeled_input(
                        rd,
                        "Kode Redeem Event / Hadiah",
                        TextFieldId::PrivateRedeemCode,
                        &lobby.redeem_code_draft,
                        "Masukkan kode hadiah...",
                        false,
                        focused,
                        Val::Px(320.0),
                    );
                    spawn_action_btn(
                        rd,
                        "Tukar Kode",
                        UiAction::SubmitRedeemCode,
                        BtnStyle::Primary,
                        Some(130.0),
                    );
                });
            }
            PrivateHubTab::Vip => {
                for (tier, name, price) in [
                    (1u8, "VIP Tier 1 (Bonus EXP/Point +25%)", "25.000 Cash"),
                    (2u8, "VIP Tier 2 (Bonus EXP/Point +50% & Slot)", "50.000 Cash"),
                    (3u8, "VIP Tier 3 (Akses Penuh & Badge Emas)", "100.000 Cash"),
                ] {
                    m.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            padding: UiRect::all(Val::Px(12.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(BG_CARD),
                        BorderColor(BORDER_SUBTLE),
                        BorderRadius::all(Val::Px(8.0)),
                    ))
                    .with_children(|row| {
                        row.spawn((
                            Text::new(format!("{name} · {price}")),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(TEXT_PRIMARY),
                        ));
                        spawn_action_btn(
                            row,
                            if account.vip_tier >= tier {
                                "Aktif"
                            } else {
                                "Aktifkan"
                            },
                            UiAction::BuyVipTier(tier),
                            BtnStyle::Primary,
                            None,
                        );
                    });
                }
            }
            PrivateHubTab::VipCatalog => {
                if let Some(st) = &lobby.private_status {
                    for pack in &st.medal_catalog {
                        m.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(BG_CARD),
                            BorderColor(BORDER_SUBTLE),
                            BorderRadius::all(Val::Px(8.0)),
                        ))
                        .with_children(|row| {
                            row.spawn((
                                Text::new(format!(
                                    "{} · {} Cash",
                                    pack.name,
                                    format_id_num(pack.cash)
                                )),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                            spawn_action_btn(
                                row,
                                "Beli Medali",
                                UiAction::BuyMedals(pack.id.clone()),
                                BtnStyle::Primary,
                                None,
                            );
                        });
                    }
                    for vi in &st.catalog {
                        m.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(BG_CARD),
                            BorderColor(BORDER_SUBTLE),
                            BorderRadius::all(Val::Px(8.0)),
                        ))
                        .with_children(|row| {
                            row.spawn((
                                Text::new(format!(
                                    "{} · {} Cash",
                                    vi.name,
                                    format_id_num(vi.cash)
                                )),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                            spawn_action_btn(
                                row,
                                "Beli Item VIP",
                                UiAction::BuyVipItem(vi.item_id),
                                BtnStyle::Primary,
                                None,
                            );
                        });
                    }
                } else {
                    m.spawn((
                        Text::new("Memuat katalog VIP dan medali..."),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(TEXT_MUTED),
                    ));
                }
            }
            PrivateHubTab::Reports => {
                m.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|cats| {
                    for (code, lbl) in [
                        ("bug", "Bug"),
                        ("cheat", "Pelanggaran / Cheat"),
                        ("saran", "Saran"),
                    ] {
                        spawn_action_btn(
                            cats,
                            lbl,
                            UiAction::SetReportCategory(code.to_string()),
                            if lobby.report_category == code {
                                BtnStyle::Primary
                            } else {
                                BtnStyle::Secondary
                            },
                            None,
                        );
                    }
                });
                spawn_labeled_input(
                    m,
                    "Nickname Terlapor (Opsional)",
                    TextFieldId::ReportTargetNick,
                    &lobby.report_target_nick,
                    "Kosongkan jika laporan bug umum",
                    false,
                    focused,
                    Val::Percent(100.0),
                );
                spawn_labeled_input(
                    m,
                    "Nama Map / Lokasi",
                    TextFieldId::ReportMapName,
                    &lobby.report_map_name,
                    "Contoh: Downtown",
                    false,
                    focused,
                    Val::Percent(100.0),
                );
                spawn_labeled_input(
                    m,
                    "Deskripsi Detail",
                    TextFieldId::ReportDescription,
                    &lobby.report_description,
                    "Jelaskan kronologi kejadian...",
                    false,
                    focused,
                    Val::Percent(100.0),
                );
                spawn_action_btn(
                    m,
                    "Kirim Laporan",
                    UiAction::SubmitReport,
                    BtnStyle::Primary,
                    Some(180.0),
                );
            }
        }
    });
    let _ = SEM_NEUTRAL_SOFT;
}
