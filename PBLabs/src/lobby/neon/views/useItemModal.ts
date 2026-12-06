// Clean Neon UI interactive modals for cosmetic & consumable 1052 items (PC & Mobile Neon shells).
import type { Lobby2017 } from "../../core/controller.ts";
import type { InventoryItem } from "../../types.ts";
import { itemName } from "../../state/itemNames.ts";
import { useEffectOf } from "../../state/singleEquip.ts";
import { CROSSHAIR_COLORS } from "../../../game/pbHud/layout.ts";
import { crosshairIndex, setCrosshairIndex } from "../../../gameplay/settings.ts";
import { NICK_COLORS } from "../../../game/battleChatModel.ts";
import { findUser } from "../../../net/friendClient.ts";
import { ClanClient } from "../../../net/clanClient.ts";
import {
  CLAN_MARK_BACK_IMAGE_COUNT,
  CLAN_MARK_COLOR_COUNT,
  CLAN_MARK_DEFAULT,
  CLAN_MARK_SHAPE_IMAGE_COUNT,
  CLAN_MARK_USER_COLORS,
  decodeClanMark,
  drawClanMark,
  encodeClanMark,
  type ClanMarkParts,
} from "../../clanMark.ts";
import { markAtlas } from "../../screensCross/clanMarkView.ts";
import { MARK_DEFAULT } from "../../screensCross/clanMarkPicker.ts";
import { inspectorText } from "../../screensCross/itemEffectPopups.ts";
import { esc } from "../helpers.ts";

const INTERACTIVE_EFFECTS = new Set([
  1600005, // Clan Name Color
  1600006, // Nickname Color
  1600009, // Fake Rank
  1600010, // Fake/Temporary Nickname
  1600014, // Crosshair Color
  1600047, // Nickname Change
  1600051, // Change Clan Name
  1600052, // Change Clan Mark
  1600085, // PB Inspector
  1600186, // Event Fake Nick
  1600187, // Muzzle Flash Color
  1600205, // Nickname Border Color
]);

export function isInteractiveUseItem(itemId: number): boolean {
  return INTERACTIVE_EFFECTS.has(useEffectOf(itemId));
}

const MODAL_CSS = `
.pbuse-backdrop{position:fixed;inset:0;z-index:130;background:rgba(4,7,12,0.8);display:flex;align-items:center;justify-content:center;padding:16px;}
.pbuse-card{width:min(460px,95vw);max-height:90vh;overflow-y:auto;background:#0f1724;border:1px solid rgba(34,211,238,0.38);border-radius:12px;color:#f1f5f9;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;box-shadow:0 24px 60px rgba(0,0,0,0.75);display:flex;flex-direction:column;}
.pbuse-head{padding:14px 18px;background:#090e17;border-bottom:1px solid rgba(255,255,255,0.08);display:flex;align-items:center;justify-content:space-between;gap:12px;}
.pbuse-title{font-size:17px;font-weight:800;color:#fff;margin:0;}
.pbuse-body{padding:16px 18px;display:flex;flex-direction:column;gap:12px;font-size:14px;line-height:1.45;}
.pbuse-label{font-size:14px;font-weight:700;color:#cbd5e1;display:block;margin-bottom:6px;}
.pbuse-input,.pbuse-select{width:100%;box-sizing:border-box;min-height:44px;padding:8px 12px;border-radius:8px;border:1px solid rgba(255,255,255,0.18);background:#090e17;color:#f8fafc;font-size:15px;}
.pbuse-input:focus,.pbuse-select:focus{outline:2px solid #22d3ee;border-color:#22d3ee;}
.pbuse-swatches{display:flex;flex-wrap:wrap;gap:10px;}
.pbuse-swatch{width:44px;height:44px;border-radius:8px;border:2px solid rgba(255,255,255,0.2);cursor:pointer;position:relative;}
.pbuse-swatch.sel{border-color:#22d3ee;box-shadow:0 0 0 2px rgba(34,211,238,0.45);}
.pbuse-err{font-size:13.5px;color:#fca5a5;min-height:1.2em;font-weight:600;}
.pbuse-info{font-size:13.5px;color:#67e8f9;min-height:1.2em;font-weight:600;}
.pbuse-foot{padding:12px 18px;background:#090e17;border-top:1px solid rgba(255,255,255,0.08);display:flex;align-items:center;justify-content:flex-end;gap:10px;flex-wrap:wrap;}
.pbuse-btn{min-height:44px;padding:0 16px;border-radius:8px;border:1px solid rgba(255,255,255,0.18);background:#1b2636;color:#f1f5f9;font-size:14px;font-weight:700;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;}
.pbuse-btn:hover:not(:disabled){background:#243347;}
.pbuse-btn.primary{background:#0891b2;border-color:#22d3ee;color:#fff;}
.pbuse-btn.primary:hover:not(:disabled){background:#06b6d4;}
.pbuse-btn:disabled{opacity:0.55;cursor:not-allowed;}
`;

