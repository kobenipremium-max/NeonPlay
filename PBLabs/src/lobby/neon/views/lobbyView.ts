import type { Lobby2017 } from "../../core/controller.ts";
import { CHAT_TABS, stageName, type ChatTab, type RoomSortKey } from "../../core/model.ts";
import { modeLabel } from "../../core/roomModes.ts";
import { STAGE_PASSWORD } from "../../core/roomRules.ts";
import { esc, mapThumbUrl, MAP_FALLBACK_IMG, renderPlayerStatusCardHtml, renderSignalHtml } from "../helpers.ts";

export interface LobbyViewUiState {
  filter: "all" | "open" | "waiting";
  search: string;
  chatOpen: boolean;
  chatDraft: string;
}

export function renderLobbyView(
  container: HTMLElement,
  ctl: Lobby2017,
  ui: LobbyViewUiState,
  onUiChange: () => void,
  onOpenVipShop: () => void,
): void {
  const grid = document.createElement("div");
  grid.className = "neon-lobby-grid";

  const chr = ctl.chrome();

  // ---- Left Column: 3D Showroom Exposure + Quick Actions (matches 3.jpeg)
  const left = document.createElement("div");
  left.className = "neon-showroom-col";
  left.innerHTML = `
    ${renderPlayerStatusCardHtml(chr)}

    <div class="neon-showroom-actions">
      <button type="button" class="neon-btn neon-btn-sm" id="neon-quick-chara">⇄ Ganti Karakter</button>
      <button type="button" class="neon-btn neon-btn-sm" id="neon-quick-loadout">◫ Ubah Loadout</button>
      <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="neon-quick-vip">★ VIP &amp; Redeem</button>
    </div>`;

  left.querySelector<HTMLButtonElement>("#neon-quick-chara")!.onclick = () => {
    ctl.openMenu("inventory");
    ctl.setMenu({ tab: "chara", filter: "all", top: 0, selected: null });
  };
  left.querySelector<HTMLButtonElement>("#neon-quick-loadout")!.onclick = () => {
    ctl.openMenu("inventory");
    ctl.setMenu({ tab: "weapon", filter: "all", top: 0, selected: null });
  };
  left.querySelector<HTMLButtonElement>("#neon-quick-vip")!.onclick = onOpenVipShop;

  // ---- Right Column: DAFTAR ROOM + Preview + Collapsible Chat Lobi
  const right = document.createElement("div");
  right.className = "neon-lobby-right";

  const panel = document.createElement("div");
  panel.className = "neon-panel neon-roomlist-panel";

  // Header
  const head = document.createElement("div");
  head.className = "neon-section-head";
  head.innerHTML = `
    <div style="display:flex;align-items:center;gap:12px;">
      <h2 class="neon-section-title">DAFTAR ROOM</h2>
      <button type="button" class="neon-btn neon-btn-sm" id="neon-room-refresh" title="Refresh Daftar Room">↻</button>
    </div>
    <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
      <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="neon-quick-start">⚡ Mulai Cepat</button>
      <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" id="neon-btn-create">+ Buat Room</button>
    </div>`;
  head.querySelector<HTMLButtonElement>("#neon-room-refresh")!.onclick = () => ctl.click("roomlist", "btn03");
  head.querySelector<HTMLButtonElement>("#neon-quick-start")!.onclick = () => ctl.click("roomlist", "btn02");
  head.querySelector<HTMLButtonElement>("#neon-btn-create")!.onclick = () => ctl.click("roomlist", "btn04");
  panel.appendChild(head);

  // Filter Pills & Search
  const toolbar = document.createElement("div");
  toolbar.className = "neon-toolbar";

  const pills = document.createElement("div");
  pills.className = "neon-pills";
  for (const [k, label] of [["all", "Semua"], ["open", "Terbuka"], ["waiting", "Menunggu"]] as const) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `neon-pill ${ui.filter === k ? "active" : ""}`;
    b.textContent = label;
    b.onclick = () => { ui.filter = k; onUiChange(); };
    pills.appendChild(b);
  }

  const searchWrap = document.createElement("div");
  searchWrap.className = "neon-search-wrap";
  searchWrap.innerHTML = `<span class="neon-search-ico">🔍</span>`;
  const searchInp = document.createElement("input");
  searchInp.type = "text";
  searchInp.className = "neon-input";
  searchInp.placeholder = "Cari nomor atau nama room...";
  searchInp.value = ui.search;
  searchWrap.appendChild(searchInp);
  toolbar.append(pills, searchWrap);
  panel.appendChild(toolbar);

  // Room Table
  const tableWrap = document.createElement("div");
  tableWrap.className = "neon-table-scroll";
  const tbl = document.createElement("table");
  tbl.className = "neon-table";

  const cols: { key: RoomSortKey; label: string; num?: boolean }[] = [
    { key: "idx", label: "No." },
    { key: "name", label: "Room" },
    { key: "stage", label: "Map" },
    { key: "mode", label: "Mode" },
    { key: "member", label: "Pemain", num: true },
    { key: "ping", label: "Ping", num: true },
  ];
  const thead = document.createElement("thead");
  const hrow = document.createElement("tr");
  for (const col of cols) {
    const th = document.createElement("th");
    if (col.num) th.className = "num";
    const arrow = ctl.roomSort.key === col.key ? (ctl.roomSort.desc ? " ▼" : " ▲") : "";
    th.textContent = `${col.label}${arrow}`;
    th.onclick = () => ctl.click("hit", `sort:${col.key}`);
    hrow.appendChild(th);
  }
  thead.appendChild(hrow);
  tbl.appendChild(thead);

  const tbody = document.createElement("tbody");
  tbl.appendChild(tbody);
  tableWrap.appendChild(tbl);
  panel.appendChild(tableWrap);

  const previewHost = document.createElement("div");
  panel.appendChild(previewHost);

  const renderRoomRows = (): void => {
    const allRooms = ctl.sortedRooms();
    const q = ui.search.trim().toLowerCase();
    const filtered = allRooms
      .map((r, idx) => ({ r, idx }))
      .filter(({ r }) => {
        if (ui.filter === "open" && ((r.flag & STAGE_PASSWORD) !== 0 || r.players >= r.slots)) return false;
        if (ui.filter === "waiting" && r.state > 1) return false;
        if (q) {
          const num = String(r.roomId + 1);
          const mapN = stageName(r.mapId).toLowerCase();
          if (!num.includes(q) && !r.name.toLowerCase().includes(q) && !mapN.includes(q)) return false;
        }
        return true;
      });

    if (ctl.roomSel < 0 && filtered.length > 0) {
      ctl.roomSel = filtered[0].idx;
    }

    tbody.innerHTML = "";
    if (!filtered.length) {
      const tr = document.createElement("tr");
      tr.innerHTML = `<td colspan="6" style="text-align:center;padding:28px;color:var(--neon-muted);">Belum ada room yang sesuai filter. Klik <strong>+ Buat Room</strong> untuk membuat room baru!</td>`;
      tbody.appendChild(tr);
    } else {
      for (const { r, idx } of filtered) {
        const tr = document.createElement("tr");
        if (ctl.roomSel === idx) tr.className = "selected";
        const locked = (r.flag & STAGE_PASSWORD) !== 0;
        const numStr = String(r.roomId + 1).padStart(3, "0");
        const mapTitle = stageName(r.mapId);
        const modeStr = modeLabel(r.rule, r.stage, r.roomType);
        const stateBadge = r.state > 1 ? `<span class="neon-badge-host" style="margin-left:6px;">MAIN</span>` : "";
        const pingMs = r.ping > 0 ? r.ping * 20 : 28;
        tr.innerHTML = `
          <td class="neon-num" style="color:var(--neon-cyan);font-weight:800;">${numStr}</td>
          <td><strong>${locked ? "🔒 " : ""}${esc(r.name || `Room ${numStr}`)}</strong>${stateBadge}</td>
          <td style="color:var(--neon-muted);">${esc(mapTitle)}</td>
          <td style="color:var(--neon-muted);">${esc(modeStr)}</td>
          <td class="num">${r.players} / ${r.slots}</td>
          <td class="num">${renderSignalHtml(pingMs)}</td>`;
        tr.onclick = () => ctl.listSelect("rooms", idx);
        tr.ondblclick = () => ctl.listActivate("rooms", idx);
        tbody.appendChild(tr);
      }
    }

    previewHost.innerHTML = "";
    const picked = allRooms[ctl.roomSel] ?? filtered[0]?.r ?? null;
    if (picked) {
      const pickedIdx = allRooms.indexOf(picked);
      const preview = document.createElement("div");
      preview.className = "neon-room-preview";
      const numStr = String(picked.roomId + 1).padStart(3, "0");
      const stateLabel = picked.state > 1 ? "Sedang Bertanding" : "Menunggu";
      preview.innerHTML = `
        <div class="neon-room-preview-left">
          <img class="neon-room-thumb" src="${mapThumbUrl(picked.mapId)}" alt="${esc(stageName(picked.mapId))}" onerror="this.src='${MAP_FALLBACK_IMG}'">
          <div style="min-width:0;">
            <div style="font-size:16px;font-weight:900;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">
              <span style="color:var(--neon-cyan);">${numStr}</span> ${esc(picked.name)}
            </div>
            <div style="font-size:13px;color:var(--neon-muted);margin-top:2px;">
              📍 ${esc(stageName(picked.mapId))} · ${esc(modeLabel(picked.rule, picked.stage, picked.roomType))}
            </div>
            <div style="display:flex;align-items:center;gap:10px;margin-top:6px;">
              <span class="${picked.state > 1 ? "neon-badge-host" : "neon-badge-ready"}">${stateLabel}</span>
              <span style="font-size:13px;color:#CBD5E1;" class="neon-num">👥 ${picked.players}/${picked.slots} pemain</span>
            </div>
          </div>
        </div>
        <button type="button" class="neon-btn neon-btn-primary" id="neon-join-room">Masuk Room</button>`;
      preview.querySelector<HTMLButtonElement>("#neon-join-room")!.onclick = () => {
        if (pickedIdx >= 0) ctl.listActivate("rooms", pickedIdx);
      };
      previewHost.appendChild(preview);
    }
  };

  searchInp.oninput = () => {
    ui.search = searchInp.value;
    renderRoomRows();
  };
  searchInp.onkeydown = (e) => e.stopPropagation();
  renderRoomRows();

  right.appendChild(panel);

  // Collapsible Chat Lobi (matches 2.png & 3.jpeg)
  const chatDock = document.createElement("div");
  chatDock.className = "neon-panel neon-chat-dock";

  const chatHead = document.createElement("div");
  chatHead.className = "neon-chat-head";
  chatHead.innerHTML = `
    <div style="display:flex;align-items:center;gap:8px;font-weight:800;font-size:13px;color:#E2E8F0;">
      <span>💬 Chat Lobi</span>
      <span style="font-size:12px;color:var(--neon-muted);font-weight:600;">(${ctl.chatRows().length} pesan)</span>
    </div>
    <span style="font-size:13px;color:var(--neon-cyan);font-weight:800;">${ui.chatOpen ? "▾ Tutup" : "▴ Buka"}</span>`;
  chatHead.onclick = () => { ui.chatOpen = !ui.chatOpen; onUiChange(); };
  chatDock.appendChild(chatHead);

  if (ui.chatOpen) {
    const chatBody = document.createElement("div");
    chatBody.className = "neon-chat-body";

    const tabs = document.createElement("div");
    tabs.className = "neon-pills";
    const tabLabels: [ChatTab, string][] = [["all", "Umum"], ["clan", "Klan"], ["whisper", "Bisik"]];
    for (const [t, label] of tabLabels) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `neon-pill ${ctl.chatTab === t ? "active" : ""}`;
      b.textContent = label;
      b.onclick = () => ctl.click("chat", CHAT_TABS[t]);
      tabs.appendChild(b);
    }

    const logBox = document.createElement("div");
    logBox.className = "neon-chat-log";
    const rows = ctl.chatRows();
    if (!rows.length) {
      logBox.innerHTML = `<div style="color:var(--neon-dim);">Belum ada pesan di lobi.</div>`;
    } else {
      for (const r of rows.slice(-40)) {
        const line = document.createElement("div");
        const [cr, cg, cb] = r.color;
        line.style.color = `rgb(${cr},${cg},${cb})`;
        line.textContent = r.text;
        logBox.appendChild(line);
      }
      requestAnimationFrame(() => { logBox.scrollTop = logBox.scrollHeight; });
    }

    const inputRow = document.createElement("div");
    inputRow.className = "neon-chat-input-row";
    const chatInp = document.createElement("input");
    chatInp.type = "text";
    chatInp.className = "neon-input";
    chatInp.style.minHeight = "40px";
    chatInp.placeholder = "Ketik pesan di lobi... (Enter untuk kirim)";
    chatInp.value = ui.chatDraft;
    chatInp.oninput = () => { ui.chatDraft = chatInp.value; };
    const sendBtn = document.createElement("button");
    sendBtn.type = "button";
    sendBtn.className = "neon-btn neon-btn-cyan neon-btn-sm";
    sendBtn.textContent = "Kirim";

    const sendChat = () => {
      const val = chatInp.value;
      if (!val.trim()) return;
      if (ctl.submit("chat", val)) {
        ui.chatDraft = "";
        chatInp.value = "";
      }
    };
    sendBtn.onclick = sendChat;
    chatInp.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === "Enter") sendChat();
    };
    inputRow.append(chatInp, sendBtn);
    chatBody.append(tabs, logBox, inputRow);
    chatDock.appendChild(chatBody);
  }

  right.appendChild(chatDock);
  grid.append(left, right);
  container.appendChild(grid);
}
