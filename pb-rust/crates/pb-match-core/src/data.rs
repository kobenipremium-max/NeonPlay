use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DataError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimData {
    #[serde(default)]
    pub id: i32,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub next: i32,
    #[serde(default)]
    pub other_obj: i32,
    #[serde(default)]
    pub other_anim: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectData {
    #[serde(default)]
    pub id: i32,
    #[serde(default)]
    pub life: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectData {
    #[serde(default)]
    pub id: i32,
    #[serde(default)]
    pub life: i32,
    #[serde(default)]
    pub animation: i32,
    #[serde(default)]
    pub need_sync: bool,
    #[serde(default)]
    pub anims: Vec<AnimData>,
    #[serde(default)]
    pub effects: Vec<EffectData>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapData {
    #[serde(default)]
    pub objects: Vec<ObjectData>,
    #[serde(default)]
    pub bombs: Vec<[f64; 3]>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemStat {
    #[serde(default)]
    pub damage: f64,
    #[serde(default)]
    pub damage_max: f64,
    #[serde(default)]
    pub range: f64,
    #[serde(default)]
    pub fire_delay: f64,
    #[serde(default)]
    pub hits: i32,
    #[serde(default)]
    pub multi: bool,
    #[serde(default)]
    pub mission: bool,
    #[serde(default)]
    pub alt: i32,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultLoadout {
    #[serde(default)]
    pub primary: i32,
    #[serde(default)]
    pub secondary: i32,
    #[serde(default)]
    pub melee: i32,
    #[serde(default)]
    pub explosive: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchData {
    #[serde(default)]
    pub chara_hp: HashMap<i32, i32>,
    #[serde(default)]
    pub maps: HashMap<i32, MapData>,
    #[serde(default)]
    pub item_stats: HashMap<i32, ItemStat>,
    #[serde(default)]
    pub weapon_group: HashMap<i32, i32>,
    #[serde(default)]
    pub prop_blast: HashMap<i32, f64>,
    #[serde(default)]
    pub default_loadout: Option<DefaultLoadout>,
}

impl MatchData {
    pub fn with_builtin_stats() -> Self {
        let mut d = Self::default();
        inject_glacier_match_stats(&mut d);
        inject_neon_series_match_stats(&mut d);
        inject_ported_weapon_and_chara_support(&mut d);
        d
    }
}

pub fn load_match_data(path: &Path) -> Result<MatchData, DataError> {
    let raw = fs::read_to_string(path)?;
    let mut d: MatchData = serde_json::from_str(&raw)?;
    inject_glacier_match_stats(&mut d);
    inject_neon_series_match_stats(&mut d);
    inject_ported_weapon_and_chara_support(&mut d);
    apply_authentic_pb_match_balance(&mut d);
    Ok(d)
}

/// Guarantees bidirectional DualSMG links (B key switch), legacy VIP alias coverage,
/// and `CharaHP` registration for all ported showcase characters.
pub fn inject_ported_weapon_and_chara_support(d: &mut MatchData) {
    let dual_pairs = [
        (104744, 118974), // T77 Glacier
        (104054, 118016), // Kriss Vector SV
        (104079, 118019), // Kriss S.V PBTN
        (104005, 118078), // Kriss S.V Cupid
        (104134, 118033), // OA-93
    ];
    for (s_id, d_id) in dual_pairs {
        if let Some(st) = d.item_stats.get_mut(&s_id) {
            st.alt = d_id;
        } else {
            d.item_stats.insert(
                s_id,
                ItemStat {
                    damage: 26.0,
                    damage_max: 28.0,
                    range: 75.0,
                    fire_delay: 0.064,
                    hits: 1,
                    alt: d_id,
                    ..Default::default()
                },
            );
        }
        if let Some(st) = d.item_stats.get_mut(&d_id) {
            st.alt = s_id;
            if st.hits <= 1 {
                st.hits = 2;
            }
        } else {
            d.item_stats.insert(
                d_id,
                ItemStat {
                    damage: 22.0,
                    damage_max: 25.0,
                    range: 75.0,
                    fire_delay: 0.064,
                    hits: 2,
                    alt: s_id,
                    ..Default::default()
                },
            );
        }
        d.weapon_group.insert(d_id, s_id);
    }

    // Legacy VIP ID compatibility for players who purchased 104055 / 301040 prior to v2.12.0.
    if !d.item_stats.contains_key(&104055) {
        let st = d.item_stats.get(&104054).copied().unwrap_or_default();
        d.item_stats.insert(104055, st);
    }
    d.weapon_group.insert(104055, 104054);

    if !d.item_stats.contains_key(&315005) {
        d.item_stats.insert(
            315005,
            ItemStat {
                damage: 75.0,
                damage_max: 95.0,
                range: 3.5,
                fire_delay: 0.42,
                hits: 2,
                ..Default::default()
            },
        );
    }
    if !d.item_stats.contains_key(&301040) {
        let st = d.item_stats.get(&315005).copied().unwrap_or_default();
        d.item_stats.insert(301040, st);
    }
    d.weapon_group.insert(301040, 315005);

    for cid in [
        601528, 601529, 602526, 602527, 601854, 601856, 602853, 602855, 601990, 602990,
    ] {
        if d.chara_hp.get(&cid).copied().unwrap_or(0) <= 0 {
            d.chara_hp.insert(cid, 100);
        }
    }
}

pub fn inject_glacier_match_stats(d: &mut MatchData) {
    let glacier_stats = [
        (
            105991,
            ItemStat {
                damage: 102.0,
                damage_max: 115.0,
                range: 220.0,
                fire_delay: 0.35,
                hits: 1,
                ..Default::default()
            },
        ),
        (
            103913,
            ItemStat {
                damage: 34.0,
                damage_max: 38.0,
                range: 160.0,
                fire_delay: 0.088,
                hits: 1,
                ..Default::default()
            },
        ),
        (
            104744,
            ItemStat {
                damage: 20.0,
                damage_max: 24.0,
                range: 85.0,
                fire_delay: 0.064,
                hits: 2,
                alt: 118974,
                ..Default::default()
            },
        ),
        (
            118974,
            ItemStat {
                damage: 25.0,
                damage_max: 28.0,
                range: 85.0,
                fire_delay: 0.064,
                hits: 1,
                alt: 104744,
                ..Default::default()
            },
        ),
        (
            103914,
            ItemStat {
                damage: 30.0,
                damage_max: 34.0,
                range: 120.0,
                fire_delay: 0.07,
                hits: 1,
                ..Default::default()
            },
        ),
        (
            104120,
            ItemStat {
                damage: 26.0,
                damage_max: 30.0,
                range: 85.0,
                fire_delay: 0.066,
                hits: 1,
                ..Default::default()
            },
        ),
        (
            105992,
            ItemStat {
                damage: 102.0,
                damage_max: 115.0,
                range: 220.0,
                fire_delay: 0.33,
                hits: 1,
                ..Default::default()
            },
        ),
        (
            301991,
            ItemStat {
                damage: 86.0,
                damage_max: 100.0,
                range: 3.5,
                fire_delay: 0.45,
                hits: 2,
                ..Default::default()
            },
        ),
        (
            106991,
            ItemStat {
                damage: 26.0,
                damage_max: 30.0,
                range: 60.0,
                fire_delay: 0.9,
                hits: 9,
                multi: true,
                ..Default::default()
            },
        ),
    ];
    for (id, st) in glacier_stats {
        d.item_stats.insert(id, st);
    }
    d.weapon_group.insert(118974, 104744);
}

pub fn inject_neon_series_match_stats(d: &mut MatchData) {
    let neon_stats = [
        (
            103699,
            ItemStat {
                damage: 30.0,
                damage_max: 34.0,
                range: 120.0,
                fire_delay: 0.07,
                hits: 1,
                ..Default::default()
            },
        ),
        (
            105995,
            ItemStat {
                damage: 102.0,
                damage_max: 115.0,
                range: 220.0,
                fire_delay: 0.33,
                hits: 1,
                ..Default::default()
            },
        ),
        (
            301995,
            ItemStat {
                damage: 88.0,
                damage_max: 100.0,
                range: 3.5,
                fire_delay: 0.45,
                hits: 2,
                ..Default::default()
            },
        ),
    ];
    for (id, st) in neon_stats {
        d.item_stats.insert(id, st);
    }
}

/// Keeps server-side anti-cheat ceilings aligned with `PBLabs/src/weapons/pbBalance.ts`
/// so balanced AR/SMG/SR/SG/HG hits never false-reject.
pub fn apply_authentic_pb_match_balance(d: &mut MatchData) {
    for (&id, st) in d.item_stats.iter_mut() {
        // Leave Glacier/Neon overrides and K-2 starter tests (103004) at their exact baseline.
        if matches!(
            id,
            103004
                | 103047
                | 105991
                | 103913
                | 104744
                | 118974
                | 103914
                | 104120
                | 105992
                | 301991
                | 106991
                | 103699
                | 105995
                | 301995
        ) {
            continue;
        }
        let cls = (id / 1000) % 100;
        match cls {
            3 => {
                // AR
                if (103951..=103953).contains(&id) {
                    // Pindad SS3 Silence variants balanced down from 51 -> 34
                    st.damage = 34.0;
                    st.damage_max = 38.0;
                    st.fire_delay = 0.088;
                    if st.range < 115.0 {
                        st.range = 115.0;
                    }
                } else {
                    if st.damage >= 26.0 && st.damage <= 30.0 {
                        st.damage = 30.0;
                        if st.damage_max < 32.0 {
                            st.damage_max = 32.0;
                        }
                    } else if st.damage >= 33.0 && st.damage < 35.0 {
                        st.damage = 35.0;
                        if st.damage_max < 36.0 {
                            st.damage_max = 36.0;
                        }
                    }
                    if st.range > 0.0 && st.range < 115.0 {
                        st.range = 115.0;
                    }
                }
            }
            4 => {
                // Single SMG
                if st.damage > 0.0 && st.damage < 26.0 {
                    st.damage = 26.0;
                    if st.damage_max < 28.0 {
                        st.damage_max = 28.0;
                    }
                }
                if st.range > 0.0 && st.range < 75.0 {
                    st.range = 75.0;
                }
            }
            18 => {
                // Dual SMG
                if st.damage > 0.0 && st.damage < 22.0 {
                    st.damage = 22.0;
                }
                if st.damage_max > 0.0 && st.damage_max < 25.0 {
                    st.damage_max = 25.0;
                }
            }
            5 => {
                // Bolt Sniper (leave DMRs <75 and Barrett >=180 untouched)
                if st.damage >= 75.0 && st.damage < 105.0 && st.fire_delay >= 0.25 {
                    st.damage = 102.0;
                    if st.damage_max < 115.0 {
                        st.damage_max = 115.0;
                    }
                    if st.range < 200.0 {
                        st.range = 200.0;
                    }
                }
            }
            6 => {
                // Multi-pellet Shotgun
                if st.hits >= 6 && st.damage < 26.0 {
                    st.damage = 26.0;
                    if st.damage_max < 30.0 {
                        st.damage_max = 30.0;
                    }
                }
            }
            2 | 14 => {
                // Handguns (202xxx & 214xxx)
                if st.damage > 0.0 {
                    if st.damage >= 70.0 && st.fire_delay <= 0.15 {
                        // Taurus 454SS balanced cap
                        st.damage = 54.0;
                        st.damage_max = 60.0;
                    } else if st.damage >= 35.0 || st.fire_delay >= 0.25 {
                        if st.damage < 46.0 {
                            st.damage = 46.0;
                        }
                    } else if st.damage < 28.0 {
                        st.damage = 28.0;
                    }
                    if st.range > 0.0 && st.range < 55.0 {
                        st.range = 55.0;
                    }
                }
            }
            _ => {}
        }
    }
}
