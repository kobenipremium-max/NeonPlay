use crate::bug_reports::save_bug_report;
use crate::db_worker::AccountHandle;
use crate::game_server::{GameManager, GameSession};
use crate::reports::submit_report;
use crate::room_model::Room;
use crate::social_handlers::{lobby_chat_ack, room_chat_ack, send_whisper_packet};
use crate::vote::{
    cast_kick_vote, cast_leader_vote, ping_of_locked, start_kick_vote, start_leader_vote, VoteKind,
};
use parking_lot::Mutex;
use pb_proto_pb::packet::Writer;
use std::sync::Arc;

pub fn write_u16z(w: &mut Writer, s: &str) {
    for unit in s.encode_utf16() {
        w.write_h(unit);
    }
    w.write_h(0);
}

/// Writes UTF-16LE into at most `count - 2` bytes, zero-padded to `count` bytes.
pub fn write_u16_fixed(w: &mut Writer, text: &str, count: usize) {
    let mut out = vec![0u8; count];
    let limit = count.saturating_sub(2);
    for (i, unit) in text.encode_utf16().enumerate() {
        let off = i * 2;
        if off + 1 >= limit {
            break;
        }
        let le = unit.to_le_bytes();
        out[off] = le[0];
        out[off + 1] = le[1];
    }
    w.write_b(&out);
}

pub fn write_utf16_raw(w: &mut Writer, s: &str) {
    for unit in s.encode_utf16() {
        w.write_h(unit);
    }
}

pub async fn resolve_room_nick(rm: &Arc<Mutex<Room>>, query: &str) -> Option<AccountHandle> {
    let q = query.trim();
    if q.is_empty() {
        return None;
    }
    let players = rm.lock().get_all_players(-1, -1, &[]);
    for acc_arc in players {
        let matches = acc_arc.lock().nickname.eq_ignore_ascii_case(q);
        if matches {
            return Some(acc_arc);
        }
    }
    None
}

pub async fn send_system_chat(mgr: &GameManager, sess: &Arc<GameSession>, msg: &str) {
    if msg.is_empty() {
        return;
    }
    let Some(acc_arc) = sess.account() else {
        return;
    };
    let (rm_opt, slot_id) = {
        let p = acc_arc.lock();
        (mgr.room_of(&p), p.slot_id)
    };
    if rm_opt.is_some() {
        sess.send_packet(&room_chat_ack(5, slot_id, true, msg));
    } else {
        sess.send_packet(&lobby_chat_ack(0, "Sistema", 5, true, msg));
    }
}

