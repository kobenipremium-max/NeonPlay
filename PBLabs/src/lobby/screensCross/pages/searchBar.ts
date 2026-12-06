import type { Lobby2017 } from "../../core/controller.ts";

const STYLE_ID = "pb-cross-search-style";

function ensureSearchCss(): void {
  if (document.getElementById(STYLE_ID)) return;
  const st = document.createElement("style");
  st.id = STYLE_ID;
  st.textContent = `
    .pbx-search{position:absolute;top:40px;right:12px;z-index:25;display:flex;align-items:center;gap:4px;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;}
    .pbx-search-inp{width:118px;height:24px;padding:0 7px;border-radius:4px;border:1px solid rgba(255,255,255,0.22);background:rgba(8,12,18,0.92);color:#f8fafc;font-size:11px;outline:none;box-sizing:border-box;}
    .pbx-search-inp:focus{border-color:#f5c451;}
    .pbx-search-btn{height:24px;padding:0 6px;border-radius:4px;border:1px solid rgba(255,255,255,0.2);background:rgba(17,24,39,0.9);color:#cbd5e1;font-size:10px;font-weight:800;cursor:pointer;}
    .pbx-search-btn.on{border-color:#f5c451;color:#f5c451;background:rgba(245,196,81,0.16);}
    .pbx-search-cnt{font-size:10px;color:#94a3b8;font-weight:700;padding:0 2px;white-space:nowrap;}
  `;
  document.head.appendChild(st);
}

export class CrossSearchBar {
  readonly el: HTMLDivElement;
  private inp: HTMLInputElement;
  private sortBtn: HTMLButtonElement;
  private resetBtn: HTMLButtonElement;
  private countEl: HTMLSpanElement;

  constructor(host: HTMLElement | undefined, private ctl: Lobby2017) {
    ensureSearchCss();
    this.el = document.createElement("div");
    this.el.className = "pbx-search";

    this.inp = document.createElement("input");
    this.inp.type = "search";
    this.inp.className = "pbx-search-inp";
    this.inp.placeholder = "Cari item...";
    for (const ev of ["keydown", "keyup", "keypress"]) {
      this.inp.addEventListener(ev, (e) => e.stopPropagation());
    }
    this.inp.addEventListener("input", () => {
      this.ctl.menu.search = this.inp.value;
      this.ctl.menu.top = 0;
      this.ctl.draw();
    });

    this.sortBtn = document.createElement("button");
    this.sortBtn.type = "button";
    this.sortBtn.className = "pbx-search-btn on";
    this.sortBtn.textContent = "A-Z";
    this.sortBtn.title = "Urutkan A–Z";
    this.sortBtn.onclick = (e) => {
      e.stopPropagation();
      this.ctl.menu.sortAZ = this.ctl.menu.sortAZ === false;
      this.ctl.menu.top = 0;
      this.ctl.draw();
    };

    this.resetBtn = document.createElement("button");
    this.resetBtn.type = "button";
    this.resetBtn.className = "pbx-search-btn";
    this.resetBtn.textContent = "Reset";
    this.resetBtn.onclick = (e) => {
      e.stopPropagation();
      this.ctl.menu.search = "";
      this.ctl.menu.top = 0;
      this.inp.value = "";
      this.ctl.draw();
    };

    this.countEl = document.createElement("span");
    this.countEl.className = "pbx-search-cnt";

    this.el.append(this.inp, this.sortBtn, this.resetBtn, this.countEl);
    host?.appendChild(this.el);
  }

  paint(visible: boolean, count: number): void {
    this.el.style.display = visible ? "flex" : "none";
    if (!visible) return;
    if (this.inp.value !== this.ctl.menu.search) this.inp.value = this.ctl.menu.search;
    const az = this.ctl.menu.sortAZ !== false;
    this.sortBtn.classList.toggle("on", az);
    this.resetBtn.style.display = this.ctl.menu.search ? "" : "none";
    this.countEl.textContent = `${count} item`;
  }
}
