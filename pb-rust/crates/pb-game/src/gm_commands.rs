use crate::bug_reports::bugs_summary;
use crate::db_worker::AccountHandle;
use crate::game_server::{GameManager, GameSession};
use crate::item_handlers::{create_character_with_pool, create_item_model, debit_or_credit_money};
use crate::packets::{
    create_chara_ack, err_ack, inventory_get_info_ack, saillist_ack, title_info_ack,
};
use crate::player_commands::{resolve_room_nick, send_system_chat};
use crate::profile_handlers::{ensure_owned_title_awards_locked, lookup_title_def};
use crate::reports::{apply_mute_with_reason, reports_summary};
use crate::room_handlers::end_battle_forced;
use crate::room_model::{ROOM_STATE_LOADING, SLOT_STATE_EMPTY, SLOT_STATE_READY};
use crate::social_handlers::lobby_chat_ack;
use crate::vote::handoff_leader_locked;
use chrono::{Duration, Utc};
use parking_lot::{Mutex, RwLock};
use pb_auth::{point_cash_ack, season_challenge_info_ack};
use pb_proto_pb::packet::Writer;
use pb_shared::{
    add_money, as_int, as_str, get_account_db, get_item_category, query_maps, query_one_map,
    update1, Account, ItemsModel, SqlParam, ACCESS_GAME_MASTER, ITEM_CAT_COUPON,
    ITEM_EQUIP_DURABLE, ITEM_EQUIP_PERMANENT,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};

#[derive(Debug, Clone)]
struct GmSysCfg {
    udp_type: i32,
    debug: bool,
    test: bool,
    debug_ping: bool,
}

static GM_PERMS: LazyLock<RwLock<HashMap<i32, HashSet<String>>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

static GM_SYS_CFG: LazyLock<Mutex<GmSysCfg>> = LazyLock::new(|| {
    Mutex::new(GmSysCfg {
        udp_type: 3,
        debug: false,
        test: false,
        debug_ping: false,
    })
});

const GM_UDP_NAMES: &[&str] = &["NONE", "RELAY", "RELAY_P2P", "RELAY", "CLIENT"];

fn gm_play_time_val(minutes: i32) -> Option<i32> {
    match minutes {
        5 => Some(85),
        10 => Some(101),
        15 => Some(117),
        20 => Some(133),
        25 => Some(149),
        30 => Some(165),
        _ => None,
    }
}

fn gm_weapons_flag(val: &str) -> Option<(i32, &'static str)> {
    match val {
        "all" => Some((511, "All Weapons (AR, SMG, SR, SG, MG, SHD)")),
        "ar" => Some((31, "Weapon Assault Rifle (Only)")),
        "smg" => Some((47, "Weapon Sub Machine Gun (Only)")),
        "sr" => Some((79, "Weapon Sniper Rifle (Only)")),
        "sg" => Some((143, "Weapon Shot Gun (Only)")),
        "mg" => Some((271, "Weapon Machine Gun (Only)")),
        "rpg" => Some((511, "Weapon RPG-7 (Only) - Hot Glitch")),
        _ => None,
    }
}

fn gm_help_detail(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "help" => Some(&[
            ":help [page] - list the commands you may run (5 per page)",
            ":help <command> - syntax and examples of one command",
        ]),
        "endbattle" => Some(&[
            ":endbattle - ends the running battle of your room (you must be inside a started match)",
        ]),
        "host" => Some(&[
            ":host wpn <all|ar|smg|sr|sg|mg|rpg> - restrict the room weapons (room leader, in a room)",
            ":host time <minutes> - room play time (3, 5, 7, 10, 15, 20, 25, 30)",
            ":host compe <on|off> - competitive mode (room must have 3v3, 4v4 or 5v5 slots)",
            "e.g. :host wpn sr",
        ]),
        "sendmsg" => Some(&[
            ":sendmsg room <text> - message to everyone in your room",
            ":sendmsg channel <text> - message to the lobby of your channel",
            ":sendmsg player <text> - message to every online player",
            "e.g. :sendmsg player Server restart in 5 minutes",
        ]),
        "roominfo" => Some(&[
            ":roominfo time <n> - room time (before the match starts)",
            ":roominfo flags <n> - weapons flag (number)",
            ":roominfo killcam <0-255> - kill cam value",
        ]),
        "sys" => Some(&[
            ":sys udp <1-4> - UDP mode",
            ":sys debug <0|1> | :sys test <0|1> | :sys ping <0|1> - debug / test / ping modes",
            ":sys reload <pase|classic_mode> - reload battle pass / classic mode",
            ":sys title all - unlock every title for yourself",
        ]),
        "teamcash" => Some(&[
            ":teamcash <red|blue> <cash> - gives cash to every player of a team in your room",
            "e.g. :teamcash red 1000",
        ]),
        "title" => Some(&[":title - unlock every title for yourself"]),
        "reports" => Some(&[
            ":reports - latest player reports",
            ":reports <nick> - reports of / against one nick (\"quotes\" for spaces)",
        ]),
        "mute" => Some(&[
            ":mute <nick> <minutes> - silence a player in chat (1-43200); 0 lifts it",
            "e.g. :mute teste3 30",
        ]),
        "bugs" => Some(&[":bugs [n] - latest bug reports (n 1-20, default 5)"]),
        "refreshshop" => Some(&[":refreshshop - reload the shop catalog and resend it to you"]),
        "player" => Some(&[
            ":player gift <gold|cash|tags> <amount> <uid|nick> - give currency (e.g. :player gift gold 5000 teste3)",
            ":player gift item <goodsId> <uid|nick> - give an item",
            ":player kick <nick|uid> [seconds] - disconnect an online player (e.g. :player kick teste3)",
            ":player ban normal <days> <uid|nick> - ban for N days",
            ":player ban permanent <days> <uid|nick> - permanent ban (days is ignored, any number)",
            ":player title <nick|uid> - unlock every title of another player (online or offline; e.g. :player title teste3)",
            ":player xtx ci <goodsId|itemId> - give yourself an item; :player xtx cia <id> <uid|nick> - give one to another player",
        ]),
        _ => None,
    }
}

