// Fullscreen Mobile HUD, Analog & Gyroscope Layout Editor.
// Saves directly to localStorage ("pb.vkm.hud.v1") + server cloud sync (/api/private/hud-config).
import {
  DEFAULT_HIDDEN_HUD_IDS,
  DEFAULT_MOBILE_HUD_CONFIG,
  HUD_ITEM_SCALE_MAX,
  HUD_ITEM_SCALE_MIN,
  buildHudPresetConfig,
  cloneHiddenIds,
  cloneOffsets,
  cloneOpacities,
  cloneScales,
  getItemOpacity,
  getItemScale,
  isItemHidden,
  loadMobileHudConfig,
  saveMobileHudConfig,
  type GyroMode,
  type HudPreset,
  type HudStyle,
  type JoystickMode,
  type MobileHudConfig,
} from "../../game/mobileHudConfig.ts";
import {
  HUD_REFERENCE_HEIGHT,
  HUD_REFERENCE_WIDTH,
  MOBILE_HUD_CONTROLS as PREVIEW_ITEMS,
  mobileHudRect,
  mobileHudRects,
  readMobileHudViewport,
} from "../../game/mobileHudLayout.ts";
import { ICON, SLOT_ICONS } from "../../game/virtual-icons.ts";

const clamp = (v: number, min: number, max: number) => Math.max(min, Math.min(max, v));

type EditorTab = "style" | "fire" | "buttons" | "gyro";

function previewInnerHtml(id: string, fallbackLabel: string): string {
  switch (id) {
    case "menu": return ICON.menu;
    case "chat": return ICON.chat;
    case "score": return ICON.score;
    case "weap-menu": return ICON.weaponMenu;
    case "laser": return ICON.dualLaser;
    case "drop": return ICON.drop;
    case "fire":
    case "fire-left": return ICON.fire;
    case "aim": return ICON.aim;
    case "quick-scope":
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="7"/><path d="M12 2v4M12 18v4M2 12h4M18 12h4"/><path d="M13 8l-3 4h3l-2 4" stroke="#fbbf24"/></svg>';
    case "reload": return ICON.reload;
    case "jump": return ICON.jump;
    case "walk": return ICON.walk;
    case "crouch": return ICON.crouch;
    case "swap": return ICON.swap;
    case "action": return ICON.action;
    case "turn180":
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/><text x="12" y="15" text-anchor="middle" fill="currentColor" stroke="none" font-size="7" font-weight="700">180</text></svg>';
    case "ptt": return `${ICON.mic}<span class="pbhud-txt" style="margin-left:5px">PTT</span>`;
    case "weap-1": return `${SLOT_ICONS[0] ?? ICON.rifle}<span class="pbhud-badge">1</span>`;
    case "weap-2": return `${SLOT_ICONS[1] ?? ICON.pistol}<span class="pbhud-badge">2</span>`;
    case "weap-3": return `${SLOT_ICONS[2] ?? ICON.knife}<span class="pbhud-badge">3</span>`;
    case "weap-4": return `${SLOT_ICONS[3] ?? ICON.grenade}<span class="pbhud-badge">4</span>`;
    case "weap-5": return `${SLOT_ICONS[4] ?? ICON.special}<span class="pbhud-badge">5</span>`;
    case "weap-6": return `${SLOT_ICONS[5] ?? ICON.grenade}<span class="pbhud-badge">6</span>`;
    case "joy":
      return `<div class="pbhud-stick-ring"></div><span class="pbhud-joy-cap">JOYSTICK</span>`;
    default:
      return `<span class="pbhud-txt">${fallbackLabel}</span>`;
  }
}

