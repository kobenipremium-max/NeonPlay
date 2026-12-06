pub mod audio;
pub mod character;
pub mod collision;
pub mod graphics;
pub mod map_loader;
pub mod showroom;

use bevy::prelude::*;

use crate::engine::audio::{
    cleanup_match_audio, init_match_audio, poll_audio_fallbacks, sync_audio_settings,
};
use crate::engine::character::{
    cull_lite_accessories, init_character_catalog, poll_character_catalog, sync_remote_avatars,
    update_character_animations_and_pulse, update_helmet_drops, update_name_tags,
    CharacterCatalog,
};
use crate::engine::collision::MapCollisionWorld;
use crate::engine::graphics::{
    setup_graphics_defaults, sync_graphics_settings, update_skydome_follow_camera,
};
use crate::engine::map_loader::{
    enter_match_map, exit_match_map, poll_map_assets, update_spatial_culling, MapRuntimeState,
};
use crate::engine::showroom::{despawn_showroom, spawn_showroom, update_showroom, ShowroomState};
use crate::state::AppScreen;

pub struct PbEnginePlugin;

impl Plugin for PbEnginePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapRuntimeState>()
            .init_resource::<MapCollisionWorld>()
            .init_resource::<CharacterCatalog>()
            .init_resource::<ShowroomState>()
            .init_resource::<crate::engine::character::CrosshairEnemyTarget>()
            .init_resource::<crate::engine::graphics::GraphicsRuntimeState>()
            .init_resource::<crate::engine::audio::MatchAudioBank>()
            .add_systems(
                Startup,
                (setup_graphics_defaults, init_character_catalog).chain(),
            )
            .add_systems(
                Update,
                (poll_character_catalog, sync_graphics_settings),
            )
            // 3D Showroom lifecycle across Channels, Lobby, and ReadyRoom
            .add_systems(OnEnter(AppScreen::Channels), spawn_showroom)
            .add_systems(OnEnter(AppScreen::Lobby), spawn_showroom)
            .add_systems(OnEnter(AppScreen::ReadyRoom), spawn_showroom)
            .add_systems(
                Update,
                update_showroom.run_if(
                    in_state(AppScreen::Channels)
                        .or(in_state(AppScreen::Lobby))
                        .or(in_state(AppScreen::ReadyRoom)),
                ),
            )
            .add_systems(OnEnter(AppScreen::Login), despawn_showroom)
            .add_systems(OnEnter(AppScreen::InMatch), despawn_showroom)
            // InMatch 3D Engine lifecycle
            .add_systems(
                OnEnter(AppScreen::InMatch),
                (enter_match_map, init_match_audio).chain(),
            )
            .add_systems(
                Update,
                (
                    poll_map_assets,
                    update_spatial_culling,
                    update_skydome_follow_camera,
                    sync_remote_avatars,
                    update_character_animations_and_pulse,
                    cull_lite_accessories,
                    update_helmet_drops,
                    update_name_tags,
                    sync_audio_settings,
                    poll_audio_fallbacks,
                )
                    .chain()
                    .run_if(in_state(AppScreen::InMatch)),
            )
            .add_systems(
                OnExit(AppScreen::InMatch),
                (cleanup_match_audio, exit_match_map).chain(),
            );
    }
}
