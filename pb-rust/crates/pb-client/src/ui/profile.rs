use bevy::prelude::*;

use crate::net::asset_resolver::format_id_num;
use crate::state::catalog_data::{rank_name, MISSION_CARD_SETS, RANK_EXP, TITLES_44};
use crate::state::{AccountState, LobbyPage, LobbyState, ProfileMissionState, ProfileTab};
use crate::ui::theme::{
    spawn_action_btn, spawn_badge, spawn_top_nav, BtnStyle, ScrollContainer, UiAction, ACCENT_CYAN,
    ACCENT_CYAN_SOFT, BG_CARD, BG_CARD_ALT, BG_ROOT, BG_SURFACE, BORDER_ACTIVE, BORDER_SUBTLE,
    SEM_AMBER, SEM_AMBER_SOFT, SEM_GREEN, SEM_GREEN_SOFT, TEXT_MUTED, TEXT_PRIMARY,
};

pub fn build_profile_screen(
    root: &mut ChildBuilder<'_>,
    account: &AccountState,
    lobby: &LobbyState,
    profile: &ProfileMissionState,
    unread_notes: usize,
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
        spawn_top_nav(page, account, lobby, LobbyPage::Profile, unread_notes);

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
                    Text::new("Profil Prajurit, Kartu Misi & Title"),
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
                .with_children(|tabs| {
                    for (t, lbl) in [
                        (ProfileTab::Stats, "Statistik & Playtime"),
                        (ProfileTab::Missions, "Kartu Misi"),
                        (ProfileTab::Titles, "Pohon Title & Baret"),
                    ] {
                        spawn_action_btn(
                            tabs,
                            lbl,
                            UiAction::SetProfileTab(t),
                            if profile.active_tab == t {
                                BtnStyle::Primary
                            } else {
                                BtnStyle::Secondary
                            },
                            None,
                        );
                    }
                });
            });

            if let Some(fb) = &profile.feedback {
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
                    padding: UiRect::all(Val::Px(16.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(14.0),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                ScrollContainer,
                BackgroundColor(BG_CARD),
                BorderColor(BORDER_SUBTLE),
                BorderRadius::all(Val::Px(12.0)),
            ))
            .with_children(|body| match profile.active_tab {
                ProfileTab::Stats => build_stats_tab(body, account, profile),
                ProfileTab::Missions => build_missions_tab(body, profile),
                ProfileTab::Titles => build_titles_tab(body, account, profile),
            });
        });
    });
}

