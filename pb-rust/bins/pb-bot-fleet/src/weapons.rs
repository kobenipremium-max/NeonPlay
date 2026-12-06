use rand::Rng;

#[derive(Debug, Clone, Copy)]
pub struct WeaponDef {
    pub id: i32,
    pub name: &'static str,
    pub damage: f32,
    pub fire_delay: f32,
    pub mag: i32,
    pub helmet_penetrate: f32,
    pub range: f32,
    pub reload_time: f32,
    pub auto: bool,
    pub dpd_rate: f32,
    pub pellets: usize,
    pub spread_base: f32,
}

pub const BOT_WEAPON: WeaponDef = WeaponDef {
    id: 103004,
    name: "K-2",
    damage: 27.0,
    fire_delay: 0.08,
    mag: 30,
    helmet_penetrate: 55.0,
    range: 140.0,
    reload_time: 2.5,
    auto: true,
    dpd_rate: 0.25,
    pellets: 1,
    spread_base: 0.35,
};

pub const PRO_BOT_WEAPONS: &[WeaponDef] = &[
    WeaponDef {
        id: 103063,
        name: "AUG A3 ESports",
        damage: 30.0,
        fire_delay: 0.07,
        mag: 45,
        helmet_penetrate: 85.0,
        range: 110.0,
        reload_time: 2.1,
        auto: true,
        dpd_rate: 0.25,
        pellets: 1,
        spread_base: 0.3,
    },
    WeaponDef {
        id: 103147,
        name: "AUG A3 Inferno",
        damage: 30.0,
        fire_delay: 0.07,
        mag: 45,
        helmet_penetrate: 85.0,
        range: 110.0,
        reload_time: 2.1,
        auto: true,
        dpd_rate: 0.25,
        pellets: 1,
        spread_base: 0.3,
    },
    WeaponDef {
        id: 103148,
        name: "AUG A3 PBNC5",
        damage: 30.0,
        fire_delay: 0.07,
        mag: 45,
        helmet_penetrate: 85.0,
        range: 110.0,
        reload_time: 2.1,
        auto: true,
        dpd_rate: 0.25,
        pellets: 1,
        spread_base: 0.3,
    },
    WeaponDef {
        id: 103251,
        name: "AUG A3 Sakura",
        damage: 30.0,
        fire_delay: 0.07,
        mag: 45,
        helmet_penetrate: 85.0,
        range: 110.0,
        reload_time: 2.1,
        auto: true,
        dpd_rate: 0.25,
        pellets: 1,
        spread_base: 0.3,
    },
    WeaponDef {
        id: 103279,
        name: "AUG A3 Alien",
        damage: 30.0,
        fire_delay: 0.07,
        mag: 45,
        helmet_penetrate: 85.0,
        range: 110.0,
        reload_time: 2.1,
        auto: true,
        dpd_rate: 0.25,
        pellets: 1,
        spread_base: 0.3,
    },
    WeaponDef {
        id: 103226,
        name: "SC-2010 Medical",
        damage: 31.0,
        fire_delay: 0.0755,
        mag: 35,
        helmet_penetrate: 85.0,
        range: 115.0,
        reload_time: 2.2,
        auto: true,
        dpd_rate: 0.24,
        pellets: 1,
        spread_base: 0.28,
    },
    WeaponDef {
        id: 118065,
        name: "OA-93 Cobra",
        damage: 25.0,
        fire_delay: 0.0635,
        mag: 45,
        helmet_penetrate: 80.0,
        range: 65.0,
        reload_time: 1.9,
        auto: true,
        dpd_rate: 0.38,
        pellets: 1,
        spread_base: 0.4,
    },
    WeaponDef {
        id: 104227,
        name: "P90 Ext Basketball",
        damage: 26.0,
        fire_delay: 0.066,
        mag: 50,
        helmet_penetrate: 85.0,
        range: 75.0,
        reload_time: 2.0,
        auto: true,
        dpd_rate: 0.35,
        pellets: 1,
        spread_base: 0.38,
    },
    WeaponDef {
        id: 105118,
        name: "Cheytac M200 Dark-Days",
        damage: 102.0,
        fire_delay: 1.0,
        mag: 7,
        helmet_penetrate: 100.0,
        range: 200.0,
        reload_time: 2.6,
        auto: false,
        dpd_rate: 0.06,
        pellets: 1,
        spread_base: 0.05,
    },
    WeaponDef {
        id: 105123,
        name: "Tactilite T2",
        damage: 102.0,
        fire_delay: 0.95,
        mag: 10,
        helmet_penetrate: 100.0,
        range: 200.0,
        reload_time: 2.5,
        auto: false,
        dpd_rate: 0.06,
        pellets: 1,
        spread_base: 0.05,
    },
    WeaponDef {
        id: 106005,
        name: "M1887",
        damage: 25.0,
        fire_delay: 1.0,
        mag: 8,
        helmet_penetrate: 35.0,
        range: 55.0,
        reload_time: 2.4,
        auto: false,
        dpd_rate: 0.72,
        pellets: 9,
        spread_base: 3.4,
    },
];

