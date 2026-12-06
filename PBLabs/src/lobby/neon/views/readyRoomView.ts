import type { Lobby2017 } from "../../core/controller.ts";
import { CHAT_TABS, stageName, type ChatTab } from "../../core/model.ts";
import { conditionText, modeLabel } from "../../core/roomModes.ts";
import { chat } from "../../../net/chatClient.ts";
import { WIRE_READY } from "../../../net/roomClient.ts";
import { esc, mapThumbUrl, MAP_FALLBACK_IMG, rankIconHtml } from "../helpers.ts";
import type { PlayerActionTarget } from "./playerActionModal.ts";

export function renderReadyRoomView(
  container: HTMLElement,
  ctl: Lobby2017,
  chatDraft: { text: string },
  onOpenInvite: () => void,
  onPlayerClick?: (target: PlayerActionTarget) => void,
): void {
  const rs = ctl.roomScreen;
  const r = rs?.room;
  if (!rs || !r || !r.room) {
    container.innerHTML = `<div class="neon-panel" style="padding:24px;text-align:center;">Memuat Room...</div>`;
    return;
  }
  const info = r.room;
  const isRounds = [8, 12, 16, 20, 32].includes(info.roomType);
  const mySlot = r.mySlot;
  const isLeader = r.isLeader;
  const isReady = r.slots[mySlot]?.state === WIRE_READY;
  const countdownSec = rs.countdown?.running ? Math.ceil(rs.countdown.count) : 0;

  const wrap = document.createElement("div");
  wrap.className = "neon-ready-wrap";

  // 1. Top Room Banner (matches 4.jpeg Ready Room)
  const banner = document.createElement("div");
  banner.className = "neon-panel neon-ready-banner";
  const numStr = String(info.roomId + 1).padStart(3, "0");
  banner.innerHTML = `
    <div style="display:flex;align-items:center;gap:14px;min-width:0;">
      <img class="neon-room-thumb" src="${mapThumbUrl(info.mapId)}" alt="${esc(stageName(info.mapId))}" onerror="this.src='${MAP_FALLBACK_IMG}'">
      <div style="min-width:0;">
        <div style="font-size:20px;font-weight:900;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">
          <span style="color:var(--neon-cyan);">#${numStr}</span> ${esc(info.name)} · ${esc(stageName(info.mapId))}
        </div>
        <div style="font-size:13px;color:var(--neon-muted);margin-top:3px;">
          ${esc(modeLabel(info.rule, info.stage, info.roomType))} &nbsp;|&nbsp;
          ${info.slotCount} Pemain &nbsp;|&nbsp;
          ${esc(conditionText(info.killTime, isRounds))}
          ${r.ai ? ` &nbsp;|&nbsp; 🤖 ${r.ai.count} Bot (Lv.${r.ai.level})` : ""}
        </div>
      </div>
    </div>
    <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
      ${countdownSec > 0 ? `<span class="neon-badge-host" style="font-size:13px;padding:6px 12px;">Mulai dalam ${countdownSec}d...</span>` : ""}
      ${isLeader ? `<button type="button" class="neon-btn neon-btn-sm" id="nrr-settings">⚙ Pengaturan Room</button>` : ""}
      <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="nrr-invite">+ Undang Teman</button>
    </div>`;

  banner.querySelector<HTMLButtonElement>("#nrr-settings")?.addEventListener("click", () => ctl.click("mapinfo", "i3UIButtonRoomSet"));
  banner.querySelector<HTMLButtonElement>("#nrr-invite")?.addEventListener("click", onOpenInvite);
  wrap.appendChild(banner);

  // 2. Two-Column Team Roster: TIM BIRU (Blue = team 1) vs TIM ORANYE (Red/Orange = team 0)
  // Note: In PB protocol, team 0 (even slots 0,2,4..14) is "red" (FR) and team 1 (odd slots 1,3,5..15) is "blue" (CT).
  // We map Blue (odd slots) -> TIM BIRU and Red (even slots) -> TIM ORANYE to match 4.jpeg!
  const teamsGrid = document.createElement("div");
  teamsGrid.className = "neon-teams-grid";

  const makeTeamCard = (teamIdx: 0 | 1, title: string, cssClass: "blue" | "orange", listKey: "red" | "blue") => {
    const card = document.createElement("div");
    card.className = `neon-team-card ${cssClass}`;
    const maxPerTeam = Math.max(1, Math.min(8, Math.ceil((info.slotCount || 16) / 2)));
    let occupied = 0;
    for (let i = 0; i < maxPerTeam; i++) {
      const s = r.slots[teamIdx + i * 2];
      if (s && s.nick) occupied++;
    }

    card.innerHTML = `
      <div class="neon-team-head">
        <span>${title}</span>
        <span class="neon-num">(${occupied}/${maxPerTeam})</span>
      </div>
      <div class="neon-slot-list"></div>`;

    const listEl = card.querySelector<HTMLElement>(".neon-slot-list")!;
    for (let i = 0; i < maxPerTeam; i++) {
      const slotIdx = teamIdx + i * 2;
      const s = r.slots[slotIdx];
      const isMe = slotIdx === mySlot;
      const isHost = slotIdx === r.leaderSlot;
      const hasPlayer = !!(s && s.nick);
      const row = document.createElement("div");
      row.className = `neon-slot-row ${isMe ? "me" : ""} ${!hasPlayer ? "empty" : ""}`;

      if (hasPlayer) {
        const readyBadge = isHost
          ? `<span class="neon-badge-host">HOST</span>`
          : s.state === WIRE_READY
            ? `<span class="neon-badge-ready">READY</span>`
            : s.state >= 14
              ? `<span class="neon-badge-host">MAIN</span>`
              : `<span style="font-size:12px;color:var(--neon-muted);">Menunggu</span>`;
        row.innerHTML = `
          <div style="display:flex;align-items:center;gap:8px;min-width:0;">
            ${rankIconHtml(s.rank ?? 0, 20)}
            <strong style="font-size:14px;color:${isMe ? "var(--neon-cyan)" : "#F8FAFC"};overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${esc(s.nick)}</strong>
            ${s.clan ? `<span style="font-size:12px;color:var(--neon-muted);">[${esc(s.clan)}]</span>` : ""}
          </div>
          <div style="display:flex;align-items:center;gap:8px;flex-shrink:0;">
            ${readyBadge}
            ${isLeader && !isMe ? `<button type="button" class="neon-btn neon-btn-danger neon-btn-sm" data-kick="${slotIdx}" title="Kick pemain" style="min-height:28px;padding:0 8px;font-size:11px;">Kick</button>` : ""}
          </div>`;
        row.querySelector<HTMLButtonElement>("[data-kick]")?.addEventListener("click", (ev) => {
          ev.stopPropagation();
          r.changeSlot(slotIdx);
        });
      } else {
        row.innerHTML = `
          <div style="display:flex;align-items:center;gap:10px;">
            <span style="font-size:12px;">—</span>
            <span style="font-size:13px;">Kursi Kosong (Klik untuk pindah)</span>
          </div>`;
      }

      if (hasPlayer && !isMe && onPlayerClick) {
        row.onclick = () =>
          onPlayerClick({
            slot: slotIdx,
            nick: s.nick,
            team: teamIdx,
            seatNum: i + 1,
            rank: s.rank ?? 0,
            clan: s.clan ?? "",
            isHostTarget: isHost,
          });
      } else {
        row.onclick = () => ctl.listSelect(listKey, i);
      }
      listEl.appendChild(row);
    }
    return card;
  };

  teamsGrid.append(
    makeTeamCard(1, "TIM BIRU", "blue", "blue"),
    makeTeamCard(0, "TIM ORANYE", "orange", "red"),
  );
  wrap.appendChild(teamsGrid);

  // 3. Room Chat + Bottom Controls (matches 4.jpeg)
  const chatPanel = document.createElement("div");
  chatPanel.className = "neon-panel";
  chatPanel.style.cssText = "padding:10px 14px;display:flex;flex-direction:column;gap:8px;";

  const chatTop = document.createElement("div");
  chatTop.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;";
  const cTabs = document.createElement("div");
  cTabs.className = "neon-pills";
  for (const [t, label] of [["all", "Chat Room"], ["team", "Chat Tim"], ["clan", "Klan"], ["whisper", "Bisik"]] as [ChatTab, string][]) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `neon-pill ${ctl.chatTab === t ? "active" : ""}`;
    b.style.minHeight = "30px";
    b.textContent = label;
    b.onclick = () => ctl.click("chat", CHAT_TABS[t]);
    cTabs.appendChild(b);
  }
  chatTop.appendChild(cTabs);

  const chatLog = document.createElement("div");
  chatLog.className = "neon-chat-log";
  chatLog.style.height = "68px";
  const rows = ctl.chatRows();
  if (!rows.length) {
    chatLog.innerHTML = `<div style="color:var(--neon-dim);">Ketik pesan untuk berbicara dengan pemain di room...</div>`;
  } else {
    for (const lineRow of rows.slice(-25)) {
      const div = document.createElement("div");
      const [cr, cg, cb] = lineRow.color;
      div.style.color = `rgb(${cr},${cg},${cb})`;
      div.textContent = lineRow.text;
      chatLog.appendChild(div);
    }
    requestAnimationFrame(() => { chatLog.scrollTop = chatLog.scrollHeight; });
  }

  const chatBar = document.createElement("div");
  chatBar.className = "neon-chat-input-row";
  const chatInp = document.createElement("input");
  chatInp.type = "text";
  chatInp.id = "nrr-chat-input";
  chatInp.className = "neon-input";
  chatInp.style.minHeight = "40px";
  chatInp.placeholder = ctl.chatTab === "whisper"
    ? (chat.lastWhisper ? `Bisik ke ${chat.lastWhisper}...` : "Pilih pemain atau /w <nick>...")
    : "Ketik pesan room...";
  chatInp.value = chatDraft.text;
  chatInp.oninput = () => { chatDraft.text = chatInp.value; };
  const chatSend = document.createElement("button");
  chatSend.type = "button";
  chatSend.className = "neon-btn neon-btn-cyan neon-btn-sm";
  chatSend.textContent = "Kirim";
  const doSend = () => {
    if (!chatInp.value.trim()) return;
    if (ctl.submit("chat", chatInp.value)) {
      chatDraft.text = "";
      chatInp.value = "";
    }
  };
  chatSend.onclick = doSend;
  chatInp.onkeydown = (e) => {
    e.stopPropagation();
    if (e.key === "Enter") doSend();
  };
  chatBar.append(chatInp, chatSend);
  chatPanel.append(chatTop, chatLog, chatBar);
  wrap.appendChild(chatPanel);

  // Bottom Bar
  const foot = document.createElement("div");
  foot.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;";
  const myTeam = mySlot % 2; // 0 = red/orange, 1 = blue
  foot.innerHTML = `
    <div style="display:flex;align-items:center;gap:10px;flex-wrap:wrap;">
      <button type="button" class="neon-btn" id="nrr-swap">⇄ Ganti Tim</button>
      <button type="button" class="neon-btn neon-btn-danger" id="nrr-leave">↩ Keluar</button>
    </div>
    <div style="display:flex;align-items:center;gap:10px;">
      ${isLeader
        ? `<button type="button" class="neon-btn neon-btn-primary" id="nrr-main" style="min-width:170px;">${countdownSec > 0 ? "Batalkan Mulai" : "Mulai Match"}</button>`
        : `<button type="button" class="neon-btn ${isReady ? "neon-btn-cyan" : "neon-btn-primary"}" id="nrr-main" style="min-width:170px;">${isReady ? "✓ Siap (Batal)" : "Siap"}</button>`
      }
    </div>`;

  foot.querySelector<HTMLButtonElement>("#nrr-swap")!.onclick = () => {
    ctl.click("team", myTeam === 0 ? "i3UIButton_BlueTeam" : "i3UIButton");
  };
  foot.querySelector<HTMLButtonElement>("#nrr-leave")!.onclick = () => {
    void ctl.leaveRoom();
  };
  foot.querySelector<HTMLButtonElement>("#nrr-main")!.onclick = () => {
    ctl.click("team", isLeader ? "btnStart" : "btnReady");
  };

  wrap.appendChild(foot);
  container.appendChild(wrap);
}
