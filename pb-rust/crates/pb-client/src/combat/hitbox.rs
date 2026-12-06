use bevy::prelude::*;
use std::collections::HashMap;

use crate::engine::character::RemoteAvatar;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitZone {
    Head,
    Helmet,
    Torso,
    Arms,
    Legs,
}

impl HitZone {
    /// Point Blank wire hit-part code (`14` = head, `1` = body, `2` = arm, `3` = leg).
    pub fn wire_part(self) -> u32 {
        match self {
            Self::Head | Self::Helmet => 14,
            Self::Torso => 1,
            Self::Arms => 2,
            Self::Legs => 3,
        }
    }

    pub fn is_head(self) -> bool {
        matches!(self, Self::Head | Self::Helmet)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CapsuleShape {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct SphereShape {
    pub center: Vec3,
    pub radius: f32,
}

/// Cached world-space split hitboxes for one actor (`Head`, `Helmet`, `Torso`, `Arms`, `Legs`).
/// Skips transform updates whenever pose/position/crouch hasn't changed (`hitColliders.ts` parity).
#[derive(Debug, Clone)]
pub struct ActorHitboxSet {
    pub actor_slot: u16,
    pub team: u8,
    pub alive: bool,
    pub is_bot: bool,
    pub has_helmet: bool,
    pub invulnerable: bool,
    pub last_feet: Vec3,
    pub last_yaw: f32,
    pub last_crouch: bool,
    pub last_pose_seq: u64,
    pub head: SphereShape,
    pub helmet: SphereShape,
    pub torso: CapsuleShape,
    pub arm_left: CapsuleShape,
    pub arm_right: CapsuleShape,
    pub leg_left: CapsuleShape,
    pub leg_right: CapsuleShape,
}

impl ActorHitboxSet {
    pub fn new(actor_slot: u16, team: u8, is_bot: bool) -> Self {
        let mut s = Self {
            actor_slot,
            team,
            alive: true,
            is_bot,
            has_helmet: true,
            invulnerable: false,
            last_feet: Vec3::splat(f32::NAN),
            last_yaw: f32::NAN,
            last_crouch: false,
            last_pose_seq: u64::MAX,
            head: SphereShape { center: Vec3::ZERO, radius: 0.14 },
            helmet: SphereShape { center: Vec3::ZERO, radius: 0.165 },
            torso: CapsuleShape { a: Vec3::ZERO, b: Vec3::Y, radius: 0.23 },
            arm_left: CapsuleShape { a: Vec3::ZERO, b: Vec3::Y, radius: 0.11 },
            arm_right: CapsuleShape { a: Vec3::ZERO, b: Vec3::Y, radius: 0.11 },
            leg_left: CapsuleShape { a: Vec3::ZERO, b: Vec3::Y, radius: 0.13 },
            leg_right: CapsuleShape { a: Vec3::ZERO, b: Vec3::Y, radius: 0.13 },
        };
        s.update_pose(Vec3::ZERO, 0.0, false, 0);
        s
    }

    /// Recomputes world-space hitboxes ONLY if pose/position/crouch actually changed.
    pub fn update_pose(&mut self, feet: Vec3, yaw: f32, crouch: bool, pose_seq: u64) {
        if self.last_pose_seq == pose_seq
            && self.last_crouch == crouch
            && (self.last_yaw - yaw).abs() < 1e-4
            && self.last_feet.distance_squared(feet) < 1e-8
        {
            return;
        }
        self.last_feet = feet;
        self.last_yaw = yaw;
        self.last_crouch = crouch;
        self.last_pose_seq = pose_seq;

        let (sy, cy) = yaw.sin_cos();
        let fwd = Vec3::new(-sy, 0.0, -cy);
        let right = Vec3::new(cy, 0.0, -sy);

        if crouch {
            let head_c = feet + Vec3::Y * 1.08 + fwd * 0.08;
            self.head = SphereShape { center: head_c, radius: 0.145 };
            self.helmet = SphereShape { center: head_c + Vec3::Y * 0.055, radius: 0.165 };
            self.torso = CapsuleShape {
                a: feet + Vec3::Y * 0.62,
                b: feet + Vec3::Y * 0.92,
                radius: 0.24,
            };
            self.arm_left = CapsuleShape {
                a: feet + Vec3::Y * 0.64 - right * 0.28,
                b: feet + Vec3::Y * 0.90 - right * 0.26,
                radius: 0.11,
            };
            self.arm_right = CapsuleShape {
                a: feet + Vec3::Y * 0.64 + right * 0.28,
                b: feet + Vec3::Y * 0.90 + right * 0.26,
                radius: 0.11,
            };
            self.leg_left = CapsuleShape {
                a: feet + Vec3::Y * 0.10 - right * 0.12,
                b: feet + Vec3::Y * 0.56 - right * 0.12,
                radius: 0.14,
            };
            self.leg_right = CapsuleShape {
                a: feet + Vec3::Y * 0.10 + right * 0.12,
                b: feet + Vec3::Y * 0.56 + right * 0.12,
                radius: 0.14,
            };
        } else {
            let head_c = feet + Vec3::Y * 1.62 + fwd * 0.03;
            self.head = SphereShape { center: head_c, radius: 0.145 };
            self.helmet = SphereShape { center: head_c + Vec3::Y * 0.055, radius: 0.165 };
            self.torso = CapsuleShape {
                a: feet + Vec3::Y * 0.96,
                b: feet + Vec3::Y * 1.44,
                radius: 0.23,
            };
            self.arm_left = CapsuleShape {
                a: feet + Vec3::Y * 0.96 - right * 0.29,
                b: feet + Vec3::Y * 1.40 - right * 0.26,
                radius: 0.105,
            };
            self.arm_right = CapsuleShape {
                a: feet + Vec3::Y * 0.96 + right * 0.29,
                b: feet + Vec3::Y * 1.40 + right * 0.26,
                radius: 0.105,
            };
            self.leg_left = CapsuleShape {
                a: feet + Vec3::Y * 0.10 - right * 0.11,
                b: feet + Vec3::Y * 0.90 - right * 0.11,
                radius: 0.13,
            };
            self.leg_right = CapsuleShape {
                a: feet + Vec3::Y * 0.10 + right * 0.11,
                b: feet + Vec3::Y * 0.90 + right * 0.11,
                radius: 0.13,
            };
        }
    }

    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<(HitZone, f32)> {
        if !self.alive {
            return None;
        }
        let mut best: Option<(HitZone, f32)> = None;
        let mut check = |zone: HitZone, dist_opt: Option<f32>| {
            if let Some(d) = dist_opt {
                if d <= max_dist && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((zone, d));
                }
            }
        };

        check(HitZone::Head, ray_sphere(origin, dir, self.head.center, self.head.radius));
        if self.has_helmet {
            // Helmet cap sits slightly higher than face sphere; prioritize face if closer.
            if let Some(dh) = ray_sphere(origin, dir, self.helmet.center, self.helmet.radius) {
                let hit_pt = origin + dir * dh;
                if hit_pt.y > self.head.center.y + 0.03 {
                    check(HitZone::Helmet, Some(dh));
                }
            }
        }
        check(HitZone::Torso, ray_capsule(origin, dir, self.torso.a, self.torso.b, self.torso.radius));
        check(HitZone::Arms, ray_capsule(origin, dir, self.arm_left.a, self.arm_left.b, self.arm_left.radius));
        check(HitZone::Arms, ray_capsule(origin, dir, self.arm_right.a, self.arm_right.b, self.arm_right.radius));
        check(HitZone::Legs, ray_capsule(origin, dir, self.leg_left.a, self.leg_left.b, self.leg_left.radius));
        check(HitZone::Legs, ray_capsule(origin, dir, self.leg_right.a, self.leg_right.b, self.leg_right.radius));
        best
    }
}

#[derive(Debug, Clone, Copy)]
pub struct HitboxRayHit {
    pub actor_slot: u16,
    pub team: u8,
    pub is_bot: bool,
    pub has_helmet: bool,
    pub invulnerable: bool,
    pub zone: HitZone,
    pub distance: f32,
    pub point: Vec3,
    pub head_center: Vec3,
}

/// Completely separate from `MapCollisionWorld` BVH (`Split Hitbox Query`).
#[derive(Resource, Default)]
pub struct SplitHitboxWorld {
    pub actors: HashMap<u16, ActorHitboxSet>,
}

impl SplitHitboxWorld {
    pub fn upsert_actor(
        &mut self,
        slot: u16,
        team: u8,
        is_bot: bool,
        alive: bool,
        has_helmet: bool,
        invulnerable: bool,
        feet: Vec3,
        yaw: f32,
        crouch: bool,
        pose_seq: u64,
    ) {
        let entry = self
            .actors
            .entry(slot)
            .or_insert_with(|| ActorHitboxSet::new(slot, team, is_bot));
        entry.team = team;
        entry.is_bot = is_bot;
        entry.alive = alive;
        entry.has_helmet = has_helmet;
        entry.invulnerable = invulnerable;
        entry.update_pose(feet, yaw, crouch, pose_seq);
    }

    pub fn raycast_enemies(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        attacker_team: u8,
        pierce_all: bool,
    ) -> Vec<HitboxRayHit> {
        let mut hits = Vec::new();
        for set in self.actors.values() {
            if !set.alive || set.team == attacker_team {
                continue;
            }
            if let Some((zone, distance)) = set.raycast(origin, dir, max_dist) {
                hits.push(HitboxRayHit {
                    actor_slot: set.actor_slot,
                    team: set.team,
                    is_bot: set.is_bot,
                    has_helmet: set.has_helmet,
                    invulnerable: set.invulnerable,
                    zone,
                    distance,
                    point: origin + dir * distance,
                    head_center: set.head.center,
                });
            }
        }
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        if !pierce_all && hits.len() > 1 {
            hits.truncate(1);
        }
        hits
    }

    pub fn raycast_any_actor(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        ignore_slot: u16,
    ) -> Option<HitboxRayHit> {
        let mut best: Option<HitboxRayHit> = None;
        for set in self.actors.values() {
            if !set.alive || set.actor_slot == ignore_slot {
                continue;
            }
            if let Some((zone, distance)) = set.raycast(origin, dir, max_dist) {
                if best.is_none_or(|b| distance < b.distance) {
                    best = Some(HitboxRayHit {
                        actor_slot: set.actor_slot,
                        team: set.team,
                        is_bot: set.is_bot,
                        has_helmet: set.has_helmet,
                        invulnerable: set.invulnerable,
                        zone,
                        distance,
                        point: origin + dir * distance,
                        head_center: set.head.center,
                    });
                }
            }
        }
        best
    }
}

/// Syncs remote networked avatars into `SplitHitboxWorld` (skips unchanged poses automatically).
pub fn sync_remote_hitboxes(
    time: Res<Time>,
    mut hitboxes: ResMut<SplitHitboxWorld>,
    avatars: Query<(&RemoteAvatar, &Transform)>,
) {
    let now = time.elapsed_secs_f64();
    for (av, tf) in avatars.iter() {
        let (_, yaw, _) = tf.rotation.to_euler(EulerRot::YXZ);
        hitboxes.upsert_actor(
            av.slot,
            av.team,
            false,
            av.hp > 0,
            av.has_helmet && !av.helmet_popped,
            now < av.invuln_until,
            tf.translation,
            -yaw,
            av.anim_state == crate::engine::character::CharAnimState::Crouch,
            av.pose_seq,
        );
    }
}

/// Point Blank damage computation (`damage.ts` parity: `HEAD_HIT_DAMAGE`, `distanceRate`, `pbCalcDamage`, helmet pop).
#[derive(Debug, Clone, Copy)]
pub struct PbDamageOutcome {
    pub dealt: i32,
    pub headshot: bool,
    pub helmet_blocked: bool,
}

pub fn compute_pb_bullet_damage(
    base_damage: f32,
    range: f32,
    dpd_rate: f32,
    helmet_penetrate_0_100: f32,
    zone: HitZone,
    distance: f32,
    wall_thickness: i32,
    has_helmet: bool,
    is_bot: bool,
    roll_0_99: f32,
) -> PbDamageOutcome {
    let dist_rate = if range > 0.0 {
        let k = (distance.max(0.0) / range).min(1.0);
        let slope = dpd_rate.clamp(0.0, 1.0);
        1.0 - k * slope
    } else {
        1.0
    };
    let armor = if wall_thickness > 0 && wall_thickness < 100 {
        1.0 - (wall_thickness as f32) * 0.01
    } else {
        1.0
    };

    if zone.is_head() {
        let helmet_blocked = has_helmet
            && (zone == HitZone::Helmet || roll_0_99 >= helmet_penetrate_0_100.clamp(0.0, 100.0));
        if helmet_blocked {
            let chipped = ((base_damage * 0.25) * dist_rate * armor).round().max(1.0) as i32;
            return PbDamageOutcome {
                dealt: chipped,
                headshot: false,
                helmet_blocked: true,
            };
        }
        let head_raw = if is_bot {
            (base_damage * 3.5).max(200.0)
        } else {
            200.0
        };
        let dealt = (head_raw * dist_rate + 0.5).trunc().max(1.0) as i32;
        return PbDamageOutcome {
            dealt,
            headshot: true,
            helmet_blocked: false,
        };
    }

    let mult = match zone {
        HitZone::Torso => 1.2,
        HitZone::Arms | HitZone::Legs => 0.8,
        HitZone::Head | HitZone::Helmet => 1.2,
    };
    let r = (dist_rate * armor).clamp(0.0, 1.0);
    let dealt = (base_damage * mult * r + 0.5).trunc().max(1.0) as i32;
    PbDamageOutcome {
        dealt,
        headshot: false,
        helmet_blocked: false,
    }
}

#[inline]
pub fn ray_sphere(origin: Vec3, dir: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    let oc = origin - center;
    let b = oc.dot(dir);
    let c = oc.length_squared() - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let s = disc.sqrt();
    let t0 = -b - s;
    if t0 >= 0.02 {
        return Some(t0);
    }
    let t1 = -b + s;
    if t1 >= 0.02 {
        Some(0.02)
    } else {
        None
    }
}

#[inline]
pub fn ray_capsule(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, radius: f32) -> Option<f32> {
    let mut best: Option<f32> = None;
    let ox = origin.x - a.x;
    let oz = origin.z - a.z;
    let aa = dir.x * dir.x + dir.z * dir.z;
    if aa > 1e-8 {
        let bb = ox * dir.x + oz * dir.z;
        let cc = ox * ox + oz * oz - radius * radius;
        let disc = bb * bb - aa * cc;
        if disc >= 0.0 {
            let t = (-bb - disc.sqrt()) / aa;
            if t >= 0.02 {
                let y = origin.y + dir.y * t;
                let min_y = a.y.min(b.y);
                let max_y = a.y.max(b.y);
                if y >= min_y && y <= max_y {
                    best = Some(t);
                }
            }
        }
    }
    if let Some(ta) = ray_sphere(origin, dir, a, radius) {
        if best.is_none_or(|cur| ta < cur) {
            best = Some(ta);
        }
    }
    if let Some(tb) = ray_sphere(origin, dir, b, radius) {
        if best.is_none_or(|cur| tb < cur) {
            best = Some(tb);
        }
    }
    best
}
