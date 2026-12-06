import type { Lobby2017 } from "../../core/controller.ts";
import { TITLES, type TitleDef } from "../../core/titleData.ts";
import { emptyTitleState, hasTitle, titleDef, titleExplain, titleName, effectRows } from "../../core/titleLogic.ts";
import { MISSION_TABS, missionSet, setName, slotOfSet, tabSets, taskProgress, taskText, expText, goldText, buttonState } from "../../core/missionLogic.ts";
import { emptyMissionState } from "../../../net/missionClient.ts";
import { itemName } from "../../state/itemNames.ts";
import { badgeIconHtml, esc, expProgressInfo, fmtInt, paintClanMarkEl, rankDisplay, rankIconHtml, titleIconHtml } from "../helpers.ts";

let profileSection: "titles" | "info" | "mission" = "titles";
let savedTreeScrollTop = 0;

/** Koordinat asli 44 node Pohon Gelar Point Blank (UI_Project_Profile.json Designation_Tree_Slot1..44, indeks 1..44 = TitleDef.set). */
const TREE_COORDS: Readonly<Record<number, readonly [number, number]>> = {
  1: [121, 5], 2: [121, 44], 3: [121, 82], 4: [121, 120],
  5: [29, 168], 6: [104, 168], 7: [196, 168],
  8: [9, 221], 9: [46, 221], 10: [83, 221], 11: [121, 221], 12: [159, 221], 13: [237, 221], 14: [199, 221],
  15: [9, 261], 16: [46, 261], 17: [83, 261], 18: [121, 261], 19: [159, 261], 20: [237, 261], 21: [199, 261],
  22: [9, 300], 23: [46, 300], 24: [83, 300], 25: [121, 300], 26: [159, 300], 27: [237, 300], 28: [199, 300],
  29: [9, 341], 30: [83, 341], 31: [159, 341], 32: [206, 341],
  33: [23, 387], 34: [56, 387], 35: [94, 387], 36: [126, 387], 37: [173, 387], 38: [237, 387],
  39: [3, 425], 40: [78, 425], 41: [125, 425], 42: [158, 425], 43: [238, 425], 44: [206, 387],
};

const TREE_SCALE = 1.16;
const TREE_PAD_X = 12;
const TREE_PAD_Y = 12;
const TREE_NODE_SIZE = 38;
const TREE_CANVAS_W = Math.round(280 * TREE_SCALE + TREE_PAD_X * 2);
const TREE_CANVAS_H = Math.round(466 * TREE_SCALE + TREE_PAD_Y * 2);

function nodeXY(td: TitleDef): [number, number] {
  const raw = TREE_COORDS[td.set] ?? [121, 5];
  return [Math.round(raw[0] * TREE_SCALE + TREE_PAD_X), Math.round(raw[1] * TREE_SCALE + TREE_PAD_Y)];
}

const SVG_USER = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/></svg>`;
const SVG_STAR = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>`;
const SVG_CLIP = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 5H7a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2"/><rect x="9" y="3" width="6" height="4" rx="1"/><path d="M9 12h6M9 16h4"/></svg>`;