struct GmCmdMeta {
    name: &'static str,
    desc: &'static str,
    permission: &'static str,
    args: &'static str,
}

const GM_COMMANDS: &[GmCmdMeta] = &[
    GmCmdMeta {
        name: "endbattle",
        desc: "End work in progress battle",
        permission: "moderatorcommand",
        args: "",
    },
    GmCmdMeta {
        name: "help",
        desc: "Show available commands",
        permission: "helpcommand",
        args: "%page% (optional)",
    },
    GmCmdMeta {
        name: "host",
        desc: "Change room options (AI Only)",
        permission: "hostcommand",
        args: "%options% %value%",
    },
    GmCmdMeta {
        name: "sendmsg",
        desc: "Send messages",
        permission: "moderatorcommand",
        args: "%options% %text%",
    },
    GmCmdMeta {
        name: "roominfo",
        desc: "Change room options",
        permission: "moderatorcommand",
        args: "%options% %value%",
    },
    GmCmdMeta {
        name: "sys",
        desc: "change server settings",
        permission: "developercommand",
        args: "%options% %value%",
    },
    GmCmdMeta {
        name: "teamcash",
        desc: "Send cash to a team",
        permission: "gamemastercommand",
        args: "%team% %cash% (Team = red/blue)",
    },
    GmCmdMeta {
        name: "title",
        desc: "Unlock all title",
        permission: "gamemastercommand",
        args: "",
    },
    GmCmdMeta {
        name: "reports",
        desc: "List player reports (of or against a nick)",
        permission: "moderatorcommand",
        args: "%nick% (optional, \"quotes\" for spaces)",
    },
    GmCmdMeta {
        name: "mute",
        desc: "Mute a player in chat (0 minutes = lift)",
        permission: "moderatorcommand",
        args: "%nick% %minutes%",
    },
    GmCmdMeta {
        name: "bugs",
        desc: "List the latest bug reports",
        permission: "moderatorcommand",
        args: "%n% (optional, default 5)",
    },
    GmCmdMeta {
        name: "refreshshop",
        desc: "Reload the shop catalog",
        permission: "gamemastercommand",
        args: "",
    },
    GmCmdMeta {
        name: "player",
        desc: "modify value of player",
        permission: "gamemastercommand",
        args: "%options1% %options2% %value% %uid%",
    },
];

pub async fn load_permissions(mgr: &GameManager) {
    let Some(pool) = mgr.db_pool() else {
        return;
    };
    let Ok(p_rows) = query_maps(
        pool,
        "SELECT key, name FROM system_permissions ORDER BY key ASC",
        &[],
    )
    .await
    else {
        return;
    };
    let mut names = HashMap::with_capacity(p_rows.len());
    for x in p_rows {
        names.insert(as_int(x.get("key")), as_str(x.get("name")));
    }
    let mut next: HashMap<i32, HashSet<String>> = HashMap::new();
    if let Ok(l_rows) = query_maps(
        pool,
        "SELECT key FROM system_access_levels ORDER BY key ASC",
        &[],
    )
    .await
    {
        for x in l_rows {
            next.entry(as_int(x.get("key"))).or_default();
        }
    }
    if let Ok(r_rows) = query_maps(
        pool,
        "SELECT level_key, permission_key FROM system_access_rights ORDER BY level_key ASC, permission_key ASC",
        &[],
    )
    .await
    {
        for x in r_rows {
            let lv = as_int(x.get("level_key"));
            if let Some(nm) = names.get(&as_int(x.get("permission_key"))) {
                if !nm.is_empty() {
                    next.entry(lv).or_default().insert(nm.clone());
                }
            }
        }
    }
    *GM_PERMS.write() = next;
}

pub fn gm_has_permission(p: &Account, perm: &str) -> bool {
    let guard = GM_PERMS.read();
    if !guard.is_empty() {
        if guard.get(&p.access).is_some_and(|set| set.contains(perm)) {
            return true;
        }
        if p.access == 0 && p.is_gm() {
            return perm != "developercommand";
        }
        return false;
    }
    if !p.is_gm() {
        return false;
    }
    if perm == "developercommand" {
        return p.auth_level() >= ACCESS_GAME_MASTER;
    }
    true
}

pub fn gm_tokenize(rest: &str) -> (Vec<String>, Vec<bool>) {
    let mut args = Vec::new();
    let mut quoted = Vec::new();
    let bytes = rest.as_bytes();
    let n = bytes.len();
    let mut i = 0usize;
    while i < n {
        while i < n && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i >= n {
            break;
        }
        if bytes[i] == b'"' {
            i += 1;
            let start = i;
            while i < n && bytes[i] != b'"' {
                i += 1;
            }
            args.push(rest[start..i].to_string());
            quoted.push(true);
            if i < n && bytes[i] == b'"' {
                i += 1;
            }
        } else {
            let start = i;
            while i < n && bytes[i] != b' ' && bytes[i] != b'\t' {
                i += 1;
            }
            args.push(rest[start..i].to_string());
            quoted.push(false);
        }
    }
    (args, quoted)
}

pub fn gm_title_case(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let (head, tail) = match s.split_once(' ') {
        Some((h, t)) => (h, Some(t)),
        None => (s, None),
    };
    let lower = head.to_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut upper_done = false;
    for ch in lower.chars() {
        if !upper_done && ch.is_alphabetic() {
            for u in ch.to_uppercase() {
                out.push(u);
            }
            upper_done = true;
        } else {
            out.push(ch);
        }
    }
    if let Some(t) = tail {
        out.push(' ');
        out.push_str(t);
    }
    out
}

fn gm_to_chat(mgr: &GameManager, a: &Account, text: &str) {
    let normalized = text.replace("\r\n", "\n");
    for raw_line in normalized.split('\n') {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let clipped: String = line.chars().take(240).collect();
        mgr.send_account_id(a.player_id, &lobby_chat_ack(0, "Server", 5, false, &clipped));
    }
}

async fn gm_to_all_chat(mgr: &GameManager, text: &str) {
    for sess in mgr.online_sessions() {
        if let Some(acc_arc) = sess.account() {
            let p = acc_arc.lock();
            gm_to_chat(mgr, &p, text);
        }
    }
}

