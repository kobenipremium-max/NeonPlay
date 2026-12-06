import type { Lobby2017 } from "../../core/controller.ts";
import { CHAT_TABS, type ChatTab } from "../../core/model.ts";
import { chat } from "../../../net/chatClient.ts";
import { CrossState, acceptFriend, crossState, deleteFriend, friendList, requestFriend, FriendErr } from "../../../net/friendClient.ts";
import { NoteType, NoteState, READ_DAYS, answerClanNote, deleteNotes, giftGoodsId, isClanAsk, newestFirst, noteList, readNotes, readsOnPick, sendNote } from "../../../net/noteClient.ts";
import { acceptGift } from "../../../net/metaGame.ts";
import { itemName } from "../../state/itemNames.ts";
import { esc } from "../helpers.ts";

export interface FriendsModalState {
  open: boolean;
  tab: "friends" | "notes";
  chatTab: ChatTab;
  chatDraft: string;
  addNick: string;
  noteTo: string;
  noteText: string;
  composingNote: boolean;
}

export function createInitialFriendsState(): FriendsModalState {
  return {
    open: false,
    tab: "friends",
    chatTab: "all",
    chatDraft: "",
    addNick: "",
    noteTo: "",
    noteText: "",
    composingNote: false,
  };
}

function friendStatusLabel(st: number): { label: string; color: string } {
  const cs = crossState(st);
  if (cs === CrossState.ROOM) return { label: "Dalam Room", color: "var(--neon-cyan)" };
  if (cs === CrossState.ONLINE || cs === CrossState.LOBBY) return { label: "Online", color: "#4ADE80" };
  if (cs === CrossState.RECEIVED) return { label: "Permintaan Masuk", color: "var(--neon-amber)" };
  if (cs === CrossState.SENT) return { label: "Menunggu Konfirmasi", color: "var(--neon-muted)" };
  return { label: "Offline", color: "var(--neon-dim)" };
}