function ensureModalCss(): void {
  if (typeof document === "undefined" || document.getElementById("pbuse-modal-css")) return;
  const st = document.createElement("style");
  st.id = "pbuse-modal-css";
  st.textContent = MODAL_CSS;
  document.head.appendChild(st);
}

const hexCode = (code: number): string => `0x${(code >>> 0).toString(16)}`;

function createDialog(title: string): { back: HTMLDivElement; body: HTMLDivElement; foot: HTMLDivElement; close: () => void } {
  ensureModalCss();
  const back = document.createElement("div");
  back.className = "pbuse-backdrop";
  back.innerHTML = `
    <div class="pbuse-card" role="dialog" aria-modal="true">
      <div class="pbuse-head">
        <h3 class="pbuse-title">${esc(title)}</h3>
      </div>
      <div class="pbuse-body"></div>
      <div class="pbuse-foot"></div>
    </div>`;
  const body = back.querySelector<HTMLDivElement>(".pbuse-body")!;
  const foot = back.querySelector<HTMLDivElement>(".pbuse-foot")!;
  const close = () => back.remove();
  back.addEventListener("click", (e) => { if (e.target === back) close(); });
  document.body.appendChild(back);
  return { back, body, foot, close };
}

function openNameModal(ctl: Lobby2017, item: InventoryItem, eff: number): void {
  const s = ctl.session;
  if (!s) return;
  const label = itemName(item.itemId).name;
  const isClan = eff === 1600051;
  const isFake = eff === 1600010 || eff === 1600186;
  const pr = s.player.state.profile;
  const currentName = isClan ? (pr?.clanName ?? "-") : (pr?.nickname ?? "-");
  const fieldLabel = isClan ? "Nama Clan Baru" : isFake ? "Nickname Sementara Baru" : "Nickname Baru";

  const { body, foot, close } = createDialog(label);
  body.innerHTML = `
    <div>
      <div style="font-size:13px;color:#94a3b8;">Saat ini</div>
      <div style="font-size:15px;font-weight:700;color:#f8fafc;">${esc(currentName)}</div>
    </div>
    <div>
      <label class="pbuse-label" for="pbuse-name-inp">${esc(fieldLabel)}</label>
      <input id="pbuse-name-inp" class="pbuse-input" type="text" maxlength="16" placeholder="${isClan ? "1–16 karakter" : "4–16 karakter"}" />
    </div>
    <div class="pbuse-info" id="pbuse-msg"></div>`;

  const inp = body.querySelector<HTMLInputElement>("#pbuse-name-inp")!;
  const msg = body.querySelector<HTMLDivElement>("#pbuse-msg")!;
  inp.onkeydown = (e) => {
    e.stopPropagation();
    if (e.key === "Enter") saveBtn.click();
  };

  const cancelBtn = document.createElement("button");
  cancelBtn.type = "button";
  cancelBtn.className = "pbuse-btn";
  cancelBtn.textContent = "Batal";
  cancelBtn.onclick = close;

  const checkBtn = document.createElement("button");
  checkBtn.type = "button";
  checkBtn.className = "pbuse-btn";
  checkBtn.textContent = "Cek Ketersediaan";
  if (eff === 1600047) {
    checkBtn.onclick = async () => {
      const val = inp.value.trim();
      if (val.length < 4 || val.length > 16) {
        msg.className = "pbuse-err";
        msg.textContent = "Nickname harus 4–16 karakter.";
        return;
      }
      const conn = s.connection;
      if (!conn?.isOpen) {
        msg.className = "pbuse-err";
        msg.textContent = "Koneksi server terputus.";
        return;
      }
      checkBtn.disabled = true;
      try {
        const used = await findUser(conn, val);
        msg.className = used ? "pbuse-err" : "pbuse-info";
        msg.textContent = used ? "Nickname sudah dipakai atau tidak tersedia." : "Nickname tersedia dan bisa digunakan!";
      } catch {
        msg.className = "pbuse-err";
        msg.textContent = "Gagal memeriksa nickname ke server.";
      } finally {
        checkBtn.disabled = false;
      }
    };
  }

  const saveBtn = document.createElement("button");
  saveBtn.type = "button";
  saveBtn.className = "pbuse-btn primary";
  saveBtn.textContent = "Simpan Perubahan";
  saveBtn.onclick = async () => {
    const val = inp.value.trim();
    const minLen = isClan ? 1 : 4;
    if (val.length < minLen || val.length > 16) {
      msg.className = "pbuse-err";
      msg.textContent = `Masukkan ${minLen}–16 karakter.`;
      return;
    }
    if (eff === 1600047 && [...s.player.state.inventory.values()].some((x) => x.itemId === 1600010)) {
      msg.className = "pbuse-err";
      msg.textContent = "Nonaktifkan/habiskan item Fake Nickname terlebih dahulu.";
      return;
    }
    saveBtn.disabled = true;
    try {
      const code = await s.useItemText(item, val);
      if (code === 1) {
        if (isClan && pr) s.player.dispatch({ type: "profile", basic: { ...pr, clanName: val } });
        else if (!isClan && pr) s.player.dispatch({ type: "profile", basic: { ...pr, nickname: val } });
        close();
        ctl.say(`${label} berhasil diubah menjadi "${val}".`, true);
        ctl.draw();
      } else {
        msg.className = "pbuse-err";
        msg.textContent = code === 0x80000113
          ? "Nama tersebut sudah dipakai pemain/clan lain."
          : `Gagal menggunakan item (${hexCode(code)}).`;
      }
    } catch {
      msg.className = "pbuse-err";
      msg.textContent = "Gagal mengirim permintaan ke server.";
    } finally {
      saveBtn.disabled = false;
    }
  };

  if (eff === 1600047) foot.append(cancelBtn, checkBtn, saveBtn);
  else foot.append(cancelBtn, saveBtn);
  setTimeout(() => inp.focus(), 10);
}