async fn gm_lookup_account(
    mgr: &GameManager,
    uid: Option<i64>,
    nick: &str,
) -> Option<AccountHandle> {
    if let Some(id) = uid {
        if let Some(acc) = mgr.get_account(id) {
            if !acc.lock().is_bot_sim {
                return Some(acc);
            }
        }
        if let Some(pool) = mgr.db_pool() {
            if let Ok(Some(a)) =
                get_account_db(pool, "player_id", SqlParam::I64(id), 31, false, Utc::now()).await
            {
                return Some(Arc::new(Mutex::new(a)));
            }
        }
        return None;
    }
    mgr.find_real_account_by_nick(nick).await
}

async fn gm_unlock_all_titles(mgr: &GameManager, target_arc: &AccountHandle) -> i32 {
    let now = mgr.cfg.now();
    let (mut t, n) = {
        let mut t = target_arc.lock().clone();
        let mut n = 0;
        for id in 1..=44 {
            if let Some(def) = lookup_title_def(id) {
                if (t.title.flags & (1u64 << (id as u32))) == 0 {
                    n += 1;
                    t.title.flags |= 1u64 << (id as u32);
                    if def.slot > t.title.slots {
                        t.title.slots = def.slot;
                    }
                }
            }
        }
        (t, n)
    };
    let granted = ensure_owned_title_awards_locked(mgr, &mut t, &now).await;
    {
        let mut guard = target_arc.lock();
        guard.title = t.title.clone();
        guard.inventory = t.inventory.clone();
    }
    let inv_pkt = if granted.is_empty() {
        Vec::new()
    } else {
        inventory_get_info_ack(0, &t, &granted)
    };
    let title_pkt = title_info_ack(&t);
    let slots = t.title.slots;
    let flags = t.title.flags;
    let target_snap = t;

    if !inv_pkt.is_empty() {
        mgr.send_account_id(target_snap.player_id, &inv_pkt);
    }
    if n > 0 {
        if let Some(pool) = mgr.db_pool() {
            update1(
                pool,
                "player_titles",
                "slots",
                slots,
                "owner_id",
                target_snap.player_id,
            )
            .await;
            update1(
                pool,
                "player_titles",
                "flags",
                SqlParam::I64(flags as i64),
                "owner_id",
                target_snap.player_id,
            )
            .await;
        }
        mgr.send_account_id(target_snap.player_id, &title_pkt);
    }
    n
}

fn gm_reward_popup_ack(target: &Account, item: &ItemsModel) -> Vec<u8> {
    let mut w = Writer::new(16);
    w.write_h(2430)
        .write_h(0)
        .write_h(target.inventory.items.len() as u16)
        .write_c(1)
        .write_d(item.id as u32);
    w.into_bytes()
}

async fn gm_grant_with_popup(
    mgr: &GameManager,
    target_arc: &AccountHandle,
    mut item: ItemsModel,
) {
    let now = mgr.cfg.now();
    let pool = mgr.db_pool();
    let mut target = target_arc.lock().clone();
    let popup = gm_reward_popup_ack(&target, &item);
    let mut pkt = Vec::new();
    if item.id / 100_000 == 6 && target.character.get_character(item.id).is_none() {
        if let Some(ch) =
            create_character_with_pool(pool, &now, &mut target, &item, &item.name).await
        {
            pkt = create_chara_ack(0, 3, Some(&ch), Some(&target));
        }
    } else if create_item_model(pool, Some(&mgr.shop), &now, &mut item, &mut target).await {
        pkt = inventory_get_info_ack(0, &target, &[item]);
    }
    {
        let mut guard = target_arc.lock();
        guard.inventory = target.inventory.clone();
        guard.character = target.character.clone();
    }
    let target_snap = target;
    mgr.send_account_id(target_snap.player_id, &popup);
    if !pkt.is_empty() {
        mgr.send_account_id(target_snap.player_id, &pkt);
    }
}

fn gm_resolve_item(mgr: &GameManager, val: i32) -> Option<ItemsModel> {
    if let Some(g) = mgr.shop.get_good(val) {
        return Some(g.item.clone());
    }
    if let Some(g) = mgr.shop.get_good_by_item_id(val) {
        return Some(g.item.clone());
    }
    if val < 100_000 {
        return None;
    }
    let eq = if get_item_category(val) == ITEM_CAT_COUPON {
        ITEM_EQUIP_DURABLE
    } else {
        ITEM_EQUIP_PERMANENT
    };
    Some(ItemsModel::new(val, "Command Item", eq, 1))
}

async fn gm_save_ban(mgr: &GameManager, t: &Account, days: i32) -> Option<i64> {
    let pool = mgr.db_pool()?;
    let client = pool.get().await.ok()?;
    let now = Utc::now().naive_utc();
    let exp = now + Duration::days(i64::from(days));
    let pid_str = t.player_id.to_string();
    let row = client
        .query_one(
            "INSERT INTO base_ban_history(owner_id, player_id, type, value, reason, start_date, expire_date)
             VALUES($1, $1, 'ACCOUNT', $2, 'GM Command', $3, $4) RETURNING object_id",
            &[&t.player_id, &pid_str, &now, &exp],
        )
        .await
        .ok()?;
    Some(row.get(0))
}