fn build_stats_tab(
    body: &mut ChildBuilder<'_>,
    account: &AccountState,
    profile: &ProfileMissionState,
) {
    let next_exp = RANK_EXP
        .get((account.rank as usize + 1).min(RANK_EXP.len() - 1))
        .copied()
        .unwrap_or(account.exp);
    body.spawn((
        Node {
            width: Val::Percent(100.0),
            padding: UiRect::all(Val::Px(14.0)),
            border: UiRect::all(Val::Px(1.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            ..default()
        },
        BackgroundColor(BG_SURFACE),
        BorderColor(BORDER_SUBTLE),
        BorderRadius::all(Val::Px(10.0)),
    ))
    .with_children(|summary| {
        summary.spawn((
            Text::new(format!(
                "{} · Lv.{:02} {}",
                account.nickname,
                account.rank,
                rank_name(account.rank)
            )),
            TextFont {
                font_size: 22.0,
                ..default()
            },
            TextColor(TEXT_PRIMARY),
        ));
        summary.spawn((
            Text::new(format!(
                "EXP Saat Ini: {} / {} untuk naik pangkat",
                format_id_num(account.exp as u32),
                format_id_num(next_exp as u32)
            )),
            TextFont {
                font_size: 15.0,
                ..default()
            },
            TextColor(TEXT_MUTED),
        ));
    });

    // Playtime Reward
    body.spawn((
        Node {
            width: Val::Percent(100.0),
            padding: UiRect::all(Val::Px(14.0)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            flex_wrap: FlexWrap::Wrap,
            row_gap: Val::Px(8.0),
            ..default()
        },
        BackgroundColor(BG_SURFACE),
        BorderColor(ACCENT_CYAN),
        BorderRadius::all(Val::Px(10.0)),
    ))
    .with_children(|pt| {
        pt.spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|info| {
            info.spawn((
                Text::new(format!(
                    "Hadiah Waktu Bermain: {}/{} Menit",
                    profile.playtime.minutes_played, profile.playtime.target_minutes
                )),
                TextFont {
                    font_size: 16.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
            info.spawn((
                Text::new(format!("Hadiah: {}", profile.playtime.reward_label)),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(TEXT_MUTED),
            ));
        });
        spawn_action_btn(
            pt,
            if profile.playtime.claimed {
                "Sudah Diklaim"
            } else if profile.playtime.claimable {
                "Klaim Hadiah"
            } else {
                "Periksa Progres"
            },
            UiAction::ClaimPlaytimeReward,
            if profile.playtime.claimable && !profile.playtime.claimed {
                BtnStyle::Primary
            } else {
                BtnStyle::Secondary
            },
            None,
        );
    });

    // Record comparison: Total vs Season
    for (title, rec) in [
        ("Rekor Total Keseluruhan", &profile.total),
        ("Rekor Musim Ini", &profile.season),
    ] {
        let kd = if rec.kills + rec.deaths > 0 {
            (rec.kills as f32 * 100.0) / (rec.kills + rec.deaths) as f32
        } else {
            0.0
        };
        let hs = if rec.kills > 0 {
            (rec.headshots as f32 * 100.0) / rec.kills as f32
        } else {
            0.0
        };
        body.spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(14.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(BG_SURFACE),
            BorderColor(BORDER_SUBTLE),
            BorderRadius::all(Val::Px(10.0)),
        ))
        .with_children(|box_node| {
            box_node.spawn((
                Text::new(title),
                TextFont {
                    font_size: 18.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
            box_node.spawn((
                Text::new(format!(
                    "Pertandingan: {}  |  Menang: {}  |  Kalah: {}  |  Seri: {}",
                    rec.matches, rec.wins, rec.loses, rec.draws
                )),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
            box_node.spawn((
                Text::new(format!(
                    "Kill: {}  |  Death: {}  |  K/D: {:.1}%  |  Headshot: {} ({:.1}%)",
                    rec.kills, rec.deaths, kd, rec.headshots, hs
                )),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(TEXT_MUTED),
            ));
        });
    }
}

fn build_missions_tab(body: &mut ChildBuilder<'_>, profile: &ProfileMissionState) {
    body.spawn((
        Text::new(format!(
            "Medali Anda — Pita: {}  |  Lencana: {}  |  Medali: {}  |  Master Medal: {}",
            profile.ribbon, profile.ensign, profile.medal, profile.master_medal
        )),
        TextFont {
            font_size: 15.0,
            ..default()
        },
        TextColor(ACCENT_CYAN),
    ));

    body.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(10.0),
        row_gap: Val::Px(10.0),
        ..default()
    })
    .with_children(|slots| {
        for i in 0..4u8 {
            let slot = &profile.mission_slots[i as usize];
            let active = profile.active_mission_slot == i;
            let set_name = MISSION_CARD_SETS
                .iter()
                .find(|s| s.set_id == slot.set_id)
                .map(|s| s.name)
                .unwrap_or("Slot Kosong");
            slots
                .spawn((
                    Node {
                        width: Val::Px(320.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        border: UiRect::all(Val::Px(if active { 2.0 } else { 1.0 })),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        ..default()
                    },
                    BackgroundColor(if active { ACCENT_CYAN_SOFT } else { BG_SURFACE }),
                    BorderColor(if active { BORDER_ACTIVE } else { BORDER_SUBTLE }),
                    BorderRadius::all(Val::Px(10.0)),
                ))
                .with_children(|c| {
                    c.spawn((
                        Text::new(format!("Slot Misi #{}: {set_name}", i + 1)),
                        TextFont {
                            font_size: 16.0,
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));
                    if slot.set_id > 0 {
                        let card_idx = (slot.current_card as usize).min(9);
                        let flags = slot.flags[card_idx];
                        let done_cnt = (0..4).filter(|t| ((flags >> (t * 4)) & 0xf) == 0xf).count();
                        c.spawn((
                            Text::new(format!(
                                "Kartu {}/10 · Tugas Selesai {done_cnt}/4",
                                card_idx + 1
                            )),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(TEXT_MUTED),
                        ));
                    }
                    c.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|btns| {
                        spawn_action_btn(
                            btns,
                            if active { "Aktif" } else { "Aktifkan" },
                            UiAction::SelectMissionSlot(i),
                            if active {
                                BtnStyle::Primary
                            } else {
                                BtnStyle::Secondary
                            },
                            None,
                        );
                        if slot.set_id > 0 {
                            spawn_action_btn(
                                btns,
                                "Hapus Kartu",
                                UiAction::DeleteMissionCardSet(i),
                                BtnStyle::Danger,
                                None,
                            );
                        }
                    });
                });
        }
    });

    body.spawn((
        Text::new("Beli Set Kartu Misi Baru"),
        TextFont {
            font_size: 18.0,
            ..default()
        },
        TextColor(TEXT_PRIMARY),
    ));
    body.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(10.0),
        row_gap: Val::Px(10.0),
        ..default()
    })
    .with_children(|sets| {
        for s in MISSION_CARD_SETS {
            sets.spawn((
                Node {
                    width: Val::Px(280.0),
                    padding: UiRect::all(Val::Px(12.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    ..default()
                },
                BackgroundColor(BG_SURFACE),
                BorderColor(BORDER_SUBTLE),
                BorderRadius::all(Val::Px(8.0)),
            ))
            .with_children(|c| {
                c.spawn((
                    Text::new(s.name),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                c.spawn((
                    Text::new(format!("Harga: {} Point", format_id_num(s.price_gold))),
                    TextFont {
                        font_size: 14.0,
                        ..default()
                    },
                    TextColor(TEXT_MUTED),
                ));
                spawn_action_btn(
                    c,
                    "Beli Set Misi",
                    UiAction::BuyMissionCardSet(s.set_id),
                    BtnStyle::Primary,
                    None,
                );
            });
        }
    });
}

fn build_titles_tab(
    body: &mut ChildBuilder<'_>,
    account: &AccountState,
    profile: &ProfileMissionState,
) {
    // Equipped 3 Title slots
    body.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(10.0),
        row_gap: Val::Px(10.0),
        ..default()
    })
    .with_children(|slots| {
        for s in 0..3u8 {
            let unlocked = s < profile.unlocked_title_slots;
            let eq_id = profile.equipped_titles[s as usize];
            let title_name = if eq_id == 0 {
                "Kosong"
            } else {
                TITLES_44
                    .iter()
                    .find(|t| t.id == eq_id)
                    .map(|t| t.name)
                    .unwrap_or("Title")
            };
            let selected = profile.selected_title_slot == s;
            spawn_action_btn(
                slots,
                if unlocked {
                    format!("Slot {}: {}", s + 1, title_name)
                } else {
                    format!("Slot {} (Terkunci)", s + 1)
                },
                UiAction::SelectTitleSlot(s),
                if selected {
                    BtnStyle::Primary
                } else {
                    BtnStyle::Secondary
                },
                Some(230.0),
            );
        }
    });

    // Selected Title Inspector
    if let Some(t) = TITLES_44
        .iter()
        .find(|t| t.id == profile.selected_title_id)
    {
        let owned = profile.has_title(t.id);
        let can_rank = account.rank >= t.req_rank;
        let can_medals = profile.ribbon >= t.ribbon
            && profile.ensign >= t.ensign
            && profile.medal >= t.medal
            && profile.master_medal >= t.master;
        body.spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(14.0)),
                border: UiRect::all(Val::Px(1.5)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(BG_SURFACE),
            BorderColor(BORDER_ACTIVE),
            BorderRadius::all(Val::Px(10.0)),
        ))
        .with_children(|card| {
            card.spawn((
                Text::new(format!("#{}  {}", t.id, t.name)),
                TextFont {
                    font_size: 20.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
            card.spawn((
                Text::new(format!("Efek (+): {}  |  Penalti (-): {}", t.plus_desc, t.minus_desc)),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(ACCENT_CYAN),
            ));
            card.spawn((
                Text::new(format!(
                    "Syarat: Pangkat {} · Pita {} · Lencana {} · Medali {} · Master {}",
                    rank_name(t.req_rank),
                    t.ribbon,
                    t.ensign,
                    t.medal,
                    t.master
                )),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(if can_rank && can_medals {
                    SEM_GREEN
                } else {
                    TEXT_MUTED
                }),
            ));
            card.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|acts| {
                if !owned {
                    spawn_action_btn(
                        acts,
                        "Ambil Title",
                        UiAction::AcquireTitle(t.id),
                        BtnStyle::Primary,
                        None,
                    );
                } else {
                    spawn_action_btn(
                        acts,
                        format!("Pasang di Slot {}", profile.selected_title_slot + 1),
                        UiAction::EquipTitle,
                        BtnStyle::Primary,
                        None,
                    );
                    spawn_action_btn(
                        acts,
                        "Lepas dari Slot",
                        UiAction::ReleaseTitle,
                        BtnStyle::Danger,
                        None,
                    );
                }
            });
        });
    }

    // All 44 Titles Grid
    body.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(8.0),
        row_gap: Val::Px(8.0),
        ..default()
    })
    .with_children(|grid| {
        for t in TITLES_44 {
            let owned = profile.has_title(t.id);
            let equipped = profile.equipped_titles.contains(&t.id);
            let sel = profile.selected_title_id == t.id;
            grid.spawn((
                Button,
                UiAction::SelectTitle(t.id),
                Node {
                    width: Val::Px(220.0),
                    padding: UiRect::all(Val::Px(10.0)),
                    border: UiRect::all(Val::Px(if sel { 2.0 } else { 1.0 })),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    ..default()
                },
                BackgroundColor(if sel {
                    ACCENT_CYAN_SOFT
                } else if owned {
                    BG_CARD_ALT
                } else {
                    BG_SURFACE
                }),
                BorderColor(if sel {
                    BORDER_ACTIVE
                } else if owned {
                    SEM_GREEN
                } else {
                    BORDER_SUBTLE
                }),
                BorderRadius::all(Val::Px(8.0)),
            ))
            .with_children(|c| {
                c.spawn((
                    Text::new(format!("#{} {}", t.id, t.name)),
                    TextFont {
                        font_size: 14.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                if equipped {
                    spawn_badge(c, "Terpasang", ACCENT_CYAN_SOFT, ACCENT_CYAN, TEXT_PRIMARY);
                } else if owned {
                    spawn_badge(c, "Dimiliki", SEM_GREEN_SOFT, SEM_GREEN, TEXT_PRIMARY);
                } else {
                    spawn_badge(c, "Terkunci", SEM_AMBER_SOFT, SEM_AMBER, TEXT_PRIMARY);
                }
            });
        }
    });
}
