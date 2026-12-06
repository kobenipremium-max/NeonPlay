use crate::graph::NavGraph;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BotRole {
    Rusher,
    Flanker,
    Anchor,
}

impl BotRole {
    pub fn from_index(idx: usize) -> Self {
        match idx % 3 {
            0 => Self::Rusher,
            1 => Self::Flanker,
            _ => Self::Anchor,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AllyState {
    pub pos: [f32; 3],
    pub in_combat: bool,
    pub claimed_mid: Option<usize>,
    pub claimed_goal: Option<usize>,
}

/// Collects squadmate claimed mid/goal nodes and current positions for A* lane diversity.
pub fn collect_ally_lane_claims(
    graph: &NavGraph,
    me_pos: [f32; 3],
    allies: &[AllyState],
    out: &mut Vec<usize>,
) {
    out.clear();
    for ally in allies {
        if let Some(mid) = ally.claimed_mid {
            out.push(mid);
        }
        if out.len() < 14 {
            if let Some(goal) = ally.claimed_goal {
                out.push(goal);
            }
        }
        if out.len() < 16 {
            let dx = me_pos[0] - ally.pos[0];
            let dy = me_pos[1] - ally.pos[1];
            let dz = me_pos[2] - ally.pos[2];
            if dx * dx + dy * dy + dz * dz < 900.0 {
                if let Some(n) = graph.nearest(ally.pos, 1) {
                    out.push(n);
                }
            }
        }
    }
}

/// Lateral teammate separation + crossfire line discipline (`bots.ts` lines 633-661).
pub fn compute_separation_steering(
    me_pos: [f32; 3],
    me_yaw: f32,
    lane_side: f32,
    allies: &[AllyState],
    wish_xz: [f32; 2],
) -> [f32; 2] {
    let mut sep_x = 0.0f32;
    let mut sep_z = 0.0f32;
    let fx = -me_yaw.sin();
    let fz = -me_yaw.cos();

    for ally in allies {
        let adx = me_pos[0] - ally.pos[0];
        let ady = me_pos[1] - ally.pos[1];
        let adz = me_pos[2] - ally.pos[2];
        if ady.abs() > 2.0 {
            continue;
        }
        let d = (adx * adx + adz * adz).sqrt();
        if d > 0.05 && d < 2.65 {
            let push = ((2.65 - d) / 2.65) * 1.75;
            sep_x += (adx / d) * push;
            sep_z += (adz / d) * push;
        }
        if d > 0.2
            && d < 3.4
            && ally.in_combat
            && ((-adx * fx - adz * fz) / d) > 0.55
        {
            sep_x += -fz * lane_side * 1.3;
            sep_z += fx * lane_side * 1.3;
        }
    }

    if sep_x == 0.0 && sep_z == 0.0 {
        return wish_xz;
    }
    let w_len = (wish_xz[0] * wish_xz[0] + wish_xz[1] * wish_xz[1]).sqrt();
    if w_len > 0.01 {
        [(wish_xz[0] / w_len) + sep_x, (wish_xz[1] / w_len) + sep_z]
    } else {
        wish_xz
    }
}

/// Tactical squad role target selection (`bots.ts` `pickGoal`).
pub fn select_role_target(
    graph: &NavGraph,
    role: BotRole,
    me: [f32; 3],
    enemy_spawns: &[[f32; 3]],
    lane_side: f32,
    flank_pending: &mut bool,
    rng_u01: &mut impl FnMut() -> f32,
) -> Option<usize> {
    if graph.is_empty() {
        return None;
    }
    let enemy = if enemy_spawns.is_empty() {
        None
    } else {
        let idx = ((rng_u01().clamp(0.0, 0.999_999) * enemy_spawns.len() as f32) as usize)
            .min(enemy_spawns.len() - 1);
        Some(enemy_spawns[idx])
    };

    if role == BotRole::Flanker {
        if let Some(enemy_pos) = enemy {
            let dx = enemy_pos[0] - me[0];
            let dz = enemy_pos[2] - me[2];
            let span = (dx * dx + dz * dz).sqrt().max(1.0);
            let rx = -dz / span;
            let rz = dx / span;
            if *flank_pending && span > 18.0 {
                *flank_pending = false;
                let lat = (14.0 + rng_u01() * 14.0) * lane_side;
                let t = 0.38 + rng_u01() * 0.24;
                let probe = [
                    me[0] + dx * t + rx * lat,
                    (me[1] + enemy_pos[1]) * 0.5,
                    me[2] + dz * t + rz * lat,
                ];
                if let Some(side_node) = graph.nearest(probe, 7) {
                    return Some(side_node);
                }
            }
            if rng_u01() < 0.6 {
                let lat = (8.0 + rng_u01() * 12.0) * lane_side;
                let probe = [
                    enemy_pos[0] + rx * lat,
                    enemy_pos[1],
                    enemy_pos[2] + rz * lat,
                ];
                if let Some(flank_end) = graph.nearest(probe, 6) {
                    return Some(flank_end);
                }
            }
        }
    }

    if role == BotRole::Anchor {
        if let Some(enemy_pos) = enemy {
            let dx = enemy_pos[0] - me[0];
            let dz = enemy_pos[2] - me[2];
            let span = (dx * dx + dz * dz).sqrt().max(1.0);
            let rx = -dz / span;
            let rz = dx / span;
            let t = 0.34 + rng_u01() * 0.24;
            let lat = (4.0 + rng_u01() * 10.0) * lane_side;
            let probe = [
                me[0] + dx * t + rx * lat,
                (me[1] + enemy_pos[1]) * 0.5,
                me[2] + dz * t + rz * lat,
            ];
            if let Some(mid_node) = graph.nearest(probe, 6) {
                return Some(mid_node);
            }
        }
    }

    if let Some(enemy_pos) = enemy {
        let chance = if role == BotRole::Rusher { 0.58 } else { 0.36 };
        if rng_u01() < chance {
            let dx = enemy_pos[0] - me[0];
            let dz = enemy_pos[2] - me[2];
            let span = (dx * dx + dz * dz).sqrt().max(1.0);
            let rx = -dz / span;
            let rz = dx / span;
            let lat = rng_u01() * 12.0 - 6.0;
            let probe = [
                enemy_pos[0] + rx * lat,
                enemy_pos[1],
                enemy_pos[2] + rz * lat,
            ];
            if let Some(g_node) = graph.nearest(probe, 5) {
                return Some(g_node);
            }
            if let Some(e_node) = graph.nearest(enemy_pos, 3) {
                return Some(e_node);
            }
        }
    }

    for _ in 0..8 {
        if let Some(n) = graph.node_at_unit(rng_u01()) {
            let p = graph.pos(n);
            let dx = p[0] - me[0];
            let dy = p[1] - me[1];
            let dz = p[2] - me[2];
            if (dx * dx + dy * dy + dz * dz).sqrt() > 16.0 {
                return Some(n);
            }
        }
    }
    graph.node_at_unit(rng_u01())
}

/// Evaluates 1-hop and 2-hop graph neighbors around `me` to pick a tactical cover node
/// that breaks enemy line of sight during reload or low HP (`bots.ts` `findCoverPoint`).
pub fn find_cover_node<F>(
    graph: &NavGraph,
    me: [f32; 3],
    threat_feet: [f32; 3],
    mut has_los: F,
) -> Option<usize>
where
    F: FnMut([f32; 3], [f32; 3]) -> bool,
{
    let cur = graph.nearest(me, 2)?;
    let threat_eye = [threat_feet[0], threat_feet[1] + 1.5, threat_feet[2]];
    let mut best_node: Option<usize> = None;
    let mut best_score = f32::NEG_INFINITY;

    let mut check = |idx: usize| {
        let p = graph.pos(idx);
        let d_move = ((p[0] - me[0]).powi(2) + (p[2] - me[2]).powi(2)).sqrt();
        if d_move < 0.8 {
            return;
        }
        let eye = [p[0], p[1] + 1.15, p[2]];
        let d_threat = ((eye[0] - threat_eye[0]).powi(2)
            + (eye[1] - threat_eye[1]).powi(2)
            + (eye[2] - threat_eye[2]).powi(2))
        .sqrt();
        if d_threat < 2.5 {
            return;
        }
        let hidden = if !has_los(eye, threat_eye) { 20.0 } else { 0.0 };
        let score = hidden + (d_threat * 0.35).min(10.0) - d_move * 0.4;
        if score > best_score {
            best_score = score;
            best_node = Some(idx);
        }
    };

    for &a in graph.edges(cur) {
        check(a);
        for &b in graph.edges(a) {
            check(b);
        }
    }

    best_node
}
