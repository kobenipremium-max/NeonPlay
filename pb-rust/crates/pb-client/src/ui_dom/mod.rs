pub mod helpers;
pub mod match_hud;
pub mod pages;
pub mod portal;
pub mod shell;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::combat::hud_match::MatchOverlayUiState;
use crate::combat::local_bots::LocalBotEntity;
use crate::combat::projectiles::BombModeState;
use crate::combat::shaders::{GlacierNeonMaterialHandles, KillBannerFeedState};
use crate::combat::weapons::{
    ensure_slot_weapon_pooled, EquippedSlotRuntime, PlayerCombatState, ViewmodelPool, WeaponDbRes,
};
use crate::config::ClientBootConfig;
use crate::engine::character::{CrosshairEnemyTarget, RemoteAvatar};
use crate::engine::graphics::{GraphicsQuality, GraphicsRuntimeState, MatchPlayerCamera};
use crate::engine::map_loader::MapRuntimeState;
use crate::net::{NetCommand, NetCommandQueue};
use crate::state::catalog_data::{
    equip_slot_of, item_display_name, AVAILABLE_MAPS, KILLS_TABLE, ROOM_MODES, TIMES_MIN_TABLE,
};
use crate::state::{
    AccountState, AppScreen, ClanMarkParts, ClanState, ClanTab, CurrencyFilter,
    GraphicsHudSettings, GraphicsQuality as SettingsQuality, InventoryState, ItemFilter, ItemTab,
    LobbyPage, LobbyState, MatchHudState, PrivateHubTab, ProfileMissionState, ProfileTab,
    RankingSort, RoomFilter, RoomSortKey, RoomState, SettingsTab, ShopSortMode, ShopState,
    ShopTab, SocialState, SocialTab, UseItemKind, UseItemModalState,
};
use crate::ui::inventory::detect_coupon_kind;
use crate::ui_dom::helpers::DomIconCatalog;
use crate::ui_dom::match_hud::{collect_radar_entities, render_match_hud_html};
#[cfg_attr(not(target_arch = "wasm32"), allow(unused_imports))]
use crate::ui_dom::pages::{
    render_clan_html, render_inventory_html, render_private_hub_modal_html, render_profile_html,
    render_settings_modal_html, render_shop_html, render_social_modal_html,
};
use crate::ui_dom::portal::{render_portal_html, PortalLocalState, PortalNavTab};
use crate::ui_dom::shell::{render_channels_html, render_lobby_html, render_ready_room_html};

#[derive(Debug, Clone)]
pub enum DomEvent {
    Action { act: String, val: String },
    Bind { field: String, value: String },
    BindCheck { field: String, checked: bool },
    PointerLockChanged(bool),
}

#[derive(Resource, Default)]
pub struct DomUiState {
    pub portal: PortalLocalState,
    pub icons: DomIconCatalog,
    pub social_modal_open: bool,
    pub pointer_locked: bool,
    pub last_render_hash: u64,
    pub last_structural_key: u64,
    pub last_match_hud_render_sec: f64,
    pub bgm_started: bool,
    pub fetch_dispatched: bool,
    pub listeners_attached: bool,
}

#[cfg(target_arch = "wasm32")]
mod wasm_bridge {
    use std::cell::RefCell;

    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    use super::{DomEvent, DomIconCatalog};
    use crate::ui_dom::helpers::{CrossHudIndexDoc, CrossIconIndexDoc, V12IconMapDoc};

    thread_local! {
        static EVENT_QUEUE: RefCell<Vec<DomEvent>> = const { RefCell::new(Vec::new()) };
        static ICON_RESULT: RefCell<Option<(Option<CrossIconIndexDoc>, Option<V12IconMapDoc>, Option<CrossHudIndexDoc>)>> = const { RefCell::new(None) };
        static BGM_AUDIO: RefCell<Option<web_sys::HtmlAudioElement>> = const { RefCell::new(None) };
        static LISTENERS_OK: RefCell<bool> = const { RefCell::new(false) };
    }

    pub fn push_event(ev: DomEvent) {
        EVENT_QUEUE.with(|q| q.borrow_mut().push(ev));
    }

