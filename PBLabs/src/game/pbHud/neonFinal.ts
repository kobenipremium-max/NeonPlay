import { sortedRows, type FinalData, type HudRow, type Team } from "./model.ts";

function esc(s: string): string {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" }[c] ?? c));
}

const fmtInt = (n: number): string => Math.trunc(n).toLocaleString("id-ID");

function finalRankHtml(rank: number | undefined): string {
  if (rank === undefined) return `<span class="pbnf-rk-ai">AI</span>`;
  const r = Math.max(0, Math.min(55, Math.trunc(rank)));
  const scale = 16 / 24;
  const bg = (256 * scale).toFixed(2);
  const x = ((r % 10) * 24 * scale).toFixed(2);
  const y = (Math.floor(r / 10) * 24 * scale).toFixed(2);
  return `<span class="pbnf-rk" style="background-position:-${x}px -${y}px;background-size:${bg}px ${bg}px;"></span>`;
}

const STYLE_ID = "pb-neon-final-style";

function ensureStyles(): void {
  if (document.getElementById(STYLE_ID)) return;
  const st = document.createElement("style");
  st.id = STYLE_ID;
  st.textContent = `
    .pbnf-wrap{position:absolute;inset:0;width:100%;height:100%;z-index:60;display:none;align-items:center;justify-content:center;padding:10px 14px;box-sizing:border-box;background:rgba(14,21,33,0.94);pointer-events:auto;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;color:#F1F5F9;user-select:none;}
    .pbnf-card{width:min(1040px,100%);max-height:100%;display:flex;flex-direction:column;gap:8px;min-height:0;}
    .pbnf-top{display:grid;grid-template-columns:1fr auto 1fr;align-items:center;gap:14px;padding:2px 8px;}
    .pbnf-side{display:flex;align-items:center;gap:12px;}
    .pbnf-side.red{justify-content:flex-end;background:linear-gradient(270deg,rgba(220,38,38,0.34),rgba(220,38,38,0) 72%);padding:4px 12px 4px 0;border-radius:6px;}
    .pbnf-side.blue{justify-content:flex-start;background:linear-gradient(90deg,rgba(2,132,199,0.34),rgba(2,132,199,0) 72%);padding:4px 0 4px 12px;border-radius:6px;}
    .pbnf-badge{display:inline-flex;align-items:center;justify-content:center;min-width:44px;height:36px;padding:0 10px;border-radius:6px;font-weight:900;font-size:15px;letter-spacing:0.06em;box-shadow:0 4px 14px rgba(0,0,0,0.45);}
    .pbnf-badge.red{background:linear-gradient(180deg,#dc2626,#7f1d1d);border:1px solid rgba(248,113,113,0.55);color:#fff;}
    .pbnf-badge.blue{background:linear-gradient(180deg,#0284c7,#0c4a6e);border:1px solid rgba(56,189,248,0.55);color:#fff;}
    .pbnf-score{font-size:34px;font-weight:900;line-height:1;font-variant-numeric:tabular-nums;color:#fff;text-shadow:0 2px 10px rgba(0,0,0,0.65);}
    .pbnf-mid{text-align:center;min-width:110px;}
    .pbnf-mode{font-size:14px;font-weight:800;color:#F8FAFC;line-height:1.15;}
    .pbnf-map{font-size:11.5px;color:#94A3B8;margin-top:2px;}
    .pbnf-reward-bar{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:0 2px;flex-wrap:wrap;}
    .pbnf-reward-card{display:inline-flex;align-items:center;gap:12px;padding:6px 12px;border-radius:6px;background:rgba(15,23,42,0.88);border:1px solid rgba(148,163,184,0.22);box-shadow:0 6px 18px rgba(0,0,0,0.35);}
    .pbnf-reward-lbl{font-size:10.5px;color:#94A3B8;line-height:1.1;}
    .pbnf-reward-exp{font-size:20px;font-weight:900;color:#F8FAFC;line-height:1.05;font-variant-numeric:tabular-nums;}
    .pbnf-reward-sub{display:flex;flex-direction:column;gap:1px;font-size:11.5px;font-weight:800;color:#4ADE80;font-variant-numeric:tabular-nums;padding-left:6px;border-left:1px solid rgba(148,163,184,0.2);}
    .pbnf-meta-pill{font-size:11.5px;color:#94A3B8;font-variant-numeric:tabular-nums;}
    .pbnf-boards{display:grid;grid-template-columns:1fr 1fr;gap:10px;min-height:0;flex:1;overflow-y:auto;}
    .pbnf-team{background:rgba(15,23,36,0.82);border:1px solid rgba(148,163,184,0.18);border-radius:6px;overflow:hidden;display:flex;flex-direction:column;}
    .pbnf-team.red{border-color:rgba(220,38,38,0.45);background:rgba(69,16,22,0.52);}
    .pbnf-team.blue{border-color:rgba(2,132,199,0.45);background:rgba(12,42,66,0.52);}
    .pbnf-tbl{width:100%;border-collapse:collapse;font-size:12px;}
    .pbnf-team.red .pbnf-tbl thead tr{background:#dc2626;}
    .pbnf-team.blue .pbnf-tbl thead tr{background:#0284c7;}
    .pbnf-tbl th{padding:6px 8px;text-align:left;color:#fff;font-size:11px;font-weight:800;letter-spacing:0.02em;white-space:nowrap;}
    .pbnf-tbl td{padding:5px 8px;border-bottom:1px solid rgba(255,255,255,0.06);color:#E2E8F0;font-variant-numeric:tabular-nums;white-space:nowrap;}
    .pbnf-tbl tbody tr:nth-child(even){background:rgba(255,255,255,0.03);}
    .pbnf-tbl th.num,.pbnf-tbl td.num{text-align:right;}
    .pbnf-tbl th.ord,.pbnf-tbl td.ord{width:22px;text-align:center;color:#CBD5E1;font-weight:700;}
    .pbnf-tbl tr.me{background:rgba(16,185,129,0.30)!important;box-shadow:inset 3px 0 0 #10B981;}
    .pbnf-tbl tr.me td{color:#fff;font-weight:800;}
    .pbnf-nick-cell{display:flex;align-items:center;gap:6px;}
    .pbnf-rk{display:inline-block;width:16px;height:16px;flex-shrink:0;background-image:url('/assets/ui/cross/atlas/interface_level_icon.png');background-repeat:no-repeat;}
    .pbnf-rk-ai{display:inline-flex;align-items:center;justify-content:center;width:16px;height:16px;flex-shrink:0;border-radius:3px;background:rgba(148,163,184,0.22);color:#CBD5E1;font-size:8.5px;font-weight:900;}
    .pbnf-foot{display:grid;grid-template-columns:1fr auto 1fr;align-items:center;gap:10px;padding:6px 10px;border-radius:6px;background:linear-gradient(90deg,rgba(220,38,38,0.88),rgba(185,28,28,0.94));border:1px solid rgba(248,113,113,0.45);box-shadow:0 8px 24px rgba(0,0,0,0.45);}
    .pbnf-foot.blue{background:linear-gradient(90deg,rgba(2,132,199,0.88),rgba(3,105,161,0.94));border-color:rgba(56,189,248,0.45);}
    .pbnf-foot.draw{background:linear-gradient(90deg,rgba(217,119,6,0.88),rgba(180,83,9,0.94));border-color:rgba(251,191,36,0.45);}
    .pbnf-foot-sub{font-size:12px;font-weight:700;color:rgba(255,255,255,0.9);}
    .pbnf-foot-title{text-align:center;font-size:16px;font-weight:900;letter-spacing:0.06em;text-transform:uppercase;color:#fff;line-height:1.15;}
    .pbnf-foot-act{display:flex;justify-content:flex-end;}
    .pbnf-btn{min-height:44px;padding:0 24px;border-radius:6px;border:1px solid rgba(255,255,255,0.28);background:#5B847E;color:#fff;font-size:13.5px;font-weight:800;cursor:pointer;font-variant-numeric:tabular-nums;box-shadow:0 4px 12px rgba(0,0,0,0.3);}
    .pbnf-btn:hover{background:#6C9992;}
    @media (max-height:520px),(max-width:960px){
      .pbnf-wrap{padding:6px 10px;}
      .pbnf-card{gap:5px;}
      .pbnf-top{gap:8px;padding:0 4px;}
      .pbnf-badge{min-width:34px;height:28px;padding:0 7px;font-size:12px;}
      .pbnf-score{font-size:24px;}
      .pbnf-mode{font-size:12px;}
      .pbnf-map{font-size:10px;}
      .pbnf-reward-card{padding:4px 9px;gap:8px;}
      .pbnf-reward-exp{font-size:15px;}
      .pbnf-reward-sub{font-size:10px;}
      .pbnf-meta-pill{font-size:10px;}
      .pbnf-boards{gap:6px;}
      .pbnf-tbl{font-size:11px;}
      .pbnf-tbl th{padding:4px 6px;font-size:10px;}
      .pbnf-tbl td{padding:3px 6px;}
      .pbnf-foot{padding:4px 8px;}
      .pbnf-foot-sub{font-size:10.5px;}
      .pbnf-foot-title{font-size:13px;}
      .pbnf-btn{min-height:36px;padding:0 16px;font-size:12px;}
    }
  `;
  document.head.appendChild(st);
}

