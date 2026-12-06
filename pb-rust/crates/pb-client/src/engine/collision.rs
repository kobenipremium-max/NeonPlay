use bevy::prelude::*;
use std::collections::HashSet;

use crate::config::MovementConfig;

#[derive(Debug, Clone, Copy)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub const EMPTY: Self = Self {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    #[inline]
    pub fn expand_point(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    #[inline]
    pub fn expand_aabb(&mut self, other: Aabb) {
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }

    #[inline]
    pub fn intersects_aabb(&self, other: Aabb) -> bool {
        self.max.x >= other.min.x
            && self.min.x <= other.max.x
            && self.max.y >= other.min.y
            && self.min.y <= other.max.y
            && self.max.z >= other.min.z
            && self.min.z <= other.max.z
    }

    #[inline]
    pub fn ray_intersect(&self, origin: Vec3, inv_dir: Vec3, max_t: f32) -> Option<f32> {
        let t1 = (self.min - origin) * inv_dir;
        let t2 = (self.max - origin) * inv_dir;
        let tmin = t1.min(t2);
        let tmax = t1.max(t2);
        let enter = tmin.x.max(tmin.y).max(tmin.z).max(0.0);
        let exit = tmax.x.min(tmax.y).min(tmax.z).min(max_t);
        if exit >= enter {
            Some(enter)
        } else {
            None
        }
    }
}

/// One triangle in the world BVH with Point Blank terrain & breakable prop metadata.
#[derive(Debug, Clone, Copy)]
pub struct WorldTri {
    pub v0: Vec3,
    pub v1: Vec3,
    pub v2: Vec3,
    pub normal: Vec3,
    pub bounds: Aabb,
    pub centroid: Vec3,
    pub terrain_type: i32,
    pub thickness: i32,
    pub walk_one_sided: bool,
    pub prop_index: Option<usize>,
}

impl WorldTri {
    pub fn new(
        v0: Vec3,
        v1: Vec3,
        v2: Vec3,
        terrain_type: i32,
        thickness: i32,
        walk_one_sided: bool,
        prop_index: Option<usize>,
    ) -> Self {
        let e1 = v1 - v0;
        let e2 = v2 - v0;
        let normal = e1.cross(e2).normalize_or_zero();
        let mut bounds = Aabb::EMPTY;
        bounds.expand_point(v0);
        bounds.expand_point(v1);
        bounds.expand_point(v2);
        let centroid = (v0 + v1 + v2) / 3.0;
        Self {
            v0,
            v1,
            v2,
            normal,
            bounds,
            centroid,
            terrain_type,
            thickness,
            walk_one_sided,
            prop_index,
        }
    }
}

#[derive(Debug, Clone)]
struct BvhNode {
    bounds: Aabb,
    left: u32,
    right: u32,
    first_tri: u32,
    tri_count: u32,
}

#[derive(Debug, Default, Clone)]
pub struct BvhTree {
    pub tris: Vec<WorldTri>,
    nodes: Vec<BvhNode>,
}

#[derive(Debug, Clone, Copy)]
pub struct WorldRayHit {
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub terrain_type: i32,
    pub thickness: i32,
    pub walk_one_sided: bool,
    pub prop_index: Option<usize>,
}

impl BvhTree {
    pub fn build(tris: Vec<WorldTri>) -> Self {
        if tris.is_empty() {
            return Self::default();
        }
        let mut tree = Self {
            tris,
            nodes: Vec::with_capacity(64),
        };
        let total = tree.tris.len();
        tree.build_node(0, total);
        tree
    }