export function renderProfileView(container: HTMLElement, ctl: Lobby2017): void {
  if (ctl.profileTab === "mission") profileSection = "mission";
  else if (profileSection === "mission") profileSection = "titles";

  const chr = ctl.chrome();
  const st = ctl.titles?.state ?? emptyTitleState();
  const rec = ctl.player?.state.record?.season;
  const totalMatches = rec?.matches ?? ((rec?.wins ?? 0) + (rec?.loses ?? 0) + (rec?.draws ?? 0));
  const winRate = totalMatches > 0 ? Math.round(((rec?.wins ?? 0) / totalMatches) * 100) : 0;
  const kdVal = rec ? (rec.deaths > 0 ? (rec.kills / rec.deaths).toFixed(2) : rec.kills.toFixed(2)) : "0.00";
  const ownedCount = TITLES.reduce((acc, td) => acc + (hasTitle(st, td.id) ? 1 : 0), 0);

  const panel = document.createElement("div");
  panel.className = "neon-panel neon-scroll-panel neon-pbth-panel";

  // Top Header Bar (< Kembali | Profil) matching PB TH reference
  const head = document.createElement("div");
  head.className = "neon-pbth-head";
  head.innerHTML = `
    <div style="display:flex;align-items:center;gap:12px;">
      <button type="button" class="neon-btn neon-btn-sm" id="npr-back">&lsaquo; Kembali</button>
      <div class="neon-pbth-crumb"><span>Profil</span></div>
    </div>
    <div style="display:flex;align-items:center;gap:10px;font-size:12px;color:var(--neon-muted);">
      ${rankIconHtml(chr.rank, 18)}
      <strong style="color:#fff;">${esc(chr.nickname)}</strong>
      <span class="neon-num" style="color:var(--neon-cyan);">${ownedCount}/44 Gelar</span>
    </div>`;
  head.querySelector<HTMLButtonElement>("#npr-back")!.onclick = () => ctl.closeMenu();
  panel.appendChild(head);

  // Main PB TH Shell: Left Navigation Rail + Right Body
  const shell = document.createElement("div");
  shell.className = "neon-pbth-shell";

  const side = document.createElement("aside");
  side.className = "neon-pbth-side";

  const navBtns = document.createElement("div");
  navBtns.className = "neon-pbth-nav";
  const navItems: ["info" | "titles" | "mission", string, string][] = [
    ["info", SVG_USER, "Info pemain"],
    ["titles", SVG_STAR, "Gelar"],
    ["mission", SVG_CLIP, "Misi pribadi"],
  ];
  for (const [key, svg, label] of navItems) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `neon-pbth-nav-btn ${profileSection === key ? "active" : ""}`;
    b.innerHTML = `${svg}<span>${label}</span>`;
    b.onclick = () => {
      profileSection = key;
      if (key === "mission") {
        ctl.click("profile", "i3UIButton_MIM");
      } else if (ctl.profileTab === "mission") {
        ctl.click("profile", "i3UIButton0_MID");
      } else {
        ctl.draw();
      }
    };
    navBtns.appendChild(b);
  }
  side.appendChild(navBtns);

  // Set gelar & Badge Summary at bottom of left sidebar (matches PB TH reference)
  const equippedList = st.equiped
    .map((id, i) => ({ slot: i + 1, def: id ? titleDef(id) : undefined }))
    .filter((x) => !!x.def);
  const sideFoot = document.createElement("div");
  sideFoot.className = "neon-pbth-side-foot";
  sideFoot.innerHTML = `
    <div style="font-size:12px;font-weight:800;color:#EF4444;margin-bottom:4px;">Set gelar</div>
    ${equippedList.length
      ? equippedList.map((x) => `
          <div style="display:flex;align-items:center;gap:6px;font-size:11px;color:#E2E8F0;padding:2px 0;">
            ${titleIconHtml(x.def!.id, 18)}
            <span style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(titleName(x.def!))}</span>
          </div>`).join("")
      : `<div style="font-size:11px;color:var(--neon-muted);margin-bottom:6px;">Belum ada set</div>`}
    <div style="border-top:1px solid var(--neon-border);margin-top:8px;padding-top:8px;display:grid;grid-template-columns:1fr 1fr;gap:4px;font-size:11px;color:var(--neon-muted);">
      <span style="display:flex;align-items:center;gap:4px;" title="Ribbon">${badgeIconHtml(0, 14)}<strong class="neon-num" style="color:#fff;">${st.ribbon}</strong></span>
      <span style="display:flex;align-items:center;gap:4px;" title="Ensign">${badgeIconHtml(1, 14)}<strong class="neon-num" style="color:#fff;">${st.ensign}</strong></span>
      <span style="display:flex;align-items:center;gap:4px;" title="Medal">${badgeIconHtml(2, 14)}<strong class="neon-num" style="color:#fff;">${st.medal}</strong></span>
      <span style="display:flex;align-items:center;gap:4px;" title="Master Medal">${badgeIconHtml(3, 14)}<strong class="neon-num" style="color:var(--neon-cyan);">${st.master}</strong></span>
    </div>`;
  side.appendChild(sideFoot);

  const body = document.createElement("div");
  body.className = "neon-pbth-body";

  if (profileSection === "titles") {
    if (!ctl.profile.selected) {
      ctl.profile.selected = st.equiped.find((x) => x > 0) || TITLES[0].id;
    }

    const tLayout = document.createElement("div");
    tLayout.className = "neon-title-layout";

    // Center: Authentic Interactive PB Title Tree (44 nodes + SVG connectors)
    const treeBox = document.createElement("div");
    treeBox.className = "neon-title-tree-box";

    const treeCanvas = document.createElement("div");
    treeCanvas.className = "neon-title-tree-canvas";
    treeCanvas.style.width = `${TREE_CANVAS_W}px`;
    treeCanvas.style.height = `${TREE_CANVAS_H}px`;

    // Build SVG connector lines between prerequisite nodes
    const byId = new Map<number, TitleDef>(TITLES.map((t) => [t.id, t]));
    const paths: string[] = [];
    const half = TREE_NODE_SIZE / 2;
    for (const td of TITLES) {
      const [cx, cy] = nodeXY(td);
      const x2 = cx + half;
      const y2 = cy + half;
      for (const reqId of [td.req1, td.req2]) {
        if (!reqId) continue;
        const parent = byId.get(reqId);
        if (!parent) continue;
        const [px, py] = nodeXY(parent);
        const x1 = px + half;
        const y1 = py + half;
        const activeLink = hasTitle(st, td.id) && hasTitle(st, reqId);
        const stroke = activeLink ? "rgba(34, 229, 245, 0.55)" : "rgba(148, 163, 184, 0.22)";
        const midY = Math.round((y1 + y2) / 2);
        const d = x1 === x2 ? `M${x1} ${y1} L${x2} ${y2}` : `M${x1} ${y1} L${x1} ${midY} L${x2} ${midY} L${x2} ${y2}`;
        paths.push(`<path d="${d}" fill="none" stroke="${stroke}" stroke-width="${activeLink ? 2 : 1.5}"/>`);
      }
    }
    const svgEl = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svgEl.setAttribute("width", String(TREE_CANVAS_W));
    svgEl.setAttribute("height", String(TREE_CANVAS_H));
    svgEl.style.cssText = "position:absolute;inset:0;pointer-events:none;";
    svgEl.innerHTML = paths.join("");
    treeCanvas.appendChild(svgEl);

    for (const td of TITLES) {
      const [nx, ny] = nodeXY(td);
      const owned = hasTitle(st, td.id);
      const selected = ctl.profile.selected === td.id;
      const equipped = st.equiped.includes(td.id);
      const btn = document.createElement("button");
      btn.type = "button";
      btn.title = titleName(td);
      btn.className = `neon-title-node${owned ? " owned" : ""}${selected ? " selected" : ""}${equipped ? " equipped" : ""}`;
      btn.style.left = `${nx}px`;
      btn.style.top = `${ny}px`;
      btn.innerHTML = `${titleIconHtml(td.id, 30)}${equipped ? `<span class="neon-title-eq-dot">✓</span>` : ""}`;
      btn.onclick = () => ctl.click("hit", `node:${td.id}`);
      treeCanvas.appendChild(btn);
    }

    treeBox.appendChild(treeCanvas);
    treeBox.scrollTop = savedTreeScrollTop;
    treeBox.onscroll = () => { savedTreeScrollTop = treeBox.scrollTop; };

    // Right Column: 3 Slot Gelar Cards + Detail Info Card
    const rightCol = document.createElement("div");
    rightCol.className = "neon-title-right";

    const slotBar = document.createElement("div");
    slotBar.className = "neon-title-slots-row";
    for (let i = 0; i < 3; i++) {
      const unlocked = i < st.slots;
      const eqId = st.equiped[i] ?? 0;
      const def = eqId ? titleDef(eqId) : undefined;
      const active = ctl.profile.slotSel === i;
      const card = document.createElement("div");
      card.className = `neon-title-slot-card${active ? " active" : ""}${!unlocked ? " locked" : ""}`;
      card.innerHTML = `
        <div class="neon-title-slot-ico">${def ? titleIconHtml(def.id, 28) : `<span style="font-size:13px;color:var(--neon-dim);">${unlocked ? "○" : "🔒"}</span>`}</div>
        <div style="min-width:0;flex:1;">
          <div style="font-size:10px;color:var(--neon-muted);font-weight:700;">Slot gelar ${i + 1}</div>
          <div style="font-size:12px;font-weight:800;color:${def ? "#fff" : "var(--neon-dim)"};white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">
            ${!unlocked ? "Terkunci" : def ? esc(titleName(def)) : "Kosong"}
          </div>
        </div>
        ${eqId ? `<button type="button" class="neon-title-slot-x" data-rel="${i}" title="Lepas gelar">&times;</button>` : ""}`;
      card.querySelector<HTMLButtonElement>("[data-rel]")?.addEventListener("click", (e) => {
        e.stopPropagation();
        ctl.click("hit", `unequip${i}`);
      });
      if (unlocked) {
        card.onclick = () => ctl.click("hit", `slot${i}`);
        card.ondblclick = () => { if (eqId) ctl.click("hit", `unequip${i}`); };
      }
      slotBar.appendChild(card);
    }
    rightCol.appendChild(slotBar);

    const detail = document.createElement("div");
    detail.className = "neon-title-detail-card";
    const picked = titleDef(ctl.profile.selected);
    if (!picked) {
      detail.innerHTML = `<div style="color:var(--neon-muted);">Pilih salah satu Gelar dari pohon di sebelah kiri untuk melihat efek dan mengaktifkannya.</div>`;
    } else {
      const owned = hasTitle(st, picked.id);
      const equippedIdx = st.equiped.indexOf(picked.id);
      const equipped = equippedIdx >= 0;
      const fx = effectRows(picked, (id) => itemName(id).name);
      const slotNum = ctl.profile.slotSel >= 0 ? ctl.profile.slotSel + 1 : 1;
      const btnText = !owned ? "Ambil Gelar" : equipped ? "Lepas" : `Pasang ke Slot ${slotNum}`;

      const reqChips: string[] = [];
      const rankMet = chr.rank >= picked.rank;
      reqChips.push(`<span class="neon-req-chip ${rankMet ? "met" : "unmet"}">${rankIconHtml(picked.rank, 14)} ${esc(rankDisplay(picked.rank))}</span>`);
      for (const reqId of [picked.req1, picked.req2]) {
        if (!reqId) continue;
        const rd = titleDef(reqId);
        if (!rd) continue;
        const met = hasTitle(st, reqId);
        reqChips.push(`<span class="neon-req-chip ${met ? "met" : "unmet"}">Butuh ${esc(titleName(rd))}</span>`);
      }
      const badgeReqs: [0 | 1 | 2 | 3, string, number, number][] = [
        [0, "Ribbon", picked.ribbon, st.ribbon],
        [1, "Ensign", picked.ensign, st.ensign],
        [2, "Medal", picked.medal, st.medal],
        [3, "Master", picked.master, st.master],
      ];
      for (const [kind, lbl, need, have] of badgeReqs) {
        if (need <= 0) continue;
        reqChips.push(`<span class="neon-req-chip ${have >= need ? "met" : "unmet"}">${badgeIconHtml(kind, 13)} ${lbl} &times;${need}</span>`);
      }

      detail.innerHTML = `
        <div style="display:flex;flex-direction:column;gap:10px;min-height:0;overflow-y:auto;">
          <div style="display:flex;align-items:center;gap:12px;">
            <div style="width:52px;height:52px;border-radius:8px;background:rgba(7,12,16,0.75);border:1px solid var(--neon-border);display:flex;align-items:center;justify-content:center;flex-shrink:0;">
              ${titleIconHtml(picked.id, 42)}
            </div>
            <div style="min-width:0;flex:1;">
              <div style="font-size:17px;font-weight:900;color:#fff;">${esc(titleName(picked))}</div>
              <div style="font-size:12px;color:${equipped ? "#4ADE80" : owned ? "var(--neon-cyan)" : "var(--neon-muted)"};font-weight:700;">
                ${equipped ? `● Sedang dipakai (Slot ${equippedIdx + 1})` : owned ? "✓ Sudah dimiliki" : "Terkunci — lengkapi syarat di bawah"}
              </div>
            </div>
          </div>

          <div style="font-size:12px;color:var(--neon-muted);line-height:1.45;">
            ${esc(titleExplain(picked) || "Gelar tempur resmi Point Blank Neon.")}
          </div>

          <div class="neon-title-fx-box plus">
            <span class="neon-title-fx-sym">+</span>
            <span>${esc(fx.plus || "Tidak ada")}</span>
          </div>
          <div class="neon-title-fx-box minus">
            <span class="neon-title-fx-sym">&minus;</span>
            <span>${esc(fx.minus || "Tidak ada")}</span>
          </div>
          <div class="neon-title-fx-box add">
            <span class="neon-title-fx-sym">&#9733;</span>
            <span>${esc(fx.add || "Tidak ada")}</span>
          </div>

          <div>
            <div style="font-size:12px;font-weight:800;color:#EF4444;margin-bottom:6px;">Syarat</div>
            <div style="display:flex;flex-wrap:wrap;gap:6px;">${reqChips.join("")}</div>
          </div>
        </div>

        <button type="button" class="neon-btn ${equipped ? "neon-btn-danger" : "neon-btn-primary"}" id="npr-title-act" style="width:100%;" ${ctl.profile.busy ? "disabled" : ""}>
          ${ctl.profile.busy ? "Memproses..." : esc(btnText)}
        </button>`;
      detail.querySelector<HTMLButtonElement>("#npr-title-act")!.onclick = () => ctl.click("designation", "i3UIButtonConfirm");
    }
    rightCol.appendChild(detail);

    tLayout.append(treeBox, rightCol);
    body.appendChild(tLayout);
  } else if (profileSection === "info") {
    const pr = ctl.player?.state.profile;
    const expInfo = expProgressInfo(chr.expText, chr.rank);
    const infoWrap = document.createElement("div");
    infoWrap.style.cssText = "display:flex;flex-direction:column;gap:14px;";

    const hero = document.createElement("div");
    hero.className = "neon-clan-hero";
    hero.innerHTML = `
      <div style="display:flex;align-items:center;gap:14px;min-width:0;flex:1;">
        <div id="npr-info-clanmark"></div>
        <div style="min-width:0;flex:1;">
          <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
            ${rankIconHtml(chr.rank, 28)}
            <span style="font-size:20px;font-weight:900;color:#fff;">${esc(chr.nickname)}</span>
            ${chr.clan ? `<span class="neon-badge-ready">[${esc(chr.clan)}]</span>` : ""}
          </div>
          <div style="font-size:13px;font-weight:700;color:var(--neon-cyan);margin-top:2px;">${esc(rankDisplay(chr.rank))}</div>
          <div style="margin-top:6px;max-width:340px;">
            <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;font-size:12px;color:var(--neon-muted);margin-bottom:4px;" class="neon-num">
              <span>EXP <strong style="color:#fff;">${esc(expInfo.text)}</strong> (${esc(expInfo.pctLabel)})</span>
              <span>HS ${esc(chr.headshot || "0%")}</span>
            </div>
            <div class="neon-exp-bar"><div class="neon-exp-fill" style="width:${expInfo.pct}%;"></div></div>
          </div>
        </div>
      </div>
      <div class="neon-clan-metrics">
        <div class="neon-clan-metric-tile"><span>K/D</span><strong class="neon-num">${kdVal}</strong></div>
        <div class="neon-clan-metric-tile"><span>Win Rate</span><strong class="neon-num" style="color:var(--neon-cyan);">${winRate}%</strong></div>
        <div class="neon-clan-metric-tile"><span>Match</span><strong class="neon-num">${fmtInt(totalMatches)}</strong></div>
        <div class="neon-clan-metric-tile"><span>Gelar</span><strong class="neon-num" style="color:var(--neon-gold);">${ownedCount}/44</strong></div>
      </div>`;
    paintClanMarkEl(hero.querySelector<HTMLElement>("#npr-info-clanmark")!, pr?.clanId ? pr.clanLogo : null, 58, () => ctl.draw());
    infoWrap.appendChild(hero);

    const eqCard = document.createElement("div");
    eqCard.className = "neon-clan-text-box";
    eqCard.innerHTML = `
      <div style="font-size:13px;font-weight:800;color:var(--neon-cyan);margin-bottom:10px;">Gelar Aktif di Profil</div>
      <div class="neon-title-slots-row">
        ${[0, 1, 2].map((i) => {
          const id = st.equiped[i] ?? 0;
          const def = id ? titleDef(id) : undefined;
          const unlocked = i < st.slots;
          return `
            <div class="neon-title-slot-card">
              <div class="neon-title-slot-ico">${def ? titleIconHtml(def.id, 28) : `<span style="font-size:12px;color:var(--neon-dim);">${unlocked ? "○" : "🔒"}</span>`}</div>
              <div style="min-width:0;">
                <div style="font-size:10px;color:var(--neon-muted);">Slot ${i + 1}</div>
                <div style="font-size:12px;font-weight:800;color:${def ? "#fff" : "var(--neon-dim)"};">${!unlocked ? "Terkunci" : def ? esc(titleName(def)) : "Kosong"}</div>
              </div>
            </div>`;
        }).join("")}
      </div>`;
    infoWrap.appendChild(eqCard);

    body.appendChild(infoWrap);
  } else {
    // Misi Pribadi
    const mSt = ctl.missions?.state ?? emptyMissionState();
    const mWrap = document.createElement("div");
    mWrap.style.cssText = "display:flex;flex-direction:column;gap:12px;height:100%;min-height:0;";

    const subTabs = document.createElement("div");
    subTabs.className = "neon-pills";
    MISSION_TABS.forEach((t, idx) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `neon-pill ${ctl.mission.tab === idx ? "active" : ""}`;
      b.textContent = idx === 0 ? "Normal" : idx === 1 ? "Event" : `Set ${idx + 1}`;
      b.onclick = () => ctl.click("profile", t.btn);
      subTabs.appendChild(b);
    });
    mWrap.appendChild(subTabs);

    const sets = tabSets(mSt, ctl.mission.tab);
    const setGrid = document.createElement("div");
    setGrid.style.cssText = "display:grid;grid-template-columns:minmax(200px,34%) 1fr;gap:14px;flex:1;min-height:0;";

    const listCol = document.createElement("div");
    listCol.style.cssText = "display:flex;flex-direction:column;gap:6px;overflow-y:auto;";
    sets.forEach((setId, idx) => {
      const def = missionSet(setId);
      if (!def) return;
      const ownedSlot = slotOfSet(mSt, setId);
      const sel = ctl.mission.sel === setId;
      const item = document.createElement("button");
      item.type = "button";
      item.className = `neon-item-card ${sel ? "selected" : ""}`;
      item.style.cssText += "text-align:left;padding:10px;";
      item.innerHTML = `
        <div style="font-size:13px;font-weight:800;color:#fff;">${esc(setName(def))}</div>
        <div style="font-size:11px;color:${ownedSlot >= 0 ? "var(--neon-cyan)" : "var(--neon-muted)"};">${ownedSlot >= 0 ? "✓ Aktif / Dimiliki" : goldText(def.price)}</div>`;
      item.onclick = () => ctl.listSelect("msets", idx);
      listCol.appendChild(item);
    });

    const detCol = document.createElement("div");
    detCol.style.cssText = "padding:14px;border-radius:8px;background:var(--neon-card);border:1px solid var(--neon-border);display:flex;flex-direction:column;gap:10px;overflow-y:auto;";
    const curSet = missionSet(ctl.mission.sel);
    if (!curSet) {
      detCol.innerHTML = `<div style="color:var(--neon-muted);">Pilih kartu misi di sebelah kiri.</div>`;
    } else {
      const slotIdx = slotOfSet(mSt, curSet.id);
      const activeCard = slotIdx >= 0 ? mSt.slots[slotIdx].card : 0;
      const cardDef = curSet.cards[activeCard];
      const btns = buttonState(mSt, curSet.id);

      detCol.innerHTML = `
        <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap;">
          <strong style="font-size:15px;color:#fff;">${esc(setName(curSet))}</strong>
          <div style="display:flex;gap:8px;">
            ${btns.buy ? `<button type="button" class="neon-btn neon-btn-primary neon-btn-sm" id="nm-buy">Beli Kartu (${goldText(curSet.price)})</button>` : ""}
            ${btns.del ? `<button type="button" class="neon-btn neon-btn-danger neon-btn-sm" id="nm-del">Hapus</button>` : ""}
          </div>
        </div>
        <div style="display:flex;gap:6px;flex-wrap:wrap;" id="nm-cards"></div>
        <div id="nm-tasks" style="display:flex;flex-direction:column;gap:6px;"></div>`;

      detCol.querySelector<HTMLButtonElement>("#nm-buy")?.addEventListener("click", () => ctl.click("missioncard", "i3UIButton4_MIM"));
      detCol.querySelector<HTMLButtonElement>("#nm-del")?.addEventListener("click", () => ctl.click("missioncard", "i3UIButton5_MIM"));

      const cRow = detCol.querySelector<HTMLElement>("#nm-cards")!;
      for (let i = 0; i < curSet.cards.length; i++) {
        const b = document.createElement("button");
        b.type = "button";
        b.className = `neon-pill ${i === activeCard ? "active" : ""}`;
        b.textContent = `Kartu ${i + 1}`;
        b.onclick = () => ctl.click("hit", `mcard:${i}`);
        cRow.appendChild(b);
      }

      const tRow = detCol.querySelector<HTMLElement>("#nm-tasks")!;
      if (cardDef) {
        cardDef.tasks.forEach((tk, idx) => {
          const limit = tk[3];
          const prog = slotIdx >= 0 ? taskProgress(mSt, slotIdx, activeCard, idx, limit) : 0;
          const div = document.createElement("div");
          div.style.cssText = "padding:8px 10px;border-radius:6px;background:rgba(7,12,16,0.55);font-size:13px;display:flex;justify-content:space-between;gap:8px;";
          div.innerHTML = `<span>${esc(taskText(tk, prog, { nameOf: (id: number) => itemName(id).name }))}</span><strong class="neon-num" style="color:var(--neon-cyan);">${prog}/${limit}</strong>`;
          tRow.appendChild(div);
        });
        const reward = document.createElement("div");
        reward.style.cssText = "font-size:12px;color:var(--neon-gold);margin-top:4px;";
        reward.textContent = `Hadiah Kartu: ${expText(cardDef.exp)} · ${goldText(cardDef.gold)}`;
        tRow.appendChild(reward);
      }
    }

    setGrid.append(listCol, detCol);
    mWrap.appendChild(setGrid);

    if (ctl.mission.popup?.kind === "buy") {
      const mSet = missionSet(ctl.mission.popup.setId);
      const back = document.createElement("div");
      back.className = "neon-backdrop";
      back.innerHTML = `
        <div class="neon-modal" style="width:min(420px,94vw);">
          <div class="neon-modal-head"><h3 class="neon-modal-title">Konfirmasi Beli Kartu Misi</h3></div>
          <div class="neon-modal-body">
            <div>Beli paket kartu misi <strong>${esc(mSet ? setName(mSet) : "")}</strong> seharga <strong style="color:var(--neon-gold);">${mSet ? goldText(mSet.price) : ""}</strong>?</div>
          </div>
          <div class="neon-modal-foot">
            <button type="button" class="neon-btn" id="nmb-cancel">Batal</button>
            <button type="button" class="neon-btn neon-btn-primary" id="nmb-ok">Beli Sekarang</button>
          </div>
        </div>`;
      back.querySelector<HTMLButtonElement>("#nmb-cancel")!.onclick = () => ctl.click("mbuy", "i3UIButtonComposed313");
      back.querySelector<HTMLButtonElement>("#nmb-ok")!.onclick = () => ctl.click("mbuy", "i3UIButtonComposed310");
      container.appendChild(back);
    }

    body.appendChild(mWrap);
  }

  shell.append(side, body);
  panel.appendChild(shell);
  container.appendChild(panel);
}