export class NeonFinal {
  readonly root: HTMLDivElement;
  private redScoreEl: HTMLSpanElement;
  private blueScoreEl: HTMLSpanElement;
  private modeEl: HTMLDivElement;
  private mapEl: HTMLDivElement;
  private rewardCardEl: HTMLDivElement;
  private metaEl: HTMLDivElement;
  private redBody: HTMLTableSectionElement;
  private blueBody: HTMLTableSectionElement;
  private footEl: HTMLDivElement;
  private footSubEl: HTMLDivElement;
  private footTitleEl: HTMLDivElement;
  private okBtn: HTMLButtonElement;
  private lastKey = "";

  constructor(parent: HTMLElement, private onOk: () => void) {
    ensureStyles();
    this.root = document.createElement("div");
    this.root.className = "pbnf-wrap";
    this.root.innerHTML = `
      <div class="pbnf-card">
        <div class="pbnf-top">
          <div class="pbnf-side red">
            <span class="pbnf-badge red">FR</span>
            <span class="pbnf-score" id="pbnf-r-score">0</span>
          </div>
          <div class="pbnf-mid">
            <div class="pbnf-mode" id="pbnf-mode">Deathmatch</div>
            <div class="pbnf-map" id="pbnf-map"></div>
          </div>
          <div class="pbnf-side blue">
            <span class="pbnf-score" id="pbnf-b-score">0</span>
            <span class="pbnf-badge blue">CT</span>
          </div>
        </div>
        <div class="pbnf-reward-bar">
          <div class="pbnf-reward-card" id="pbnf-rewards"></div>
          <div class="pbnf-meta-pill" id="pbnf-meta"></div>
        </div>
        <div class="pbnf-boards">
          <div class="pbnf-team red">
            <table class="pbnf-tbl">
              <thead><tr><th class="ord">#</th><th>Nickname</th><th class="num">K / A / D</th><th class="num">HS</th><th class="num">Damage</th></tr></thead>
              <tbody id="pbnf-r-body"></tbody>
            </table>
          </div>
          <div class="pbnf-team blue">
            <table class="pbnf-tbl">
              <thead><tr><th class="ord">#</th><th>Nickname</th><th class="num">K / A / D</th><th class="num">HS</th><th class="num">Damage</th></tr></thead>
              <tbody id="pbnf-b-body"></tbody>
            </table>
          </div>
        </div>
        <div class="pbnf-foot" id="pbnf-foot">
          <div class="pbnf-foot-sub" id="pbnf-foot-sub"></div>
          <div class="pbnf-foot-title" id="pbnf-title">HASIL MATCH</div>
          <div class="pbnf-foot-act"><button type="button" class="pbnf-btn" id="pbnf-ok">Keluar (30)</button></div>
        </div>
      </div>`;
    parent.appendChild(this.root);

    this.redScoreEl = this.root.querySelector<HTMLSpanElement>("#pbnf-r-score")!;
    this.blueScoreEl = this.root.querySelector<HTMLSpanElement>("#pbnf-b-score")!;
    this.modeEl = this.root.querySelector<HTMLDivElement>("#pbnf-mode")!;
    this.mapEl = this.root.querySelector<HTMLDivElement>("#pbnf-map")!;
    this.rewardCardEl = this.root.querySelector<HTMLDivElement>("#pbnf-rewards")!;
    this.metaEl = this.root.querySelector<HTMLDivElement>("#pbnf-meta")!;
    this.redBody = this.root.querySelector<HTMLTableSectionElement>("#pbnf-r-body")!;
    this.blueBody = this.root.querySelector<HTMLTableSectionElement>("#pbnf-b-body")!;
    this.footEl = this.root.querySelector<HTMLDivElement>("#pbnf-foot")!;
    this.footSubEl = this.root.querySelector<HTMLDivElement>("#pbnf-foot-sub")!;
    this.footTitleEl = this.root.querySelector<HTMLDivElement>("#pbnf-title")!;
    this.okBtn = this.root.querySelector<HTMLButtonElement>("#pbnf-ok")!;
    this.okBtn.onclick = () => this.onOk();
  }