pub async fn try_player_command(
    mgr: &GameManager,
    sess: &Arc<GameSession>,
    text: &str,
    _chat_type: i32,
) -> bool {
    if !text.starts_with('/') {
        return false;
    }
    let Some(acc_arc) = sess.account() else {
        return false;
    };
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.is_empty() {
        return false;
    }
    let cmd = parts[0].to_ascii_lowercase();
    let args = &parts[1..];

    match cmd.as_str() {
        "/ajuda" | "/help" => {
            send_system_chat(
                mgr,
                sess,
                "Comandos: /w <nick> <msg>, /r <msg>, /ping, /bug <desc>, /denunciar <nick> <motivo>, /votekick <nick>, /votelider <nick>, /sim, /nao",
            )
            .await;
            true
        }

        "/bug" => {
            if args.is_empty() {
                send_system_chat(mgr, sess, "Uso: /bug <descricao do problema>").await;
                return true;
            }
            let p_snap = acc_arc.lock().clone();
            let (_, msg) = save_bug_report(mgr, &p_snap, "chat", &args.join(" ")).await;
            if !msg.is_empty() {
                send_system_chat(mgr, sess, &msg).await;
            }
            true
        }

        "/ping" => {
            let (rm_opt, slot_id) = {
                let p = acc_arc.lock();
                (mgr.room_of(&p), p.slot_id)
            };
            let Some(rm) = rm_opt else {
                send_system_chat(mgr, sess, "Disponivel apenas dentro de uma sala.").await;
                return true;
            };
            let ms = {
                let g = rm.lock();
                ping_of_locked(&g, slot_id)
            };
            if ms <= 0 {
                send_system_chat(mgr, sess, "Ping atual: -- ms").await;
            } else {
                send_system_chat(mgr, sess, &format!("Seu ping na sala: {ms} ms")).await;
            }
            true
        }

        "/w" | "/whisper" => {
            if args.len() < 2 {
                send_system_chat(mgr, sess, "Uso: /w <nick> <mensagem>").await;
                return true;
            }
            let my_pid = acc_arc.lock().player_id;
            let Some(target_arc) = mgr.find_player_by_nick(args[0]) else {
                send_system_chat(mgr, sess, "Jogador nao encontrado ou offline.").await;
                return true;
            };
            let target_pid = target_arc.lock().player_id;
            if target_pid == my_pid {
                send_system_chat(mgr, sess, "Jogador nao encontrado ou offline.").await;
                return true;
            }
            let msg = mgr.chat_filter.filter_text(&args[1..].join(" "));
            send_whisper_packet(mgr, sess, &target_arc, &msg).await;
            true
        }

        "/r" | "/reply" => {
            if args.is_empty() {
                send_system_chat(mgr, sess, "Uso: /r <mensagem>").await;
                return true;
            }
            let last_from = sess.last_whisper_from();
            if last_from.is_empty() {
                send_system_chat(mgr, sess, "Ninguem enviou sussurro recentemente.").await;
                return true;
            }
            let Some(target_arc) = mgr.find_player_by_nick(&last_from) else {
                send_system_chat(mgr, sess, "Jogador offline.").await;
                return true;
            };
            let msg = mgr.chat_filter.filter_text(&args.join(" "));
            send_whisper_packet(mgr, sess, &target_arc, &msg).await;
            true
        }

        "/denunciar" | "/report" => {
            if args.len() < 2 {
                send_system_chat(mgr, sess, "Uso: /denunciar <nick> <motivo>").await;
                return true;
            }
            let Some(target_arc) = mgr.find_player_by_nick(args[0]) else {
                send_system_chat(mgr, sess, "Jogador nao encontrado.").await;
                return true;
            };
            let res = submit_report(mgr, &acc_arc, &target_arc, &args[1..].join(" ")).await;
            send_system_chat(mgr, sess, &res.msg).await;
            true
        }

        "/votekick" => {
            let rm_opt = {
                let p = acc_arc.lock();
                mgr.room_of(&p)
            };
            let Some(rm) = rm_opt else {
                send_system_chat(mgr, sess, "Voce precisa estar em uma sala.").await;
                return true;
            };
            if args.is_empty() {
                send_system_chat(mgr, sess, "Uso: /votekick <nick>").await;
                return true;
            }
            let Some(target_arc) = resolve_room_nick(&rm, args[0]).await else {
                send_system_chat(mgr, sess, "Jogador nao esta na sala.").await;
                return true;
            };
            let target_slot = target_arc.lock().slot_id;
            let err_code = start_kick_vote(Some(&sess.mgr), &acc_arc, target_slot, 1, || {});
            if err_code != 0 {
                send_system_chat(mgr, sess, "Nao foi possivel iniciar votekick agora.").await;
            }
            true
        }

        "/votelider" | "/voteldr" => {
            let rm_opt = {
                let p = acc_arc.lock();
                mgr.room_of(&p)
            };
            let Some(rm) = rm_opt else {
                send_system_chat(mgr, sess, "Voce precisa estar em uma sala.").await;
                return true;
            };
            if args.is_empty() {
                send_system_chat(mgr, sess, "Uso: /votelider <nick>").await;
                return true;
            }
            let Some(target_arc) = resolve_room_nick(&rm, args[0]).await else {
                send_system_chat(mgr, sess, "Jogador nao esta na sala.").await;
                return true;
            };
            let target_slot = target_arc.lock().slot_id;
            let err_code = start_leader_vote(Some(&sess.mgr), &acc_arc, target_slot, || {});
            if err_code != 0 {
                send_system_chat(mgr, sess, "Nao foi possivel iniciar votacao de lider agora.")
                    .await;
            }
            true
        }

        "/sim" | "/yes" | "/nao" | "/no" => {
            let yes = cmd == "/sim" || cmd == "/yes";
            let rm_opt = {
                let p = acc_arc.lock();
                mgr.room_of(&p)
            };
            let Some(rm) = rm_opt else {
                return true;
            };
            let vote_kind = rm.lock().active_vote.as_ref().map(|v| v.kind);
            let Some(kind) = vote_kind else {
                send_system_chat(mgr, sess, "Nenhuma votacao ativa.").await;
                return true;
            };
            if kind == VoteKind::Kick {
                cast_kick_vote(Some(&sess.mgr), &acc_arc, yes);
            } else {
                cast_leader_vote(Some(&sess.mgr), &acc_arc, yes);
            }
            true
        }

        _ => false,
    }
}
