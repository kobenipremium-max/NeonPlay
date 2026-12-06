pub mod hitbox;
pub mod hud_match;
pub mod local_bots;
pub mod projectiles;
pub mod shaders;
pub mod touch_hud;
pub mod weapons;

use bevy::prelude::*;

use crate::engine::graphics::MatchPlayerCamera;
use crate::engine::map_loader::enter_match_map;
use crate::state::{AppScreen, GraphicsHudSettings, MatchHudState};

use self::hitbox::{SplitHitboxWorld, sync_remote_hitboxes};
use self::hud_match::{MatchOverlayUiState, setup_match_hud, update_match_hud};
use self::local_bots::{
    BotMatchAccumulator, process_local_bot_hits, spawn_local_bots, update_local_bots_30hz,
};
use self::projectiles::{
    ActiveSmokeField, BombModeState, enter_bomb_mode, exit_bomb_mode, process_pending_throwables,
    update_bomb_mode_c4, update_throwables_and_smoke,
};
use self::shaders::{
    register_glacier_neon_shaders, setup_glacier_neon_materials, update_glacier_neon_shaders,
    update_switch_ring_bursts,
};
use self::touch_hud::{TouchHudRuntime, setup_touch_hud, update_touch_hud};
use self::weapons::{
    PendingBotHits, PlayerCombatState, TouchCombatInput, ViewmodelPool, WeaponDbRes,
    enter_match_combat, exit_match_combat, handle_local_movement_and_look,
    handle_weapon_actions_and_firing, init_weapon_db, poll_weapon_db_fetch,
    update_viewmodel_pool_and_effects,
};

pub struct PbCombatPlugin;

impl Plugin for PbCombatPlugin {
    fn build(&self, app: &mut App) {
        register_glacier_neon_shaders(app);

        app.init_resource::<WeaponDbRes>()
            .init_resource::<SplitHitboxWorld>()
            .init_resource::<ViewmodelPool>()
            .init_resource::<PlayerCombatState>()
            .init_resource::<PendingBotHits>()
            .init_resource::<TouchCombatInput>()
            .init_resource::<ActiveSmokeField>()
            .init_resource::<BombModeState>()
            .init_resource::<BotMatchAccumulator>()
            .init_resource::<MatchOverlayUiState>()
            .init_resource::<TouchHudRuntime>()
            .add_systems(
                Startup,
                (init_weapon_db, setup_glacier_neon_materials),
            )
            .add_systems(
                Update,
                (poll_weapon_db_fetch, update_glacier_neon_shaders),
            )
            .add_systems(
                OnEnter(AppScreen::InMatch),
                (
                    enter_match_combat,
                    enter_bomb_mode,
                    spawn_local_bots,
                    setup_match_hud,
                    setup_touch_hud,
                )
                    .chain()
                    .after(enter_match_map),
            )
            .add_systems(
                Update,
                (
                    update_touch_hud,
                    sync_remote_hitboxes,
                    handle_local_movement_and_look,
                    handle_weapon_actions_and_firing,
                    process_pending_throwables,
                    update_throwables_and_smoke,
                    update_bomb_mode_c4,
                    update_local_bots_30hz,
                    process_local_bot_hits,
                    update_viewmodel_pool_and_effects,
                    update_switch_ring_bursts,
                    sync_combat_camera_fov,
                    update_match_hud,
                )
                    .chain()
                    .run_if(in_state(AppScreen::InMatch)),
            )
            .add_systems(
                OnExit(AppScreen::InMatch),
                (exit_bomb_mode, exit_match_combat).chain(),
            );
    }
}

fn sync_combat_camera_fov(
    combat: Res<PlayerCombatState>,
    settings: Option<Res<GraphicsHudSettings>>,
    hud: Res<MatchHudState>,
    weapon_db: Res<WeaponDbRes>,
    mut cam_q: Query<&mut Projection, With<MatchPlayerCamera>>,
) {
    if hud.pause_menu_open {
        return;
    }
    let base_fov = settings.as_ref().map_or(65.0, |s| s.fov.clamp(45.0, 90.0));
    let target_rad = combat.current_fov(base_fov, &weapon_db).to_radians();
    for mut proj in cam_q.iter_mut() {
        if let Projection::Perspective(persp) = proj.as_mut() {
            persp.fov = target_rad;
        }
    }
}
