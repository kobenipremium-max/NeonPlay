import type { Lobby2017 } from "../../core/controller.ts";
import { chat } from "../../../net/chatClient.ts";
import { findUser, friendList, FriendErr, requestFriend } from "../../../net/friendClient.ts";
import type { PlayerRecord, RoomPlayerInfo } from "../../../net/roomClient.ts";
import { esc, fmtInt, rankDisplay, rankIconHtml } from "../helpers.ts";

export interface PlayerActionTarget {
  slot: number;
  nick: string;
  team: 0 | 1; // 0 = red/merah, 1 = blue/biru
  seatNum: number; // 1..8
  rank: number;
  clan: string;
  isHostTarget: boolean;
}

export interface PlayerActionModalState {
  target: PlayerActionTarget | null;
  view: "menu" | "info";
  loadingInfo: boolean;
  info: RoomPlayerInfo | null;
  infoError: string | null;
  statsTab: "season" | "total";
  feedback: { text: string; kind: "ok" | "err" | "info" } | null;
  busy: boolean;
}

export function createInitialPlayerActionState(): PlayerActionModalState {
  return {
    target: null,
    view: "menu",
    loadingInfo: false,
    info: null,
    infoError: null,
    statsTab: "season",
    feedback: null,
    busy: false,
  };
}

export function openPlayerActionModal(
  state: PlayerActionModalState,
  target: PlayerActionTarget,
  onRedraw: () => void,
): void {
  state.target = target;
  state.view = "menu";
  state.loadingInfo = false;
  state.info = null;
  state.infoError = null;
  state.statsTab = "season";
  state.feedback = null;
  state.busy = false;
  onRedraw();
}

const ICON_INFO = `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 16v-4"/><path d="M12 8h.01"/></svg>`;
const ICON_ADD_FRIEND = `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M16 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="8.5" cy="7" r="4"/><line x1="20" y1="8" x2="20" y2="14"/><line x1="17" y1="11" x2="23" y2="11"/></svg>`;
const ICON_WHISPER = `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>`;
const ICON_CLAN = `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="M9 12l2 2 4-4"/></svg>`;

function recordRates(r: PlayerRecord): { kdPct: string; hsPct: string } {
  const denom = r.kills + r.deaths;
  const kd = denom > 0 ? Math.round((r.kills / denom) * 100) : 0;
  const hs = r.kills > 0 ? Math.round((r.headshots / r.kills) * 100) : 0;
  return { kdPct: `${kd}%`, hsPct: `${hs}%` };
}