export function renderFriendsModal(
  container: HTMLElement,
  ctl: Lobby2017,
  st: FriendsModalState,
  onClose: () => void,
  onInviteNick: (nick: string) => void,
): void {
  if (!st.open) return;

  const back = document.createElement("div");
  back.className = "neon-backdrop";
  back.onclick = (e) => { if (e.target === back) onClose(); };

  const modal = document.createElement("div");
  modal.className = "neon-modal";
  modal.style.width = "min(860px, 96vw)";

  const unreadCount = noteList.list.filter((n) => n.state === NoteState.UNREAD).length;
  modal.innerHTML = `
    <div class="neon-modal-head">
      <div style="display:flex;align-items:center;gap:12px;flex-wrap:wrap;">
        <h2 class="neon-modal-title">Teman, Pesan &amp; Chat</h2>
        <div class="neon-pills">
          <button type="button" class="neon-pill ${st.tab === "friends" ? "active" : ""}" id="nfr-t-friends">Teman (${friendList.list.length})</button>
          <button type="button" class="neon-pill ${st.tab === "notes" ? "active" : ""}" id="nfr-t-notes">Pesan &amp; Hadiah ${unreadCount ? `(${unreadCount})` : ""}</button>
        </div>
      </div>
      <button type="button" class="neon-icon-btn" id="nfr-close" style="min-height:38px;">✕</button>
    </div>
    <div class="neon-modal-body" id="nfr-body" style="display:grid;grid-template-columns:1fr 1fr;gap:16px;"></div>`;

  modal.querySelector<HTMLButtonElement>("#nfr-close")!.onclick = onClose;
  modal.querySelector<HTMLButtonElement>("#nfr-t-friends")!.onclick = () => { st.tab = "friends"; ctl.draw(); };
  modal.querySelector<HTMLButtonElement>("#nfr-t-notes")!.onclick = () => { st.tab = "notes"; ctl.draw(); };

  const body = modal.querySelector<HTMLElement>("#nfr-body")!;

  // Left Column: Friends OR Notes
  const left = document.createElement("div");
  left.style.cssText = "display:flex;flex-direction:column;gap:10px;min-height:320px;max-height:58vh;";

  if (st.tab === "friends") {
    left.innerHTML = `
      <div style="display:flex;gap:8px;">
        <input type="text" class="neon-input" id="nfr-add-inp" placeholder="Tambah teman (Nickname)..." value="${esc(st.addNick)}" style="min-height:40px;" />
        <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" id="nfr-add-btn">+ Tambah</button>
      </div>
      <div id="nfr-list" style="flex:1;overflow-y:auto;display:flex;flex-direction:column;gap:6px;"></div>`;

    const addInp = left.querySelector<HTMLInputElement>("#nfr-add-inp")!;
    addInp.oninput = () => { st.addNick = addInp.value; };
    addInp.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === "Enter") left.querySelector<HTMLButtonElement>("#nfr-add-btn")!.click();
    };
    left.querySelector<HTMLButtonElement>("#nfr-add-btn")!.onclick = async () => {
      const nick = addInp.value.trim();
      const conn = chat.connection;
      if (!nick || !conn) return;
      const err = await requestFriend(conn, nick);
      if (err === 0) {
        st.addNick = "";
        ctl.say(`Permintaan teman dikirim ke ${nick}.`, true);
      } else if (err === FriendErr.ALREADY) {
        ctl.say(`${nick} sudah ada di daftar teman.`, true);
      } else if (err === FriendErr.SELF) {
        ctl.say("Tidak bisa menambahkan diri sendiri.", true);
      } else {
        ctl.say(`Pemain "${nick}" tidak ditemukan atau tidak online.`, true);
      }
      ctl.draw();
    };

    const listBox = left.querySelector<HTMLElement>("#nfr-list")!;
    if (!friendList.list.length) {
      listBox.innerHTML = `<div style="padding:20px;text-align:center;color:var(--neon-muted);">Daftar teman masih kosong.</div>`;
    } else {
      friendList.list.forEach((f, idx) => {
        if (!f) return;
        const cs = crossState(f.status);
        const info = friendStatusLabel(f.status);
        const row = document.createElement("div");
        row.className = "neon-item-card";
        row.style.cssText += "padding:10px 12px;gap:6px;";
        row.innerHTML = `
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;">
            <div>
              <strong style="color:#fff;">${esc(f.nick)}</strong>
              <div style="font-size:12px;color:${info.color};font-weight:700;">${info.label}</div>
            </div>
            <div style="display:flex;gap:6px;flex-wrap:wrap;">
              ${cs === CrossState.RECEIVED ? `<button type="button" class="neon-btn neon-btn-cyan neon-btn-sm" data-acc="${idx}" style="min-height:30px;">Terima</button>` : ""}
              ${cs === CrossState.ROOM ? `<button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" data-vis="${f.status}" style="min-height:30px;">Gabung</button>` : ""}
              ${cs === CrossState.ONLINE || cs === CrossState.LOBBY ? `<button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" data-inv="${esc(f.nick)}" style="min-height:30px;">Undang</button>` : ""}
              <button type="button" class="neon-btn neon-btn-danger neon-btn-sm" data-del="${idx}" style="min-height:30px;">Hapus</button>
            </div>
          </div>`;

        row.querySelector<HTMLButtonElement>("[data-acc]")?.addEventListener("click", async () => {
          const conn = chat.connection;
          if (!conn) return;
          await acceptFriend(conn, idx);
          ctl.draw();
        });
        row.querySelector<HTMLButtonElement>("[data-vis]")?.addEventListener("click", () => {
          onClose();
          ctl.visitRoom(f.status);
        });
        row.querySelector<HTMLButtonElement>("[data-inv]")?.addEventListener("click", () => {
          onInviteNick(f.nick);
        });
        row.querySelector<HTMLButtonElement>("[data-del]")?.addEventListener("click", async () => {
          const conn = chat.connection;
          if (!conn) return;
          await deleteFriend(conn, idx);
          ctl.draw();
        });
        listBox.appendChild(row);
      });
    }
  } else {
    // Notes & Gifts Tab
    left.innerHTML = `
      <div style="display:flex;justify-content:space-between;align-items:center;">
        <strong style="font-size:14px;color:#fff;">Kotak Masuk (${noteList.list.length})</strong>
        <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" id="nnt-compose">${st.composingNote ? "Tutup Form" : "✉ Tulis Pesan"}</button>
      </div>
      <div id="nnt-area" style="flex:1;overflow-y:auto;display:flex;flex-direction:column;gap:8px;"></div>`;

    left.querySelector<HTMLButtonElement>("#nnt-compose")!.onclick = () => {
      st.composingNote = !st.composingNote;
      ctl.draw();
    };

    const area = left.querySelector<HTMLElement>("#nnt-area")!;
    if (st.composingNote) {
      area.innerHTML = `
        <div class="neon-field">
          <label class="neon-label">Penerima (Nickname)</label>
          <input class="neon-input" id="nnt-to" maxlength="16" value="${esc(st.noteTo)}" placeholder="Nickname tujuan..." />
        </div>
        <div class="neon-field">
          <label class="neon-label">Isi Pesan</label>
          <textarea class="neon-textarea" id="nnt-body" maxlength="240" placeholder="Tulis pesan...">${esc(st.noteText)}</textarea>
        </div>
        <button type="button" class="neon-btn neon-btn-primary" id="nnt-send">Kirim Pesan</button>`;
      const toInp = area.querySelector<HTMLInputElement>("#nnt-to")!;
      const bodyInp = area.querySelector<HTMLTextAreaElement>("#nnt-body")!;
      toInp.oninput = () => { st.noteTo = toInp.value; };
      bodyInp.oninput = () => { st.noteText = bodyInp.value; };
      toInp.onkeydown = (e) => e.stopPropagation();
      bodyInp.onkeydown = (e) => e.stopPropagation();
      area.querySelector<HTMLButtonElement>("#nnt-send")!.onclick = async () => {
        const conn = chat.connection;
        if (!conn || !st.noteTo.trim() || !st.noteText.trim()) return;
        const err = await sendNote(conn, st.noteTo.trim(), st.noteText.trim());
        if (err === 0) {
          st.composingNote = false;
          st.noteTo = "";
          st.noteText = "";
          ctl.say("Pesan berhasil dikirim!", true);
        } else {
          ctl.say("Gagal mengirim pesan.", true);
        }
        ctl.draw();
      };
    } else {
      const notes = newestFirst(noteList.list);
      if (!notes.length) {
        area.innerHTML = `<div style="padding:20px;text-align:center;color:var(--neon-muted);">Kotak masuk kosong.</div>`;
      } else {
        for (const n of notes) {
          const isGift = n.type === NoteType.GIFT;
          const isClan = isClanAsk(n.type);
          let content = n.text;
          if (isGift) {
            const gid = giftGoodsId(n);
            const itemId = ctl.session?.shop.itemIdForGood(gid) ?? (gid >= 10_000_000 ? Math.floor(gid / 100) : gid);
            content = `🎁 Hadiah: ${itemName(itemId).name}`;
          } else if (isClan) {
            content = "Undangan bergabung ke Klan";
          }

          const card = document.createElement("div");
          card.className = "neon-item-card";
          card.style.padding = "10px 12px";
          card.innerHTML = `
            <div style="display:flex;justify-content:space-between;align-items:center;">
              <strong style="color:${n.state === NoteState.UNREAD ? "var(--neon-cyan)" : "#fff"};">${esc(n.sender)}</strong>
              <span style="font-size:11px;color:var(--neon-muted);">${n.days} hari</span>
            </div>
            <div style="font-size:13px;color:#E2E8F0;">${esc(content)}</div>
            <div style="display:flex;gap:6px;margin-top:4px;flex-wrap:wrap;">
              ${isGift ? `<button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-claim="${n.id}" style="min-height:30px;">Ambil Hadiah</button>` : ""}
              ${isClan && n.state === NoteState.UNREAD ? `
                <button type="button" class="neon-btn neon-btn-cyan neon-btn-sm" data-cacc="${n.id}" style="min-height:30px;">Terima</button>
                <button type="button" class="neon-btn neon-btn-danger neon-btn-sm" data-crej="${n.id}" style="min-height:30px;">Tolak</button>` : ""}
              ${!isGift ? `<button type="button" class="neon-btn neon-btn-sm" data-ndel="${n.id}" style="min-height:30px;">Hapus</button>` : ""}
            </div>`;

          card.onclick = () => {
            if (readsOnPick(n.type) && n.state === NoteState.UNREAD && chat.connection) {
              readNotes(chat.connection, [n.id]);
              noteList.mark([n.id], NoteState.READ, READ_DAYS);
            }
          };
          card.querySelector<HTMLButtonElement>("[data-claim]")?.addEventListener("click", async (e) => {
            e.stopPropagation();
            if (!chat.connection) return;
            const code = await acceptGift(chat.connection, n.id);
            if (code === 1) {
              noteList.remove([n.id]);
              ctl.say("Hadiah berhasil diambil ke Inventaris!", true);
            } else ctl.say("Gagal mengambil hadiah.", true);
            ctl.draw();
          });
          card.querySelector<HTMLButtonElement>("[data-cacc]")?.addEventListener("click", async (e) => {
            e.stopPropagation();
            if (!chat.connection) return;
            await answerClanNote(chat.connection, n, true);
            noteList.mark([n.id], NoteState.READ, READ_DAYS);
            ctl.draw();
          });
          card.querySelector<HTMLButtonElement>("[data-crej]")?.addEventListener("click", async (e) => {
            e.stopPropagation();
            if (!chat.connection) return;
            await answerClanNote(chat.connection, n, false);
            noteList.mark([n.id], NoteState.READ, READ_DAYS);
            ctl.draw();
          });
          card.querySelector<HTMLButtonElement>("[data-ndel]")?.addEventListener("click", async (e) => {
            e.stopPropagation();
            if (!chat.connection) return;
            const err = await deleteNotes(chat.connection, [n.id]);
            if (err === 0) noteList.remove([n.id]);
            ctl.draw();
          });
          area.appendChild(card);
        }
      }
    }
  }

  // Right Column: Live Chat (Umum / Klan / Bisik)
  const right = document.createElement("div");
  right.style.cssText = "display:flex;flex-direction:column;gap:8px;min-height:320px;max-height:58vh;padding:12px;border-radius:8px;background:var(--neon-card);border:1px solid var(--neon-border);";

  const chatTabs = document.createElement("div");
  chatTabs.className = "neon-pills";
  for (const [t, lbl] of [["all", "Umum"], ["clan", "Klan"], ["whisper", "Bisik"]] as [ChatTab, string][]) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `neon-pill ${ctl.chatTab === t ? "active" : ""}`;
    b.style.minHeight = "32px";
    b.textContent = lbl;
    b.onclick = () => { st.chatTab = t; ctl.click("chat", CHAT_TABS[t]); };
    chatTabs.appendChild(b);
  }

  const chatLog = document.createElement("div");
  chatLog.className = "neon-chat-log";
  chatLog.style.flex = "1";
  for (const r of ctl.chatRows().slice(-40)) {
    const line = document.createElement("div");
    const [cr, cg, cb] = r.color;
    line.style.color = `rgb(${cr},${cg},${cb})`;
    line.textContent = r.text;
    chatLog.appendChild(line);
  }
  requestAnimationFrame(() => { chatLog.scrollTop = chatLog.scrollHeight; });

  const chatRow = document.createElement("div");
  chatRow.className = "neon-chat-input-row";
  const cInp = document.createElement("input");
  cInp.type = "text";
  cInp.className = "neon-input";
  cInp.style.minHeight = "40px";
  cInp.placeholder = "Tulis pesan...";
  cInp.value = st.chatDraft;
  cInp.oninput = () => { st.chatDraft = cInp.value; };
  const cBtn = document.createElement("button");
  cBtn.type = "button";
  cBtn.className = "neon-btn neon-btn-primary neon-btn-sm";
  cBtn.textContent = "Kirim";
  const send = () => {
    if (!cInp.value.trim()) return;
    if (ctl.submit("chat", cInp.value)) {
      st.chatDraft = "";
      cInp.value = "";
    }
  };
  cBtn.onclick = send;
  cInp.onkeydown = (e) => {
    e.stopPropagation();
    if (e.key === "Enter") send();
  };
  chatRow.append(cInp, cBtn);
  right.append(chatTabs, chatLog, chatRow);

  body.append(left, right);
  back.appendChild(modal);
  container.appendChild(back);
}
