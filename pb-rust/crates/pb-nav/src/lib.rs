pub mod astar;
pub mod bot_bomb;
pub mod graph;
pub mod tactical;

pub use astar::NavScratch;
pub use bot_bomb::{
    hash01, ring_point, BombBotDirective, BombBotInput, BombDriverAction, BombMode, BombState,
    BombTickResult, BotBombDriver, HoldKind, BOMB_BOT_REACH_XZ, BOMB_BOT_REACH_Y,
    BOMB_DEFUSE_TIME, BOMB_DEFUSE_TIME_KIT, BOMB_FUSE_TIME, BOMB_PLANT_TIME, BOMB_PLANT_TIME_KIT,
    BOMB_RETRY_S,
};
pub use graph::{seed_hash, BombSite, LaneTag, NavBounds, NavError, NavGraph, NAV_MAGIC, NAV_VERSION};
pub use tactical::{
    collect_ally_lane_claims, compute_separation_steering, find_cover_node, select_role_target,
    AllyState, BotRole,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn make_grid_graph(cols: usize, rows: usize, spacing: f32) -> NavGraph {
        let mut positions = Vec::with_capacity(cols * rows);
        let mut edges = Vec::new();
        for r in 0..rows {
            for c in 0..cols {
                positions.push([c as f32 * spacing, 0.0, r as f32 * spacing]);
            }
        }
        for r in 0..rows {
            for c in 0..cols {
                let i = r * cols + c;
                if c + 1 < cols {
                    edges.push((i, i + 1));
                }
                if r + 1 < rows {
                    edges.push((i, i + cols));
                }
                if c + 1 < cols && r + 1 < rows {
                    edges.push((i, i + cols + 1));
                }
                if c + 1 < cols && r > 0 {
                    edges.push((i, i - cols + 1));
                }
            }
        }
        let bounds = NavBounds {
            min: [0.0, 0.0, 0.0],
            max: [
                (cols.saturating_sub(1)) as f32 * spacing,
                2.0,
                (rows.saturating_sub(1)) as f32 * spacing,
            ],
        };
        NavGraph::from_waypoints(spacing as f64, bounds, positions, &edges)
    }

    #[test]
    fn navgraph_binary_roundtrip_and_tags() {
        let mut g = make_grid_graph(6, 6, 1.75);
        g.set_bomb_sites(vec![
            BombSite {
                area: 0,
                pos: [0.0, 0.0, 0.0],
            },
            BombSite {
                area: 1,
                pos: [8.75, 0.0, 8.75],
            },
        ]);
        let seeds = vec![[0.0, 0.0, 0.0], [8.75, 0.0, 8.75]];
        let bytes = g.to_bytes(&seeds).expect("serialize navgraph.bin");
        let parsed =
            NavGraph::from_bytes_checked(&bytes, g.bounds(), &seeds, 1.75).expect("parse navgraph.bin");
        assert_eq!(parsed.len(), 36);
        assert_eq!(parsed.edges(0), g.edges(0));
        assert_eq!(parsed.pos(35), [8.75, 0.0, 8.75]);

        let raw = NavGraph::from_bytes(&bytes).expect("parse unchecked");
        assert_eq!(raw.len(), 36);
        assert_eq!(raw.seed_hash_value(), seed_hash(&seeds));
        assert_eq!(raw.lane_tag(0), LaneTag::Left);

        assert!(matches!(
            NavGraph::from_bytes(&bytes[..40]),
            Err(NavError::TooShort(40))
        ));
    }

    #[test]
    fn astar_crowd_penalty_and_zero_alloc_reuse() {
        let g = make_grid_graph(7, 7, 2.0);
        let mut scratch = NavScratch::new(g.len());
        let start = g.nearest([0.0, 0.0, 6.0], 1).unwrap();
        let goal = g.nearest([12.0, 0.0, 6.0], 1).unwrap();

        let direct = g
            .find_path(&mut scratch, start, goal, &[], 64.0, 14.0)
            .expect("direct path")
            .to_vec();
        assert_eq!(*direct.last().unwrap(), goal);
        // Middle row has z = 6.0 -> row index 3 -> nodes 21..=27
        let mid_block = 3 * 7 + 3; // (6.0, 0.0, 6.0)
        assert!(direct.contains(&mid_block));

        let steered = g
            .find_path(&mut scratch, start, goal, &[mid_block], 16.0, 25.0)
            .expect("steered path")
            .to_vec();
        assert_eq!(*steered.last().unwrap(), goal);
        assert!(
            !steered.contains(&mid_block),
            "crowd penalty should steer path around claimed corridor node"
        );

        // Repeated searches reuse buffers without growing capacity.
        let cap_before = scratch.g_score.capacity();
        for _ in 0..50 {
            let p = g
                .find_path(&mut scratch, start, goal, &[mid_block], 16.0, 25.0)
                .expect("repeated path");
            assert_eq!(*p.last().unwrap(), goal);
        }
        assert_eq!(scratch.g_score.capacity(), cap_before);
    }

    #[test]
    fn tactical_roles_separation_and_cover() {
        let g = make_grid_graph(12, 12, 2.0);
        let me = [2.0, 0.0, 2.0];
        let enemy_spawns = vec![[20.0, 0.0, 20.0]];
        let mut flank_pending = true;
        let mut u = 0.25f32;
        let mut rng = || {
            u = (u + 0.17) % 1.0;
            u
        };

        let flank_goal = select_role_target(
            &g,
            BotRole::Flanker,
            me,
            &enemy_spawns,
            1.0,
            &mut flank_pending,
            &mut rng,
        );
        assert!(flank_goal.is_some());
        assert!(!flank_pending);

        let anchor_goal = select_role_target(
            &g,
            BotRole::Anchor,
            me,
            &enemy_spawns,
            -1.0,
            &mut flank_pending,
            &mut rng,
        );
        assert!(anchor_goal.is_some());

        let allies = [AllyState {
            pos: [2.0, 0.0, 0.5],
            in_combat: true,
            claimed_mid: Some(10),
            claimed_goal: Some(25),
        }];
        let steered = compute_separation_steering(me, 0.0, 1.0, &allies, [0.0, -1.0]);
        assert!(steered[0].abs() > 0.1 || steered[1] != -1.0);

        // Cover search prefers a node with broken LOS over open nodes.
        let cover = find_cover_node(&g, [6.0, 0.0, 6.0], [16.0, 0.0, 6.0], |eye, _threat| {
            // Pretend z < 5.0 is behind a wall.
            eye[2] >= 5.0
        })
        .expect("cover node");
        assert!(g.pos(cover)[2] < 5.0);
    }

    #[test]
    fn bot_bomb_state_transitions() {
        let sites = vec![
            BombSite {
                area: 0,
                pos: [10.0, 0.0, 10.0],
            },
            BombSite {
                area: 1,
                pos: [-10.0, 0.0, 10.0],
            },
        ];
        let mut bomb = BombMode::new(sites);
        let mut driver = BotBombDriver::new();

        // Carrier reaches site 0; defender is far away.
        let mut bots = vec![
            BombBotInput {
                id: "atk1".to_string(),
                alive: true,
                team: 0,
                in_combat: false,
                feet: [10.5, 0.0, 10.5],
            },
            BombBotInput {
                id: "atk2".to_string(),
                alive: true,
                team: 0,
                in_combat: false,
                feet: [0.0, 0.0, 0.0],
            },
            BombBotInput {
                id: "def1".to_string(),
                alive: true,
                team: 1,
                in_combat: false,
                feet: [30.0, 0.0, 30.0],
            },
        ];

        // Hold for 5.0s -> triggers Install.
        let mut installed = None;
        for _ in 0..12 {
            let tick = driver.update(0.5, &bomb, &bots, 1, 0.1);
            if let Some(BombDriverAction::Install { bot_id, site, pos }) = tick.action {
                installed = Some((bot_id, site, pos));
                break;
            }
            assert!(tick.directives["atk1"].holding);
            assert_eq!(tick.directives["atk1"].hold_kind, Some(HoldKind::Plant));
        }
        let (cid, site, pos) = installed.expect("carrier should finish plant hold");
        assert_eq!(cid, "atk1");
        assert_eq!(site, 0);

        // Server confirms plant -> bomb is planted.
        bomb.plant(site, pos, 0.0);
        bots[2].feet = [10.2, 0.0, 10.2]; // Defender arrives at planted bomb.

        let mut uninstalled = None;
        for _ in 0..20 {
            let tick = driver.update(0.5, &bomb, &bots, 1, 0.1);
            if let Some(BombDriverAction::Uninstall { bot_id }) = tick.action {
                uninstalled = Some(bot_id);
                break;
            }
            assert!(tick.directives["def1"].holding);
            assert_eq!(tick.directives["def1"].hold_kind, Some(HoldKind::Defuse));
            // Attacker perimeter directive points near planted C4.
            let atk2_obj = tick.directives["atk2"].objective.expect("post-plant crossfire");
            let dist = ((atk2_obj[0] - pos[0]).powi(2) + (atk2_obj[2] - pos[2]).powi(2)).sqrt();
            assert!((6.4..=13.1).contains(&dist));
        }
        assert_eq!(uninstalled.as_deref(), Some("def1"));

        bomb.defuse();
        let end_tick = driver.update(0.1, &bomb, &bots, 1, 0.1);
        assert!(!end_tick.directives["def1"].holding);
        assert!(end_tick.directives["atk2"].objective.is_none());
    }
}
