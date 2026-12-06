pub mod bot_sim;
pub mod channel;
pub mod db_worker;
pub mod game_server;
pub mod match_bridge;
pub mod packets;
pub mod room_handlers;
pub mod room_model;
pub mod room_packets;
pub mod vote;

// Part 2 modules (implemented by Worker D2)
pub mod bug_reports;
pub mod chat_guard;
pub mod clan_handlers;
pub mod clan_war_handlers;
pub mod gm_commands;
pub mod item_handlers;
pub mod player_commands;
pub mod profile_handlers;
pub mod progress;
pub mod reports;
pub mod social_handlers;

pub use bot_sim::{
    room_has_real_human_locked, sim_bot_counts_locked, sim_bot_ready_counts_locked,
    sim_bot_roster_locked, BotMapSpec, BotSim, SimBotRosterEntry, SimChannelStat, SimStatsInfo,
    PRO_BOMB_MAPS, PRO_DEATHMATCH_MAPS,
};
pub use channel::{load_channels, Channel, ChannelInner, ChannelModel, PlayerSession, ServerInfo};
pub use db_worker::{AccountHandle, DbJob, DbWorker};
pub use game_server::{
    room_id_of, room_mode_label, room_of, GameError, GameManager, GameServer, GameSession,
    LiveMatchInfo, PlayerRankInfo,
};
pub use match_bridge::{InProcessMatchBridge, MatchBridge, RemoteMatchClient};
pub use room_handlers::{
    end_battle_forced, end_battle_with_winner, remove_player, sim_bot_skill_for_level,
};
pub use room_model::{
    enforce_room_weapons, id_allowed, BattleSlotSummary, ChatLine, ClanMatchRef, MapMatch, MapRule,
    MapStore, Room, RoomModel, RoomServices, RoomSlotRewards, SlotModel, TimerHandle,
};
pub use room_packets::{FragEntry, FragInfo, SlotChange};
pub use vote::{RoomVote, VoteKind};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room_handlers::{
        handle_bomb_install, handle_bomb_uninstall, handle_ready_battle, handle_start_battle,
        handle_timer_sync, start_battle_locked, stop_count_down_by_slot_locked,
    };
    use crate::room_model::{
        ROOM_COND_BOMB, ROOM_COND_DEATH_MATCH, ROOM_COND_FREE_FOR_ALL, ROOM_STATE_BATTLE,
        ROOM_STATE_COUNTDOWN, ROOM_STATE_LOADING, ROOM_STATE_PRE_BATTLE, ROOM_STATE_READY,
        SLOT_STATE_BATTLE, SLOT_STATE_EMPTY, SLOT_STATE_LOAD, SLOT_STATE_NORMAL,
        SLOT_STATE_PRESTART, SLOT_STATE_READY, TEAM_CT, TEAM_FR,
    };
    use chrono::Utc;
    use dashmap::DashMap;
    use parking_lot::Mutex;
    use pb_config::Config;
    use pb_match_core::{MatchData, RespawnSyncIn, WeaponsLoadout};
    use pb_match_server::{Config as MatchSrvConfig, MatchServer};
    use pb_proto_pb::packet::{Reader, Writer};
    use pb_shared::Account;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    struct CapSvc {
        accs: DashMap<i64, AccountHandle>,
        sent: Mutex<std::collections::HashMap<i64, Vec<Vec<u8>>>>,
    }

    impl CapSvc {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                accs: DashMap::new(),
                sent: Mutex::new(std::collections::HashMap::new()),
            })
        }

        fn packets(&self, pid: i64) -> Vec<Vec<u8>> {
            self.sent.lock().get(&pid).cloned().unwrap_or_default()
        }
    }

    impl RoomServices for CapSvc {
        fn get_account(&self, pid: i64) -> Option<AccountHandle> {
            self.accs.get(&pid).map(|a| Arc::clone(a.value()))
        }

        fn send(&self, a: &AccountHandle, b: &[u8]) {
            let pid = a.lock().player_id;
            self.sent.lock().entry(pid).or_default().push(b.to_vec());
        }

        fn send_pid(&self, pid: i64, b: &[u8]) {
            self.sent.lock().entry(pid).or_default().push(b.to_vec());
        }

        fn update_status(&self, _a: &AccountHandle) {}
    }

    fn packet_op(b: &[u8]) -> u16 {
        if b.len() < 2 {
            return 0;
        }
        u16::from_le_bytes([b[0], b[1]])
    }

    fn read_ack_code(pkt: &[u8]) -> (u16, u32) {
        let mut r = Reader::new(pkt, 0);
        let op = r.read_h().unwrap_or(0);
        if op == 5124 {
            let _ = r.read_h();
            let _ = r.read_c();
            let code = r.read_d().unwrap_or(0);
            return (op, code);
        }
        (op, 0)
    }

    fn setup_pvp_test_room(
        players: &[(i64, i32)],
    ) -> (
        Arc<GameManager>,
        Arc<Mutex<Room>>,
        Vec<Arc<GameSession>>,
        Arc<CapSvc>,
    ) {
        let svc = CapSvc::new();
        let mgr = GameManager::new(
            Arc::new(Config::default()),
            None,
            None,
            None,
            None,
            None,
            Vec::new(),
        );
        let ch = Arc::new(Channel::new(1, 0, 1, 10));
        let rm_arc = Room::new_shared(
            1,
            Arc::clone(&ch),
            Arc::clone(&svc) as Arc<dyn RoomServices>,
            Some(Arc::downgrade(&mgr)),
            Some(Arc::clone(&mgr.maps)),
        );
        {
            let mut rm = rm_arc.lock();
            rm.room_type = ROOM_COND_DEATH_MATCH;
            rm.stage = 0;
            rm.map_id = 4;
            rm.generate_seed();
        }

        let mut clients = Vec::with_capacity(players.len());
        for (i, &(pid, team)) in players.iter().enumerate() {
            let mut acc = Account::new(Utc::now() - chrono::Duration::seconds(10));
            acc.player_id = pid;
            acc.nickname = format!("Player{}", char::from(b'A' + i as u8));
            acc.channel_id = ch.id;
            acc.server_id = ch.server_id;
            acc.slot_id = -1;
            let acc_h = Arc::new(Mutex::new(acc));
            svc.accs.insert(pid, Arc::clone(&acc_h));
            mgr.accounts.insert(pid, Arc::clone(&acc_h));

            let slot = {
                let mut rm = rm_arc.lock();
                let sl = rm.add_player(&acc_h, team);
                assert!(sl >= 0, "failed to add player {pid} to team {team}");
                if i == 0 {
                    rm.leader = sl;
                }
                sl
            };
            let _ = slot;

            let cl = GameSession::new_for_test(Arc::clone(&mgr), 1, pid as u32, "127.0.0.1".into());
            cl.set_player_for_test(Arc::clone(&acc_h));
            let svc_send = Arc::clone(&svc);
            let acc_send = Arc::clone(&acc_h);
            cl.set_send_hook(Arc::new(move |b: &[u8]| {
                svc_send.send(&acc_send, b);
            }));
            mgr.sessions.insert(pid, Arc::clone(&cl));
            clients.push(cl);
        }
        (mgr, rm_arc, clients, svc)
    }

    fn enter_pre_start(rm_arc: &Arc<Mutex<Room>>, clients: &[&Arc<GameSession>]) {
        let mut rm = rm_arc.lock();
        for cl in clients {
            let p = cl.player().unwrap();
            let slot_id = p.lock().slot_id;
            let s = rm.get_slot_mut(slot_id).expect("slot missing");
            assert_eq!(s.state, SLOT_STATE_LOAD);
            s.state = SLOT_STATE_PRESTART;
        }
        rm.state = ROOM_STATE_PRE_BATTLE;
    }

    #[test]
    fn pvp_room_1v1_opposing_ready_starts_and_spawns() {
        let (_mgr, rm, clients, _) = setup_pvp_test_room(&[(101, TEAM_FR), (102, TEAM_CT)]);
        handle_ready_battle(&clients[1], &mut Reader::new(&[0u8], 0));
        {
            let guard = rm.lock();
            assert_eq!(guard.slots[guard.leader as usize].state, SLOT_STATE_NORMAL);
            let c1_slot = clients[1].player().unwrap().lock().slot_id as usize;
            assert_eq!(guard.slots[c1_slot].state, SLOT_STATE_READY);
        }
        handle_ready_battle(&clients[0], &mut Reader::new(&[0u8], 0));
        assert_eq!(rm.lock().state, ROOM_STATE_LOADING);
        enter_pre_start(&rm, &[&clients[0], &clients[1]]);
        handle_start_battle(&clients[0]);
        handle_start_battle(&clients[1]);
        assert_eq!(rm.lock().state, ROOM_STATE_BATTLE);
    }

    #[test]
    fn pvp_room_1v1_opposing_not_ready_returns_error() {
        let (_mgr, rm, clients, svc) = setup_pvp_test_room(&[(201, TEAM_FR), (202, TEAM_CT)]);
        handle_ready_battle(&clients[0], &mut Reader::new(&[0u8], 0));
        assert_eq!(rm.lock().state, ROOM_STATE_READY);
        let pkts = svc.packets(201);
        assert!(!pkts.is_empty());
        let (op, code) = read_ack_code(pkts.last().unwrap());
        assert_eq!(op, 5124);
        assert_eq!(code, 0x8000_1009);
    }

    #[test]
    fn pvp_room_solo_player_no_bots_starts_and_spawns() {
        let (_mgr, rm, clients, _) = setup_pvp_test_room(&[(301, TEAM_FR)]);
        handle_ready_battle(&clients[0], &mut Reader::new(&[0u8], 0));
        assert_eq!(rm.lock().state, ROOM_STATE_LOADING);
        enter_pre_start(&rm, &[&clients[0]]);
        handle_start_battle(&clients[0]);
        assert_eq!(rm.lock().state, ROOM_STATE_BATTLE);
    }

    #[test]
    fn pvp_room_same_team_players_no_bots_starts_and_spawns() {
        let (_mgr, rm, clients, _) = setup_pvp_test_room(&[(401, TEAM_FR), (402, TEAM_FR)]);
        handle_ready_battle(&clients[1], &mut Reader::new(&[0u8], 0));
        handle_ready_battle(&clients[0], &mut Reader::new(&[0u8], 0));
        assert_eq!(rm.lock().state, ROOM_STATE_LOADING);
        enter_pre_start(&rm, &[&clients[0], &clients[1]]);
        handle_start_battle(&clients[0]);
        handle_start_battle(&clients[1]);
        assert_eq!(rm.lock().state, ROOM_STATE_BATTLE);
    }

    #[test]
    fn pvp_room_1v1_bomb_mode_starts_immediately() {
        let (_mgr, rm, clients, _) = setup_pvp_test_room(&[(501, TEAM_FR), (502, TEAM_CT)]);
        rm.lock().room_type = ROOM_COND_BOMB;
        handle_ready_battle(&clients[1], &mut Reader::new(&[0u8], 0));
        handle_ready_battle(&clients[0], &mut Reader::new(&[0u8], 0));
        assert_eq!(rm.lock().state, ROOM_STATE_LOADING);
    }

    #[test]
    fn pvp_room_2v1_same_team_ready_opposing_unready_returns_error() {
        let (_mgr, rm, clients, svc) =
            setup_pvp_test_room(&[(601, TEAM_FR), (602, TEAM_FR), (603, TEAM_CT)]);
        rm.lock().room_type = ROOM_COND_BOMB;
        handle_ready_battle(&clients[1], &mut Reader::new(&[0u8], 0));
        handle_ready_battle(&clients[0], &mut Reader::new(&[0u8], 0));
        assert_eq!(rm.lock().state, ROOM_STATE_READY);
        let pkts = svc.packets(601);
        assert!(!pkts.is_empty());
        let (op, code) = read_ack_code(pkts.last().unwrap());
        assert_eq!(op, 5124);
        assert_eq!(code, 0x8000_1009);
    }

    #[test]
    fn pvp_room_countdown_stop_by_slot_checks_opposing_team() {
        let (_mgr, rm, clients, _) =
            setup_pvp_test_room(&[(701, TEAM_FR), (702, TEAM_CT), (703, TEAM_CT)]);
        let c1_slot = clients[1].player().unwrap().lock().slot_id;
        let c2_slot = clients[2].player().unwrap().lock().slot_id;
        {
            let mut g = rm.lock();
            g.room_type = ROOM_COND_BOMB;
            g.state = ROOM_STATE_COUNTDOWN;
            let ldr = g.leader as usize;
            g.slots[ldr].state = SLOT_STATE_READY;
            g.slots[c1_slot as usize].state = SLOT_STATE_READY;
            g.slots[c2_slot as usize].state = SLOT_STATE_READY;

            g.change_slot_state(c1_slot, SLOT_STATE_NORMAL, false);
            stop_count_down_by_slot_locked(&mut g, c1_slot);
            assert_eq!(g.state, ROOM_STATE_COUNTDOWN);

            g.change_slot_state(c2_slot, SLOT_STATE_NORMAL, false);
            stop_count_down_by_slot_locked(&mut g, c2_slot);
            assert_eq!(g.state, ROOM_STATE_READY);
        }
    }

    #[test]
    fn pvp_room_ffa_leader_in_nonzero_slot_starts_when_slot0_ready() {
        let (_mgr, rm, clients, _) = setup_pvp_test_room(&[(801, TEAM_FR), (802, TEAM_CT)]);
        let c1_slot = clients[1].player().unwrap().lock().slot_id;
        {
            let mut g = rm.lock();
            g.room_type = ROOM_COND_FREE_FOR_ALL;
            g.leader = c1_slot;
        }
        handle_ready_battle(&clients[0], &mut Reader::new(&[0u8], 0));
        handle_ready_battle(&clients[1], &mut Reader::new(&[0u8], 0));
        assert_eq!(rm.lock().state, ROOM_STATE_LOADING);
    }

    fn setup_bomb_test_room(
        kill_time: i32,
    ) -> (
        Arc<GameManager>,
        Arc<Mutex<Room>>,
        Arc<GameSession>,
        Arc<GameSession>,
        Arc<CapSvc>,
    ) {
        let svc = CapSvc::new();
        let mgr = GameManager::new(
            Arc::new(Config::default()),
            None,
            None,
            None,
            None,
            None,
            Vec::new(),
        );
        let ch = Arc::new(Channel::new(1, 0, 1, 10));
        let rm_arc = Room::new_shared(
            1,
            Arc::clone(&ch),
            Arc::clone(&svc) as Arc<dyn RoomServices>,
            Some(Arc::downgrade(&mgr)),
            Some(Arc::clone(&mgr.maps)),
        );

        let mut p_fr = Account::new(Utc::now());
        p_fr.player_id = 1001;
        p_fr.nickname = "Attacker".into();
        let p_fr_h = Arc::new(Mutex::new(p_fr));

        let mut p_ct = Account::new(Utc::now());
        p_ct.player_id = 1002;
        p_ct.nickname = "Defender".into();
        let p_ct_h = Arc::new(Mutex::new(p_ct));

        svc.accs.insert(1001, Arc::clone(&p_fr_h));
        svc.accs.insert(1002, Arc::clone(&p_ct_h));
        mgr.accounts.insert(1001, Arc::clone(&p_fr_h));
        mgr.accounts.insert(1002, Arc::clone(&p_ct_h));

        {
            let mut rm = rm_arc.lock();
            rm.room_type = ROOM_COND_BOMB;
            rm.kill_time = kill_time;
            rm.battle_start = Utc::now().timestamp_millis();
            rm.state = ROOM_STATE_BATTLE;
            assert_eq!(rm.add_player(&p_fr_h, TEAM_FR), 0);
            assert_eq!(rm.add_player(&p_ct_h, TEAM_CT), 1);
            rm.leader = 0;
            rm.slots[0].state = SLOT_STATE_BATTLE;
            rm.slots[1].state = SLOT_STATE_BATTLE;
        }
        Channel::add_room_locked(&mut ch.inner.lock(), 1, Arc::clone(&rm_arc));

        let cl_fr = GameSession::new_for_test(Arc::clone(&mgr), 1, 1001, "127.0.0.1".into());
        cl_fr.set_player_for_test(Arc::clone(&p_fr_h));
        let cl_ct = GameSession::new_for_test(Arc::clone(&mgr), 1, 1002, "127.0.0.1".into());
        cl_ct.set_player_for_test(Arc::clone(&p_ct_h));
        (mgr, rm_arc, cl_fr, cl_ct, svc)
    }

    async fn wait_until<F>(timeout: Duration, mut cond: F, msg: &str)
    where
        F: FnMut() -> bool,
    {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if cond() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("timed out: {msg}");
    }

    #[tokio::test]
    async fn bomb_install_explodes_and_restarts_round() {
        let (_mgr, rm, cl_fr, _cl_ct, svc) = setup_bomb_test_room(2);
        {
            let mut g = rm.lock();
            g.bomb_fuse_ms = 70;
            g.bomb_sync_ms = 20;
            g.round_restart_ms = 60;
            g.team_swap_start_ms = 20;
        }
        let mut w = Writer::new(32);
        w.write_d(0)
            .write_c(1)
            .write_d(0)
            .write_t(1.5)
            .write_t(2.5)
            .write_t(3.5);
        let req = w.into_bytes();
        handle_bomb_install(&cl_fr, &mut Reader::new(&req, 0));

        assert!(rm.lock().active_c4);
        let mut got_initial = false;
        for pkt in svc.packets(1001) {
            if packet_op(&pkt) != 5157 {
                continue;
            }
            let mut rd = Reader::new(&pkt, 2);
            let slot = rd.read_d().unwrap_or(99);
            let zone = rd.read_c().unwrap_or(99);
            let unk = rd.read_h().unwrap_or(0);
            let x = rd.read_t().unwrap_or(0.0);
            let y = rd.read_t().unwrap_or(0.0);
            let z = rd.read_t().unwrap_or(0.0);
            if slot == 0
                && zone == 1
                && unk == 42
                && (x - 1.5).abs() < 1e-4
                && (y - 2.5).abs() < 1e-4
                && (z - 3.5).abs() < 1e-4
            {
                got_initial = true;
                break;
            }
        }
        assert!(got_initial, "missing initial 5157 BombInstallAck");

        wait_until(
            Duration::from_millis(800),
            || {
                let mut has_resync = false;
                let mut has_explode = false;
                let mut has_pre_start = false;
                let mut has_start_r2 = false;
                for pkt in svc.packets(1001) {
                    match packet_op(&pkt) {
                        5157 => {
                            let mut rd = Reader::new(&pkt, 2);
                            let _ = rd.read_d();
                            let _ = rd.read_c();
                            if (rd.read_h().unwrap_or(0) & 0x8000) != 0 {
                                has_resync = true;
                            }
                        }
                        5155 => {
                            let mut rd = Reader::new(&pkt, 2);
                            let w = rd.read_c().unwrap_or(255) as i32;
                            let m = rd.read_c().unwrap_or(255);
                            if w == TEAM_FR && m == 2 {
                                has_explode = true;
                            }
                        }
                        5151 => has_pre_start = true,
                        5153 => {
                            let mut rd = Reader::new(&pkt, 2);
                            if rd.read_c().unwrap_or(0) == 2 {
                                has_start_r2 = true;
                            }
                        }
                        _ => {}
                    }
                }
                has_resync && has_explode && has_pre_start && has_start_r2
            },
            "expected resync 5157, 5155 motive=2, 5151, and 5153 round=2",
        )
        .await;

        let g = rm.lock();
        assert_eq!(g.fr_rounds, 1);
        assert_eq!(g.rounds, 2);
    }

    #[tokio::test]
    async fn bomb_defuse_ends_round_with_motive_3_and_cancels_explosion() {
        let (_mgr, rm, cl_fr, cl_ct, svc) = setup_bomb_test_room(2);
        {
            let mut g = rm.lock();
            g.bomb_fuse_ms = 80;
            g.bomb_sync_ms = 20;
            g.round_restart_ms = 40;
        }
        let mut wi = Writer::new(32);
        wi.write_d(0)
            .write_c(0)
            .write_d(0)
            .write_t(0.0)
            .write_t(0.0)
            .write_t(0.0);
        handle_bomb_install(&cl_fr, &mut Reader::new(&wi.into_bytes(), 0));

        let mut wu = Writer::new(8);
        wu.write_d(1);
        handle_bomb_uninstall(&cl_ct, &mut Reader::new(&wu.into_bytes(), 0));

        tokio::time::sleep(Duration::from_millis(120)).await;

        let mut got_5159 = false;
        let mut got_defuse_end = false;
        let mut got_explode = false;
        for pkt in svc.packets(1002) {
            match packet_op(&pkt) {
                5159 => got_5159 = true,
                5155 => {
                    let mut rd = Reader::new(&pkt, 2);
                    let w = rd.read_c().unwrap_or(255) as i32;
                    let m = rd.read_c().unwrap_or(255);
                    if w == TEAM_CT && m == 3 {
                        got_defuse_end = true;
                    }
                    if m == 2 {
                        got_explode = true;
                    }
                }
                _ => {}
            }
        }
        assert!(got_5159 && got_defuse_end && !got_explode);
        let g = rm.lock();
        assert_eq!(g.ct_rounds, 1);
        assert!(!g.active_c4);
    }

    #[tokio::test]
    async fn bomb_timer_sync_ignored_while_c4_planted_and_ends_round_when_idle() {
        let (_mgr, rm, cl_fr, _cl_ct, svc) = setup_bomb_test_room(2);
        {
            let mut g = rm.lock();
            g.bomb_fuse_ms = 500;
            g.bomb_sync_ms = 100;
            g.round_restart_ms = 40;
            g.battle_start = (Utc::now() - chrono::Duration::minutes(10)).timestamp_millis();
        }
        let mut wi = Writer::new(32);
        wi.write_d(0)
            .write_c(0)
            .write_d(0)
            .write_t(0.0)
            .write_t(0.0)
            .write_t(0.0);
        handle_bomb_install(&cl_fr, &mut Reader::new(&wi.into_bytes(), 0));

        let mut wts = Writer::new(16);
        wts.write_d(0)
            .write_t(0.0)
            .write_c(1)
            .write_c(5)
            .write_c(0)
            .write_h(20);
        let ts_bytes = wts.into_bytes();
        handle_timer_sync(&cl_fr, &mut Reader::new(&ts_bytes, 0));

        {
            let mut g = rm.lock();
            assert!(g.active_c4);
            assert_eq!(g.ct_rounds, 0);
            assert_eq!(g.state, ROOM_STATE_BATTLE);
            g.stop_bomb();
        }

        handle_timer_sync(&cl_fr, &mut Reader::new(&ts_bytes, 0));
        let mut got_timeout = false;
        for pkt in svc.packets(1001) {
            if packet_op(&pkt) == 5155 {
                let mut rd = Reader::new(&pkt, 2);
                let w = rd.read_c().unwrap_or(255) as i32;
                let m = rd.read_c().unwrap_or(255);
                if w == TEAM_CT && m == 1 {
                    got_timeout = true;
                }
            }
        }
        assert!(got_timeout);
    }

    #[tokio::test]
    async fn bomb_final_round_ends_match_without_duplicate_5155() {
        let (_mgr, rm, cl_fr, _cl_ct, svc) = setup_bomb_test_room(0);
        {
            let mut g = rm.lock();
            g.bomb_fuse_ms = 50;
            g.bomb_sync_ms = 20;
        }
        let mut wi = Writer::new(32);
        wi.write_d(0)
            .write_c(0)
            .write_d(0)
            .write_t(1.0)
            .write_t(0.0)
            .write_t(2.0);
        handle_bomb_install(&cl_fr, &mut Reader::new(&wi.into_bytes(), 0));

        wait_until(
            Duration::from_millis(600),
            || rm.lock().state == ROOM_STATE_READY,
            "expected final bomb explosion to reset room to READY",
        )
        .await;

        let mut cnt_5155 = 0;
        let mut cnt_5140 = 0;
        let mut motive_5155 = 0u8;
        for pkt in svc.packets(1001) {
            match packet_op(&pkt) {
                5155 => {
                    cnt_5155 += 1;
                    let mut rd = Reader::new(&pkt, 2);
                    let _ = rd.read_c();
                    motive_5155 = rd.read_c().unwrap_or(0);
                }
                5140 => cnt_5140 += 1,
                _ => {}
            }
        }
        assert_eq!(cnt_5155, 1);
        assert_eq!(motive_5155, 2);
        assert_eq!(cnt_5140, 1);
        assert_eq!(rm.lock().rounds, 1);
    }

    #[test]
    fn bot_sim_maps_include_cargo_ship_and_airport_and_no_map_111() {
        for mp in PRO_DEATHMATCH_MAPS {
            assert!(mp.map_id > 0 && mp.map_id != 16 && mp.map_id != 111);
        }
        for mp in PRO_BOMB_MAPS {
            assert!(mp.map_id > 0 && mp.map_id != 111);
        }
        assert!(PRO_BOMB_MAPS
            .iter()
            .any(|m| m.map_id == 46 && m.name == "Cargo Ship"));
        assert!(PRO_BOMB_MAPS
            .iter()
            .any(|m| m.map_id == 47 && m.name == "Airport"));
    }

    #[test]
    fn bot_sim_1000_population_and_human_join_pvp_room() {
        assert_eq!(crate::chat_guard::GM_MARK, "\x01GM");
        let mgr = GameManager::new(
            Arc::new(Config::default()),
            None,
            None,
            None,
            None,
            None,
            Vec::new(),
        );
        for i in 0..10 {
            mgr.add_channel_for_test(Arc::new(Channel::new(1, i, 1, 20)));
        }
        for i in 0..5 {
            mgr.add_channel_for_test(Arc::new(Channel::new(2, i, 1, 20)));
        }

        let sim = BotSim::start_new(Arc::clone(&mgr), 1000).expect("BotSim expected");
        let st = mgr.sim_stats();
        assert!(st.enabled);
        assert_eq!(st.bot_players, 1000);
        assert!(st.total_online >= 1000);
        assert!(st.active_rooms >= 28 && st.waiting_rooms > 0 && st.battle_rooms > 0);

        let srv1_chs = mgr.channels_for_server(1);
        assert_eq!(srv1_chs[1].players_len(), 0);
        for cid in [0usize, 5, 9] {
            assert!(srv1_chs[cid].players_len() >= 60);
        }
        let ch0 = Arc::clone(&srv1_chs[0]);
        let rms = ch0.rooms_snapshot();
        assert_eq!(rms.len(), 5);
        assert!(rms[0].lock().room_id >= 10);
        assert_eq!(ch0.next_free_room_id(), 0);

        let mut target_battle_room: Option<Arc<Mutex<Room>>> = None;
        for r_arc in &rms {
            let r = r_arc.lock();
            assert!(!r.is_bot_mode() && r.stage == 0);
            assert_eq!(r.balance_type, 1);
            assert_eq!(r.limit, 0);
            if r.state == ROOM_STATE_BATTLE && target_battle_room.is_none() {
                target_battle_room = Some(Arc::clone(r_arc));
            }
        }
        let target_rm = target_battle_room.unwrap_or_else(|| Arc::clone(&rms[0]));

        let mut human = Account::new(Utc::now());
        human.player_id = 777;
        human.nickname = "VickyPro".into();
        human.slot_id = -1;
        human.is_bot_sim = false;
        let human_h = Arc::new(Mutex::new(human));
        mgr.accounts.insert(777, Arc::clone(&human_h));

        let mut rm = target_rm.lock();
        let slot = rm.add_player(&human_h, -1);
        assert!(slot >= 0);
        if rm.state >= ROOM_STATE_COUNTDOWN {
            rm.state = ROOM_STATE_READY;
            rm.fr_kills = 0;
            rm.ct_kills = 0;
            rm.fr_rounds = 0;
            rm.ct_rounds = 0;
            rm.start_tick = 0;
            for sl in &mut rm.slots {
                if sl.player_id > 0 && sl.player_id != 777 {
                    sl.state = SLOT_STATE_READY;
                }
            }
        }
        rm.set_new_leader(slot, SLOT_STATE_EMPTY, -1, false);
        rm.leader_name = "VickyPro".into();

        let (ally_sim, enemy_sim) =
            sim_bot_ready_counts_locked(&rm, rm.slots[slot as usize].team);
        assert!(ally_sim > 0 && enemy_sim > 0);
        rm.slots[slot as usize].state = SLOT_STATE_READY;
        start_battle_locked(Some(&mgr), &mut rm, false);
        assert_eq!(rm.slots[slot as usize].state, SLOT_STATE_LOAD);
        drop(rm);
        sim.stop();
    }

    #[test]
    fn bot_sim_fills_16_slot_human_room_to_max() {
        let mgr = GameManager::new(
            Arc::new(Config::default()),
            None,
            None,
            None,
            None,
            None,
            Vec::new(),
        );
        let ch0 = Arc::new(Channel::new(1, 0, 1, 20));
        mgr.add_channel_for_test(Arc::clone(&ch0));
        let sim = BotSim::start_new(Arc::clone(&mgr), 200).expect("BotSim expected");

        let mut human = Account::new(Utc::now());
        human.player_id = 999;
        human.nickname = "NeonTester".into();
        human.slot_id = -1;
        let human_h = Arc::new(Mutex::new(human));
        mgr.accounts.insert(999, Arc::clone(&human_h));

        let svc: Arc<dyn RoomServices> = Arc::clone(&mgr) as Arc<dyn RoomServices>;
        let rm_arc = Room::new_shared(
            0,
            Arc::clone(&ch0),
            svc,
            Some(Arc::downgrade(&mgr)),
            Some(Arc::clone(&mgr.maps)),
        );
        {
            let mut rm = rm_arc.lock();
            rm.name = "Full 16/16 Test".into();
            rm.map_id = 4;
            rm.stage = 0;
            rm.room_type = ROOM_COND_DEATH_MATCH;
            rm.balance_type = 1;
            rm.set_slot_count(16, true, false);
            rm.count_max_slots = 16;
            let h_slot = rm.add_player(&human_h, TEAM_FR);
            rm.leader = h_slot;
        }
        Channel::add_room_locked(&mut ch0.inner.lock(), 0, Arc::clone(&rm_arc));

        for _ in 0..6 {
            sim.step();
        }
        let rm = rm_arc.lock();
        let mut fr_cnt = 0;
        let mut ct_cnt = 0;
        for sl in &rm.slots[..16] {
            if sl.player_id > 0 {
                if sl.team == TEAM_FR {
                    fr_cnt += 1;
                } else {
                    ct_cnt += 1;
                }
            }
        }
        assert_eq!(rm.get_count_players(), 16);
        assert_eq!(fr_cnt, 8);
        assert_eq!(ct_cnt, 8);
        sim.stop();
    }

    #[test]
    fn bot_difficulty_defaults_level_9_to_10() {
        let ch = Arc::new(Channel::new(1, 0, 1, 20));
        let svc = CapSvc::new();
        let rm = Room::new(1, Arc::clone(&ch), svc, None, None);
        assert_eq!(rm.ai_level, 9);
        assert!((sim_bot_skill_for_level(9) - 0.9).abs() < f64::EPSILON);
        assert!((sim_bot_skill_for_level(10) - 1.0).abs() < f64::EPSILON);
        assert!((sim_bot_skill_for_level(0) - 0.95).abs() < f64::EPSILON);

        let mgr = GameManager::new(
            Arc::new(Config::default()),
            None,
            None,
            None,
            None,
            None,
            Vec::new(),
        );
        for i in 0..3 {
            mgr.add_channel_for_test(Arc::new(Channel::new(1, i, 1, 20)));
        }
        let sim = BotSim::start_new(Arc::clone(&mgr), 240).expect("BotSim expected");
        let mut checked = 0;
        for c in mgr.channels_for_server(1) {
            for r_arc in c.rooms_snapshot() {
                let r = r_arc.lock();
                assert!((9..=10).contains(&r.ai_level));
                checked += 1;
            }
        }
        assert!(checked > 0);
        sim.stop();
    }

    #[tokio::test]
    async fn remote_match_client_syncs_and_enforces_secret() {
        let secret = "test-secret-xyz";
        let srv = MatchServer::new(MatchSrvConfig {
            ticket_secret_raw: secret.to_string(),
            data: Some(MatchData::default()),
            ..Default::default()
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = srv
            .router()
            .into_make_service_with_connect_info::<std::net::SocketAddr>();
        let jh = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let base_url = format!("http://{addr}");

        let http = reqwest::Client::new();
        let resp = http
            .post(format!("{base_url}/internal/round"))
            .header("X-PB-Node", "wrong-secret")
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::FORBIDDEN);

        let client = RemoteMatchClient::new(&base_url, secret);
        client.respawn_sync_direct(RespawnSyncIn {
            unique_room_id: 0x1234,
            room_seed: 0x5678,
            start_tick: Utc::now().timestamp_millis(),
            sync_type: 0,
            round: 1,
            slot: 0,
            respawn_count: 1,
            account_id: Some(10),
            leader_slot: Some(0),
            weapons: Some(WeaponsLoadout {
                primary: 103001,
                ..Default::default()
            }),
            ..Default::default()
        });
        client.round_sync_direct(0x1234, 0x5678, 2, true);
        client.set_leader_slot_direct(0x1234, 0x5678, 1);
        client.disconnect_slot_direct("1234-5678", 0);
        client.kick_slot_direct("1234-5678", 0);
        client.end_room_direct(0x1234, 0x5678);

        tokio::time::sleep(Duration::from_millis(150)).await;
        let health: serde_json::Value = http
            .get(format!("{base_url}/health"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(health.get("ok").and_then(|v| v.as_bool()), Some(true));
        jh.abort();
    }

    #[test]
    fn weapon_restriction_and_knuckle_stage() {
        assert!(id_allowed(103004, 0x1ff));
        assert!(!id_allowed(103004, 0));
        let enforced = enforce_room_weapons(
            [103004, 202022, 301012, 407001, 508002],
            &[],
            0x1ff,
            crate::room_model::KNUCKLE_STAGE,
        );
        assert_eq!(enforced, [0, 0, crate::room_model::BAREFIST_ID, 0, 508002]);
    }
}
