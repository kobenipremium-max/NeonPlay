import { AI_ALLY_MAX, AI_COUNT_MAX, AI_LEVEL_MAX, isAiCreate, type CreateState, type Lobby2017 } from "../../core/controller.ts";
import { KILL_OPTS, KILLS, ROOM_MODES, ROUNDS, TIME_OPTS, TIMES_MIN, modeText } from "../../core/roomModes.ts";
import { mapPlayerLimit, peopleOptions } from "../../core/roomRules.ts";
import { esc, mapThumbUrl, MAP_FALLBACK_IMG } from "../helpers.ts";

export function renderCreateRoomModal(container: HTMLElement, ctl: Lobby2017): void {
  const cr = ctl.create;
  if (!cr) return;

  const back = document.createElement("div");
  back.className = "neon-backdrop";
  back.onclick = (e) => { if (e.target === back && !cr.busy) ctl.click("create", "i3UIButtonComposed30_LCR"); };

  const modal = document.createElement("div");
  modal.className = "neon-modal";
  modal.style.width = "min(860px, 96vw)";

  const md = ROOM_MODES[cr.mode];
  const isRounds = !!md.rounds;
  const isAi = isAiCreate(cr);
  const limit = mapPlayerLimit(cr.map?.mapId ?? 0, isRounds);
  const peopleChoices = peopleOptions(limit);

  modal.innerHTML = `
    <div class="neon-modal-head">
      <h2 class="neon-modal-title">${cr.edit ? "Pengaturan Room" : "Buat Room Baru"}</h2>
      <button type="button" class="neon-icon-btn" id="ncr-close" style="min-height:38px;">✕</button>
    </div>
    <div class="neon-modal-body" style="display:grid;grid-template-columns:minmax(220px,38%) 1fr;gap:18px;">
      <div style="display:flex;flex-direction:column;gap:10px;min-height:0;">
        <div class="neon-label">Pilih Map (${cr.maps.length} tersedia)</div>
        <div id="ncr-maps" style="display:flex;flex-direction:column;gap:8px;max-height:380px;overflow-y:auto;padding-right:4px;"></div>
      </div>

      <div style="display:flex;flex-direction:column;gap:12px;">
        <div class="neon-field">
          <label class="neon-label" for="ncr-name">Nama Room</label>
          <input class="neon-input" id="ncr-name" type="text" maxlength="23" value="${esc(cr.name)}" placeholder="Contoh: Neon Arena" />
        </div>

        <div class="neon-field">
          <label class="neon-label" for="ncr-mode">Mode Permainan</label>
          <select class="neon-select" id="ncr-mode"></select>
        </div>

        <div style="display:grid;grid-template-columns:repeat(3,1fr);gap:10px;" id="ncr-params"></div>

        <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px;">
          <div class="neon-field">
            <label class="neon-label">Password Room (Opsional, 4 digit)</label>
            <div style="display:flex;gap:8px;align-items:center;">
              <input type="checkbox" id="ncr-pwd-on" ${cr.passwordOn ? "checked" : ""} style="width:18px;height:18px;accent-color:var(--neon-cyan);" />
              <input class="neon-input" id="ncr-pwd" type="text" maxlength="4" ${cr.passwordOn ? "" : "disabled"} value="${esc(cr.password)}" placeholder="${cr.hadPassword ? "(Tetap)" : "1234"}" style="min-height:40px;" />
            </div>
          </div>

          <div class="neon-field">
            <label class="neon-label">Keseimbangan Tim</label>
            <select class="neon-select" id="ncr-bal" ${isAi ? "disabled" : ""} style="min-height:40px;">
              <option value="0" ${cr.balance === 0 ? "selected" : ""}>Tanpa Balance</option>
              <option value="1" ${cr.balance === 1 ? "selected" : ""}>Jumlah Pemain</option>
              <option value="2" ${cr.balance === 2 ? "selected" : ""}>Pangkat (Rank)</option>
            </select>
          </div>
        </div>

        <div style="display:flex;flex-wrap:wrap;gap:12px;padding:10px 12px;border-radius:8px;background:var(--neon-card);border:1px solid var(--neon-border);">
          <label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;font-size:13px;">
            <input type="checkbox" id="ncr-limit" ${cr.limitEnter ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Batasi Masuk Saat Main
          </label>
          <label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;font-size:13px;">
            <input type="checkbox" id="ncr-w-pri" ${cr.weapons.primary ? "checked" : ""} ${md.special || isAi ? "disabled" : ""} style="accent-color:var(--neon-cyan);" /> Utama
          </label>
          <label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;font-size:13px;">
            <input type="checkbox" id="ncr-w-sec" ${cr.weapons.secondary ? "checked" : ""} ${isAi ? "disabled" : ""} style="accent-color:var(--neon-cyan);" /> Pistol
          </label>
          <label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;font-size:13px;">
            <input type="checkbox" id="ncr-w-thr" ${cr.weapons.throw ? "checked" : ""} ${isAi ? "disabled" : ""} style="accent-color:var(--neon-cyan);" /> Granat
          </label>
        </div>
      </div>
    </div>
    <div class="neon-modal-foot">
      <button type="button" class="neon-btn" id="ncr-cancel">Batal</button>
      <button type="button" class="neon-btn neon-btn-primary" id="ncr-submit" ${cr.busy ? "disabled" : ""}>
        ${cr.busy ? "Memproses..." : cr.edit ? "Simpan Pengaturan" : "Buat Room"}
      </button>
    </div>`;

  // Map list cards
  const mapsBox = modal.querySelector<HTMLElement>("#ncr-maps")!;
  for (const m of cr.maps) {
    const active = cr.map?.mapId === m.mapId;
    const card = document.createElement("div");
    card.style.cssText = `position:relative;border-radius:8px;overflow:hidden;border:2px solid ${active ? "var(--neon-cyan)" : "var(--neon-border)"};cursor:pointer;height:76px;flex-shrink:0;background:#080E13;`;
    card.innerHTML = `
      <img src="${mapThumbUrl(m.mapId)}" alt="${esc(m.name)}" onerror="this.src='${MAP_FALLBACK_IMG}'" style="width:100%;height:100%;object-fit:cover;opacity:${active ? "1" : "0.72"};">
      <div style="position:absolute;inset:auto 0 0 0;padding:12px 10px 6px;background:linear-gradient(180deg,transparent,rgba(5,9,14,0.94));display:flex;justify-content:space-between;align-items:center;">
        <strong style="font-size:13px;color:#fff;">${esc(m.name)}</strong>
        ${active ? `<span style="color:var(--neon-cyan);font-size:12px;font-weight:900;">✓ Dipilih</span>` : ""}
      </div>`;
    card.onclick = () => { cr.map = m; ctl.draw(); };
    mapsBox.appendChild(card);
  }

  // Name input
  const nameInp = modal.querySelector<HTMLInputElement>("#ncr-name")!;
  nameInp.oninput = () => { cr.name = nameInp.value; };
  nameInp.onkeydown = (e) => e.stopPropagation();

  // Mode dropdown
  const modeSel = modal.querySelector<HTMLSelectElement>("#ncr-mode")!;
  for (const idx of cr.modeList) {
    const opt = document.createElement("option");
    opt.value = String(idx);
    opt.textContent = modeText(ROOM_MODES[idx]);
    if (idx === cr.mode) opt.selected = true;
    modeSel.appendChild(opt);
  }
  modeSel.onchange = () => { ctl.setMode(cr, Number(modeSel.value)); ctl.draw(); };

  // Params (Pemain, Target, Durasi OR AI Count, Ally Bots, AI Level)
  const paramsBox = modal.querySelector<HTMLElement>("#ncr-params")!;
  if (isAi) {
    paramsBox.innerHTML = `
      <div class="neon-field">
        <label class="neon-label">Bot Musuh</label>
        <select class="neon-select" id="ncr-ai-cnt"></select>
      </div>
      <div class="neon-field">
        <label class="neon-label">Bot Teman</label>
        <select class="neon-select" id="ncr-ai-ally"></select>
      </div>
      <div class="neon-field">
        <label class="neon-label">Level AI</label>
        <select class="neon-select" id="ncr-ai-lvl"></select>
      </div>`;
    const cSel = paramsBox.querySelector<HTMLSelectElement>("#ncr-ai-cnt")!;
    for (let i = 1; i <= AI_COUNT_MAX; i++) {
      cSel.add(new Option(`${i} Bot`, String(i), false, cr.botCount === i));
    }
    cSel.onchange = () => { cr.botCount = Number(cSel.value); ctl.draw(); };

    const aSel = paramsBox.querySelector<HTMLSelectElement>("#ncr-ai-ally")!;
    for (let i = 0; i <= AI_ALLY_MAX; i++) {
      aSel.add(new Option(`${i} Bot`, String(i), false, cr.botAllies === i));
    }
    aSel.onchange = () => { cr.botAllies = Number(aSel.value); ctl.draw(); };

    const lSel = paramsBox.querySelector<HTMLSelectElement>("#ncr-ai-lvl")!;
    for (let i = 1; i <= AI_LEVEL_MAX; i++) {
      lSel.add(new Option(`Lv. ${i}`, String(i), false, cr.aiLevel === i));
    }
    lSel.onchange = () => { cr.aiLevel = Number(lSel.value); ctl.draw(); };
  } else {
    paramsBox.innerHTML = `
      <div class="neon-field">
        <label class="neon-label">Pemain</label>
        <select class="neon-select" id="ncr-people"></select>
      </div>
      <div class="neon-field">
        <label class="neon-label">${isRounds ? "Target Ronde" : "Target Kill"}</label>
        <select class="neon-select" id="ncr-target"></select>
      </div>
      <div class="neon-field">
        <label class="neon-label">Durasi</label>
        <select class="neon-select" id="ncr-time"></select>
      </div>`;
    const pSel = paramsBox.querySelector<HTMLSelectElement>("#ncr-people")!;
    for (const n of peopleChoices) pSel.add(new Option(`${n} Pemain`, String(n), false, Math.min(cr.people, limit) === n));
    pSel.onchange = () => { cr.people = Number(pSel.value); ctl.draw(); };

    const tSel = paramsBox.querySelector<HTMLSelectElement>("#ncr-target")!;
    const kList = isRounds ? [0, 1, 2, 3, 4, 5] : KILL_OPTS;
    const curK = cr.killTime & 15;
    for (const k of kList) {
      const label = isRounds ? `${ROUNDS[k] ?? 3} Ronde` : `${KILLS[k] ?? 60} Kill`;
      tSel.add(new Option(label, String(k), false, curK === k));
    }
    tSel.onchange = () => { cr.killTime = (cr.killTime & 0xf0) | Number(tSel.value); ctl.draw(); };

    const mSel = paramsBox.querySelector<HTMLSelectElement>("#ncr-time")!;
    const mList = isRounds ? [0, 4, 5] : TIME_OPTS;
    const curT = (cr.killTime >> 4) & 15;
    for (const t of mList) {
      mSel.add(new Option(`${TIMES_MIN[t] ?? 10} menit`, String(t), false, curT === t));
    }
    mSel.onchange = () => { cr.killTime = (Number(mSel.value) << 4) | (cr.killTime & 15); ctl.draw(); };
  }

  // Password & checkboxes
  const pwdOn = modal.querySelector<HTMLInputElement>("#ncr-pwd-on")!;
  const pwdInp = modal.querySelector<HTMLInputElement>("#ncr-pwd")!;
  pwdOn.onchange = () => { cr.passwordOn = pwdOn.checked; if (!cr.passwordOn) cr.password = ""; ctl.draw(); };
  pwdInp.oninput = () => { cr.password = pwdInp.value.slice(0, 4); };
  pwdInp.onkeydown = (e) => e.stopPropagation();

  const balSel = modal.querySelector<HTMLSelectElement>("#ncr-bal")!;
  balSel.onchange = () => { cr.balance = Number(balSel.value); };

  modal.querySelector<HTMLInputElement>("#ncr-limit")!.onchange = (e) => {
    cr.limitEnter = (e.target as HTMLInputElement).checked;
  };
  modal.querySelector<HTMLInputElement>("#ncr-w-pri")!.onchange = () => ctl.click("hit", "chk:wMain");
  modal.querySelector<HTMLInputElement>("#ncr-w-sec")!.onchange = () => ctl.click("hit", "chk:wSub");
  modal.querySelector<HTMLInputElement>("#ncr-w-thr")!.onchange = () => ctl.click("hit", "chk:wThrow");

  const close = () => ctl.click("create", "i3UIButtonComposed30_LCR");
  modal.querySelector<HTMLButtonElement>("#ncr-close")!.onclick = close;
  modal.querySelector<HTMLButtonElement>("#ncr-cancel")!.onclick = close;
  modal.querySelector<HTMLButtonElement>("#ncr-submit")!.onclick = () => {
    if (!cr.map || cr.busy) return;
    if (cr.edit) ctl.applyRoomSettings(cr);
    else {
      cr.busy = true;
      ctl.draw();
      void ctl.openRoom("create");
    }
  };

  back.appendChild(modal);
  container.appendChild(back);
}
