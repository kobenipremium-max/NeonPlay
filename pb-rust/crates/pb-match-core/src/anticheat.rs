use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::core::{
    dist3, id_statics, item_classified, vec_of, GrenadeHitInfo, HitDataInfo, PacketMeta,
};
use crate::data::{ItemStat, MatchData};
use crate::types::{
    AtomicStats, Half3, MatchConfig, PlayerModel, RoomModel, Sink, Stats, DAMAGE_UP_MAX,
    FIRE_DELAY_MIN, FIRE_RATE_SLACK, FIRE_SPEED_TITLE_MAX, FIRE_WINDOW_MS, HEAD_DAMAGE_MAX,
    HIT_PART_HEAD, HIT_TYPE_WEB_FINAL_DAMAGE, OBJ_TYPE_OBJECT, OBJ_TYPE_USER_OBJECT,
    PART_RATE_MAX, STRIKE_WINDOW_MS, WARN_EVERY_MS, WEB_PART_RATE_MAX,
};

#[derive(Debug, Clone)]
pub struct WarnEntry {
    pub at: i64,
    pub n: i32,
}

#[derive(Default)]
pub struct AcState {
    pub fire_log: HashMap<String, Vec<i64>>,
    pub rate_strikes: HashMap<String, Vec<i64>>,
    pub speed_strikes: HashMap<String, Vec<i64>>,
    pub strikes: HashMap<String, Vec<i64>>,
    pub warned: HashMap<String, WarnEntry>,
    pub stats: Stats,
    pub shared_stats: Option<Arc<AtomicStats>>,
}

impl AcState {
    pub fn group_of(&self, data: &MatchData, id: i32) -> i32 {
        data.weapon_group.get(&id).copied().unwrap_or(id)
    }

    pub fn stats_of(&self, data: &MatchData, id: i32) -> Option<ItemStat> {
        if let Some(&s) = data.item_stats.get(&id) {
            return Some(s);
        }
        let grp = self.group_of(data, id);
        if let Some(&s) = data.item_stats.get(&grp) {
            return Some(s);
        }
        fallback_weapon_stat(id)
    }

    pub fn add_to_loadout(&self, data: &MatchData, lo: &mut HashSet<i32>, id: i32) {
        if id <= 0 {
            return;
        }
        lo.insert(id);
        if let Some(st) = self.stats_of(data, id) {
            if st.alt > 0 {
                lo.insert(st.alt);
            }
        }
    }

