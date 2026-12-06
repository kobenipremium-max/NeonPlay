use bevy::asset::LoadState;
use bevy::audio::{PlaybackMode, Volume};
use bevy::prelude::*;
use std::collections::HashMap;

use crate::config::ClientBootConfig;
use crate::engine::map_loader::MatchWorldEntity;
use crate::state::GraphicsHudSettings;

/// Maximum simultaneous voices (`REAL_CHANNELS` in `soundMix.ts`).
pub const MAX_AUDIO_VOICES: usize = 48;

#[derive(Component)]
pub struct MatchAudioEntity {
    pub fallback_wav: Option<Handle<AudioSource>>,
    pub ogg_handle: Handle<AudioSource>,
    pub volume: f32,
    pub tried_fallback: bool,
}

#[derive(Resource, Default)]
pub struct MatchAudioBank {
    pub cache: HashMap<String, Handle<AudioSource>>,
    pub sfx_gain: f32,
    pub radio_enabled: bool,
    pub active_voices: usize,
}

pub fn init_match_audio(
    mut commands: Commands,
    settings: Option<Res<GraphicsHudSettings>>,
) {
    let (gain, radio) = settings
        .map(|s| {
            let norm = if s.sfx_volume > 1.0 {
                s.sfx_volume / 100.0
            } else {
                s.sfx_volume
            };
            let g = if s.sfx_on { norm.clamp(0.0, 1.0) } else { 0.0 };
            (g, s.radio_message)
        })
        .unwrap_or((1.0, true));

    commands.insert_resource(MatchAudioBank {
        cache: HashMap::new(),
        sfx_gain: gain,
        radio_enabled: radio,
        active_voices: 0,
    });
}

pub fn sync_audio_settings(
    settings: Option<Res<GraphicsHudSettings>>,
    mut bank: ResMut<MatchAudioBank>,
) {
    if let Some(s) = settings {
        let norm = if s.sfx_volume > 1.0 {
            s.sfx_volume / 100.0
        } else {
            s.sfx_volume
        };
        bank.sfx_gain = if s.sfx_on { norm.clamp(0.0, 1.0) } else { 0.0 };
        bank.radio_enabled = s.radio_message;
    }
}

pub fn cleanup_match_audio(
    mut commands: Commands,
    q: Query<Entity, With<MatchAudioEntity>>,
    mut bank: ResMut<MatchAudioBank>,
) {
    for ent in q.iter() {
        commands.entity(ent).despawn_recursive();
    }
    bank.cache.clear();
    bank.active_voices = 0;
}

/// Retries `.wav` fallback if `.ogg` fails to load, and keeps `active_voices` accurate.
pub fn poll_audio_fallbacks(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut bank: ResMut<MatchAudioBank>,
    mut q: Query<(Entity, &mut MatchAudioEntity)>,
) {
    let mut count = 0usize;
    for (ent, mut item) in q.iter_mut() {
        count += 1;
        if !item.tried_fallback {
            if let Some(LoadState::Failed(_)) = asset_server.get_load_state(&item.ogg_handle) {
                item.tried_fallback = true;
                if let Some(wav_h) = item.fallback_wav.clone() {
                    commands.entity(ent).insert((
                        AudioPlayer::new(wav_h),
                        PlaybackSettings {
                            mode: PlaybackMode::Despawn,
                            volume: Volume::new(item.volume),
                            ..default()
                        },
                    ));
                } else {
                    commands.entity(ent).despawn_recursive();
                }
            }
        }
    }
    bank.active_voices = count;
}

/// FMOD 3D attenuation (`gain3D` from `soundMix.ts`).
pub fn gain_3d(dist: f32, min_dist: f32, max_dist: f32, base_vol: f32) -> f32 {
    if max_dist > 0.0 && dist >= max_dist {
        return 0.0;
    }
    let min_d = min_dist.max(1.0);
    let atten = if dist > min_d { min_d / dist } else { 1.0 };
    (base_vol * atten).clamp(0.0, 1.0)
}

fn load_ogg_and_wav(
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    bank: &mut MatchAudioBank,
    rel_no_ext: &str,
) -> (Handle<AudioSource>, Option<Handle<AudioSource>>) {
    let clean = rel_no_ext
        .trim_start_matches('/')
        .trim_end_matches(".ogg")
        .trim_end_matches(".wav");
    let ogg_key = format!("{clean}.ogg");
    let wav_key = format!("{clean}.wav");

    let ogg_h = bank
        .cache
        .entry(ogg_key.clone())
        .or_insert_with(|| asset_server.load(boot.resolve_bevy_asset_path(&ogg_key)))
        .clone();
    let wav_h = bank
        .cache
        .entry(wav_key.clone())
        .or_insert_with(|| asset_server.load(boot.resolve_bevy_asset_path(&wav_key)))
        .clone();
    (ogg_h, Some(wav_h))
}

pub fn play_sound_2d(
    commands: &mut Commands,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    bank: &mut MatchAudioBank,
    rel_path_no_ext: &str,
    vol: f32,
) {
    let final_vol = (vol * bank.sfx_gain).clamp(0.0, 1.0);
    if final_vol < 0.0125 || bank.active_voices >= MAX_AUDIO_VOICES {
        return;
    }
    let (ogg_h, wav_h) = load_ogg_and_wav(asset_server, boot, bank, rel_path_no_ext);
    bank.active_voices += 1;
    commands.spawn((
        MatchWorldEntity,
        MatchAudioEntity {
            fallback_wav: wav_h,
            ogg_handle: ogg_h.clone(),
            volume: final_vol,
            tried_fallback: false,
        },
        AudioPlayer::new(ogg_h),
        PlaybackSettings {
            mode: PlaybackMode::Despawn,
            volume: Volume::new(final_vol),
            ..default()
        },
    ));
}