function openColorModal(ctl: Lobby2017, item: InventoryItem, eff: number): void {
  const s = ctl.session;
  if (!s) return;
  const label = itemName(item.itemId).name;
  const isCrosshair = eff === 1600014;
  const pr = s.player.state.profile;
  const ii = s.player.state.invItem;

  const palette = isCrosshair
    ? CROSSHAIR_COLORS.map((c, idx) => ({ idx, css: `rgb(${c[0]},${c[1]},${c[2]})` }))
    : NICK_COLORS.slice(1).map((c, idx) => ({ idx: idx + 1, css: `rgb(${c[0]},${c[1]},${c[2]})` }));

  let picked = isCrosshair
    ? (crosshairIndex() ?? 0)
    : eff === 1600006
      ? (ii?.nickColor || 1)
      : eff === 1600005
        ? (pr?.clanNameColor || 1)
        : 1;
  if (!palette.some((p) => p.idx === picked)) picked = palette[0].idx;

  const { body, foot, close } = createDialog(label);
  body.innerHTML = `
    <div>
      <div class="pbuse-label">Pilih Warna</div>
      <div class="pbuse-swatches" id="pbuse-swatches"></div>
    </div>
    <div id="pbuse-preview" style="padding:10px 12px;border-radius:8px;background:#090e17;border:1px solid rgba(255,255,255,0.08);font-weight:800;font-size:15px;"></div>
    <div class="pbuse-err" id="pbuse-err"></div>`;

  const swWrap = body.querySelector<HTMLDivElement>("#pbuse-swatches")!;
  const preview = body.querySelector<HTMLDivElement>("#pbuse-preview")!;
  const errEl = body.querySelector<HTMLDivElement>("#pbuse-err")!;

  const renderPreview = () => {
    const cur = palette.find((p) => p.idx === picked) ?? palette[0];
    preview.style.color = cur.css;
    preview.textContent = isCrosshair
      ? `Pratinjau Crosshair #${cur.idx + 1}`
      : eff === 1600005
        ? (pr?.clanName || "Nama Clan")
        : eff === 1600187
          ? `Efek Kilatan Muzzle #${cur.idx}`
          : (pr?.nickname || "Nickname");
  };

  for (const p of palette) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `pbuse-swatch ${p.idx === picked ? "sel" : ""}`;
    b.style.background = p.css;
    b.ariaLabel = `Warna ${p.idx}`;
    b.onclick = () => {
      picked = p.idx;
      for (const el of swWrap.children) el.classList.remove("sel");
      b.classList.add("sel");
      renderPreview();
    };
    swWrap.appendChild(b);
  }
  renderPreview();

  const cancelBtn = document.createElement("button");
  cancelBtn.type = "button";
  cancelBtn.className = "pbuse-btn";
  cancelBtn.textContent = "Batal";
  cancelBtn.onclick = close;

  const saveBtn = document.createElement("button");
  saveBtn.type = "button";
  saveBtn.className = "pbuse-btn primary";
  saveBtn.textContent = "Terapkan";
  saveBtn.onclick = async () => {
    saveBtn.disabled = true;
    errEl.textContent = "";
    try {
      let code = 0;
      if (isCrosshair) {
        code = await s.useItemByte(item, picked);
        if (code === 1) setCrosshairIndex(picked);
      } else if (eff === 1600006) {
        code = await s.changeNickColor(item, picked);
      } else if (eff === 1600205) {
        code = await s.useItemByte(item, picked);
      } else {
        code = await s.useItemU32(item, picked);
      }
      if (code === 1) {
        close();
        ctl.say(`${label} berhasil diterapkan!`, true);
        ctl.draw();
      } else {
        errEl.textContent = eff === 1600005
          ? `Gagal mengubah warna clan (${hexCode(code)}). Pastikan kamu ketua clan.`
          : `Gagal menerapkan warna (${hexCode(code)}).`;
      }
    } catch {
      errEl.textContent = "Gagal mengirim permintaan ke server.";
    } finally {
      saveBtn.disabled = false;
    }
  };

  foot.append(cancelBtn, saveBtn);
}

