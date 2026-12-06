mod android_bridge;
mod combat;
mod config;
mod engine;
mod net;
mod state;
mod ui;
mod ui_dom;

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use bevy::window::WindowResolution;

use crate::android_bridge::{
    drain_android_bridge, setup_android_bridge, AndroidBridgeState, BridgeFrameInput,
};
use crate::combat::PbCombatPlugin;
use crate::config::{ClientBootConfig, MobileHudLayout, MovementConfig, load_boot_config};
use crate::engine::PbEnginePlugin;
use crate::net::NetPlugin;
use crate::state::{AppScreen, PbStatePlugin};
use crate::ui::PbUiPlugin;

fn main() {
    #[cfg(target_arch = "wasm32")]
    console_error_panic_hook::set_once();

    let boot_cfg = load_boot_config();

    App::new()
        .insert_resource(ClearColor(Color::srgb(0.027, 0.047, 0.063)))
        .insert_resource(MovementConfig::default())
        .insert_resource(MobileHudLayout::default())
        .insert_resource(boot_cfg)
        .init_resource::<AndroidBridgeState>()
        .init_resource::<BridgeFrameInput>()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "PB Neon — Pure Rust Tactical Client".to_string(),
                        resolution: WindowResolution::new(1280.0, 720.0),
                        canvas: Some("#pb-canvas".to_string()),
                        fit_canvas_to_parent: true,
                        prevent_default_event_handling: false,
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin {
                    meta_check: AssetMetaCheck::Never,
                    ..default()
                }),
        )
        .add_plugins((
            PbStatePlugin,
            NetPlugin,
            PbUiPlugin,
            ui_dom::PbDomUiPlugin,
            PbEnginePlugin,
            PbCombatPlugin,
        ))
        .add_systems(Startup, (setup_android_bridge, maybe_auto_enter_match))
        .add_systems(Update, drain_android_bridge)
        .run();
}

fn maybe_auto_enter_match(
    boot: Res<ClientBootConfig>,
    mut next_screen: ResMut<NextState<AppScreen>>,
) {
    if boot.auto_enter_match {
        next_screen.set(AppScreen::InMatch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_plugins_and_screens_run_without_ecs_conflicts() {
        let mut app = App::new();
        app.insert_resource(ClearColor(Color::srgb(0.043, 0.067, 0.125)))
            .insert_resource(AmbientLight::default())
            .insert_resource(MovementConfig::default())
            .insert_resource(MobileHudLayout::default())
            .insert_resource(ClientBootConfig::default())
            .init_resource::<AndroidBridgeState>()
            .init_resource::<BridgeFrameInput>()
            .add_plugins((
                MinimalPlugins,
                bevy::asset::AssetPlugin::default(),
                bevy::state::app::StatesPlugin,
                bevy::input::InputPlugin,
                bevy::window::WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    close_when_requested: false,
                },
                bevy::scene::ScenePlugin,
            ))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .init_asset::<Gltf>()
            .init_asset::<bevy::gltf::GltfMesh>()
            .init_asset::<bevy::gltf::GltfNode>()
            .init_asset::<AudioSource>()
            .init_asset::<Shader>()
            .init_asset::<crate::combat::shaders::GlacierNeonMaterial>()
            .add_plugins((
                PbStatePlugin,
                NetPlugin,
                PbUiPlugin,
                ui_dom::PbDomUiPlugin,
                PbEnginePlugin,
            ))
            .add_systems(Startup, (setup_android_bridge, maybe_auto_enter_match))
            .add_systems(Update, drain_android_bridge);

        // Register all PbCombatPlugin resources and non-render systems directly (MaterialPlugin requires RenderPlugin).
        app.init_resource::<crate::combat::weapons::WeaponDbRes>()
            .init_resource::<crate::combat::hitbox::SplitHitboxWorld>()
            .init_resource::<crate::combat::weapons::ViewmodelPool>()
            .init_resource::<crate::combat::weapons::PlayerCombatState>()
            .init_resource::<crate::combat::weapons::PendingBotHits>()
            .init_resource::<crate::combat::weapons::TouchCombatInput>()
            .init_resource::<crate::combat::projectiles::ActiveSmokeField>()
            .init_resource::<crate::combat::projectiles::BombModeState>()
            .init_resource::<crate::combat::local_bots::BotMatchAccumulator>()
            .init_resource::<crate::combat::hud_match::MatchOverlayUiState>()
            .init_resource::<crate::combat::touch_hud::TouchHudRuntime>()
            .init_resource::<crate::combat::shaders::KillBannerFeedState>()
            .add_systems(
                Startup,
                (
                    crate::combat::weapons::init_weapon_db,
                    crate::combat::shaders::setup_glacier_neon_materials,
                ),
            )
            .add_systems(
                Update,
                (
                    crate::combat::weapons::poll_weapon_db_fetch,
                    crate::combat::shaders::update_glacier_neon_shaders,
                ),
            )
            .add_systems(
                OnEnter(AppScreen::InMatch),
                (
                    crate::combat::weapons::enter_match_combat,
                    crate::combat::projectiles::enter_bomb_mode,
                    crate::combat::local_bots::spawn_local_bots,
                    crate::combat::hud_match::setup_match_hud,
                    crate::combat::touch_hud::setup_touch_hud,
                )
                    .chain()
                    .after(crate::engine::map_loader::enter_match_map),
            )
            .add_systems(
                Update,
                (
                    crate::combat::touch_hud::update_touch_hud,
                    crate::combat::hitbox::sync_remote_hitboxes,
                    crate::combat::weapons::handle_local_movement_and_look,
                    crate::combat::weapons::handle_weapon_actions_and_firing,
                    crate::combat::projectiles::process_pending_throwables,
                    crate::combat::projectiles::update_throwables_and_smoke,
                    crate::combat::projectiles::update_bomb_mode_c4,
                    crate::combat::local_bots::update_local_bots_30hz,
                    crate::combat::local_bots::process_local_bot_hits,
                    crate::combat::weapons::update_viewmodel_pool_and_effects,
                    crate::combat::shaders::update_switch_ring_bursts,
                    crate::combat::hud_match::update_match_hud,
                )
                    .chain()
                    .run_if(in_state(AppScreen::InMatch)),
            )
            .add_systems(
                OnExit(AppScreen::InMatch),
                (
                    crate::combat::projectiles::exit_bomb_mode,
                    crate::combat::weapons::exit_match_combat,
                )
                    .chain(),
            );

        for screen in [
            AppScreen::Login,
            AppScreen::Channels,
            AppScreen::Lobby,
            AppScreen::ReadyRoom,
            AppScreen::InMatch,
            AppScreen::ReadyRoom,
        ] {
            app.world_mut().resource_mut::<NextState<AppScreen>>().set(screen);
            app.update();
            app.update();
        }
    }
}