export function renderPlayerActionModal(
  container: HTMLElement,
  ctl: Lobby2017,
  state: PlayerActionModalState,
  callbacks: {
    onClose(): void;
    onRedraw(): void;
    onWhisper(nick: string): void;
    onToast(msg: string): void;
  },
): void {
  const target = state.target;
  if (!target) return;

  const back = document.createElement("div");
  back.className = "neon-backdrop";
  back.style.zIndex = "115";
  back.onclick = (e) => {
    if (e.target === back) callbacks.onClose();
  };

  const modal = document.createElement("div");
  modal.className = "neon-modal neon-player-modal";
  modal.onclick = (e) => e.stopPropagation();

  const teamLabel = target.team === 0 ? "Tim merah" : "Tim biru";
  const barClass = target.team === 0 ? "red" : "blue";
  const room = ctl.roomScreen?.room;
  const isLeader = !!room?.isLeader;
  const isMe = room ? target.slot === room.mySlot : false;

  const head = document.createElement("div");
  head.className = "neon-player-head";
  head.innerHTML = `
    <div class="neon-player-head-left">
      <span class="neon-player-bar ${barClass}"></span>
      <div style="min-width:0;">
        <div class="neon-player-nick">${esc(target.nick)}</div>
        <div class="neon-player-sub">${teamLabel} · ${target.seatNum}${target.isHostTarget ? " · HOST" : ""}</div>
      </div>
    </div>
    <button type="button" class="neon-icon-btn" id="npa-close" aria-label="Tutup" style="min-width:38px;min-height:38px;">✕</button>`;
  head.querySelector<HTMLButtonElement>("#npa-close")!.onclick = callbacks.onClose;
  modal.appendChild(head);

  const body = document.createElement("div");
  body.className = "neon-player-body";

  if (state.view === "menu") {
    const list = document.createElement("div");
    list.className = "neon-player-actions";

    const addBtn = (id: string, icon: string, label: string, onClick: () => void) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.id = id;
      btn.className = "neon-player-action";
      btn.disabled = state.busy;
      btn.innerHTML = `<span class="neon-player-ico">${icon}</span><span>${esc(label)}</span>`;
      btn.onclick = onClick;
      list.appendChild(btn);
    };

    addBtn("npa-info", ICON_INFO, "Lihat info", () => {
      const rm = ctl.roomScreen?.room;
      state.view = "info";
      state.loadingInfo = true;
      state.info = null;
      state.infoError = null;
      state.feedback = null;
      callbacks.onRedraw();

      if (!rm) {
        state.loadingInfo = false;
        state.infoError = "Data room tidak tersedia.";
        callbacks.onRedraw();
        return;
      }
      void rm.getPlayerInfo(target.slot).then((info) => {
        if (state.target?.slot !== target.slot) return;
        state.loadingInfo = false;
        if (!info) {
          state.infoError = "Gagal memuat info pemain (waktu habis atau pemain keluar).";
        } else {
          state.info = info;
          ctl.inspect = info;
        }
        callbacks.onRedraw();
      }).catch(() => {
        if (state.target?.slot !== target.slot) return;
        state.loadingInfo = false;
        state.infoError = "Gagal memuat info pemain.";
        callbacks.onRedraw();
      });
    });

    addBtn("npa-friend", ICON_ADD_FRIEND, "Tambah teman", () => {
      if (state.busy) return;
      const already = friendList.list.some((f) => f && f.nick.toLowerCase() === target.nick.toLowerCase());
      if (already) {
        state.feedback = { text: `${target.nick} sudah ada di daftar teman.`, kind: "info" };
        callbacks.onRedraw();
        return;
      }
      const conn = chat.connection;
      if (!conn) {
        state.feedback = { text: "Koneksi game belum siap.", kind: "err" };
        callbacks.onRedraw();
        return;
      }
      state.busy = true;
      state.feedback = { text: `Mengirim permintaan teman ke ${target.nick}...`, kind: "info" };
      callbacks.onRedraw();
      void requestFriend(conn, target.nick).then((err) => {
        if (state.target?.nick !== target.nick) return;
        state.busy = false;
        if (err === 0) {
          state.feedback = { text: `Permintaan pertemanan dikirim ke ${target.nick}.`, kind: "ok" };
        } else if (err === FriendErr.ALREADY) {
          state.feedback = { text: `${target.nick} sudah ada di daftar teman.`, kind: "info" };
        } else if (err === FriendErr.FULL) {
          state.feedback = { text: "Daftar teman sudah penuh.", kind: "err" };
        } else if (err === FriendErr.SELF) {
          state.feedback = { text: "Tidak bisa menambahkan diri sendiri.", kind: "err" };
        } else if (err === FriendErr.NOT_FOUND) {
          state.feedback = { text: `Pemain ${target.nick} tidak ditemukan atau sedang offline.`, kind: "err" };
        } else {
          state.feedback = { text: "Gagal mengirim permintaan teman.", kind: "err" };
        }
        callbacks.onRedraw();
      }).catch(() => {
        if (state.target?.nick !== target.nick) return;
        state.busy = false;
        state.feedback = { text: "Gagal mengirim permintaan teman.", kind: "err" };
        callbacks.onRedraw();
      });
    });

    addBtn("npa-whisper", ICON_WHISPER, "Bisik", () => {
      chat.lastWhisper = target.nick;
      ctl.chatTab = "whisper";
      callbacks.onClose();
      callbacks.onWhisper(target.nick);
    });

    addBtn("npa-clan", ICON_CLAN, "Undang ke klan", () => {
      if (state.busy) return;
      const myAccess = ctl.session?.player.state.profile?.clanAccess ?? 0;
      if (myAccess !== 1 && myAccess !== 2) {
        state.feedback = { text: "Hanya Ketua/Staff Klan yang bisa mengundang ke klan.", kind: "err" };
        callbacks.onRedraw();
        return;
      }
      if (target.clan) {
        state.feedback = { text: `Pemain ini sudah tergabung di klan [${target.clan}].`, kind: "info" };
        callbacks.onRedraw();
        return;
      }
      const conn = chat.connection;
      if (!conn || !ctl.clanNet) {
        state.feedback = { text: "Koneksi klan belum siap.", kind: "err" };
        callbacks.onRedraw();
        return;
      }
      state.busy = true;
      state.feedback = { text: `Mengirim undangan klan ke ${target.nick}...`, kind: "info" };
      callbacks.onRedraw();
      void (async () => {
        try {
          const found = await findUser(conn, target.nick);
          if (!found) {
            if (state.target?.nick === target.nick) {
              state.busy = false;
              state.feedback = { text: `Pemain ${target.nick} tidak ditemukan.`, kind: "err" };
              callbacks.onRedraw();
            }
            return;
          }
          const reply = await ctl.clanNet!.invite();
          if (state.target?.nick !== target.nick) return;
          state.busy = false;
          state.feedback = reply.ok
            ? { text: `Undangan klan dikirim ke ${target.nick}.`, kind: "ok" }
            : { text: "Tidak dapat mengundang pemain ini ke klan.", kind: "err" };
          callbacks.onRedraw();
        } catch {
          if (state.target?.nick !== target.nick) return;
          state.busy = false;
          state.feedback = { text: "Gagal mengirim undangan klan.", kind: "err" };
          callbacks.onRedraw();
        }
      })();
    });

    body.appendChild(list);

    if (isLeader && !isMe && room) {
      const hostRow = document.createElement("div");
      hostRow.className = "neon-player-host-row";
      hostRow.innerHTML = `
        <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="npa-host">Jadikan host</button>
        <button type="button" class="neon-btn neon-btn-danger neon-btn-sm" id="npa-kick">Keluarkan</button>`;
      hostRow.querySelector<HTMLButtonElement>("#npa-host")!.onclick = () => {
        room.changeLeader(target.slot);
        callbacks.onClose();
        callbacks.onToast(`${target.nick} dijadikan Host room.`);
      };
      hostRow.querySelector<HTMLButtonElement>("#npa-kick")!.onclick = () => {
        room.changeSlot(target.slot);
        callbacks.onClose();
        callbacks.onToast(`${target.nick} dikeluarkan dari room.`);
      };
      body.appendChild(hostRow);
    }

    if (state.feedback) {
      const fb = document.createElement("div");
      fb.className = `neon-player-feedback ${state.feedback.kind}`;
      fb.textContent = state.feedback.text;
      body.appendChild(fb);
    }
  } else {
    // view === "info"
    const topNav = document.createElement("div");
    topNav.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;";
    topNav.innerHTML = `
      <button type="button" class="neon-btn neon-btn-sm" id="npa-back">← Kembali</button>
      <div class="neon-pills">
        <button type="button" class="neon-pill ${state.statsTab === "season" ? "active" : ""}" id="npa-tab-season" style="min-height:32px;">Musim Ini</button>
        <button type="button" class="neon-pill ${state.statsTab === "total" ? "active" : ""}" id="npa-tab-total" style="min-height:32px;">Total</button>
      </div>`;
    topNav.querySelector<HTMLButtonElement>("#npa-back")!.onclick = () => {
      state.view = "menu";
      callbacks.onRedraw();
    };
    topNav.querySelector<HTMLButtonElement>("#npa-tab-season")!.onclick = () => {
      state.statsTab = "season";
      callbacks.onRedraw();
    };
    topNav.querySelector<HTMLButtonElement>("#npa-tab-total")!.onclick = () => {
      state.statsTab = "total";
      callbacks.onRedraw();
    };
    body.appendChild(topNav);

    if (state.loadingInfo) {
      const loading = document.createElement("div");
      loading.style.cssText = "padding:24px;text-align:center;color:var(--neon-muted);display:flex;align-items:center;justify-content:center;gap:10px;";
      loading.innerHTML = `<span class="neon-dot"></span><span>Memuat info pemain...</span>`;
      body.appendChild(loading);
    } else if (state.infoError || !state.info) {
      const errBox = document.createElement("div");
      errBox.className = "neon-player-feedback err";
      errBox.textContent = state.infoError || "Info pemain tidak tersedia.";
      body.appendChild(errBox);
    } else {
      const info = state.info;
      const rec = state.statsTab === "season" ? info.season : info.total;
      const { kdPct, hsPct } = recordRates(rec);
      const clanStr = info.clan || target.clan;

      const summary = document.createElement("div");
      summary.className = "neon-player-summary";
      summary.innerHTML = `
        <div style="display:flex;align-items:center;gap:10px;min-width:0;">
          ${rankIconHtml(info.rank, 28)}
          <div style="min-width:0;">
            <div style="font-size:15px;font-weight:800;color:#F8FAFC;">${esc(info.nick || target.nick)}</div>
            <div style="font-size:12px;color:var(--neon-muted);">${esc(rankDisplay(info.rank))}${clanStr ? ` · Klan [${esc(clanStr)}]` : " · Tanpa Klan"}</div>
          </div>
        </div>`;
      body.appendChild(summary);

      const grid = document.createElement("div");
      grid.className = "neon-player-stats-grid";
      const rows: Array<[string, string]> = [
        ["Main", fmtInt(rec.matches)],
        ["Menang / Kalah", `${fmtInt(rec.wins)} / ${fmtInt(rec.loses)}`],
        ["Kill / Death", `${fmtInt(rec.kills)} / ${fmtInt(rec.deaths)}`],
        ["K/D", kdPct],
        ["Headshot", `${fmtInt(rec.headshots)} (${hsPct})`],
        ["Assist / MVP", `${fmtInt(rec.assists)} / ${fmtInt(rec.mvp)}`],
        ["Keluar di tengah", fmtInt(rec.escapes)],
      ];
      grid.innerHTML = rows
        .map(
          ([k, v]) => `
            <div class="neon-player-stat-row">
              <span>${esc(k)}</span>
              <strong class="neon-num">${esc(v)}</strong>
            </div>`,
        )
        .join("");
      body.appendChild(grid);
    }
  }

  modal.appendChild(body);
  back.appendChild(modal);
  container.appendChild(back);
}
