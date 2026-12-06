use crate::combat::weapons::WeaponDbRes;
use crate::state::catalog_data::{
    condition_text, map_name_by_id, mode_label, nick_border_css,
    nickname_color_hex, rank_name, AVAILABLE_MAPS, KILLS_TABLE, ROOM_MODES, TIMES_MIN_TABLE,
};
use crate::state::{
    AccountState, ChatChannel, LobbyPage, LobbyState, RoomFilter, RoomSortKey, RoomState,
    RoomSummary,
};
use crate::ui_dom::helpers::{
    brand_logo_html, esc_html, fmt_int, lobby_subtitle, map_thumb_url, rank_icon_html,
    render_player_status_card_html, render_signal_html, DomIconCatalog, MAP_FALLBACK_IMG,
};

pub fn render_topbar_html(
    account: &AccountState,
    lobby: &LobbyState,
    active_page: LobbyPage,
    unread_notes: usize,
) -> String {
    let sub = esc_html(&lobby_subtitle(lobby));
    let nav_btn = |page: LobbyPage, val: &str, label: &str| -> String {
        let cls = if active_page == page {
            "neon-nav-btn active"
        } else {
            "neon-nav-btn"
        };
        format!(r#"<button type="button" class="{cls}" data-act="nav" data-val="{val}">{label}</button>"#)
    };

    let vip_badge = if account.vip_tier > 0 {
        format!(
            r#"<span class="neon-badge-ready" style="padding:1px 6px;font-size:10px;background:rgba(250,204,21,0.18);border-color:rgba(250,204,21,0.55);color:#FACC15;">VIP{}</span>"#,
            account.vip_tier
        )
    } else {
        String::new()
    };

    let note_badge = if unread_notes > 0 {
        format!(
            r#"<span class="neon-badge-host" style="padding:1px 6px;">{unread_notes}</span>"#
        )
    } else {
        String::new()
    };

    let sig_html = render_signal_html(lobby.server_ping_ms);

    format!(
        r#"<header class="neon-topbar">
  <div class="neon-brand-wrap">
    {logo}
    <div class="neon-server-sub">{sub}</div>
  </div>

  <nav class="neon-nav" aria-label="Menu Utama">
    {nav_main}
    {nav_prof}
    {nav_inv}
    {nav_shop}
    {nav_clan}
  </nav>

  <div class="neon-topbar-right">
    <div class="neon-wallet-pill neon-num">
      <span class="neon-gold">🪙 {gold}</span>
      <span class="neon-cash neon-hide-sm">💎 {cash}</span>
      {vip_badge}
    </div>
    <button type="button" class="neon-icon-btn" data-act="open_social" title="Teman, Pesan &amp; Chat">👥{note_badge}</button>
    <button type="button" class="neon-icon-btn" data-act="open_private" title="VIP Shop, Bonus &amp; Redeem">★ VIP</button>
    <div class="neon-ping-badge">{sig_html}</div>
    <button type="button" class="neon-icon-btn" data-act="open_settings" title="Pengaturan">⚙</button>
    <button type="button" class="neon-icon-btn" data-act="logout" title="Ganti Server / Keluar">⏻</button>
  </div>
</header>"#,
        logo = brand_logo_html(30),
        gold = fmt_int(account.gold as i64),
        cash = fmt_int(account.cash as i64),
        nav_main = nav_btn(LobbyPage::Main, "main", "Main"),
        nav_prof = nav_btn(LobbyPage::Profile, "prof", "Profil"),
        nav_inv = nav_btn(LobbyPage::Inventory, "inv", "Inventaris"),
        nav_shop = nav_btn(LobbyPage::Shop, "shop", "Toko"),
        nav_clan = nav_btn(LobbyPage::Clan, "clan", "Klan"),
    )
}

pub fn render_bottom_nav_html(active_page: LobbyPage) -> String {
    let b = |p: LobbyPage, val: &str, lbl: &str| -> String {
        let cls = if active_page == p {
            "neon-bottom-nav-btn active"
        } else {
            "neon-bottom-nav-btn"
        };
        format!(r#"<button type="button" class="{cls}" data-act="nav" data-val="{val}">{lbl}</button>"#)
    };
    format!(
        r#"<nav class="neon-bottom-nav">
  {m}{s}{i}{c}{p}
</nav>"#,
        m = b(LobbyPage::Main, "main", "Lobby"),
        s = b(LobbyPage::Shop, "shop", "Toko"),
        i = b(LobbyPage::Inventory, "inv", "Tas"),
        c = b(LobbyPage::Clan, "clan", "Klan"),
        p = b(LobbyPage::Profile, "prof", "Profil"),
    )
}

pub fn render_toast_html(lobby: &LobbyState) -> String {
    if let Some(t) = &lobby.toast {
        let border = if t.is_error {
            "border-color:#EF4444;color:#FECACA;"
        } else {
            ""
        };
        format!(r#"<div class="neon-toast" style="{border}">{}</div>"#, esc_html(&t.text))
    } else {
        String::new()
    }
}

pub fn render_channels_html(
    account: &AccountState,
    lobby: &LobbyState,
    wins: u32,
    loses: u32,
    kills: u32,
    deaths: u32,
    headshots: u32,
) -> String {
    let game_servers: Vec<_> = lobby
        .servers
        .iter()
        .enumerate()
        .filter(|(_, s)| s.row_id > 0)
        .collect();

    let server_cards = if game_servers.is_empty() {
        r#"<div class="neon-panel" style="padding:18px;color:var(--neon-muted);">Memuat daftar server permainan...</div>"#.to_string()
    } else {
        game_servers
            .iter()
            .map(|(orig_idx, s)| {
                let is_sel = lobby.selected_server == Some(*orig_idx);
                let title = if s.name.trim().is_empty() {
                    format!("Server {}", s.row_id)
                } else {
                    s.name.clone()
                };
                let max_p = s.max_players.max(100) as i32;
                let pct = ((s.players * 100) / max_p).clamp(0, 100);
                let sel_cls = if is_sel { " selected" } else { "" };
                let badge = if s.online {
                    r#"<span class="neon-badge-ready">ONLINE</span>"#
                } else {
                    r#"<span style="font-size:11px;color:#F87171;font-weight:700;">OFFLINE</span>"#
                };
                format!(
                    r#"<div class="neon-item-card{sel_cls}" data-act="select_server" data-val="{orig_idx}" style="cursor:pointer;">
  <div style="display:flex;justify-content:space-between;align-items:center;width:100%;">
    <strong style="font-size:16px;color:#fff;">{title}</strong>
    {badge}
  </div>
  <div style="display:flex;justify-content:space-between;font-size:12px;color:var(--neon-muted);width:100%;">
    <span>{cat} · {ip}:{port}</span>
    <span class="neon-num">{players}/{max_p} Pemain</span>
  </div>
  <div class="neon-cap-bar"><div class="neon-cap-fill" style="width:{pct}%;"></div></div>
</div>"#,
                    title = esc_html(&title),
                    cat = esc_html(&s.category),
                    ip = esc_html(&s.ip),
                    port = s.port,
                    players = s.players,
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let channel_rows = if lobby.channels.is_empty() {
        r#"<div class="neon-panel" style="padding:18px;color:var(--neon-muted);">Pilih server di sebelah kiri untuk melihat daftar channel, atau tunggu koneksi channel selesai.</div>"#.to_string()
    } else {
        lobby
            .channels
            .iter()
            .map(|c| {
                let max_p = c.max_players.max(lobby.max_per_channel).max(100);
                let pct = ((c.players as u32 * 100) / max_p as u32).min(100);
                let disabled = if c.allowed { "" } else { "disabled" };
                let status_note = if c.allowed {
                    format!("Tersedia ({}/{})", c.players, max_p)
                } else if c.restriction_reason.is_empty() {
                    "Penuh / Terkunci".to_string()
                } else {
                    c.restriction_reason.clone()
                };
                format!(
                    r#"<div class="neon-item-card" style="justify-content:space-between;">
  <div style="display:flex;flex-direction:column;gap:4px;min-width:0;">
    <strong style="font-size:15px;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">{title}</strong>
    <span style="font-size:12px;color:var(--neon-cyan);" class="neon-num">{status_note}</span>
  </div>
  <div class="neon-cap-bar"><div class="neon-cap-fill" style="width:{pct}%;"></div></div>
  <div style="display:flex;justify-content:flex-end;">
    <button type="button" class="neon-btn neon-btn-primary" style="min-height:38px;padding:0 16px;" data-act="select_channel" data-val="{idx}" {disabled}>Masuk</button>
  </div>
</div>"#,
                    title = esc_html(&c.title),
                    status_note = esc_html(&status_note),
                    idx = c.index,
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let player_card = render_player_status_card_html(
        account,
        wins,
        loses,
        kills,
        deaths,
        headshots,
        Some("Pure Rust WebGL2 · Siap Tempur"),
    );
    let toast_html = render_toast_html(lobby);

    format!(
        r#"<div class="neon-root has-3d-canvas">
  <header class="neon-topbar">
    <div class="neon-brand-wrap">
      {logo}
      <div class="neon-server-sub">Pemilihan Server &amp; Channel</div>
    </div>
    <div class="neon-topbar-right">
      <div class="neon-wallet-pill neon-num">
        <span class="neon-gold">🪙 {gold}</span>
        <span class="neon-cash neon-hide-sm">💎 {cash}</span>
      </div>
      <div class="neon-ping-badge">{sig}</div>
      <button type="button" class="neon-icon-btn" data-act="refresh_channels" title="Muat Ulang Channel">↻</button>
      <button type="button" class="neon-icon-btn" data-act="logout" title="Keluar ke Login">⏻</button>
    </div>
  </header>

  <main class="neon-main">
    <div class="neon-lobby-grid">
      <div class="neon-showroom-col">
        {player_card}
        <div></div>
      </div>

      <div class="neon-panel neon-scroll-panel" style="display:flex;flex-direction:column;gap:14px;">
        <div class="neon-section-head">
          <div>
            <h2 class="neon-section-title">Pilih Server &amp; Channel</h2>
            <div style="font-size:13px;color:var(--neon-muted);">Pilih server lalu masuk ke channel untuk bermain</div>
          </div>
          <button type="button" class="neon-btn neon-btn-sm" data-act="refresh_channels">↻ Refresh</button>
        </div>

        <div class="neon-card-grid">
          {server_cards}
        </div>

        <div class="neon-card-grid">
          {channel_rows}
        </div>
      </div>
    </div>
  </main>
  {toast_html}
</div>"#,
        logo = brand_logo_html(30),
        gold = fmt_int(account.gold as i64),
        cash = fmt_int(account.cash as i64),
        sig = render_signal_html(lobby.server_ping_ms),
    )
}

fn room_is_ai(r: &RoomSummary) -> bool {
    r.stage == 2 || r.stage == 4 || r.stage == 6
}

fn filtered_sorted_rooms(lobby: &LobbyState) -> Vec<RoomSummary> {
    let q = lobby.room_search.trim().to_ascii_lowercase();
    let mut rows: Vec<RoomSummary> = lobby
        .rooms
        .iter()
        .filter(|r| match lobby.room_filter {
            RoomFilter::All => true,
            RoomFilter::Open => r.state == 0 && r.players < r.slots.max(1),
            RoomFilter::TeamDeathmatch => r.stage == 1 || r.stage == 0,
            RoomFilter::BombMission => r.rule == 5 || r.stage == 3 || r.stage == 5,
            RoomFilter::AiBot => room_is_ai(r),
        })
        .filter(|r| {
            q.is_empty()
                || r.name.to_ascii_lowercase().contains(&q)
                || r.leader_name.to_ascii_lowercase().contains(&q)
                || map_name_by_id(r.map_id).to_ascii_lowercase().contains(&q)
        })
        .cloned()
        .collect();

    rows.sort_by(|a, b| {
        let ord = match lobby.room_sort_key {
            RoomSortKey::RoomId => a.room_id.cmp(&b.room_id),
            RoomSortKey::Title => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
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

#[allow(clippy::too_many_arguments)]
pub fn render_lobby_html(
    account: &AccountState,
    lobby: &LobbyState,
    team_preview: u8,
    weapon_db: &WeaponDbRes,
    icons: &DomIconCatalog,
    unread_notes: usize,
    wins: u32,
    loses: u32,
    kills: u32,
    deaths: u32,
    headshots: u32,
) -> String {
    let _ = (team_preview, weapon_db, icons);
    let topbar = render_topbar_html(account, lobby, LobbyPage::Main, unread_notes);
    let bottom_nav = render_bottom_nav_html(LobbyPage::Main);
    let toast = render_toast_html(lobby);

    let player_card =
        render_player_status_card_html(account, wins, loses, kills, deaths, headshots, None);

    let rooms = filtered_sorted_rooms(lobby);
    let room_rows_html = if rooms.is_empty() {
        r#"<tr><td colspan="6" style="text-align:center;padding:28px;color:var(--neon-muted);">Belum ada room yang sesuai filter. Klik <strong>+ Buat Room</strong> atau <strong>Latihan Offline</strong>!</td></tr>"#.to_string()
    } else {
        rooms
            .iter()
            .map(|r| {
                let selected = lobby.selected_room_id == Some(r.room_id);
                let tr_cls = if selected { "selected" } else { "" };
                let lock = if (r.flag & 0x04) != 0 { "🔒 " } else { "" };
                let map_n = esc_html(&map_name_by_id(r.map_id));
                let mode_n = esc_html(&mode_label(r.rule, r.stage, r.room_type));
                let state_badge = if r.state > 1 {
                    r#" <span class="neon-badge-host" style="margin-left:6px;">MAIN</span>"#
                } else {
                    ""
                };
                let ping_ms = if r.ping > 0 { (r.ping as u32) * 20 } else { 24 };
                let sig = render_signal_html(Some(ping_ms));
                format!(
                    r#"<tr class="{tr_cls}" data-act="select_room" data-val="{rid}">
  <td class="neon-num" style="color:var(--neon-cyan);font-weight:800;">{num:03}</td>
  <td><strong>{lock}{title}</strong>{state_badge}</td>
  <td style="color:var(--neon-muted);">{map_n}</td>
  <td style="color:var(--neon-muted);">{mode_n}</td>
  <td class="num neon-num">{p} / {max}</td>
  <td class="num">{sig}</td>
</tr>"#,
                    rid = r.room_id,
                    num = r.room_id + 1,
                    title = esc_html(&r.name),
                    p = r.players,
                    max = r.slots.max(1),
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let selected_room = lobby
        .selected_room_id
        .and_then(|id| lobby.rooms.iter().find(|r| r.room_id == id))
        .or_else(|| rooms.first());

    let preview_html = if let Some(sr) = selected_room {
        let thumb = map_thumb_url(sr.map_id);
        let map_n = esc_html(&map_name_by_id(sr.map_id));
        let mode_n = esc_html(&mode_label(sr.rule, sr.stage, sr.room_type));
        let cond = esc_html(&condition_text(sr.kill_time, sr.room_type));
        format!(
            r#"<div class="neon-panel" style="padding:10px 12px;display:flex;gap:12px;align-items:center;background:rgba(7,12,16,0.55);">
  <img class="neon-room-thumb" src="{thumb}" onerror="this.onerror=null;this.src='/assets/loading-neon/default.jpg'" alt="{map_n}" />
  <div style="flex:1;min-width:0;">
    <div style="font-size:14.5px;font-weight:900;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">#{num:03} {title}</div>
    <div style="font-size:12px;color:var(--neon-muted);margin-top:2px;">{map_n} · {mode_n} · {cond}</div>
    <div style="font-size:12px;color:var(--neon-cyan);margin-top:2px;">Host: {host} · {p}/{max} Pemain</div>
  </div>
  <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-act="join_selected_room">Masuk Room</button>
</div>"#,
            num = sr.room_id + 1,
            title = esc_html(&sr.name),
            host = esc_html(&sr.leader_name),
            p = sr.players,
            max = sr.slots.max(1),
        )
    } else {
        String::new()
    };

    let f_btn = |f: RoomFilter, val: &str, lbl: &str| -> String {
        let cls = if lobby.room_filter == f {
            "neon-pill active"
        } else {
            "neon-pill"
        };
        format!(r#"<button type="button" class="{cls}" data-act="room_filter" data-val="{val}">{lbl}</button>"#)
    };

    let chat_lines_html = if lobby.chat_log.is_empty() {
        r#"<div style="color:var(--neon-muted);font-size:12px;">Selamat datang di NEON PLAY Pure Rust Lobby!</div>"#.to_string()
    } else {
        lobby
            .chat_log
            .iter()
            .rev()
            .take(24)
            .rev()
            .map(|c| {
                let col = nickname_color_hex(c.color_idx);
                let tag = match c.channel {
                    ChatChannel::Clan => "[Klan] ",
                    ChatChannel::Team => "[Tim] ",
                    ChatChannel::Whisper => "[Bisik] ",
                    ChatChannel::System => "[Sistem] ",
                    ChatChannel::All => "",
                };
                format!(
                    r#"<div style="font-size:12px;line-height:1.4;"><span style="color:var(--neon-muted);">{tag}</span><strong style="color:{col};">{}:</strong> <span>{}</span></div>"#,
                    esc_html(&c.sender),
                    esc_html(&c.text)
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let create_modal = if lobby.create_room_open {
        render_create_room_modal(lobby)
    } else {
        String::new()
    };

    let pwd_modal = if let Some(rid) = lobby.password_prompt_room_id {
        format!(
            r#"<div class="neon-backdrop">
  <div class="neon-modal" style="width:min(420px,92vw);padding:20px;">
    <h3 style="margin:0 0 10px;color:#fff;">Masukkan Kata Sandi Room #{num:03}</h3>
    <input class="neon-input" type="password" placeholder="Kata sandi room..." value="{draft}" data-bind="room_password_draft" data-enter="submit_room_pwd" />
    <div style="display:flex;justify-content:flex-end;gap:10px;margin-top:14px;">
      <button type="button" class="neon-btn" data-act="cancel_room_pwd">Batal</button>
      <button type="button" class="neon-btn neon-btn-primary" data-act="submit_room_pwd">Masuk Room</button>
    </div>
  </div>
</div>"#,
            num = rid + 1,
            draft = esc_html(&lobby.room_password_draft),
        )
    } else {
        String::new()
    };

    format!(
        r#"<div class="neon-root has-3d-canvas">
  {topbar}
  <main class="neon-main">
    <div class="neon-lobby-grid">
      <div class="neon-showroom-col">
        {player_card}
        <div class="neon-chara-drag-zone" title="Showroom 3D Karakter Point Blank"></div>
        <div class="neon-showroom-actions">
          <button type="button" class="neon-btn neon-btn-sm" data-act="nav" data-val="inv">⇄ Ganti Karakter</button>
          <button type="button" class="neon-btn neon-btn-sm" data-act="nav" data-val="shop">◫ Toko Senjata</button>
          <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" data-act="open_private">★ VIP &amp; Redeem</button>
          <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-act="start_practice">🎯 Latihan Offline (Bot AI)</button>
        </div>
      </div>

      <div class="neon-lobby-right">
        <div class="neon-panel neon-roomlist-panel">
          <div class="neon-section-head">
            <div style="display:flex;align-items:center;gap:10px;">
              <h2 class="neon-section-title">DAFTAR ROOM</h2>
              <button type="button" class="neon-btn neon-btn-sm" data-act="refresh_rooms" title="Refresh Daftar Room">↻</button>
            </div>
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
              <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" data-act="back_channels">Ganti Channel</button>
              <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-act="open_create_room">+ Buat Room</button>
            </div>
          </div>

          <div class="neon-toolbar">
            <div class="neon-pills">
              {f_all}{f_open}{f_tdm}{f_bomb}{f_ai}
            </div>
            <div class="neon-search-wrap">
              <span class="neon-search-ico">🔍</span>
              <input class="neon-input" type="text" placeholder="Cari nomor atau nama room..." value="{r_search}" data-bind="room_search" />
            </div>
          </div>

          <div class="neon-table-scroll">
            <table class="neon-table">
              <thead>
                <tr>
                  <th data-act="room_sort" data-val="id">No.</th>
                  <th data-act="room_sort" data-val="title">Room</th>
                  <th>Map</th>
                  <th>Mode</th>
                  <th class="num" data-act="room_sort" data-val="players">Pemain</th>
                  <th class="num" data-act="room_sort" data-val="state">Ping</th>
                </tr>
              </thead>
              <tbody>
                {room_rows_html}
              </tbody>
            </table>
          </div>

          {preview_html}

          <div class="neon-panel" style="padding:8px 12px;display:flex;flex-direction:column;gap:6px;max-height:132px;background:rgba(7,12,16,0.55);">
            <div style="flex:1;overflow-y:auto;display:flex;flex-direction:column;gap:2px;">
              {chat_lines_html}
            </div>
            <div style="display:flex;gap:8px;">
              <input class="neon-input" style="min-height:36px;flex:1;" type="text" placeholder="Ketik pesan lobby..." value="{chat_draft}" data-bind="lobby_chat" data-enter="send_lobby_chat" />
              <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-act="send_lobby_chat">Kirim</button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </main>
  {bottom_nav}
  {create_modal}
  {pwd_modal}
  {toast}
</div>"#,
        r_search = esc_html(&lobby.room_search),
        f_all = f_btn(RoomFilter::All, "all", "Semua"),
        f_open = f_btn(RoomFilter::Open, "open", "Terbuka"),
        f_tdm = f_btn(RoomFilter::TeamDeathmatch, "tdm", "TDM"),
        f_bomb = f_btn(RoomFilter::BombMission, "bomb", "Bomb"),
        f_ai = f_btn(RoomFilter::AiBot, "ai", "AI Bot"),
        chat_draft = esc_html(&lobby.chat_draft),
    )
}

fn render_create_room_modal(lobby: &LobbyState) -> String {
    let d = &lobby.create_room_draft;
    let map_name = esc_html(&map_name_by_id(d.map_id));
    let mode_m = ROOM_MODES.get(d.mode_index).unwrap_or(&ROOM_MODES[0]);
    let mode_lbl = esc_html(&mode_label(mode_m.rule, mode_m.stage, mode_m.room_type));
    let map_thumb = map_thumb_url(d.map_id);
    let ai_txt = if d.ai_mode { "Aktif" } else { "Nonaktif" };

    format!(
        r#"<div class="neon-backdrop">
  <div class="neon-modal" style="width:min(540px,94vw);padding:20px;display:flex;flex-direction:column;gap:12px;">
    <div style="display:flex;justify-content:space-between;align-items:center;">
      <h3 style="margin:0;color:#fff;">Buat Room Pertempuran</h3>
      <button type="button" class="neon-btn" style="min-height:34px;" data-act="close_create_room">Tutup</button>
    </div>

    <div style="display:flex;gap:12px;align-items:center;">
      <img src="{map_thumb}" onerror="this.src='{MAP_FALLBACK_IMG}'" style="width:140px;height:78px;object-fit:cover;border-radius:8px;border:1px solid var(--neon-border);" alt="{map_name}" />
      <div style="flex:1;display:flex;flex-direction:column;gap:6px;">
        <label style="font-size:12px;color:var(--neon-muted);">Judul Room</label>
        <input class="neon-input" type="text" value="{title}" data-bind="create_room_name" data-enter="submit_create_room" />
      </div>
    </div>

    <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px;">
      <div class="neon-panel" style="padding:10px;">
        <div style="font-size:11px;color:var(--neon-muted);">Map</div>
        <div style="display:flex;justify-content:space-between;align-items:center;margin-top:4px;">
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="create_map" data-val="-1">◀</button>
          <strong style="font-size:13px;color:#fff;">{map_name}</strong>
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="create_map" data-val="1">▶</button>
        </div>
      </div>

      <div class="neon-panel" style="padding:10px;">
        <div style="font-size:11px;color:var(--neon-muted);">Mode</div>
        <div style="display:flex;justify-content:space-between;align-items:center;margin-top:4px;">
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="create_mode" data-val="-1">◀</button>
          <strong style="font-size:13px;color:#fff;">{mode_lbl}</strong>
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="create_mode" data-val="1">▶</button>
        </div>
      </div>

      <div class="neon-panel" style="padding:10px;">
        <div style="font-size:11px;color:var(--neon-muted);">Kapasitas Pemain</div>
        <div style="display:flex;justify-content:space-between;align-items:center;margin-top:4px;">
          <strong style="font-size:14px;color:#fff;">{max_p} Slot</strong>
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 12px;" data-act="create_max_players">Ubah</button>
        </div>
      </div>

      <div class="neon-panel" style="padding:10px;">
        <div style="font-size:11px;color:var(--neon-muted);">Mode AI Bot</div>
        <div style="display:flex;justify-content:space-between;align-items:center;margin-top:4px;">
          <strong style="font-size:13px;color:var(--neon-cyan);">{ai_txt} ({bots} Bot · Lv.{diff})</strong>
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="create_toggle_ai">Toggle</button>
        </div>
      </div>
    </div>

    <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;">
      <input class="neon-input" style="flex:1;" type="password" placeholder="Kata sandi opsional (kosong = room publik)" value="{pwd}" data-bind="create_room_pwd" />
      <button type="button" class="neon-btn neon-btn-primary" style="min-height:44px;padding:0 22px;" data-act="submit_create_room">Buat & Masuk</button>
    </div>
  </div>
</div>"#,
        title = esc_html(&d.name),
        max_p = d.max_players,
        bots = d.bot_count,
        diff = d.bot_difficulty,
        pwd = esc_html(&d.password),
    )
}

pub fn render_ready_room_html(
    account: &AccountState,
    lobby: &LobbyState,
    room: &RoomState,
    weapon_db: &WeaponDbRes,
    icons: &DomIconCatalog,
    unread_notes: usize,
) -> String {
    let _ = (weapon_db, icons);
    let topbar = render_topbar_html(account, lobby, LobbyPage::Main, unread_notes);
    let bottom_nav = render_bottom_nav_html(LobbyPage::Main);
    let toast = render_toast_html(lobby);

    let map_n = esc_html(&map_name_by_id(room.map_id));
    let mode_n = esc_html(&mode_label(room.rule, room.stage, room.room_type));
    let cond_n = esc_html(&condition_text(room.kill_time, room.room_type));
    let thumb = map_thumb_url(room.map_id);

    let render_team_slots = |team: u8| -> String {
        (0..16usize)
            .filter(|i| (i % 2) as u8 == team)
            .map(|i| {
                let s = &room.slots[i];
                let occupied = !s.nick.is_empty() && s.state >= 3;
                let is_me = room.my_slot == i as i8;
                let is_leader = room.leader_slot == i as i8;
                let me_cls = if is_me { " me" } else { "" };
                let emp_cls = if occupied { "" } else { " empty" };
                if occupied {
                    let r_ico = rank_icon_html(s.rank as u32, 20);
                    let col = if is_me { "var(--neon-cyan)" } else { nickname_color_hex(s.nick_color) };
                    let border_css = nick_border_css(s.nick_border_color);
                    let badge = if is_leader {
                        r#"<span class="neon-badge-host">HOST</span>"#
                    } else if s.state == 13 {
                        r#"<span class="neon-badge-ready">READY</span>"#
                    } else if s.state >= 14 {
                        r#"<span class="neon-badge-host">MAIN</span>"#
                    } else {
                        r#"<span style="font-size:12px;color:var(--neon-muted);">Menunggu</span>"#
                    };
                    let clan_tag = if !s.clan.is_empty() {
                        format!(r#"<span style="font-size:12px;color:var(--neon-muted);">[{}]</span>"#, esc_html(&s.clan))
                    } else {
                        String::new()
                    };
                    format!(
                        r#"<div class="neon-slot-row{me_cls}" style="{border_css}" data-act="click_room_slot" data-val="{i}">
  <div style="display:flex;align-items:center;gap:8px;min-width:0;">
    {r_ico}
    <strong style="font-size:14px;color:{col};white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">{nick}</strong>
    {clan_tag}
  </div>
  <div style="display:flex;align-items:center;gap:8px;flex-shrink:0;">{badge}</div>
</div>"#,
                        nick = esc_html(&s.nick),
                    )
                } else {
                    let lbl = if s.state == 1 { "Slot Terkunci" } else { "Kursi Kosong (Klik untuk pindah)" };
                    format!(
                        r#"<div class="neon-slot-row{emp_cls}" data-act="click_room_slot" data-val="{i}">
  <div style="display:flex;align-items:center;gap:10px;">
    <span style="font-size:12px;">—</span>
    <span style="font-size:13px;">{lbl}</span>
  </div>
</div>"#
                    )
                }
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let my_slot_info = (room.my_slot >= 0).then(|| &room.slots[room.my_slot as usize]);
    let my_ready = my_slot_info.is_some_and(|s| s.state == 13);
    let primary_lbl = if room.is_host {
        "▶ MULAI PERTEMPURAN"
    } else if my_ready {
        "BATAL READY"
    } else {
        "✔ SIAP / READY"
    };

    let chat_html = if lobby.chat_log.is_empty() {
        r#"<div style="font-size:12px;color:var(--neon-muted);">Belum ada chat di room ini.</div>"#.to_string()
    } else {
        lobby
            .chat_log
            .iter()
            .rev()
            .take(24)
            .rev()
            .map(|c| {
                format!(
                    r#"<div style="font-size:12px;"><strong>{}:</strong> {}</div>"#,
                    esc_html(&c.sender),
                    esc_html(&c.text)
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let settings_modal = if room.room_settings_open {
        render_room_settings_modal(room)
    } else {
        String::new()
    };

    let player_modal = if room.selected_player_modal.open {
        let m = &room.selected_player_modal;
        let info_html = if let Some(inf) = &m.info {
            format!(
                r#"<div style="font-size:12px;color:var(--neon-muted);margin-top:8px;">
  Rank: {r} · Klan: {c} · Total: {tk} Kill / {td} Mati
</div>"#,
                r = esc_html(rank_name(inf.rank as u32)),
                c = esc_html(if inf.clan.is_empty() { "-" } else { &inf.clan }),
                tk = inf.total.kills,
                td = inf.total.deaths,
            )
        } else {
            String::new()
        };
        let host_btns = if room.is_host {
            format!(
                r#"<button type="button" class="neon-btn neon-btn-sm" data-act="modal_transfer_host" data-val="{s}">Jadikan Host</button>
<button type="button" class="neon-btn neon-btn-danger neon-btn-sm" data-act="modal_kick_slot" data-val="{s}">Keluarkan</button>"#,
                s = m.target_slot
            )
        } else {
            String::new()
        };
        format!(
            r#"<div class="neon-backdrop">
  <div class="neon-modal" style="width:min(420px,92vw);padding:20px;display:flex;flex-direction:column;gap:12px;">
    <div style="display:flex;justify-content:space-between;align-items:center;">
      <h3 style="margin:0;color:#fff;">{nick}</h3>
      <button type="button" class="neon-btn neon-btn-sm" data-act="close_player_modal">Tutup</button>
    </div>
    <div style="font-size:13px;color:var(--neon-muted);">{rank} · {clan}</div>
    {info_html}
    <div style="display:flex;gap:8px;flex-wrap:wrap;">
      <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-act="modal_add_friend" data-val="{nick}">Tambah Teman</button>
      <button type="button" class="neon-btn neon-btn-sm" data-act="modal_whisper" data-val="{nick}">Kirim Pesan</button>
      {host_btns}
    </div>
  </div>
</div>"#,
            nick = esc_html(&m.target_nick),
            rank = esc_html(rank_name(m.target_rank as u32)),
            clan = esc_html(if m.target_clan.is_empty() { "Tanpa Klan" } else { &m.target_clan }),
        )
    } else {
        String::new()
    };

    format!(
        r#"<div class="neon-root has-3d-canvas">
  {topbar}
  <main class="neon-main">
    <div class="neon-ready-wrap">
      <div class="neon-panel neon-ready-banner">
        <div style="display:flex;align-items:center;gap:14px;min-width:0;">
          <img class="neon-room-thumb" src="{thumb}" onerror="this.onerror=null;this.src='/assets/loading-neon/default.jpg'" alt="{map_n}" />
          <div style="min-width:0;">
            <div style="font-size:20px;font-weight:900;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">
              <span style="color:var(--neon-cyan);">#{rid:03}</span> {title} · {map_n}
            </div>
            <div style="font-size:13px;color:var(--neon-muted);margin-top:3px;">
              {mode_n} &nbsp;|&nbsp; {max_p} Pemain &nbsp;|&nbsp; {cond_n}
            </div>
          </div>
        </div>
        <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
          <button type="button" class="neon-btn neon-btn-sm" data-act="open_room_settings">⚙ Pengaturan Room</button>
          <button type="button" class="neon-btn neon-btn-sm" data-act="nav" data-val="inv">◫ Loadout</button>
          <button type="button" class="neon-btn neon-btn-danger neon-btn-sm" data-act="leave_room">Keluar Room</button>
        </div>
      </div>

      <div class="neon-teams-grid">
        <div class="neon-team-card orange">
          <div class="neon-team-head">
            <span>FREE REBELS (ORANYE)</span>
            <button type="button" class="neon-btn neon-btn-sm" data-act="swap_team" data-val="0">Pindah Tim</button>
          </div>
          <div class="neon-slot-list">{red_slots}</div>
        </div>

        <div class="neon-team-card blue">
          <div class="neon-team-head">
            <span>CT-FORCE (BIRU)</span>
            <button type="button" class="neon-btn neon-btn-sm" data-act="swap_team" data-val="1">Pindah Tim</button>
          </div>
          <div class="neon-slot-list">{blue_slots}</div>
        </div>
      </div>

      <div style="display:grid;grid-template-columns:1fr auto;gap:12px;align-items:end;">
        <div class="neon-panel" style="padding:10px 12px;display:flex;flex-direction:column;gap:6px;">
          <div style="max-height:84px;overflow-y:auto;display:flex;flex-direction:column;gap:2px;">{chat_html}</div>
          <div style="display:flex;gap:8px;">
            <input class="neon-input" style="min-height:36px;flex:1;" type="text" placeholder="Chat di room..." value="{chat_draft}" data-bind="room_chat" data-enter="send_room_chat" />
            <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-act="send_room_chat">Kirim</button>
          </div>
        </div>
        <div style="display:flex;flex-direction:column;gap:8px;min-width:220px;">
          <button type="button" class="neon-btn neon-btn-primary" style="min-height:48px;font-size:15px;" data-act="toggle_ready">{primary_lbl}</button>
          <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" data-act="start_practice">🎯 Uji Arena Offline</button>
        </div>
      </div>
    </div>
  </main>
  {bottom_nav}
  {settings_modal}
  {player_modal}
  {toast}
</div>"#,
        rid = room.room_id.max(0) + 1,
        title = esc_html(&room.title),
        max_p = room.max_players,
        red_slots = render_team_slots(0),
        blue_slots = render_team_slots(1),
        chat_draft = esc_html(&room.chat_draft),
    )
}

fn render_room_settings_modal(room: &RoomState) -> String {
    let map_n = esc_html(&map_name_by_id(room.map_id));
    let mode_m = ROOM_MODES
        .iter()
        .find(|m| m.rule == room.rule && m.stage == room.stage && m.room_type == room.room_type)
        .unwrap_or(&ROOM_MODES[0]);
    let mode_n = esc_html(&mode_label(mode_m.rule, mode_m.stage, mode_m.room_type));
    let time_val = TIMES_MIN_TABLE
        .iter()
        .copied()
        .find(|&v| v == room.time_limit as u16)
        .unwrap_or(room.time_limit as u16);
    let kill_val = KILLS_TABLE
        .iter()
        .copied()
        .find(|&v| v == room.kill_limit as u16)
        .unwrap_or(room.kill_limit as u16);
    let _ = AVAILABLE_MAPS.len();

    format!(
        r#"<div class="neon-backdrop">
  <div class="neon-modal" style="width:min(480px,94vw);padding:20px;display:flex;flex-direction:column;gap:12px;">
    <div style="display:flex;justify-content:space-between;align-items:center;">
      <h3 style="margin:0;color:#fff;">Pengaturan Room</h3>
      <button type="button" class="neon-btn" style="min-height:32px;" data-act="close_room_settings">Tutup</button>
    </div>

    <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px;">
      <div class="neon-panel" style="padding:10px;">
        <div style="font-size:11px;color:var(--neon-muted);">Map</div>
        <div style="display:flex;justify-content:space-between;align-items:center;margin-top:4px;">
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="room_map" data-val="-1">◀</button>
          <strong style="font-size:13px;color:#fff;">{map_n}</strong>
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="room_map" data-val="1">▶</button>
        </div>
      </div>

      <div class="neon-panel" style="padding:10px;">
        <div style="font-size:11px;color:var(--neon-muted);">Mode</div>
        <div style="display:flex;justify-content:space-between;align-items:center;margin-top:4px;">
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="room_mode" data-val="-1">◀</button>
          <strong style="font-size:13px;color:#fff;">{mode_n}</strong>
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="room_mode" data-val="1">▶</button>
        </div>
      </div>

      <div class="neon-panel" style="padding:10px;">
        <div style="font-size:11px;color:var(--neon-muted);">Durasi Menit</div>
        <div style="display:flex;justify-content:space-between;align-items:center;margin-top:4px;">
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="room_time" data-val="-1">◀</button>
          <strong style="font-size:13px;color:#fff;">{time_val} Menit</strong>
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="room_time" data-val="1">▶</button>
        </div>
      </div>

      <div class="neon-panel" style="padding:10px;">
        <div style="font-size:11px;color:var(--neon-muted);">Target Kill</div>
        <div style="display:flex;justify-content:space-between;align-items:center;margin-top:4px;">
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="room_kill" data-val="-1">◀</button>
          <strong style="font-size:13px;color:#fff;">{kill_val} Kill</strong>
          <button type="button" class="neon-btn" style="min-height:32px;padding:0 10px;" data-act="room_kill" data-val="1">▶</button>
        </div>
      </div>
    </div>

    <div style="display:flex;justify-content:flex-end;gap:10px;">
      <button type="button" class="neon-btn" data-act="close_room_settings">Batal</button>
      <button type="button" class="neon-btn neon-btn-primary" data-act="apply_room_settings">Simpan Pengaturan</button>
    </div>
  </div>
</div>"#
    )
}
