use bevy::prelude::*;

use crate::state::catalog_data::{
    map_name_by_id, nickname_color_hex, rank_name, room_mode_by_parts, AVAILABLE_MAPS,
    KILLS_TABLE, ROOM_MODES, TIMES_MIN_TABLE,
};
use crate::state::{AccountState, RoomState};
use crate::ui::theme::{
    spawn_action_btn, spawn_badge, spawn_labeled_input, spawn_modal_backdrop, text_color_from_hex,
    BtnStyle, ScrollContainer, TextFieldId, UiAction, ACCENT_CYAN, ACCENT_CYAN_SOFT, BG_CARD,
    BG_CARD_ALT, BG_ROOT, BG_SURFACE, BORDER_SUBTLE, SEM_AMBER, SEM_AMBER_SOFT, SEM_GREEN,
    SEM_GREEN_SOFT, SEM_RED, SEM_RED_SOFT, TEXT_MUTED, TEXT_PRIMARY,
};

pub fn build_ready_room_screen(
    root: &mut ChildBuilder<'_>,
    account: &AccountState,
    room: &RoomState,
    chat_log: &[crate::state::ChatLine],
    focused: Option<TextFieldId>,
) {
    let mode = room_mode_by_parts(room.rule, room.stage, room.room_type);
    let map_name = map_name_by_id(room.map_id);
    let my_slot_state = room
        .slots
        .get(room.my_slot.max(0) as usize)
        .map(|s| s.state)
        .unwrap_or(12);
    let am_ready = my_slot_state == 13;

    root.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(16.0)),
            row_gap: Val::Px(14.0),
            overflow: Overflow::scroll_y(),
            ..default()
        },
        ScrollContainer,
        BackgroundColor(BG_ROOT),
    ))
    .with_children(|col| {
        // Header Bar
        col.spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(16.0)),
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
            .with_children(|t| {
                let title = if room.title.trim().is_empty() {
                    format!("Room #{:03}", room.room_id.max(0) + 1)
                } else {
                    room.title.clone()
                };
                t.spawn((
                    Text::new(format!("#{:03} · {title}", room.room_id.max(0) + 1)),
                    TextFont {
                        font_size: 28.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                t.spawn((
                    Text::new(format!(
                        "Map: {map_name} · Mode: {} · Waktu {} Menit · Target {} Kill",
                        mode.label, room.time_limit, room.kill_limit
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
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|acts| {
                if room.countdown_sec > 0 {
                    spawn_badge(
                        acts,
                        format!("Mulai dalam {} detik", room.countdown_sec),
                        SEM_AMBER_SOFT,
                        SEM_AMBER,
                        TEXT_PRIMARY,
                    );
                }
                if room.is_host {
                    spawn_badge(
                        acts,
                        "Host Room",
                        ACCENT_CYAN_SOFT,
                        ACCENT_CYAN,
                        TEXT_PRIMARY,
                    );
                    spawn_action_btn(
                        acts,
                        "Atur Room",
                        UiAction::OpenRoomSettings(true),
                        BtnStyle::Secondary,
                        None,
                    );
                }
                spawn_action_btn(
                    acts,
                    "Keluar Room",
                    UiAction::LeaveRoom,
                    BtnStyle::Danger,
                    None,
                );
            });
        });

        // Red Team (left) vs Blue Team (right)
        col.spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(14.0),
            row_gap: Val::Px(14.0),
            ..default()
        })
        .with_children(|teams| {
            build_team_column(teams, "Tim Merah (Free Rebels)", 0, room, SEM_RED);
            build_team_column(teams, "Tim Biru (CT-Force)", 1, room, ACCENT_CYAN);
        });

        // Bottom Controls & Room Chat
        col.spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(14.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::FlexEnd,
                row_gap: Val::Px(10.0),
                column_gap: Val::Px(12.0),
                ..default()
            },
            BackgroundColor(BG_CARD),
            BorderColor(BORDER_SUBTLE),
            BorderRadius::all(Val::Px(12.0)),
        ))
        .with_children(|bot| {
            bot.spawn(Node {
                flex_grow: 1.0,
                min_width: Val::Px(320.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|chat| {
                for line in chat_log.iter().rev().take(6).rev() {
                    chat.spawn((
                        Text::new(format!("{}: {}", line.sender, line.text)),
                        TextFont {
                            font_size: 14.0,
                            ..default()
                        },
                        TextColor(TEXT_MUTED),
                    ));
                }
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
                        "Obrolan Room",
                        TextFieldId::RoomChatDraft,
                        &room.chat_draft,
                        "Kirim pesan ke pemain room...",
                        false,
                        focused,
                        Val::Px(320.0),
                    );
                    spawn_action_btn(
                        inp,
                        "Kirim",
                        UiAction::SendRoomChat,
                        BtnStyle::Secondary,
                        Some(90.0),
                    );
                });
            });

            bot.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|btns| {
                spawn_action_btn(
                    btns,
                    "Pindah Tim Merah",
                    UiAction::SwapTeam(0),
                    BtnStyle::Secondary,
                    None,
                );
                spawn_action_btn(
                    btns,
                    "Pindah Tim Biru",
                    UiAction::SwapTeam(1),
                    BtnStyle::Secondary,
                    None,
                );
                if room.is_gm {
                    spawn_action_btn(
                        btns,
                        if room.gm_observer_mode {
                            "GM Pengamat: Aktif"
                        } else {
                            "GM Pengamat"
                        },
                        UiAction::ToggleReady(true),
                        BtnStyle::Secondary,
                        None,
                    );
                }
                let main_label = if room.is_host {
                    "Mulai Pertandingan"
                } else if am_ready {
                    "Batalkan Siap"
                } else {
                    "Siap Bertanding"
                };
                spawn_action_btn(
                    btns,
                    main_label,
                    UiAction::ToggleReady(false),
                    BtnStyle::Primary,
                    Some(190.0),
                );
            });
        });

        // Player Action Modal
        if room.selected_player_modal.open {
            build_player_action_modal(col, account, room);
        }
        // Host Room Settings Modal
        if room.room_settings_open && room.is_host {
            build_room_settings_modal(col, room, focused);
        }
    });
}