    fn build_node(&mut self, start: usize, end: usize) -> u32 {
        let mut bounds = Aabb::EMPTY;
        let mut cent_bounds = Aabb::EMPTY;
        for t in &self.tris[start..end] {
            bounds.expand_aabb(t.bounds);
            cent_bounds.expand_point(t.centroid);
        }
        let count = end - start;
        let node_idx = self.nodes.len() as u32;
        self.nodes.push(BvhNode {
            bounds,
            left: 0,
            right: 0,
            first_tri: start as u32,
            tri_count: count as u32,
        });

        if count <= 4 {
            return node_idx;
        }

        let extent = cent_bounds.max - cent_bounds.min;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let axis_len = extent[axis];
        if axis_len < 1e-4 {
            return node_idx;
        }

        let mid_coord = 0.5 * (cent_bounds.min[axis] + cent_bounds.max[axis]);
        let mut i = start;
        let mut j = end;
        while i < j {
            if self.tris[i].centroid[axis] < mid_coord {
                i += 1;
            } else {
                j -= 1;
                self.tris.swap(i, j);
            }
        }
        let mid = if i == start || i == end {
            start + count / 2
        } else {
            i
        };

        self.nodes[node_idx as usize].tri_count = 0;
        let left = self.build_node(start, mid);
        let right = self.build_node(mid, end);
        self.nodes[node_idx as usize].left = left;
        self.nodes[node_idx as usize].right = right;
        node_idx
    }

    /// Iterative raycast against BVH, ignoring broken prop indices.
    pub fn raycast(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        broken_props: &HashSet<usize>,
    ) -> Option<WorldRayHit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_dir = Vec3::new(
            if dir.x.abs() > 1e-7 { 1.0 / dir.x } else { 1e7_f32.copysign(dir.x) },
            if dir.y.abs() > 1e-7 { 1.0 / dir.y } else { 1e7_f32.copysign(dir.y) },
            if dir.z.abs() > 1e-7 { 1.0 / dir.z } else { 1e7_f32.copysign(dir.z) },
        );
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        if self.nodes[0].bounds.ray_intersect(origin, inv_dir, max_dist).is_some() {
            stack[sp] = 0;
            sp += 1;
        }

        let mut best: Option<WorldRayHit> = None;
        let mut best_t = max_dist;