const CSS = `
.pbhud-backdrop{position:fixed;inset:0;width:100%;height:100%;z-index:2147483645;background:#070C10;display:none;padding:0;margin:0;border:0;max-width:none;max-height:none;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;}
.pbhud-backdrop.open{display:block;}
.pbhud-modal{position:relative;width:100%;height:100%;overflow:hidden;color:#F1F5F9;}
.pbhud-stage{position:absolute;inset:0;width:100%;height:100%;background:radial-gradient(circle at 50% 45%,rgba(16,26,35,0.72),rgba(6,10,14,0.98)),repeating-linear-gradient(0deg,rgba(226,196,132,0.03) 0 1px,transparent 1px 36px),repeating-linear-gradient(90deg,rgba(226,196,132,0.03) 0 1px,transparent 1px 36px);overflow:hidden;touch-action:none;user-select:none;}
.pbhud-stage::before{content:"+";position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);color:rgba(255,255,255,0.34);font-size:26px;font-weight:300;pointer-events:none;}

.pbhud-node{position:absolute;display:flex;align-items:center;justify-content:center;text-align:center;color:#F8FAFC;border:2px solid rgba(226,196,132,0.8);background:radial-gradient(circle at 50% 40%,rgba(18,24,33,0.78),rgba(8,12,18,0.9));box-shadow:0 4px 14px rgba(0,0,0,0.48),inset 0 0 0 2px rgba(226,196,132,0.16);cursor:grab;touch-action:none;box-sizing:border-box;padding:4px;}
.pbhud-stage.neon .pbhud-node{border-color:rgba(148,179,200,0.62);box-shadow:0 3px 12px rgba(0,0,0,0.48);}
.pbhud-node svg{width:54%;height:54%;fill:none;stroke:currentColor;stroke-width:2.1;stroke-linecap:round;stroke-linejoin:round;pointer-events:none;}
.pbhud-node.circle{border-radius:50%;}
.pbhud-node.pill{border-radius:10px;}
.pbhud-node.fire{border-radius:50%;border:2.5px solid rgba(242,208,138,0.92);box-shadow:0 0 18px rgba(226,196,132,0.28),inset 0 0 0 2px rgba(226,196,132,0.2);}
.pbhud-stage.neon .pbhud-node.fire{border-color:#22E5F5;box-shadow:0 0 18px rgba(34,229,245,0.38);}
.pbhud-node.joy{border-radius:50%;border:2px solid rgba(110,231,183,0.8);background:rgba(8,12,18,0.58);box-shadow:inset 0 0 0 2px rgba(110,231,183,0.14);}
.pbhud-stick-ring{width:34%;height:34%;border-radius:50%;border:4px solid #fff;box-sizing:border-box;pointer-events:none;}
.pbhud-joy-cap{position:absolute;bottom:-18px;left:50%;transform:translateX(-50%);font-size:10px;font-weight:800;color:#6EE7B7;white-space:nowrap;pointer-events:none;letter-spacing:0.03em;}
.pbhud-badge{position:absolute;left:4px;top:2px;font-size:9px;font-weight:800;opacity:0.85;pointer-events:none;}
.pbhud-txt{font-size:10px;font-weight:800;pointer-events:none;}

.pbhud-node.hidden-dim{opacity:0.24 !important;border-style:dashed;}
.pbhud-node.overlap{border-style:dashed;border-color:#F59E0B;box-shadow:0 0 0 2px rgba(245,158,11,0.4);}
.pbhud-node.selected{border-style:solid;border-color:#3B82F6;box-shadow:0 0 0 2px rgba(59,130,246,0.55),0 0 18px rgba(59,130,246,0.5);z-index:9;}
.pbhud-node.dragging{cursor:grabbing;border-style:solid;border-color:#FF6B00;box-shadow:0 0 18px rgba(255,107,0,0.65);z-index:10;}

.pbhud-panel{position:absolute;top:6px;left:50%;transform:translateX(-50%);z-index:20;width:min(680px,calc(100vw - 16px));display:flex;flex-direction:column;background:rgba(13,21,30,0.93);backdrop-filter:blur(10px);border:1px solid rgba(148,179,200,0.28);border-radius:10px;box-shadow:0 14px 36px rgba(0,0,0,0.72);overflow:hidden;transition:opacity 0.12s;}
.pbhud-panel.bottom{top:auto;bottom:6px;}
.pbhud-panel.collapsed{width:auto;max-width:calc(100vw - 12px);}
.pbhud-panel.collapsed .pbhud-head{padding:5px 8px;border-bottom:0;}
.pbhud-panel.collapsed .pbhud-title{display:none;}
.pbhud-panel.collapsed .pbhud-body{display:none;}
.pbhud-panel.dragging-active{opacity:0;pointer-events:none;}

.pbhud-head{display:flex;align-items:center;justify-content:space-between;gap:8px;padding:7px 12px;background:rgba(8,14,21,0.92);border-bottom:1px solid rgba(148,179,200,0.16);flex-wrap:wrap;}
.pbhud-title{font-size:13px;font-weight:900;color:#F8FAFC;letter-spacing:0.02em;}
.pbhud-head-right{display:flex;align-items:center;gap:6px;flex-wrap:wrap;}
.pbhud-alerts{display:flex;flex-direction:column;}
.pbhud-body{padding:8px 12px 10px;display:flex;flex-direction:column;gap:8px;max-height:54vh;overflow-y:auto;}

.pbhud-tabs{display:flex;align-items:center;gap:6px;flex-wrap:wrap;}
.pbhud-tab{min-height:30px;padding:0 12px;border-radius:6px;border:1px solid rgba(148,179,200,0.22);background:#0F1923;color:#CBD5E1;font-size:12px;font-weight:800;cursor:pointer;}
.pbhud-tab.on{border-color:#2563EB;background:#1D4ED8;color:#fff;}

.pbhud-overlap-warn{margin:4px 8px 6px;padding:5px 9px;border-radius:6px;border:1px solid rgba(245,158,11,0.45);background:rgba(245,158,11,0.12);color:#FCD34D;font-size:11px;font-weight:700;display:none;}
.pbhud-status{margin:4px 8px 6px;padding:5px 9px;border-radius:6px;font-size:11px;font-weight:700;display:none;}
.pbhud-status.info{display:block;border:1px solid rgba(34,229,245,0.4);background:rgba(34,229,245,0.12);color:#A5F3FC;}
.pbhud-status.err{display:block;border:1px solid rgba(239,68,68,0.5);background:rgba(239,68,68,0.15);color:#FCA5A5;}

.pbhud-grid{display:flex;flex-direction:column;gap:7px;}
.pbhud-fline{display:flex;align-items:center;gap:12px;flex-wrap:wrap;}
.pbhud-field{display:flex;align-items:center;gap:7px;font-size:12px;font-weight:700;color:#CBD5E1;}
.pbhud-field-val{font-size:12px;font-weight:800;color:#F8FAFC;min-width:34px;font-variant-numeric:tabular-nums;}
.pbhud-select{min-height:30px;padding:0 8px;border-radius:6px;border:1px solid rgba(148,179,200,0.28);background:#080E14;color:#F8FAFC;font-size:12px;font-weight:700;cursor:pointer;}
.pbhud-range{width:128px;height:20px;accent-color:#3B82F6;cursor:pointer;margin:0;}
.pbhud-chk{display:inline-flex;align-items:center;gap:6px;font-size:12px;font-weight:700;color:#E2E8F0;cursor:pointer;user-select:none;}
.pbhud-chk input{width:16px;height:16px;accent-color:#3B82F6;cursor:pointer;margin:0;}
.pbhud-chk.disabled{opacity:0.45;cursor:not-allowed;}

.pbhud-seg{display:inline-flex;gap:6px;flex-wrap:wrap;}
.pbhud-seg-btn{min-height:32px;padding:0 11px;border-radius:6px;border:1px solid rgba(148,179,200,0.24);background:#0D161E;color:#CBD5E1;font-size:12px;font-weight:700;cursor:pointer;}
.pbhud-seg-btn.on{border-color:#3B82F6;background:rgba(59,130,246,0.22);color:#93C5FD;}

.pbhud-mini-btn{min-height:30px;padding:0 11px;border-radius:6px;border:1px solid rgba(148,179,200,0.28);background:#17222E;color:#E2E8F0;font-size:12px;font-weight:700;cursor:pointer;}
.pbhud-mini-btn:hover{border-color:#22E5F5;color:#fff;}
.pbhud-mini-btn.on{border-color:#3B82F6;background:rgba(59,130,246,0.22);color:#93C5FD;}

.pbhud-note{font-size:11px;color:#94A3B8;line-height:1.38;}
.pbhud-note.ok{color:#86EFAC;}
.pbhud-note.err{color:#FCA5A5;}

.pbhud-btn{min-height:32px;padding:0 12px;border-radius:6px;border:1px solid rgba(148,179,200,0.28);background:#17222E;color:#F1F5F9;font-size:12px;font-weight:800;cursor:pointer;}
.pbhud-btn:hover{border-color:#22E5F5;}
.pbhud-btn.warn{border-color:#F59E0B;background:rgba(245,158,11,0.22);color:#FDE68A;}
.pbhud-btn.primary{border-color:#2563EB;background:#1D4ED8;color:#fff;}
.pbhud-btn.primary:hover{background:#2563EB;}
`;

export class MobileHudModal {
  private backdrop: HTMLDivElement;
  private panelEl!: HTMLDivElement;
  private stageEl!: HTMLDivElement;
  private nodes = new Map<string, HTMLDivElement>();
  private selectedId = "joy";
  private activeTab: EditorTab = "buttons";
  private panelExpanded = false;
  private panelBottom = false;

  private tabBtns = new Map<EditorTab, HTMLButtonElement>();
  private tabViews = new Map<EditorTab, HTMLDivElement>();
  private togglePanelBtn!: HTMLButtonElement;
  private flipBtn!: HTMLButtonElement;
  private resetBtn!: HTMLButtonElement;
  private resetArmed = false;
  private resetTimer = 0;
  private overlapWarnEl!: HTMLDivElement;
  private statusEl!: HTMLDivElement;