fn build_team_column(
    parent: &mut ChildBuilder<'_>,
    team_title: &str,
    team_idx: u8,
    room: &RoomState,
    accent: Color,
) {
    parent
        .spawn((
            Node {
                flex_grow: 1.0,
                min_width: Val::Px(380.0),
                padding: UiRect::all(Val::Px(14.0)),
                border: UiRect::all(Val::Px(1.5)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(BG_CARD),
            BorderColor(accent),
            BorderRadius::all(Val::Px(12.0)),
        ))
        .with_children(|col| {
            col.spawn((
                Text::new(team_title),
                TextFont {
                    font_size: 19.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));

            for i in (team_idx as usize..16).step_by(2) {
                let s = &room.slots[i];
                let is_me = room.my_slot == s.slot as i8;
                let is_leader = room.leader_slot == s.slot as i8;
                let occupied = s.state >= 3 && !s.nick.is_empty();
                let closed = s.state == 1 || s.slot >= room.max_players;
                let (status_lbl, s_bg, s_brd) = match s.state {
                    1 => ("Tutup", SEM_RED_SOFT, SEM_RED),
                    13 => ("SIAP", SEM_GREEN_SOFT, SEM_GREEN),
                    14..=19 => ("BERMAIN", SEM_AMBER_SOFT, SEM_AMBER),
                    3..=8 => ("MENU", ACCENT_CYAN_SOFT, ACCENT_CYAN),
                    12 => ("MENUNGGU", BG_CARD_ALT, BORDER_SUBTLE),
                    _ => ("KOSONG", BG_SURFACE, BORDER_SUBTLE),
                };

                col.spawn((
                    Button,
                    UiAction::ClickRoomSlot(s.slot),
                    Node {
                        width: Val::Percent(100.0),
                        min_height: Val::Px(46.0),
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                        border: UiRect::all(Val::Px(if is_me { 2.0 } else { 1.0 })),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        ..default()
                    },
                    BackgroundColor(if is_me {
                        ACCENT_CYAN_SOFT
                    } else if i % 4 < 2 {
                        BG_SURFACE
                    } else {
                        BG_CARD_ALT
                    }),
                    BorderColor(if is_me { ACCENT_CYAN } else { BORDER_SUBTLE }),
                    BorderRadius::all(Val::Px(8.0)),
                ))
                .with_children(|row| {
                    let display = if occupied {
                        if s.clan.is_empty() {
                            format!("{} · {}", s.nick, rank_name(s.rank as u32))
                        } else {
                            format!("[{}] {} · {}", s.clan, s.nick, rank_name(s.rank as u32))
                        }
                    } else if closed {
                        format!("Slot {:02} — Ditutup", s.slot + 1)
                    } else {
                        format!("Slot {:02} — Kosong", s.slot + 1)
                    };
                    let col_txt = if occupied {
                        text_color_from_hex(nickname_color_hex(s.nick_color))
                    } else {
                        TEXT_MUTED
                    };
                    row.spawn((
                        Text::new(display),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(col_txt),
                    ));
                    row.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(6.0),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|r| {
                        if is_leader {
                            spawn_badge(r, "HOST", ACCENT_CYAN_SOFT, ACCENT_CYAN, TEXT_PRIMARY);
                        }
                        if s.auth > 0 {
                            spawn_badge(r, "GM", SEM_AMBER_SOFT, SEM_AMBER, TEXT_PRIMARY);
                        }
                        spawn_badge(r, status_lbl, s_bg, s_brd, TEXT_PRIMARY);
                    });
                });
            }
        });
}

fn build_player_action_modal(
    parent: &mut ChildBuilder<'_>,
    account: &AccountState,
    room: &RoomState,
) {
    let slot_idx = room.selected_player_modal.target_slot;
    let slot = &room.slots[slot_idx as usize];
    spawn_modal_backdrop(parent, 540.0, |m| {
        m.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|hdr| {
            hdr.spawn((
                Text::new(format!("Info Pemain — {}", slot.nick)),
                TextFont {
                    font_size: 22.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
            spawn_action_btn(
                hdr,
                "Tutup",
                UiAction::ClosePlayerModal,
                BtnStyle::Secondary,
                None,
            );
        });

        if room.selected_player_modal.loading_info {
            m.spawn((
                Text::new("Mengambil statistik pemain dari server..."),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(TEXT_MUTED),
            ));
        } else if let Some(info) = &room.selected_player_modal.info {
            m.spawn((
                Text::new(format!(
                    "Pangkat: {} · Klan: {} · Total Kill: {} · Death: {} · Menang/Kalah: {}/{}",
                    rank_name(info.rank as u32),
                    if info.clan.is_empty() {
                        "Tanpa Klan"
                    } else {
                        info.clan.as_str()
                    },
                    info.total.kills,
                    info.total.deaths,
                    info.total.wins,
                    info.total.loses
                )),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
        }

        m.spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(8.0),
            row_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|acts| {
            spawn_action_btn(
                acts,
                "Tambah Teman",
                UiAction::ModalAddFriend(slot.nick.clone()),
                BtnStyle::Primary,
                None,
            );
            spawn_action_btn(
                acts,
                "Bisik / Pesan",
                UiAction::ModalWhisper(slot.nick.clone()),
                BtnStyle::Secondary,
                None,
            );
            if account.clan_id > 0 && slot.player_id > 0 {
                spawn_action_btn(
                    acts,
                    "Undang ke Klan",
                    UiAction::ModalInviteClan(slot.player_id),
                    BtnStyle::Secondary,
                    None,
                );
            }
            if room.is_host && slot_idx as i8 != room.my_slot {
                spawn_action_btn(
                    acts,
                    "Jadikan Host",
                    UiAction::ModalTransferHost(slot_idx),
                    BtnStyle::Secondary,
                    None,
                );
                spawn_action_btn(
                    acts,
                    "Keluarkan (Kick)",
                    UiAction::ModalKickSlot(slot_idx),
                    BtnStyle::Danger,
                    None,
                );
            }
        });
    });
}

fn build_room_settings_modal(
    parent: &mut ChildBuilder<'_>,
    room: &RoomState,
    focused: Option<TextFieldId>,
) {
    let map_name = map_name_by_id(room.map_id);
    let mode = room_mode_by_parts(room.rule, room.stage, room.room_type);
    spawn_modal_backdrop(parent, 640.0, |m| {
        m.spawn((
            Text::new("Pengaturan Room Host"),
            TextFont {
                font_size: 24.0,
                ..default()
            },
            TextColor(TEXT_PRIMARY),
        ));
        spawn_labeled_input(
            m,
            "Judul Room",
            TextFieldId::RoomSettingsTitle,
            &room.title,
            "Judul room...",
            false,
            focused,
            Val::Percent(100.0),
        );
        m.spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(10.0),
            row_gap: Val::Px(10.0),
            ..default()
        })
        .with_children(|g| {
            spawn_row_stepper(
                g,
                "Peta",
                &map_name,
                UiAction::CycleRoomMap(-1),
                UiAction::CycleRoomMap(1),
            );
            spawn_row_stepper(
                g,
                "Mode",
                mode.label,
                UiAction::CycleRoomMode(-1),
                UiAction::CycleRoomMode(1),
            );
            spawn_row_stepper(
                g,
                "Waktu (Menit)",
                &format!("{} Menit", room.time_limit),
                UiAction::CycleRoomTime(-1),
                UiAction::CycleRoomTime(1),
            );
            spawn_row_stepper(
                g,
                "Target Kill",
                &format!("{} Kill", room.kill_limit),
                UiAction::CycleRoomKillLimit(-1),
                UiAction::CycleRoomKillLimit(1),
            );
        });

        m.spawn((
            Text::new("Izin Senjata"),
            TextFont {
                font_size: 14.0,
                ..default()
            },
            TextColor(TEXT_MUTED),
        ));
        m.spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(8.0),
            row_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|wf| {
            for (bit, lbl) in [
                (0x01u16, "Senjata Utama"),
                (0x02u16, "Pistol"),
                (0x04u16, "Pisau"),
                (0x08u16, "Granat"),
                (0x40u16, "Sniper"),
                (0x80u16, "Shotgun"),
            ] {
                let on = (room.weapon_flags & bit) != 0;
                spawn_action_btn(
                    wf,
                    lbl,
                    UiAction::ToggleRoomWeaponFlag(bit),
                    if on {
                        BtnStyle::Primary
                    } else {
                        BtnStyle::Secondary
                    },
                    None,
                );
            }
        });

        m.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|acts| {
            spawn_action_btn(
                acts,
                "Batal",
                UiAction::OpenRoomSettings(false),
                BtnStyle::Secondary,
                None,
            );
            spawn_action_btn(
                acts,
                "Simpan Aturan",
                UiAction::ApplyRoomSettings,
                BtnStyle::Primary,
                Some(160.0),
            );
        });
    });

    let _ = (AVAILABLE_MAPS, ROOM_MODES, KILLS_TABLE, TIMES_MIN_TABLE);
}

fn spawn_row_stepper(
    parent: &mut ChildBuilder<'_>,
    label: &str,
    value: &str,
    prev: UiAction,
    next: UiAction,
) {
    parent
        .spawn((
            Node {
                min_width: Val::Px(260.0),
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
            .with_children(|r| {
                spawn_action_btn(r, "<", prev, BtnStyle::Secondary, Some(44.0));
                r.spawn((
                    Text::new(value),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                spawn_action_btn(r, ">", next, BtnStyle::Secondary, Some(44.0));
            });
        });
}