#[allow(clippy::too_many_arguments)]
pub fn play_sound_3d(
    commands: &mut Commands,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    bank: &mut MatchAudioBank,
    rel_path_no_ext: &str,
    source_pos: Vec3,
    listener_pos: Vec3,
    min_dist: f32,
    max_dist: f32,
    base_vol: f32,
) {
    let dist = source_pos.distance(listener_pos);
    let g = gain_3d(dist, min_dist, max_dist, base_vol) * bank.sfx_gain;
    if g < 0.0125 || bank.active_voices >= MAX_AUDIO_VOICES {
        return;
    }
    let (ogg_h, wav_h) = load_ogg_and_wav(asset_server, boot, bank, rel_path_no_ext);
    bank.active_voices += 1;
    commands.spawn((
        MatchWorldEntity,
        MatchAudioEntity {
            fallback_wav: wav_h,
            ogg_handle: ogg_h.clone(),
            volume: g,
            tried_fallback: false,
        },
        AudioPlayer::new(ogg_h),
        PlaybackSettings {
            mode: PlaybackMode::Despawn,
            volume: Volume::new(g),
            ..default()
        },
    ));
}

pub fn play_weapon_fire_sfx(
    commands: &mut Commands,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    bank: &mut MatchAudioBank,
    family: &str,
    sfx_hint: &str,
    silenced: bool,
    listener_pos: Vec3,
    source_pos: Option<Vec3>,
) {
    let rel = if !sfx_hint.is_empty() {
        let low = sfx_hint.to_ascii_lowercase();
        if silenced {
            format!("weapons/sfx/Common/{low}_muffler")
        } else {
            format!("weapons/sfx/Common/{low}")
        }
    } else {
        match family {
            "SR" => "weapons/sfx/SniperRiffle_SSG69/wm_ssg69_fire".to_string(),
            "SG" => "weapons/sfx/ShotGun_870MCS/wm_870mcs_fire".to_string(),
            "SMG" => "weapons/sfx/SMG_AKS74U/wm_aks74u_fire".to_string(),
            "HG" => "weapons/sfx/HandGun_Colt45/wm_colt45_fire".to_string(),
            "KNIFE" => "weapons/sfx/Melee_M-7/wm_m7_fire".to_string(),
            _ => "weapons/sfx/AssaultRifle_AK-47/wm_ak47_fire".to_string(),
        }
    };
    match source_pos {
        Some(pos) => play_sound_3d(
            commands,
            asset_server,
            boot,
            bank,
            &rel,
            pos,
            listener_pos,
            4.0,
            60.0,
            0.85,
        ),
        None => play_sound_2d(commands, asset_server, boot, bank, &rel, 0.85),
    }
}

pub fn play_c4_sfx(
    commands: &mut Commands,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    bank: &mut MatchAudioBank,
    kind: &str,
    c4_pos: Vec3,
    listener_pos: Vec3,
) {
    let rel = match kind {
        "beep" => "sfx/c4/c0",
        "plant" => "sfx/c4/c1",
        "defuse" => "sfx/c4/c2",
        "explode" => "sfx/c4/c4",
        _ => "sfx/c4/c3",
    };
    play_sound_3d(
        commands,
        asset_server,
        boot,
        bank,
        rel,
        c4_pos,
        listener_pos,
        6.0,
        75.0,
        0.95,
    );
}

pub fn play_announce_sfx(
    commands: &mut Commands,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    bank: &mut MatchAudioBank,
    kill_mark: &str,
) {
    let file = match kill_mark {
        "headshot" => "MV_Ann_HeadShot",
        "doubleKill" => "MV_Ann_Double_Kill",
        "tripleKill" => "MV_Ann_Triple_Kill",
        "chainKiller" => "MV_Ann_Chain_Killer",
        "chainHeadshot" => "MV_Ann_Chain_HeadShot",
        "piercing" => "MV_Ann_Piercing",
        "massKill" => "MV_Ann_MassKill",
        "helmetProtection" => "MV_Ann_HelmetProtection",
        "revenge" => "UI_HUD_Revenge_Effect",
        "bombPlanted" => "MV_Ann_Bomb_Planted",
        "bombExploded" => "MV_Ann_Bomb_Exploded",
        "bombRemoved" => "MV_Ann_Bomb_Removed",
        _ => "MV_Ann_Kill",
    };
    play_sound_2d(
        commands,
        asset_server,
        boot,
        bank,
        &format!("sfx/announce/{file}"),
        0.9,
    );
}

pub fn play_radio_sfx(
    commands: &mut Commands,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    bank: &mut MatchAudioBank,
    group: u8,
    idx: u8,
) {
    if !bank.radio_enabled {
        return;
    }
    let rel = format!("sfx/radio/r_{group}_{idx}");
    play_sound_2d(commands, asset_server, boot, bank, &rel, 0.85);
}

pub fn play_footstep_sfx(
    commands: &mut Commands,
    asset_server: &AssetServer,
    boot: &ClientBootConfig,
    bank: &mut MatchAudioBank,
    step_idx: usize,
    pos: Vec3,
    listener_pos: Vec3,
    is_local: bool,
) {
    let n = (step_idx % 4) + 1;
    let rel = format!("sfx/char/CH_Concrete_Left_{n}");
    if is_local {
        play_sound_2d(commands, asset_server, boot, bank, &rel, 0.45);
    } else {
        play_sound_3d(
            commands,
            asset_server,
            boot,
            bank,
            &rel,
            pos,
            listener_pos,
            2.5,
            24.0,
            0.55,
        );
    }
}
