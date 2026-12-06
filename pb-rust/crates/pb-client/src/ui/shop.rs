use bevy::prelude::*;

use crate::net::asset_resolver::format_id_num;
use crate::state::{
    AccountState, CurrencyFilter, ItemFilter, LobbyPage, LobbyState, ShopCatalogEntry,
    ShopSortMode, ShopState, ShopTab,
};
use crate::ui::theme::{
    spawn_action_btn, spawn_badge, spawn_labeled_input, spawn_modal_backdrop, spawn_top_nav,
    BtnStyle, ScrollContainer, TextFieldId, UiAction, ACCENT_CYAN, ACCENT_CYAN_SOFT, BG_CARD,
    BG_CARD_ALT, BG_ROOT, BG_SURFACE, BORDER_ACTIVE, BORDER_SUBTLE, SEM_AMBER, SEM_AMBER_SOFT,
    SEM_GREEN, SEM_GREEN_SOFT, TEXT_MUTED, TEXT_PRIMARY,
};

pub fn build_shop_screen(
    root: &mut ChildBuilder<'_>,
    account: &AccountState,
    lobby: &LobbyState,
    shop: &ShopState,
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
        spawn_top_nav(page, account, lobby, LobbyPage::Shop, unread_notes);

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
            // Section header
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
                    Text::new("Toko Persenjataan & Perlengkapan"),
                    TextFont {
                        font_size: 28.0,
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
                hdr.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|r| {
                    spawn_badge(
                        r,
                        format!("{} Item Katalog", shop.catalog_entries.len()),
                        ACCENT_CYAN_SOFT,
                        ACCENT_CYAN,
                        TEXT_PRIMARY,
                    );
                    spawn_action_btn(
                        r,
                        "Muat Ulang Toko",
                        UiAction::RefreshShopCatalog,
                        BtnStyle::Secondary,
                        None,
                    );
                });
            });

            // Tabs: Weapon, Chara, Item, Limited (Glacier/Neon), VIP
            col.spawn(Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|tabs| {
                for (tab, lbl) in [
                    (ShopTab::Weapon, "Senjata"),
                    (ShopTab::Chara, "Karakter & Gear"),
                    (ShopTab::Item, "Item & Kupon"),
                    (ShopTab::Limited, "Edisi Glacier & Neon"),
                    (ShopTab::Vip, "Katalog VIP"),
                ] {
                    spawn_action_btn(
                        tabs,
                        lbl,
                        UiAction::SetShopTab(tab),
                        if shop.category_tab == tab {
                            BtnStyle::Primary
                        } else {
                            BtnStyle::Secondary
                        },
                        None,
                    );
                }
            });

            // Search + Sub-filter + Currency + A-Z Sort + Reset before catalog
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
                    "Cari Nama Senjata / Item",
                    TextFieldId::ShopSearch,
                    &shop.search_query,
                    "Ketik nama senjata, karakter, atau kupon...",
                    false,
                    focused,
                    Val::Px(260.0),
                );
                for (cur, lbl) in [
                    (CurrencyFilter::All, "Semua Mata Uang"),
                    (CurrencyFilter::Gold, "Point"),
                    (CurrencyFilter::Cash, "Cash"),
                ] {
                    spawn_action_btn(
                        bar,
                        lbl,
                        UiAction::SetShopCurrency(cur),
                        if shop.currency_filter == cur {
                            BtnStyle::Primary
                        } else {
                            BtnStyle::Secondary
                        },
                        None,
                    );
                }
                if shop.category_tab == ShopTab::Weapon {
                    for (flt, lbl) in [
                        (ItemFilter::All, "Semua"),
                        (ItemFilter::Primary, "Utama"),
                        (ItemFilter::Secondary, "Pistol"),
                        (ItemFilter::Melee, "Pisau"),
                        (ItemFilter::Throw, "Granat"),
                    ] {
                        spawn_action_btn(
                            bar,
                            lbl,
                            UiAction::SetShopSubFilter(flt),
                            if shop.sub_filter == flt {
                                BtnStyle::Primary
                            } else {
                                BtnStyle::Secondary
                            },
                            None,
                        );
                    }
                }
                let sort_lbl = match shop.sort_mode {
                    ShopSortMode::NameAsc => "Urut: A-Z",
                    ShopSortMode::NameDesc => "Urut: Z-A",
                    ShopSortMode::PriceAsc => "Harga Termurah",
                    ShopSortMode::PriceDesc => "Harga Termahal",
                    ShopSortMode::Featured => "Unggulan",
                };
                spawn_action_btn(
                    bar,
                    sort_lbl,
                    UiAction::ToggleShopSort,
                    BtnStyle::Secondary,
                    None,
                );
                spawn_action_btn(
                    bar,
                    "Reset Filter",
                    UiAction::ResetShopFilters,
                    BtnStyle::Ghost,
                    None,
                );
            });

            if let Some(fb) = &shop.feedback {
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

            if shop.category_tab == ShopTab::Vip {
                build_vip_catalog_section(col, lobby);
            } else {
                let entries = filtered_sorted_shop(shop);
                col.spawn((
                    Text::new(format!("Menampilkan {} item (urut deterministik)", entries.len())),
                    TextFont {
                        font_size: 14.0,
                        ..default()
                    },
                    TextColor(TEXT_MUTED),
                ));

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
                    if entries.is_empty() {
                        grid.spawn((
                            Text::new("Tidak ada item toko yang cocok dengan pencarian Anda."),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(TEXT_MUTED),
                        ));
                    }
                    for entry in entries {
                        let selected = shop.selected_good_id == Some(entry.good_id);
                        grid.spawn((
                            Button,
                            UiAction::SelectShopGood(entry.good_id),
                            Node {
                                width: Val::Px(320.0),
                                padding: UiRect::all(Val::Px(14.0)),
                                border: UiRect::all(Val::Px(if selected { 2.0 } else { 1.0 })),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::SpaceBetween,
                                row_gap: Val::Px(8.0),
                                ..default()
                            },
                            BackgroundColor(if selected { BG_CARD_ALT } else { BG_CARD }),
                            BorderColor(if selected { BORDER_ACTIVE } else { BORDER_SUBTLE }),
                            BorderRadius::all(Val::Px(10.0)),
                        ))
                        .with_children(|card| {
                            card.spawn((
                                Text::new(&entry.name),
                                TextFont {
                                    font_size: 16.0,
                                    ..default()
                                },
                                TextColor(TEXT_PRIMARY),
                            ));
                            card.spawn((
                                Text::new(&entry.desc),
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
                                row_gap: Val::Px(4.0),
                                ..default()
                            })
                            .with_children(|badges| {
                                if entry.is_glacier {
                                    spawn_badge(
                                        badges,
                                        "Seri Glacier",
                                        ACCENT_CYAN_SOFT,
                                        ACCENT_CYAN,
                                        TEXT_PRIMARY,
                                    );
                                }
                                if entry.is_neon {
                                    spawn_badge(
                                        badges,
                                        "Seri Neon",
                                        SEM_GREEN_SOFT,
                                        SEM_GREEN,
                                        TEXT_PRIMARY,
                                    );
                                }
                                if entry.ammo_plus_50 {
                                    spawn_badge(
                                        badges,
                                        "Amunisi +50%",
                                        SEM_AMBER_SOFT,
                                        SEM_AMBER,
                                        TEXT_PRIMARY,
                                    );
                                }
                            });

                            let dur_lbl = format_duration(entry.count);
                            let price_lbl = match (entry.price_gold > 0, entry.price_cash > 0) {
                                (true, true) => format!(
                                    "{} Point / {} Cash",
                                    format_id_num(entry.price_gold as u32),
                                    format_id_num(entry.price_cash as u32)
                                ),
                                (true, false) => {
                                    format!("{} Point", format_id_num(entry.price_gold as u32))
                                }
                                (false, true) => {
                                    format!("{} Cash", format_id_num(entry.price_cash as u32))
                                }
                                _ => "Gratis".to_string(),
                            };
                            card.spawn(Node {
                                width: Val::Percent(100.0),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|bot| {
                                bot.spawn((
                                    Text::new(format!("{dur_lbl} · {price_lbl}")),
                                    TextFont {
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(TEXT_PRIMARY),
                                ));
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
                                    "Kirim Hadiah",
                                    UiAction::OpenShopGiftModal(true),
                                    BtnStyle::Secondary,
                                    None,
                                );
                                spawn_action_btn(
                                    acts,
                                    "Beli",
                                    UiAction::OpenShopBuyModal(true),
                                    BtnStyle::Primary,
                                    Some(96.0),
                                );
                            });
                        });
                    }
                });
            }
        });

        if shop.buy_modal_open {
            if let Some(gid) = shop.selected_good_id {
                if let Some(entry) = shop.catalog_entries.iter().find(|e| e.good_id == gid) {
                    spawn_modal_backdrop(page, 480.0, |m| {
                        m.spawn((
                            Text::new(format!("Konfirmasi Pembelian — {}", entry.name)),
                            TextFont {
                                font_size: 22.0,
                                ..default()
                            },
                            TextColor(TEXT_PRIMARY),
                        ));
                        m.spawn((
                            Text::new(format!(
                                "{}\nDurasi: {}{}",
                                entry.desc,
                                format_duration(entry.count),
                                if entry.ammo_plus_50 {
                                    "\nBonus: +50% Kapasitas Amunisi"
                                } else {
                                    ""
                                }
                            )),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(TEXT_MUTED),
                        ));
                        m.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(10.0),
                            ..default()
                        })
                        .with_children(|pay| {
                            if entry.price_gold > 0 {
                                spawn_action_btn(
                                    pay,
                                    format!("Bayar {} Point", format_id_num(entry.price_gold as u32)),
                                    UiAction::SetShopUseCash(false),
                                    if !shop.buy_with_cash {
                                        BtnStyle::Primary
                                    } else {
                                        BtnStyle::Secondary
                                    },
                                    None,
                                );
                            }
                            if entry.price_cash > 0 {
                                spawn_action_btn(
                                    pay,
                                    format!("Bayar {} Cash", format_id_num(entry.price_cash as u32)),
                                    UiAction::SetShopUseCash(true),
                                    if shop.buy_with_cash {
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
                                UiAction::OpenShopBuyModal(false),
                                BtnStyle::Secondary,
                                None,
                            );
                            spawn_action_btn(
                                acts,
                                if shop.busy { "Membeli..." } else { "Konfirmasi Beli" },
                                UiAction::ConfirmShopBuy,
                                BtnStyle::Primary,
                                Some(170.0),
                            );
                        });
                    });
                }
            }
        }

        if shop.gift_modal_open {
            if let Some(gid) = shop.selected_good_id {
                if let Some(entry) = shop.catalog_entries.iter().find(|e| e.good_id == gid) {
                    spawn_modal_backdrop(page, 500.0, |m| {
                        m.spawn((
                            Text::new(format!("Kirim Hadiah — {}", entry.name)),
                            TextFont {
                                font_size: 22.0,
                                ..default()
                            },
                            TextColor(TEXT_PRIMARY),
                        ));
                        spawn_labeled_input(
                            m,
                            "Nickname Penerima",
                            TextFieldId::ShopGiftNick,
                            &shop.gift_target_nick,
                            "Masukkan nickname teman...",
                            false,
                            focused,
                            Val::Percent(100.0),
                        );
                        spawn_labeled_input(
                            m,
                            "Ucapan Hadiah",
                            TextFieldId::ShopGiftMsg,
                            &shop.gift_message,
                            "Semoga suka dengan senjata ini!",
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
                                UiAction::OpenShopGiftModal(false),
                                BtnStyle::Secondary,
                                None,
                            );
                            spawn_action_btn(
                                acts,
                                "Kirim Sekarang",
                                UiAction::ConfirmShopGift,
                                BtnStyle::Primary,
                                Some(160.0),
                            );
                        });
                    });
                }
            }
        }
    });
}