    pub fn drain_events() -> Vec<DomEvent> {
        EVENT_QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()))
    }

    pub fn poll_loaded_icons(catalog: &mut DomIconCatalog) -> bool {
        if catalog.loaded {
            return false;
        }
        let res = ICON_RESULT.with(|r| r.borrow_mut().take());
        if let Some((idx, v12, hud)) = res {
            if let Some(d) = idx {
                catalog.index = d;
            }
            if let Some(d) = v12 {
                catalog.v12 = d;
            }
            if let Some(d) = hud {
                catalog.hud = d;
            }
            catalog.loaded = true;
            return true;
        }
        false
    }

    pub fn start_icon_fetch() {
        let origin = web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default();
        wasm_bindgen_futures::spawn_local(async move {
            let client = reqwest::Client::new();
            let idx_url = format!("{origin}/assets/ui/cross/icons/index.json");
            let v12_url = format!("{origin}/assets/ui/icons/v12-map.json");
            let hud_url = format!("{origin}/assets/ui/cross-hud/index.json");

            let idx_doc = match client.get(idx_url).send().await {
                Ok(resp) => resp.json::<CrossIconIndexDoc>().await.ok(),
                Err(_) => None,
            };
            let v12_doc = match client.get(v12_url).send().await {
                Ok(resp) => resp.json::<V12IconMapDoc>().await.ok(),
                Err(_) => None,
            };
            let hud_doc = match client.get(hud_url).send().await {
                Ok(resp) => resp.json::<CrossHudIndexDoc>().await.ok(),
                Err(_) => None,
            };
            ICON_RESULT.with(|r| *r.borrow_mut() = Some((idx_doc, v12_doc, hud_doc)));
        });
    }

    fn find_attr_upward(start: &web_sys::Element, attr: &str) -> Option<(web_sys::Element, String)> {
        let mut cur = Some(start.clone());
        while let Some(el) = cur {
            if let Some(v) = el.get_attribute(attr) {
                if !v.is_empty() {
                    return Some((el, v));
                }
            }
            if let Some(cls) = el.get_attribute("class") {
                if cls.split_whitespace().any(|c| c == "pbn-modal" || c == "neon-modal") {
                    return None;
                }
            }
            cur = el.parent_element();
        }
        None
    }

    pub fn ensure_listeners_attached() {
        let already = LISTENERS_OK.with(|f| *f.borrow());
        if already {
            return;
        }
        let Some(win) = web_sys::window() else { return };
        let Some(doc) = win.document() else { return };
        let Some(root) = doc.get_element_by_id("pb-neon-ui") else { return };

        // Delegated click handler on #pb-neon-ui
        let on_click = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            let Some(target) = ev.target() else { return };
            let Ok(el) = target.dyn_into::<web_sys::Element>() else { return };
            if let Some((hit, act)) = find_attr_upward(&el, "data-act") {
                let val = hit.get_attribute("data-val").unwrap_or_default();
                push_event(DomEvent::Action { act, val });
            }
        });
        let _ = root.add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref());
        on_click.forget();

        // Delegated input handler on #pb-neon-ui
        let on_input = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            let Some(target) = ev.target() else { return };
            let Ok(el) = target.dyn_into::<web_sys::Element>() else { return };
            if let Some(field) = el.get_attribute("data-bind") {
                if let Some(inp) = el.dyn_ref::<web_sys::HtmlInputElement>() {
                    push_event(DomEvent::Bind { field, value: inp.value() });
                } else if let Some(ta) = el.dyn_ref::<web_sys::HtmlTextAreaElement>() {
                    push_event(DomEvent::Bind { field, value: ta.value() });
                } else if let Some(sel) = el.dyn_ref::<web_sys::HtmlSelectElement>() {
                    push_event(DomEvent::Bind { field, value: sel.value() });
                }
            } else if let Some(field) = el.get_attribute("data-bind-check") {
                if let Some(inp) = el.dyn_ref::<web_sys::HtmlInputElement>() {
                    push_event(DomEvent::BindCheck {
                        field,
                        checked: inp.checked(),
                    });
                }
            }
        });
        let _ = root.add_event_listener_with_callback("input", on_input.as_ref().unchecked_ref());
        on_input.forget();

        // Delegated change handler for checkboxes/selects
        let on_change = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            let Some(target) = ev.target() else { return };
            let Ok(el) = target.dyn_into::<web_sys::Element>() else { return };
            if let Some(field) = el.get_attribute("data-bind-check") {
                if let Some(inp) = el.dyn_ref::<web_sys::HtmlInputElement>() {
                    push_event(DomEvent::BindCheck {
                        field,
                        checked: inp.checked(),
                    });
                }
            }
        });
        let _ = root.add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref());
        on_change.forget();

        // Delegated Enter-key handler for inputs with data-enter
        let on_keydown = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |ev: web_sys::KeyboardEvent| {
            if ev.key() != "Enter" {
                return;
            }
            let Some(target) = ev.target() else { return };
            let Ok(el) = target.dyn_into::<web_sys::Element>() else { return };
            if let Some(act) = el.get_attribute("data-enter") {
                if !act.is_empty() {
                    ev.prevent_default();
                    let val = el.get_attribute("data-val").unwrap_or_default();
                    push_event(DomEvent::Action { act, val });
                }
            }
        });
        let _ = root.add_event_listener_with_callback("keydown", on_keydown.as_ref().unchecked_ref());
        on_keydown.forget();

        // Pointer-lock change listener + click-on-canvas pointer lock when InMatch
        let doc_pl = doc.clone();
        let on_pl = Closure::<dyn FnMut(web_sys::Event)>::new(move |_ev: web_sys::Event| {
            let locked = doc_pl.pointer_lock_element().is_some();
            push_event(DomEvent::PointerLockChanged(locked));
        });
        let _ = doc.add_event_listener_with_callback("pointerlockchange", on_pl.as_ref().unchecked_ref());
        on_pl.forget();

        LISTENERS_OK.with(|f| *f.borrow_mut() = true);
    }

    pub fn request_canvas_pointer_lock() {
        let Some(win) = web_sys::window() else { return };
        let Some(doc) = win.document() else { return };
        if let Some(canvas) = doc.get_element_by_id("pb-canvas") {
            canvas.request_pointer_lock();
        }
    }

    pub fn exit_pointer_lock() {
        let Some(win) = web_sys::window() else { return };
        let Some(doc) = win.document() else { return };
        if doc.pointer_lock_element().is_some() {
            doc.exit_pointer_lock();
        }
    }

    pub fn active_input_inside_ui() -> Option<String> {
        let win = web_sys::window()?;
        let doc = win.document()?;
        let active = doc.active_element()?;
        let tag = active.tag_name();
        if tag == "INPUT" || tag == "TEXTAREA" || tag == "SELECT" {
            let root = doc.get_element_by_id("pb-neon-ui")?;
            if root.contains(Some(&active)) {
                return Some(active.get_attribute("data-bind").unwrap_or_default());
            }
        }
        None
    }

    pub fn set_root_html(html: &str) {
        let Some(win) = web_sys::window() else { return };
        let Some(doc) = win.document() else { return };
        let Some(root) = doc.get_element_by_id("pb-neon-ui") else { return };
        root.set_inner_html(html);
    }

    pub fn sync_bgm(should_play: bool, volume: f32) {
        BGM_AUDIO.with(|slot| {
            let mut b = slot.borrow_mut();
            if should_play && b.is_none() {
                if let Ok(aud) = web_sys::HtmlAudioElement::new_with_src("/assets/sfx/cross/PB_BGM_NO4_2.ogg") {
                    aud.set_loop(true);
                    aud.set_volume((volume as f64).clamp(0.0, 1.0));
                    let _ = aud.play();
                    *b = Some(aud);
                }
            } else if let Some(aud) = b.as_ref() {
                aud.set_volume((volume as f64).clamp(0.0, 1.0));
                if should_play {
                    if aud.paused() {
                        let _ = aud.play();
                    }
                } else if !aud.paused() {
                    let _ = aud.pause();
                }
            }
        });
    }
}

#[derive(SystemParam)]
pub struct UiDomStates<'w> {
    screen: Res<'w, State<AppScreen>>,
    next_screen: ResMut<'w, NextState<AppScreen>>,
    dom: ResMut<'w, DomUiState>,
    account: ResMut<'w, AccountState>,
    lobby: ResMut<'w, LobbyState>,
    room: ResMut<'w, RoomState>,
    shop: ResMut<'w, ShopState>,
    inventory: ResMut<'w, InventoryState>,
    clan: ResMut<'w, ClanState>,
    social: ResMut<'w, SocialState>,
    profile: ResMut<'w, ProfileMissionState>,
    settings: ResMut<'w, GraphicsHudSettings>,
    net_q: ResMut<'w, NetCommandQueue>,
}

#[derive(SystemParam)]
pub struct UiDomMatchRef<'w> {
    hud: ResMut<'w, MatchHudState>,
    ui_state: ResMut<'w, MatchOverlayUiState>,
    combat: ResMut<'w, PlayerCombatState>,
    bomb: Res<'w, BombModeState>,
    banners: Res<'w, KillBannerFeedState>,
    gfx: ResMut<'w, GraphicsRuntimeState>,
    weapon_db: Res<'w, WeaponDbRes>,
    map_state: Res<'w, MapRuntimeState>,
    crosshair_target: Res<'w, CrosshairEnemyTarget>,
    boot: Res<'w, ClientBootConfig>,
    asset_server: Res<'w, AssetServer>,
    pool: ResMut<'w, ViewmodelPool>,
    ext_handles: Option<Res<'w, GlacierNeonMaterialHandles>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

#[derive(SystemParam)]
pub struct UiDomSceneQueries<'w, 's> {
    bots_q: Query<'w, 's, &'static LocalBotEntity>,
    avatars_q: Query<'w, 's, &'static RemoteAvatar>,
    cam_q: Query<'w, 's, Entity, With<MatchPlayerCamera>>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    time: Res<'w, Time>,
}

pub struct PbDomUiPlugin;

impl Plugin for PbDomUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DomUiState>().add_systems(
            Update,
            (
                init_dom_ui_system,
                process_dom_events_and_render_system,
            )
                .chain(),
        );
    }
}