  // Gaya tab controls
  private styleGoldBtn!: HTMLButtonElement;
  private styleNeonBtn!: HTMLButtonElement;
  private presetBtns = new Map<HudPreset, HTMLButtonElement>();
  private globalScaleInput!: HTMLInputElement;
  private globalScaleVal!: HTMLSpanElement;
  private globalOpInput!: HTMLInputElement;
  private globalOpVal!: HTMLSpanElement;

  // Tembakan tab controls
  private fireLeftChk!: HTMLInputElement;
  private aimAssistChk!: HTMLInputElement;
  private quickScopeChk!: HTMLInputElement;
  private soundRadarChk!: HTMLInputElement;
  private keymapperCleanChk!: HTMLInputElement;

  // Tombol tab controls
  private itemSelectEl!: HTMLSelectElement;
  private scaleInput!: HTMLInputElement;
  private scaleVal!: HTMLSpanElement;
  private hideChk!: HTMLInputElement;
  private hideLbl!: HTMLLabelElement;
  private resetOneBtn!: HTMLButtonElement;
  private opInput!: HTMLInputElement;
  private opVal!: HTMLSpanElement;
  private joyModeSelect!: HTMLSelectElement;
  private autoSprintChk!: HTMLInputElement;
  private walkThreshInput!: HTMLInputElement;
  private walkThreshVal!: HTMLSpanElement;
  private standOnMoveChk!: HTMLInputElement;

  // Sensitivitas / Giroskop tab controls
  private touchSensInput!: HTMLInputElement;
  private touchSensVal!: HTMLSpanElement;
  private gyroBtns = new Map<GyroMode, HTMLButtonElement>();
  private gyroSensInput!: HTMLInputElement;
  private gyroSensVal!: HTMLSpanElement;
  private gyroInvXBtn!: HTMLButtonElement;
  private gyroInvBtn!: HTMLButtonElement;
  private gyroSwapBtn!: HTMLButtonElement;
  private gyroNoteEl!: HTMLDivElement;

  private draft: MobileHudConfig = loadMobileHudConfig();
  private drag: {
    id: string;
    el: HTMLDivElement;
    pointerId: number;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
  } | null = null;
  private abort = new AbortController();
  private onCloseCb: (() => void) | null = null;

  constructor(host: HTMLElement) {
    if (!document.getElementById("pbhud-modal-css")) {
      const st = document.createElement("style");
      st.id = "pbhud-modal-css";
      st.textContent = CSS;
      document.head.appendChild(st);
    }

    this.backdrop = document.createElement("div");
    this.backdrop.className = "pbhud-backdrop";

    const modal = document.createElement("div");
    modal.className = "pbhud-modal";

    this.stageEl = document.createElement("div");
    this.stageEl.className = "pbhud-stage";
    for (const item of PREVIEW_ITEMS) {
      const n = document.createElement("div");
      n.className = `pbhud-node ${item.kind}`;
      n.dataset.vkmId = item.id;
      n.innerHTML = previewInnerHtml(item.id, item.label);
      this.bindNodeDrag(n, item.id);
      this.nodes.set(item.id, n);
      this.stageEl.appendChild(n);
    }

    this.panelEl = document.createElement("div");
    this.panelEl.className = "pbhud-panel";

    // Top bar
    const head = document.createElement("div");
    head.className = "pbhud-head";
    const title = document.createElement("div");
    title.className = "pbhud-title";
    title.textContent = "Edit HUD";

    const headRight = document.createElement("div");
    headRight.className = "pbhud-head-right";

    this.togglePanelBtn = document.createElement("button");
    this.togglePanelBtn.type = "button";
    this.togglePanelBtn.className = "pbhud-btn";
    this.togglePanelBtn.textContent = "⚙ Panel";
    this.togglePanelBtn.onclick = () => {
      this.panelExpanded = !this.panelExpanded;
      this.syncUI();
    };

    this.flipBtn = document.createElement("button");
    this.flipBtn.type = "button";
    this.flipBtn.className = "pbhud-btn";
    this.flipBtn.textContent = "↑↓";
    this.flipBtn.title = "Pindah panel atas / bawah";
    this.flipBtn.onclick = () => {
      this.panelBottom = !this.panelBottom;
      this.syncUI();
    };

    const saveBtn = document.createElement("button");
    saveBtn.type = "button";
    saveBtn.className = "pbhud-btn primary";
    saveBtn.textContent = "Simpan";
    saveBtn.onclick = () => {
      this.disarmReset();
      const res = saveMobileHudConfig(this.draft);
      if (!res.ok) {
        this.showStatus(`Gagal menyimpan layout HUD (${res.error ?? "penyimpanan diblokir"}).`, "err");
        return;
      }
      this.close();
    };

    this.resetBtn = document.createElement("button");
    this.resetBtn.type = "button";
    this.resetBtn.className = "pbhud-btn";
    this.resetBtn.textContent = "Default";
    this.resetBtn.onclick = () => {
      if (!this.resetArmed) {
        this.resetArmed = true;
        this.resetBtn.textContent = "Yakin Default?";
        this.resetBtn.classList.add("warn");
        window.clearTimeout(this.resetTimer);
        this.resetTimer = window.setTimeout(() => this.disarmReset(), 4000);
        this.showStatus("Klik 'Yakin Default?' sekali lagi untuk mengembalikan seluruh pengaturan HUD.", "info");
        return;
      }
      this.disarmReset();
      this.draft = {
        ...DEFAULT_MOBILE_HUD_CONFIG,
        scales: {},
        opacities: {},
        offsets: {},
        hiddenIds: [...DEFAULT_HIDDEN_HUD_IDS],
      };
      this.showStatus("Layout dikembalikan ke default. Klik Simpan untuk menerapkan.", "info");
      this.syncUI();
    };

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "pbhud-btn";
    closeBtn.textContent = "Batal";
    closeBtn.onclick = () => this.close();

    headRight.append(this.togglePanelBtn, this.flipBtn, saveBtn, this.resetBtn, closeBtn);
    head.append(title, headRight);

    const alerts = document.createElement("div");
    alerts.className = "pbhud-alerts";

    const body = document.createElement("div");
    body.className = "pbhud-body";

    const tabs = document.createElement("div");
    tabs.className = "pbhud-tabs";
    const tabDefs: Array<[EditorTab, string]> = [
      ["style", "Gaya"],
      ["fire", "Tembakan"],
      ["buttons", "Tombol"],
      ["gyro", "Sensitivitas / Giroskop"],
    ];
    for (const [id, label] of tabDefs) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "pbhud-tab";
      b.textContent = label;
      b.onclick = () => {
        this.activeTab = id;
        this.syncUI();
      };
      this.tabBtns.set(id, b);
      tabs.appendChild(b);
    }