fn build_vip_catalog_section(parent: &mut ChildBuilder<'_>, lobby: &LobbyState) {
    parent.spawn((
        Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(10.0),
            overflow: Overflow::scroll_y(),
            ..default()
        },
        ScrollContainer,
    ))
    .with_children(|list| {
        if let Some(st) = &lobby.private_status {
            for vi in &st.catalog {
                list.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(14.0)),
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
                            "{}  (VIP Tier {}+) — {} Cash",
                            vi.name,
                            vi.min_vip,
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
            list.spawn((
                Text::new("Buka menu Bonus & VIP atau tunggu sinkronisasi katalog VIP."),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(TEXT_MUTED),
            ));
        }
    });
}

fn filtered_sorted_shop(shop: &ShopState) -> Vec<ShopCatalogEntry> {
    let q = shop.search_query.trim().to_lowercase();
    let mut rows: Vec<ShopCatalogEntry> = shop
        .catalog_entries
        .iter()
        .filter(|e| match shop.category_tab {
            ShopTab::Weapon => e.item_id < 600_000,
            ShopTab::Chara => (600_000..1_200_000).contains(&e.item_id),
            ShopTab::Item => e.item_id >= 1_200_000,
            ShopTab::Limited => e.is_glacier || e.is_neon || e.is_limited,
            ShopTab::Vip => true,
        })
        .filter(|e| {
            if shop.category_tab != ShopTab::Weapon {
                return true;
            }
            match shop.sub_filter {
                ItemFilter::All => true,
                ItemFilter::Primary => e.item_id < 200_000 || (200_000..300_000).contains(&e.item_id),
                ItemFilter::Secondary => (300_000..400_000).contains(&e.item_id),
                ItemFilter::Melee => (400_000..500_000).contains(&e.item_id),
                ItemFilter::Throw | ItemFilter::Special => (500_000..600_000).contains(&e.item_id),
                _ => true,
            }
        })
        .filter(|e| match shop.currency_filter {
            CurrencyFilter::All => true,
            CurrencyFilter::Gold => e.price_gold > 0,
            CurrencyFilter::Cash => e.price_cash > 0,
        })
        .filter(|e| {
            q.is_empty()
                || e.name.to_lowercase().contains(&q)
                || e.desc.to_lowercase().contains(&q)
        })
        .cloned()
        .collect();

    rows.sort_by(|a, b| match shop.sort_mode {
        ShopSortMode::NameAsc => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        ShopSortMode::NameDesc => b.name.to_lowercase().cmp(&a.name.to_lowercase()),
        ShopSortMode::PriceAsc => (a.price_gold + a.price_cash).cmp(&(b.price_gold + b.price_cash)),
        ShopSortMode::PriceDesc => (b.price_gold + b.price_cash).cmp(&(a.price_gold + a.price_cash)),
        ShopSortMode::Featured => b
            .is_limited
            .cmp(&a.is_limited)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
    });
    rows
}

fn format_duration(count: u32) -> String {
    if count == 0 {
        "Permanen".to_string()
    } else if count >= 86400 {
        format!("{} Hari", count / 86400)
    } else if count >= 3600 {
        format!("{} Jam", count / 3600)
    } else {
        format!("{count} Unit")
    }
}
