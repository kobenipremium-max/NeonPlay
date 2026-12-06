// In-battle ESC popup using the Cross HUD's frame and button sprites.
import { lockPointer } from "../lockPointer.ts";
import { Stage } from "../lobby/ui/LayoutRenderer.ts";
import { UI_BASE } from "../lobby/ui/assets.ts";
import { I3Gui, cloneNode, findNode, type GNode } from "../lobby/ui/i3Gui.ts";
import { loadStrings, tOr } from "../lobby/ui/i18n.ts";
import { jsonOnce } from "../jsonOnce.ts";
import { ClassicOptionWindow } from "./classicOptionWindow.ts";
import { MobileHudModal } from "../lobby/screensCross/mobileHudModal.ts";

const CROSS_BASE = `${UI_BASE}/cross`;
const WINDOW = "Esc_PopupBG";
/** button -> [STR key, fallback], in the order the Cross exe sets them (0x71992d..0x719a6d) */
const TEXT: Record<string, [key: string, fallback: string]> = {
  Esc_Popup_Option: ["STR_TBL_BATTLEGUI_OPTION_TEXT", "Settings"],
  Esc_Popup_Hud: ["", "Atur HUD"],
  Esc_Popup_Report: ["STR_TBL_BATTLEGUI_REPORT", "Report"],
  Esc_Popup_ForciblyRemove: ["STR_EXIT_POPUP_FORCIBLYREMOVE", "Expelled"],
  Esc_Popup_LeaderVote: ["", "Vote Leader"],
  Esc_Popup_BugReport: ["", "Lapor Bug"],
  Esc_Popup_Exit: ["STR_TBL_BATTLEGUI_EXIT_TEXT", "Leave"],
  Esc_Popup_Cancel: ["STR_TBL_BATTLEGUI_CANCEL_TEXT", "Cancel"],
};
/** rows top to bottom (the file's own y: 50 + 32 per row) */
const SOCIAL_ROWS = ["Esc_Popup_Report", "Esc_Popup_ForciblyRemove", "Esc_Popup_LeaderVote", "Esc_Popup_BugReport"];
const ROWS = ["Esc_Popup_Option", "Esc_Popup_Hud", ...SOCIAL_ROWS, "Esc_Popup_Exit", "Esc_Popup_Cancel"];
const ROW_TOP = 50, ROW_GAP = 32;

export interface EscSocial { report(): void; banVote(): void; leaderVote(): void; bug(): void }

export class EscMenu {
  private stage: Stage;
  private gui: I3Gui;
  private options: ClassicOptionWindow;
  private hudModal: MobileHudModal | null = null;
  private open = false;
  onLeave: (() => void) | null = null;
  private social: EscSocial | null = null;

  private constructor(host: HTMLElement, root: GNode, options: ClassicOptionWindow) {
    this.gui = new I3Gui({
      base: CROSS_BASE,
      text: (n) => { const t = TEXT[n.name]; return t ? tOr(t[0], t[1]) : undefined; },
    });
    this.stage = new Stage(host, 1024, 768, false); // uniform aspect-preserving scaling without stretch
    this.stage.el.style.cssText = "position:fixed;inset:0;background:rgba(0,0,0,0.5);z-index:55;display:none;";
    this.gui.build(root, this.stage.design); // at its own place in the 1024x768 design
    this.options = options;
    this.layout();
    this.wire();
  }

  /** Match preload (game/matchPreload.ts): the HUD layout decoded so the first ESC draws at once. */
  static async preload(): Promise<void> {
    await Promise.all([loadStrings(), jsonOnce(`${CROSS_BASE}/UI_Project_HUD.json`)]);
  }

  static async create(host: HTMLElement): Promise<EscMenu> {
    await loadStrings();
    const root = findNode((await jsonOnce<{ root: GNode }>(`${CROSS_BASE}/UI_Project_HUD.json`)).root, WINDOW);
    if (!root) throw new Error(`[esc] no ${WINDOW} in UI_Project_HUD.json`);
    const expanded = cloneNode(root);
    const template = findNode(root, "Esc_Popup_Report");
    if (template) {
      const extra = ROW_GAP * 3;
      expanded.h += extra;
      expanded.y -= extra / 2;
      // The middle band starts at 58 and the bottom band at 148 in Esc_PopupBG.
      for (const image of expanded.images ?? []) {
        if (image[2] >= 148) image[2] += extra;
        else if (image[2] === 58) image[8] += extra;
      }
      for (const name of ["Esc_Popup_Hud", "Esc_Popup_LeaderVote", "Esc_Popup_BugReport"]) {
        expanded.children?.push({ ...cloneNode(template), name });
      }
    }
    return new EscMenu(host, expanded, await ClassicOptionWindow.create(host, true));
  }

  /** shows the rows that apply and stacks them from ROW_TOP (a hidden row leaves no hole) */
  private layout(): void {
    let y = ROW_TOP;
    for (const name of ROWS) {
      const on = !SOCIAL_ROWS.includes(name) || this.social !== null;
      this.gui.show(name, on);
      const b = this.gui.get(name);
      if (on && b) { b.el.style.top = `${y}px`; y += ROW_GAP; }
    }
  }

  private wire(): void {
    // main.ts: a body click re-locks the pointer. Clicks on the dim around the popup must not reach it either, or the
    // pointer locks with the menu still open (player can't move, menu stays up).
    this.stage.el.addEventListener("click", (e) => e.stopPropagation());
    this.gui.button("Esc_Popup_Cancel", () => this.close());
    this.gui.button("Esc_Popup_Exit", () => this.onLeave?.());
    this.gui.button("Esc_Popup_Option", () => { this.options.open(); });
    this.gui.button("Esc_Popup_Hud", () => {
      this.hideForModal();
      this.hudModal ??= new MobileHudModal(document.body);
      this.hudModal.open();
    });
  }

  setSocial(h: EscSocial): void {
    if (this.social) return;
    this.social = h;
    this.gui.button("Esc_Popup_Report", () => { this.hideForModal(); h.report(); });
    this.gui.button("Esc_Popup_ForciblyRemove", () => { this.hideForModal(); h.banVote(); });
    this.gui.button("Esc_Popup_LeaderVote", () => { this.hideForModal(); h.leaderVote(); });
    this.gui.button("Esc_Popup_BugReport", () => { this.hideForModal(); h.bug(); });
    this.layout();
  }

  /** closes the menu without asking for the pointer lock back: a popup that needs the mouse opens right after */
  private hideForModal(): void {
    this.open = false;
    this.stage.el.style.display = "none";
    this.options.close();
  }

  get isOpen(): boolean {
    return this.open;
  }

  toggle(): void {
    if (this.open) this.close();
    else this.openMenu();
  }

  openMenu(): void {
    this.open = true;
    this.stage.el.style.display = "block";
    if (document.pointerLockElement) document.exitPointerLock();
  }

  close(): void {
    this.open = false;
    this.stage.el.style.display = "none";
    this.options.close();
    if (document.pointerLockElement !== document.body) {
      try { void lockPointer(); } catch { /* no user gesture: main.ts blocker click re-locks */ }
    }
  }

  dispose(): void {
    this.hudModal?.dispose();
    this.options.dispose();
    this.stage.destroy();
  }
}