    this.overlapWarnEl = document.createElement("div");
    this.overlapWarnEl.className = "pbhud-overlap-warn";
    this.statusEl = document.createElement("div");
    this.statusEl.className = "pbhud-status";

    // Build each tab body
    this.buildStyleTab();
    this.buildFireTab();
    this.buildButtonsTab();
    this.buildGyroTab();

    alerts.append(this.statusEl, this.overlapWarnEl);

    body.append(
      tabs,
      this.tabViews.get("style")!,
      this.tabViews.get("fire")!,
      this.tabViews.get("buttons")!,
      this.tabViews.get("gyro")!,
    );

    this.panelEl.append(head, alerts, body);
    modal.append(this.stageEl, this.panelEl);
    this.backdrop.appendChild(modal);
    host.appendChild(this.backdrop);

    this.stageEl.addEventListener("pointerdown", (e) => {
      if (this.panelExpanded && e.target === this.stageEl) {
        this.panelExpanded = false;
        this.syncUI();
      }
    }, { signal: this.abort.signal });

    window.addEventListener("resize", () => {
      if (this.backdrop.classList.contains("open")) this.layoutPreview();
    }, { signal: this.abort.signal });
    window.addEventListener("blur", () => {
      this.clearDragState();
    }, { signal: this.abort.signal });
  }

  private buildStyleTab(): void {
    const view = document.createElement("div");
    view.className = "pbhud-grid";

    const r1 = document.createElement("div");
    r1.className = "pbhud-fline";
    const lbl = document.createElement("span");
    lbl.className = "pbhud-field";
    lbl.textContent = "Tema HUD:";
    const seg = document.createElement("div");
    seg.className = "pbhud-seg";
    this.styleGoldBtn = document.createElement("button");
    this.styleGoldBtn.type = "button";
    this.styleGoldBtn.className = "pbhud-seg-btn";
    this.styleGoldBtn.textContent = "Taktis Emas (Ringkas)";
    this.styleGoldBtn.onclick = () => {
      this.draft.hudStyle = "gold";
      this.syncUI();
    };
    this.styleNeonBtn = document.createElement("button");
    this.styleNeonBtn.type = "button";
    this.styleNeonBtn.className = "pbhud-seg-btn";
    this.styleNeonBtn.textContent = "Neon Klasik (Label)";
    this.styleNeonBtn.onclick = () => {
      this.draft.hudStyle = "neon";
      this.syncUI();
    };
    seg.append(this.styleGoldBtn, this.styleNeonBtn);
    r1.append(lbl, seg);

    const rPreset = document.createElement("div");
    rPreset.className = "pbhud-fline";
    const pLbl = document.createElement("span");
    pLbl.className = "pbhud-field";
    pLbl.textContent = "Preset Cepat:";
    const pSeg = document.createElement("div");
    pSeg.className = "pbhud-seg";
    const presetDefs: Array<[HudPreset, string]> = [
      ["tactical2", "Tactical 2 Jari"],
      ["claw4", "4 Jari Claw"],
      ["keymapper", "Mode Keymapper (Bersih)"],
    ];
    for (const [preset, text] of presetDefs) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "pbhud-seg-btn";
      b.textContent = text;
      b.onclick = () => {
        this.draft = buildHudPresetConfig(preset, this.draft);
        this.showStatus(`Preset "${text}" diterapkan. Klik Simpan untuk menyimpan.`, "info");
        this.syncUI();
      };
      this.presetBtns.set(preset, b);
      pSeg.appendChild(b);
    }
    rPreset.append(pLbl, pSeg);

    const r2 = document.createElement("div");
    r2.className = "pbhud-fline";
    const sField = document.createElement("label");
    sField.className = "pbhud-field";
    const sName = document.createElement("span");
    sName.textContent = "Ukuran Global";
    this.globalScaleInput = document.createElement("input");
    this.globalScaleInput.type = "range";
    this.globalScaleInput.className = "pbhud-range";
    this.globalScaleInput.min = "70";
    this.globalScaleInput.max = "140";
    this.globalScaleInput.step = "5";
    this.globalScaleInput.oninput = () => {
      this.draft.scale = Number(clamp(Number(this.globalScaleInput.value) / 100, 0.7, 1.5).toFixed(2));
      this.syncUI();
    };
    this.globalScaleVal = document.createElement("span");
    this.globalScaleVal.className = "pbhud-field-val";
    sField.append(sName, this.globalScaleInput, this.globalScaleVal);

    const oField = document.createElement("label");
    oField.className = "pbhud-field";
    const oName = document.createElement("span");
    oName.textContent = "Transparansi Global";
    this.globalOpInput = document.createElement("input");
    this.globalOpInput.type = "range";
    this.globalOpInput.className = "pbhud-range";
    this.globalOpInput.min = "25";
    this.globalOpInput.max = "100";
    this.globalOpInput.step = "5";
    this.globalOpInput.oninput = () => {
      this.draft.opacity = Number(clamp(Number(this.globalOpInput.value) / 100, 0.25, 1).toFixed(2));
      this.syncUI();
    };
    this.globalOpVal = document.createElement("span");
    this.globalOpVal.className = "pbhud-field-val";
    oField.append(oName, this.globalOpInput, this.globalOpVal);
    r2.append(sField, oField);

    const note = document.createElement("div");
    note.className = "pbhud-note";
    note.textContent = "Mode Taktis Emas menyembunyikan teks di bawah tombol bulat agar layar tetap bersih & lapang.";

    view.append(r1, rPreset, r2, note);
    this.tabViews.set("style", view);
  }

  private buildFireTab(): void {
    const view = document.createElement("div");
    view.className = "pbhud-grid";

    const r1 = document.createElement("div");
    r1.className = "pbhud-fline";
    const chkLbl = document.createElement("label");
    chkLbl.className = "pbhud-chk";
    this.fireLeftChk = document.createElement("input");
    this.fireLeftChk.type = "checkbox";
    this.fireLeftChk.onchange = () => {
      this.draft.showFireLeft = this.fireLeftChk.checked;
      this.syncUI();
    };
    chkLbl.append(this.fireLeftChk, document.createTextNode("Tampilkan Tombol Tembak Kiri (untuk Claw / 3-4 jari)"));
    r1.append(chkLbl);

    const rPro1 = document.createElement("div");
    rPro1.className = "pbhud-fline";
    const makeOpt = (text: string, onChange: (checked: boolean) => void) => {
      const l = document.createElement("label");
      l.className = "pbhud-chk";
      const inp = document.createElement("input");
      inp.type = "checkbox";
      inp.onchange = () => {
        onChange(inp.checked);
        this.syncUI();
      };
      l.append(inp, document.createTextNode(text));
      return { l, inp };
    };
    const aa = makeOpt("Aim Assist Halus (Khusus Channel Mobile & Latihan)", (v) => { this.draft.aimAssist = v; });
    this.aimAssistChk = aa.inp;
    const qs = makeOpt("Tombol Quick-Scope 1-Tap (Sniper / SG)", (v) => { this.draft.quickScopeBtn = v; });
    this.quickScopeChk = qs.inp;
    rPro1.append(aa.l, qs.l);

    const rPro2 = document.createElement("div");
    rPro2.className = "pbhud-fline";
    const sr = makeOpt("Indikator Arah Suara Langkah & Tembakan", (v) => { this.draft.soundRadar = v; });
    this.soundRadarChk = sr.inp;
    const km = makeOpt("Mode Keymapper Bersih (Sembunyikan tombol sentuh saat main)", (v) => {
      this.draft.keymapperClean = v;
      if (v) this.draft.hudPreset = "keymapper";
    });
    this.keymapperCleanChk = km.inp;
    rPro2.append(sr.l, km.l);

    const r2 = document.createElement("div");
    r2.className = "pbhud-fline";
    for (const [id, text] of [["fire", "Atur Tembak Kanan"], ["fire-left", "Atur Tembak Kiri"], ["aim", "Atur Bidik / Scope"]] as const) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "pbhud-mini-btn";
      b.textContent = text;
      b.onclick = () => {
        this.selectedId = id;
        this.activeTab = "buttons";
        this.syncUI();
      };
      r2.appendChild(b);
    }

    const note = document.createElement("div");
    note.className = "pbhud-note";
    note.textContent = "Tombol Tembak Kanan sekaligus bisa digeser untuk mengarahkan bidikan (aim-drag). Aim Assist aktif hanya di channel Mobile & Latihan.";

    view.append(r1, rPro1, rPro2, r2, note);
    this.tabViews.set("fire", view);
  }

  private buildButtonsTab(): void {
    const view = document.createElement("div");
    view.className = "pbhud-grid";

    // Row 1: Tombol select, Ukuran, Sembunyikan, Posisi default
    const r1 = document.createElement("div");
    r1.className = "pbhud-fline";

    const selWrap = document.createElement("label");
    selWrap.className = "pbhud-field";
    selWrap.append(document.createTextNode("Tombol:"));
    this.itemSelectEl = document.createElement("select");
    this.itemSelectEl.className = "pbhud-select";
    for (const item of PREVIEW_ITEMS) {
      const opt = document.createElement("option");
      opt.value = item.id;
      opt.textContent = item.label;
      this.itemSelectEl.appendChild(opt);
    }
    this.itemSelectEl.onchange = () => {
      this.selectedId = this.itemSelectEl.value || "joy";
      this.syncUI();
    };
    selWrap.appendChild(this.itemSelectEl);

    const sizeWrap = document.createElement("label");
    sizeWrap.className = "pbhud-field";
    sizeWrap.append(document.createTextNode("Ukuran"));
    this.scaleInput = document.createElement("input");
    this.scaleInput.type = "range";
    this.scaleInput.className = "pbhud-range";
    this.scaleInput.min = String(Math.round(HUD_ITEM_SCALE_MIN * 100));
    this.scaleInput.max = String(Math.round(HUD_ITEM_SCALE_MAX * 100));
    this.scaleInput.step = "5";
    this.scaleInput.oninput = () => {
      this.draft.scales[this.selectedId] = Number(
        clamp(Number(this.scaleInput.value) / 100, HUD_ITEM_SCALE_MIN, HUD_ITEM_SCALE_MAX).toFixed(2),
      );
      this.syncUI();
    };
    this.scaleVal = document.createElement("span");
    this.scaleVal.className = "pbhud-field-val";
    sizeWrap.append(this.scaleInput, this.scaleVal);

    this.hideLbl = document.createElement("label");
    this.hideLbl.className = "pbhud-chk";
    this.hideChk = document.createElement("input");
    this.hideChk.type = "checkbox";
    this.hideChk.onchange = () => {
      const set = new Set(cloneHiddenIds(this.draft.hiddenIds));
      if (this.hideChk.checked) set.add(this.selectedId);
      else set.delete(this.selectedId);
      this.draft.hiddenIds = cloneHiddenIds([...set]);
      this.syncUI();
    };
    this.hideLbl.append(this.hideChk, document.createTextNode("Sembunyikan"));

    this.resetOneBtn = document.createElement("button");
    this.resetOneBtn.type = "button";
    this.resetOneBtn.className = "pbhud-mini-btn";
    this.resetOneBtn.textContent = "Posisi default";
    this.resetOneBtn.onclick = () => {
      delete this.draft.scales[this.selectedId];
      if (this.draft.opacities) delete this.draft.opacities[this.selectedId];
      delete this.draft.offsets[this.selectedId];
      const set = new Set(cloneHiddenIds(this.draft.hiddenIds));
      if (DEFAULT_HIDDEN_HUD_IDS.includes(this.selectedId)) set.add(this.selectedId);
      else set.delete(this.selectedId);
      this.draft.hiddenIds = [...set];
      this.syncUI();
    };
    r1.append(selWrap, sizeWrap, this.hideLbl, this.resetOneBtn);

    // Row 2: Transparansi, Joystick Tetap/Mengambang, Lari otomatis
    const r2 = document.createElement("div");
    r2.className = "pbhud-fline";

    const opWrap = document.createElement("label");
    opWrap.className = "pbhud-field";
    opWrap.append(document.createTextNode("Transparansi"));
    this.opInput = document.createElement("input");
    this.opInput.type = "range";
    this.opInput.className = "pbhud-range";
    this.opInput.min = "25";
    this.opInput.max = "100";
    this.opInput.step = "5";
    this.opInput.oninput = () => {
      this.draft.opacities ??= {};
      this.draft.opacities[this.selectedId] = Number(clamp(Number(this.opInput.value) / 100, 0.25, 1).toFixed(2));
      this.syncUI();
    };
    this.opVal = document.createElement("span");
    this.opVal.className = "pbhud-field-val";
    opWrap.append(this.opInput, this.opVal);

    const joyWrap = document.createElement("label");
    joyWrap.className = "pbhud-field";
    joyWrap.append(document.createTextNode("Joystick"));
    this.joyModeSelect = document.createElement("select");
    this.joyModeSelect.className = "pbhud-select";
    for (const [v, t] of [["fixed", "Tetap"], ["floating", "Mengambang"]] as Array<[JoystickMode, string]>) {
      const opt = document.createElement("option");
      opt.value = v;
      opt.textContent = t;
      this.joyModeSelect.appendChild(opt);
    }
    this.joyModeSelect.onchange = () => {
      this.draft.joystickMode = this.joyModeSelect.value === "floating" ? "floating" : "fixed";
      this.syncUI();
    };
    joyWrap.appendChild(this.joyModeSelect);

    const sprintLbl = document.createElement("label");
    sprintLbl.className = "pbhud-chk";
    this.autoSprintChk = document.createElement("input");
    this.autoSprintChk.type = "checkbox";
    this.autoSprintChk.onchange = () => {
      this.draft.autoSprint = this.autoSprintChk.checked;
      this.syncUI();
    };
    sprintLbl.append(this.autoSprintChk, document.createTextNode("Lari otomatis saat mendorong analog ke atas"));
    r2.append(opWrap, joyWrap, sprintLbl);

    // Row 3: Jalan pelan sampai, Berdiri saat bergerak
    const r3 = document.createElement("div");
    r3.className = "pbhud-fline";

    const walkWrap = document.createElement("label");
    walkWrap.className = "pbhud-field";
    walkWrap.append(document.createTextNode("Jalan pelan sampai"));
    this.walkThreshInput = document.createElement("input");
    this.walkThreshInput.type = "range";
    this.walkThreshInput.className = "pbhud-range";
    this.walkThreshInput.min = "0";
    this.walkThreshInput.max = "0.85";
    this.walkThreshInput.step = "0.05";
    this.walkThreshInput.oninput = () => {
      this.draft.walkThreshold = Number(clamp(Number(this.walkThreshInput.value), 0, 0.85).toFixed(2));
      this.syncUI();
    };
    this.walkThreshVal = document.createElement("span");
    this.walkThreshVal.className = "pbhud-field-val";
    walkWrap.append(this.walkThreshInput, this.walkThreshVal);

    const standLbl = document.createElement("label");
    standLbl.className = "pbhud-chk";
    this.standOnMoveChk = document.createElement("input");
    this.standOnMoveChk.type = "checkbox";
    this.standOnMoveChk.onchange = () => {
      this.draft.standOnMove = this.standOnMoveChk.checked;
      this.syncUI();
    };
    standLbl.append(this.standOnMoveChk, document.createTextNode("Berdiri saat bergerak (setelah jongkok)"));
    r3.append(walkWrap, standLbl);

    const note = document.createElement("div");
    note.className = "pbhud-note";
    note.innerHTML =
      "Analog didorong sedikit = jalan pelan tanpa suara langkah (seperti Shift di PC); bagian tengah jadi kuning saat jalan pelan.<br>" +
      "Geser tombol ke mana saja. Tombol yang disembunyikan tampil redup di sini dan hilang saat bermain.";

    view.append(r1, r2, r3, note);
    this.tabViews.set("buttons", view);
  }

  private buildGyroTab(): void {
    const view = document.createElement("div");
    view.className = "pbhud-grid";

    const rTouch = document.createElement("div");
    rTouch.className = "pbhud-fline";
    const tWrap = document.createElement("label");
    tWrap.className = "pbhud-field";
    tWrap.append(document.createTextNode("Sensitivitas Sentuh"));
    this.touchSensInput = document.createElement("input");
    this.touchSensInput.type = "range";
    this.touchSensInput.className = "pbhud-range";
    this.touchSensInput.min = "30";
    this.touchSensInput.max = "250";
    this.touchSensInput.step = "5";
    this.touchSensInput.oninput = () => {
      this.draft.touchSensitivity = Number(clamp(Number(this.touchSensInput.value) / 100, 0.3, 2.5).toFixed(2));
      this.syncUI();
    };
    this.touchSensVal = document.createElement("span");
    this.touchSensVal.className = "pbhud-field-val";
    tWrap.append(this.touchSensInput, this.touchSensVal);
    rTouch.append(tWrap);

    const r1 = document.createElement("div");
    r1.className = "pbhud-fline";
    const gLbl = document.createElement("span");
    gLbl.className = "pbhud-field";
    gLbl.textContent = "Gyroscope:";
    const seg = document.createElement("div");
    seg.className = "pbhud-seg";
    const modeDefs: Array<[GyroMode, string]> = [
      ["off", "Mati"],
      ["scope", "Saat Scope"],
      ["always", "Selalu Aktif"],
    ];
    for (const [m, text] of modeDefs) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "pbhud-seg-btn";
      b.textContent = text;
      b.onclick = () => void this.pickGyroMode(m);
      this.gyroBtns.set(m, b);
      seg.appendChild(b);
    }
    r1.append(gLbl, seg);

    const r2 = document.createElement("div");
    r2.className = "pbhud-fline";
    const gsWrap = document.createElement("label");
    gsWrap.className = "pbhud-field";
    gsWrap.append(document.createTextNode("Sensitivitas Gyro"));
    this.gyroSensInput = document.createElement("input");
    this.gyroSensInput.type = "range";
    this.gyroSensInput.className = "pbhud-range";
    this.gyroSensInput.min = "30";
    this.gyroSensInput.max = "300";
    this.gyroSensInput.step = "10";
    this.gyroSensInput.oninput = () => {
      this.draft.gyroSensitivity = clamp(Number(this.gyroSensInput.value) / 100, 0.3, 3.0);
      this.syncUI();
    };
    this.gyroSensVal = document.createElement("span");
    this.gyroSensVal.className = "pbhud-field-val";
    gsWrap.append(this.gyroSensInput, this.gyroSensVal);

    this.gyroInvXBtn = document.createElement("button");
    this.gyroInvXBtn.type = "button";
    this.gyroInvXBtn.className = "pbhud-mini-btn";
    this.gyroInvXBtn.onclick = () => {
      this.draft.gyroInvertX = !this.draft.gyroInvertX;
      this.syncUI();
    };
    this.gyroInvBtn = document.createElement("button");
    this.gyroInvBtn.type = "button";
    this.gyroInvBtn.className = "pbhud-mini-btn";
    this.gyroInvBtn.onclick = () => {
      this.draft.gyroInvertY = !this.draft.gyroInvertY;
      this.syncUI();
    };
    this.gyroSwapBtn = document.createElement("button");
    this.gyroSwapBtn.type = "button";
    this.gyroSwapBtn.className = "pbhud-mini-btn";
    this.gyroSwapBtn.onclick = () => {
      this.draft.gyroSwapAxes = !this.draft.gyroSwapAxes;
      this.syncUI();
    };
    r2.append(gsWrap, this.gyroInvXBtn, this.gyroInvBtn, this.gyroSwapBtn);

    this.gyroNoteEl = document.createElement("div");
    this.gyroNoteEl.className = "pbhud-note";
    this.gyroNoteEl.textContent = "Gunakan mode Saat Scope atau Selalu Aktif untuk bidik presisi di HP.";

    view.append(rTouch, r1, r2, this.gyroNoteEl);
    this.tabViews.set("gyro", view);
  }

  private disarmReset(): void {
    this.resetArmed = false;
    window.clearTimeout(this.resetTimer);
    if (this.resetBtn) {
      this.resetBtn.textContent = "Default";
      this.resetBtn.classList.remove("warn");
    }
  }

  private showStatus(text: string, kind: "info" | "err" | "none"): void {
    if (!this.statusEl) return;
    if (kind === "none" || !text) {
      this.statusEl.className = "pbhud-status";
      this.statusEl.textContent = "";
      return;
    }
    this.statusEl.className = `pbhud-status ${kind}`;
    this.statusEl.textContent = text;
  }

  private clearDragState(): void {
    this.drag = null;
    this.panelEl.classList.remove("dragging-active");
    this.nodes.forEach((n) => n.classList.remove("dragging"));
  }

  private async pickGyroMode(mode: GyroMode): Promise<void> {
    if (mode !== "off") {
      if (typeof window === "undefined" || !("DeviceMotionEvent" in window)) {
        this.gyroNoteEl.className = "pbhud-note err";
        this.gyroNoteEl.textContent = "Browser ini tidak mendukung sensor gyroscope.";
        this.draft.gyroMode = "off";
        this.syncUI();
        return;
      }
      const dm = DeviceMotionEvent as unknown as { requestPermission?: () => Promise<string> };
      if (typeof dm.requestPermission === "function") {
        try {
          const res = await dm.requestPermission();
          if (res !== "granted") {
            this.gyroNoteEl.className = "pbhud-note err";
            this.gyroNoteEl.textContent = "Izin sensor gyroscope ditolak oleh browser.";
            this.draft.gyroMode = "off";
            this.syncUI();
            return;
          }
        } catch {
          this.gyroNoteEl.className = "pbhud-note err";
          this.gyroNoteEl.textContent = "Gagal meminta izin sensor gyroscope.";
          this.draft.gyroMode = "off";
          this.syncUI();
          return;
        }
      }
      this.gyroNoteEl.className = "pbhud-note ok";
      this.gyroNoteEl.textContent =
        mode === "always"
          ? "Gyroscope Selalu Aktif siap dipakai saat masuk match."
          : "Gyroscope aktif otomatis saat menekan Bidik / Scope.";
    } else {
      this.gyroNoteEl.className = "pbhud-note";
      this.gyroNoteEl.textContent = "Gyroscope dimatikan.";
    }
    this.draft.gyroMode = mode;
    this.syncUI();
  }

  private bindNodeDrag(el: HTMLDivElement, id: string): void {
    const sig = this.abort.signal;
    el.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      this.disarmReset();
      this.panelExpanded = false;
      this.selectedId = id;
      this.syncUI();
      const cur = this.draft.offsets[id] ?? { x: 0, y: 0 };
      this.drag = {
        id,
        el,
        pointerId: e.pointerId,
        startX: e.clientX,
        startY: e.clientY,
        origX: cur.x,
        origY: cur.y,
      };
      el.classList.add("dragging");
      this.panelEl.classList.add("dragging-active");
      try { el.setPointerCapture(e.pointerId); } catch { /* optional */ }
    }, { signal: sig });

    el.addEventListener("pointermove", (e) => {
      const d = this.drag;
      if (!d || d.pointerId !== e.pointerId || d.id !== id) return;
      e.preventDefault();
      const rect = this.stageEl.getBoundingClientRect();
      const view = readMobileHudViewport(this.stageEl, rect.width || HUD_REFERENCE_WIDTH, rect.height || HUD_REFERENCE_HEIGHT);
      const nx = clamp(Math.round(d.origX + (e.clientX - d.startX) / view.rx), -680, 680);
      const ny = clamp(Math.round(d.origY + (e.clientY - d.startY) / view.ry), -340, 340);
      this.draft.offsets[id] = { x: nx, y: ny };
      const box = mobileHudRect(id, this.draft, view);
      if (box) {
        this.draft.offsets[id] = {
          x: Math.round(nx + (box.x - box.unclampedX) / view.rx),
          y: Math.round(ny + (box.y - box.unclampedY) / view.ry),
        };
      }
      this.layoutPreview();
    }, { signal: sig });

    const end = (e: PointerEvent) => {
      const d = this.drag;
      if (!d || d.pointerId !== e.pointerId || d.id !== id) return;
      el.classList.remove("dragging");
      this.panelEl.classList.remove("dragging-active");
      try { if (el.hasPointerCapture(d.pointerId)) el.releasePointerCapture(d.pointerId); } catch { /* ignore */ }
      this.drag = null;
      this.layoutPreview();
    };
    el.addEventListener("pointerup", end, { signal: sig });
    el.addEventListener("pointercancel", end, { signal: sig });
    el.addEventListener("lostpointercapture", end, { signal: sig });
  }

  private layoutPreview(): void {
    const rect = this.stageEl.getBoundingClientRect();
    const view = readMobileHudViewport(this.stageEl, rect.width || HUD_REFERENCE_WIDTH, rect.height || HUD_REFERENCE_HEIGHT);
    const layout = mobileHudRects(this.draft, view);
    const styleMode: HudStyle = this.draft.hudStyle === "neon" ? "neon" : "gold";
    this.stageEl.classList.toggle("neon", styleMode === "neon");

    const joyCapText = this.draft.joystickMode === "floating" ? "JOYSTICK (mengambang)" : "JOYSTICK (tetap)";

    for (const item of PREVIEW_ITEMS) {
      const el = this.nodes.get(item.id);
      if (!el) continue;
      if ((item.id === "fire-left" && !this.draft.showFireLeft) || (item.id === "quick-scope" && !this.draft.quickScopeBtn)) {
        el.style.display = "none";
        continue;
      }
      el.style.display = "flex";
      const box = layout.get(item.id)!;
      const hidden = isItemHidden(this.draft, item.id);
      el.classList.toggle("selected", item.id === this.selectedId);
      el.classList.toggle("hidden-dim", hidden);
      el.style.width = `${box.w}px`;
      el.style.height = `${box.h}px`;
      el.style.left = `${box.x}px`;
      el.style.top = `${box.y}px`;
      el.style.opacity = hidden ? "0.24" : String(getItemOpacity(this.draft, item.id));
      if (item.id === "joy") {
        const cap = el.querySelector<HTMLElement>(".pbhud-joy-cap");
        if (cap) cap.textContent = joyCapText;
      }
    }

    const boxes: Array<{ id: string; el: HTMLDivElement; r: DOMRect }> = [];
    for (const item of PREVIEW_ITEMS) {
      const el = this.nodes.get(item.id);
      if (!el || el.style.display === "none" || isItemHidden(this.draft, item.id)) continue;
      el.classList.remove("overlap");
      boxes.push({ id: item.id, el, r: el.getBoundingClientRect() });
    }
    const overlapped = new Set<string>();
    for (let i = 0; i < boxes.length; i++) {
      for (let j = i + 1; j < boxes.length; j++) {
        const a = boxes[i].r;
        const b = boxes[j].r;
        if (a.width <= 0 || b.width <= 0) continue;
        const pad = 2;
        if (a.left + pad < b.right && a.right - pad > b.left && a.top + pad < b.bottom && a.bottom - pad > b.top) {
          overlapped.add(boxes[i].id);
          overlapped.add(boxes[j].id);
        }
      }
    }
    for (const b of boxes) {
      if (overlapped.has(b.id)) b.el.classList.add("overlap");
    }
    if (this.overlapWarnEl) {
      if (overlapped.size > 0) {
        this.overlapWarnEl.style.display = "block";
        this.overlapWarnEl.textContent = "Ada tombol yang bertumpuk (garis kuning putus-putus). Geser atau klik Sembunyikan/Default.";
      } else {
        this.overlapWarnEl.style.display = "none";
      }
    }
  }

  private syncUI(): void {
    const selItem = PREVIEW_ITEMS.find((p) => p.id === this.selectedId) ?? PREVIEW_ITEMS[0];
    this.selectedId = selItem.id;
    const sPct = Math.round(getItemScale(this.draft, this.selectedId) * 100);
    const oPct = Math.round(getItemOpacity(this.draft, this.selectedId) * 100);
    const gsPct = Math.round(this.draft.scale * 100);
    const goPct = Math.round(this.draft.opacity * 100);
    const tsPct = Math.round((this.draft.touchSensitivity ?? 1.0) * 100);
    const gPct = Math.round(this.draft.gyroSensitivity * 100);

    this.panelEl.classList.toggle("collapsed", !this.panelExpanded);
    this.panelEl.classList.toggle("bottom", this.panelBottom);
    this.togglePanelBtn.textContent = this.panelExpanded ? "Sembunyikan" : "⚙ Panel";
    this.togglePanelBtn.classList.toggle("primary", this.panelExpanded);
    for (const [id, btn] of this.tabBtns) btn.classList.toggle("on", id === this.activeTab);
    for (const [id, view] of this.tabViews) view.style.display = id === this.activeTab ? "flex" : "none";

    // Gaya tab
    const isGold = (this.draft.hudStyle ?? "gold") === "gold";
    this.styleGoldBtn.classList.toggle("on", isGold);
    this.styleNeonBtn.classList.toggle("on", !isGold);
    const activePreset = this.draft.keymapperClean ? "keymapper" : (this.draft.hudPreset ?? "tactical2");
    for (const [preset, btn] of this.presetBtns) btn.classList.toggle("on", preset === activePreset);
    this.globalScaleInput.value = String(gsPct);
    this.globalScaleVal.textContent = `${gsPct}%`;
    this.globalOpInput.value = String(goPct);
    this.globalOpVal.textContent = `${goPct}%`;

    // Tembakan tab
    this.fireLeftChk.checked = !!this.draft.showFireLeft;
    this.aimAssistChk.checked = this.draft.aimAssist !== false;
    this.quickScopeChk.checked = !!this.draft.quickScopeBtn;
    this.soundRadarChk.checked = this.draft.soundRadar !== false;
    this.keymapperCleanChk.checked = !!this.draft.keymapperClean;

    // Tombol tab
    this.itemSelectEl.value = this.selectedId;
    this.scaleInput.value = String(sPct);
    this.scaleVal.textContent = `${sPct}%`;
    const lockHide = this.selectedId === "menu" || this.selectedId === "joy";
    this.hideChk.disabled = lockHide;
    this.hideChk.checked = isItemHidden(this.draft, this.selectedId);
    this.hideLbl.classList.toggle("disabled", lockHide);
    this.opInput.value = String(oPct);
    this.opVal.textContent = `${oPct}%`;
    this.joyModeSelect.value = this.draft.joystickMode === "floating" ? "floating" : "fixed";
    this.autoSprintChk.checked = !!this.draft.autoSprint;
    const wt = clamp(this.draft.walkThreshold ?? 0.6, 0, 0.85);
    this.walkThreshInput.value = String(wt);
    this.walkThreshVal.textContent = wt.toFixed(2).replace(/0$/, "");
    this.standOnMoveChk.checked = this.draft.standOnMove !== false;

    // Sensitivitas / Giroskop tab
    this.touchSensInput.value = String(tsPct);
    this.touchSensVal.textContent = `${tsPct}%`;
    for (const [m, b] of this.gyroBtns) b.classList.toggle("on", m === this.draft.gyroMode);
    this.gyroSensInput.value = String(gPct);
    this.gyroSensVal.textContent = `${gPct}%`;
    this.gyroInvXBtn.textContent = `Sumbu X: ${this.draft.gyroInvertX ? "Terbalik" : "Normal"}`;
    this.gyroInvXBtn.classList.toggle("on", this.draft.gyroInvertX);
    this.gyroInvBtn.textContent = `Sumbu Y: ${this.draft.gyroInvertY ? "Terbalik" : "Normal"}`;
    this.gyroInvBtn.classList.toggle("on", this.draft.gyroInvertY);
    this.gyroSwapBtn.textContent = `Tukar X↔Y: ${this.draft.gyroSwapAxes ? "Ya" : "Tidak"}`;
    this.gyroSwapBtn.classList.toggle("on", this.draft.gyroSwapAxes);

    this.layoutPreview();
  }

  open(onClose?: () => void): void {
    this.onCloseCb = onClose ?? null;
    this.clearDragState();
    this.disarmReset();
    this.showStatus("", "none");
    const loaded = loadMobileHudConfig();
    this.draft = {
      ...loaded,
      scales: cloneScales(loaded.scales),
      opacities: cloneOpacities(loaded.opacities),
      offsets: cloneOffsets(loaded.offsets),
      hiddenIds: cloneHiddenIds(loaded.hiddenIds),
    };
    this.activeTab = "buttons";
    this.panelExpanded = false;
    this.panelBottom = false;
    document.documentElement.dataset.pbHudEditor = "1";
    this.backdrop.classList.add("open");
    const pop = this.backdrop as HTMLElement & { showPopover?: () => void };
    if (document.fullscreenElement && typeof pop.showPopover === "function") {
      this.backdrop.setAttribute("popover", "manual");
      try { pop.showPopover(); } catch { this.backdrop.removeAttribute("popover"); }
    } else {
      this.backdrop.removeAttribute("popover");
    }
    this.syncUI();
    window.requestAnimationFrame(() => this.layoutPreview());
  }

  close(): void {
    this.clearDragState();
    this.disarmReset();
    this.showStatus("", "none");
    delete document.documentElement.dataset.pbHudEditor;
    const pop = this.backdrop as HTMLElement & { hidePopover?: () => void };
    if (this.backdrop.hasAttribute("popover")) {
      try { pop.hidePopover?.(); } catch { /* ignore */ }
      this.backdrop.removeAttribute("popover");
    }
    this.backdrop.classList.remove("open");
    this.onCloseCb?.();
  }

  dispose(): void {
    delete document.documentElement.dataset.pbHudEditor;
    window.clearTimeout(this.resetTimer);
    this.abort.abort();
    this.backdrop.remove();
  }
}