function openFakeRankModal(ctl: Lobby2017, item: InventoryItem): void {
  const s = ctl.session;
  if (!s) return;
  const label = itemName(item.itemId).name;
  const myRank = s.player.state.profile?.rank ?? 0;
  const minRank = Math.max(0, myRank - 10);
  const maxRank = Math.min(50, myRank + 10);

  const { body, foot, close } = createDialog(label);
  body.innerHTML = `
    <div>
      <label class="pbuse-label" for="pbuse-rank-sel">Pilih Pangkat Samaran (${minRank}–${maxRank})</label>
      <select id="pbuse-rank-sel" class="pbuse-select"></select>
    </div>
    <div class="pbuse-err" id="pbuse-err"></div>`;

  const sel = body.querySelector<HTMLSelectElement>("#pbuse-rank-sel")!;
  const errEl = body.querySelector<HTMLDivElement>("#pbuse-err")!;
  for (let r = minRank; r <= maxRank; r++) {
    const o = document.createElement("option");
    o.value = String(r);
    o.textContent = `Rank ${r}${r === myRank ? " (Asli)" : ""}`;
    if (r === Math.min(maxRank, myRank + 1)) o.selected = true;
    sel.appendChild(o);
  }

  const cancelBtn = document.createElement("button");
  cancelBtn.type = "button";
  cancelBtn.className = "pbuse-btn";
  cancelBtn.textContent = "Batal";
  cancelBtn.onclick = close;

  const saveBtn = document.createElement("button");
  saveBtn.type = "button";
  saveBtn.className = "pbuse-btn primary";
  saveBtn.textContent = "Aktifkan Pangkat";
  saveBtn.onclick = async () => {
    saveBtn.disabled = true;
    errEl.textContent = "";
    try {
      const targetRank = Number(sel.value);
      const code = await s.useItemByte(item, targetRank);
      if (code === 1) {
        close();
        ctl.say(`Fake Rank diatur ke Rank ${targetRank}.`, true);
        ctl.draw();
      } else {
        errEl.textContent = `Gagal mengaktifkan Fake Rank (${hexCode(code)}).`;
      }
    } catch {
      errEl.textContent = "Gagal mengirim permintaan ke server.";
    } finally {
      saveBtn.disabled = false;
    }
  };

  foot.append(cancelBtn, saveBtn);
}

