use crate::state::catalog_data::rank_name;
use crate::state::{AccountState, GraphicsHudSettings, GraphicsQuality, LobbyState, RankingSort};
use crate::ui_dom::helpers::{brand_logo_html, esc_html, fmt_int, rank_icon_html};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PortalNavTab {
    #[default]
    Home,
    Ranking,
    Maps,
    Reports,
    Changelog,
}

#[derive(Debug, Clone)]
pub struct PortalLocalState {
    pub active_tab: PortalNavTab,
    pub show_password: bool,
}

impl Default for PortalLocalState {
    fn default() -> Self {
        Self {
            active_tab: PortalNavTab::Home,
            show_password: false,
        }
    }
}

const PORTAL_MAPS: [(&str, &str, &str); 12] = [
    ("nstation", "M. Station", "Deathmatch"),
    ("burninghall", "Burning Hall", "Deathmatch"),
    ("luxville", "Luxville", "Bomb Mission"),
    ("downtown", "Downtown", "Bomb Mission"),
    ("redrock", "Red Rock", "Deathmatch"),
    ("crackdown", "Crackdown", "Deathmatch"),
    ("new_library", "Library", "Deathmatch"),
    ("blowcity", "Blow City", "Bomb Mission"),
    ("sandstorm", "Sandstorm", "Bomb Mission"),
    ("stormtube", "Storm Tube", "Bomb Mission"),
    ("nport", "Port Akaba", "Deathmatch"),
    ("supplybase", "Supply Base", "Bomb Mission"),
];