pub fn find_weapon_or_default(id: i32) -> WeaponDef {
    PRO_BOT_WEAPONS
        .iter()
        .copied()
        .find(|w| w.id == id)
        .unwrap_or(BOT_WEAPON)
}

pub fn sniper_weapon(idx: usize) -> WeaponDef {
    let snipers: Vec<WeaponDef> = PRO_BOT_WEAPONS
        .iter()
        .copied()
        .filter(|w| (w.id % 100_000) / 1000 == 5)
        .collect();
    if snipers.is_empty() {
        BOT_WEAPON
    } else {
        snipers[idx % snipers.len()]
    }
}

pub fn shotgun_weapon(idx: usize) -> WeaponDef {
    let shotguns: Vec<WeaponDef> = PRO_BOT_WEAPONS
        .iter()
        .copied()
        .filter(|w| (w.id % 100_000) / 1000 == 6)
        .collect();
    if shotguns.is_empty() {
        BOT_WEAPON
    } else {
        shotguns[idx % shotguns.len()]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AiRow {
    pub hp: i32,
    pub dev: f32,
    pub atk: f32,
    pub pre: f32,
    pub tot: f32,
    pub ang: f32,
    pub rng: f32,
}

const LEVEL_10: &[AiRow] = &[
    AiRow { hp: 100, dev: 2.0, atk: 3.5, pre: 0.3, tot: 3.9, ang: -1.0, rng: 25.0 },
    AiRow { hp: 100, dev: 1.5, atk: 2.0, pre: 0.1, tot: 2.3, ang: -1.0, rng: 70.0 },
    AiRow { hp: 100, dev: 5.0, atk: 3.5, pre: 0.1, tot: 4.1, ang: 0.0, rng: 50.0 },
    AiRow { hp: 100, dev: 3.0, atk: 2.8, pre: 0.1, tot: 3.1, ang: 0.0, rng: 60.0 },
    AiRow { hp: 100, dev: 1.5, atk: 3.0, pre: 0.1, tot: 3.4, ang: -1.0, rng: 50.0 },
    AiRow { hp: 100, dev: 3.0, atk: 0.3, pre: 0.1, tot: 0.55, ang: -1.0, rng: 77.0 },
    AiRow { hp: 100, dev: 5.0, atk: 0.5, pre: 0.2, tot: 0.8, ang: -1.0, rng: 50.0 },
    AiRow { hp: 100, dev: 0.5, atk: 0.3, pre: 0.3, tot: 0.7, ang: -1.0, rng: 70.0 },
];

const LEVEL_8: &[AiRow] = &[
    AiRow { hp: 85, dev: 12.0, atk: 2.5, pre: 0.4, tot: 3.2, ang: -1.0, rng: 20.0 },
    AiRow { hp: 90, dev: 3.0, atk: 1.0, pre: 0.3, tot: 1.7, ang: -1.0, rng: 42.0 },
    AiRow { hp: 90, dev: 6.0, atk: 4.0, pre: 0.2, tot: 4.6, ang: -1.0, rng: 50.0 },
    AiRow { hp: 95, dev: 2.0, atk: 3.5, pre: 0.2, tot: 4.2, ang: 0.0, rng: 45.0 },
    AiRow { hp: 85, dev: 11.0, atk: 2.0, pre: 0.5, tot: 2.7, ang: -1.0, rng: 25.0 },
    AiRow { hp: 90, dev: 3.0, atk: 0.5, pre: 0.2, tot: 0.9, ang: -1.0, rng: 35.0 },
    AiRow { hp: 90, dev: 4.0, atk: 0.15, pre: 0.2, tot: 0.65, ang: -1.0, rng: 50.0 },
    AiRow { hp: 95, dev: 9.0, atk: 1.0, pre: 0.4, tot: 1.6, ang: -1.0, rng: 49.0 },
];

const LEVEL_5: &[AiRow] = &[
    AiRow { hp: 90, dev: 15.0, atk: 0.5, pre: 0.25, tot: 1.25, ang: 0.0, rng: 30.0 },
    AiRow { hp: 70, dev: 3.0, atk: 0.4, pre: 1.0, tot: 2.3, ang: 0.0, rng: 21.0 },
    AiRow { hp: 70, dev: 30.0, atk: 1.0, pre: 0.1, tot: 1.08, ang: 0.707, rng: 5.0 },
    AiRow { hp: 75, dev: 18.0, atk: 2.0, pre: 0.2, tot: 2.5, ang: -1.0, rng: 20.0 },
    AiRow { hp: 75, dev: 10.0, atk: 1.5, pre: 0.25, tot: 2.55, ang: -1.0, rng: 30.0 },
    AiRow { hp: 75, dev: 15.0, atk: 0.5, pre: 0.1, tot: 1.1, ang: 0.0, rng: 30.0 },
    AiRow { hp: 75, dev: 15.0, atk: 0.2, pre: 0.2, tot: 1.1, ang: -1.0, rng: 20.0 },
    AiRow { hp: 90, dev: 20.0, atk: 3.0, pre: 0.1, tot: 3.2, ang: 0.707, rng: 25.0 },
];

pub fn ai_row_for(skill: f32, slot: usize) -> AiRow {
    let level = ((skill * 10.0).round() as i32).clamp(1, 10);
    let table = if level >= 9 {
        LEVEL_10
    } else if level >= 6 {
        LEVEL_8
    } else {
        LEVEL_5
    };
    table[slot % table.len()]
}

#[inline]
pub fn range_falloff(distance: f32, range: f32, dpd_rate: f32) -> f32 {
    if range <= 0.0 {
        return 1.0;
    }
    let k = (distance.max(0.0) / range).min(1.0);
    let slope = dpd_rate.clamp(0.0, 1.0);
    1.0 - k * slope
}

pub fn spread_dir(dir: [f32; 3], deg: f32, rng: &mut impl Rng) -> [f32; 3] {
    if deg <= 0.0 {
        return dir;
    }
    let up = if dir[1].abs() > 0.95 {
        [1.0f32, 0.0, 0.0]
    } else {
        [0.0f32, 1.0, 0.0]
    };
    let u = normalize3(cross3(dir, up));
    let v = normalize3(cross3(u, dir));
    let r = deg.to_radians().tan() * rng.gen::<f32>().sqrt();
    let a = rng.gen::<f32>() * std::f32::consts::TAU;
    let ca = a.cos() * r;
    let sa = a.sin() * r;
    normalize3([
        dir[0] + u[0] * ca + v[0] * sa,
        dir[1] + u[1] * ca + v[1] * sa,
        dir[2] + u[2] * ca + v[2] * sa,
    ])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitZone {
    Head,
    Torso,
    Limb,
}

impl HitZone {
    pub fn encode_part(self, helmet_blocked: bool) -> u32 {
        let base = match self {
            Self::Head => 14,
            Self::Torso => 1,
            Self::Limb => 2,
        };
        if helmet_blocked {
            base | 0x20
        } else {
            base
        }
    }

    pub fn decode_part(part: u32) -> (Self, bool) {
        let blocked = (part & 0x20) != 0;
        let zone = match part & 0x1f {
            14 => Self::Head,
            2 => Self::Limb,
            _ => Self::Torso,
        };
        (zone, blocked)
    }
}

pub fn ray_vs_actor(
    origin: [f32; 3],
    dir: [f32; 3],
    max_dist: f32,
    feet: [f32; 3],
    yaw: f32,
    crouch: bool,
) -> Option<(HitZone, f32)> {
    let fx = -yaw.sin();
    let fz = -yaw.cos();
    let shapes: &[(HitZone, f32, f32, f32, f32)] = if crouch {
        &[
            (HitZone::Head, 1.08, 1.08, 0.15, 0.08),
            (HitZone::Torso, 0.62, 0.90, 0.25, 0.0),
            (HitZone::Limb, 0.10, 0.50, 0.22, 0.0),
        ]
    } else {
        &[
            (HitZone::Head, 1.63, 1.63, 0.15, 0.03),
            (HitZone::Torso, 0.98, 1.42, 0.24, 0.0),
            (HitZone::Limb, 0.10, 0.90, 0.19, 0.0),
        ]
    };

    let mut best: Option<(HitZone, f32)> = None;
    for &(zone, a, b, r, off) in shapes {
        let pa = [feet[0] + fx * off, feet[1] + a, feet[2] + fz * off];
        let pb = [pa[0], feet[1] + b, pa[2]];
        let t = if (a - b).abs() < 1e-4 {
            ray_sphere(origin, dir, pa, r)
        } else {
            ray_capsule(origin, dir, pa, pb, r)
        };
        if let Some(dist) = t {
            if dist <= max_dist && best.is_none_or(|(_, bd)| dist < bd) {
                best = Some((zone, dist));
            }
        }
    }
    best
}

fn ray_sphere(o: [f32; 3], d: [f32; 3], c: [f32; 3], r: f32) -> Option<f32> {
    let oc = [o[0] - c[0], o[1] - c[1], o[2] - c[2]];
    let b = oc[0] * d[0] + oc[1] * d[1] + oc[2] * d[2];
    let cc = (oc[0] * oc[0] + oc[1] * oc[1] + oc[2] * oc[2]) - r * r;
    let disc = b * b - cc;
    if disc < 0.0 {
        return None;
    }
    let s = disc.sqrt();
    let t0 = -b - s;
    if t0 >= 0.0 {
        return Some(t0);
    }
    let t1 = -b + s;
    if t1 >= 0.0 {
        Some(0.0)
    } else {
        None
    }
}

fn ray_capsule(o: [f32; 3], d: [f32; 3], a: [f32; 3], b: [f32; 3], r: f32) -> Option<f32> {
    let mut best: Option<f32> = None;
    let ox = o[0] - a[0];
    let oz = o[2] - a[2];
    let aa = d[0] * d[0] + d[2] * d[2];
    if aa > 1e-8 {
        let bb = ox * d[0] + oz * d[2];
        let cc = ox * ox + oz * oz - r * r;
        let disc = bb * bb - aa * cc;
        if disc >= 0.0 {
            let t = (-bb - disc.sqrt()) / aa;
            if t >= 0.0 {
                let y = o[1] + d[1] * t;
                if y >= a[1] && y <= b[1] {
                    best = Some(t);
                }
            }
        }
    }
    if let Some(ta) = ray_sphere(o, d, a, r) {
        if best.is_none_or(|v| ta < v) {
            best = Some(ta);
        }
    }
    if let Some(tb) = ray_sphere(o, d, b, r) {
        if best.is_none_or(|v| tb < v) {
            best = Some(tb);
        }
    }
    best
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-6 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, -1.0]
    }
}
