use bevy::prelude::*;

use crate::state::catalog_data::{
    item_description, item_display_name, rank_name, CLAN_MARK_USER_COLORS, CROSSHAIR_COLORS,
    NICK_COLORS,
};
use crate::state::{
    format_item_term, is_active_battle_buff, is_item_equipped, AccountState, InventoryItem,
    InventoryState, ItemFilter, ItemTab, LobbyPage, LobbyState, UseItemKind, UseItemModalState,
};
use crate::ui::theme::{
    coupon_effect_summary, spawn_action_btn, spawn_badge, spawn_labeled_input,
    spawn_modal_backdrop, spawn_top_nav, BtnStyle, ScrollContainer, TextFieldId, UiAction,
    ACCENT_CYAN, ACCENT_CYAN_SOFT, BG_CARD, BG_CARD_ALT, BG_ROOT, BG_SURFACE, BORDER_ACTIVE,
    BORDER_SUBTLE, SEM_AMBER, SEM_AMBER_SOFT, SEM_GREEN, SEM_GREEN_SOFT, TEXT_MUTED, TEXT_PRIMARY,
};

pub fn build_inventory_screen(
    root: &mut ChildBuilder<'_>,
    account: &AccountState,
    lobby: &LobbyState,
    inventory: &InventoryState,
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
        spawn_top_nav(page, account, lobby, LobbyPage::Inventory, unread_notes);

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
        .with_children(|layout| {
            // Left: Equipped Loadout + Active 1050 Battle Items summary
            layout
                .spawn((
                    Node {
                        width: Val::Px(340.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(10.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    ScrollContainer,
                    BackgroundColor(BG_CARD),
                    BorderColor(BORDER_SUBTLE),
                    BorderRadius::all(Val::Px(12.0)),
                ))
                .with_children(|eq| {
                    eq.spawn((
                        Text::new("Perlengkapan Aktif"),
                        TextFont {
                            font_size: 20.0,
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));
                    for (slot_lbl, id) in [
                        ("Utama", account.equipped_loadout.weapons[0].item_id),
                        ("Pistol", account.equipped_loadout.weapons[1].item_id),
                        ("Pisau", account.equipped_loadout.weapons[2].item_id),
                        ("Granat", account.equipped_loadout.weapons[3].item_id),
                        ("Spesial", account.equipped_loadout.weapons[4].item_id),
                        ("Karakter", account.equipped_loadout.chara.item_id),
                        ("Helm", account.equipped_loadout.parts[0].item_id),
                        ("Topeng", account.equipped_loadout.parts[1].item_id),
                        ("Baret", account.equipped_loadout.beret.item_id),
                    ] {
                        eq.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                justify_content: JustifyContent::SpaceBetween,
                                ..default()
                            },
                            BackgroundColor(BG_SURFACE),
                            BorderColor(BORDER_SUBTLE),
                            BorderRadius::all(Val::Px(6.0)),
                        ))
                        .with_children(|r| {
                            r.spawn((
                                Text::new(slot_lbl),
                                TextFont {
                                    font_size: 14.0,
                                    ..default()
                                },
                                TextColor(TEXT_MUTED),
                            ));
                            r.spawn((
                                Text::new(if id == 0 {
                                    "-".to_string()
                                } else {
                                    item_display_name(id)
                                }),
                                TextFont {
                                    font_size: 14.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                        });
                    }

                    if !inventory.active_battle_items.is_empty() {
                        eq.spawn((
                            Text::new("Buff Pertempuran Aktif (1050)"),
                            TextFont {
                                font_size: 16.0,
                                ..default()
                            },
                            TextColor(SEM_GREEN),
                        ));
                        for b in &inventory.active_battle_items {
                            spawn_badge(
                                eq,
                                format!("✓ Aktif · {} ({})", b.name, b.expires_label),
                                SEM_GREEN_SOFT,
                                SEM_GREEN,
                                TEXT_PRIMARY,
                            );
                        }
                    }
                });

            // Right: Tabs + Search + Sort A-Z + Owned Items Grid
            layout
                .spawn((
                    Node {
                        flex_grow: 1.0,
                        min_width: Val::Px(500.0),
                        height: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(12.0),
                        ..default()
                    },
                ))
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
                            Text::new("Inventaris & Kupon Kustomisasi"),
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
                                (ItemTab::Weapon, "Senjata"),
                                (ItemTab::Chara, "Karakter & Gear"),
                                (ItemTab::Item, "Item & Kupon"),
                            ] {
                                spawn_action_btn(
                                    tabs,
                                    lbl,
                                    UiAction::SetInventoryTab(t),
                                    if inventory.category_tab == t {
                                        BtnStyle::Primary
                                    } else {
                                        BtnStyle::Secondary
                                    },
                                    None,
                                );
                            }
                        });
                    });

                    // Search + Filter + A-Z Sort + Reset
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
                            "Cari Item Inventaris",
                            TextFieldId::InventorySearch,
                            &inventory.search_query,
                            "Cari senjata, baret, kupon...",
                            false,
                            focused,
                            Val::Px(260.0),
                        );
                        for (flt, lbl) in [
                            (ItemFilter::All, "Semua"),
                            (ItemFilter::Maintenance, "Aktif / Buff"),
                            (ItemFilter::Expendable, "Kupon Pakai"),
                        ] {
                            spawn_action_btn(
                                bar,
                                lbl,
                                UiAction::SetInventoryFilter(flt),
                                if inventory.sub_filter == flt {
                                    BtnStyle::Primary
                                } else {
                                    BtnStyle::Secondary
                                },
                                None,
                            );
                        }
                        spawn_action_btn(
                            bar,
                            if inventory.sort_az {
                                "Urut: A-Z"
                            } else {
                                "Urut: Z-A"
                            },
                            UiAction::ToggleInventorySort,
                            BtnStyle::Secondary,
                            None,
                        );
                        spawn_action_btn(
                            bar,
                            "Reset",
                            UiAction::ResetInventoryFilters,
                            BtnStyle::Ghost,
                            None,
                        );
                    });

                    if let Some(fb) = &inventory.feedback {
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

                    let items = filtered_sorted_inventory(inventory);
                    col.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_grow: 1.0,
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            align_content: AlignContent::FlexStart,
                            column_gap: Val::Px(12.0),
                            row_gap: Val::Px(12.0),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        ScrollContainer,
                    ))
                    .with_children(|grid| {
                        if items.is_empty() {
                            grid.spawn((
                                Text::new("Tidak ada item inventaris yang cocok."),
                                TextFont {
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(TEXT_MUTED),
                            ));
                        }
                        for item in items {
                            let name = item_display_name(item.item_id);
                            let desc = item_description(item.item_id);
                            let term = format_item_term(&item);
                            let equipped = is_item_equipped(&account.equipped_loadout, &item);
                            let active_1050 = is_active_battle_buff(&item);
                            let coupon_kind = detect_coupon_kind(item.item_id);
                            let selected = inventory.selected_object_id == Some(item.object_id);

                            grid.spawn((
                                Button,
                                UiAction::SelectInventoryItem(item.object_id),
                                Node {
                                    width: Val::Px(320.0),
                                    padding: UiRect::all(Val::Px(14.0)),
                                    border: UiRect::all(Val::Px(if selected { 2.0 } else { 1.0 })),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(8.0),
                                    ..default()
                                },
                                BackgroundColor(if selected { BG_CARD_ALT } else { BG_CARD }),
                                BorderColor(if selected {
                                    BORDER_ACTIVE
                                } else {
                                    BORDER_SUBTLE
                                }),
                                BorderRadius::all(Val::Px(10.0)),
                            ))
                            .with_children(|card| {
                                card.spawn((
                                    Text::new(name),
                                    TextFont {
                                        font_size: 16.0,
                                        ..default()
                                    },
                                    TextColor(TEXT_PRIMARY),
                                ));
                                card.spawn((
                                    Text::new(desc),
                                    TextFont {
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(TEXT_MUTED),
                                ));
                                card.spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    flex_wrap: FlexWrap::Wrap,
                                    column_gap: Val::Px(6.0),
                                    ..default()
                                })
                                .with_children(|badges| {
                                    if equipped {
                                        spawn_badge(
                                            badges,
                                            "Dipasang",
                                            ACCENT_CYAN_SOFT,
                                            ACCENT_CYAN,
                                            TEXT_PRIMARY,
                                        );
                                    }
                                    if active_1050 {
                                        spawn_badge(
                                            badges,
                                            "✓ Aktif",
                                            SEM_GREEN_SOFT,
                                            SEM_GREEN,
                                            TEXT_PRIMARY,
                                        );
                                    }
                                    spawn_badge(
                                        badges,
                                        term,
                                        SEM_AMBER_SOFT,
                                        SEM_AMBER,
                                        TEXT_PRIMARY,
                                    );
                                });
                                card.spawn(Node {
                                    width: Val::Percent(100.0),
                                    justify_content: JustifyContent::SpaceBetween,
                                    column_gap: Val::Px(8.0),
                                    ..default()
                                })
                                .with_children(|acts| {
                                    spawn_action_btn(
                                        acts,
                                        "Hapus",
                                        UiAction::DeleteInventoryItem(item.object_id),
                                        BtnStyle::Danger,
                                        None,
                                    );
                                    if coupon_kind.is_some() {
                                        spawn_action_btn(
                                            acts,
                                            "Gunakan Kupon",
                                            UiAction::OpenUseCouponModal(item.object_id),
                                            BtnStyle::Primary,
                                            Some(150.0),
                                        );
                                    } else {
                                        let slot = default_equip_slot(item.item_id);
                                        spawn_action_btn(
                                            acts,
                                            if item.item_id >= 1_200_000 {
                                                "Aktifkan (1050)"
                                            } else {
                                                "Pasang"
                                            },
                                            UiAction::EquipInventoryItem(item.object_id, slot),
                                            BtnStyle::Primary,
                                            Some(140.0),
                                        );
                                    }
                                });
                            });
                        }
                    });
                });
        });

        // Full interactive 1052 Coupon Modal + PB Inspector result
        if let Some(modal) = &inventory.use_modal {
            build_use_coupon_modal(page, modal, inventory, focused);
        }
    });
}

