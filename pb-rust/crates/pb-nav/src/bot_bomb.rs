use crate::graph::BombSite;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const BOMB_PLANT_TIME: f32 = 5.0;
pub const BOMB_DEFUSE_TIME: f32 = 7.0;
pub const BOMB_PLANT_TIME_KIT: f32 = 3.0;
pub const BOMB_DEFUSE_TIME_KIT: f32 = 5.0;
pub const BOMB_FUSE_TIME: f32 = 42.0;
pub const BOMB_BOT_REACH_XZ: f32 = 2.5;
pub const BOMB_BOT_REACH_Y: f32 = 1.2;
pub const BOMB_RETRY_S: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HoldKind {
    Plant,
    Defuse,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum BombState {
    Idle,
    Planted { site: u8, pos: [f32; 3] },
    Exploded,
    Defused,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BombMode {
    pub state: BombState,
    pub attackers: u8,
    pub fuse_left: f32,
    pub speed_kit: bool,
    pub sites: Vec<BombSite>,
}

impl BombMode {
    pub fn new(sites: Vec<BombSite>) -> Self {
        Self {
            state: BombState::Idle,
            attackers: 0,
            fuse_left: 0.0,
            speed_kit: false,
            sites,
        }
    }

    pub fn plant_seconds(&self) -> f32 {
        if self.speed_kit {
            BOMB_PLANT_TIME_KIT
        } else {
            BOMB_PLANT_TIME
        }
    }

    pub fn defuse_seconds(&self) -> f32 {
        if self.speed_kit {
            BOMB_DEFUSE_TIME_KIT
        } else {
            BOMB_DEFUSE_TIME
        }
    }

    pub fn reset(&mut self, attackers: u8) {
        self.state = BombState::Idle;
        self.attackers = attackers;
        self.fuse_left = 0.0;
    }

    pub fn plant(&mut self, site: u8, pos: [f32; 3], fuse_elapsed: f32) {
        if matches!(self.state, BombState::Planted { .. }) {
            return;
        }
        self.state = BombState::Planted { site, pos };
        self.fuse_left = (BOMB_FUSE_TIME - fuse_elapsed).max(0.0);
    }

    pub fn defuse(&mut self) {
        if !matches!(self.state, BombState::Planted { .. }) {
            return;
        }
        self.state = BombState::Defused;
        self.fuse_left = 0.0;
    }

    /// Advances fuse timer; returns `true` when the bomb just exploded.
    pub fn tick_fuse(&mut self, dt: f32) -> bool {
        if matches!(self.state, BombState::Planted { .. }) {
            self.fuse_left = (self.fuse_left - dt).max(0.0);
            if self.fuse_left <= 0.0 {
                self.state = BombState::Exploded;
                return true;
            }
        }
        false
    }
}

#[derive(Debug, Clone)]
pub struct BombBotInput {
    pub id: String,
    pub alive: bool,
    pub team: u8,
    pub in_combat: bool,
    pub feet: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct BombBotDirective {
    pub bot_id: String,
    pub objective: Option<[f32; 3]>,
    pub holding: bool,
    pub hold_kind: Option<HoldKind>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BombDriverAction {
    Install {
        bot_id: String,
        site: u8,
        pos: [f32; 3],
    },
    Uninstall {
        bot_id: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BombTickResult {
    pub directives: HashMap<String, BombBotDirective>,
    pub action: Option<BombDriverAction>,
}

/// Deterministic unit hash in `[0, 1)` from a bot id so squadmates spread around sites
/// without thrashing paths each tick (`botBomb.ts` `hash01`).
pub fn hash01(id: &str) -> f32 {
    let mut h: u32 = 2166136261;
    for b in id.encode_utf16() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    (h as f64 / 4_294_967_296.0) as f32
}

pub fn ring_point(center: [f32; 3], bot_id: &str, radius_min: f32, radius_max: f32) -> [f32; 3] {
    let u = hash01(bot_id);
    let angle = u * std::f32::consts::TAU;
    let r = radius_min + ((u * 7.919) % 1.0) * (radius_max - radius_min);
    [
        center[0] + angle.cos() * r,
        center[1],
        center[2] + angle.sin() * r,
    ]
}

#[derive(Debug, Clone)]
pub struct BotBombDriver {
    site: Option<BombSite>,
    round: i32,
    pub carrier_id: Option<String>,
    pub defuser_id: Option<String>,
    prefer_carrier: Option<String>,
    prefer_defuser: Option<String>,
    hold: f32,
    asked_at: f32,
    clock: f32,
}

impl Default for BotBombDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl BotBombDriver {
    pub fn new() -> Self {
        Self {
            site: None,
            round: -1,
            carrier_id: None,
            defuser_id: None,
            prefer_carrier: None,
            prefer_defuser: None,
            hold: 0.0,
            asked_at: f32::NEG_INFINITY,
            clock: 0.0,
        }
    }

    pub fn prefer(&mut self, carrier_id: Option<String>, defuser_id: Option<String>) {
        self.prefer_carrier = carrier_id;
        self.prefer_defuser = defuser_id;
    }

    pub fn progress(&self, bomb: &BombMode) -> f32 {
        let total = match bomb.state {
            BombState::Planted { .. } => bomb.defuse_seconds(),
            _ => BOMB_PLANT_TIME,
        };
        (self.hold / total).min(1.0)
    }

    #[inline]
    fn in_reach(feet: [f32; 3], p: [f32; 3]) -> bool {
        let dx = feet[0] - p[0];
        let dz = feet[2] - p[2];
        let dy = (feet[1] - p[1]).abs();
        (dx * dx + dz * dz).sqrt() < BOMB_BOT_REACH_XZ && dy < BOMB_BOT_REACH_Y
    }

    pub fn update(
        &mut self,
        dt: f32,
        bomb: &BombMode,
        bots: &[BombBotInput],
        round: i32,
        site_rng_u01: f32,
    ) -> BombTickResult {
        self.clock += dt;
        if self.round != round {
            self.round = round;
            self.site = None;
            self.carrier_id = None;
            self.defuser_id = None;
            self.hold = 0.0;
            self.asked_at = f32::NEG_INFINITY;
        }

        let mut res = BombTickResult::default();
        for bot in bots {
            res.directives.insert(
                bot.id.clone(),
                BombBotDirective {
                    bot_id: bot.id.clone(),
                    objective: None,
                    holding: false,
                    hold_kind: None,
                },
            );
        }

        match bomb.state {
            BombState::Idle => {
                self.defuser_id = None;
                if bomb.sites.is_empty() {
                    return res;
                }

                let carrier_alive = self
                    .carrier_id
                    .as_ref()
                    .and_then(|id| bots.iter().find(|b| &b.id == id))
                    .is_some_and(|b| b.alive);

                if !carrier_alive {
                    self.carrier_id = None;
                    if let Some(pref) = self.prefer_carrier.take() {
                        if bots
                            .iter()
                            .any(|x| x.id == pref && x.alive && x.team == bomb.attackers)
                        {
                            self.carrier_id = Some(pref);
                        }
                    }
                    if self.carrier_id.is_none() {
                        self.carrier_id = bots
                            .iter()
                            .find(|x| x.alive && x.team == bomb.attackers)
                            .map(|x| x.id.clone());
                    }
                    self.hold = 0.0;
                }

                if self.carrier_id.is_some() && self.site.is_none() {
                    let idx = ((site_rng_u01.clamp(0.0, 0.999_999) * bomb.sites.len() as f32)
                        as usize)
                        .min(bomb.sites.len() - 1);
                    self.site = Some(bomb.sites[idx]);
                }
                let target_site = self.site.unwrap_or(bomb.sites[0]);

                let mut attacker_idx = 0usize;
                let mut defender_idx = 0usize;
                for bot in bots {
                    if !bot.alive {
                        continue;
                    }
                    if self.carrier_id.as_deref() == Some(bot.id.as_str()) {
                        continue;
                    }
                    if bot.team == bomb.attackers {
                        let obj = if attacker_idx % 3 == 2 {
                            None
                        } else {
                            Some(ring_point(target_site.pos, &bot.id, 4.5, 9.5))
                        };
                        if let Some(d) = res.directives.get_mut(&bot.id) {
                            d.objective = obj;
                        }
                        attacker_idx += 1;
                    } else {
                        let site = bomb.sites[defender_idx % bomb.sites.len()];
                        if let Some(d) = res.directives.get_mut(&bot.id) {
                            d.objective = Some(ring_point(site.pos, &bot.id, 5.5, 11.5));
                        }
                        defender_idx += 1;
                    }
                }

                if let Some(cid) = self.carrier_id.clone() {
                    if let Some(c) = bots.iter().find(|b| b.id == cid) {
                        let holding = !c.in_combat && Self::in_reach(c.feet, target_site.pos);
                        if let Some(d) = res.directives.get_mut(&cid) {
                            d.objective = Some(target_site.pos);
                            d.holding = holding;
                            d.hold_kind = if holding { Some(HoldKind::Plant) } else { None };
                        }
                        if holding {
                            self.hold += dt;
                            if self.hold >= BOMB_PLANT_TIME
                                && (self.clock - self.asked_at) >= BOMB_RETRY_S
                            {
                                self.asked_at = self.clock;
                                self.hold = 0.0;
                                if let Some(d) = res.directives.get_mut(&cid) {
                                    d.holding = false;
                                    d.hold_kind = None;
                                }
                                res.action = Some(BombDriverAction::Install {
                                    bot_id: cid,
                                    site: target_site.area,
                                    pos: target_site.pos,
                                });
                            }
                        } else {
                            self.hold = 0.0;
                        }
                    }
                }
            }
            BombState::Planted { pos: planted_pos, .. } => {
                self.carrier_id = None;
                let defuser_alive = self
                    .defuser_id
                    .as_ref()
                    .and_then(|id| bots.iter().find(|b| &b.id == id))
                    .is_some_and(|b| b.alive);

                if !defuser_alive {
                    self.defuser_id = None;
                    if let Some(pref) = self.prefer_defuser.take() {
                        if bots
                            .iter()
                            .any(|x| x.id == pref && x.alive && x.team != bomb.attackers)
                        {
                            self.defuser_id = Some(pref);
                        }
                    }
                    if self.defuser_id.is_none() {
                        let mut best_id: Option<String> = None;
                        let mut best_d = f32::INFINITY;
                        for x in bots {
                            if !x.alive || x.team == bomb.attackers {
                                continue;
                            }
                            let dx = x.feet[0] - planted_pos[0];
                            let dy = x.feet[1] - planted_pos[1];
                            let dz = x.feet[2] - planted_pos[2];
                            let d = (dx * dx + dy * dy + dz * dz).sqrt();
                            if d < best_d {
                                best_d = d;
                                best_id = Some(x.id.clone());
                            }
                        }
                        self.defuser_id = best_id;
                    }
                    self.hold = 0.0;
                }

                for bot in bots {
                    if !bot.alive {
                        continue;
                    }
                    if self.defuser_id.as_deref() == Some(bot.id.as_str()) {
                        continue;
                    }
                    let obj = if bot.team == bomb.attackers {
                        ring_point(planted_pos, &bot.id, 6.5, 13.0)
                    } else {
                        ring_point(planted_pos, &bot.id, 4.0, 9.0)
                    };
                    if let Some(d) = res.directives.get_mut(&bot.id) {
                        d.objective = Some(obj);
                    }
                }

                if let Some(did) = self.defuser_id.clone() {
                    if let Some(def) = bots.iter().find(|b| b.id == did) {
                        let holding = !def.in_combat && Self::in_reach(def.feet, planted_pos);
                        if let Some(d) = res.directives.get_mut(&did) {
                            d.objective = Some(planted_pos);
                            d.holding = holding;
                            d.hold_kind = if holding { Some(HoldKind::Defuse) } else { None };
                        }
                        if holding {
                            self.hold += dt;
                            if self.hold >= bomb.defuse_seconds()
                                && (self.clock - self.asked_at) >= BOMB_RETRY_S
                            {
                                self.asked_at = self.clock;
                                self.hold = 0.0;
                                if let Some(d) = res.directives.get_mut(&did) {
                                    d.holding = false;
                                    d.hold_kind = None;
                                }
                                res.action = Some(BombDriverAction::Uninstall { bot_id: did });
                            }
                        } else {
                            self.hold = 0.0;
                        }
                    }
                }
            }
            BombState::Exploded | BombState::Defused => {
                // Round over: nobody holds or advances an objective.
                self.hold = 0.0;
            }
        }

        res
    }
}
