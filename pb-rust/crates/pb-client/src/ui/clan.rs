use bevy::prelude::*;

use crate::net::asset_resolver::format_id_num;
use crate::state::catalog_data::rank_name;
use crate::state::{AccountState, ClanState, ClanTab, LobbyPage, LobbyState};
use crate::ui::theme::{
    spawn_action_btn, spawn_badge, spawn_labeled_input, spawn_modal_backdrop, spawn_top_nav,
    BtnStyle, ScrollContainer, TextFieldId, UiAction, ACCENT_CYAN, ACCENT_CYAN_SOFT, BG_CARD,
    BG_CARD_ALT, BG_ROOT, BG_SURFACE, BORDER_SUBTLE, SEM_AMBER, SEM_AMBER_SOFT, SEM_GREEN,
    SEM_GREEN_SOFT, TEXT_MUTED, TEXT_PRIMARY,
};

pub fn build_clan_screen(
    root: &mut ChildBuilder<'_>,
    account: &AccountState,
    lobby: &LobbyState,
    clan: &ClanState,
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
        spawn_top_nav(page, account, lobby, LobbyPage::Clan, unread_notes);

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
                    Text::new("Markas Besar Klan & Clan War"),
                    TextFont {
                        font_size: 28.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                hdr.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|btns| {
                    if clan.clan_id == 0 {
                        spawn_action_btn(
                            btns,
                            "Buat Klan Baru",
                            UiAction::OpenCreateClanModal(true),
                            BtnStyle::Primary,
                            None,
                        );
                    } else {
                        spawn_action_btn(
                            btns,
                            "Segarkan Data Klan",
                            UiAction::RefreshClanDetail,
                            BtnStyle::Secondary,
                            None,
                        );
                    }
                    spawn_action_btn(
                        btns,
                        "Daftar Klan",
                        UiAction::RefreshClanList,
                        BtnStyle::Secondary,
                        None,
                    );
                });
            });

            col.spawn(Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|tabs| {
                for (t, lbl) in [
                    (ClanTab::Info, "Info Klan"),
                    (ClanTab::Members, "Anggota"),
                    (ClanTab::BestPlayers, "Pemain Terbaik"),
                    (ClanTab::Browser, "Cari Klan"),
                    (ClanTab::Applicants, "Pendaftar"),
                    (ClanTab::Chat, "Obrolan Klan"),
                    (ClanTab::ClanWar, "Clan War"),
                ] {
                    spawn_action_btn(
                        tabs,
                        lbl,
                        UiAction::SetClanTab(t),
                        if clan.active_tab == t {
                            BtnStyle::Primary
                        } else {
                            BtnStyle::Secondary
                        },
                        None,
                    );
                }
            });

            if let Some(fb) = &clan.feedback {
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
                .with_children(|b| {
                    b.spawn((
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
                    padding: UiRect::all(Val::Px(16.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(12.0),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                ScrollContainer,
                BackgroundColor(BG_CARD),
                BorderColor(BORDER_SUBTLE),
                BorderRadius::all(Val::Px(12.0)),
            ))
            .with_children(|body| match clan.active_tab {
                ClanTab::Info => {
                    if let Some(info) = &clan.info {
                        body.spawn((
                            Text::new(format!(
                                "{}  (Ketua: {} · Anggota {}/{})",
                                info.name, info.owner_nick, info.members, info.max_players
                            )),
                            TextFont {
                                font_size: 22.0,
                                ..default()
                            },
                            TextColor(TEXT_PRIMARY),
                        ));
                        body.spawn((
                            Text::new(format!(
                                "Poin Klan: {}  |  EXP: {}  |  Rekor Menang/Kalah: {}/{}",
                                format_id_num(info.points),
                                format_id_num(info.exp),
                                info.wins,
                                info.loses
                            )),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(TEXT_MUTED),
                        ));
                        body.spawn((
                            Text::new(format!("Pengumuman: {}", info.news)),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(TEXT_PRIMARY),
                        ));
                        body.spawn((
                            Text::new(format!("Profil Klan: {}", info.info)),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(TEXT_MUTED),
                        ));
                        if clan.access >= 1 && clan.access <= 2 {
                            spawn_labeled_input(
                                body,
                                "Ubah Pengumuman Klan",
                                TextFieldId::ClanNoticeDraft,
                                &clan.notice_draft,
                                "Tulis pengumuman baru...",
                                false,
                                focused,
                                Val::Percent(100.0),
                            );
                            spawn_action_btn(
                                body,
                                "Simpan Pengumuman",
                                UiAction::UpdateClanNotice,
                                BtnStyle::Primary,
                                None,
                            );
                            spawn_labeled_input(
                                body,
                                "Ubah Pengantar Klan",
                                TextFieldId::ClanIntroDraft,
                                &clan.intro_draft,
                                "Deskripsi klan...",
                                false,
                                focused,
                                Val::Percent(100.0),
                            );
                            spawn_action_btn(
                                body,
                                "Simpan Pengantar",
                                UiAction::UpdateClanIntro,
                                BtnStyle::Secondary,
                                None,
                            );
                        }
                        if clan.access != 1 {
                            spawn_action_btn(
                                body,
                                "Keluar dari Klan",
                                UiAction::LeaveClan,
                                BtnStyle::Danger,
                                None,
                            );
                        }
                    } else {
                        body.spawn((
                            Text::new("Anda belum tergabung dalam klan manapun. Buka tab Cari Klan atau buat klan baru."),
                            TextFont {
                                font_size: 16.0,
                                ..default()
                            },
                            TextColor(TEXT_MUTED),
                        ));
                    }
                }
                ClanTab::Members => {
                    spawn_labeled_input(
                        body,
                        "Cari Anggota Klan",
                        TextFieldId::ClanMemberSearch,
                        &clan.member_search,
                        "Ketik nama anggota...",
                        false,
                        focused,
                        Val::Px(320.0),
                    );
                    let q = clan.member_search.trim().to_lowercase();
                    let mut list: Vec<_> = clan
                        .members
                        .iter()
                        .filter(|m| q.is_empty() || m.nick.to_lowercase().contains(&q))
                        .collect();
                    list.sort_by(|a, b| a.nick.to_lowercase().cmp(&b.nick.to_lowercase()));
                    for m in list {
                        body.spawn((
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
                                    "{} · {} · Menang/Kalah: {}/{}",
                                    m.nick,
                                    rank_name(m.rank as u32),
                                    m.wins,
                                    m.loses
                                )),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                            row.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(6.0),
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|acts| {
                                let role = match m.access {
                                    1 => "Ketua",
                                    2 => "Staf",
                                    _ => "Anggota",
                                };
                                spawn_badge(
                                    acts,
                                    role,
                                    ACCENT_CYAN_SOFT,
                                    ACCENT_CYAN,
                                    TEXT_PRIMARY,
                                );
                                spawn_badge(
                                    acts,
                                    if m.online_state > 3 {
                                        "Online"
                                    } else {
                                        "Offline"
                                    },
                                    if m.online_state > 3 {
                                        SEM_GREEN_SOFT
                                    } else {
                                        BG_CARD_ALT
                                    },
                                    if m.online_state > 3 {
                                        SEM_GREEN
                                    } else {
                                        BORDER_SUBTLE
                                    },
                                    TEXT_PRIMARY,
                                );
                                if clan.access == 1 && m.player_id != account.player_id {
                                    if m.access != 2 {
                                        spawn_action_btn(
                                            acts,
                                            "Angkat Staf",
                                            UiAction::PromoteClanStaff(m.player_id),
                                            BtnStyle::Secondary,
                                            None,
                                        );
                                    } else {
                                        spawn_action_btn(
                                            acts,
                                            "Turunkan",
                                            UiAction::DemoteClanRegular(m.player_id),
                                            BtnStyle::Secondary,
                                            None,
                                        );
                                    }
                                    spawn_action_btn(
                                        acts,
                                        "Jadikan Ketua",
                                        UiAction::TransferClanMaster(m.player_id),
                                        BtnStyle::Secondary,
                                        None,
                                    );
                                    spawn_action_btn(
                                        acts,
                                        "Keluarkan",
                                        UiAction::DeportClanMember(m.player_id),
                                        BtnStyle::Danger,
                                        None,
                                    );
                                }
                            });
                        });
                    }
                }
                ClanTab::BestPlayers => {
                    if let Some(info) = &clan.info {
                        for (i, h) in info.highlights.iter().enumerate() {
                            body.spawn((
                                Text::new(format!("#{}  {} — Nilai: {}", i + 1, h.nick, h.value)),
                                TextFont {
                                    font_size: 16.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                        }
                    }
                }
                ClanTab::Browser => {
                    spawn_labeled_input(
                        body,
                        "Cari Klan",
                        TextFieldId::ClanBrowserSearch,
                        &clan.browser_search,
                        "Ketik nama klan...",
                        false,
                        focused,
                        Val::Px(320.0),
                    );
                    spawn_labeled_input(
                        body,
                        "Pesan Lamaran Masuk Klan",
                        TextFieldId::ClanJoinNote,
                        &clan.join_note_draft,
                        "Catatan untuk ketua klan...",
                        false,
                        focused,
                        Val::Percent(100.0),
                    );
                    let q = clan.browser_search.trim().to_lowercase();
                    let mut clans: Vec<_> = clan
                        .browser_list
                        .iter()
                        .filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q))
                        .collect();
                    clans.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                    for c in clans {
                        body.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::all(Val::Px(12.0)),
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
                                Text::new(format!("{} — {}", c.name, c.info)),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                            if clan.clan_id == 0 {
                                spawn_action_btn(
                                    row,
                                    "Ajukan Gabung",
                                    UiAction::JoinClan(c.id),
                                    BtnStyle::Primary,
                                    None,
                                );
                            }
                        });
                    }
                }
                ClanTab::Applicants => {
                    if clan.applicants.is_empty() {
                        body.spawn((
                            Text::new("Belum ada pendaftar baru untuk klan Anda."),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(TEXT_MUTED),
                        ));
                    }
                    for a in &clan.applicants {
                        body.spawn((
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
                                    "{} ({}) · Pesan: {}",
                                    a.nick,
                                    rank_name(a.rank as u32),
                                    a.text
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
                                spawn_action_btn(
                                    acts,
                                    "Tolak",
                                    UiAction::DenyClanApplicant(a.player_id),
                                    BtnStyle::Danger,
                                    None,
                                );
                                spawn_action_btn(
                                    acts,
                                    "Terima",
                                    UiAction::AcceptClanApplicant(a.player_id),
                                    BtnStyle::Success,
                                    None,
                                );
                            });
                        });
                    }
                }
                ClanTab::Chat => {
                    for line in clan.chat_log.iter().rev().take(30).rev() {
                        body.spawn((
                            Text::new(format!("{}: {}", line.sender, line.text)),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(TEXT_PRIMARY),
                        ));
                    }
                    spawn_labeled_input(
                        body,
                        "Pesan Obrolan Klan",
                        TextFieldId::ClanChatDraft,
                        &clan.chat_draft,
                        "Tulis pesan ke anggota klan...",
                        false,
                        focused,
                        Val::Percent(100.0),
                    );
                    spawn_action_btn(
                        body,
                        "Kirim Obrolan Klan",
                        UiAction::SendClanChat,
                        BtnStyle::Primary,
                        None,
                    );
                }
                ClanTab::ClanWar => {
                    body.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(10.0),
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    })
                    .with_children(|acts| {
                        spawn_action_btn(
                            acts,
                            "Buat Regu 4v4",
                            UiAction::CreateClanWarTeam(4),
                            BtnStyle::Primary,
                            None,
                        );
                        spawn_action_btn(
                            acts,
                            "Buat Regu 8v8",
                            UiAction::CreateClanWarTeam(8),
                            BtnStyle::Secondary,
                            None,
                        );
                        if clan.war_roster.is_some() {
                            spawn_action_btn(
                                acts,
                                "Cari Lawan Clan War",
                                UiAction::StartClanWarMatchmaking,
                                BtnStyle::Success,
                                None,
                            );
                            spawn_action_btn(
                                acts,
                                "Batalkan Antrian",
                                UiAction::CancelClanWarMatchmaking,
                                BtnStyle::Secondary,
                                None,
                            );
                            spawn_action_btn(
                                acts,
                                "Bubarkan / Keluar Regu",
                                UiAction::LeaveClanWarTeam,
                                BtnStyle::Danger,
                                None,
                            );
                        }
                    });
                    if let Some(roster) = &clan.war_roster {
                        body.spawn((
                            Text::new(format!(
                                "Regu #{} ({}) · {}/{} Pemain",
                                roster.match_id, roster.clan_name, roster.count, roster.capacity
                            )),
                            TextFont {
                                font_size: 17.0,
                                ..default()
                            },
                            TextColor(ACCENT_CYAN),
                        ));
                        for mb in &roster.members {
                            body.spawn((
                                Text::new(format!(
                                    "Kursi {} · {} ({})",
                                    mb.seat + 1,
                                    mb.nick,
                                    rank_name(mb.rank as u32)
                                )),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                        }
                    }
                    for wt in &clan.war_teams {
                        body.spawn((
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
                                    "Tim #{} · Skuad {} · {}/{} Pemain",
                                    wt.match_id, wt.squad, wt.count, wt.capacity
                                )),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                            spawn_action_btn(
                                row,
                                "Gabung Regu",
                                UiAction::JoinClanWarTeam(wt.match_id),
                                BtnStyle::Primary,
                                None,
                            );
                        });
                    }
                }
            });
        });

        if clan.create_modal_open {
            spawn_modal_backdrop(page, 540.0, |m| {
                m.spawn((
                    Text::new("Buat Klan Baru"),
                    TextFont {
                        font_size: 24.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                spawn_labeled_input(
                    m,
                    "Nama Klan",
                    TextFieldId::ClanCreateName,
                    &clan.create_name_draft,
                    "Maksimal 16 karakter...",
                    false,
                    focused,
                    Val::Percent(100.0),
                );
                spawn_labeled_input(
                    m,
                    "Pengantar Klan",
                    TextFieldId::ClanCreateIntro,
                    &clan.create_intro_draft,
                    "Misi & deskripsi singkat...",
                    false,
                    focused,
                    Val::Percent(100.0),
                );
                let mk = clan.create_mark;
                m.spawn((
                    Text::new(format!(
                        "Lambang 2-Lapisan: 0x{:08X} (Latar {} / Ikon {})",
                        mk.encode(),
                        mk.back_image,
                        mk.shape_image
                    )),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                m.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|r| {
                    spawn_action_btn(
                        r,
                        "Latar +",
                        UiAction::StepCreateClanMarkBg(1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "Warna Latar +",
                        UiAction::StepCreateClanMarkBgColor(1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "Ikon +",
                        UiAction::StepCreateClanMarkFg(1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "Warna Ikon +",
                        UiAction::StepCreateClanMarkFgColor(1),
                        BtnStyle::Secondary,
                        None,
                    );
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
                        UiAction::OpenCreateClanModal(false),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        acts,
                        "Buat Klan",
                        UiAction::SubmitCreateClan,
                        BtnStyle::Primary,
                        None,
                    );
                });
            });
        }
    });
    let _ = (SEM_AMBER_SOFT, SEM_AMBER);
}