async fn gm_execute_player(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    caller_arc: &AccountHandle,
    a_in: &[String],
    quoted_in: &[bool],
) -> String {
    let q_at = |i: usize, q: &[bool]| -> bool { i < q.len() && q[i] };
    let (caller_pid, caller_nick, caller_access) = {
        let p = caller_arc.lock();
        (p.player_id, p.nickname.clone(), p.access)
    };

    if a_in.first().is_some_and(|s| s.eq_ignore_ascii_case("title")) {
        if a_in.len() < 2 || a_in[1].is_empty() {
            return "Usage: player title <nick|uid> (\"quotes\" for a nick with spaces or digits)".to_string();
        }
        let uid_ptr = if !q_at(1, quoted_in) {
            a_in[1].trim().parse::<i64>().ok()
        } else {
            None
        };
        let label = match uid_ptr {
            Some(u) => format!("UID: {u}"),
            None => format!("Nickname: {}", a_in[1]),
        };
        let Some(t_arc) = gm_lookup_account(mgr, uid_ptr, &a_in[1]).await else {
            return format!("Player with {label} doesn't Exist!");
        };
        let (t_pid, t_nick, t_access) = {
            let t = t_arc.lock();
            (t.player_id, t.nickname.clone(), t.access)
        };
        if t_pid != caller_pid && t_access > caller_access {
            return "Title failed! (Can't Change Higher Access Level Than Yours)".to_string();
        }
        let n = gm_unlock_all_titles(mgr, &t_arc).await;
        let online = mgr.is_real_online(t_pid);
        if n > 0 && online {
            let t = t_arc.lock();
            gm_to_chat(
                mgr,
                &t,
                &format!("Todos os títulos foram liberados por {caller_nick}."),
            );
        }
        let suffix = if !online {
            " (offline, applies at next login)"
        } else {
            ""
        };
        return format!("Title All Titles Opened To UID: {t_pid} ({t_nick}) - {n} new{suffix}");
    }

    if a_in.is_empty() {
        return "Usage: player gift <gold|cash|tags|item> <value|goodsId> <uid|nick> | player kick <nick|uid> [seconds] | player ban <normal|permanent> <days> <uid|nick> | player title <nick|uid>".to_string();
    }

    let mut a = a_in.to_vec();
    let mut quoted = quoted_in.to_vec();
    let o1 = a[0].to_lowercase();
    let mut o2 = a.get(1).map(|s| s.to_lowercase()).unwrap_or_default();

    if o1 == "xtx" {
        match o2.as_str() {
            "ci" => {
                if a.len() < 3 {
                    return "Usage: player xtx ci <GoodsId|ItemId>".to_string();
                }
                let Ok(v) = a[2].trim().parse::<i32>() else {
                    return format!("Invalid value: {}", a[2]);
                };
                let Some(it) = gm_resolve_item(mgr, v) else {
                    return format!(
                        "Goods/Item not found. '{v}' is neither a valid GoodsId nor ItemId."
                    );
                };
                let item_name = it.name.clone();
                gm_grant_with_popup(mgr, caller_arc, it).await;
                return format!("Xtx {item_name} to self ({caller_nick})");
            }
            "cia" => {
                if a.len() < 4 {
                    return "Usage: player xtx cia <GoodsId|ItemId> <UID|Nick>".to_string();
                }
                let Ok(v) = a[2].trim().parse::<i32>() else {
                    return format!("Invalid value: {}", a[2]);
                };
                let uid_ptr = if !q_at(3, &quoted) {
                    a[3].trim().parse::<i64>().ok()
                } else {
                    None
                };
                let label = match uid_ptr {
                    Some(u) => format!("UID: {u}"),
                    None => format!("Nickname: {}", a[3]),
                };
                let Some(t_arc) = gm_lookup_account(mgr, uid_ptr, &a[3]).await else {
                    return format!("Player with {label} doesn't Exist!");
                };
                let (t_pid, t_nick) = {
                    let t = t_arc.lock();
                    (t.player_id, t.nickname.clone())
                };
                if t_pid == caller_pid {
                    return "Use 'ci' to give items to yourself.".to_string();
                }
                let Some(it) = gm_resolve_item(mgr, v) else {
                    return format!(
                        "Goods/Item not found. '{v}' is neither a valid GoodsId nor ItemId."
                    );
                };
                let item_name = it.name.clone();
                gm_grant_with_popup(mgr, &t_arc, it).await;
                return format!("Xtx {item_name} To UID: {t_pid} ({t_nick})");
            }
            _ => return format!("Command Xtx {o2} was not founded!"),
        }
    }

    if o1 == "kick" && (q_at(1, &quoted) || (o2 != "uid" && o2 != "nick")) {
        if a.len() < 2 || a[1].is_empty() {
            return "Usage: player kick <nick|uid> [seconds]".to_string();
        }
        let sec_str = if a.len() > 2 {
            a[2].clone()
        } else {
            "0".to_string()
        };
        let by = if !q_at(1, &quoted) && a[1].trim().parse::<i64>().is_ok() {
            "uid"
        } else {
            "nick"
        };
        let target_arg = a[1].clone();
        let target_q = q_at(1, &quoted);
        a = vec![
            "kick".to_string(),
            by.to_string(),
            sec_str,
            target_arg,
        ];
        quoted = vec![false, false, false, target_q];
        o2 = by.to_string();
    }

    let _ = sess;
    const USAGE: &str = "Usage: player gift <gold|cash|tags|item> <value|goodsId> <uid|nick> | player kick <nick|uid> <uid|nick> <seconds> | player ban <normal|permanent> <days> <uid|nick>";
    if a.len() < 4 {
        return USAGE.to_string();
    }
    let Ok(val) = a[2].trim().parse::<i32>() else {
        return USAGE.to_string();
    };
    let uid_ptr = if !q_at(3, &quoted) {
        a[3].trim().parse::<i64>().ok()
    } else {
        None
    };
    let who = match uid_ptr {
        Some(u) => format!("UID: {u}"),
        None => format!("Nickname: {}", a[3]),
    };

    match o1.as_str() {
        "gift" => {
            let Some(t_arc) = gm_lookup_account(mgr, uid_ptr, &a[3]).await else {
                return format!("Player with {who} doesn't Exist!");
            };
            match o2.as_str() {
                "gold" | "cash" | "tags" => {
                    let pool = mgr.db_pool();
                    let mut t = t_arc.lock().clone();
                    let (dg, dc, dt) = match o2.as_str() {
                        "gold" => (val, 0, 0),
                        "cash" => (0, val, 0),
                        _ => (0, 0, val),
                    };
                    let ok_add = debit_or_credit_money(pool, &mut t, dg, dc, dt).await;
                    {
                        let mut guard = t_arc.lock();
                        guard.gold = t.gold;
                        guard.cash = t.cash;
                        guard.tags = t.tags;
                    }
                    let pkt = point_cash_ack(0, t.cash, t.gold, t.tags);
                    let t_pid = t.player_id;
                    let t_nick = t.nickname.clone();
                    if !ok_add {
                        return format!("{} Command wrong or not founded!", gm_title_case(&o1));
                    }
                    mgr.send_account_id(t_pid, &pkt);
                    return format!(
                        "{} {val} Amount Of {} To UID: {t_pid} ({t_nick})",
                        gm_title_case(&o1),
                        gm_title_case(&o2)
                    );
                }
                "item" => {
                    let Some(g) = mgr.shop.get_good(val) else {
                        return format!("Goods Id: {val} not founded!");
                    };
                    let it = g.item.clone();
                    let it_name = it.name.clone();
                    let (t_pid, t_nick) = {
                        let t = t_arc.lock();
                        (t.player_id, t.nickname.clone())
                    };
                    gm_grant_with_popup(mgr, &t_arc, it).await;
                    return format!("{} {it_name} To UID: {t_pid} ({t_nick})", gm_title_case(&o1));
                }
                _ => {}
            }
        }
        "kick" => {
            if o2 != "uid" && o2 != "nick" {
                return format!("{} Command was not founded!", gm_title_case(&o1));
            }
            let t_opt = if o2 == "uid" {
                uid_ptr.and_then(|id| mgr.get_account(id))
            } else {
                mgr.find_real_online_by_nick(&a[3])
            };
            let Some(t_arc) = t_opt else {
                return format!("Player with {who} doesn't Exist!");
            };
            let (t_pid, t_access) = {
                let t = t_arc.lock();
                (t.player_id, t.access)
            };
            if !mgr.is_real_online(t_pid) {
                return format!("Player with {who} doesn't Exist!");
            }
            if t_pid == caller_pid {
                return format!("Player by {who} failed! (Can't Kick Yourself)");
            }
            if t_access > caller_access {
                return format!(
                    "Player by {who} failed! (Can't Kick Higher Access Level Than Yours)"
                );
            }
            mgr.kick_player(t_pid);
            return format!("{} Player by {who} Executed in {val} Seconds!", gm_title_case(&o1));
        }
        "ban" => {
            if o2 != "normal" && o2 != "permanent" {
                return format!("Command {} was not founded!", gm_title_case(&o1));
            }
            let Some(t_arc) = gm_lookup_account(mgr, uid_ptr, &a[3]).await else {
                return format!("Player with {who} doesn't Exist!");
            };
            let (t_pid, t_nick, t_access, t_snap) = {
                let t = t_arc.lock();
                (t.player_id, t.nickname.clone(), t.access, t.clone())
            };
            if t_pid == caller_pid {
                return format!("Player by {who} failed! (Can't Ban Yourself)");
            }
            if t_access > caller_access {
                return format!(
                    "Player by {who} failed! (Can't Ban Higher Access Level Than Yours)"
                );
            }
            let days = if o2 == "normal" { val } else { 999 };
            let Some(oid) = gm_save_ban(mgr, &t_snap, days).await else {
                return format!("{} Command wrong or not founded!", gm_title_case(&o1));
            };
            if let Some(pool) = mgr.db_pool() {
                update1(pool, "accounts", "ban_object_id", oid, "player_id", t_pid).await;
            }
            if o2 == "normal" {
                gm_to_all_chat(
                    mgr,
                    &format!("Player '{t_nick}' has been banned for {days} Day(s)!"),
                )
                .await;
            } else {
                gm_to_all_chat(
                    mgr,
                    &format!("Player '{t_nick}' has been permanently Banned!"),
                )
                .await;
            }
            t_arc.lock().ban_object_id = oid;
            mgr.kick_player(t_pid);
            return format!("{} {who} Success for {days} Day(s)", gm_title_case(&o1));
        }
        _ => {}
    }

    format!("Command {} was not founded!", gm_title_case(&o1))
}

