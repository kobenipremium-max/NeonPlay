use bevy::prelude::*;

use crate::state::catalog_data::rank_name;
use crate::state::{AccountState, FriendInfo, LobbyPage, LobbyState, SocialState, SocialTab};
use crate::ui::theme::{
    spawn_action_btn, spawn_badge, spawn_labeled_input, spawn_modal_backdrop, spawn_top_nav,
    BtnStyle, ScrollContainer, TextFieldId, UiAction, ACCENT_CYAN, ACCENT_CYAN_SOFT, BG_CARD,
    BG_ROOT, BG_SURFACE, BORDER_SUBTLE, SEM_AMBER, SEM_AMBER_SOFT, SEM_GREEN, SEM_GREEN_SOFT,
    SEM_RED, SEM_RED_SOFT, TEXT_MUTED, TEXT_PRIMARY,
};

pub fn build_social_screen(
    root: &mut ChildBuilder<'_>,
    account: &AccountState,
    lobby: &LobbyState,
    social: &SocialState,
    focused: Option<TextFieldId>,
) {
    let unread_notes = social.notes.iter().filter(|n| n.is_unread()).count();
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
        spawn_top_nav(page, account, lobby, LobbyPage::Social, unread_notes);

        page.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            padding: UiRect::all(Val::Px(16.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(12.0),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|col| {
            col.spawn(Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                row_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    Text::new("Komunitas, Teman & Kotak Masuk"),
                    TextFont {
                        font_size: 28.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                spawn_action_btn(
                    hdr,
                    "Tulis Pesan Baru",
                    UiAction::OpenComposeNoteModal(true),
                    BtnStyle::Primary,
                    None,
                );
            });

            col.spawn(Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|tabs| {
                let req_count = social
                    .friends
                    .iter()
                    .filter(|f| f.state_code() == 2 || f.state_code() == 1)
                    .count();
                for (t, lbl) in [
                    (SocialTab::Friends, "Daftar Teman".to_string()),
                    (SocialTab::Requests, format!("Permintaan ({req_count})")),
                    (
                        SocialTab::Notes,
                        format!("Kotak Pesan ({unread_notes} Belum Dibaca)"),
                    ),
                ] {
                    spawn_action_btn(
                        tabs,
                        lbl,
                        UiAction::SetSocialTab(t),
                        if social.active_tab == t {
                            BtnStyle::Primary
                        } else {
                            BtnStyle::Secondary
                        },
                        None,
                    );
                }
            });

            // Search + Add friend bar
            col.spawn((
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
                    "Cari Nama Teman / Pengirim",
                    TextFieldId::SocialSearch,
                    &social.search_query,
                    "Ketik nama...",
                    false,
                    focused,
                    Val::Px(240.0),
                );
                spawn_action_btn(
                    bar,
                    "Reset",
                    UiAction::ResetSocialSearch,
                    BtnStyle::Ghost,
                    None,
                );
                spawn_labeled_input(
                    bar,
                    "Tambah Teman (Nickname)",
                    TextFieldId::SocialAddFriendNick,
                    &social.add_friend_nick,
                    "Masukkan nickname pemain...",
                    false,
                    focused,
                    Val::Px(240.0),
                );
                spawn_action_btn(
                    bar,
                    "Undang Teman",
                    UiAction::SendFriendInvite,
                    BtnStyle::Primary,
                    None,
                );
            });

            if let Some(fb) = &social.feedback {
                col.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(10.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(ACCENT_CYAN_SOFT),
                    BorderColor(ACCENT_CYAN),
                    BorderRadius::all(Val::Px(8.0)),
                ))
                .with_children(|f| {
                    f.spawn((
                        Text::new(fb),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));
                });
            }

            col.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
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
            .with_children(|list| {
                let q = social.search_query.trim().to_lowercase();
                match social.active_tab {
                    SocialTab::Friends => {
                        let mut rows: Vec<&FriendInfo> = social
                            .friends
                            .iter()
                            .filter(|f| f.state_code() >= 3)
                            .filter(|f| q.is_empty() || f.nick.to_lowercase().contains(&q))
                            .collect();
                        rows.sort_by(|a, b| a.nick.to_lowercase().cmp(&b.nick.to_lowercase()));
                        if rows.is_empty() {
                            list.spawn((
                                Text::new("Belum ada teman yang sesuai."),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_MUTED),
                            ));
                        }
                        for f in rows {
                            let st = f.state_code();
                            let (st_lbl, bg, brd) = match st {
                                8 => ("Di Room", SEM_AMBER_SOFT, SEM_AMBER),
                                5 => ("Di Lobi", SEM_GREEN_SOFT, SEM_GREEN),
                                4 => ("Online", SEM_GREEN_SOFT, SEM_GREEN),
                                _ => ("Offline", BG_SURFACE, BORDER_SUBTLE),
                            };
                            list.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    padding: UiRect::all(Val::Px(10.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    flex_wrap: FlexWrap::Wrap,
                                    ..default()
                                },
                                BackgroundColor(BG_SURFACE),
                                BorderColor(BORDER_SUBTLE),
                                BorderRadius::all(Val::Px(8.0)),
                            ))
                            .with_children(|row| {
                                row.spawn((
                                    Text::new(format!(
                                        "{} · {}",
                                        f.nick,
                                        rank_name(f.rank as u32)
                                    )),
                                    TextFont {
                                        font_size: 15.0,
                                        ..default()
                                    },
                                    TextColor(TEXT_PRIMARY),
                                ));
                                row.spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    column_gap: Val::Px(8.0),
                                    align_items: AlignItems::Center,
                                    ..default()
                                })
                                .with_children(|acts| {
                                    spawn_badge(acts, st_lbl, bg, brd, TEXT_PRIMARY);
                                    spawn_action_btn(
                                        acts,
                                        "Kirim Pesan",
                                        UiAction::ReplyToSender(f.nick.clone()),
                                        BtnStyle::Secondary,
                                        None,
                                    );
                                    spawn_action_btn(
                                        acts,
                                        "Hapus",
                                        UiAction::DeleteFriend(f.list_index),
                                        BtnStyle::Danger,
                                        None,
                                    );
                                });
                            });
                        }
                    }
                    SocialTab::Requests => {
                        let reqs: Vec<&FriendInfo> = social
                            .friends
                            .iter()
                            .filter(|f| f.state_code() == 1 || f.state_code() == 2)
                            .collect();
                        if reqs.is_empty() {
                            list.spawn((
                                Text::new("Tidak ada permintaan pertemanan tertunda."),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_MUTED),
                            ));
                        }
                        for f in reqs {
                            let incoming = f.state_code() == 2;
                            list.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    padding: UiRect::all(Val::Px(10.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(BG_SURFACE),
                                BorderColor(BORDER_SUBTLE),
                                BorderRadius::all(Val::Px(8.0)),
                            ))
                            .with_children(|row| {
                                row.spawn((
                                    Text::new(format!(
                                        "{} ({}) — {}",
                                        f.nick,
                                        rank_name(f.rank as u32),
                                        if incoming {
                                            "Permintaan Masuk"
                                        } else {
                                            "Menunggu Konfirmasi"
                                        }
                                    )),
                                    TextFont {
                                        font_size: 15.0,
                                        ..default()
                                    },
                                    TextColor(TEXT_PRIMARY),
                                ));
                                row.spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    column_gap: Val::Px(8.0),
                                    ..default()
                                })
                                .with_children(|acts| {
                                    if incoming {
                                        spawn_action_btn(
                                            acts,
                                            "Terima",
                                            UiAction::AcceptFriend(f.list_index),
                                            BtnStyle::Success,
                                            None,
                                        );
                                    }
                                    spawn_action_btn(
                                        acts,
                                        "Tolak / Batalkan",
                                        UiAction::DeleteFriend(f.list_index),
                                        BtnStyle::Danger,
                                        None,
                                    );
                                });
                            });
                        }
                    }
                    SocialTab::Notes => {
                        let notes: Vec<_> = social
                            .notes
                            .iter()
                            .filter(|n| {
                                q.is_empty()
                                    || n.sender.to_lowercase().contains(&q)
                                    || n.text.to_lowercase().contains(&q)
                            })
                            .collect();
                        if notes.is_empty() {
                            list.spawn((
                                Text::new("Kotak masuk pesan kosong."),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_MUTED),
                            ));
                        }
                        for n in notes {
                            list.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    padding: UiRect::all(Val::Px(12.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    flex_direction: FlexDirection::Row,
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    flex_wrap: FlexWrap::Wrap,
                                    row_gap: Val::Px(8.0),
                                    ..default()
                                },
                                BackgroundColor(BG_SURFACE),
                                BorderColor(if n.is_unread() {
                                    ACCENT_CYAN
                                } else {
                                    BORDER_SUBTLE
                                }),
                                BorderRadius::all(Val::Px(8.0)),
                            ))
                            .with_children(|row| {
                                row.spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(4.0),
                                    ..default()
                                })
                                .with_children(|msg| {
                                    msg.spawn((
                                        Text::new(format!(
                                            "{}  ({} hari tersisa)",
                                            n.sender, n.days
                                        )),
                                        TextFont {
                                            font_size: 16.0,
                                            ..default()
                                        },
                                        TextColor(TEXT_PRIMARY),
                                    ));
                                    msg.spawn((
                                        Text::new(&n.text),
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
                                    align_items: AlignItems::Center,
                                    ..default()
                                })
                                .with_children(|acts| {
                                    if n.is_unread() {
                                        spawn_badge(
                                            acts,
                                            "Baru",
                                            ACCENT_CYAN_SOFT,
                                            ACCENT_CYAN,
                                            TEXT_PRIMARY,
                                        );
                                        spawn_action_btn(
                                            acts,
                                            "Tandai Dibaca",
                                            UiAction::ReadNote(n.id),
                                            BtnStyle::Secondary,
                                            None,
                                        );
                                    }
                                    spawn_action_btn(
                                        acts,
                                        "Balas",
                                        UiAction::ReplyToSender(n.sender.clone()),
                                        BtnStyle::Primary,
                                        None,
                                    );
                                    spawn_action_btn(
                                        acts,
                                        "Hapus",
                                        UiAction::DeleteNote(n.id),
                                        BtnStyle::Danger,
                                        None,
                                    );
                                });
                            });
                        }
                    }
                }
            });
        });

        if social.compose_note_open {
            spawn_modal_backdrop(page, 520.0, |m| {
                m.spawn((
                    Text::new("Tulis Pesan Pribadi"),
                    TextFont {
                        font_size: 24.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                spawn_labeled_input(
                    m,
                    "Nickname Penerima",
                    TextFieldId::SocialNoteToNick,
                    &social.note_to_nick,
                    "Masukkan nickname tujuan...",
                    false,
                    focused,
                    Val::Percent(100.0),
                );
                spawn_labeled_input(
                    m,
                    "Isi Pesan",
                    TextFieldId::SocialNoteText,
                    &social.note_text,
                    "Tulis pesan Anda di sini...",
                    false,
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
                        UiAction::OpenComposeNoteModal(false),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        acts,
                        "Kirim Pesan",
                        UiAction::SubmitNote,
                        BtnStyle::Primary,
                        Some(160.0),
                    );
                });
            });
        }
    });
    let _ = (SEM_RED_SOFT, SEM_RED);
}