function openInspectorModal(ctl: Lobby2017, item: InventoryItem): void {
  const s = ctl.session;
  if (!s) return;
  const room = ctl.roomScreen?.room;
  if (!room) {
    ctl.say("PB Inspector hanya bisa digunakan saat berada di dalam Ready Room.", true);
    return;
  }
  const rows = room.slots.filter((x) => x.nick && x.state !== 1).map((x) => ({
    slot: x.slot,
    nick: x.nick,
    label: `Slot ${x.slot + 1} · ${x.nick}`,
  }));
  if (!rows.length) {
    ctl.say("Belum ada pemain lain di dalam room untuk diperiksa.", true);
    return;
  }

  const { body, foot, close } = createDialog(itemName(item.itemId).name);
  body.innerHTML = `
    <div>
      <label class="pbuse-label" for="pbuse-insp-sel">Pilih Pemain di Room</label>
      <select id="pbuse-insp-sel" class="pbuse-select"></select>
    </div>
    <div class="pbuse-err" id="pbuse-err"></div>`;

  const sel = body.querySelector<HTMLSelectElement>("#pbuse-insp-sel")!;
  const errEl = body.querySelector<HTMLDivElement>("#pbuse-err")!;
  for (const r of rows) {
    const o = document.createElement("option");
    o.value = String(r.slot);
    o.textContent = r.label;
    sel.appendChild(o);
  }

  const cancelBtn = document.createElement("button");
  cancelBtn.type = "button";
  cancelBtn.className = "pbuse-btn";
  cancelBtn.textContent = "Batal";
  cancelBtn.onclick = close;

  const inspectBtn = document.createElement("button");
  inspectBtn.type = "button";
  inspectBtn.className = "pbuse-btn primary";
  inspectBtn.textContent = "Periksa Perlengkapan";
  inspectBtn.onclick = async () => {
    inspectBtn.disabled = true;
    errEl.textContent = "";
    try {
      const slot = Number(sel.value);
      const target = rows.find((r) => r.slot === slot);
      const res = await s.inspect(item, slot);
      if (res.code === 1 && res.equip) {
        close();
        ctl.msg = {
          text: inspectorText(res.equip, target?.nick ?? `Slot ${slot + 1}`),
          onOk: () => {},
        };
        ctl.draw();
      } else {
        errEl.textContent = `Gagal memeriksa pemain (${hexCode(res.code)}).`;
      }
    } catch {
      errEl.textContent = "Gagal menghubungi server.";
    } finally {
      inspectBtn.disabled = false;
    }
  };

  foot.append(cancelBtn, inspectBtn);
}

