use crate::combat::weapons::WeaponDbRes;
use crate::state::catalog_data::{
    is_interactive_use_item, item_description, item_display_name,
    mission_set_name, rank_name, title_def, CLAN_MARK_USER_COLORS, MISSION_CARD_SETS, NICK_COLORS,
    TITLES_44,
};
use crate::state::{
    AccountState, ClanMarkParts, ClanState, ClanTab, CurrencyFilter, GraphicsHudSettings,
    GraphicsQuality, InventoryState, ItemFilter, ItemTab, LobbyPage, LobbyState, PrivateHubTab,
    ProfileMissionState, ProfileTab, SettingsTab, ShopSortMode, ShopState, ShopTab, SocialState,
    SocialTab, UseItemKind,
};
use crate::ui::inventory::detect_coupon_kind;
use crate::ui_dom::helpers::{
    coupon_kind_label, esc_html, filtered_inventory_items, filtered_shop_entries, fmt_int,
    item_tier_tag_and_style, rank_icon_html, render_item_icon_html, render_item_stats_card_html,
    title_icon_html, DomIconCatalog,
};
use crate::ui_dom::shell::{render_bottom_nav_html, render_toast_html, render_topbar_html};

pub fn render_clan_mark_svg(mark: ClanMarkParts, size: u32) -> String {
    let bg_c = CLAN_MARK_USER_COLORS
        .get((mark.back_color as usize).min(10))
        .copied()
        .unwrap_or([30, 64, 175, 255]);
    let sh_c = CLAN_MARK_USER_COLORS
        .get((mark.shape_color as usize).min(10))
        .copied()
        .unwrap_or([250, 204, 21, 255]);
    let bg_css = format!("rgb({},{},{})", bg_c[0], bg_c[1], bg_c[2]);
    let sh_css = format!("rgb({},{},{})", sh_c[0], sh_c[1], sh_c[2]);
    let emblem_num = mark.shape_image.max(1);
    format!(
        r#"<svg width="{size}" height="{size}" viewBox="0 0 64 64" style="border-radius:8px;border:1px solid rgba(148,179,200,0.35);flex-shrink:0;">
  <rect x="2" y="2" width="60" height="60" rx="10" fill="{bg_css}" fill-opacity="0.9"/>
  <path d="M32 8 L54 18 V35 C54 47 44 55 32 58 C20 55 10 47 10 35 V18 Z" fill="none" stroke="{sh_css}" stroke-width="4"/>
  <circle cx="32" cy="31" r="11" fill="{sh_css}" fill-opacity="0.22" stroke="{sh_css}" stroke-width="2.5"/>
  <text x="32" y="36" text-anchor="middle" fill="{sh_css}" font-size="14" font-weight="900" font-family="sans-serif">{emblem_num}</text>
</svg>"#
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_shop_html(
    account: &AccountState,
    lobby: &LobbyState,
    shop: &ShopState,
    weapon_db: &WeaponDbRes,
    icons: &DomIconCatalog,
    unread_notes: usize,
) -> String {
    let topbar = render_topbar_html(account, lobby, LobbyPage::Shop, unread_notes);
    let bottom_nav = render_bottom_nav_html(LobbyPage::Shop);
    let toast = render_toast_html(lobby);

    let tab_btn = |t: ShopTab, val: &str, lbl: &str| -> String {
        let cls = if shop.category_tab == t {
            "neon-pill active"
        } else {
            "neon-pill"
        };
        format!(r#"<button type="button" class="{cls}" data-act="shop_tab" data-val="{val}">{lbl}</button>"#)
    };
    let sub_btn = |f: ItemFilter, val: &str, lbl: &str| -> String {
        let cls = if shop.sub_filter == f {
            "neon-pill active"
        } else {
            "neon-pill"
        };
        format!(r#"<button type="button" class="{cls}" data-act="shop_sub" data-val="{val}">{lbl}</button>"#)
    };
    let cur_btn = |c: CurrencyFilter, val: &str, lbl: &str| -> String {
        let cls = if shop.currency_filter == c {
            "neon-pill active"
        } else {
            "neon-pill"
        };
        format!(r#"<button type="button" class="{cls}" data-act="shop_curr" data-val="{val}">{lbl}</button>"#)
    };

    let filtered = filtered_shop_entries(shop);
    let total_found = filtered.len();
    let sel_entry = shop
        .selected_good_id
        .and_then(|gid| filtered.iter().find(|e| e.good_id == gid))
        .or_else(|| filtered.first())
        .cloned();

    let cards_html = if filtered.is_empty() {
        r#"<div style="grid-column:1/-1;text-align:center;padding:32px;color:var(--neon-muted);">Item tidak ditemukan.</div>"#.to_string()
    } else {
        filtered
            .iter()
            .take(60)
            .map(|e| {
                let active = sel_entry.as_ref().is_some_and(|s| s.good_id == e.good_id);
                let (tier_tag, tier_style) = item_tier_tag_and_style(e.item_id);
                let active_cls = if active { " selected" } else { "" };
                let ico = render_item_icon_html(icons, e.item_id, 132, 54);
                let price_html = match (e.price_gold > 0, e.price_cash > 0) {
                    (true, true) => format!(
                        r#"<span class="neon-gold">🪙 {}</span> · <span class="neon-cash">💎 {}</span>"#,
                        fmt_int(e.price_gold as i64),
                        fmt_int(e.price_cash as i64)
                    ),
                    (true, false) => format!(
                        r#"<span class="neon-gold">🪙 {}</span>"#,
                        fmt_int(e.price_gold as i64)
                    ),
                    _ => format!(
                        r#"<span class="neon-cash">💎 {}</span>"#,
                        fmt_int(e.price_cash.max(100) as i64)
                    ),
                };
                let extra_pad = if tier_tag.is_empty() { "" } else { "padding-top:24px;" };
                format!(
                    r#"<div class="neon-item-card neon-shop-card{active_cls}" style="{tier_style};{extra_pad}cursor:pointer;" data-act="shop_select" data-val="{gid}">
  {tier_tag}
  <div class="neon-shop-card-top">
    <strong class="neon-shop-item-name">{name}</strong>
  </div>
  <div class="neon-item-iconbox">{ico}</div>
  <div class="neon-shop-card-foot">
    <span class="neon-shop-price neon-num">{price_html}</span>
  </div>
</div>"#,
                    gid = e.good_id,
                    name = esc_html(&e.name),
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let (showroom_bottom, shop_foot) = if let Some(s) = &sel_entry {
        let stats = render_item_stats_card_html(
            s.item_id,
            &s.desc,
            if s.is_glacier {
                r#"<span class="neon-glacier-tag" style="position:static;">❄ GLACIER</span>"#
            } else if s.is_neon {
                r#"<span class="neon-series-tag" style="position:static;">⚡ NEON</span>"#
            } else {
                ""
            },
            weapon_db,
        );
        let buy_gold_btn = if s.price_gold > 0 {
            format!(
                r#"<button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-act="shop_buy_gold" data-val="{gid}">Beli 🪙 {g}</button>"#,
                gid = s.good_id,
                g = fmt_int(s.price_gold as i64)
            )
        } else {
            String::new()
        };
        let buy_cash_btn = if s.price_cash > 0 {
            format!(
                r#"<button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-act="shop_buy_cash" data-val="{gid}">Beli 💎 {c}</button>"#,
                gid = s.good_id,
                c = fmt_int(s.price_cash as i64)
            )
        } else {
            String::new()
        };
        let foot = format!(
            r#"<div class="neon-inv-foot neon-shop-foot">
  <div style="min-width:0;flex:1;">
    <strong style="font-size:13.5px;font-weight:900;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">{name}</strong>
    <div style="font-size:11.5px;color:var(--neon-muted);">{desc}</div>
  </div>
  <div style="display:flex;gap:6px;flex-wrap:wrap;">
    {buy_gold_btn}
    {buy_cash_btn}
    <button type="button" class="neon-btn neon-btn-sm" data-act="shop_open_gift">Hadiah</button>
  </div>
</div>"#,
            name = esc_html(&s.name),
            desc = esc_html(&s.desc),
        );
        (stats, foot)
    } else {
        (
            String::new(),
            r#"<div class="neon-inv-foot neon-shop-foot"><span style="font-size:12px;color:var(--neon-muted);">Pilih item untuk melihat detail &amp; membeli</span></div>"#.to_string(),
        )
    };

    let sort_lbl = match shop.sort_mode {
        ShopSortMode::NameAsc => "Urutan: A - Z",
        ShopSortMode::NameDesc => "Urutan: Z - A",
        ShopSortMode::PriceAsc => "Harga Termurah",
        ShopSortMode::PriceDesc => "Harga Termahal",
        ShopSortMode::Featured => "Unggulan Seri",
    };

    let gift_modal = if shop.gift_modal_open {
        format!(
            r#"<div class="neon-backdrop">
  <div class="neon-modal" style="width:min(420px,92vw);padding:20px;display:flex;flex-direction:column;gap:10px;">
    <h3 style="margin:0;color:#fff;">Kirim Hadiah</h3>
    <label style="font-size:12px;color:var(--neon-muted);">Nickname Penerima</label>
    <input class="neon-input" type="text" value="{nick}" data-bind="gift_nick" placeholder="Nickname teman..." />
    <label style="font-size:12px;color:var(--neon-muted);">Pesan Hadiah</label>
    <input class="neon-input" type="text" value="{msg}" data-bind="gift_msg" placeholder="Semoga suka!" />
    <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:8px;">
      <button type="button" class="neon-btn" data-act="shop_close_gift">Batal</button>
      <button type="button" class="neon-btn neon-btn-primary" data-act="shop_submit_gift">Kirim Sekarang</button>
    </div>
  </div>
</div>"#,
            nick = esc_html(&shop.gift_target_nick),
            msg = esc_html(&shop.gift_message),
        )
    } else {
        String::new()
    };

    let sub_pills = if shop.category_tab == ShopTab::Chara {
        format!(
            "{}{}{}{}{}{}",
            sub_btn(ItemFilter::All, "all", "Semua"),
            sub_btn(ItemFilter::Chara, "chara", "Karakter"),
            sub_btn(ItemFilter::Head, "head", "Helm"),
            sub_btn(ItemFilter::Face, "face", "Topeng"),
            sub_btn(ItemFilter::Beret, "beret", "Baret"),
            sub_btn(ItemFilter::Parts, "parts", "Aksesori"),
        )
    } else {
        format!(
            "{}{}{}{}{}{}",
            sub_btn(ItemFilter::All, "all", "Semua"),
            sub_btn(ItemFilter::Primary, "primary", "Utama"),
            sub_btn(ItemFilter::Secondary, "secondary", "Pistol"),
            sub_btn(ItemFilter::Melee, "melee", "Pisau"),
            sub_btn(ItemFilter::Throw, "throw", "Granat"),
            sub_btn(ItemFilter::Special, "special", "Spesial"),
        )
    };

    format!(
        r#"<div class="neon-root has-3d-canvas">
  {topbar}
  <main class="neon-main">
    <div class="neon-lobby-grid neon-shop-grid">
      <div class="neon-showroom-col">
        <div class="neon-showroom-top">
          <button type="button" class="neon-back-chip" data-act="nav" data-val="main">‹ Kembali</button>
        </div>
        <div class="neon-chara-drag-zone" title="Preview 3D Showroom Aktif"></div>
        <div class="neon-showroom-bottom">{showroom_bottom}</div>
      </div>

      <div class="neon-panel neon-scroll-panel neon-shop-panel">
        <div class="neon-shop-head">
          <div class="neon-shop-head-left">
            <h2 class="neon-section-title neon-shop-title">Toko</h2>
            <div class="neon-pills neon-shop-tabs">
              {t_lim}{t_wpn}{t_chr}{t_itm}
            </div>
          </div>
          <div class="neon-shop-head-right">
            <div class="neon-search-wrap neon-shop-search">
              <span class="neon-search-ico">🔍</span>
              <input class="neon-input" type="text" placeholder="Cari senjata / item..." value="{sq}" data-bind="shop_search" />
            </div>
            <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm neon-shop-vip-btn" data-act="open_private" title="Buka VIP &amp; Edisi Terbatas">★ VIP</button>
            <button type="button" class="neon-btn neon-btn-sm" data-act="nav" data-val="main" title="Kembali ke Lobby">↩</button>
          </div>
        </div>

        <div class="neon-shop-subbar">
          <div class="neon-pills neon-shop-subpills">
            {sub_pills}
          </div>
          <div class="neon-shop-controls">
            <div class="neon-pills neon-shop-curr">
              {c_all}{c_gold}{c_cash}
            </div>
            <button type="button" class="neon-btn neon-btn-sm neon-shop-sort" data-act="shop_cycle_sort">{sort_lbl}</button>
            <button type="button" class="neon-btn neon-btn-sm neon-shop-reset" data-act="shop_reset">Reset</button>
            <span class="neon-shop-count neon-num">{total_found} item</span>
          </div>
        </div>

        <div class="neon-card-grid neon-shop-cards">
          {cards_html}
        </div>
        {shop_foot}
      </div>
    </div>
  </main>
  {bottom_nav}
  {gift_modal}
  {toast}
</div>"#,
        t_lim = tab_btn(ShopTab::Limited, "limited", "⭐ Limited & Hot"),
        t_wpn = tab_btn(ShopTab::Weapon, "weapon", "Senjata"),
        t_chr = tab_btn(ShopTab::Chara, "chara", "Karakter"),
        t_itm = tab_btn(ShopTab::Item, "item", "Item"),
        sq = esc_html(&shop.search_query),
        c_all = cur_btn(CurrencyFilter::All, "all", "Semua"),
        c_gold = cur_btn(CurrencyFilter::Gold, "gold", "🪙 Gold"),
        c_cash = cur_btn(CurrencyFilter::Cash, "cash", "💎 Cash"),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_inventory_html(
    account: &AccountState,
    lobby: &LobbyState,
    inv: &InventoryState,
    weapon_db: &WeaponDbRes,
    icons: &DomIconCatalog,
    unread_notes: usize,
) -> String {
    let topbar = render_topbar_html(account, lobby, LobbyPage::Inventory, unread_notes);
    let bottom_nav = render_bottom_nav_html(LobbyPage::Inventory);
    let toast = render_toast_html(lobby);

    let eq_strip = [
        ("Utama", account.equipped_primary),
        ("Sekunder", account.equipped_secondary),
        ("Jarak Dekat", account.equipped_melee),
        ("Granat", account.equipped_grenade),
        ("Spesial", account.equipped_special),
    ]
    .iter()
    .enumerate()
    .map(|(idx, (lbl, wid))| {
        let ico = render_item_icon_html(icons, *wid, 90, 32);
        let nm = esc_html(&item_display_name(*wid));
        format!(
            r#"<div class="neon-inv-slot">
  <div class="neon-inv-slot-lbl">{lbl} (#{n})</div>
  <div class="neon-inv-slot-ico">{ico}</div>
  <div style="font-size:11px;color:#E8F1F8;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">{nm}</div>
</div>"#,
            n = idx + 1
        )
    })
    .collect::<Vec<_>>()
    .join("");

    let tab_btn = |t: ItemTab, val: &str, lbl: &str| -> String {
        let cls = if inv.category_tab == t {
            "neon-pill active"
        } else {
            "neon-pill"
        };
        format!(r#"<button type="button" class="{cls}" data-act="inv_tab" data-val="{val}">{lbl}</button>"#)
    };

    let items = filtered_inventory_items(inv);
    let total_owned = items.len();
    let sel_item = inv
        .selected_object_id
        .and_then(|oid| items.iter().find(|it| it.object_id == oid))
        .or_else(|| items.first())
        .cloned();

    let cards_html = if items.is_empty() {
        r#"<div class="neon-panel" style="padding:24px;grid-column:1/-1;text-align:center;color:var(--neon-muted);">Tas kosong di kategori ini. Beli senjata atau item di Toko terlebih dahulu.</div>"#.to_string()
    } else {
        items
            .iter()
            .take(80)
            .map(|it| {
                let active = sel_item.as_ref().is_some_and(|s| s.object_id == it.object_id);
                let active_cls = if active { " active" } else { "" };
                let (tier_tag, tier_style) = item_tier_tag_and_style(it.item_id);
                let ico = render_item_icon_html(icons, it.item_id, 130, 50);
                let nm = esc_html(&item_display_name(it.item_id));
                let eq_badge = if it.equip == 2
                    || it.item_id == account.equipped_primary
                    || it.item_id == account.equipped_secondary
                    || it.item_id == account.equipped_melee
                    || it.item_id == account.equipped_grenade
                    || it.item_id == account.equipped_special
                {
                    r#"<span class="neon-inv-eq-lbl">TERPASANG</span>"#
                } else {
                    ""
                };
                let extra_pad = if tier_tag.is_empty() { "" } else { "padding-top:24px;" };
                format!(
                    r#"<div class="neon-item-card neon-shop-card{active_cls}" style="{tier_style};{extra_pad}cursor:pointer;" data-act="inv_select" data-val="{oid}">
  {tier_tag}
  <div class="neon-shop-card-top">
    <strong class="neon-shop-item-name">{nm}</strong>
  </div>
  <div class="neon-item-iconbox">{ico}</div>
  <div class="neon-inv-card-foot">
    {eq_badge}
    <span class="neon-num" style="font-size:11px;color:var(--neon-muted);">Qty: {cnt}</span>
  </div>
</div>"#,
                    oid = it.object_id,
                    cnt = it.count,
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let (showroom_bottom, inv_foot) = if let Some(s) = &sel_item {
        let stats = render_item_stats_card_html(
            s.item_id,
            &item_description(s.item_id),
            "",
            weapon_db,
        );
        let is_coupon = is_interactive_use_item(s.item_id) || detect_coupon_kind(s.item_id).is_some();
        let primary_btn = if is_coupon {
            format!(
                r#"<button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-act="inv_use_coupon" data-val="{oid}">Gunakan Kupon</button>"#,
                oid = s.object_id
            )
        } else {
            format!(
                r#"<button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-act="inv_equip" data-val="{oid}">Pasang</button>"#,
                oid = s.object_id
            )
        };
        let foot = format!(
            r#"<div class="neon-inv-foot">
  <div style="min-width:0;flex:1;">
    <strong style="font-size:13.5px;font-weight:900;color:#fff;">{nm}</strong>
    <div style="font-size:11.5px;color:var(--neon-muted);">{desc}</div>
  </div>
  <div style="display:flex;gap:8px;">
    {primary_btn}
    <button type="button" class="neon-btn neon-btn-danger neon-btn-sm" data-act="inv_delete" data-val="{oid}">Hapus</button>
  </div>
</div>"#,
            nm = esc_html(&item_display_name(s.item_id)),
            desc = esc_html(&item_description(s.item_id)),
            oid = s.object_id,
        );
        (stats, foot)
    } else {
        (
            String::new(),
            r#"<div class="neon-inv-foot"><span style="font-size:12px;color:var(--neon-muted);">Pilih item di inventori untuk memasang atau menggunakannya.</span></div>"#.to_string(),
        )
    };

    let coupon_modal = if let Some(m) = &inv.use_modal {
        render_coupon_modal(m)
    } else {
        String::new()
    };

    let sort_lbl = if inv.sort_az { "Urutan: A - Z" } else { "Urutan: Z - A" };
    let red_cls = if inv.team_preview == 0 { "neon-pill active-orange" } else { "neon-pill" };
    let blue_cls = if inv.team_preview == 1 { "neon-pill active" } else { "neon-pill" };

    format!(
        r#"<div class="neon-root has-3d-canvas">
  {topbar}
  <main class="neon-main">
    <div class="neon-lobby-grid neon-inv-grid neon-shop-grid">
      <div class="neon-showroom-col">
        <div class="neon-showroom-top">
          <button type="button" class="neon-back-chip" data-act="nav" data-val="main">‹ Kembali</button>
          <div class="neon-pills">
            <button type="button" class="{red_cls}" style="min-height:28px;padding:0 8px;font-size:11px;" data-act="preview_team" data-val="0">Oranye</button>
            <button type="button" class="{blue_cls}" style="min-height:28px;padding:0 8px;font-size:11px;" data-act="preview_team" data-val="1">Biru</button>
          </div>
        </div>
        <div class="neon-chara-drag-zone" title="Preview 3D Showroom Aktif"></div>
        <div class="neon-showroom-bottom">{showroom_bottom}</div>
      </div>

      <div class="neon-panel neon-scroll-panel neon-shop-panel neon-inv-panel">
        <div class="neon-inv-slots">{eq_strip}</div>

        <div class="neon-shop-head">
          <div class="neon-shop-head-left">
            <h2 class="neon-section-title neon-shop-title">Inventaris</h2>
            <div class="neon-pills neon-shop-tabs">
              {t_wpn}{t_chr}{t_itm}
            </div>
          </div>
          <div class="neon-shop-head-right">
            <div class="neon-search-wrap neon-shop-search">
              <span class="neon-search-ico">🔍</span>
              <input class="neon-input" type="text" placeholder="Cari di inventori..." value="{sq}" data-bind="inv_search" />
            </div>
            <button type="button" class="neon-btn neon-btn-sm" data-act="inv_toggle_sort">{sort_lbl}</button>
            <span class="neon-shop-count neon-num">{total_owned} item</span>
          </div>
        </div>

        <div class="neon-card-grid neon-shop-cards">
          {cards_html}
        </div>
        {inv_foot}
      </div>
    </div>
  </main>
  {bottom_nav}
  {coupon_modal}
  {toast}
</div>"#,
        t_wpn = tab_btn(ItemTab::Weapon, "weapon", "Senjata"),
        t_chr = tab_btn(ItemTab::Chara, "chara", "Karakter"),
        t_itm = tab_btn(ItemTab::Item, "item", "Item"),
        sq = esc_html(&inv.search_query),
    )
}

fn render_coupon_modal(m: &crate::state::UseItemModalState) -> String {
    let kind_lbl = coupon_kind_label(m.kind);
    let body = match m.kind {
        UseItemKind::ChangeNick | UseItemKind::ChangeClanName | UseItemKind::FakeNick => format!(
            r#"<label style="font-size:12px;color:var(--neon-muted);">Masukkan Nama Baru ({kind_lbl})</label>
<input class="neon-input" type="text" value="{v}" data-bind="coupon_text" placeholder="Ketik nama baru..." />"#,
            v = esc_html(&m.text_input)
        ),
        UseItemKind::FakeRank => format!(
            r#"<label style="font-size:12px;color:var(--neon-muted);">Index Pangkat Samaran (0-55)</label>
<input class="neon-input" type="number" min="0" max="55" value="{r}" data-bind="coupon_rank" />"#,
            r = m.fake_rank
        ),
        UseItemKind::NickColor
        | UseItemKind::CrosshairColor
        | UseItemKind::NickBorderColor
        | UseItemKind::MuzzleFlashColor
        | UseItemKind::ClanNameColor => {
            let swatches = NICK_COLORS
                .iter()
                .enumerate()
                .map(|(i, rgb)| {
                    let active = if m.color_index as usize == i {
                        "border:2px solid #22E5F5;transform:scale(1.1);"
                    } else {
                        "border:1px solid rgba(255,255,255,0.25);"
                    };
                    format!(
                        r#"<button type="button" style="width:32px;height:32px;border-radius:6px;background:rgb({},{},{});{active};cursor:pointer;" data-act="coupon_color" data-val="{i}"></button>"#,
                        rgb[0], rgb[1], rgb[2]
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!(r#"<div style="display:flex;gap:8px;flex-wrap:wrap;">{swatches}</div>"#)
        }
        UseItemKind::ClanMarkPicker => format!(
            r#"<div style="display:flex;gap:14px;align-items:center;">
  {svg}
  <div style="font-size:12px;color:var(--neon-muted);">Latar #{bi} · Ikon #{si}</div>
</div>"#,
            svg = render_clan_mark_svg(m.clan_mark, 64),
            bi = m.clan_mark.back_image,
            si = m.clan_mark.shape_image,
        ),
        UseItemKind::StatReset => {
            r#"<p style="font-size:13px;color:var(--neon-muted);margin:0;">Statistik akan direset sesuai jenis kupon ini. Tindakan tidak dapat dibatalkan.</p>"#.to_string()
        }
        UseItemKind::PbInspector => format!(
            r#"<label style="font-size:12px;color:var(--neon-muted);">Slot Target Room (0-15)</label>
<input class="neon-input" type="number" min="0" max="15" value="{s}" data-bind="coupon_slot" />"#,
            s = m.inspector_slot
        ),
    };
    let fb = m
        .feedback
        .as_deref()
        .map(|s| format!(r#"<div style="font-size:12px;color:var(--neon-cyan);">{}</div>"#, esc_html(s)))
        .unwrap_or_default();

    format!(
        r#"<div class="neon-backdrop">
  <div class="neon-modal" style="width:min(440px,92vw);padding:20px;display:flex;flex-direction:column;gap:12px;">
    <h3 style="margin:0;color:#fff;">{title}</h3>
    {body}
    {fb}
    <div style="display:flex;justify-content:flex-end;gap:8px;">
      <button type="button" class="neon-btn" data-act="coupon_close">Batal</button>
      <button type="button" class="neon-btn neon-btn-primary" data-act="coupon_apply">Gunakan</button>
    </div>
  </div>
</div>"#,
        title = esc_html(&m.title),
    )
}

pub fn render_clan_html(
    account: &AccountState,
    lobby: &LobbyState,
    clan: &ClanState,
    unread_notes: usize,
) -> String {
    let topbar = render_topbar_html(account, lobby, LobbyPage::Clan, unread_notes);
    let bottom_nav = render_bottom_nav_html(LobbyPage::Clan);
    let toast = render_toast_html(lobby);

    let tab_btn = |t: ClanTab, val: &str, lbl: &str| -> String {
        let cls = if clan.active_tab == t {
            "neon-pbth-nav-btn active"
        } else {
            "neon-pbth-nav-btn"
        };
        format!(r#"<button type="button" class="{cls}" data-act="clan_tab" data-val="{val}">{lbl}</button>"#)
    };

    let body = match clan.active_tab {
        ClanTab::Info => {
            if let Some(inf) = &clan.info {
                let mark = ClanMarkParts::decode(inf.logo).unwrap_or_default();
                let svg = render_clan_mark_svg(mark, 72);
                format!(
                    r#"<div class="neon-panel" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
  <div style="display:flex;gap:14px;align-items:center;">
    {svg}
    <div>
      <h3 style="margin:0;color:#fff;font-size:20px;">{name}</h3>
      <div style="font-size:13px;color:var(--neon-muted);">Ketua: {owner} · Anggota: {m}/{max} · Peringkat #{rk}</div>
      <div style="font-size:13px;color:var(--neon-cyan);margin-top:4px;">Skor: {pts} · {w} Menang / {l} Kalah</div>
    </div>
  </div>
  <div class="neon-panel" style="padding:12px;">
    <strong style="font-size:12px;color:var(--neon-muted);">PENGUMUMAN KLAN</strong>
    <p style="margin:6px 0 0;font-size:13px;">{news}</p>
  </div>
  <div class="neon-panel" style="padding:12px;">
    <strong style="font-size:12px;color:var(--neon-muted);">PROFIL KLAN</strong>
    <p style="margin:6px 0 0;font-size:13px;">{intro}</p>
  </div>
  <div>
    <button type="button" class="neon-btn" style="color:#FCA5A5;" data-act="clan_leave">Keluar dari Klan</button>
  </div>
</div>"#,
                    name = esc_html(&inf.name),
                    owner = esc_html(&inf.owner_nick),
                    m = inf.members,
                    max = inf.max_players,
                    rk = inf.clan_rank,
                    pts = inf.points,
                    w = inf.wins,
                    l = inf.loses,
                    news = esc_html(if inf.news.is_empty() { "-" } else { &inf.news }),
                    intro = esc_html(if inf.info.is_empty() { "-" } else { &inf.info }),
                )
            } else {
                r#"<div class="neon-panel" style="padding:20px;display:flex;flex-direction:column;gap:12px;">
  <h3 style="margin:0;color:#fff;">Kamu Belum Bergabung dengan Klan</h3>
  <p style="margin:0;color:var(--neon-muted);font-size:13px;">Cari klan aktif di tab Daftar Klan atau dirikan klan baru bersama timmu.</p>
  <div style="display:flex;gap:10px;">
    <button type="button" class="neon-btn neon-btn-primary" data-act="clan_open_create">Buat Klan Baru</button>
    <button type="button" class="neon-btn" data-act="clan_tab" data-val="browser">Cari Klan</button>
  </div>
</div>"#.to_string()
            }
        }
        ClanTab::Members => {
            let rows = clan
                .members
                .iter()
                .map(|m| {
                    format!(
                        r#"<tr><td>{ico}</td><td><strong>{nick}</strong></td><td class="num">{w}M / {l}K</td></tr>"#,
                        ico = rank_icon_html(m.rank as u32, 20),
                        nick = esc_html(&m.nick),
                        w = m.wins,
                        l = m.loses,
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!(
                r#"<div class="neon-table-scroll"><table class="neon-table"><thead><tr><th>Rank</th><th>Anggota</th><th class="num">Rekor</th></tr></thead><tbody>{rows}</tbody></table></div>"#
            )
        }
        ClanTab::Browser => {
            let q = clan.browser_search.trim().to_ascii_lowercase();
            let cards = clan
                .browser_list
                .iter()
                .filter(|c| q.is_empty() || c.name.to_ascii_lowercase().contains(&q))
                .map(|c| {
                    let svg = render_clan_mark_svg(ClanMarkParts::decode(c.logo).unwrap_or_default(), 46);
                    format!(
                        r#"<div class="neon-panel" style="padding:12px;display:flex;align-items:center;justify-content:space-between;gap:10px;">
  <div style="display:flex;align-items:center;gap:10px;">{svg}<div><strong style="color:#fff;">{name}</strong><div style="font-size:12px;color:var(--neon-muted);">{info}</div></div></div>
  <button type="button" class="neon-btn neon-btn-primary" data-act="clan_join" data-val="{id}">Gabung</button>
</div>"#,
                        id = c.id,
                        name = esc_html(&c.name),
                        info = esc_html(&c.info),
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!(
                r#"<div style="display:flex;flex-direction:column;gap:10px;">
  <div style="display:flex;gap:8px;"><input class="neon-input" type="text" placeholder="Cari nama klan..." value="{q_val}" data-bind="clan_browser_search" /><button type="button" class="neon-btn" data-act="clan_refresh_list">Segarkan</button></div>
  {cards}
</div>"#,
                q_val = esc_html(&clan.browser_search),
            )
        }
        ClanTab::Applicants => {
            let rows = clan
                .applicants
                .iter()
                .map(|a| {
                    format!(
                        r#"<div class="neon-panel" style="padding:12px;display:flex;justify-content:space-between;align-items:center;">
  <div><strong>{nick}</strong> · <span style="font-size:12px;color:var(--neon-muted);">{txt}</span></div>
  <div style="display:flex;gap:6px;">
    <button type="button" class="neon-btn neon-btn-primary" data-act="clan_accept" data-val="{pid}">Terima</button>
    <button type="button" class="neon-btn" data-act="clan_deny" data-val="{pid}">Tolak</button>
  </div>
</div>"#,
                        nick = esc_html(&a.nick),
                        txt = esc_html(&a.text),
                        pid = a.player_id
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            if rows.is_empty() {
                r#"<div class="neon-panel" style="padding:18px;color:var(--neon-muted);">Belum ada pelamar masuk.</div>"#.to_string()
            } else {
                rows
            }
        }
        ClanTab::Chat => {
            let msgs = clan
                .chat_log
                .iter()
                .rev()
                .take(30)
                .rev()
                .map(|c| {
                    format!(
                        r#"<div style="font-size:13px;"><strong>{}:</strong> {}</div>"#,
                        esc_html(&c.sender),
                        esc_html(&c.text)
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!(
                r#"<div class="neon-panel" style="padding:12px;display:flex;flex-direction:column;gap:10px;height:100%;">
  <div style="flex:1;overflow-y:auto;">{msgs}</div>
  <div style="display:flex;gap:8px;">
    <input class="neon-input" type="text" placeholder="Chat klan..." value="{d}" data-bind="clan_chat" data-enter="clan_send_chat" />
    <button type="button" class="neon-btn neon-btn-primary" data-act="clan_send_chat">Kirim</button>
  </div>
</div>"#,
                d = esc_html(&clan.chat_draft)
            )
        }
        ClanTab::ClanWar => {
            let teams = clan
                .war_teams
                .iter()
                .map(|t| {
                    format!(
                        r#"<div class="neon-panel" style="padding:10px;display:flex;justify-content:space-between;align-items:center;">
  <span>Skuad #{id} ({c}/{cap})</span>
  <button type="button" class="neon-btn" data-act="clan_war_join" data-val="{id}">Gabung</button>
</div>"#,
                        id = t.match_id,
                        c = t.count,
                        cap = t.capacity,
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!(
                r#"<div style="display:flex;flex-direction:column;gap:10px;">
  <div style="display:flex;gap:8px;">
    <button type="button" class="neon-btn neon-btn-primary" data-act="clan_war_create">Buat Tim War 4v4</button>
    <button type="button" class="neon-btn" data-act="clan_war_start">Mulai Matchmaking</button>
    <button type="button" class="neon-btn" data-act="clan_war_refresh">Segarkan</button>
  </div>
  {teams}
</div>"#
            )
        }
        ClanTab::BestPlayers => {
            r#"<div class="neon-panel" style="padding:18px;color:var(--neon-muted);">Statistik MVP Klan akan diperbarui setelah pertandingan klan selesai.</div>"#.to_string()
        }
    };

    let create_modal = if clan.create_modal_open {
        format!(
            r#"<div class="neon-backdrop">
  <div class="neon-modal" style="width:min(440px,92vw);padding:20px;display:flex;flex-direction:column;gap:10px;">
    <h3 style="margin:0;color:#fff;">Buat Klan Baru</h3>
    <div style="display:flex;gap:12px;align-items:center;">
      {svg}
      <div style="flex:1;"><label style="font-size:12px;color:var(--neon-muted);">Nama Klan</label><input class="neon-input" type="text" value="{nm}" data-bind="clan_create_name" /></div>
    </div>
    <label style="font-size:12px;color:var(--neon-muted);">Deskripsi Klan</label>
    <input class="neon-input" type="text" value="{intro}" data-bind="clan_create_intro" />
    <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:8px;">
      <button type="button" class="neon-btn" data-act="clan_close_create">Batal</button>
      <button type="button" class="neon-btn neon-btn-primary" data-act="clan_submit_create">Buat Klan</button>
    </div>
  </div>
</div>"#,
            svg = render_clan_mark_svg(clan.create_mark, 54),
            nm = esc_html(&clan.create_name_draft),
            intro = esc_html(&clan.create_intro_draft),
        )
    } else {
        String::new()
    };

    format!(
        r#"<div class="neon-root has-3d-canvas">
  {topbar}
  <main class="neon-main">
    <section class="neon-panel neon-pbth-panel" style="height:100%;padding:14px 16px;display:flex;flex-direction:column;">
      <div class="neon-pbth-head">
        <div style="display:flex;align-items:center;gap:10px;">
          <h2 class="neon-section-title" style="font-size:20px;">KLAN</h2>
          <span class="neon-pbth-crumb">Markas Komunitas &amp; Clan War</span>
        </div>
        <button type="button" class="neon-btn" data-act="clan_open_create">+ Buat Klan</button>
      </div>
      <div class="neon-pbth-shell">
        <aside class="neon-pbth-side">
          <div class="neon-pbth-nav">
            {b_info}{b_mem}{b_bro}{b_app}{b_cht}{b_war}
          </div>
        </aside>
        <div class="neon-pbth-body">{body}</div>
      </div>
    </section>
  </main>
  {bottom_nav}
  {create_modal}
  {toast}
</div>"#,
        b_info = tab_btn(ClanTab::Info, "info", "Profil Klan"),
        b_mem = tab_btn(ClanTab::Members, "members", "Anggota"),
        b_bro = tab_btn(ClanTab::Browser, "browser", "Daftar Klan"),
        b_app = tab_btn(ClanTab::Applicants, "applicants", "Pelamar"),
        b_cht = tab_btn(ClanTab::Chat, "chat", "Chat Klan"),
        b_war = tab_btn(ClanTab::ClanWar, "war", "Clan War"),
    )
}

pub fn render_profile_html(
    account: &AccountState,
    lobby: &LobbyState,
    profile: &ProfileMissionState,
    unread_notes: usize,
) -> String {
    let topbar = render_topbar_html(account, lobby, LobbyPage::Profile, unread_notes);
    let bottom_nav = render_bottom_nav_html(LobbyPage::Profile);
    let toast = render_toast_html(lobby);

    let tab_btn = |t: ProfileTab, val: &str, lbl: &str| -> String {
        let cls = if profile.active_tab == t {
            "neon-pbth-nav-btn active"
        } else {
            "neon-pbth-nav-btn"
        };
        format!(r#"<button type="button" class="{cls}" data-act="prof_tab" data-val="{val}">{lbl}</button>"#)
    };

    let body = match profile.active_tab {
        ProfileTab::Stats => {
            let s = &profile.season;
            let t = &profile.total;
            format!(
                r#"<div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:12px;">
  <div class="neon-panel" style="padding:14px;">
    <strong style="color:#fff;">Statistik Musim Ini</strong>
    <div style="margin-top:8px;font-size:13px;line-height:1.8;">
      Match: <strong class="neon-num">{sm}</strong> ({sw}M / {sl}K)<br/>
      Kill / Mati: <strong class="neon-num">{sk} / {sd}</strong><br/>
      Headshot: <strong class="neon-num">{shs}</strong> · MVP: <strong class="neon-num">{smvp}</strong>
    </div>
  </div>
  <div class="neon-panel" style="padding:14px;">
    <strong style="color:#fff;">Statistik Sepanjang Masa</strong>
    <div style="margin-top:8px;font-size:13px;line-height:1.8;">
      Match: <strong class="neon-num">{tm}</strong> ({tw}M / {tl}K)<br/>
      Kill / Mati: <strong class="neon-num">{tk} / {td}</strong><br/>
      Headshot: <strong class="neon-num">{ths}</strong> · Medal Master: <strong class="neon-num">{mm}</strong>
    </div>
  </div>
</div>"#,
                sm = s.matches,
                sw = s.wins,
                sl = s.loses,
                sk = s.kills,
                sd = s.deaths,
                shs = s.headshots,
                smvp = s.mvp,
                tm = t.matches,
                tw = t.wins,
                tl = t.loses,
                tk = t.kills,
                td = t.deaths,
                ths = t.headshots,
                mm = profile.master_medal,
            )
        }
        ProfileTab::Missions => {
            let slots = profile
                .mission_slots
                .iter()
                .enumerate()
                .map(|(i, sl)| {
                    let active = profile.active_mission_slot == i as u8;
                    let nm = if sl.set_id == 0 {
                        "Slot Kosong".to_string()
                    } else {
                        mission_set_name(sl.set_id).to_string()
                    };
                    format!(
                        r#"<div class="neon-panel" style="padding:12px;display:flex;justify-content:space-between;align-items:center;{b}">
  <div><strong>Slot #{n} · {nm}</strong><div style="font-size:12px;color:var(--neon-muted);">Kartu #{c}</div></div>
  <div style="display:flex;gap:6px;">
    <button type="button" class="neon-btn neon-btn-primary" data-act="mission_select_slot" data-val="{i}">Aktifkan</button>
    <button type="button" class="neon-btn" data-act="mission_delete_slot" data-val="{i}">Hapus</button>
  </div>
</div>"#,
                        n = i + 1,
                        c = sl.current_card + 1,
                        b = if active { "border-color:var(--neon-cyan);" } else { "" },
                    )
                })
                .collect::<Vec<_>>()
                .join("");

            let sets = MISSION_CARD_SETS
                .iter()
                .map(|m| {
                    format!(
                        r#"<div class="neon-panel" style="padding:10px;display:flex;justify-content:space-between;align-items:center;">
  <div><strong style="font-size:13px;">{nm}</strong><div style="font-size:11px;color:var(--neon-muted);">{cat} · Min {rk}</div></div>
  <button type="button" class="neon-btn" data-act="mission_buy_set" data-val="{sid}">Beli ({p} G)</button>
</div>"#,
                        nm = esc_html(m.name),
                        cat = esc_html(m.category),
                        rk = esc_html(rank_name(m.min_rank)),
                        sid = m.set_id,
                        p = fmt_int(m.price_gold as i64),
                    )
                })
                .collect::<Vec<_>>()
                .join("");

            format!(r#"<div style="display:flex;flex-direction:column;gap:12px;">{slots}<h4 style="margin:6px 0 0;">Beli Kartu Misi Baru</h4><div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(240px,1fr));gap:8px;">{sets}</div></div>"#)
        }
        ProfileTab::Titles => {
            let cards = TITLES_44
                .iter()
                .map(|t| {
                    let owned = profile.has_title(t.id);
                    let equipped = profile.equipped_titles.contains(&t.id);
                    let sel = profile.selected_title_id == t.id;
                    let ico = title_icon_html(t.id, 38, t.set_idx, t.name);
                    let border = if equipped {
                        "border-color:#22C55E;"
                    } else if sel {
                        "border-color:var(--neon-cyan);"
                    } else {
                        ""
                    };
                    let act_btn = if equipped {
                        format!(r#"<button type="button" class="neon-btn" data-act="title_release" data-val="{id}">Lepas</button>"#, id = t.id)
                    } else if owned {
                        format!(r#"<button type="button" class="neon-btn neon-btn-primary" data-act="title_equip" data-val="{id}">Pasang</button>"#, id = t.id)
                    } else {
                        format!(r#"<button type="button" class="neon-btn" data-act="title_acquire" data-val="{id}">Buka Gelar</button>"#, id = t.id)
                    };
                    format!(
                        r#"<div class="neon-panel" style="padding:10px;display:flex;align-items:center;justify-content:space-between;gap:8px;{border}">
  <div style="display:flex;align-items:center;gap:8px;min-width:0;">
    {ico}
    <div>
      <strong style="font-size:13px;color:#fff;">{nm}</strong>
      <div style="font-size:11px;color:var(--neon-cyan);">{plus}</div>
      <div style="font-size:11px;color:var(--neon-muted);">Efek (-): {minus}</div>
    </div>
  </div>
  {act_btn}
</div>"#,
                        nm = esc_html(t.name),
                        plus = esc_html(t.plus_desc),
                        minus = esc_html(t.minus_desc),
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!(
                r#"<div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(290px,1fr));gap:8px;">{cards}</div>"#
            )
        }
    };

    let sel_title = title_def(profile.selected_title_id)
        .map(|d| d.name)
        .unwrap_or("Gelar");

    format!(
        r#"<div class="neon-root has-3d-canvas">
  {topbar}
  <main class="neon-main">
    <section class="neon-panel neon-pbth-panel" style="height:100%;padding:14px 16px;display:flex;flex-direction:column;">
      <div class="neon-pbth-head">
        <div style="display:flex;align-items:center;gap:10px;">
          <h2 class="neon-section-title" style="font-size:20px;">PROFIL &amp; GELAR</h2>
          <span class="neon-pbth-crumb">{sel_title}</span>
        </div>
        <div style="font-size:12px;color:var(--neon-muted);" class="neon-num">
          Ribbon: {rb} · Ensign: {en} · Medal: {md} · Master: {mm}
        </div>
      </div>
      <div class="neon-pbth-shell">
        <aside class="neon-pbth-side">
          <div class="neon-pbth-nav">
            {b_st}{b_ms}{b_tt}
          </div>
        </aside>
        <div class="neon-pbth-body">{body}</div>
      </div>
    </section>
  </main>
  {bottom_nav}
  {toast}
</div>"#,
        rb = profile.ribbon,
        en = profile.ensign,
        md = profile.medal,
        mm = profile.master_medal,
        b_st = tab_btn(ProfileTab::Stats, "stats", "Rekor Tempur"),
        b_ms = tab_btn(ProfileTab::Missions, "missions", "Kartu Misi"),
        b_tt = tab_btn(ProfileTab::Titles, "titles", "44 Pohon Gelar"),
    )
}

pub fn render_social_modal_html(social: &SocialState) -> String {
    let tab_btn = |t: SocialTab, val: &str, lbl: &str| -> String {
        let cls = if social.active_tab == t {
            "neon-pill active"
        } else {
            "neon-pill"
        };
        format!(r#"<button type="button" class="{cls}" data-act="social_tab" data-val="{val}">{lbl}</button>"#)
    };

    let body = match social.active_tab {
        SocialTab::Friends | SocialTab::Requests => {
            let rows = social
                .friends
                .iter()
                .map(|f| {
                    let is_req = f.state_code() == 2;
                    let act = if is_req {
                        format!(r#"<button type="button" class="neon-btn neon-btn-primary" data-act="friend_accept" data-val="{}">Terima</button>"#, f.list_index)
                    } else {
                        format!(r#"<button type="button" class="neon-btn" style="color:#FCA5A5;" data-act="friend_delete" data-val="{}">Hapus</button>"#, f.list_index)
                    };
                    format!(
                        r#"<div class="neon-panel" style="padding:10px;display:flex;justify-content:space-between;align-items:center;">
  <div><strong>{}</strong> · <span style="font-size:12px;color:var(--neon-muted);">{}</span></div>
  {act}
</div>"#,
                        esc_html(&f.nick),
                        esc_html(rank_name(f.rank as u32)),
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!(
                r#"<div style="display:flex;gap:8px;margin-bottom:10px;">
  <input class="neon-input" type="text" placeholder="Tambah teman via nickname..." value="{n}" data-bind="social_add_nick" />
  <button type="button" class="neon-btn neon-btn-primary" data-act="friend_invite">Undang</button>
</div>
{rows}"#,
                n = esc_html(&social.add_friend_nick),
            )
        }
        SocialTab::Notes => {
            let notes = social
                .notes
                .iter()
                .map(|n| {
                    format!(
                        r#"<div class="neon-panel" style="padding:10px;display:flex;justify-content:space-between;align-items:center;">
  <div><strong>Dari {}:</strong> <span style="font-size:13px;">{}</span></div>
  <button type="button" class="neon-btn" data-act="note_delete" data-val="{}">Hapus</button>
</div>"#,
                        esc_html(&n.sender),
                        esc_html(&n.text),
                        n.id,
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!(
                r#"<div class="neon-panel" style="padding:10px;margin-bottom:10px;display:flex;flex-direction:column;gap:8px;">
  <input class="neon-input" type="text" placeholder="Nickname tujuan..." value="{to}" data-bind="note_to" />
  <div style="display:flex;gap:8px;">
    <input class="neon-input" type="text" placeholder="Tulis pesan..." value="{txt}" data-bind="note_text" />
    <button type="button" class="neon-btn neon-btn-primary" data-act="note_send">Kirim</button>
  </div>
</div>
{notes}"#,
                to = esc_html(&social.note_to_nick),
                txt = esc_html(&social.note_text),
            )
        }
    };

    format!(
        r#"<div class="neon-backdrop">
  <div class="neon-modal" style="width:min(560px,94vw);max-height:86vh;padding:20px;display:flex;flex-direction:column;gap:12px;">
    <div style="display:flex;justify-content:space-between;align-items:center;">
      <h3 style="margin:0;color:#fff;">Teman &amp; Pesan</h3>
      <button type="button" class="neon-btn" data-act="close_social">Tutup</button>
    </div>
    <div style="display:flex;gap:6px;">
      {t1}{t2}{t3}
    </div>
    <div style="overflow-y:auto;display:flex;flex-direction:column;gap:8px;">{body}</div>
  </div>
</div>"#,
        t1 = tab_btn(SocialTab::Friends, "friends", "Daftar Teman"),
        t2 = tab_btn(SocialTab::Requests, "requests", "Permintaan"),
        t3 = tab_btn(SocialTab::Notes, "notes", "Kotak Pesan"),
    )
}

pub fn render_private_hub_modal_html(lobby: &LobbyState) -> String {
    let tab_btn = |t: PrivateHubTab, val: &str, lbl: &str| -> String {
        let cls = if lobby.private_hub_tab == t {
            "neon-pill active"
        } else {
            "neon-pill"
        };
        format!(r#"<button type="button" class="{cls}" data-act="priv_tab" data-val="{val}">{lbl}</button>"#)
    };

    let body = match lobby.private_hub_tab {
        PrivateHubTab::Bonus => {
            let daily_txt = lobby
                .private_status
                .as_ref()
                .map(|s| format!("+{} Gold / +{} Cash", s.daily_bonus.gold, s.daily_bonus.cash))
                .unwrap_or_else(|| "Klaim Hadiah Harian".to_string());
            format!(
                r#"<div style="display:flex;flex-direction:column;gap:10px;">
  <div class="neon-panel" style="padding:12px;display:flex;justify-content:space-between;align-items:center;">
    <div><strong>Login Bonus Harian</strong><div style="font-size:12px;color:var(--neon-muted);">{daily_txt}</div></div>
    <button type="button" class="neon-btn neon-btn-primary" data-act="claim_daily">Klaim Harian</button>
  </div>
  <div class="neon-panel" style="padding:12px;display:flex;justify-content:space-between;align-items:center;">
    <div><strong>Free Coin &amp; Cash Instan</strong><div style="font-size:12px;color:var(--neon-muted);">Isi ulang gratis untuk uji coba</div></div>
    <button type="button" class="neon-btn neon-btn-primary" data-act="claim_freecoin">Klaim Coin</button>
  </div>
  <div class="neon-panel" style="padding:12px;display:flex;gap:8px;align-items:center;">
    <input class="neon-input" type="text" placeholder="Masukkan kode redeem (mis. NEONWELCOME)..." value="{code}" data-bind="redeem_code" />
    <button type="button" class="neon-btn neon-btn-primary" data-act="submit_redeem">Tukar Kode</button>
  </div>
</div>"#,
                code = esc_html(&lobby.redeem_code_draft),
            )
        }
        PrivateHubTab::Vip => r#"<div style="display:grid;grid-template-columns:repeat(3,1fr);gap:10px;">
  <div class="neon-panel" style="padding:12px;"><strong>VIP Bronze (Tier 1)</strong><p style="font-size:12px;color:var(--neon-muted);">+25% Bonus EXP &amp; Gold</p><button type="button" class="neon-btn neon-btn-primary" style="width:100%;" data-act="buy_vip_tier" data-val="1">Aktifkan Tier 1</button></div>
  <div class="neon-panel" style="padding:12px;"><strong>VIP Silver (Tier 2)</strong><p style="font-size:12px;color:var(--neon-muted);">+50% EXP &amp; Akses Glacier</p><button type="button" class="neon-btn neon-btn-primary" style="width:100%;" data-act="buy_vip_tier" data-val="2">Aktifkan Tier 2</button></div>
  <div class="neon-panel" style="padding:12px;"><strong>VIP Gold (Tier 3)</strong><p style="font-size:12px;color:var(--neon-muted);">+100% EXP &amp; Semua Item</p><button type="button" class="neon-btn neon-btn-primary" style="width:100%;" data-act="buy_vip_tier" data-val="3">Aktifkan Tier 3</button></div>
</div>"#.to_string(),
        PrivateHubTab::VipCatalog => {
            if let Some(st) = &lobby.private_status {
                let items = st
                    .catalog
                    .iter()
                    .map(|v| {
                        format!(
                            r#"<div class="neon-panel" style="padding:10px;display:flex;justify-content:space-between;align-items:center;">
  <div><strong>{}</strong> · <span style="font-size:12px;color:var(--neon-muted);">{} Hari · {} Cash</span></div>
  <button type="button" class="neon-btn neon-btn-primary" data-act="buy_vip_item" data-val="{}">Beli</button>
</div>"#,
                            esc_html(&v.name),
                            v.days,
                            fmt_int(v.cash as i64),
                            v.item_id
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("");
                let medals = st
                    .medal_catalog
                    .iter()
                    .map(|m| {
                        format!(
                            r#"<div class="neon-panel" style="padding:10px;display:flex;justify-content:space-between;align-items:center;">
  <div><strong>{}</strong> · <span style="font-size:12px;color:var(--neon-muted);">{}</span></div>
  <button type="button" class="neon-btn" data-act="buy_medals" data-val="{}">Beli ({} Cash)</button>
</div>"#,
                            esc_html(&m.name),
                            esc_html(&m.note),
                            esc_html(&m.id),
                            fmt_int(m.cash as i64),
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("");
                format!(r#"<div style="display:flex;flex-direction:column;gap:8px;">{items}{medals}</div>"#)
            } else {
                r#"<div style="color:var(--neon-muted);">Memuat katalog VIP...</div>"#.to_string()
            }
        }
        PrivateHubTab::Reports => format!(
            r#"<div style="display:flex;flex-direction:column;gap:8px;">
  <input class="neon-input" type="text" placeholder="Target player / judul bug..." value="{tgt}" data-bind="report_target" />
  <input class="neon-input" type="text" placeholder="Deskripsi laporan..." value="{desc}" data-bind="report_desc" />
  <button type="button" class="neon-btn neon-btn-primary" data-act="submit_report">Kirim Laporan</button>
</div>"#,
            tgt = esc_html(&lobby.report_target_nick),
            desc = esc_html(&lobby.report_description),
        ),
    };

    format!(
        r#"<div class="neon-backdrop">
  <div class="neon-modal" style="width:min(660px,94vw);max-height:86vh;padding:20px;display:flex;flex-direction:column;gap:12px;">
    <div style="display:flex;justify-content:space-between;align-items:center;">
      <h3 style="margin:0;color:#fff;">VIP &amp; Bonus Private Hub</h3>
      <button type="button" class="neon-btn" data-act="close_private">Tutup</button>
    </div>
    <div style="display:flex;gap:6px;flex-wrap:wrap;">
      {t1}{t2}{t3}{t4}
    </div>
    <div style="overflow-y:auto;">{body}</div>
  </div>
</div>"#,
        t1 = tab_btn(PrivateHubTab::Bonus, "bonus", "Bonus & Redeem"),
        t2 = tab_btn(PrivateHubTab::Vip, "vip", "Upgrade VIP"),
        t3 = tab_btn(PrivateHubTab::VipCatalog, "catalog", "Katalog VIP & Medal"),
        t4 = tab_btn(PrivateHubTab::Reports, "reports", "Lapor Bug"),
    )
}

pub fn render_settings_modal_html(settings: &GraphicsHudSettings) -> String {
    let tab_btn = |t: SettingsTab, val: &str, lbl: &str| -> String {
        let cls = if settings.settings_tab == t {
            "neon-pill active"
        } else {
            "neon-pill"
        };
        format!(r#"<button type="button" class="{cls}" data-act="set_tab" data-val="{val}">{lbl}</button>"#)
    };

    let q_btn = |q: GraphicsQuality, val: &str, lbl: &str| -> String {
        let cls = if settings.quality == q {
            "neon-btn neon-btn-primary"
        } else {
            "neon-btn"
        };
        format!(r#"<button type="button" class="{cls}" data-act="set_quality" data-val="{val}">{lbl}</button>"#)
    };

    let body = match settings.settings_tab {
        SettingsTab::Control => format!(
            r#"<div style="display:flex;flex-direction:column;gap:12px;">
  <div>
    <label style="font-size:12px;color:var(--neon-muted);">Sensitivitas Mouse ({sens:.2})</label>
    <input class="neon-range" type="range" min="0.1" max="2.0" step="0.05" value="{sens:.2}" data-bind="set_sens" />
  </div>
  <label style="display:flex;align-items:center;gap:8px;font-size:13px;cursor:pointer;">
    <input type="checkbox" {inv_chk} data-bind-check="set_invert_y" /> Balik Sumbu Mouse Y (Invert Y)
  </label>
</div>"#,
            sens = settings.mouse_sensitivity,
            inv_chk = if settings.invert_mouse_y { "checked" } else { "" },
        ),
        SettingsTab::Video => format!(
            r#"<div style="display:flex;flex-direction:column;gap:12px;">
  <div>
    <div style="font-size:12px;color:var(--neon-muted);margin-bottom:6px;">Kualitas Grafis 3D</div>
    <div style="display:flex;gap:8px;">{q1}{q2}{q3}</div>
  </div>
  <div>
    <label style="font-size:12px;color:var(--neon-muted);">Field of View ({fov:.0}°)</label>
    <input class="neon-range" type="range" min="60" max="100" step="2" value="{fov:.0}" data-bind="set_fov" />
  </div>
</div>"#,
            q1 = q_btn(GraphicsQuality::Lite, "lite", "Lite"),
            q2 = q_btn(GraphicsQuality::Standar, "standar", "Standar"),
            q3 = q_btn(GraphicsQuality::HD, "hd", "HD"),
            fov = settings.fov,
        ),
        SettingsTab::Audio => format!(
            r#"<div style="display:flex;flex-direction:column;gap:12px;">
  <div>
    <label style="font-size:12px;color:var(--neon-muted);">Volume Musik Latar ({bgm:.0}%)</label>
    <input class="neon-range" type="range" min="0" max="1" step="0.05" value="{bgm:.2}" data-bind="set_bgm" />
  </div>
  <div>
    <label style="font-size:12px;color:var(--neon-muted);">Volume Efek Senjata ({sfx:.0}%)</label>
    <input class="neon-range" type="range" min="0" max="1" step="0.05" value="{sfx:.2}" data-bind="set_sfx" />
  </div>
</div>"#,
            bgm = settings.bgm_volume,
            sfx = settings.sfx_volume,
        ),
        SettingsTab::Hud => format!(
            r#"<div style="display:flex;flex-direction:column;gap:10px;">
  <label style="display:flex;align-items:center;gap:8px;font-size:13px;"><input type="checkbox" {ally} data-bind-check="set_ally_nick" /> Tampilkan Nama Rekan Tim</label>
  <label style="display:flex;align-items:center;gap:8px;font-size:13px;"><input type="checkbox" {radio} data-bind-check="set_radio" /> Aktifkan Pesan Radio Taktis</label>
</div>"#,
            ally = if settings.show_ally_nick { "checked" } else { "" },
            radio = if settings.radio_message { "checked" } else { "" },
        ),
        SettingsTab::Cache => format!(
            r#"<div class="neon-panel" style="padding:12px;display:flex;justify-content:space-between;align-items:center;">
  <div><strong>Cache Aset WebGL2</strong><div style="font-size:12px;color:var(--neon-muted);">{lbl}</div></div>
  <button type="button" class="neon-btn" style="color:#FCA5A5;" data-act="clear_cache">Bersihkan Cache</button>
</div>"#,
            lbl = esc_html(&settings.cache_stats.label),
        ),
    };

    format!(
        r#"<div class="neon-backdrop">
  <div class="neon-modal" style="width:min(540px,94vw);padding:20px;display:flex;flex-direction:column;gap:12px;">
    <div style="display:flex;justify-content:space-between;align-items:center;">
      <h3 style="margin:0;color:#fff;">Pengaturan Game</h3>
      <button type="button" class="neon-btn" data-act="close_settings">Tutup</button>
    </div>
    <div style="display:flex;gap:6px;flex-wrap:wrap;">
      {t1}{t2}{t3}{t4}{t5}
    </div>
    {body}
    <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:8px;">
      <button type="button" class="neon-btn neon-btn-primary" data-act="save_settings">Simpan Pengaturan</button>
    </div>
  </div>
</div>"#,
        t1 = tab_btn(SettingsTab::Control, "control", "Kontrol"),
        t2 = tab_btn(SettingsTab::Video, "video", "Grafis"),
        t3 = tab_btn(SettingsTab::Audio, "audio", "Audio"),
        t4 = tab_btn(SettingsTab::Hud, "hud", "HUD"),
        t5 = tab_btn(SettingsTab::Cache, "cache", "Cache"),
    )
}