        while sp > 0 {
            sp -= 1;
            let n = &self.nodes[stack[sp] as usize];
            if n.bounds.ray_intersect(origin, inv_dir, best_t).is_none() {
                continue;
            }
            if n.tri_count > 0 {
                let s = n.first_tri as usize;
                let e = s + n.tri_count as usize;
                for tri in &self.tris[s..e] {
                    if let Some(pid) = tri.prop_index {
                        if broken_props.contains(&pid) {
                            continue;
                        }
                    }
                    if let Some((t, nrm)) = ray_triangle(origin, dir, tri.v0, tri.v1, tri.v2) {
                        if t > 0.001 && t < best_t {
                            best_t = t;
                            best = Some(WorldRayHit {
                                distance: t,
                                point: origin + dir * t,
                                normal: nrm,
                                terrain_type: tri.terrain_type,
                                thickness: tri.thickness,
                                walk_one_sided: tri.walk_one_sided,
                                prop_index: tri.prop_index,
                            });
                        }
                    }
                }
            } else {
                let tl = self.nodes[n.left as usize].bounds.ray_intersect(origin, inv_dir, best_t);
                let tr = self.nodes[n.right as usize].bounds.ray_intersect(origin, inv_dir, best_t);
                match (tl, tr) {
                    (Some(dl), Some(dr)) => {
                        if dl < dr {
                            if sp + 2 <= stack.len() {
                                stack[sp] = n.right;
                                stack[sp + 1] = n.left;
                                sp += 2;
                            }
                        } else if sp + 2 <= stack.len() {
                            stack[sp] = n.left;
                            stack[sp + 1] = n.right;
                            sp += 2;
                        }
                    }
                    (Some(_), None) => {
                        if sp < stack.len() {
                            stack[sp] = n.left;
                            sp += 1;
                        }
                    }
                    (None, Some(_)) => {
                        if sp < stack.len() {
                            stack[sp] = n.right;
                            sp += 1;
                        }
                    }
                    (None, None) => {}
                }
            }
        }
        best
    }

    /// Collects indices of triangles intersecting `query_aabb`.
    pub fn query_aabb(&self, query_aabb: Aabb, broken_props: &HashSet<usize>, out: &mut Vec<usize>) {
        out.clear();
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        if self.nodes[0].bounds.intersects_aabb(query_aabb) {
            stack[sp] = 0;
            sp += 1;
        }
        while sp > 0 {
            sp -= 1;
            let n = &self.nodes[stack[sp] as usize];
            if !n.bounds.intersects_aabb(query_aabb) {
                continue;
            }
            if n.tri_count > 0 {
                let s = n.first_tri as usize;
                let e = s + n.tri_count as usize;
                for (idx, tri) in self.tris[s..e].iter().enumerate() {
                    if let Some(pid) = tri.prop_index {
                        if broken_props.contains(&pid) {
                            continue;
                        }
                    }
                    if tri.bounds.intersects_aabb(query_aabb) {
                        out.push(s + idx);
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = n.left;
                stack[sp + 1] = n.right;
                sp += 2;
            }
        }
    }
}

#[derive(Resource, Default)]
pub struct MapCollisionWorld {
    pub bvh: BvhTree,
    pub broken_props: HashSet<usize>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
}

impl MapCollisionWorld {
    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<WorldRayHit> {
        self.bvh.raycast(origin, dir, max_dist, &self.broken_props)
    }

    pub fn has_line_of_sight(&self, from: Vec3, to: Vec3) -> bool {
        let delta = to - from;
        let len = delta.length();
        if len < 1e-4 {
            return true;
        }
        self.raycast(from, delta / len, len - 0.05).is_none()
    }
}

// ---------------------------------------------------------------------------
// Wall penetration (`PBLabs/src/weapons/penetration.ts`)
// ---------------------------------------------------------------------------

pub fn penetrable_terrain(terrain_type: i32) -> bool {
    if terrain_type < 12 {
        return false;
    }
    if (16..=20).contains(&terrain_type) {
        return false;
    }
    if (32..=34).contains(&terrain_type) {
        return false;
    }
    true
}

pub fn wall_penetrates(
    terrain_type: i32,
    thickness: i32,
    hit_dist: f32,
    max_dist: f32,
    helmet_penetrate: f32,
    bullet_weight: f32,
    roll_0_99: i32,
) -> bool {
    if !penetrable_terrain(terrain_type) {
        return false;
    }
    if thickness <= 10 {
        return true;
    }
    let p = helmet_penetrate * bullet_weight * max_dist;
    if !(p > 2e-5) {
        return false;
    }
    let chance = (100.0 - (thickness as f32 * hit_dist) / p).trunc() as i32;
    roll_0_99 <= chance
}

#[derive(Debug, Clone)]
pub struct WallPenetrationResult {
    pub effective_max_dist: f32,
    pub wall_hits: Vec<WorldRayHit>,
    pub penetrated_thickness: i32,
}

/// Evaluates up to two wall intersections along a bullet ray (`WeaponBase::DoLineCollision` 0x6094f0).
pub fn raycast_wall_penetration(
    world: &MapCollisionWorld,
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    helmet_penetrate: f32,
    bullet_weight: f32,
    skip_wall_test: bool,
    roll_0_99: i32,
) -> WallPenetrationResult {
    let mut wall_hits = Vec::new();
    let Some(h1) = world.raycast(origin, dir, max_dist) else {
        return WallPenetrationResult {
            effective_max_dist: max_dist,
            wall_hits,
            penetrated_thickness: 0,
        };
    };
    wall_hits.push(h1);
    if skip_wall_test {
        return WallPenetrationResult {
            effective_max_dist: h1.distance,
            wall_hits,
            penetrated_thickness: 0,
        };
    }

    let can_pen = h1.walk_one_sided
        || wall_penetrates(
            h1.terrain_type,
            h1.thickness,
            h1.distance,
            max_dist,
            helmet_penetrate,
            bullet_weight,
            roll_0_99,
        );
    if !can_pen {
        return WallPenetrationResult {
            effective_max_dist: h1.distance,
            wall_hits,
            penetrated_thickness: 0,
        };
    }

    let thick = if h1.thickness < 0 || h1.thickness > 100 {
        50
    } else {
        h1.thickness
    };
    let origin2 = h1.point + dir * 0.015;
    let rem = (max_dist - h1.distance - 0.015).max(0.0);
    if let Some(h2) = world.raycast(origin2, dir, rem) {
        wall_hits.push(h2);
        // `secondWallStops`: (maxDist - h1Dist) * 0.5 > h2Dist
        if (max_dist - h1.distance) * 0.5 > h2.distance {
            return WallPenetrationResult {
                effective_max_dist: h1.distance + 0.015 + h2.distance,
                wall_hits,
                penetrated_thickness: thick,
            };
        }
    }

    WallPenetrationResult {
        effective_max_dist: max_dist,
        wall_hits,
        penetrated_thickness: thick,
    }
}

// ---------------------------------------------------------------------------
// Point Blank KCC (`PBLabs/src/gameplay/pbMove.ts` & `kcc.ts`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct PbKccState {
    pub feet: Vec3,
    pub vel: Vec3,
    pub grounded: bool,
    pub crouching: bool,
    pub accel_t: f32,
    pub since_landing: f32,
    pub since_stand_up: f32,
    pub takeoff_y: f32,
    pub jump_active: Option<PbJumpState>,
    pub jump_t: f32,
    pub jump_y0: f32,
    pub fall_t: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct PbJumpState {
    pub height: f32,
    pub half_time: f32,
}

impl Default for PbKccState {
    fn default() -> Self {
        Self {
            feet: Vec3::new(0.0, 0.0, 18.0),
            vel: Vec3::ZERO,
            grounded: true,
            crouching: false,
            accel_t: 0.0,
            since_landing: 1.0,
            since_stand_up: 10.0,
            takeoff_y: 0.0,
            jump_active: None,
            jump_t: 0.0,
            jump_y0: 0.0,
            fall_t: 0.0,
        }
    }
}

impl PbKccState {
    pub fn reset_at(&mut self, feet: Vec3) {
        self.feet = feet;
        self.vel = Vec3::ZERO;
        self.grounded = true;
        self.crouching = false;
        self.accel_t = 0.0;
        self.since_landing = 0.0;
        self.since_stand_up = 10.0;
        self.takeoff_y = feet.y;
        self.jump_active = None;
        self.jump_t = 0.0;
        self.jump_y0 = feet.y;
        self.fall_t = 0.0;
    }
}

/// Steps one frame of Point Blank KCC against `MapCollisionWorld` BVH with slope, step-up, and crouch headroom.
pub fn kcc_step(
    kcc: &mut PbKccState,
    world: &MapCollisionWorld,
    cfg: &MovementConfig,
    wish_dir: Vec2,
    max_speed: f32,
    want_jump: bool,
    want_crouch: bool,
    dt: f32,
) -> f32 {
    let dt = dt.clamp(0.0001, 0.05);
    if world.bvh.tris.is_empty() {
        kcc.grounded = true;
        kcc.vel = Vec3::ZERO;
        return 0.0;
    }
    kcc.since_landing += dt;
    kcc.since_stand_up += dt;

    // Crouch / stand headroom test
    if want_crouch != kcc.crouching {
        if want_crouch {
            kcc.crouching = true;
        } else {
            let head_origin = kcc.feet + Vec3::Y * 1.05;
            if world.raycast(head_origin, Vec3::Y, 0.72).is_none() {
                kcc.crouching = false;
                kcc.since_stand_up = 0.0;
            }
        }
    }

    let airborne = !kcc.grounded || kcc.jump_active.is_some();

    // PB horizontal acceleration (`pbAccelStep`)
    let t_max = cfg.acceleration_time.max(0.001);
    let len_v = Vec2::new(kcc.vel.x, kcc.vel.z).length();
    let len_in = wish_dir.length();
    let ref_k = dt * 60.0;

    if len_in > 1e-4 {
        let d = wish_dir / len_in;
        let dot = if len_v > 1e-4 {
            (kcc.vel.x * d.x + kcc.vel.z * d.y) / len_v
        } else {
            0.0
        };
        if !airborne {
            if len_v > 1e-4 {
                kcc.accel_t += (dot - cfg.accel_rate_back_vs_front) * dt;
                if dot < 0.0 {
                    kcc.accel_t -= dt;
                }
            } else {
                kcc.accel_t += dt;
            }
        }
        kcc.accel_t = kcc.accel_t.clamp(0.0, t_max);
        let mut ox = kcc.vel.x + d.x * ref_k;
        let mut oz = kcc.vel.z + d.y * ref_k;
        let ol = (ox * ox + oz * oz).sqrt();
        if ol > 1e-4 {
            ox /= ol;
            oz /= ol;
        } else {
            ox = d.x;
            oz = d.y;
        }
        let speed = (std::f32::consts::FRAC_PI_2 * (kcc.accel_t / t_max)).sin() * max_speed;
        kcc.vel.x = ox * speed;
        kcc.vel.z = oz * speed;
    } else if !airborne {
        kcc.accel_t -= dt;
        if kcc.accel_t > 0.0 {
            let f = (std::f32::consts::FRAC_PI_2 * (kcc.accel_t / t_max))
                .sin()
                .powf(ref_k);
            kcc.vel.x *= f;
            kcc.vel.z *= f;
            let l = (kcc.vel.x * kcc.vel.x + kcc.vel.z * kcc.vel.z).sqrt();
            if l > max_speed && l > 1e-4 {
                kcc.vel.x *= max_speed / l;
                kcc.vel.z *= max_speed / l;
            }
        } else {
            kcc.vel.x = 0.0;
            kcc.vel.z = 0.0;
            kcc.accel_t = 0.0;
        }
    }

    // Jump trigger (`pbJumpStart` + `pbJumpFactor`)
    if kcc.grounded && kcc.jump_active.is_none() && want_jump && kcc.since_landing >= cfg.jump_delay {
        let r = kcc.since_landing / cfg.jump_penalty_time.max(1e-4);
        let pen = cfg.jump_penalty_rate;
        let factor = if r < 0.3 {
            (1.0 - 3.0 * pen).clamp(0.1, 1.0)
        } else if r < 0.6 {
            (1.0 - 2.0 * pen).clamp(0.1, 1.0)
        } else if r > 1.0 {
            (1.0 - pen).clamp(0.1, 1.0)
        } else {
            1.0
        };
        let crouch_jump = kcc.crouching || kcc.since_stand_up < cfg.crouch_jump_check_time;
        let base_h = if crouch_jump {
            cfg.crouch_jump_height
        } else {
            cfg.jump_height
        };
        kcc.jump_active = Some(PbJumpState {
            height: base_h * factor,
            half_time: cfg.jump_time * factor * 0.5,
        });
        kcc.jump_t = 0.0;
        kcc.jump_y0 = kcc.feet.y;
        kcc.takeoff_y = kcc.feet.y;
        kcc.grounded = false;
        kcc.fall_t = 0.0;
    }

    // Vertical displacement
    let prev_y = kcc.feet.y;
    let mut target_y = prev_y;
    if let Some(j) = kcc.jump_active {
        kcc.jump_t += dt;
        let u = (kcc.jump_t / j.half_time.max(1e-4)).min(1.0);
        target_y = kcc.jump_y0 + j.height * (std::f32::consts::FRAC_PI_2 * u).sin();
        if kcc.jump_t >= j.half_time {
            kcc.jump_active = None;
            kcc.vel.y = 0.0;
            kcc.takeoff_y = target_y;
            kcc.fall_t = 0.0;
        }
    } else if !kcc.grounded {
        kcc.fall_t += dt;
        kcc.vel.y = (kcc.vel.y - cfg.gravity * dt).max(-45.0);
        target_y = prev_y + kcc.vel.y * dt;
    }

    let mut candidate = Vec3::new(
        kcc.feet.x + kcc.vel.x * dt,
        target_y,
        kcc.feet.z + kcc.vel.z * dt,
    );

    // Head ceiling bump while rising
    if candidate.y > prev_y {
        let cap_top = candidate + Vec3::Y * (if kcc.crouching { 1.15 } else { 1.75 });
        if world.raycast(cap_top - Vec3::Y * 0.25, Vec3::Y, 0.25).is_some() {
            candidate.y = prev_y;
            kcc.jump_active = None;
            kcc.vel.y = 0.0;
        }
    }

    // Resolve horizontal capsule collisions against BVH triangles (plus step-up!)
    let mut tri_scratch = Vec::with_capacity(64);
    resolve_capsule_horizontal(
        &mut candidate,
        &mut kcc.vel,
        cfg.capsule_radius,
        if kcc.crouching { 1.15 } else { 1.72 },
        cfg.max_step_height,
        world,
        &mut tri_scratch,
    );

    // Ground snap / floor detection
    let min_slope_y = cfg.max_slope_climb_deg.to_radians().cos();
    let probe_start = candidate + Vec3::Y * (cfg.max_step_height + 0.15);
    let probe_len = if kcc.grounded && kcc.jump_active.is_none() {
        cfg.max_step_height + 0.45
    } else {
        cfg.max_step_height + 0.20
    };

    let mut landing_fall = 0.0;
    let mut floor_y: Option<f32> = None;

    // Probe center + 4 perimeter points so capsule doesn't snag on triangle seams
    let offsets = [
        Vec2::ZERO,
        Vec2::new(cfg.capsule_radius * 0.55, 0.0),
        Vec2::new(-cfg.capsule_radius * 0.55, 0.0),
        Vec2::new(0.0, cfg.capsule_radius * 0.55),
        Vec2::new(0.0, -cfg.capsule_radius * 0.55),
    ];
    for off in offsets {
        if let Some(hit) = world.raycast(
            probe_start + Vec3::new(off.x, 0.0, off.y),
            Vec3::NEG_Y,
            probe_len,
        ) {
            if hit.normal.y >= min_slope_y {
                let fy = hit.point.y;
                if fy <= candidate.y + cfg.max_step_height + 0.02 {
                    floor_y = Some(floor_y.map_or(fy, |cur| cur.max(fy)));
                }
            }
        }
    }

    if let Some(fy) = floor_y {
        if kcc.jump_active.is_none() && candidate.y <= fy + 0.18 {
            if !kcc.grounded && kcc.fall_t > 0.1 {
                landing_fall = (kcc.takeoff_y - fy).max(0.0);
            }
            candidate.y = fy;
            kcc.vel.y = 0.0;
            if !kcc.grounded {
                kcc.since_landing = 0.0;
            }
            kcc.grounded = true;
            kcc.fall_t = 0.0;
            kcc.takeoff_y = fy;
        } else if kcc.jump_active.is_none() {
            kcc.grounded = false;
        }
    } else if world.bvh.tris.is_empty() && candidate.y <= 0.0 {
        // Fallback flat ground plane when no collision mesh is loaded
        if !kcc.grounded && kcc.fall_t > 0.1 {
            landing_fall = kcc.takeoff_y.max(0.0);
        }
        candidate.y = 0.0;
        kcc.vel.y = 0.0;
        kcc.grounded = true;
        kcc.fall_t = 0.0;
        kcc.takeoff_y = 0.0;
    } else if kcc.jump_active.is_none() {
        if kcc.grounded {
            kcc.takeoff_y = candidate.y;
        }
        kcc.grounded = false;
    }

    if !world.bvh.tris.is_empty() && candidate.y < world.bounds_min.y - 5.0 {
        candidate.y = world.bounds_min.y.max(-2.0);
        kcc.vel.y = 0.0;
        kcc.grounded = true;
    }

    kcc.feet = candidate;
    landing_fall
}

fn resolve_capsule_horizontal(
    feet: &mut Vec3,
    vel: &mut Vec3,
    radius: f32,
    height: f32,
    max_step_height: f32,
    world: &MapCollisionWorld,
    scratch: &mut Vec<usize>,
) {
    if world.bvh.tris.is_empty() {
        return;
    }
    for _iter in 0..3 {
        let query = Aabb {
            min: Vec3::new(feet.x - radius - 0.1, feet.y + max_step_height, feet.z - radius - 0.1),
            max: Vec3::new(feet.x + radius + 0.1, feet.y + height, feet.z + radius + 0.1),
        };
        world.bvh.query_aabb(query, &world.broken_props, scratch);
        if scratch.is_empty() {
            break;
        }
        let mut pushed = false;
        let seg_a = *feet + Vec3::Y * (max_step_height + radius * 0.5).min(height * 0.5);
        let seg_b = *feet + Vec3::Y * (height - radius).max(max_step_height + 0.1);
        for &tri_idx in scratch.iter() {
            let tri = &world.bvh.tris[tri_idx];
            if tri.normal.y.abs() > 0.55 {
                continue;
            }
            let closest = closest_point_on_tri_to_segment(tri.v0, tri.v1, tri.v2, seg_a, seg_b);
            let dx = feet.x - closest.x;
            let dz = feet.z - closest.z;
            let dist_sq = dx * dx + dz * dz;
            if dist_sq < radius * radius {
                let dist = dist_sq.sqrt();
                let (nx, nz) = if dist > 1e-4 {
                    (dx / dist, dz / dist)
                } else {
                    let nl = (tri.normal.x * tri.normal.x + tri.normal.z * tri.normal.z).sqrt();
                    if nl > 1e-4 {
                        (tri.normal.x / nl, tri.normal.z / nl)
                    } else {
                        (0.0, 1.0)
                    }
                };
                let pen = radius - dist;
                feet.x += nx * pen;
                feet.z += nz * pen;
                let into = vel.x * nx + vel.z * nz;
                if into < 0.0 {
                    vel.x -= into * nx;
                    vel.z -= into * nz;
                }
                pushed = true;
            }
        }
        if !pushed {
            break;
        }
    }
}

/// Möller–Trumbore ray-triangle intersection (double-sided for thin walls/panes).
pub fn ray_triangle(origin: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<(f32, Vec3)> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-7 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - v0;
    let u = tvec.dot(p) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = tvec.cross(e1);
    let v = dir.dot(q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv_det;
    if t <= 0.0 {
        return None;
    }
    let mut n = e1.cross(e2).normalize_or_zero();
    if n.dot(dir) > 0.0 {
        n = -n;
    }
    Some((t, n))
}

fn closest_point_on_tri_to_segment(v0: Vec3, v1: Vec3, v2: Vec3, seg_a: Vec3, seg_b: Vec3) -> Vec3 {
    let mid = (seg_a + seg_b) * 0.5;
    let c0 = closest_point_on_triangle(seg_a, v0, v1, v2);
    let c1 = closest_point_on_triangle(mid, v0, v1, v2);
    let c2 = closest_point_on_triangle(seg_b, v0, v1, v2);
    let d0 = (c0 - seg_a).length_squared();
    let d1 = (c1 - mid).length_squared();
    let d2 = (c2 - seg_b).length_squared();
    if d0 <= d1 && d0 <= d2 {
        c0
    } else if d1 <= d2 {
        c1
    } else {
        c2
    }
}

fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}