pub async fn try_gm_command(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    text: &str,
) -> bool {
    let t = text.trim();
    if !t.starts_with(':') {
        return false;
    }
    let Some(acc_arc) = sess.account() else {
        return false;
    };
    let rest_full = &t[1..];
    let (name_raw, raw_args) = match rest_full.find(|c: char| c == ' ' || c == '\t') {
        Some(idx) => (&rest_full[..idx], rest_full[idx + 1..].trim_start()),
        None => (rest_full, ""),
    };
    let name = name_raw.to_ascii_lowercase();
    let Some(meta) = GM_COMMANDS.iter().find(|c| c.name == name) else {
        return false;
    };

    let mut p_snap = acc_arc.lock().clone();
    if !gm_has_permission(&p_snap, meta.permission) {
        return false;
    }

    // Refresh live DB access_level when DB is present (fail-closed)
    if let Some(pool) = mgr.db_pool() {
        if let Ok(Some(row)) = query_one_map(
            pool,
            "SELECT access_level FROM accounts WHERE player_id=$1",
            &[&p_snap.player_id],
        )
        .await
        {
            let lv = as_int(row.get("access_level"));
            acc_arc.lock().access = lv;
            p_snap.access = lv;
        }
    }
    if !gm_has_permission(&p_snap, meta.permission) {
        return false;
    }

    let (args, quoted): (Vec<String>, Vec<bool>) = if name == "player" {
        gm_tokenize(raw_args)
    } else {
        let a: Vec<String> = raw_args.split_whitespace().map(str::to_string).collect();
        let q = vec![false; a.len()];
        (a, q)
    };

    let res = match name.as_str() {
        "endbattle" => {
            let Some(rm) = mgr.room_of(&p_snap) else {
                send_system_chat(mgr, sess, "A room is required to execute the command.").await;
                return true;
            };
            let (st, slot_st) = {
                let g = rm.lock();
                let ss = g.get_slot(p_snap.slot_id).map(|s| s.state).unwrap_or(0);
                (g.state, ss)
            };
            if st < ROOM_STATE_LOADING || slot_st < SLOT_STATE_READY {
                "Oops! the battle hasn't started.".to_string()
            } else {
                end_battle_forced(Some(&sess.mgr), &rm);
                "Battle ended.".to_string()
            }
        }
        "help" => {
            let mine: Vec<&GmCmdMeta> = GM_COMMANDS
                .iter()
                .filter(|c| gm_has_permission(&p_snap, c.permission))
                .collect();
            if let Some(arg0) = args.first() {
                if arg0.trim().parse::<i32>().is_err() {
                    let nm = arg0.to_lowercase();
                    let nm = nm.strip_prefix(':').unwrap_or(&nm);
                    if let Some(cmd) = mine.iter().find(|c| c.name == nm) {
                        gm_to_chat(mgr, &p_snap, &format!(":{} - {}", cmd.name, cmd.desc));
                        if let Some(det) = gm_help_detail(cmd.name) {
                            for l in det {
                                gm_to_chat(mgr, &p_snap, l);
                            }
                        } else {
                            gm_to_chat(mgr, &p_snap, &format!(":{} {}", cmd.name, cmd.args));
                        }
                        format!("Help of '{}' displayed", cmd.name)
                    } else {
                        format!("Command '{nm}' not found. Use :help to list the commands.")
                    }
                } else {
                    let page = arg0.trim().parse::<usize>().unwrap_or(1).max(1);
                    let pages = mine.len().div_ceil(5).max(1);
                    if page > pages {
                        format!("Please insert a valid page. Pages: {pages}")
                    } else {
                        let start = (page - 1) * 5;
                        let end = (start + 5).min(mine.len());
                        gm_to_chat(
                            mgr,
                            &p_snap,
                            &format!("Commands ({page}/{pages}) - \":help <command>\" shows syntax and examples:"),
                        );
                        for cmd in &mine[start..end] {
                            gm_to_chat(
                                mgr,
                                &p_snap,
                                &format!(":{} {} -> {}", cmd.name, cmd.args, cmd.desc),
                            );
                        }
                        if page == pages {
                            gm_to_chat(
                                mgr,
                                &p_snap,
                                "Comandos de jogador (todos): /ajuda /ping /bug /denunciar /w /r /votekick /votelider /sim /nao",
                            );
                        }
                        format!("Displayed commands page '{page}' of '{pages}'")
                    }
                }
            } else {
                let page = 1usize;
                let pages = mine.len().div_ceil(5).max(1);
                let end = 5.min(mine.len());
                gm_to_chat(
                    mgr,
                    &p_snap,
                    &format!("Commands ({page}/{pages}) - \":help <command>\" shows syntax and examples:"),
                );
                for cmd in &mine[..end] {
                    gm_to_chat(
                        mgr,
                        &p_snap,
                        &format!(":{} {} -> {}", cmd.name, cmd.args, cmd.desc),
                    );
                }
                if page == pages {
                    gm_to_chat(
                        mgr,
                        &p_snap,
                        "Comandos de jogador (todos): /ajuda /ping /bug /denunciar /w /r /votekick /votelider /sim /nao",
                    );
                }
                format!("Displayed commands page '{page}' of '{pages}'")
            }
        }
        "host" => {
            let Some(rm) = mgr.room_of(&p_snap) else {
                send_system_chat(mgr, sess, "A room is required to execute the command.").await;
                return true;
            };
            if args.is_empty() {
                "Usage: :host <wpn|time|compe> <value>".to_string()
            } else {
                let opt = args[0].to_lowercase();
                if args.len() == 1 {
                    let mut slot_idx = None;
                    if let Ok(n) = args[0].trim().parse::<i32>() {
                        if (0..18).contains(&n) {
                            slot_idx = Some(n);
                        }
                    } else if let Some(target) = resolve_room_nick(&rm, &args[0]).await {
                        slot_idx = Some(target.lock().slot_id);
                    }
                    if let Some(sidx) = slot_idx {
                        let mut g = rm.lock();
                        if g.state >= ROOM_STATE_LOADING {
                            handoff_leader_locked(Some(&sess.mgr), &mut g, sidx);
                        } else {
                            g.set_new_leader(sidx, SLOT_STATE_EMPTY, -1, false);
                            let players = g.get_all_players(-1, -1, &[]);
                            g.send_to_players(&err_ack(3616, sidx as u32), &players);
                            g.update_slots_info();
                        }
                        format!("Host changed to slot {sidx}.")
                    } else {
                        "This Command Is Only Valid For Host (Room Leader).".to_string()
                    }
                } else {
                    let is_leader = {
                        let g = rm.lock();
                        g.leader == p_snap.slot_id
                            && g.get_slot(g.leader)
                                .is_some_and(|s| s.player_id == p_snap.player_id)
                    };
                    if !is_leader {
                        "This Command Is Only Valid For Host (Room Leader).".to_string()
                    } else {
                        let val = args[1].to_lowercase();
                        match opt.as_str() {
                            "wpn" => {
                                let (flag, msg) = gm_weapons_flag(&val).unwrap_or((
                                    511,
                                    "Weapon Default (Value Not Founded)",
                                ));
                                let mut g = rm.lock();
                                g.weapons_flag = flag;
                                g.update_room_info();
                                msg.to_string()
                            }
                            "time" => match val.trim().parse::<i32>() {
                                Err(_) => format!("Command failed: FormatException: {val}"),
                                Ok(m) => {
                                    if let Some(kt) = gm_play_time_val(m) {
                                        let mut g = rm.lock();
                                        g.kill_time = kt;
                                        g.update_room_info();
                                        format!("{} {m} Minutes", gm_title_case(&opt))
                                    } else {
                                        format!("{} None! (Wrong Value)", gm_title_case(&opt))
                                    }
                                }
                            },
                            "compe" => match val.as_str() {
                                "on" => {
                                    let mut g = rm.lock();
                                    let n = g.get_slot_count();
                                    if n != 6 && n != 8 && n != 10 {
                                        "Please change the slots to (3v3) or (4v4) or (5v5)".to_string()
                                    } else {
                                        g.name = "Competitive!!!".to_string();
                                        g.competitive = true;
                                        g.update_room_info();
                                        format!("{}titive Enabled!", gm_title_case(&opt))
                                    }
                                }
                                "off" => {
                                    let mut g = rm.lock();
                                    g.name = "Feel the Headshots!!".to_string();
                                    g.competitive = false;
                                    g.update_room_info();
                                    format!("{}titive Disabled!", gm_title_case(&opt))
                                }
                                _ => format!(
                                    "Unable to use Competitive command! (Wrong Value: {val})"
                                ),
                            },
                            _ => format!("Command {} was not founded!", gm_title_case(&opt)),
                        }
                    }
                }
            }
        }
        "sendmsg" => {
            if args.len() < 2 {
                "Usage: :sendmsg <room|channel|player> <text>".to_string()
            } else {
                let opt = args[0].to_lowercase();
                let body = args[1..].join(" ");
                match opt.as_str() {
                    "room" => {
                        if let Some(rm) = mgr.room_of(&p_snap) {
                            let players = rm.lock().get_all_players(-1, -1, &[]);
                            let rid = rm.lock().room_id;
                            for acc in players {
                                let snap = acc.lock();
                                gm_to_chat(mgr, &snap, &body);
                            }
                            format!("Message sended to current Room Id: {}", rid + 1)
                        } else {
                            "A room is required to execute the command.".to_string()
                        }
                    }
                    "channel" => {
                        if let Some(ch) = mgr.get_channel(p_snap.server_id, p_snap.channel_id) {
                            for acc in ch.lobby_snapshot() {
                                let snap = acc.lock();
                                gm_to_chat(mgr, &snap, &body);
                            }
                            format!("Message sended to current Channel Id: {}", ch.id + 1)
                        } else {
                            "Please run the command in the lobby.".to_string()
                        }
                    }
                    "player" => {
                        gm_to_all_chat(mgr, &body).await;
                        let (online, _) = mgr.stats_snapshot();
                        format!("Message sended to {online} total of player(s)")
                    }
                    _ => format!("Command {} was not founded!", gm_title_case(&opt)),
                }
            }
        }
        "roominfo" => {
            let Some(rm) = mgr.room_of(&p_snap) else {
                send_system_chat(mgr, sess, "A room is required to execute the command.").await;
                return true;
            };
            if args.is_empty() {
                let g = rm.lock();
                format!(
                    "Room #{} '{}' | State={} Map={} Leader={} Players={}",
                    g.room_id + 1,
                    g.name,
                    g.state,
                    g.map_id,
                    g.leader,
                    g.get_count_players()
                )
            } else if args.len() < 2 {
                "Usage: :roominfo <time|flags|killcam> <value>".to_string()
            } else {
                let opt = args[0].to_lowercase();
                match args[1].trim().parse::<i32>() {
                    Err(_) => format!("Command failed: FormatException: {}", args[1]),
                    Ok(val) => match opt.as_str() {
                        "time" => {
                            let n = val * 6;
                            if n < 0 {
                                format!(
                                    "Oops! Map 'index' Isn't Supposed To Be: {}. Try an Higher Value.",
                                    args[1]
                                )
                            } else {
                                let mut g = rm.lock();
                                let slot_st =
                                    g.get_slot(p_snap.slot_id).map(|s| s.state).unwrap_or(0);
                                if g.state >= ROOM_STATE_LOADING || slot_st >= SLOT_STATE_READY {
                                    "Oops! You Can't Change The 'time' While The Room Has Started Game Match.".to_string()
                                } else {
                                    g.kill_time = n;
                                    g.update_room_info();
                                    let times = [3, 3, 3, 5, 7, 5, 10, 15, 20, 25, 30];
                                    let idx = (n >> 4) as usize;
                                    let mins = times.get(idx).copied().unwrap_or(5) % 60;
                                    format!("{} Changed To {mins} Minutes", gm_title_case(&opt))
                                }
                            }
                        }
                        "flags" => {
                            let mut g = rm.lock();
                            g.weapons_flag = val;
                            g.update_room_info();
                            format!("{} Changed To {val}", gm_title_case(&opt))
                        }
                        "killcam" => {
                            if !(0..=255).contains(&val) {
                                "Command failed: OverflowException".to_string()
                            } else {
                                let mut g = rm.lock();
                                g.kill_cam = val;
                                g.update_room_info();
                                format!("{} Changed To {val}", gm_title_case(&opt))
                            }
                        }
                        _ => format!("Command {} was not founded!", gm_title_case(&opt)),
                    },
                }
            }
        }
        "sys" => {
            if args.is_empty() {
                let (online, rooms) = mgr.stats_snapshot();
                format!("PB-Rust Server | Online={online} Salas={rooms}")
            } else if args.len() < 2 {
                "Usage: :sys <udp|debug|test|ping|reload|title> <value>".to_string()
            } else {
                let opt = args[0].to_lowercase();
                let val = args[1].to_lowercase();
                match opt.as_str() {
                    "udp" => match val.trim().parse::<i32>() {
                        Err(_) => format!("Command failed: FormatException: {val}"),
                        Ok(n) => {
                            let mut cfg = GM_SYS_CFG.lock();
                            let cur = cfg.udp_type;
                            if n != cur && (1..=4).contains(&n) {
                                cfg.udp_type = n;
                            }
                            if n == cur {
                                format!("UDP State Already Changed To: {cur}")
                            } else if !(1..=4).contains(&n) {
                                format!("Cannot Change UDP State To: {n}")
                            } else {
                                format!(
                                    "{} State Changed ({n} - {})",
                                    gm_title_case(&opt),
                                    GM_UDP_NAMES[n as usize]
                                )
                            }
                        }
                    },
                    "debug" | "test" | "ping" => match val.trim().parse::<i32>() {
                        Err(_) => format!("Command failed: FormatException: {val}"),
                        Ok(n) => {
                            let on = n == 1;
                            let mut cfg = GM_SYS_CFG.lock();
                            let prev = match opt.as_str() {
                                "debug" => {
                                    let p = cfg.debug;
                                    cfg.debug = on;
                                    p
                                }
                                "test" => {
                                    let p = cfg.test;
                                    cfg.test = on;
                                    p
                                }
                                _ => {
                                    let p = cfg.debug_ping;
                                    cfg.debug_ping = on;
                                    p
                                }
                            };
                            let label = gm_title_case(&opt);
                            if on == prev {
                                format!("{label} Mode Already Changed To: {on}")
                            } else {
                                let state = if on { "Enabled" } else { "Disabled" };
                                format!("{label} Mode '{state}'")
                            }
                        }
                    },
                    "reload" => {
                        if val == "pase" {
                            if let Some(pool) = mgr.db_pool() {
                                let now = mgr.cfg.now();
                                let _ = mgr.data.load_battle_pass(pool, &now).await;
                            }
                            let acc = acc_arc.lock().clone();
                            sess.send_packet(&season_challenge_info_ack(
                                Some(&mgr.data),
                                Some(&acc),
                            ));
                            "Refresh CHALLENGE_INFO_ACK!".to_string()
                        } else if val == "classic_mode" {
                            "Refresh Classic Mode Manager!".to_string()
                        } else {
                            format!(
                                "{} Opción de 'reload' no válida: {val}. Use 'pase' o 'classic_mode'.",
                                gm_title_case(&opt)
                            )
                        }
                    }
                    "title" => {
                        if val != "all" {
                            format!("{} Arguments was not valid!", gm_title_case(&opt))
                        } else {
                            gm_unlock_all_titles(mgr, &acc_arc).await;
                            format!("{} Successfully Opened!", gm_title_case(&opt))
                        }
                    }
                    _ => format!("Command {} was not founded!", gm_title_case(&opt)),
                }
            }
        }
        "teamcash" => {
            let Some(rm) = mgr.room_of(&p_snap) else {
                send_system_chat(mgr, sess, "Please execute the command in a room").await;
                return true;
            };
            if args.len() != 2 {
                "Please use correct command usage, :teamcash %team% %cash%".to_string()
            } else if let Ok(v) = args[1].trim().parse::<i32>() {
                let team_str = args[0].to_lowercase();
                if team_str != "red" && team_str != "blue" {
                    "Please use correct team, 'red' or 'blue'".to_string()
                } else {
                    let t_idx = usize::from(team_str == "blue");
                    let pids: Vec<i64> = {
                        let g = rm.lock();
                        (0..18)
                            .filter(|i| i % 2 == t_idx && g.slots[*i].player_id > 0)
                            .map(|i| g.slots[i].player_id)
                            .collect()
                    };
                    let pool = mgr.db_pool();
                    for pid in pids {
                        if let Some(x_arc) = mgr.get_account(pid) {
                            let mut x = x_arc.lock().clone();
                            if x.is_bot_sim {
                                continue;
                            }
                            let ok = if let Some(pl) = pool {
                                add_money(pl, &mut x, 0, v, 0).await
                            } else {
                                x.cash += v;
                                true
                            };
                            if ok {
                                x_arc.lock().cash = x.cash;
                                let pt = point_cash_ack(0, x.cash, x.gold, x.tags);
                                mgr.send_account_id(pid, &pt);
                            }
                        }
                    }
                    format!("'{v}' cash sended to team {team_str}")
                }
            } else {
                "Please use correct number as value".to_string()
            }
        }
        "title" => {
            gm_unlock_all_titles(mgr, &acc_arc).await;
            "All title Successfully Opened!".to_string()
        }
        "reports" => {
            let (toks, _) = gm_tokenize(&args.join(" "));
            let nick = toks.first().map(String::as_str).unwrap_or("");
            for l in reports_summary(mgr, nick, 10).await {
                gm_to_chat(mgr, &p_snap, &l);
            }
            if !nick.is_empty() {
                format!("Reports of '{nick}' displayed")
            } else {
                "Latest reports displayed".to_string()
            }
        }
        "mute" => {
            let (tk, _) = gm_tokenize(&args.join(" "));
            if tk.len() < 2 {
                "Please use correct command usage, :mute %nick% %minutes% (0 to 43200)".to_string()
            } else if let Ok(mins) = tk[tk.len() - 1].trim().parse::<i32>() {
                if !(0..=43200).contains(&mins) {
                    "Please use correct command usage, :mute %nick% %minutes% (0 to 43200)"
                        .to_string()
                } else {
                    let nick = tk[..tk.len() - 1].join(" ");
                    if let Some(t_arc) = gm_lookup_account(mgr, None, &nick).await {
                        let t_snap = t_arc.lock().clone();
                        if t_snap.player_id == p_snap.player_id {
                            "Can't mute yourself".to_string()
                        } else if t_snap.access > p_snap.access {
                            "Can't mute Higher Access Level Than Yours".to_string()
                        } else {
                            apply_mute_with_reason(
                                mgr,
                                &t_snap,
                                mins,
                                &format!("GM :mute by {}", p_snap.nickname),
                                mgr.cfg.now().timestamp_millis(),
                            )
                            .await;
                            if mins == 0 {
                                gm_to_chat(mgr, &t_snap, "Você pode falar no chat novamente.");
                                format!("Player '{}' has been un-muted", t_snap.nickname)
                            } else {
                                gm_to_chat(
                                    mgr,
                                    &t_snap,
                                    &format!(
                                        "Você foi silenciado por {mins} minutos por um moderador."
                                    ),
                                );
                                gm_to_all_chat(
                                    mgr,
                                    &format!(
                                        "Player '{}' has been muted for {mins} Minutes!",
                                        t_snap.nickname
                                    ),
                                )
                                .await;
                                format!("Player '{}' muted for {mins} Minutes", t_snap.nickname)
                            }
                        }
                    } else {
                        format!("Player with Nickname: {nick} doesn't Exist!")
                    }
                }
            } else {
                "Please use correct command usage, :mute %nick% %minutes% (0 to 43200)".to_string()
            }
        }
        "bugs" => {
            let n = args
                .first()
                .and_then(|s| s.trim().parse::<i64>().ok())
                .unwrap_or(5)
                .clamp(1, 20);
            for l in bugs_summary(mgr, n).await {
                gm_to_chat(mgr, &p_snap, &l);
            }
            format!("Latest {n} bug reports displayed")
        }
        "refreshshop" => {
            if let Some(pool) = mgr.db_pool() {
                let now = mgr.cfg.now();
                mgr.shop
                    .load_shop_with_data_dir(pool, Some(&mgr.cfg.data_dir), &now)
                    .await;
            }
            let pkts = mgr.shop.full_catalog(&p_snap, true);
            for b in pkts {
                sess.send_packet(&b);
            }
            sess.send_packet(&saillist_ack(true, &mgr.cfg.now()));
            "Success Refresh shop".to_string()
        }
        "player" => gm_execute_player(mgr, sess, &acc_arc, &args, &quoted).await,
        _ => return false,
    };

    if !res.is_empty() {
        send_system_chat(mgr, sess, &res).await;
    }
    true
}