    pub fn has_loadout_weapon(
        &self,
        cfg: &MatchConfig,
        data: &MatchData,
        player: Option<&PlayerModel>,
        id: i32,
    ) -> Option<i32> {
        let Some(p) = player else {
            return Some(id);
        };
        let Some(lo) = p.loadout.as_ref() else {
            return Some(id);
        };
        if !cfg.check_loadout {
            return Some(id);
        }
        if lo.contains(&id) {
            return Some(id);
        }
        let g = self.group_of(data, id);
        lo.iter().find(|&&w| self.group_of(data, w) == g).copied()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn loadout_weapon(
        &mut self,
        cfg: &MatchConfig,
        data: &MatchData,
        out: Option<&dyn Sink>,
        is_host_peer: bool,
        room: &mut RoomModel,
        slot: usize,
        id: i32,
        pk: &PacketMeta,
    ) -> Option<i32> {
        let player = room.get_player(slot as i32);
        if let Some(res) = self.has_loadout_weapon(cfg, data, player, id) {
            return Some(res);
        }
        let mut ids: Vec<i32> = player
            .and_then(|p| p.loadout.as_ref())
            .map(|lo| lo.iter().copied().collect())
            .unwrap_or_default();
        ids.sort_unstable();
        let joined: Vec<String> = ids.iter().map(ToString::to_string).collect();
        self.reject(
            cfg,
            out,
            is_host_peer,
            Some(room),
            pk,
            "loadout",
            &format!(
                "weapon {id} is not in slot {slot}'s loadout [{}]",
                joined.join(", ")
            ),
            true,
        );
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn screen_hit(
        &mut self,
        cfg: &MatchConfig,
        data: &MatchData,
        out: Option<&dyn Sink>,
        is_host_peer: bool,
        room: &mut RoomModel,
        slot: usize,
        pk: &PacketMeta,
        hit: &HitDataInfo,
        prop_break: bool,
        single_hit: bool,
    ) -> bool {
        if no_effect_object(room, hit.hit_index, hit.object_id as i32) {
            return true;
        }
        let Some(resolved) =
            self.loadout_weapon(cfg, data, out, is_host_peer, room, slot, hit.weapon_id, pk)
        else {
            return false;
        };
        let st = self.stats_of(data, resolved);
        let raw = (hit.hit_index >> 21) as i32;
        if cfg.anti_script {
            let Some(stat) = st else {
                return self.reject(
                    cfg,
                    out,
                    is_host_peer,
                    Some(room),
                    pk,
                    "stats",
                    &format!(
                        "The Item Statistic was not found. Please add: {} to config!",
                        hit.weapon_id
                    ),
                    true,
                );
            };
            let blast = if prop_break {
                data.prop_blast.get(&room.map_id).copied().unwrap_or(0.0)
            } else {
                0.0
            };
            if self
                .validate_hit_data_opts(raw, hit, stat, resolved, blast, single_hit)
                .is_none()
            {
                let part = ((hit.hit_index >> 11) & 63) as i32;
                return self.reject(
                    cfg,
                    out,
                    is_host_peer,
                    Some(room),
                    pk,
                    "damage",
                    &format!(
                        "hit {raw} part {part} with {} on {}",
                        hit.weapon_id, hit.object_id
                    ),
                    true,
                );
            }
        }
        let victim = if (hit.hit_index & 3) as i32 == OBJ_TYPE_OBJECT {
            format!("o{}", hit.object_id)
        } else {
            format!("u{}", hit.object_id)
        };
        self.under_fire_rate(
            cfg,
            data,
            out,
            is_host_peer,
            room,
            slot,
            pk,
            resolved,
            st,
            &victim,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn screen_grenade_hit(
        &mut self,
        cfg: &MatchConfig,
        data: &MatchData,
        out: Option<&dyn Sink>,
        is_host_peer: bool,
        room: &mut RoomModel,
        slot: usize,
        pk: &PacketMeta,
        hit: &GrenadeHitInfo,
    ) -> Option<i32> {
        let resolved =
            self.loadout_weapon(cfg, data, out, is_host_peer, room, slot, hit.weapon_id, pk)?;
        let Some(v) =
            self.validate_grenade_hit(cfg, data, out, (hit.hit_info >> 21) as i32, hit, resolved)
        else {
            self.reject(
                cfg,
                out,
                is_host_peer,
                Some(room),
                pk,
                "damage",
                &format!("grenade hit {} with {}", hit.hit_info >> 21, hit.weapon_id),
                true,
            );
            return None;
        };
        let victim = if (hit.hit_info & 3) as i32 == OBJ_TYPE_OBJECT {
            format!("o{}", hit.object_id)
        } else {
            format!("u{}", hit.object_id)
        };
        let st = self.stats_of(data, resolved);
        if !self.under_fire_rate(
            cfg,
            data,
            out,
            is_host_peer,
            room,
            slot,
            pk,
            resolved,
            st,
            &victim,
        ) {
            return None;
        }
        Some(v)
    }

    pub fn validate_hit_data(
        &self,
        raw: i32,
        hit: &HitDataInfo,
        st: ItemStat,
        w: i32,
        blast: f64,
    ) -> Option<i32> {
        self.validate_hit_data_opts(raw, hit, st, w, blast, false)
    }

    pub fn validate_hit_data_opts(
        &self,
        raw: i32,
        hit: &HitDataInfo,
        st: ItemStat,
        w: i32,
        blast: f64,
        single_hit: bool,
    ) -> Option<i32> {
        let cls = item_classified(id_statics(w, 2));
        let d = dist3(vec_of(hit.start_bullet), vec_of(hit.end_bullet));
        if cls == 3 || d <= st.range {
            if cls == 3 && d > st.range {
                return None;
            }
            let mut part = ((hit.hit_index >> 11) & 63) as i32;
            let ht = (hit.hit_index & 3) as i32;
            if ht == OBJ_TYPE_USER_OBJECT {
                part &= 31;
            }
            if part != HIT_PART_HEAD || ht == OBJ_TYPE_OBJECT {
                let mut num2 = st.damage;
                if cls != 3 {
                    num2 = st.damage + (((st.damage * 30.0) as i32) / 100) as f64;
                }
                let dmg_max = if st.damage_max == 0.0 {
                    st.damage
                } else {
                    st.damage_max
                };
                let mut part_rate = PART_RATE_MAX;
                if ht == OBJ_TYPE_USER_OBJECT
                    && ((hit.hit_index >> 17) & 7) as i32 == HIT_TYPE_WEB_FINAL_DAMAGE
                {
                    part_rate = WEB_PART_RATE_MAX;
                }
                let honest = (dmg_max * part_rate * (1.0 + DAMAGE_UP_MAX) + 0.5) as i32 as f64;
                let mut cap_val = num2.max(honest.max(blast));
                if single_hit && st.hits >= 6 && cls == 1 {
                    cap_val = cap_val.max((st.damage * 3.6).floor());
                }
                if (raw as f64) > cap_val {
                    return None;
                }
            } else if raw > HEAD_DAMAGE_MAX {
                return None;
            }
            return Some(raw);
        }
        None
    }

    pub fn validate_grenade_hit(
        &self,
        cfg: &MatchConfig,
        data: &MatchData,
        out: Option<&dyn Sink>,
        raw: i32,
        hit: &GrenadeHitInfo,
        w: i32,
    ) -> Option<i32> {
        if !cfg.anti_script {
            return Some(raw * 2);
        }
        let Some(st) = self.stats_of(data, w) else {
            if let Some(sink) = out {
                sink.log(&format!(
                    "The Item Statistic was not found. Please add: {} to config!",
                    hit.weapon_id
                ));
            }
            return None;
        };
        if item_classified(id_statics(w, 2)) == 4
            && (dist3(vec_of(hit.fire_pos), vec_of(hit.hit_pos)) > st.range
                || (raw as f64) > st.damage)
        {
            return None;
        }
        Some(raw * 2)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn under_fire_rate(
        &mut self,
        cfg: &MatchConfig,
        data: &MatchData,
        out: Option<&dyn Sink>,
        is_host_peer: bool,
        room: &mut RoomModel,
        slot: usize,
        pk: &PacketMeta,
        w: i32,
        st: Option<ItemStat>,
        victim: &str,
    ) -> bool {
        if !cfg.fire_rate_cap {
            return true;
        }
        let Some(stat) = st else {
            return true;
        };
        let hits = if stat.hits <= 0 { 1 } else { stat.hits };
        let delay = FIRE_DELAY_MIN.max(stat.fire_delay - FIRE_SPEED_TITLE_MAX);
        let limit = (((hits as f64) * ((FIRE_WINDOW_MS as f64) / 1000.0) / delay)
            * (1.0 + FIRE_RATE_SLACK))
            .floor() as usize
            + (hits as usize);
        let extra = if stat.multi || victim.starts_with('o') {
            format!(":{victim}")
        } else {
            String::new()
        };
        let key = format!(
            "{}:{}:{}{}",
            room.unique_room_id,
            slot,
            self.group_of(data, w),
            extra
        );
        let now = pk.receive_date;
        let recent = self.fire_log.entry(key).or_default();
        recent.retain(|&t| now - t < FIRE_WINDOW_MS);
        if recent.len() >= limit {
            let rk = format!("{}:{}", room.unique_room_id, slot);
            let r_list = self.rate_strikes.entry(rk).or_default();
            r_list.retain(|&t| now - t < 5000);
            r_list.push(now);
            let hard = r_list.len() >= 3;
            self.reject(
                cfg,
                out,
                is_host_peer,
                Some(room),
                pk,
                "rate",
                &format!("slot {slot} over {limit} hits / {FIRE_WINDOW_MS} ms with {w}"),
                hard,
            );
            return false;
        }
        recent.push(now);
        if self.fire_log.len() > 4096 {
            self.fire_log
                .retain(|_, v| !v.is_empty() && now - v[v.len() - 1] < FIRE_WINDOW_MS);
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn check_move_speed(
        &mut self,
        cfg: &MatchConfig,
        out: Option<&dyn Sink>,
        is_host_peer: bool,
        room: &mut RoomModel,
        slot: usize,
        pk: &PacketMeta,
        new_pos: Half3,
        fallback_now: i64,
    ) {
        if !cfg.anti_script {
            return;
        }
        let Some(p) = room.get_player(slot as i32) else {
            return;
        };
        if p.dead || p.is_gm {
            return;
        }
        let now = if pk.receive_date > 0 {
            pk.receive_date
        } else {
            fallback_now
        };
        if now < p.respawn_grace_until || p.last_pos_at <= 0 {
            if let Some(pm) = room.get_player_mut(slot as i32) {
                pm.last_pos = new_pos;
                pm.last_pos_at = now;
            }
            return;
        }
        let dt_ms = now - p.last_pos_at;
        if dt_ms < 150 {
            return;
        }
        let prev_v = vec_of(p.last_pos);
        let next_v = vec_of(new_pos);
        let dx = (next_v[0] - prev_v[0]) as f64;
        let dz = (next_v[2] - prev_v[2]) as f64;
        let dist_xz = (dx * dx + dz * dz).sqrt();
        let speed = dist_xz / ((dt_ms as f64) / 1000.0);
        if let Some(pm) = room.get_player_mut(slot as i32) {
            pm.last_pos = new_pos;
            pm.last_pos_at = now;
        }
        if dist_xz > 4.0 && speed > 18.5 {
            let sk = format!("{}:{slot}", room.unique_room_id);
            let list = self.speed_strikes.entry(sk.clone()).or_default();
            list.retain(|&t| now - t < 10000);
            list.push(now);
            if list.len() >= 4 {
                self.speed_strikes.remove(&sk);
                self.reject(
                    cfg,
                    out,
                    is_host_peer,
                    Some(room),
                    pk,
                    "speed",
                    &format!("slot {slot} speed {speed:.1} m/s (dist {dist_xz:.1} m)"),
                    true,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn reject(
        &mut self,
        cfg: &MatchConfig,
        out: Option<&dyn Sink>,
        is_host_peer: bool,
        room: Option<&mut RoomModel>,
        pk: &PacketMeta,
        kind: &str,
        detail: &str,
        hard: bool,
    ) -> bool {
        self.stats.rejected += 1;
        if let Some(shared) = &self.shared_stats {
            shared.rejected.fetch_add(1, Ordering::Relaxed);
        }
        let now = pk.receive_date;
        let wk = format!("{}:{kind}", pk.slot);
        let should_emit = match self.warned.get(&wk) {
            None => true,
            Some(w) => now - w.at >= WARN_EVERY_MS,
        };
        if should_emit {
            let extra = match self.warned.get(&wk) {
                Some(w) if w.n > 0 => format!(" (+{} more since the last line)", w.n),
                _ => String::new(),
            };
            self.warned.insert(wk, WarnEntry { at: now, n: 0 });
            let line = format!("[anti-cheat] slot {}: {}{}", pk.slot, detail, extra);
            if let Some(sink) = out {
                sink.warn(&line);
            }
        } else if let Some(w) = self.warned.get_mut(&wk) {
            w.n += 1;
        }

        let Some(rm) = room else {
            return false;
        };
        let actor = rm.get_player(pk.slot as i32);
        let is_gm = actor.is_some_and(|a| a.is_gm);
        let is_proxied_bot = actor.is_some_and(|a| a.client != pk.peer && is_host_peer);
        if !hard || cfg.strike_limit == 0 || is_gm || is_proxied_bot {
            return false;
        }
        if rm.kicked.contains(&(pk.slot as i32)) {
            return false;
        }
        let sk = format!("{}:{}", rm.unique_room_id, pk.slot);
        let list = self.strikes.entry(sk.clone()).or_default();
        list.retain(|&t| now - t < STRIKE_WINDOW_MS);
        list.push(now);
        let strike_count = list.len();
        if strike_count >= cfg.strike_limit {
            rm.kicked.insert(pk.slot as i32);
            self.strikes.remove(&sk);
            let why = format!(
                "{strike_count} anti-cheat strikes in {} s (last: {kind})",
                STRIKE_WINDOW_MS / 1000
            );
            if let Some(sink) = out {
                sink.log(&format!("slot {} dropped: {why}", pk.slot));
                sink.kick(&pk.peer, &why);
            }
        }
        false
    }
}

pub fn fallback_weapon_stat(id: i32) -> Option<ItemStat> {
    if !(100_000..=599_999).contains(&id) {
        return None;
    }
    let cls = (id / 1000) % 100;
    match cls {
        3 => Some(ItemStat {
            damage: 38.0,
            damage_max: 42.0,
            range: 180.0,
            fire_delay: 0.068,
            hits: 1,
            ..Default::default()
        }),
        4 => Some(ItemStat {
            damage: 30.0,
            damage_max: 32.0,
            range: 100.0,
            fire_delay: 0.055,
            hits: 2,
            ..Default::default()
        }),
        18 => Some(ItemStat {
            damage: 26.0,
            damage_max: 28.0,
            range: 100.0,
            fire_delay: 0.055,
            hits: 2,
            ..Default::default()
        }),
        5 => Some(ItemStat {
            damage: 145.0,
            damage_max: 200.0,
            range: 250.0,
            fire_delay: 0.20,
            hits: 1,
            ..Default::default()
        }),
        6 => Some(ItemStat {
            damage: 30.0,
            damage_max: 34.0,
            range: 70.0,
            fire_delay: 0.22,
            hits: 9,
            multi: true,
            ..Default::default()
        }),
        10 => Some(ItemStat {
            damage: 38.0,
            damage_max: 42.0,
            range: 160.0,
            fire_delay: 0.075,
            hits: 1,
            ..Default::default()
        }),
        2 | 14 => Some(ItemStat {
            damage: 65.0,
            damage_max: 75.0,
            range: 90.0,
            fire_delay: 0.065,
            hits: 2,
            ..Default::default()
        }),
        1 | 15 | 23 => Some(ItemStat {
            damage: 120.0,
            damage_max: 140.0,
            range: 5.0,
            fire_delay: 0.25,
            hits: 2,
            ..Default::default()
        }),
        7 => Some(ItemStat {
            damage: 140.0,
            damage_max: 160.0,
            range: 35.0,
            fire_delay: 0.5,
            hits: 1,
            ..Default::default()
        }),
        8 | 27 | 28 => Some(ItemStat {
            damage: 50.0,
            damage_max: 60.0,
            range: 35.0,
            fire_delay: 0.5,
            hits: 1,
            ..Default::default()
        }),
        _ => None,
    }
}

pub fn no_effect_object(room: &RoomModel, hit_index: u32, object_id: i32) -> bool {
    if (hit_index & 3) as i32 != OBJ_TYPE_OBJECT {
        return false;
    }
    let Some(oi) = room.get_object(object_id) else {
        return true;
    };
    oi.model.is_none()
}