  show(on: boolean): void {
    this.root.style.display = on ? "flex" : "none";
  }

  render(f: FinalData, rows: HudRow[]): void {
    const leaveSec = Math.max(0, Math.ceil(f.leaveIn));
    const key = JSON.stringify([f.winner, f.red, f.blue, f.mapName, f.modeName, f.slotExp, f.slotGold, leaveSec, rows]);
    if (key === this.lastKey) return;
    this.lastKey = key;

    const local = rows.find((r) => r.local);
    const myTeam = local?.team;
    const headline = f.winner === 0 ? "MENANG MERAH" : f.winner === 1 ? "MENANG BIRU" : "SERI";
    const fCls = f.winner === 0 ? "" : f.winner === 1 ? " blue" : " draw";
    const sub = f.winner === null
      ? "Pertandingan Seri"
      : myTeam !== undefined
        ? (f.winner === myTeam ? "Tim Kamu Menang" : "Tim Kamu Kalah")
        : "";

    this.redScoreEl.textContent = String(f.red);
    this.blueScoreEl.textContent = String(f.blue);
    this.modeEl.textContent = f.modeName || "Deathmatch";
    this.mapEl.textContent = f.mapName || "";

    const exp = local?.slot !== undefined ? f.slotExp?.[local.slot] ?? 0 : 0;
    const gold = local?.slot !== undefined ? f.slotGold?.[local.slot] ?? 0 : 0;
    this.rewardCardEl.innerHTML = `
      ${finalRankHtml(local?.rank)}
      <div>
        <div class="pbnf-reward-lbl">EXP / Poin Pertandingan</div>
        <div class="pbnf-reward-exp">+${fmtInt(exp)}</div>
      </div>
      <div class="pbnf-reward-sub">
        <span>+${fmtInt(gold)} Gold</span>
      </div>`;
    this.metaEl.textContent = `Otomatis keluar dalam ${leaveSec}d`;

    const fillTeam = (tbody: HTMLTableSectionElement, team: Team) => {
      const list = sortedRows(rows, team);
      tbody.innerHTML = "";
      list.forEach((row, idx) => {
        const tr = document.createElement("tr");
        if (row.local) tr.className = "me";
        const dmg = Math.round(row.damage ?? 0);
        tr.innerHTML = `
          <td class="ord">${idx + 1}</td>
          <td><div class="pbnf-nick-cell">${finalRankHtml(row.rank)}<span>${esc(row.name)}</span></div></td>
          <td class="num">${row.kills} / ${row.assists ?? 0} / ${row.deaths}</td>
          <td class="num">${row.headshots}</td>
          <td class="num">${fmtInt(dmg)}</td>`;
        tbody.appendChild(tr);
      });
      if (!list.length) {
        tbody.innerHTML = `<tr><td colspan="5" style="text-align:center;color:#94A3B8;padding:10px;">-</td></tr>`;
      }
    };

    fillTeam(this.redBody, 0);
    fillTeam(this.blueBody, 1);

    this.footEl.className = `pbnf-foot${fCls}`;
    this.footSubEl.textContent = sub;
    this.footTitleEl.textContent = headline;
    this.okBtn.textContent = `Keluar (${leaveSec})`;
  }
}