fn init_dom_ui_system(mut dom: ResMut<DomUiState>) {
    #[cfg(target_arch = "wasm32")]
    {
        if !dom.listeners_attached {
            wasm_bridge::ensure_listeners_attached();
            dom.listeners_attached = true;
        }
        if !dom.fetch_dispatched {
            dom.fetch_dispatched = true;
            wasm_bridge::start_icon_fetch();
        }
        if wasm_bridge::poll_loaded_icons(&mut dom.icons) {
            dom.last_render_hash = 0;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = &mut dom;
}

fn compute_structural_key(
    screen: AppScreen,
    dom: &DomUiState,
    account: &AccountState,
    lobby: &LobbyState,
    room: &RoomState,
    shop: &ShopState,
    inventory: &InventoryState,
    clan: &ClanState,
    social: &SocialState,
    profile: &ProfileMissionState,
    settings: &GraphicsHudSettings,
    hud: &MatchHudState,
    ui_state: &MatchOverlayUiState,
) -> u64 {
    let mut h = DefaultHasher::new();
    std::mem::discriminant(&screen).hash(&mut h);
    std::mem::discriminant(&dom.portal.active_tab).hash(&mut h);
    dom.portal.show_password.hash(&mut h);
    account.register_mode.hash(&mut h);
    account.auth_busy.hash(&mut h);
    account.auth_error.hash(&mut h);
    lobby.servers.len().hash(&mut h);
    lobby.channels.len().hash(&mut h);
    lobby.selected_server.hash(&mut h);
    lobby.rooms.len().hash(&mut h);
    lobby.selected_room_id.hash(&mut h);
    lobby.password_prompt_room_id.hash(&mut h);
    lobby.create_room_open.hash(&mut h);
    lobby.private_hub_open.hash(&mut h);
    std::mem::discriminant(&lobby.private_hub_tab).hash(&mut h);
    lobby.ranking_modal_open.hash(&mut h);
    std::mem::discriminant(&lobby.active_page).hash(&mut h);
    std::mem::discriminant(&lobby.room_filter).hash(&mut h);
    std::mem::discriminant(&lobby.room_sort_key).hash(&mut h);
    lobby.room_sort_desc.hash(&mut h);
    room.room_settings_open.hash(&mut h);
    room.selected_player_modal.open.hash(&mut h);
    std::mem::discriminant(&shop.category_tab).hash(&mut h);
    std::mem::discriminant(&shop.sub_filter).hash(&mut h);
    std::mem::discriminant(&shop.currency_filter).hash(&mut h);
    std::mem::discriminant(&shop.sort_mode).hash(&mut h);
    shop.gift_modal_open.hash(&mut h);
    shop.selected_good_id.hash(&mut h);
    std::mem::discriminant(&inventory.category_tab).hash(&mut h);
    inventory.sort_az.hash(&mut h);
    inventory.use_modal.is_some().hash(&mut h);
    inventory.selected_object_id.hash(&mut h);
    std::mem::discriminant(&clan.active_tab).hash(&mut h);
    clan.create_modal_open.hash(&mut h);
    dom.social_modal_open.hash(&mut h);
    std::mem::discriminant(&social.active_tab).hash(&mut h);
    std::mem::discriminant(&profile.active_tab).hash(&mut h);
    settings.settings_open.hash(&mut h);
    std::mem::discriminant(&settings.settings_tab).hash(&mut h);
    hud.pause_menu_open.hash(&mut h);
    hud.respawn_menu_open.hash(&mut h);
    hud.scoreboard_open.hash(&mut h);
    hud.vote_kick_open.hash(&mut h);
    ui_state.respawn_slot_tab.hash(&mut h);
    dom.icons.loaded.hash(&mut h);
    h.finish()
}

#[allow(clippy::too_many_arguments)]
fn process_dom_events_and_render_system(
    mut commands: Commands,
    mut st: UiDomStates,
    mut m: UiDomMatchRef,
    q: UiDomSceneQueries,
) {
    // Handle F5 VoteKick shortcut during match
    if *st.screen.get() == AppScreen::InMatch && q.keys.just_pressed(KeyCode::F5) {
        m.hud.vote_kick_open = !m.hud.vote_kick_open;
    }

    #[cfg(target_arch = "wasm32")]
    {
        let events = wasm_bridge::drain_events();
        for ev in events {
            match ev {
                DomEvent::PointerLockChanged(locked) => {
                    st.dom.pointer_locked = locked;
                }
                DomEvent::Bind { field, value } => {
                    handle_dom_bind(&field, value, &mut st, &mut m);
                }
                DomEvent::BindCheck { field, checked } => {
                    handle_dom_bind_check(&field, checked, &mut st);
                }
                DomEvent::Action { act, val } => {
                    if !st.dom.bgm_started {
                        st.dom.bgm_started = true;
                    }
                    handle_dom_action(&act, &val, &mut commands, &mut st, &mut m, &q);
                }
            }
        }

        let in_match = *st.screen.get() == AppScreen::InMatch;
        wasm_bridge::sync_bgm(
            st.dom.bgm_started && !in_match,
            st.settings.master_volume * st.settings.bgm_volume,
        );

        let cur_screen = *st.screen.get();
        let mut html = render_screen_html(cur_screen, &st, &m, &q);
        // Append shared global modals when in Channels/Lobby/ReadyRoom
        if matches!(
            cur_screen,
            AppScreen::Channels | AppScreen::Lobby | AppScreen::ReadyRoom
        ) {
            if st.dom.social_modal_open {
                html.push_str(&render_social_modal_html(&st.social));
            }
            if st.lobby.private_hub_open {
                html.push_str(&render_private_hub_modal_html(&st.lobby));
            }
            if st.settings.settings_open {
                html.push_str(&render_settings_modal_html(&st.settings));
            }
        }

        let sk = compute_structural_key(
            cur_screen,
            &st.dom,
            &st.account,
            &st.lobby,
            &st.room,
            &st.shop,
            &st.inventory,
            &st.clan,
            &st.social,
            &st.profile,
            &st.settings,
            &m.hud,
            &m.ui_state,
        );
        let mut hasher = DefaultHasher::new();
        html.hash(&mut hasher);
        let content_hash = hasher.finish();

        if content_hash != st.dom.last_render_hash {
            let input_focused = wasm_bridge::active_input_inside_ui().is_some();
            let now_sec = q.time.elapsed_secs_f64();
            let structural_changed = sk != st.dom.last_structural_key;
            let throttled_in_match = cur_screen == AppScreen::InMatch
                && !structural_changed
                && (now_sec - st.dom.last_match_hud_render_sec) < 0.25;
            if (!input_focused || structural_changed) && !throttled_in_match {
                wasm_bridge::set_root_html(&html);
                st.dom.last_render_hash = content_hash;
                st.dom.last_structural_key = sk;
                if cur_screen == AppScreen::InMatch {
                    st.dom.last_match_hud_render_sec = now_sec;
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (&mut commands, &mut st, &mut m, &q);
    }
}

fn render_screen_html(
    screen: AppScreen,
    st: &UiDomStates,
    m: &UiDomMatchRef,
    q: &UiDomSceneQueries,
) -> String {
    let unread = st.social.notes.iter().filter(|n| n.is_unread()).count();
    let s = &st.profile.season;
    match screen {
        AppScreen::Login => render_portal_html(&st.account, &st.lobby, &st.settings, &st.dom.portal),
        AppScreen::Channels => render_channels_html(
            &st.account,
            &st.lobby,
            s.wins,
            s.loses,
            s.kills,
            s.deaths,
            s.headshots,
        ),
        AppScreen::Lobby => match st.lobby.active_page {
            LobbyPage::Shop => render_shop_html(
                &st.account,
                &st.lobby,
                &st.shop,
                &m.weapon_db,
                &st.dom.icons,
                unread,
            ),
            LobbyPage::Inventory => render_inventory_html(
                &st.account,
                &st.lobby,
                &st.inventory,
                &m.weapon_db,
                &st.dom.icons,
                unread,
            ),
            LobbyPage::Clan => render_clan_html(&st.account, &st.lobby, &st.clan, unread),
            LobbyPage::Profile => {
                render_profile_html(&st.account, &st.lobby, &st.profile, unread)
            }
            LobbyPage::Main | LobbyPage::Social | LobbyPage::Settings => render_lobby_html(
                &st.account,
                &st.lobby,
                st.inventory.team_preview,
                &m.weapon_db,
                &st.dom.icons,
                unread,
                s.wins,
                s.loses,
                s.kills,
                s.deaths,
                s.headshots,
            ),
        },
        AppScreen::ReadyRoom => render_ready_room_html(
            &st.account,
            &st.lobby,
            &st.room,
            &m.weapon_db,
            &st.dom.icons,
            unread,
        ),
        AppScreen::InMatch => {
            let (bots, avatars) = collect_radar_entities(&q.bots_q, &q.avatars_q);
            render_match_hud_html(
                &m.hud,
                &m.ui_state,
                &m.combat,
                &m.bomb,
                &m.banners,
                &st.room,
                &st.settings,
                &m.gfx,
                &m.weapon_db,
                &m.map_state,
                &m.crosshair_target,
                &st.dom.icons,
                &bots,
                &avatars,
                st.dom.pointer_locked,
            )
        }
    }
}

fn handle_dom_bind(field: &str, value: String, st: &mut UiDomStates, m: &mut UiDomMatchRef) {
    match field {
        "login_username" => st.account.login_username = value,
        "login_password" => st.account.login_password = value,
        "login_email" => st.account.login_email = value,
        "room_search" => st.lobby.room_search = value,
        "room_password_draft" => st.lobby.room_password_draft = value,
        "lobby_chat" => st.lobby.chat_draft = value,
        "create_room_name" => st.lobby.create_room_draft.name = value,
        "create_room_pwd" => {
            st.lobby.create_room_draft.password_enabled = !value.is_empty();
            st.lobby.create_room_draft.password = value;
        }
        "room_chat" => st.room.chat_draft = value,
        "shop_search" => st.shop.search_query = value,
        "gift_nick" => st.shop.gift_target_nick = value,
        "gift_msg" => st.shop.gift_message = value,
        "inv_search" => st.inventory.search_query = value,
        "coupon_text" => {
            if let Some(cm) = st.inventory.use_modal.as_mut() {
                cm.text_input = value;
            }
        }
        "coupon_rank" => {
            if let Some(cm) = st.inventory.use_modal.as_mut() {
                if let Ok(r) = value.parse::<u8>() {
                    cm.fake_rank = r.min(55);
                }
            }
        }
        "coupon_slot" => {
            if let Some(cm) = st.inventory.use_modal.as_mut() {
                if let Ok(s) = value.parse::<u8>() {
                    cm.inspector_slot = s.min(15);
                }
            }
        }
        "clan_browser_search" => st.clan.browser_search = value,
        "clan_chat" => st.clan.chat_draft = value,
        "clan_create_name" => st.clan.create_name_draft = value,
        "clan_create_intro" => st.clan.create_intro_draft = value,
        "social_add_nick" => st.social.add_friend_nick = value,
        "note_to" => st.social.note_to_nick = value,
        "note_text" => st.social.note_text = value,
        "redeem_code" => st.lobby.redeem_code_draft = value,
        "report_target" => st.lobby.report_target_nick = value,
        "report_desc" => st.lobby.report_description = value,
        "set_sens" => {
            if let Ok(v) = value.parse::<f32>() {
                st.settings.mouse_sensitivity = v.clamp(0.1, 3.0);
            }
        }
        "set_fov" => {
            if let Ok(v) = value.parse::<f32>() {
                st.settings.fov = v.clamp(60.0, 100.0);
            }
        }
        "set_bgm" => {
            if let Ok(v) = value.parse::<f32>() {
                st.settings.bgm_volume = v.clamp(0.0, 1.0);
            }
        }
        "set_sfx" => {
            if let Ok(v) = value.parse::<f32>() {
                st.settings.sfx_volume = v.clamp(0.0, 1.0);
            }
        }
        "hud_respawn_search" => {
            m.ui_state.respawn_search = value;
        }
        _ => {}
    }
}

fn handle_dom_bind_check(field: &str, checked: bool, st: &mut UiDomStates) {
    match field {
        "remember_username" => st.account.remember_username = checked,
        "set_invert_y" => st.settings.invert_mouse_y = checked,
        "set_ally_nick" => st.settings.show_ally_nick = checked,
        "set_radio" => st.settings.radio_message = checked,
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_dom_action(
    act: &str,
    val: &str,
    commands: &mut Commands,
    st: &mut UiDomStates,
    m: &mut UiDomMatchRef,
    q: &UiDomSceneQueries,
) {
    match act {
        // -------- Portal (matches portal.rs data-act="portal:*" / "auth:*") --------
        "portal:home" | "portal_close_modal" => st.dom.portal.active_tab = PortalNavTab::Home,
        "portal:ranking" => {
            st.net_q.push(NetCommand::RefreshRanking(st.lobby.ranking_sort));
            st.dom.portal.active_tab = PortalNavTab::Ranking;
        }
        "portal:maps" => st.dom.portal.active_tab = PortalNavTab::Maps,
        "portal:reports" => {
            st.net_q.push(NetCommand::RefreshReports);
            st.dom.portal.active_tab = PortalNavTab::Reports;
        }
        "portal:changelog" => st.dom.portal.active_tab = PortalNavTab::Changelog,
        "portal:toggle_pw" | "toggle_show_pw" => {
            st.dom.portal.show_password = !st.dom.portal.show_password;
        }
        "portal:toggle_lite" | "toggle_lite" => {
            st.settings.quality = if st.settings.quality == SettingsQuality::Lite {
                SettingsQuality::Standar
            } else {
                SettingsQuality::Lite
            };
        }
        "portal:rank_sort:exp" => {
            st.lobby.ranking_sort = RankingSort::Exp;
            st.net_q.push(NetCommand::RefreshRanking(RankingSort::Exp));
        }
        "portal:rank_sort:kills" => {
            st.lobby.ranking_sort = RankingSort::Kills;
            st.net_q.push(NetCommand::RefreshRanking(RankingSort::Kills));
        }
        "portal:rank_sort:wins" => {
            st.lobby.ranking_sort = RankingSort::Wins;
            st.net_q.push(NetCommand::RefreshRanking(RankingSort::Wins));
        }
        "portal:rank_sort:hs" => {
            st.lobby.ranking_sort = RankingSort::Headshots;
            st.net_q.push(NetCommand::RefreshRanking(RankingSort::Headshots));
        }
        "auth:toggle_mode" => {
            st.account.register_mode = !st.account.register_mode;
            st.account.auth_error = None;
        }
        "auth:practice" => {
            st.net_q.push(NetCommand::StartPracticeMatch);
        }
        "auth:submit" | "auth_submit" => {
            if st.account.register_mode {
                st.net_q.push(NetCommand::Register {
                    username: st.account.login_username.clone(),
                    password: st.account.login_password.clone(),
                    email: st.account.login_email.clone(),
                });
            } else {
                st.net_q.push(NetCommand::Login {
                    username: st.account.login_username.clone(),
                    password: st.account.login_password.clone(),
                });
            }
        }
        "portal_nav" => {
            st.dom.portal.active_tab = match val {
                "ranking" => {
                    st.net_q.push(NetCommand::RefreshRanking(st.lobby.ranking_sort));
                    PortalNavTab::Ranking
                }
                "maps" => PortalNavTab::Maps,
                "reports" => {
                    st.net_q.push(NetCommand::RefreshReports);
                    PortalNavTab::Reports
                }
                "changelog" => PortalNavTab::Changelog,
                _ => PortalNavTab::Home,
            };
        }
        "auth_mode" => {
            st.account.register_mode = val == "register";
            st.account.auth_error = None;
        }
        "rank_sort" => {
            let s = match val {
                "kills" | "kd" => RankingSort::Kills,
                "hs" => RankingSort::Headshots,
                "wins" => RankingSort::Wins,
                _ => RankingSort::Exp,
            };
            st.lobby.ranking_sort = s;
            st.net_q.push(NetCommand::RefreshRanking(s));
        }

        // -------- Server / Channels / Navigation --------
        "select_server" => {
            if let Ok(idx) = val.parse::<usize>() {
                st.net_q.push(NetCommand::SelectServer { server_idx: idx });
            }
        }
        "select_channel" => {
            if let Ok(ch) = val.parse::<u16>() {
                st.net_q.push(NetCommand::SelectChannel { channel_id: ch });
            }
        }
        "refresh_channels" => st.net_q.push(NetCommand::RefreshChannels),
        "back_channels" => st.next_screen.set(AppScreen::Channels),
        "logout" => st.net_q.push(NetCommand::Logout),
        "nav" => {
            let page = match val {
                "shop" => {
                    if !st.shop.catalog_loaded {
                        st.net_q.push(NetCommand::RequestShopCatalog);
                    }
                    LobbyPage::Shop
                }
                "inv" => LobbyPage::Inventory,
                "clan" => LobbyPage::Clan,
                "prof" => LobbyPage::Profile,
                _ => LobbyPage::Main,
            };
            st.net_q.push(NetCommand::EnterLobbyPage(page));
        }
        "open_private" => {
            st.lobby.private_hub_open = true;
            st.net_q.push(NetCommand::FetchPrivateStatus);
        }
        "close_private" => st.lobby.private_hub_open = false,
        "open_social" => st.dom.social_modal_open = true,
        "close_social" => st.dom.social_modal_open = false,
        "open_settings" => {
            st.settings.settings_open = true;
            st.net_q.push(NetCommand::RefreshCacheStats);
        }
        "close_settings" => st.settings.settings_open = false,

        // -------- Lobby & Rooms --------
        "preview_team" => {
            st.inventory.team_preview = if val == "1" { 1 } else { 0 };
        }
        "refresh_rooms" => st.net_q.push(NetCommand::RefreshRoomList),
        "room_filter" => {
            st.lobby.room_filter = match val {
                "open" => RoomFilter::Open,
                "tdm" => RoomFilter::TeamDeathmatch,
                "bomb" => RoomFilter::BombMission,
                "ai" => RoomFilter::AiBot,
                _ => RoomFilter::All,
            };
        }
        "room_sort" => {
            let key = match val {
                "title" => RoomSortKey::Title,
                "players" => RoomSortKey::Players,
                "state" => RoomSortKey::State,
                _ => RoomSortKey::RoomId,
            };
            if st.lobby.room_sort_key == key {
                st.lobby.room_sort_desc = !st.lobby.room_sort_desc;
            } else {
                st.lobby.room_sort_key = key;
                st.lobby.room_sort_desc = false;
            }
        }
        "select_room" => {
            if let Ok(rid) = val.parse::<i32>() {
                st.lobby.selected_room_id = Some(rid);
            }
        }
        "join_selected_room" => {
            if let Some(rid) = st.lobby.selected_room_id {
                try_join_room_dom(&mut st.lobby, &mut st.net_q, rid);
            }
        }
        "join_room_id" => {
            if let Ok(rid) = val.parse::<i32>() {
                st.lobby.selected_room_id = Some(rid);
                try_join_room_dom(&mut st.lobby, &mut st.net_q, rid);
            }
        }
        "submit_room_pwd" => {
            if let Some(rid) = st.lobby.password_prompt_room_id {
                st.net_q.push(NetCommand::JoinRoom {
                    room_id: rid,
                    password: st.lobby.room_password_draft.clone(),
                    stealth: false,
                });
            }
        }
        "cancel_room_pwd" => {
            st.lobby.password_prompt_room_id = None;
            st.lobby.room_password_draft.clear();
        }
        "send_lobby_chat" => {
            let txt = st.lobby.chat_draft.trim().to_string();
            if !txt.is_empty() {
                st.net_q.push(NetCommand::SendLobbyChat {
                    channel_type: 1,
                    text: txt,
                });
                st.lobby.chat_draft.clear();
            }
        }
        "start_practice" => st.net_q.push(NetCommand::StartPracticeMatch),
        "open_create_room" => st.lobby.create_room_open = true,
        "close_create_room" => st.lobby.create_room_open = false,
        "create_map" => {
            let dir: isize = val.parse().unwrap_or(1);
            let cur = AVAILABLE_MAPS
                .iter()
                .position(|mm| mm.map_id == st.lobby.create_room_draft.map_id)
                .unwrap_or(0) as isize;
            let n = AVAILABLE_MAPS.len() as isize;
            st.lobby.create_room_draft.map_id =
                AVAILABLE_MAPS[(cur + dir).rem_euclid(n) as usize].map_id;
        }
        "create_mode" => {
            let dir: isize = val.parse().unwrap_or(1);
            let n = ROOM_MODES.len() as isize;
            let next = (st.lobby.create_room_draft.mode_index as isize + dir).rem_euclid(n) as usize;
            st.lobby.create_room_draft.mode_index = next;
            let rm = &ROOM_MODES[next];
            st.lobby.create_room_draft.ai_mode = rm.stage == 2 || rm.stage == 4 || rm.stage == 6;
        }
        "create_max_players" => {
            st.lobby.create_room_draft.max_players = match st.lobby.create_room_draft.max_players {
                4 => 8,
                8 => 10,
                10 => 16,
                _ => 4,
            };
        }
        "create_toggle_ai" => {
            st.lobby.create_room_draft.ai_mode = !st.lobby.create_room_draft.ai_mode;
        }
        "submit_create_room" => st.net_q.push(NetCommand::CreateRoom),

        // -------- Ready Room --------
        "leave_room" => st.net_q.push(NetCommand::LeaveRoom),
        "toggle_ready" => st.net_q.push(NetCommand::ToggleReady { gm_observer: false }),
        "swap_team" => {
            let team = if val == "1" { 1 } else { 0 };
            st.net_q.push(NetCommand::SwapTeam { target_team: team });
        }
        "click_room_slot" => {
            if let Ok(slot_idx) = val.parse::<u8>() {
                let s = &st.room.slots[slot_idx as usize];
                if !s.nick.is_empty() && s.state >= 3 {
                    st.net_q.push(NetCommand::InspectRoomSlot {
                        target_slot: slot_idx,
                    });
                } else if slot_idx < 16 {
                    st.net_q.push(NetCommand::ChangeSlot {
                        target_slot: slot_idx,
                    });
                }
            }
        }
        "open_room_settings" => st.room.room_settings_open = true,
        "close_room_settings" => st.room.room_settings_open = false,
        "room_map" => {
            let dir: isize = val.parse().unwrap_or(1);
            let cur = AVAILABLE_MAPS
                .iter()
                .position(|mm| mm.map_id == st.room.map_id)
                .unwrap_or(0) as isize;
            st.room.map_id = AVAILABLE_MAPS[(cur + dir).rem_euclid(AVAILABLE_MAPS.len() as isize) as usize].map_id;
        }
        "room_mode" => {
            let dir: isize = val.parse().unwrap_or(1);
            let cur = ROOM_MODES
                .iter()
                .position(|rm| {
                    rm.rule == st.room.rule
                        && rm.stage == st.room.stage
                        && rm.room_type == st.room.room_type
                })
                .unwrap_or(0) as isize;
            let next = &ROOM_MODES[(cur + dir).rem_euclid(ROOM_MODES.len() as isize) as usize];
            st.room.rule = next.rule;
            st.room.stage = next.stage;
            st.room.room_type = next.room_type;
        }
        "room_time" => {
            let dir: isize = val.parse().unwrap_or(1);
            let cur = TIMES_MIN_TABLE
                .iter()
                .position(|&v| v == st.room.time_limit as u16)
                .unwrap_or(2) as isize;
            st.room.time_limit =
                TIMES_MIN_TABLE[(cur + dir).rem_euclid(TIMES_MIN_TABLE.len() as isize) as usize] as u8;
        }
        "room_kill" => {
            let dir: isize = val.parse().unwrap_or(1);
            let cur = KILLS_TABLE
                .iter()
                .position(|&v| v == st.room.kill_limit as u16)
                .unwrap_or(0) as isize;
            st.room.kill_limit =
                KILLS_TABLE[(cur + dir).rem_euclid(KILLS_TABLE.len() as isize) as usize] as u8;
        }
        "apply_room_settings" => st.net_q.push(NetCommand::ApplyRoomSettings),
        "send_room_chat" => {
            let txt = st.room.chat_draft.trim().to_string();
            if !txt.is_empty() {
                st.net_q.push(NetCommand::SendLobbyChat {
                    channel_type: 1,
                    text: txt,
                });
                st.room.chat_draft.clear();
            }
        }
        "close_player_modal" => st.room.selected_player_modal.open = false,
        "modal_add_friend" => {
            st.net_q.push(NetCommand::InviteFriend(val.to_string()));
            st.room.selected_player_modal.open = false;
        }
        "modal_whisper" => {
            st.social.note_to_nick = val.to_string();
            st.social.active_tab = SocialTab::Notes;
            st.room.selected_player_modal.open = false;
            st.dom.social_modal_open = true;
        }
        "modal_transfer_host" => {
            if let Ok(slot) = val.parse::<u8>() {
                st.net_q.push(NetCommand::TransferHost { target_slot: slot });
                st.room.selected_player_modal.open = false;
            }
        }
        "modal_kick_slot" => {
            if let Ok(slot) = val.parse::<u8>() {
                st.net_q.push(NetCommand::KickRoomSlot { target_slot: slot });
                st.room.selected_player_modal.open = false;
            }
        }

        // -------- Shop --------
        "shop_tab" => {
            st.shop.category_tab = match val {
                "limited" => ShopTab::Limited,
                "vip" => ShopTab::Vip,
                "chara" => ShopTab::Chara,
                "item" => ShopTab::Item,
                _ => ShopTab::Weapon,
            };
        }
        "shop_sub" => {
            st.shop.sub_filter = match val {
                "primary" => ItemFilter::Primary,
                "secondary" => ItemFilter::Secondary,
                "melee" => ItemFilter::Melee,
                "throw" => ItemFilter::Throw,
                "special" => ItemFilter::Special,
                "chara" => ItemFilter::Chara,
                "head" => ItemFilter::Head,
                "face" => ItemFilter::Face,
                "beret" => ItemFilter::Beret,
                "parts" => ItemFilter::Parts,
                _ => ItemFilter::All,
            };
        }
        "shop_curr" => {
            st.shop.currency_filter = match val {
                "gold" => CurrencyFilter::Gold,
                "cash" => CurrencyFilter::Cash,
                _ => CurrencyFilter::All,
            };
        }
        "shop_cycle_sort" => {
            st.shop.sort_mode = match st.shop.sort_mode {
                ShopSortMode::NameAsc => ShopSortMode::NameDesc,
                ShopSortMode::NameDesc => ShopSortMode::PriceAsc,
                ShopSortMode::PriceAsc => ShopSortMode::PriceDesc,
                ShopSortMode::PriceDesc => ShopSortMode::Featured,
                ShopSortMode::Featured => ShopSortMode::NameAsc,
            };
        }
        "shop_reset" => {
            st.shop.search_query.clear();
            st.shop.sub_filter = ItemFilter::All;
            st.shop.currency_filter = CurrencyFilter::All;
            st.shop.sort_mode = ShopSortMode::NameAsc;
        }
        "shop_select" => {
            if let Ok(gid) = val.parse::<u32>() {
                st.shop.selected_good_id = Some(gid);
            }
        }
        "shop_buy_gold" => {
            if let Ok(gid) = val.parse::<u32>() {
                st.net_q.push(NetCommand::BuyShopGood {
                    good_id: gid,
                    use_cash: false,
                });
            }
        }
        "shop_buy_cash" => {
            if let Ok(gid) = val.parse::<u32>() {
                st.net_q.push(NetCommand::BuyShopGood {
                    good_id: gid,
                    use_cash: true,
                });
            }
        }
        "shop_open_gift" => st.shop.gift_modal_open = true,
        "shop_close_gift" => st.shop.gift_modal_open = false,
        "shop_submit_gift" => {
            if let Some(gid) = st.shop.selected_good_id {
                st.net_q.push(NetCommand::GiftShopGood {
                    good_id: gid,
                    use_cash: st.shop.buy_with_cash,
                    target_nick: st.shop.gift_target_nick.clone(),
                    message: st.shop.gift_message.clone(),
                });
                st.shop.gift_modal_open = false;
            }
        }

        // -------- Inventory & Coupons --------
        "inv_tab" => {
            st.inventory.category_tab = match val {
                "chara" => ItemTab::Chara,
                "item" => ItemTab::Item,
                _ => ItemTab::Weapon,
            };
        }
        "inv_toggle_sort" => st.inventory.sort_az = !st.inventory.sort_az,
        "inv_select" => {
            if let Ok(oid) = val.parse::<u32>() {
                st.inventory.selected_object_id = Some(oid);
            }
        }
        "inv_equip" => {
            if let Ok(oid) = val.parse::<u32>() {
                let slot = st
                    .inventory
                    .owned_items
                    .iter()
                    .find(|i| i.object_id == oid)
                    .and_then(|i| equip_slot_of(i.item_id))
                    .unwrap_or(0) as u8;
                st.net_q.push(NetCommand::EquipSingleItem { object_id: oid, slot });
            }
        }
        "inv_delete" => {
            if let Ok(oid) = val.parse::<u32>() {
                st.net_q.push(NetCommand::DeleteInventoryItem { object_id: oid });
            }
        }
        "inv_use_coupon" => {
            if let Ok(oid) = val.parse::<u32>() {
                if let Some(item) = st.inventory.owned_items.iter().find(|i| i.object_id == oid) {
                    if let Some(kind) = detect_coupon_kind(item.item_id) {
                        st.inventory.use_modal = Some(UseItemModalState {
                            object_id: item.object_id,
                            item_id: item.item_id,
                            title: item_display_name(item.item_id),
                            kind,
                            text_input: String::new(),
                            color_index: 1,
                            fake_rank: (st.account.fake_rank.max(1) as u8).clamp(1, 55),
                            inspector_slot: 0,
                            clan_mark: ClanMarkParts::decode(st.account.clan_logo).unwrap_or_default(),
                            availability_msg: None,
                            feedback: None,
                            busy: false,
                        });
                    }
                }
            }
        }
        "coupon_close" => st.inventory.use_modal = None,
        "coupon_color" => {
            if let Ok(idx) = val.parse::<u8>() {
                if let Some(cm) = st.inventory.use_modal.as_mut() {
                    cm.color_index = idx;
                }
            }
        }
        "coupon_apply" => {
            if let Some(cm) = st.inventory.use_modal.clone() {
                match cm.kind {
                    UseItemKind::ChangeNick | UseItemKind::ChangeClanName | UseItemKind::FakeNick => {
                        st.net_q.push(NetCommand::UseCouponItemStr {
                            object_id: cm.object_id,
                            text: cm.text_input,
                        });
                    }
                    UseItemKind::FakeRank => st.net_q.push(NetCommand::UseCouponItemArg {
                        object_id: cm.object_id,
                        arg: cm.fake_rank as u32,
                    }),
                    UseItemKind::NickColor
                    | UseItemKind::MuzzleFlashColor
                    | UseItemKind::ClanNameColor => st.net_q.push(NetCommand::UseCouponItemArg {
                        object_id: cm.object_id,
                        arg: cm.color_index as u32,
                    }),
                    UseItemKind::CrosshairColor | UseItemKind::NickBorderColor => {
                        st.net_q.push(NetCommand::UseCouponItemByte {
                            object_id: cm.object_id,
                            value: cm.color_index,
                        });
                    }
                    UseItemKind::ClanMarkPicker => st.net_q.push(NetCommand::UseCouponItemArg {
                        object_id: cm.object_id,
                        arg: cm.clan_mark.encode(),
                    }),
                    UseItemKind::StatReset => st.net_q.push(NetCommand::UseCouponItemByte {
                        object_id: cm.object_id,
                        value: 1,
                    }),
                    UseItemKind::PbInspector => st.net_q.push(NetCommand::UsePbInspector {
                        object_id: cm.object_id,
                        target_slot: cm.inspector_slot,
                    }),
                }
            }
        }

        // -------- Clan --------
        "clan_tab" => {
            st.clan.active_tab = match val {
                "members" => ClanTab::Members,
                "browser" => {
                    st.net_q.push(NetCommand::RefreshClanList);
                    ClanTab::Browser
                }
                "applicants" => ClanTab::Applicants,
                "chat" => ClanTab::Chat,
                "war" => {
                    st.net_q.push(NetCommand::RefreshClanWarTeams);
                    ClanTab::ClanWar
                }
                _ => ClanTab::Info,
            };
        }
        "clan_open_create" => st.clan.create_modal_open = true,
        "clan_close_create" => st.clan.create_modal_open = false,
        "clan_submit_create" => {
            st.net_q.push(NetCommand::CreateClan {
                name: st.clan.create_name_draft.clone(),
                intro: st.clan.create_intro_draft.clone(),
                mark: st.clan.create_mark,
            });
            st.clan.create_modal_open = false;
        }
        "clan_refresh_list" => st.net_q.push(NetCommand::RefreshClanList),
        "clan_join" => {
            if let Ok(cid) = val.parse::<u32>() {
                st.net_q.push(NetCommand::JoinClan {
                    clan_id: cid,
                    note: st.clan.join_note_draft.clone(),
                });
            }
        }
        "clan_leave" => st.net_q.push(NetCommand::LeaveClan),
        "clan_accept" => {
            if let Ok(pid) = val.parse::<u64>() {
                st.net_q.push(NetCommand::AcceptClanApplicant(pid));
            }
        }
        "clan_deny" => {
            if let Ok(pid) = val.parse::<u64>() {
                st.net_q.push(NetCommand::DenyClanApplicant(pid));
            }
        }
        "clan_send_chat" => {
            let txt = st.clan.chat_draft.trim().to_string();
            if !txt.is_empty() {
                st.net_q.push(NetCommand::SendClanChat(txt));
                st.clan.chat_draft.clear();
            }
        }
        "clan_war_create" => st.net_q.push(NetCommand::CreateClanWarTeam { max_players: 4 }),
        "clan_war_join" => {
            if let Ok(mid) = val.parse::<u16>() {
                st.net_q.push(NetCommand::JoinClanWarTeam(mid));
            }
        }
        "clan_war_start" => st.net_q.push(NetCommand::StartClanWarMatchmaking),
        "clan_war_refresh" => st.net_q.push(NetCommand::RefreshClanWarTeams),

        // -------- Profile --------
        "prof_tab" => {
            st.profile.active_tab = match val {
                "stats" => ProfileTab::Stats,
                "missions" => ProfileTab::Missions,
                _ => ProfileTab::Titles,
            };
        }
        "mission_select_slot" => {
            if let Ok(s) = val.parse::<u8>() {
                st.net_q.push(NetCommand::SelectMissionSlot(s));
            }
        }
        "mission_delete_slot" => {
            if let Ok(s) = val.parse::<u8>() {
                st.net_q.push(NetCommand::DeleteMissionCardSet(s));
            }
        }
        "mission_buy_set" => {
            if let Ok(sid) = val.parse::<u8>() {
                st.net_q.push(NetCommand::BuyMissionCardSet(sid));
            }
        }
        "title_acquire" => {
            if let Ok(tid) = val.parse::<u8>() {
                st.profile.selected_title_id = tid;
                st.net_q.push(NetCommand::AcquireTitle(tid));
            }
        }
        "title_equip" => {
            if let Ok(tid) = val.parse::<u8>() {
                st.profile.selected_title_id = tid;
                st.net_q.push(NetCommand::EquipTitle {
                    slot: st.profile.selected_title_slot,
                    title_id: tid,
                });
            }
        }
        "title_release" => {
            if let Ok(tid) = val.parse::<u8>() {
                st.net_q.push(NetCommand::ReleaseTitle {
                    slot: st.profile.selected_title_slot,
                    title_id: tid,
                });
            }
        }

        // -------- Social / Private Hub / Settings --------
        "social_tab" => {
            st.social.active_tab = match val {
                "requests" => SocialTab::Requests,
                "notes" => SocialTab::Notes,
                _ => SocialTab::Friends,
            };
        }
        "friend_invite" => {
            let n = st.social.add_friend_nick.trim().to_string();
            if !n.is_empty() {
                st.net_q.push(NetCommand::InviteFriend(n));
                st.social.add_friend_nick.clear();
            }
        }
        "friend_accept" => {
            if let Ok(idx) = val.parse::<u8>() {
                st.net_q.push(NetCommand::AcceptFriend(idx));
            }
        }
        "friend_delete" => {
            if let Ok(idx) = val.parse::<u8>() {
                st.net_q.push(NetCommand::DeleteFriend(idx));
            }
        }
        "note_send" => {
            if !st.social.note_to_nick.trim().is_empty() && !st.social.note_text.trim().is_empty() {
                st.net_q.push(NetCommand::SendNote {
                    to_nick: st.social.note_to_nick.trim().to_string(),
                    text: st.social.note_text.trim().to_string(),
                });
                st.social.note_text.clear();
            }
        }
        "note_delete" => {
            if let Ok(nid) = val.parse::<u32>() {
                st.net_q.push(NetCommand::DeleteNote(nid));
            }
        }
        "priv_tab" => {
            st.lobby.private_hub_tab = match val {
                "vip" => PrivateHubTab::Vip,
                "catalog" => PrivateHubTab::VipCatalog,
                "reports" => {
                    st.net_q.push(NetCommand::RefreshReports);
                    PrivateHubTab::Reports
                }
                _ => PrivateHubTab::Bonus,
            };
        }
        "claim_daily" => st.net_q.push(NetCommand::ClaimDailyBonus),
        "claim_freecoin" => st.net_q.push(NetCommand::ClaimFreeCoin),
        "submit_redeem" => {
            let c = st.lobby.redeem_code_draft.trim().to_string();
            if !c.is_empty() {
                st.net_q.push(NetCommand::RedeemCode(c));
            }
        }
        "buy_vip_tier" => {
            if let Ok(t) = val.parse::<u8>() {
                st.net_q.push(NetCommand::BuyVipTier(t));
            }
        }
        "buy_vip_item" => {
            if let Ok(id) = val.parse::<u32>() {
                st.net_q.push(NetCommand::BuyVipItem(id));
            }
        }
        "buy_medals" => st.net_q.push(NetCommand::BuyMedals(val.to_string())),
        "submit_report" => {
            st.net_q.push(NetCommand::SubmitBugReport {
                category: st.lobby.report_category.clone(),
                target_nick: st.lobby.report_target_nick.clone(),
                map_name: st.lobby.report_map_name.clone(),
                description: st.lobby.report_description.clone(),
            });
        }
        "set_tab" => {
            st.settings.settings_tab = match val {
                "video" => SettingsTab::Video,
                "audio" => SettingsTab::Audio,
                "hud" => SettingsTab::Hud,
                "cache" => {
                    st.net_q.push(NetCommand::RefreshCacheStats);
                    SettingsTab::Cache
                }
                _ => SettingsTab::Control,
            };
        }
        "set_quality" => {
            st.settings.quality = match val {
                "lite" => SettingsQuality::Lite,
                "hd" => SettingsQuality::HD,
                _ => SettingsQuality::Standar,
            };
        }
        "save_settings" => st.net_q.push(NetCommand::SaveGraphicsSettings),
        "clear_cache" => st.net_q.push(NetCommand::ClearAllCache),

        // -------- In-Match HUD Overlays --------
        "hud_lock_pointer" => {
            #[cfg(target_arch = "wasm32")]
            wasm_bridge::request_canvas_pointer_lock();
        }
        "hud_open_pause" => {
            #[cfg(target_arch = "wasm32")]
            wasm_bridge::exit_pointer_lock();
            m.hud.pause_menu_open = true;
        }
        "hud_resume" => {
            m.hud.pause_menu_open = false;
            #[cfg(target_arch = "wasm32")]
            wasm_bridge::request_canvas_pointer_lock();
        }
        "hud_open_respawn" => {
            m.hud.pause_menu_open = false;
            m.hud.respawn_menu_open = true;
        }
        "hud_close_respawn" => m.hud.respawn_menu_open = false,
        "hud_respawn_tab" => {
            if let Ok(t) = val.parse::<usize>() {
                m.ui_state.respawn_slot_tab = t.min(4);
            }
        }
        "hud_pick_weapon" => {
            if let Ok(new_wid) = val.parse::<u32>() {
                let slot_idx = m.ui_state.respawn_slot_tab.min(4);
                let spec = m.weapon_db.get_or_default(new_wid, slot_idx);
                if let Ok(cam_ent) = q.cam_q.get_single() {
                    ensure_slot_weapon_pooled(
                        commands,
                        cam_ent,
                        slot_idx,
                        &spec,
                        &mut m.pool,
                        &m.boot,
                        &m.asset_server,
                        m.ext_handles.as_deref(),
                        &mut m.meshes,
                        &mut m.materials,
                    );
                }
                m.combat.slots[slot_idx] = EquippedSlotRuntime {
                    weapon_id: spec.id,
                    clip: spec.clip_size,
                    reserve: spec.reserve_max,
                    dual_active: spec.is_dual,
                };
                m.combat.active_slot = slot_idx;
                m.hud.respawn_menu_open = false;
            }
        }
        "hud_cycle_quality" => {
            m.gfx.quality = match m.gfx.quality {
                GraphicsQuality::Lite => GraphicsQuality::Standar,
                GraphicsQuality::Standar => GraphicsQuality::Hd,
                GraphicsQuality::Hd => GraphicsQuality::Lite,
            };
        }
        "hud_open_votekick" => {
            m.hud.pause_menu_open = false;
            m.hud.vote_kick_open = true;
        }
        "hud_close_votekick" => m.hud.vote_kick_open = false,
        "hud_votekick_slot" => {
            if let Ok(s) = val.parse::<u8>() {
                st.net_q.push(NetCommand::SendVoteKickStart {
                    target_slot: s,
                    reason: 1,
                });
                m.hud.vote_kick_open = false;
            }
        }
        "hud_leave_match" => {
            #[cfg(target_arch = "wasm32")]
            wasm_bridge::exit_pointer_lock();
            m.hud.pause_menu_open = false;
            st.net_q.push(NetCommand::GiveUpMatch);
        }
        _ => {}
    }
}

fn try_join_room_dom(lobby: &mut LobbyState, net_q: &mut NetCommandQueue, room_id: i32) {
    let locked = lobby
        .rooms
        .iter()
        .find(|r| r.room_id == room_id)
        .is_some_and(|r| (r.flag & 0x04) != 0);
    if locked {
        lobby.password_prompt_room_id = Some(room_id);
        lobby.room_password_draft.clear();
    } else {
        net_q.push(NetCommand::JoinRoom {
            room_id,
            password: String::new(),
            stealth: false,
        });
    }
}