pub fn render_portal_html(
    account: &AccountState,
    lobby: &LobbyState,
    settings: &GraphicsHudSettings,
    portal: &PortalLocalState,
) -> String {
    let is_reg = account.register_mode;
    let is_lite = settings.quality == GraphicsQuality::Lite;
    let total_online: i32 = lobby.servers.iter().map(|s| s.players).sum();
    let online_text = if lobby.servers.is_empty() {
        "Online · Memuat...".to_string()
    } else if total_online > 0 {
        format!("Online · {} Pemain", fmt_int(total_online as i64))
    } else {
        "Online · Server Siap".to_string()
    };

    let live_rows_html = if lobby.live_matches.is_empty() {
        r#"<div class="pbn-live-row"><span style="color:#94A3B8;">Belum ada room aktif saat ini — masuk untuk membuat room baru!</span></div>"#.to_string()
    } else {
        lobby
            .live_matches
            .iter()
            .take(4)
            .map(|m| {
                format!(
                    r#"<div class="pbn-live-row">
  <span style="font-weight:700;color:#fff;">#{} {} <span style="color:#94A3B8;font-weight:500;">· {}</span></span>
  <span class="neon-num" style="color:#22E5F5;font-weight:700;">{}/{}</span>
</div>"#,
                    m.room_id + 1,
                    esc_html(&m.title),
                    esc_html(&m.map_name),
                    m.players,
                    m.max_players
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let nav_btn = |tab: PortalNavTab, act: &str, label: &str| -> String {
        let cls = if portal.active_tab == tab {
            "pbn-nav-btn active"
        } else {
            "pbn-nav-btn"
        };
        format!(r#"<button type="button" class="{cls}" data-act="{act}">{label}</button>"#)
    };

    let pw_type = if portal.show_password { "text" } else { "password" };
    let err_html = account
        .auth_error
        .as_deref()
        .map(|e| format!(r#"<div class="pbn-err visible">{}</div>"#, esc_html(e)))
        .unwrap_or_else(|| r#"<div class="pbn-err"></div>"#.to_string());
    let status_html = account
        .auth_status
        .as_deref()
        .map(|s| {
            format!(
                r#"<div style="padding:8px 10px;border-radius:6px;background:rgba(34,229,245,0.12);border:1px solid rgba(34,229,245,0.38);color:#67E8F9;font-size:13px;font-weight:600;">{}</div>"#,
                esc_html(s)
            )
        })
        .unwrap_or_default();

    let modal_html = match portal.active_tab {
        PortalNavTab::Home => String::new(),
        PortalNavTab::Ranking => {
            let sort_pill = |s: RankingSort, act: &str, lbl: &str| -> String {
                let c = if lobby.ranking_sort == s {
                    "pbn-pill active"
                } else {
                    "pbn-pill"
                };
                format!(r#"<button type="button" class="{c}" data-act="{act}">{lbl}</button>"#)
            };
            let rows = if lobby.ranking.is_empty() {
                r#"<tr><td colspan="6" style="text-align:center;color:#94A3B8;padding:24px;">Memuat papan peringkat...</td></tr>"#.to_string()
            } else {
                lobby
                    .ranking
                    .iter()
                    .take(30)
                    .map(|r| {
                        format!(
                            r#"<tr>
  <td class="neon-num" style="font-weight:800;color:#22E5F5;">#{}</td>
  <td><div style="display:flex;align-items:center;gap:8px;">{} <strong>{}</strong> <span style="color:#94A3B8;font-size:11px;">({})</span></div></td>
  <td class="num">{}</td>
  <td class="num">{}/{}</td>
  <td class="num">{:.0}%</td>
  <td class="num">{:.0}%</td>
</tr>"#,
                            r.position,
                            rank_icon_html(r.rank, 18),
                            esc_html(&r.nickname),
                            esc_html(rank_name(r.rank)),
                            fmt_int(r.exp as i64),
                            r.kills,
                            r.deaths,
                            r.kd_ratio,
                            r.hs_rate
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("")
            };
            format!(
                r#"<div class="pbn-modal-back open" data-act="portal:home">
  <div class="pbn-modal" data-stop="1">
    <div class="pbn-modal-head">
      <h3 class="pbn-modal-title">Papan Peringkat Prajurit</h3>
      <button type="button" class="pbn-modal-close" data-act="portal:home">✕</button>
    </div>
    <div class="pbn-modal-body">
      <div class="pbn-pill-row">
        {}
        {}
        {}
        {}
      </div>
      <table class="pbn-table">
        <thead><tr><th>Pos</th><th>Pemain</th><th class="num">EXP</th><th class="num">K/D</th><th class="num">KD%</th><th class="num">HS%</th></tr></thead>
        <tbody>{rows}</tbody>
      </table>
    </div>
  </div>
</div>"#,
                sort_pill(RankingSort::Exp, "portal:rank_sort:exp", "EXP"),
                sort_pill(RankingSort::Kills, "portal:rank_sort:kills", "Kill"),
                sort_pill(RankingSort::Wins, "portal:rank_sort:wins", "Menang"),
                sort_pill(RankingSort::Headshots, "portal:rank_sort:hs", "Headshot"),
            )
        }
        PortalNavTab::Maps => {
            let cards = PORTAL_MAPS
                .iter()
                .map(|(slug, name, mode)| {
                    format!(
                        r#"<div class="pbn-map-card">
  <img src="/assets/loading-neon/{slug}.jpg" alt="{name}" onerror="this.src='/assets/ui/cross/loading/{slug}_red.png'">
  <div class="pbn-map-cap">
    <strong style="font-size:13px;color:#fff;">{name}</strong>
    <span style="font-size:11px;color:#22E5F5;font-weight:700;">{mode}</span>
  </div>
</div>"#
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!(
                r#"<div class="pbn-modal-back open" data-act="portal:home">
  <div class="pbn-modal" data-stop="1">
    <div class="pbn-modal-head">
      <h3 class="pbn-modal-title">Mode &amp; Peta Pertempuran</h3>
      <button type="button" class="pbn-modal-close" data-act="portal:home">✕</button>
    </div>
    <div class="pbn-modal-body">
      <div style="font-size:13px;color:#CBD5E1;">Deathmatch, Bomb Mission, Sniper Mode, Shotgun Mode, Melee Only, Chaos, Sabotase &amp; Lawan Bot AI 30Hz.</div>
      <div class="pbn-map-grid">{cards}</div>
    </div>
  </div>
</div>"#
            )
        }
        PortalNavTab::Reports => {
            let rows = if lobby.community_reports.is_empty() {
                r#"<tr><td colspan="4" style="text-align:center;color:#94A3B8;">Belum ada laporan masuk.</td></tr>"#.to_string()
            } else {
                lobby
                    .community_reports
                    .iter()
                    .take(20)
                    .map(|rep| {
                        format!(
                            r#"<tr><td>{}</td><td><strong>{}</strong></td><td>{}</td><td>{}</td></tr>"#,
                            esc_html(&rep.category),
                            esc_html(&rep.target_nick),
                            esc_html(&rep.description),
                            esc_html(&rep.status)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("")
            };
            format!(
                r#"<div class="pbn-modal-back open" data-act="portal:home">
  <div class="pbn-modal" data-stop="1">
    <div class="pbn-modal-head">
      <h3 class="pbn-modal-title">Laporan Komunitas &amp; Bug</h3>
      <button type="button" class="pbn-modal-close" data-act="portal:home">✕</button>
    </div>
    <div class="pbn-modal-body">
      <table class="pbn-table">
        <thead><tr><th>Kategori</th><th>Target</th><th>Deskripsi</th><th>Status</th></tr></thead>
        <tbody>{rows}</tbody>
      </table>
    </div>
  </div>
</div>"#
            )
        }
        PortalNavTab::Changelog => r#"<div class="pbn-modal-back open" data-act="portal:home">
  <div class="pbn-modal" data-stop="1">
    <div class="pbn-modal-head">
      <h3 class="pbn-modal-title">Catatan Rilis NEON PLAY v2.13.2 · Pure Rust</h3>
      <button type="button" class="pbn-modal-close" data-act="portal:home">✕</button>
    </div>
    <div class="pbn-modal-body" style="color:#CBD5E1;font-size:13px;">
      <p><strong>v2.13.2 Pure Rust Port:</strong> Seluruh backend (Auth, Game 148 opcode, Match Server WebRTC UDP, Bot Fleet 30Hz) dan frontend Bevy WebGL2 + DOM PB Neon ditulis ulang 100% di Rust.</p>
      <p><strong>Seri Eksklusif:</strong> Xmas Glacier Series &amp; Neon Pulse Series lengkap dengan kill banner, orbit FX, dan balancing otentik PB.</p>
    </div>
  </div>
</div>"#
            .to_string(),
    };

    format!(
        r#"<div class="pbn-portal">
  <div class="pbn-stage"></div>
  <div class="pbn-vignette"></div>

  <header class="pbn-top">
    <div class="pbn-top-left">
      <div class="pbn-brand">{top_logo}</div>
      <nav class="pbn-nav">
        {nav_home}
        {nav_rank}
        {nav_maps}
        {nav_reports}
        {nav_changelog}
      </nav>
    </div>
    <div class="pbn-top-right">
      <div class="pbn-status-pill"><span class="pbn-dot"></span><span>{online_text}</span></div>
      <button type="button" class="pbn-top-btn {lite_cls}" data-act="portal:toggle_lite">{lite_lbl}</button>
    </div>
  </header>

  <main class="pbn-content">
    <section class="pbn-hero">
      <span class="pbn-hero-tag">EXP ×25 · Gold ×25 · VIP 3 Hari</span>
      <h1 class="pbn-hero-title">{hero_logo}</h1>
      <p class="pbn-hero-sub">Tactical FPS Klasik 3D di Browser &amp; Android — Mesin Pure Rust WebGL2, Low Latency, Kontrol Sentuh &amp; Gyro Lengkap.</p>
      <div class="pbn-live-strip">
        <div class="pbn-live-head">
          <span>● Pertandingan Live</span>
          <span class="neon-num">{} Room Aktif</span>
        </div>
        <div style="display:flex;flex-direction:column;gap:6px;">{live_rows_html}</div>
      </div>
    </section>

    <section class="pbn-login-card" aria-label="Form Masuk NEON PLAY">
      <div class="pbn-card-brand">{card_logo}</div>
      <div class="pbn-card-sub">{card_sub}</div>

      <div class="pbn-field">
        <label for="pb-acc-username">ID Pemain</label>
        <input class="pbn-inp" id="pb-acc-username" type="text" maxlength="16" autocomplete="username" placeholder="Masukkan ID Pemain" value="{uname}" data-bind="login_username" />
      </div>

      <div class="pbn-field" {email_hidden}>
        <label for="pb-acc-email">Email (Opsional)</label>
        <input class="pbn-inp" id="pb-acc-email" type="email" maxlength="255" autocomplete="email" placeholder="nama@email.com" value="{uemail}" data-bind="login_email" />
      </div>

      <div class="pbn-field">
        <label for="pb-acc-password">Kata Sandi</label>
        <div class="pbn-inp-wrap">
          <input class="pbn-inp" id="pb-acc-password" type="{pw_type}" maxlength="64" autocomplete="current-password" placeholder="Masukkan Kata Sandi" style="padding-right:42px;" value="{upass}" data-bind="login_password" data-enter="auth:submit" />
          <button type="button" class="pbn-eye-btn" data-act="portal:toggle_pw" title="Tampilkan kata sandi">👁</button>
        </div>
      </div>

      <div class="pbn-check-row">
        <label class="pbn-check">
          <input type="checkbox" {rem_chk} data-bind-check="remember_username" />
          <span>Ingat ID Pemain</span>
        </label>
        <span style="font-size:11px;color:#64748B;">v2.13.2 Rust</span>
      </div>

      {err_html}
      {status_html}

      <button type="button" class="pbn-btn-orange" {busy_dis} data-act="auth:submit">{submit_lbl}</button>
      <button type="button" class="pbn-btn-ghost" data-act="auth:toggle_mode">{toggle_lbl}</button>
      <button type="button" class="pbn-btn-ghost" data-act="auth:practice">🎯 Latihan Offline (Bot AI)</button>
    </section>
  </main>

  {modal_html}
</div>"#,
        lobby.live_matches.len(),
        top_logo = brand_logo_html(34),
        hero_logo = brand_logo_html(88),
        card_logo = brand_logo_html(54),
        nav_home = nav_btn(PortalNavTab::Home, "portal:home", "Beranda"),
        nav_rank = nav_btn(PortalNavTab::Ranking, "portal:ranking", "Ranking"),
        nav_maps = nav_btn(PortalNavTab::Maps, "portal:maps", "Mode &amp; Map"),
        nav_reports = nav_btn(PortalNavTab::Reports, "portal:reports", "Laporan"),
        nav_changelog = nav_btn(PortalNavTab::Changelog, "portal:changelog", "v2.13.2"),
        lite_cls = if is_lite { "lite-on" } else { "" },
        lite_lbl = if is_lite { "⚡ Mode LITE: ON" } else { "⚡ Mode LITE" },
        card_sub = if is_reg {
            "Daftar Akun Baru NEON PLAY"
        } else {
            "Masuk ke Lobby Server Indonesia"
        },
        uname = esc_html(&account.login_username),
        uemail = esc_html(&account.login_email),
        upass = esc_html(&account.login_password),
        email_hidden = if is_reg { "" } else { "hidden" },
        rem_chk = if account.remember_username { "checked" } else { "" },
        busy_dis = if account.auth_busy { "disabled" } else { "" },
        submit_lbl = if account.auth_busy {
            "MEMPROSES..."
        } else if is_reg {
            "DAFTAR & MASUK"
        } else {
            "MASUK"
        },
        toggle_lbl = if is_reg {
            "Sudah punya akun? Masuk"
        } else {
            "Buat Akun Baru"
        },
    )
}
