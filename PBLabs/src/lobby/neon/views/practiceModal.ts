import { AVAILABLE_MAPS, MAP_LABELS, type MapId } from "../../../config.ts";

const PREFERRED_MAPS = ["luxville", "nstation", "downtown", "crackdown", "blowcity", "burninghall"];

const STYLES = `
.pbprac-dialog:not([open]){display:none;}
.pbprac-dialog{width:min(480px,94vw);max-height:88vh;display:flex;flex-direction:column;padding:0;border:1px solid rgba(34,211,238,0.38);border-radius:12px;background:#0d141d;color:#f1f5f9;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;box-shadow:0 24px 64px rgba(0,0,0,0.8);overflow:hidden;}
.pbprac-dialog::backdrop{background:rgba(4,7,11,0.78);backdrop-filter:blur(4px);}
.pbprac-head{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:14px 18px;background:#080d14;border-bottom:1px solid rgba(255,255,255,0.08);}
.pbprac-title{font-size:17px;font-weight:800;color:#fff;}
.pbprac-body{padding:16px 18px;overflow-y:auto;display:flex;flex-direction:column;gap:14px;}
.pbprac-group{display:flex;flex-direction:column;gap:6px;}
.pbprac-label{font-size:13px;font-weight:700;color:#cbd5e1;}
.pbprac-select{min-height:44px;padding:0 12px;border-radius:8px;border:1px solid rgba(148,179,200,0.3);background:#080e16;color:#f8fafc;font-size:14px;font-weight:700;cursor:pointer;}
.pbprac-seg{display:flex;gap:8px;flex-wrap:wrap;}
.pbprac-chip{min-height:44px;flex:1 1 90px;padding:0 12px;border-radius:8px;border:1px solid rgba(148,179,200,0.26);background:#121b27;color:#cbd5e1;font-size:13.5px;font-weight:700;cursor:pointer;}
.pbprac-chip.on{border-color:#06b6d4;background:rgba(8,145,178,0.28);color:#fff;}
.pbprac-note{font-size:13px;color:#94a3b8;line-height:1.45;background:#121b27;border-radius:8px;padding:10px 12px;}
.pbprac-foot{display:flex;align-items:center;justify-content:space-between;gap:10px;padding:12px 18px;background:#080d14;border-top:1px solid rgba(255,255,255,0.08);}
.pbprac-btn{min-height:44px;padding:0 18px;border-radius:8px;border:1px solid rgba(255,255,255,0.16);background:#1b2636;color:#f1f5f9;font-size:14px;font-weight:700;cursor:pointer;}
.pbprac-btn.primary{background:#0891b2;border-color:#06b6d4;color:#fff;}
.pbprac-btn.primary:hover{background:#06b6d4;}
`;

function ensureStyles(): void {
  if (typeof document === "undefined" || document.getElementById("pbprac-css")) return;
  const st = document.createElement("style");
  st.id = "pbprac-css";
  st.textContent = STYLES;
  document.head.appendChild(st);
}

export function openPracticeModal(
  host: HTMLElement,
  onStart: (map: MapId, bots: { botCount: number; botSkill: number }) => void,
): void {
  ensureStyles();
  const available = PREFERRED_MAPS.filter((id) => AVAILABLE_MAPS.includes(id));
  const maps = available.length ? available : [...AVAILABLE_MAPS];

  let pickedMap: MapId = maps[0] ?? "nstation";
  let botCount = 8;
  let botSkill = 0.65;

  const dialog = document.createElement("dialog");
  dialog.className = "pbprac-dialog";
  dialog.setAttribute("aria-labelledby", "pbprac-title");
  dialog.innerHTML = `
    <header class="pbprac-head">
      <strong id="pbprac-title" class="pbprac-title">Latihan Aim Offline (0 Kuota)</strong>
      <button type="button" class="pbprac-btn" id="pbprac-close">Tutup</button>
    </header>
    <div class="pbprac-body">
      <div class="pbprac-note">Bermain lokal melawan bot tanpa koneksi server match — cocok untuk setel sensitivitas, gyro, dan pemanasan aim tanpa menghabiskan kuota data.</div>
      <div class="pbprac-group">
        <label class="pbprac-label" for="pbprac-map">Pilih Map Latihan</label>
        <select id="pbprac-map" class="pbprac-select"></select>
      </div>
      <div class="pbprac-group">
        <span class="pbprac-label">Jumlah Bot</span>
        <div class="pbprac-seg" id="pbprac-count"></div>
      </div>
      <div class="pbprac-group">
        <span class="pbprac-label">Tingkat Kesulitan Bot</span>
        <div class="pbprac-seg" id="pbprac-skill"></div>
      </div>
    </div>
    <footer class="pbprac-foot">
      <button type="button" class="pbprac-btn" id="pbprac-cancel">Batal</button>
      <button type="button" class="pbprac-btn primary" id="pbprac-start">Mulai Latihan Offline</button>
    </footer>`;

  const mapSelect = dialog.querySelector<HTMLSelectElement>("#pbprac-map")!;
  for (const id of maps) {
    const opt = document.createElement("option");
    opt.value = id;
    opt.textContent = MAP_LABELS[id] ?? id;
    mapSelect.appendChild(opt);
  }
  mapSelect.value = pickedMap;
  mapSelect.onchange = () => {
    pickedMap = mapSelect.value;
  };

  const countWrap = dialog.querySelector<HTMLElement>("#pbprac-count")!;
  const countBtns: HTMLButtonElement[] = [];
  for (const n of [4, 8, 12]) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `pbprac-chip${n === botCount ? " on" : ""}`;
    b.textContent = `${n} Bot`;
    b.onclick = () => {
      botCount = n;
      for (const x of countBtns) x.classList.toggle("on", x === b);
    };
    countBtns.push(b);
    countWrap.appendChild(b);
  }

  const skillWrap = dialog.querySelector<HTMLElement>("#pbprac-skill")!;
  const skillBtns: HTMLButtonElement[] = [];
  for (const [label, val] of [["Mudah", 0.35], ["Sedang", 0.65], ["Sulit", 0.9]] as const) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `pbprac-chip${val === botSkill ? " on" : ""}`;
    b.textContent = label;
    b.onclick = () => {
      botSkill = val;
      for (const x of skillBtns) x.classList.toggle("on", x === b);
    };
    skillBtns.push(b);
    skillWrap.appendChild(b);
  }

  const close = () => {
    if (dialog.open) dialog.close();
    dialog.remove();
  };
  dialog.querySelector<HTMLButtonElement>("#pbprac-close")!.onclick = close;
  dialog.querySelector<HTMLButtonElement>("#pbprac-cancel")!.onclick = close;
  dialog.addEventListener("close", close, { once: true });
  dialog.querySelector<HTMLButtonElement>("#pbprac-start")!.onclick = () => {
    const map = pickedMap;
    const bots = { botCount, botSkill };
    close();
    onStart(map, bots);
  };

  host.appendChild(dialog);
  dialog.showModal();
}