function openClanMarkModal(ctl: Lobby2017, item: InventoryItem): void {
  const s = ctl.session;
  if (!s) return;
  const pr = s.player.state.profile;
  if (!pr?.clanId) {
    ctl.say("Kamu belum tergabung di dalam clan.", true);
    return;
  }

  const initial = decodeClanMark(pr.clanLogo ?? CLAN_MARK_DEFAULT) ?? { ...MARK_DEFAULT };
  const parts: ClanMarkParts = { ...initial };
  const { body, foot, close } = createDialog(itemName(item.itemId).name);

  body.innerHTML = `
    <div style="display:flex;align-items:center;gap:16px;">
      <canvas id="pbuse-cm-cv" width="84" height="84" style="width:84px;height:84px;border-radius:10px;background:#090e17;border:1px solid rgba(255,255,255,0.16);flex:none;"></canvas>
      <div style="flex:1;min-width:0;display:flex;flex-direction:column;gap:8px;">
        <div>
          <label class="pbuse-label" for="pbuse-cm-back">Bentuk Latar (1–${CLAN_MARK_BACK_IMAGE_COUNT})</label>
          <input id="pbuse-cm-back" class="pbuse-input" type="number" min="1" max="${CLAN_MARK_BACK_IMAGE_COUNT}" value="${parts.backImage}" />
        </div>
        <div>
          <label class="pbuse-label" for="pbuse-cm-shape">Bentuk Ikon (1–${CLAN_MARK_SHAPE_IMAGE_COUNT})</label>
          <input id="pbuse-cm-shape" class="pbuse-input" type="number" min="1" max="${CLAN_MARK_SHAPE_IMAGE_COUNT}" value="${parts.shapeImage}" />
        </div>
      </div>
    </div>
    <div>
      <div class="pbuse-label">Warna Latar</div>
      <div class="pbuse-swatches" id="pbuse-cm-bcols"></div>
    </div>
    <div>
      <div class="pbuse-label">Warna Ikon</div>
      <div class="pbuse-swatches" id="pbuse-cm-scols"></div>
    </div>
    <div class="pbuse-info" id="pbuse-cm-msg"></div>`;

  const cv = body.querySelector<HTMLCanvasElement>("#pbuse-cm-cv")!;
  const backInp = body.querySelector<HTMLInputElement>("#pbuse-cm-back")!;
  const shapeInp = body.querySelector<HTMLInputElement>("#pbuse-cm-shape")!;
  const bColsEl = body.querySelector<HTMLDivElement>("#pbuse-cm-bcols")!;
  const sColsEl = body.querySelector<HTMLDivElement>("#pbuse-cm-scols")!;
  const msgEl = body.querySelector<HTMLDivElement>("#pbuse-cm-msg")!;

  const repaint = () => {
    const g = cv.getContext("2d");
    const atlas = markAtlas(repaint);
    if (!g) return;
    g.clearRect(0, 0, cv.width, cv.height);
    if (!atlas) return;
    drawClanMark(g, encodeClanMark(parts), 4, 4, cv.width - 8, atlas);
  };
  repaint();

  backInp.oninput = () => {
    parts.backImage = Math.max(1, Math.min(CLAN_MARK_BACK_IMAGE_COUNT, Math.trunc(Number(backInp.value) || 1)));
    repaint();
  };
  shapeInp.oninput = () => {
    parts.shapeImage = Math.max(1, Math.min(CLAN_MARK_SHAPE_IMAGE_COUNT, Math.trunc(Number(shapeInp.value) || 1)));
    repaint();
  };

  const buildColorRow = (hostEl: HTMLElement, key: "backColor" | "shapeColor") => {
    for (let k = 1; k <= CLAN_MARK_COLOR_COUNT; k++) {
      const c = CLAN_MARK_USER_COLORS[k];
      const b = document.createElement("button");
      b.type = "button";
      b.className = `pbuse-swatch ${parts[key] === k ? "sel" : ""}`;
      b.style.background = `rgb(${c[0]},${c[1]},${c[2]})`;
      b.onclick = () => {
        parts[key] = k;
        for (const el of hostEl.children) el.classList.remove("sel");
        b.classList.add("sel");
        repaint();
      };
      hostEl.appendChild(b);
    }
  };
  buildColorRow(bColsEl, "backColor");
  buildColorRow(sColsEl, "shapeColor");

  const cancelBtn = document.createElement("button");
  cancelBtn.type = "button";
  cancelBtn.className = "pbuse-btn";
  cancelBtn.textContent = "Batal";
  cancelBtn.onclick = close;

  const checkBtn = document.createElement("button");
  checkBtn.type = "button";
  checkBtn.className = "pbuse-btn";
  checkBtn.textContent = "Cek Logo";
  checkBtn.onclick = async () => {
    const conn = s.connection;
    if (!conn?.isOpen) {
      msgEl.className = "pbuse-err";
      msgEl.textContent = "Koneksi server terputus.";
      return;
    }
    checkBtn.disabled = true;
    const c = new ClanClient(conn);
    try {
      const r = await c.checkMark(encodeClanMark(parts));
      msgEl.className = r.ok ? "pbuse-info" : "pbuse-err";
      msgEl.textContent = r.ok ? "Logo emblem tersedia!" : "Logo emblem sudah dipakai clan lain.";
    } catch {
      msgEl.className = "pbuse-err";
      msgEl.textContent = "Gagal memeriksa logo ke server.";
    } finally {
      c.dispose();
      checkBtn.disabled = false;
    }
  };

  const saveBtn = document.createElement("button");
  saveBtn.type = "button";
  saveBtn.className = "pbuse-btn primary";
  saveBtn.textContent = "Pasang Emblem";
  saveBtn.onclick = async () => {
    saveBtn.disabled = true;
    msgEl.textContent = "";
    const logo = encodeClanMark(parts);
    try {
      const code = await s.changeClanMark(item, logo);
      if (code === 1) {
        s.player.dispatch({ type: "profile", basic: { ...pr, clanLogo: logo } });
        close();
        ctl.say("Emblem Clan berhasil diganti!", true);
        ctl.draw();
      } else {
        msgEl.className = "pbuse-err";
        msgEl.textContent = `Gagal mengganti emblem (${hexCode(code)}). Pastikan kamu ketua clan & logo unik.`;
      }
    } catch {
      msgEl.className = "pbuse-err";
      msgEl.textContent = "Gagal mengirim permintaan ke server.";
    } finally {
      saveBtn.disabled = false;
    }
  };

  foot.append(cancelBtn, checkBtn, saveBtn);
}

/** Opens Neon modal for interactive cosmetic/1052 items; returns false for regular equip/1050 buff items. */
export function openNeonUseItemModal(ctl: Lobby2017, item: InventoryItem): boolean {
  const eff = useEffectOf(item.itemId);
  switch (eff) {
    case 1600047:
    case 1600010:
    case 1600186:
    case 1600051:
      openNameModal(ctl, item, eff);
      return true;
    case 1600014:
    case 1600006:
    case 1600005:
    case 1600205:
    case 1600187:
      openColorModal(ctl, item, eff);
      return true;
    case 1600009:
      openFakeRankModal(ctl, item);
      return true;
    case 1600085:
      openInspectorModal(ctl, item);
      return true;
    case 1600052:
      openClanMarkModal(ctl, item);
      return true;
    default:
      return false;
  }
}