fn build_use_coupon_modal(
    parent: &mut ChildBuilder<'_>,
    modal: &UseItemModalState,
    inventory: &InventoryState,
    focused: Option<TextFieldId>,
) {
    spawn_modal_backdrop(parent, 600.0, |m| {
        m.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|hdr| {
            hdr.spawn((
                Text::new(&modal.title),
                TextFont {
                    font_size: 24.0,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
            spawn_action_btn(
                hdr,
                "Tutup",
                UiAction::CloseUseCouponModal,
                BtnStyle::Secondary,
                None,
            );
        });

        m.spawn((
            Text::new(coupon_effect_summary(modal.kind)),
            TextFont {
                font_size: 15.0,
                ..default()
            },
            TextColor(TEXT_MUTED),
        ));

        match modal.kind {
            UseItemKind::ChangeNick | UseItemKind::ChangeClanName | UseItemKind::FakeNick => {
                let lbl = match modal.kind {
                    UseItemKind::ChangeNick => "Nickname Baru",
                    UseItemKind::ChangeClanName => "Nama Klan Baru",
                    _ => "Nickname Samaran Baru",
                };
                spawn_labeled_input(
                    m,
                    lbl,
                    TextFieldId::UseItemText,
                    &modal.text_input,
                    "Minimal 2 karakter...",
                    false,
                    focused,
                    Val::Percent(100.0),
                );
            }
            UseItemKind::FakeRank => {
                m.spawn((
                    Text::new(format!(
                        "Pangkat Samaran Dipilih: Lv.{:02} ({})",
                        modal.fake_rank,
                        rank_name(modal.fake_rank as u32)
                    )),
                    TextFont {
                        font_size: 16.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                m.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|r| {
                    spawn_action_btn(
                        r,
                        "-1 Level",
                        UiAction::StepUseCouponFakeRank(-1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "+1 Level",
                        UiAction::StepUseCouponFakeRank(1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "+5 Level",
                        UiAction::StepUseCouponFakeRank(5),
                        BtnStyle::Secondary,
                        None,
                    );
                });
            }
            UseItemKind::NickColor
            | UseItemKind::CrosshairColor
            | UseItemKind::NickBorderColor
            | UseItemKind::MuzzleFlashColor
            | UseItemKind::ClanNameColor => {
                const COLOR_NAMES: [&str; 11] = [
                    "Putih", "Maroon", "Oranye", "Emas", "Limau", "Hijau Muda",
                    "Hijau Tua", "Cyan", "Biru", "Navy", "Ungu",
                ];
                let rgbs: Vec<[u8; 3]> = match modal.kind {
                    UseItemKind::CrosshairColor => CROSSHAIR_COLORS.to_vec(),
                    UseItemKind::ClanNameColor => {
                        CLAN_MARK_USER_COLORS.iter().map(|c| [c[0], c[1], c[2]]).collect()
                    }
                    _ => NICK_COLORS.to_vec(),
                };
                m.spawn((
                    Text::new("Pilih Warna:"),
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
                .with_children(|swatches| {
                    for (idx, rgb) in rgbs.iter().enumerate() {
                        let sel = modal.color_index == idx as u8;
                        let col = Color::srgb(
                            rgb[0] as f32 / 255.0,
                            rgb[1] as f32 / 255.0,
                            rgb[2] as f32 / 255.0,
                        );
                        let cname = COLOR_NAMES.get(idx).copied().unwrap_or("Warna");
                        swatches
                            .spawn((
                                Button,
                                UiAction::SetUseCouponColor(idx as u8),
                                Node {
                                    min_height: Val::Px(44.0),
                                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                    border: UiRect::all(Val::Px(if sel { 2.5 } else { 1.0 })),
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(if sel { ACCENT_CYAN_SOFT } else { BG_CARD }),
                                BorderColor(if sel { BORDER_ACTIVE } else { BORDER_SUBTLE }),
                                BorderRadius::all(Val::Px(8.0)),
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(cname),
                                    TextFont {
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(col),
                                ));
                            });
                    }
                });
            }
            UseItemKind::ClanMarkPicker => {
                let mk = modal.clan_mark;
                m.spawn((
                    Text::new(format!(
                        "Kode Lambang 2-Lapisan: 0x{:08X}  (Bg {}, Warna Bg {}, Ikon {}, Warna Ikon {})",
                        mk.encode(),
                        mk.back_image,
                        mk.back_color,
                        mk.shape_image,
                        mk.shape_color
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
                    row_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|r| {
                    spawn_action_btn(
                        r,
                        "Bentuk Latar -",
                        UiAction::StepClanMarkBg(-1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "Bentuk Latar +",
                        UiAction::StepClanMarkBg(1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "Warna Latar +",
                        UiAction::StepClanMarkBgColor(1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "Ikon Depan -",
                        UiAction::StepClanMarkFg(-1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "Ikon Depan +",
                        UiAction::StepClanMarkFg(1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "Warna Ikon +",
                        UiAction::StepClanMarkFgColor(1),
                        BtnStyle::Secondary,
                        None,
                    );
                });
            }
            UseItemKind::StatReset => {
                m.spawn((
                    Text::new("Peringatan: Statistik Kill/Death & Menang/Kalah akan direset menjadi 0."),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(SEM_AMBER),
                ));
            }
            UseItemKind::PbInspector => {
                m.spawn((
                    Text::new(format!("Target Slot Room: Slot #{:02}", modal.inspector_slot + 1)),
                    TextFont {
                        font_size: 16.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                m.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|r| {
                    spawn_action_btn(
                        r,
                        "Slot Sebelumnya",
                        UiAction::StepUseCouponInspectorSlot(-1),
                        BtnStyle::Secondary,
                        None,
                    );
                    spawn_action_btn(
                        r,
                        "Slot Berikutnya",
                        UiAction::StepUseCouponInspectorSlot(1),
                        BtnStyle::Secondary,
                        None,
                    );
                });
                if let Some(res) = &inventory.inspector_result {
                    m.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            padding: UiRect::all(Val::Px(12.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(4.0),
                            ..default()
                        },
                        BackgroundColor(BG_CARD),
                        BorderColor(ACCENT_CYAN),
                        BorderRadius::all(Val::Px(8.0)),
                    ))
                    .with_children(|box_node| {
                        box_node.spawn((
                            Text::new(format!(
                                "Hasil Inspeksi Slot #{:02} ({}):",
                                res.target_slot + 1,
                                res.target_nick
                            )),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(ACCENT_CYAN),
                        ));
                        for (idx, lbl) in [
                            (0, "Utama"),
                            (1, "Pistol"),
                            (2, "Pisau"),
                            (3, "Granat"),
                            (4, "Spesial"),
                            (8, "Karakter"),
                            (17, "Baret"),
                        ] {
                            let id = res.blocks[idx].item_id;
                            box_node.spawn((
                                Text::new(format!(
                                    "{lbl}: {}",
                                    if id > 0 {
                                        item_display_name(id)
                                    } else {
                                        "-".to_string()
                                    }
                                )),
                                TextFont {
                                    font_size: 14.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                        }
                    });
                }
            }
        }

        if let Some(fb) = &modal.feedback {
            m.spawn((
                Text::new(fb),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(ACCENT_CYAN),
            ));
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
                UiAction::CloseUseCouponModal,
                BtnStyle::Secondary,
                None,
            );
            spawn_action_btn(
                acts,
                "Gunakan Sekarang (1052)",
                UiAction::ConfirmUseCoupon,
                BtnStyle::Primary,
                Some(220.0),
            );
        });
    });
}

fn filtered_sorted_inventory(inv: &InventoryState) -> Vec<InventoryItem> {
    let q = inv.search_query.trim().to_lowercase();
    let mut rows: Vec<InventoryItem> = inv
        .owned_items
        .iter()
        .filter(|it| match inv.category_tab {
            ItemTab::Weapon => it.item_id < 600_000,
            ItemTab::Chara => (600_000..1_200_000).contains(&it.item_id),
            ItemTab::Item => it.item_id >= 1_200_000,
        })
        .filter(|it| match inv.sub_filter {
            ItemFilter::Maintenance => is_active_battle_buff(it) || it.equip == 2,
            ItemFilter::Expendable => detect_coupon_kind(it.item_id).is_some(),
            _ => true,
        })
        .filter(|it| {
            q.is_empty() || item_display_name(it.item_id).to_lowercase().contains(&q)
        })
        .cloned()
        .collect();

    rows.sort_by(|a, b| {
        let an = item_display_name(a.item_id).to_lowercase();
        let bn = item_display_name(b.item_id).to_lowercase();
        if inv.sort_az {
            an.cmp(&bn)
        } else {
            bn.cmp(&an)
        }
    });
    rows
}

pub fn detect_coupon_kind(item_id: u32) -> Option<UseItemKind> {
    let eff = if item_id > 1_700_000 {
        1_600_000 + (item_id % 1000)
    } else {
        item_id
    };
    match eff {
        1_600_047 | 1_800_047 => Some(UseItemKind::ChangeNick),
        1_600_051 | 1_800_051 => Some(UseItemKind::ChangeClanName),
        1_600_010 | 1_800_010 => Some(UseItemKind::FakeNick),
        1_600_011 | 1_800_011 => Some(UseItemKind::FakeRank),
        1_600_006 | 1_800_006 => Some(UseItemKind::NickColor),
        1_600_014 | 1_800_014 => Some(UseItemKind::CrosshairColor),
        1_600_205 | 1_800_205 => Some(UseItemKind::NickBorderColor),
        1_600_187 | 1_800_187 => Some(UseItemKind::MuzzleFlashColor),
        1_600_005 | 1_800_005 => Some(UseItemKind::ClanNameColor),
        1_600_052 | 1_800_052 => Some(UseItemKind::ClanMarkPicker),
        1_600_007 | 1_800_007 | 1_600_008 | 1_800_008 | 1_600_009 | 1_800_009 => {
            Some(UseItemKind::StatReset)
        }
        1_600_085 | 1_800_085 => Some(UseItemKind::PbInspector),
        _ => None,
    }
}

fn default_equip_slot(item_id: u32) -> u8 {
    match item_id {
        100_000..=299_999 => 0,
        300_000..=399_999 => 1,
        400_000..=499_999 => 2,
        500_000..=599_999 => 3,
        600_000..=699_999 => 8,
        _ => 4,
    }
}
