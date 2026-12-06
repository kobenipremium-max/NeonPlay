import type { Input } from "./input";
import { PB_KEYS } from "./keymap";
import { mobileHudRects, readMobileHudViewport } from "./mobileHudLayout";
import {
  HUD_UPDATED_EVENT,
  getItemOpacity,
  getItemScale,
  isItemHidden,
  loadMobileHudConfig,
  type GyroMode,
  type HudOffset,
  type HudStyle,
  type JoystickMode,
} from "./mobileHudConfig";
import { ICON, SLOT_ICONS } from "./virtual-icons";
import type { VoiceUiState } from "./voiceChat";

/**
 * Touchscreen controls for the PB web client.
 *
 * Design goals
 * - Mobile gaming layout: floating joystick (left), look-by-drag (right), big FIRE/AIM/JUMP cluster.
 * - NEVER blocks the game UI under it: the root is pointer-events:none, there is no full-screen
 *   "look area" element. Look / joystick gestures are read from document-level pointer events and
 *   they are ignored whenever the finger lands on a real UI element (button, link, input,
 *   cursor:pointer, [data-vkm-ignore]) outside the controls.
 * - Mobile never gets Pointer Lock, so while playing we switch Input into touch-lock mode
 *   (input.setTouchLock) – the game gates look / fire / chat on `input.locked`.
 * - Menu button opens the game's ESC menu, "LANJUT" closes it.
 */

export interface VirtualKeyMappingOptions {
  sensitivityX?: number;
  sensitivityY?: number;
  invertY?: boolean;
  /** Joystick base diameter in px (before scale). */
  joystickSize?: number;
  /** 0..1: stick travel below this is ignored. */
  deadzone?: number;
  /** 0..1: per-axis threshold to press W/A/S/D. */
  directionThreshold?: number;
  /** @deprecated Diabaikan: menu radio (Z/X/C + nomor) selalu tampil. */
  showRadio?: boolean;
  showControls?: boolean;
  /** Button opacity 0.25..1 (default 0.8). */
  opacity?: number;
  /** UI scale 0.7..1.5 (default 1). */
  scale?: number;
  /** Vibrate on button press where supported (default true). */
  haptics?: boolean;
  /**
   * Hide game HUD widgets that sit under the on-screen buttons (default FALSE).
   * Off by default: it also hides the minimap / score when a button covers them.
   * When enabled, add `data-vkm-keep` to an HUD element to never hide it.
   */
  hideHudUnderControls?: boolean;
  /** CSS selector of the game HUD root (default "#pbhud"). */
  hudSelector?: string;
}

interface ButtonConfig {
  id?: string;
  /** aria-label */
  label: string;
  /** Inner HTML (icon + tiny caption). */
  html: string;
  className?: string;
  key?: string;
  mouse?: number;
  /** Keep the key / button down while the finger is down. Default: short tap. */
  hold?: boolean;
  /** Dragging this button also moves the camera (FIRE). */
  look?: boolean;
  /** Works even while paused / collapsed (MENU). */
  always?: boolean;
  onTap?: () => void;
}

const ICON_CLOSE = `
  <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
    <path d="M18 6L6 18M6 6l12 12"/>
  </svg>`;

const clamp = (v: number, min: number, max: number) =>
  Math.max(min, Math.min(max, v));

const TAP_MS = 70;

type PopoverElement = HTMLElement & {
  showPopover?: () => void;
  hidePopover?: () => void;
};

/** Elements a finger must never "steal" from the page. */
const INTERACTIVE =
  'button, a, input, select, textarea, label, summary, [role="button"], [contenteditable="true"], [data-vkm-ignore]';

export class VirtualKeyMapping {
  private root: HTMLDivElement | null = null;
  private style: HTMLStyleElement | null = null;
  private hud: HTMLDivElement | null = null;
  private ghost: HTMLDivElement | null = null;
  private joy: HTMLDivElement | null = null;
  private stick: HTMLDivElement | null = null;
  private sendBtn: HTMLButtonElement | null = null;
  private closeChatBtn: HTMLButtonElement | null = null;
  private gyroMode: GyroMode = "off";
  private gyroSensitivity = 1.2;
  private gyroInvertX = false;
  private gyroInvertY = false;
  private gyroSwapAxes = false;
  private gyroActiveListener = false;
  private gyroPermAttempted = false;
  private nativeGyroActive = false;
  private lastGyroAt = 0;
  private pttBox: HTMLDivElement | null = null;
  private pttTalkBtn: HTMLButtonElement | null = null;
  private pttScopeBtn: HTMLButtonElement | null = null;
  private pttMuteBtn: HTMLButtonElement | null = null;
  private pttPointerId: number | null = null;
  private pttHandlers: {
    onStart: () => void;
    onStop: () => void;
    onToggleScope: () => void;
    onToggleMute: () => void;
  } | null = null;
  private latestVoiceState: VoiceUiState | null = null;
  private weaponSlotBtns: HTMLButtonElement[] = [];
  private extBtn: HTMLButtonElement | null = null;
  private crouchBtn: HTMLButtonElement | null = null;
  private lastActiveSlot = -1;
  private lastHasC4: boolean | null = null;
  private lastExtActive: boolean | null = null;
  private floatJoy: HTMLDivElement | null = null;

  private abort: AbortController | null = null;
  private chatTimer = 0;

  // Gesture tracking (document level)
  private joyPointer: number | null = null;
  private joyCenter = { x: 0, y: 0 };
  private joyBoundsCached: { x: number; y: number; r: number } | null = null;
  private syncTick = 0;
  private lookPointers = new Map<number, { x: number; y: number }>();

  // Anything that must be released on blur / pause / destroy
  private releasers = new Set<() => void>();
  private mouseHolders = new Map<number, Set<string>>();

  private enabled = false;
  private destroyed = false;
  private playing = false;
  private paused = false;
  private collapsed = false;
  private hudEditorOpen = false;
  private respawnOpen = false;
  private matchEnded = false;
  private showFireLeft = false;
  private hudStyle: HudStyle = "gold";
  private keymapperClean = false;
  private quickScopeBtnEnabled = false;
  private quickScopeBtnEl: HTMLButtonElement | null = null;
  private quickScopeTimers: number[] = [];
  private hiddenIds: string[] = [];
  private joystickMode: JoystickMode = "fixed";
  private autoSprint = false;
  private walkThreshold = 0.6;
  private standOnMove = true;
  private touchSensitivity = 1.0;
  private crouchLatched = false;
  private autoSprinting = false;
  private autoSprintHoldSince = 0;
  private walkBtnHeld = false;
  private joyWalking = false;
  private hudOffsets: Record<string, HudOffset> = {};
  private hudScales: Record<string, number> = {};
  private hudOpacities: Record<string, number> = {};

  private sensitivityX: number;
  private sensitivityY: number;
  private invertY: boolean;
  private joystickSize: number;
  private deadzone: number;
  private directionThreshold: number;
  private showControls: boolean;
  private opacity: number;
  private uiScale: number;
  private haptics: boolean;
  private hideHudUnderControls: boolean;
  private hudSelector: string;

  /** Fallback menu state when window.__pb is not available. */
  private localMenu = false;

  private hudHidden = new Set<Element>();
  private hudTick = 0;
  private stateSig = "";
  private wasActive = false;
  private lastNativeGyroSent: boolean | null = null;
  private chatMissingSince = 0;
  private lastFsEl: Element | null = null;
  private joyCaptured = false;
  private viewW = typeof window !== "undefined" ? window.innerWidth : 900;
  private origRequestLock: ((...args: unknown[]) => unknown) | null = null;
  /** Until this time the game's menu state may lag behind our own open / close request. */
  private menuIntentUntil = 0;

  private readonly keys = {
    forward: PB_KEYS.forward[0],
    back: PB_KEYS.back[0],
    left: PB_KEYS.left[0],
    right: PB_KEYS.right[0],
    jump: PB_KEYS.jump[0],
    crouch: PB_KEYS.crouch[0],
    walk: PB_KEYS.walk[0],
    reload: PB_KEYS.reload[0],
    lastWeapon: PB_KEYS.lastWeapon[0],
    drop: PB_KEYS.drop[0],
    action: PB_KEYS.action[0],
    extension: PB_KEYS.extension[0],
    extension2: PB_KEYS.extension2[0],
    turn180: PB_KEYS.turn180[0],
    /** Ganti senjata (T): PB_KEYS.change dari keymap.ts, fallback keyboard T. */
    dualWeapon:
      (PB_KEYS as unknown as Record<string, string[] | undefined>).change?.[0] ??
      (PB_KEYS as unknown as Record<string, string[] | undefined>).dualWeapon?.[0] ??
      "KeyT",
    scoreboard: PB_KEYS.scoreboard[0],
  };

  constructor(
    private readonly input: Input,
    options: VirtualKeyMappingOptions = {},
  ) {
    this.sensitivityX = options.sensitivityX ?? 1.15;
    this.sensitivityY = options.sensitivityY ?? 0.95;
    this.invertY = options.invertY ?? false;

    this.joystickSize = options.joystickSize ?? 135;
    this.deadzone = clamp(options.deadzone ?? 0.16, 0, 0.9);
    this.directionThreshold = clamp(options.directionThreshold ?? 0.3, 0.05, 0.95);

    this.showControls = options.showControls ?? true;

    this.opacity = clamp(options.opacity ?? 0.8, 0.25, 1);
    this.uiScale = clamp(options.scale ?? 1, 0.7, 1.5);
    this.haptics = options.haptics ?? true;
    this.hideHudUnderControls = options.hideHudUnderControls ?? false;
    this.hudSelector = options.hudSelector ?? "#pbhud";
  }

  // ==========================================================
  // PUBLIC API
  // ==========================================================

  mount(): void {
    if (this.root || this.destroyed) return;

    this.viewW = typeof window !== "undefined" ? window.innerWidth : 900;
    this.abort = new AbortController();

    this.blockPointerLock();

    this.createStyle();
    this.createUI();
    this.loadHudLayout();
    this.applyVars();
    if (
      this.gyroMode !== "off" &&
      typeof DeviceMotionEvent !== "undefined" &&
      typeof (DeviceMotionEvent as unknown as { requestPermission?: unknown }).requestPermission !== "function"
    ) {
      void this.enableGyroSensor();
    }
    this.bindGlobalEvents();
    (window as unknown as { __pbNativeGyro?: (wx: number, wy: number, wz: number, dt: number) => void }).__pbNativeGyro = (wx, wy, wz, dt) => {
      this.nativeGyroActive = true;
      this.applyGyroSample(wx, wy, wz, clamp(dt, 0.001, 0.05));
    };

    this.enabled = true;

    // Touch has no Pointer Lock: the "Click to Play" blocker is dismissed by our own tap.
    const blocker = document.getElementById("blocker");
    if (!blocker || blocker.classList.contains("hidden")) {
      this.startPlay();
    } else {
      this.syncState();
    }

    this.chatTimer = window.setInterval(() => {
      this.syncState();
      this.syncWithGame();

      this.watchdog();

      // HUD can be rebuilt by the game: rescan about every 1.6 s
      if (++this.hudTick % 8 === 0) this.scanHud();
    }, 200);
  }

  destroy(): void {
    if (this.destroyed) return;

    this.destroyed = true;
    this.enabled = false;
    this.playing = false;

    window.clearInterval(this.chatTimer);
    this.abort?.abort();
    this.abort = null;

    this.releaseAll();
    this.input.setTouchLock(false);
    this.clearHud();
    this.restorePointerLock();

    document.documentElement.style.touchAction = "";
    document.documentElement.style.overscrollBehavior = "";

    this.root?.remove();
    this.style?.remove();

    this.root = null;
    this.style = null;
    this.hud = null;
    this.ghost = null;
    this.joy = null;
    this.floatJoy = null;
    this.stick = null;
    this.sendBtn = null;
    this.closeChatBtn = null;
    this.pttBox = null;
    this.pttTalkBtn = null;
    this.pttScopeBtn = null;
    this.pttMuteBtn = null;
    this.pttPointerId = null;
    this.pttHandlers = null;
    this.latestVoiceState = null;
    this.weaponSlotBtns = [];
    this.extBtn = null;
    this.crouchBtn = null;
    this.quickScopeBtnEl = null;
    this.lastActiveSlot = -1;
    this.lastHasC4 = null;
    this.lastExtActive = null;
    this.gyroActiveListener = false;
    this.nativeGyroActive = false;
    delete (window as unknown as { __pbNativeGyro?: unknown }).__pbNativeGyro;
    if (this.lastNativeGyroSent !== false) {
      this.lastNativeGyroSent = false;
      (window as unknown as { PbNative?: { setGyroActive?: (on: boolean) => void } }).PbNative?.setGyroActive?.(false);
    }
  }

  setEnabled(enabled: boolean): void {
    this.enabled = enabled;

    if (!enabled) {
      this.releaseAll();
    }

    this.input.setTouchLock(enabled && this.playing && !this.paused);
    this.syncState();
  }

  setSensitivity(x: number, y = x): void {
    this.sensitivityX = clamp(x, 0.1, 4);
    this.sensitivityY = clamp(y, 0.1, 4);
  }

  setInvertY(value: boolean): void {
    this.invertY = value;
  }

  setOpacity(value: number): void {
    this.opacity = clamp(value, 0.25, 1);
    this.applyVars();
  }

  setScale(value: number): void {
    this.uiScale = clamp(value, 0.7, 1.5);
    this.applyVars();
  }

  setPttHandlers(
    handlers: {
      onStart: () => void;
      onStop: () => void;
      onToggleScope: () => void;
      onToggleMute: () => void;
    } | null
  ): void {
    this.pttHandlers = handlers;
    if (this.latestVoiceState) {
      this.syncVoiceUi(this.latestVoiceState);
    }
  }

  syncVoiceUi(st: VoiceUiState): void {
    this.latestVoiceState = st;
    if (this.pttTalkBtn) {
      this.pttTalkBtn.classList.toggle("vkm-ptt-on", st.talking);
      this.pttTalkBtn.classList.toggle("vkm-ptt-offline", !st.online);
      this.pttTalkBtn.style.setProperty("--vkm-ptt-lvl", st.level.toFixed(2));
      const lbl = this.pttTalkBtn.querySelector<HTMLElement>(".vkm-ptt-lbl");
      if (lbl) {
        lbl.textContent = st.talking ? (st.scope === "all" ? "ALL..." : "Bicara...") : "Bicara";
      }
    }
    if (this.pttScopeBtn) {
      this.pttScopeBtn.textContent = st.scope === "all" ? "ALL" : "TIM";
      this.pttScopeBtn.classList.toggle("vkm-ptt-all", st.scope === "all");
    }
    if (this.pttMuteBtn) {
      const nextLabel = st.muted ? "Nyalakan suara" : "Bisukan suara";
      if (this.pttMuteBtn.getAttribute("aria-label") !== nextLabel) {
        this.pttMuteBtn.innerHTML = st.muted ? ICON.speakerOff : ICON.speakerOn;
        this.pttMuteBtn.classList.toggle("vkm-ptt-muted", st.muted);
        this.pttMuteBtn.setAttribute("aria-label", nextLabel);
      }
    }
  }

  /** Hide / show every on-screen button (joystick + look keep working). */
  setCollapsed(value: boolean): void {
    this.collapsed = value;
    this.syncState();
  }

  /**
   * MENU button = the Escape key. Closed -> opens the game's ESC menu,
   * open -> closes it. No separate "resume" button.
   */
  toggleMenu(): void {
    if (!this.playing || this.destroyed) return;

    this.hardReset();

    if (this.paused) {
      this.closeMenu();
    } else {
      this.openMenu();
    }
  }

  /** Open the game's ESC menu (touch equivalent of leaving Pointer Lock). */
  pause(): void {
    if (this.playing && !this.paused) this.openMenu();
  }

  /** Close the game's ESC menu. */
  resume(): void {
    if (this.playing && this.paused) this.closeMenu();
  }

  private openMenu(): void {
    this.localMenu = true;
    this.menuIntentUntil = performance.now() + 500;
    this.setMenuOpen(true);

    // game.ts listens to pointerlockchange and opens the ESC menu when the pointer is free
    document.dispatchEvent(new Event("pointerlockchange"));
  }

  private closeMenu(): void {
    this.localMenu = false;
    this.menuIntentUntil = performance.now() + 500;

    // 1) the game's own "locked again while the ESC menu is up -> close it" path
    this.fakePointerLockChange();

    // 2) fallback: the game's Escape handler. Skipped when step 1 already closed the menu,
    //    otherwise a toggle-style Escape handler would re-open it right away.
    const g = this.game();
    if (!g?.escMenu || g.escMenu.isOpen) this.tapKeyEvent("Escape");

    this.setMenuOpen(false);

    // 3) last resort: still open after the events -> close it directly
    window.setTimeout(() => {
      const g = this.game();

      if (this.destroyed || !g?.escMenu?.isOpen) return;

      try {
        g.escMenu.close();
      } catch {
        // ignore
      }
    }, 150);
  }

  /** Controls follow the menu: hidden + touch-lock off while it is open. */
  private setMenuOpen(open: boolean): void {
    this.paused = open;

    this.releaseAll();
    this.input.setTouchLock(this.enabled && this.playing && !open);
    this.syncState();

    // The game's menu may live in the top layer too: be the LAST layer so MENU stays reachable
    if (open) {
      window.setTimeout(() => {
        if (!this.destroyed && this.paused) this.attachRoot(true);
      }, 80);
    }
  }

  /**
   * Touch mode never uses the real Pointer Lock. If the game (menu "LANJUT", chat, a click on
   * the canvas...) asks for it anyway, the browser freezes clientX / clientY and shows
   * "... has control of your pointer": the joystick and every button then stop matching the
   * finger. While the controls are enabled, requestPointerLock becomes a harmless no-op.
   */
  private blockPointerLock(): void {
    const proto = Element.prototype as unknown as {
      requestPointerLock?: (...args: unknown[]) => unknown;
    };

    if (typeof proto.requestPointerLock !== "function" || this.origRequestLock) return;

    const orig = proto.requestPointerLock;
    const self = this;

    this.origRequestLock = orig;

    proto.requestPointerLock = function (this: Element, ...args: unknown[]) {
      if (self.enabled && !self.destroyed) return Promise.resolve();
      return orig.apply(this, args);
    };

    // A lock that is already active (taken before mount) is released once, quietly.
    if (document.pointerLockElement) {
      try {
        document.exitPointerLock();
      } catch {
        // ignore
      }
    }
  }

  private restorePointerLock(): void {
    if (!this.origRequestLock) return;

    (Element.prototype as unknown as {
      requestPointerLock?: (...args: unknown[]) => unknown;
    }).requestPointerLock = this.origRequestLock;

    this.origRequestLock = null;
  }

  /** Self-heal: a joystick whose finger is gone (lost pointerup) never stays stuck. */
  private watchdog(): void {
    if (this.joyPointer === null || !this.joyCaptured || !this.ghost) return;

    let held = false;

    try {
      held = this.ghost.hasPointerCapture(this.joyPointer);
    } catch {
      // ignore
    }

    if (!held) this.resetJoystick();
  }

  /** The Game instance exposed by main.ts (window.__pb), if any. */
  private game(): any {
    return (window as unknown as { __pb?: any }).__pb;
  }

  private fakePointerLockChange(): void {
    try {
      Object.defineProperty(document, "pointerLockElement", {
        configurable: true,
        get: () => document.body,
      });

      document.dispatchEvent(new Event("pointerlockchange"));
    } finally {
      // restore the real (prototype) getter
      delete (document as unknown as Record<string, unknown>).pointerLockElement;
    }
  }

  /**
   * Follow the game's REAL menu state, however it changed (MENU button, the menu's own
   * buttons, a keyboard Esc...), so the controls can never disagree with the game.
   */
  private syncWithGame(): void {
    if (!this.playing || !this.enabled) return;

    const g = this.game();
    const editorOpen = document.documentElement.dataset.pbHudEditor === "1";
    const respawnOpen = document.documentElement.dataset.pbRespawnOpen === "1" || !!g?.respawnMenu?.isOpen;
    if (editorOpen !== this.hudEditorOpen || respawnOpen !== this.respawnOpen) {
      this.syncState();
    }
    if (editorOpen || respawnOpen) return;

    this.syncWeaponSlots(g);

    const open = g?.escMenu ? !!g.escMenu.isOpen : this.localMenu;

    if (open === this.paused) return;

    // Our own open / close request is still travelling through the game: do not let the
    // lagging game state flip us back (that flapping reset the analog over and over).
    if (performance.now() < this.menuIntentUntil) return;

    this.setMenuOpen(open);
  }

  private syncWeaponSlots(g: any): void {
    if (this.weaponSlotBtns.length === 0) return;
    const hud = g?.pbWeapons?.()?.getHudState?.();
    if (!hud) return;
    const activeSlot = typeof hud.slot === "number" ? hud.slot : -1;
    if (activeSlot !== this.lastActiveSlot) {
      this.lastActiveSlot = activeSlot;
      for (let i = 0; i < this.weaponSlotBtns.length; i++) {
        this.weaponSlotBtns[i].classList.toggle("vkm-active", i === activeSlot);
      }
    }
    const c4Btn = this.weaponSlotBtns[5];
    if (c4Btn) {
      const hasC4 = Array.isArray(hud.slots) && hud.slots.some((s: { slot?: number }) => s?.slot === 5);
      if (hasC4 !== this.lastHasC4) {
        this.lastHasC4 = hasC4;
        c4Btn.style.display = hasC4 && !isItemHidden({ hiddenIds: this.hiddenIds }, "weap-6") ? "" : "none";
      }
    }
    if (this.extBtn) {
      const extOn = hud.dual === "both" || hud.dual === "alt" || !!hud.laserOn;
      if (extOn !== this.lastExtActive) {
        this.lastExtActive = extOn;
        this.extBtn.classList.toggle("vkm-active", extOn);
      }
    }
  }

  /** Drop every held key / pointer and every visual "pressed" state. */
  private hardReset(): void {
    this.releaseAll();

    this.root
      ?.querySelectorAll(".vkm-on")
      .forEach((el) => el.classList.remove("vkm-on"));

    this.attachRoot();
    this.applyVars();
  }

  // ==========================================================
  // STATE
  // ==========================================================

  private get active(): boolean {
    return (
      this.enabled &&
      this.playing &&
      !this.paused &&
      !this.hudEditorOpen &&
      !this.respawnOpen &&
      !this.matchEnded &&
      !this.destroyed &&
      !this.input.chatOpen
    );
  }

  private startPlay(): void {
    if (this.playing) return;

    this.playing = true;
    this.paused = false;

    document.getElementById("blocker")?.classList.add("hidden");

    this.input.setTouchLock(true);
    this.syncState();
  }

  /**
   * Chat / menu opened or closed (by our buttons, the game, or the keyboard): every transition
   * starts from a clean slate, so no stale pointer, key or "pressed" look survives into the next
   * state and the analog never follows a dead finger. Also called right before a touch is
   * handled, so a transition the 150 ms timer has not seen yet can never wipe a fresh touch.
   */
  private syncTransition(): void {
    const nowActive = this.active;

    if (nowActive === this.wasActive) return;

    this.wasActive = nowActive;

    this.releaseAll();

    this.root
      ?.querySelectorAll(".vkm-on")
      .forEach((el) => el.classList.remove("vkm-on"));
  }

  private syncNativeGyro(): void {
    const want = !this.destroyed && this.enabled && this.playing && !this.paused && !this.hudEditorOpen && !this.matchEnded && this.gyroMode !== "off";
    if (want === this.lastNativeGyroSent) return;
    this.lastNativeGyroSent = want;
    (window as unknown as { PbNative?: { setGyroActive?: (on: boolean) => void } }).PbNative?.setGyroActive?.(want);
  }

  private syncState(): void {
    const root = this.root;
    if (!root) return;

    const ended = document.body.dataset.pbMatchEnded === "1" || !!(window as unknown as { __pb?: { finalOn?: boolean } }).__pb?.finalOn;
    if (ended !== this.matchEnded) {
      this.matchEnded = ended;
      if (ended) {
        this.releaseAll();
        this.input.setTouchLock(false);
        if (root.matches(":popover-open")) root.hidePopover?.();
      } else if (!this.hudEditorOpen) {
        this.input.setTouchLock(this.enabled && this.playing && !this.paused);
      }
    }

    const editorOpen = document.documentElement.dataset.pbHudEditor === "1";
    const respawnOpen = document.documentElement.dataset.pbRespawnOpen === "1" || !!this.game()?.respawnMenu?.isOpen;
    if (respawnOpen !== this.respawnOpen) {
      this.respawnOpen = respawnOpen;
      if (respawnOpen) {
        this.releaseAll();
        this.input.setTouchLock(false);
      } else if (!this.hudEditorOpen && !this.matchEnded) {
        this.input.setTouchLock(this.enabled && this.playing && !this.paused);
      }
    }
    if (editorOpen !== this.hudEditorOpen) {
      this.hudEditorOpen = editorOpen;
      if (editorOpen) {
        this.releaseAll();
        this.input.setTouchLock(false);
      } else {
        this.loadHudLayout();
        this.applyVars();
        this.input.setTouchLock(this.enabled && this.playing && !this.paused && !this.matchEnded && !this.respawnOpen);
      }
    }

    // Self-heal DOM/popover attachment if Android WebView, fullscreen, or back-gesture dismissed :popover-open.
    if (this.enabled && !this.destroyed && !this.matchEnded) {
      const hasPop = root.hasAttribute("popover");
      const badPop = hasPop && (!document.fullscreenElement || !root.matches(":popover-open"));
      if (!root.isConnected || badPop) {
        this.attachRoot(false);
      } else if (!editorOpen && hasPop && this.syncTick % 12 === 0 && getComputedStyle(root).display === "none") {
        root.removeAttribute("popover");
      }
      this.syncTick++;
      if (!this.playing) {
        const blocker = document.getElementById("blocker");
        if (!blocker || blocker.classList.contains("hidden") || blocker.style.display === "none") {
          this.startPlay();
          return;
        }
      }
      if (this.input.chatOpen) {
        const f = this.chatField();
        const visible = !!f && (f.offsetParent !== null || getComputedStyle(f).position === "fixed");
        if (visible) {
          this.chatMissingSince = 0;
        } else {
          const now = performance.now();
          if (this.chatMissingSince === 0) this.chatMissingSince = now;
          else if (now - this.chatMissingSince >= 500) {
            this.chatMissingSince = 0;
            this.input.setChatOpen(false);
          }
        }
      } else {
        this.chatMissingSince = 0;
      }
    }

    this.syncNativeGyro();

    root.classList.toggle("vkm-off", !this.enabled || this.hudEditorOpen || this.matchEnded);
    root.classList.toggle("vkm-respawn", this.respawnOpen);
    root.classList.toggle("vkm-idle", !this.playing);
    root.classList.toggle("vkm-paused", this.playing && this.paused);
    root.classList.toggle("vkm-collapsed", this.collapsed);
    root.classList.toggle("vkm-chat", this.input.chatOpen);

    this.syncTransition();

    if (this.input.chatOpen) this.positionSend();

    // The game may bring "Click to Play" back after the menu closes: it would swallow every touch
    if (this.playing && !this.paused && !this.hudEditorOpen && !this.respawnOpen && !this.matchEnded) {
      document.getElementById("blocker")?.classList.add("hidden");
    }

    // Controls shown / hidden -> HUD under them hides / comes back right away
    const sig = [
      this.enabled,
      this.playing,
      this.paused,
      this.collapsed,
      this.respawnOpen,
      this.matchEnded,
      this.input.chatOpen,
    ].join();

    if (sig !== this.stateSig) {
      this.stateSig = sig;
      this.scanHud();
    }
  }

  // ==========================================================
  // HUD UNDER THE CONTROLS
  // ==========================================================

  private clearHud(): void {
    for (const el of this.hudHidden) el.classList.remove("vkm-under");
    this.hudHidden.clear();
  }

  /**
   * Hide HUD widgets that are (mostly) covered by an on-screen button, so the game HUD
   * does not show through / clutter behind the controls. Big containers are walked into,
   * small widgets are hidden whole when >= 25% of them is covered.
   */
  private scanHud(): void {
    const root = this.root;

    if (!root) return;

    if (!this.hideHudUnderControls) {
      this.clearHud();
      return;
    }

    const hudRoot = document.querySelector(this.hudSelector);
    const showing =
      this.enabled &&
      this.playing &&
      !this.paused &&
      !this.collapsed &&
      !this.input.chatOpen;

    if (!hudRoot || !showing) {
      this.clearHud();
      return;
    }

    const rects: DOMRect[] = [];

    root.querySelectorAll(".vkm-btn").forEach((b) => {
      const r = b.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) rects.push(r);
    });

    const W = window.innerWidth;
    const H = window.innerHeight;
    const pad = 4;
    const next = new Set<Element>();

    const visit = (el: Element, depth: number): void => {
      if (depth > 6 || el.hasAttribute("data-vkm-keep")) return;

      const r = el.getBoundingClientRect();
      const kids = () => {
        for (const c of Array.from(el.children)) visit(c, depth + 1);
      };

      // zero-size wrapper (position:fixed children) or a big layout container: look inside
      if (r.width < 1 || r.height < 1 || r.width >= W * 0.6 || r.height >= H * 0.6) {
        kids();
        return;
      }

      let covered = 0;

      for (const b of rects) {
        const w = Math.min(r.right, b.right + pad) - Math.max(r.left, b.left - pad);
        const h = Math.min(r.bottom, b.bottom + pad) - Math.max(r.top, b.top - pad);
        if (w > 0 && h > 0) covered += w * h;
      }

      if (covered / (r.width * r.height) >= 0.25) {
        next.add(el);
      } else if (covered > 0) {
        kids(); // partly covered container: only hide the child widgets that are covered
      }
    };

    for (const c of Array.from(hudRoot.children)) visit(c, 0);

    for (const el of this.hudHidden) {
      if (!next.has(el)) el.classList.remove("vkm-under");
    }

    for (const el of next) el.classList.add("vkm-under");

    this.hudHidden = next;
  }

  private opacityOf(id: string): number {
    return getItemOpacity({ opacity: this.opacity, opacities: this.hudOpacities }, id);
  }

  private scaleOf(id: string): number {
    return getItemScale({ scale: this.uiScale, scales: this.hudScales }, id);
  }

  private applyVars(): void {
    if (!this.root) return;

    const size = this.joystickSize * this.scaleOf("joy");

    this.root.style.setProperty("--vkm-s", String(this.uiScale));
    this.root.style.setProperty("--vkm-o", String(this.opacity));
    this.root.style.setProperty("--vkm-size", `${size}px`);
    this.applyOffsets();
  }

  private buzz(): void {
    if (!this.haptics) return;

    try {
      navigator.vibrate?.(8);
    } catch {
      // not supported
    }
  }

  /** KeyboardEvent that also carries keyCode / which (many handlers still read them). */
  private makeKeyEvent(type: string, code: string): KeyboardEvent {
    const letter = /^Key([A-Z])$/.exec(code)?.[1];
    const digit = /^Digit([0-9])$/.exec(code)?.[1];
    const keyCode =
      code === "Escape" ? 27 : code === "Enter" ? 13 : letter ? letter.charCodeAt(0) : digit ? 48 + Number(digit) : 0;

    const ev = new KeyboardEvent(type, {
      code,
      key: letter ? letter.toLowerCase() : digit ?? code,
      bubbles: true,
      cancelable: true,
    });

    for (const prop of ["keyCode", "which", "charCode"] as const) {
      try {
        Object.defineProperty(ev, prop, {
          get: () => (prop === "charCode" && type !== "keypress" ? 0 : keyCode),
        });
      } catch {
        // ignore
      }
    }

    return ev;
  }

  /** Synthetic key for the game's own keydown listeners (Esc, Enter). */
  private tapKeyEvent(code: string, target: EventTarget = document.body, holdMs = 30): void {
    target.dispatchEvent(this.makeKeyEvent("keydown", code));

    if (code === "Enter") {
      target.dispatchEvent(this.makeKeyEvent("keypress", code));
    }

    window.setTimeout(
      () => target.dispatchEvent(this.makeKeyEvent("keyup", code)),
      holdMs,
    );
  }

  // ==========================================================
  // STYLE
  // ==========================================================

  private createStyle(): void {
    this.style = document.createElement("style");

    this.style.textContent = `
      .vkm-root {
        --vkm-s: 1;
        --vkm-o: .8;
        --vkm-size: 135px;
        --vkm-l: 4px;
        --vkm-r: 4px;
        --vkm-t: 4px;
        --vkm-b: 4px;
        --vkm-accent: #22d3ee;
        --vkm-fire: #fb4a3a;

        position: fixed;
        inset: 0;
        z-index: 2147483640;
        overflow: hidden;
        contain: layout style;
        /* Transparent to touches: everything under the controls keeps working. */
        pointer-events: none;
        user-select: none;
        -webkit-user-select: none;
        -webkit-touch-callout: none;
        font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
        color: #fff;
      }

      .vkm-hud {
        contain: layout style;
      }

      /* Popover (top layer) resets: the UA centres / pads / borders popovers */
      .vkm-root[popover] {
        position: fixed;
        inset: 0;
        margin: 0;
        padding: 0;
        border: 0;
        width: 100%;
        height: 100%;
        max-width: none;
        max-height: none;
        background: transparent;
        overflow: hidden;
        color: #fff;
      }

      .vkm-root * {
        box-sizing: border-box;
        -webkit-tap-highlight-color: transparent;
      }

      .vkm-root.vkm-off { display: none; }

      /* Chat open: every control goes away (nothing can steal the keyboard's touches),
         only the Send button stays. The root itself never takes touches. */
      .vkm-root.vkm-chat .vkm-hud,
      .vkm-root.vkm-chat .vkm-ghost,
      .vkm-root.vkm-chat .vkm-joy,
      .vkm-root.vkm-chat .vkm-rotate { display: none; }

      /* Before "Click to Play" / during respawn weapon menu: nothing but the page itself */
      .vkm-root.vkm-idle .vkm-hud,
      .vkm-root.vkm-idle .vkm-ghost,
      .vkm-root.vkm-respawn .vkm-hud,
      .vkm-root.vkm-respawn .vkm-ghost,
      .vkm-root.vkm-respawn .vkm-joy,
      .vkm-root.vkm-respawn .vkm-rotate { display: none; }

      /* Game HUD widgets covered by the controls (class added to elements outside the root) */
      .vkm-under {
        opacity: 0 !important;
        pointer-events: none !important;
      }

      /* ---------- Buttons ---------- */
      .vkm-btn {
        position: absolute;
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 2px;
        padding: 2px;
        margin: 0;
        color: #f8fafc;
        font: 700 calc(9px * var(--vkm-item-s, var(--vkm-s))) / 1 system-ui, sans-serif;
        letter-spacing: .02em;
        background: rgba(14, 19, 28, .82);
        border: 2px solid rgba(255, 255, 255, .82);
        border-radius: 12px;
        box-shadow: none;
        opacity: var(--vkm-item-o, var(--vkm-o));
        pointer-events: auto;
        touch-action: none;
        cursor: pointer;
        transition: none;
      }

      .vkm-btn:focus { outline: none; }

      .vkm-btn svg {
        width: 44%;
        height: 44%;
        fill: none;
        stroke: currentColor;
        stroke-width: 2.1;
        stroke-linecap: round;
        stroke-linejoin: round;
        pointer-events: none;
        flex: none;
      }

      .vkm-lbl {
        font-size: calc(8.2px * var(--vkm-item-s, var(--vkm-s)));
        font-weight: 700;
        line-height: 1;
        letter-spacing: .01em;
        color: #f8fafc;
        text-shadow: 0 1px 2px rgba(0, 0, 0, .9);
        white-space: nowrap;
        pointer-events: none;
      }

      /* icon-only small buttons: bigger glyph + slot number badge */
      .vkm-num svg { width: 52%; height: 52%; stroke-width: 2; }
      .vkm-badge {
        position: absolute;
        left: 4px;
        top: 2px;
        font-size: calc(8px * var(--vkm-item-s, var(--vkm-s)));
        font-weight: 800;
        line-height: 1;
        opacity: .85;
        pointer-events: none;
      }
      .vkm-slotnum { font-size: calc(14px * var(--vkm-item-s, var(--vkm-s))); }

      .vkm-btn.vkm-on {
        opacity: 1;
        transform: scale(.92);
        border-color: #22E5F5;
        background: rgba(12, 82, 108, .90);
        box-shadow: none;
      }

      .vkm-round { border-radius: 50%; }

      .vkm-fire {
        color: #fff;
        border: 2.5px solid #22E5F5;
        background: rgba(14, 38, 50, .86);
        box-shadow: none;
      }
      .vkm-fire svg { width: 44%; height: 44%; }
      .vkm-fire .vkm-lbl { font-size: calc(10px * var(--vkm-item-s, var(--vkm-s))); font-weight: 800; }
      .vkm-fire.vkm-on {
        border-color: #fff;
        background: rgba(14, 128, 158, .92);
        box-shadow: none;
      }

      .vkm-amber {
        border: 2.5px solid #FBBF24;
        background: rgba(48, 34, 12, .86);
        box-shadow: none;
      }
      .vkm-amber.vkm-on {
        border-color: #fff;
        background: rgba(180, 102, 8, .92);
        box-shadow: none;
      }

      .vkm-crimson {
        color: #fff;
        border: 2.5px solid #ef4444;
        background: rgba(52, 14, 18, .86);
        box-shadow: none;
      }
      .vkm-crimson.vkm-on {
        border-color: #fff;
        background: rgba(185, 28, 28, .92);
        box-shadow: none;
      }

      .vkm-num {
        font-size: calc(13px * var(--vkm-item-s, var(--vkm-s)));
        border-radius: 10px;
      }

      /* ---------- Chat send & close buttons ---------- */
      .vkm-send,
      .vkm-chat-close {
        position: absolute;
        left: 0;
        top: 0;
        display: none;
        align-items: center;
        justify-content: center;
        width: 44px;
        height: 44px;
        padding: 0;
        margin: 0;
        color: #fff;
        border: 1.5px solid rgba(255,255,255,.55);
        border-radius: 50%;
        pointer-events: auto;
        touch-action: none;
        cursor: pointer;
        z-index: 8;
      }
      .vkm-send {
        background: linear-gradient(160deg, #35d9f2, #0b8fb0);
        box-shadow: 0 6px 18px rgba(0,0,0,.4), 0 0 14px rgba(34,211,238,.45);
      }
      .vkm-chat-close {
        background: linear-gradient(160deg, #f87171, #b91c1c);
        box-shadow: 0 6px 18px rgba(0,0,0,.4), 0 0 14px rgba(248,113,113,.38);
      }
      .vkm-send:focus,
      .vkm-chat-close:focus { outline: none; }
      .vkm-send svg,
      .vkm-chat-close svg {
        width: 20px;
        height: 20px;
        fill: none;
        stroke: currentColor;
        stroke-width: 2.2;
        stroke-linecap: round;
        stroke-linejoin: round;
        pointer-events: none;
      }
      .vkm-send.vkm-on,
      .vkm-chat-close.vkm-on { transform: scale(.92); filter: brightness(1.15); }
      .vkm-root.vkm-chat .vkm-send,
      .vkm-root.vkm-chat .vkm-chat-close { display: flex; }
      .vkm-root.vkm-idle .vkm-send,
      .vkm-root.vkm-idle .vkm-chat-close { display: none; }

      /* ---------- Top bars ---------- */
      .vkm-top {
        position: absolute;
        top: var(--vkm-t);
        left: 50%;
        transform: translateX(-50%);
        display: flex;
        gap: calc(6px * var(--vkm-item-s, var(--vkm-s)));
        pointer-events: none;
        z-index: 4;
      }
      .vkm-top .vkm-btn {
        position: relative;
        width: calc(40px * var(--vkm-item-s, var(--vkm-s)));
        height: calc(40px * var(--vkm-item-s, var(--vkm-s)));
        border-radius: 50%;
      }

      .vkm-row {
        position: absolute;
        display: flex;
        gap: calc(6px * var(--vkm-item-s, var(--vkm-s)));
        pointer-events: none;
      }
      .vkm-row .vkm-btn {
        position: relative;
        width: calc(40px * var(--vkm-item-s, var(--vkm-s)));
        height: calc(40px * var(--vkm-item-s, var(--vkm-s)));
        border-radius: 50%;
      }
      .vkm-util  { left: var(--vkm-l); top: calc(var(--vkm-t) + 4px); }
      .vkm-weap-btn {
        border-radius: 10px;
        padding: 2px 2px 3px;
        gap: 1px;
      }
      .vkm-weap-btn svg {
        width: calc(22px * var(--vkm-item-s, var(--vkm-s)));
        height: calc(18px * var(--vkm-item-s, var(--vkm-s)));
        stroke-width: 2;
        flex: none;
      }
      .vkm-weap-lbl {
        font-size: calc(8.5px * var(--vkm-item-s, var(--vkm-s)));
        font-weight: 800;
        letter-spacing: .02em;
        line-height: 1;
        color: #f1f5f9;
        white-space: nowrap;
        pointer-events: none;
      }
      .vkm-weap-btn.vkm-active {
        opacity: 1;
        border-color: #22E5F5;
        background: rgba(16, 52, 68, .88);
        box-shadow: none;
      }
      .vkm-weap-btn.vkm-on {
        opacity: 1;
        transform: scale(.92);
        border-color: var(--vkm-accent);
        background: rgba(16, 86, 110, .90);
        box-shadow: none;
      }
      /* Push-to-Talk Voice Chat bar (bottom-center, replacing old Radio 1/2/3) */
      .vkm-ptt {
        position: absolute;
        left: 50%;
        bottom: calc(var(--vkm-b) + 4px * var(--vkm-s));
        display: flex;
        align-items: center;
        gap: calc(5px * var(--vkm-item-s, var(--vkm-s)));
        opacity: var(--vkm-item-o, var(--vkm-o));
        pointer-events: none;
        z-index: 6;
      }
      .vkm-ptt-talk,
      .vkm-ptt-scope,
      .vkm-ptt-mute {
        pointer-events: auto;
        touch-action: none;
        user-select: none;
        -webkit-user-select: none;
        -webkit-tap-highlight-color: transparent;
        display: flex;
        align-items: center;
        justify-content: center;
        color: #f8fafc;
        border: 1.5px solid var(--vkm-border);
        background: var(--vkm-bg);
        font-family: inherit;
        cursor: pointer;
        box-sizing: border-box;
        transition: transform 0.08s, border-color 0.12s, background 0.12s;
      }
      .vkm-ptt-talk {
        position: relative;
        flex: 1 1 auto;
        height: 100%;
        min-width: 0;
        padding: 0 calc(10px * var(--vkm-item-s, var(--vkm-s)));
        border-radius: 999px;
        gap: calc(5px * var(--vkm-item-s, var(--vkm-s)));
        overflow: hidden;
      }
      .vkm-ptt-talk::after {
        content: "";
        position: absolute;
        left: 10%;
        right: 10%;
        bottom: 2px;
        height: 3px;
        border-radius: 999px;
        background: #34d399;
        transform-origin: left center;
        transform: scaleX(var(--vkm-ptt-lvl, 0));
        opacity: 0.85;
        pointer-events: none;
      }
      .vkm-ptt-talk .vkm-ptt-ico {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: calc(16px * var(--vkm-item-s, var(--vkm-s)));
        height: calc(16px * var(--vkm-item-s, var(--vkm-s)));
        flex: none;
      }
      .vkm-ptt-talk svg,
      .vkm-ptt-mute svg {
        width: 100%;
        height: 100%;
        fill: none;
        stroke: currentColor;
        stroke-width: 2;
        stroke-linecap: round;
        stroke-linejoin: round;
        pointer-events: none;
      }
      .vkm-ptt-lbl {
        font-size: calc(11px * var(--vkm-item-s, var(--vkm-s)));
        font-weight: 800;
        letter-spacing: 0.02em;
        white-space: nowrap;
        pointer-events: none;
      }
      .vkm-ptt-talk.vkm-ptt-on {
        transform: scale(0.96);
        border-color: #10b981;
        background: rgba(6, 78, 59, 0.92);
        color: #ecfdf5;
        box-shadow: 0 0 14px rgba(16, 185, 129, 0.55);
      }
      .vkm-ptt-talk.vkm-ptt-offline {
        opacity: 0.72;
      }
      .vkm-ptt-scope {
        flex: none;
        height: 82%;
        min-width: calc(36px * var(--vkm-item-s, var(--vkm-s)));
        padding: 0 calc(7px * var(--vkm-item-s, var(--vkm-s)));
        border-radius: 999px;
        font-size: calc(10px * var(--vkm-item-s, var(--vkm-s)));
        font-weight: 900;
        color: #67e8f9;
      }
      .vkm-ptt-scope.vkm-ptt-all {
        border-color: rgba(245, 158, 11, 0.85);
        background: rgba(69, 26, 3, 0.88);
        color: #fcd34d;
      }
      .vkm-ptt-mute {
        flex: none;
        height: 82%;
        aspect-ratio: 1;
        padding: calc(7px * var(--vkm-item-s, var(--vkm-s)));
        border-radius: 50%;
      }
      .vkm-ptt-mute.vkm-ptt-muted {
        border-color: rgba(239, 68, 68, 0.85);
        background: rgba(69, 10, 10, 0.88);
        color: #fca5a5;
      }

      .vkm-k { font-size: calc(13px * var(--vkm-item-s, var(--vkm-s))); font-weight: 800; pointer-events: none; }

      /* ---------- Joystick ---------- */
      .vkm-ghost,
      .vkm-joy {
        position: absolute;
        width: var(--vkm-joy-size, var(--vkm-size));
        height: var(--vkm-joy-size, var(--vkm-size));
        border-radius: 50%;
        pointer-events: none;
        border: 2px solid rgba(255, 255, 255, .78);
        background-color: rgba(10, 14, 22, .68);
        background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'%3E%3Cpolygon points='50,8 45,16 55,16' fill='rgba(255,255,255,0.85)'/%3E%3Cpolygon points='50,92 45,84 55,84' fill='rgba(255,255,255,0.85)'/%3E%3Cpolygon points='8,50 16,45 16,55' fill='rgba(255,255,255,0.85)'/%3E%3Cpolygon points='92,50 84,45 84,55' fill='rgba(255,255,255,0.85)'/%3E%3C/svg%3E");
        background-size: 100% 100%;
        box-shadow: none;
      }
      .vkm-ghost {
        left: calc(var(--vkm-l) + 60px * var(--vkm-s));
        bottom: calc(var(--vkm-b) + 12px * var(--vkm-s));
        opacity: var(--vkm-item-o, var(--vkm-o));
        /* the fixed base owns its touch (like a button): no document-level guessing */
        pointer-events: auto;
        touch-action: none;
      }
      /* larger invisible grab area around the base */
      .vkm-ghost::before {
        content: "";
        position: absolute;
        inset: -20%;
        border-radius: 50%;
      }
      .vkm-ghost.vkm-show {
        border-color: #22E5F5;
        box-shadow: none;
      }
      .vkm-ghost::after,
      .vkm-joy::after {
        content: "";
        position: absolute;
        inset: 26%;
        border-radius: 50%;
        border: 1px solid rgba(255, 255, 255, .18);
      }
      .vkm-joy {
        display: none;
        left: 0;
        top: 0;
        opacity: var(--vkm-o);
        will-change: transform;
      }
      .vkm-joy.vkm-show { display: block; }

      .vkm-stick {
        position: absolute;
        left: 30%;
        top: 30%;
        width: 40%;
        height: 40%;
        border-radius: 50%;
        background: #334155;
        border: 2px solid rgba(255, 255, 255, .82);
        box-shadow: none;
        will-change: transform;
        transition: none;
      }
      .vkm-stick.vkm-stick-walk {
        border-color: #facc15 !important;
        background: #ca8a04 !important;
        box-shadow: none !important;
      }
      .vkm-stick.vkm-stick-sprint {
        border-color: #34d399 !important;
        background: #059669 !important;
        box-shadow: none !important;
      }
      .vkm-ghost.vkm-joy-floating-idle {
        opacity: .24 !important;
      }
      .vkm-ghost.vkm-joy-floating-idle.vkm-joy-active-hide {
        opacity: 0 !important;
      }

      /* ---------- PB Mobile Tactical Gold Theme (matching media & Godot HUD) ---------- */
      .vkm-root[data-vkm-style="gold"] .vkm-btn {
        background: rgba(14, 18, 26, .84);
        border: 2px solid rgba(220, 226, 236, .88);
        box-shadow: none;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-round svg {
        width: 41%;
        height: 41%;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-round .vkm-lbl {
        display: block;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-fire {
        border: 2.5px solid #ef4444;
        background: rgba(68, 16, 20, .86);
        box-shadow: none;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-fire svg {
        width: 42%;
        height: 42%;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-fire .vkm-lbl {
        display: block;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-amber {
        border: 2.5px solid #fbbf24;
        background: rgba(56, 40, 12, .86);
        box-shadow: none;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-crimson {
        border: 2.5px solid #ef4444;
        background: rgba(58, 12, 16, .86);
        box-shadow: none;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-weap-btn:not(.vkm-medkit-btn) {
        flex-direction: column;
        justify-content: space-between;
        border-radius: 6px;
        padding: 3px 4px 3px;
        border-color: rgba(152, 162, 178, .68);
        background: rgba(16, 21, 29, .86);
      }
      .vkm-root[data-vkm-style="gold"] .vkm-weap-btn:not(.vkm-medkit-btn) svg {
        width: 78%;
        height: 52%;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-weap-btn:not(.vkm-medkit-btn) .vkm-badge {
        position: static;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: calc(12px * var(--vkm-item-s, var(--vkm-s)));
        height: calc(12px * var(--vkm-item-s, var(--vkm-s)));
        border-radius: 2px;
        background: rgba(203, 213, 225, .86);
        color: #0f172a;
        font-size: calc(8px * var(--vkm-item-s, var(--vkm-s)));
        opacity: 1;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-weap-row {
        width: 100%;
        display: flex;
        align-items: center;
        gap: 3px;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-weap-btn.vkm-active:not(.vkm-medkit-btn) .vkm-badge {
        background: #fbbf24;
        color: #0f172a;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-btn.vkm-active,
      .vkm-root[data-vkm-style="gold"] .vkm-weap-btn.vkm-active {
        border-color: #fbbf24;
        background: rgba(68, 52, 14, .90);
        box-shadow: none;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-btn.vkm-on {
        border-color: #fde68a;
        background: rgba(146, 92, 12, .92);
        box-shadow: none;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-ghost,
      .vkm-root[data-vkm-style="gold"] .vkm-joy {
        border-color: rgba(220, 226, 236, .86);
        background-color: rgba(12, 16, 24, .72);
        background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'%3E%3Cpolygon points='50,8 44,17 56,17' fill='rgba(255,255,255,0.92)'/%3E%3Cpolygon points='50,92 44,83 56,83' fill='rgba(255,255,255,0.92)'/%3E%3Cpolygon points='8,50 17,44 17,56' fill='rgba(255,255,255,0.92)'/%3E%3Cpolygon points='92,50 83,44 83,56' fill='rgba(255,255,255,0.92)'/%3E%3C/svg%3E");
        background-size: 100% 100%;
        box-shadow: none;
      }
      .vkm-root[data-vkm-style="gold"] .vkm-stick {
        background: #475569;
        border: 2px solid rgba(226, 232, 240, .88);
        box-shadow: none;
      }

      /* ---------- ESC menu open: only the MENU button stays ---------- */
      .vkm-root.vkm-paused .vkm-hud > :not(.vkm-menu-btn),
      .vkm-root.vkm-paused .vkm-ghost { display: none; }
      .vkm-root.vkm-paused .vkm-menu-btn {
        opacity: 1;
        border-color: var(--vkm-accent);
        box-shadow: 0 0 16px rgba(34,211,238,.6);
      }

      /* ---------- Collapsed (setCollapsed API) ---------- */
      .vkm-root.vkm-collapsed .vkm-hud > :not(.vkm-keep) { display: none; }

      /* ---------- Keymapper clean mode (hides virtual touch buttons while keeping menu button) ---------- */
      .vkm-root.vkm-keymapper-clean .vkm-ghost,
      .vkm-root.vkm-keymapper-clean .vkm-joy,
      .vkm-root.vkm-keymapper-clean .vkm-btn:not([data-vkm-id="menu"]),
      .vkm-root.vkm-keymapper-clean .vkm-ptt {
        display: none !important;
      }

      /* ---------- Portrait hint (never blocks touches) ---------- */
      .vkm-rotate { display: none; }
      @media (orientation: portrait) {
        .vkm-rotate {
          display: block;
          position: absolute;
          left: 50%;
          top: calc(var(--vkm-t) + 48px);
          transform: translateX(-50%);
          padding: 8px 14px;
          font: 700 12px system-ui, sans-serif;
          text-align: center;
          color: #fff;
          background: rgba(10,16,28,.85);
          border: 1px solid rgba(34,211,238,.5);
          border-radius: 999px;
          pointer-events: none;
          white-space: nowrap;
        }
        .vkm-root.vkm-idle .vkm-rotate { display: none; }
      }
    `;

    document.head.appendChild(this.style);
  }

  // ==========================================================
  // UI
  // ==========================================================

  private createUI(): void {
    const root = document.createElement("div");
    // `pb-virtual-controls`: main.ts ignores clicks coming from this class (no pointer lock request)
    root.className = "vkm-root pb-virtual-controls vkm-idle";
    this.root = root;

    // Joystick ghost (fixed base + floating hint) + floating base + stick
    this.ghost = document.createElement("div");
    this.ghost.className = "vkm-ghost";
    this.ghost.dataset.vkmId = "joy";
    root.appendChild(this.ghost);

    this.floatJoy = document.createElement("div");
    this.floatJoy.className = "vkm-joy";
    root.appendChild(this.floatJoy);

    this.joy = this.ghost;
    this.stick = document.createElement("div");
    this.stick.className = "vkm-stick";
    this.ghost.appendChild(this.stick);
    this.bindJoystick(this.ghost);

    // Everything else lives in the HUD group
    this.hud = document.createElement("div");
    this.hud.className = "vkm-hud";
    root.appendChild(this.hud);

    this.createTopBar();

    if (this.showControls) {
      this.createUtilityButtons();
      this.createWeaponButtons();
      this.createActionButtons();
    }

    this.createSendButton();

    const rotate = document.createElement("div");
    rotate.className = "vkm-rotate";
    rotate.textContent = "Putar ke landscape untuk bermain";
    root.appendChild(rotate);

    this.attachRoot();
  }

  /**
   * Keep the controls on top of the page, also in fullscreen.
   *
   * The root always lives in <body> and is shown as a manual popover: that puts it in the
   * browser TOP LAYER, positioned against the viewport, above ANY fullscreen element
   * (<html>, <body>, #app, a canvas...) and unaffected by transforms / overflow / contain of
   * the page. Re-parenting into the fullscreen element (what this used to do) broke the
   * positions and the touch mapping whenever that element was transformed, sized differently
   * from the viewport, or could not hold children (canvas).
   *
   * Browsers without the Popover API fall back to re-parenting, only into containers that
   * can hold children.
   */
  private attachRoot(force = false): void {
    const root = this.root as PopoverElement | null;
    if (!root) return;

    if (root.parentElement !== document.body) {
      document.body.appendChild(root);
    }

    const fs = document.fullscreenElement;
    if (!fs) {
      // Outside fullscreen, keep controls as normal fixed overlay in <body> so Android WebView/Chrome
      // never dismisses :popover-open on back-gesture or focus changes.
      if (root.hasAttribute("popover")) {
        try {
          if (root.matches(":popover-open")) root.hidePopover?.();
        } catch {
          // ignore
        }
        root.removeAttribute("popover");
      }
      this.lastFsEl = null;
      return;
    }

    if (typeof root.showPopover === "function") {
      root.setAttribute("popover", "manual");

      const isOpen = root.matches(":popover-open");
      const fsChanged = fs !== this.lastFsEl;
      this.lastFsEl = fs;

      // Already on top: leave it alone unless fullscreen target changed (hide+show cancels active touch)
      if (isOpen && (!force || !fsChanged)) return;

      try {
        if (isOpen) root.hidePopover?.();
        root.showPopover();
        return;
      } catch {
        // Must remove [popover] before fallback so `[popover]:not(:popover-open) { display: none }` cannot hide HUD.
        root.removeAttribute("popover");
      }
    }

    this.lastFsEl = fs;

    if (
      fs instanceof HTMLElement &&
      fs !== document.documentElement &&
      fs !== document.body &&
      !fs.matches("canvas, video, img, iframe, embed, object") &&
      root.parentElement !== fs
    ) {
      fs.appendChild(root);
    }
  }

  private createTopBar(): void {
    const hud = this.hud!;

    this.makeButton(hud, {
      id: "menu",
      label: "Setting",
      html: `${ICON.menu}<span class="vkm-lbl">Setting</span>`,
      className: "vkm-round vkm-keep vkm-menu-btn",
      always: true,
      onTap: () => this.toggleMenu(),
    });

    this.makeButton(hud, {
      id: "chat",
      label: "Chat",
      html: `${ICON.chat}<span class="vkm-lbl">Chat</span>`,
      className: "vkm-round",
      onTap: () => this.tapKeyEvent("Enter"),
    });

    this.makeButton(hud, {
      id: "score",
      label: "Scoreboard",
      html: `${ICON.score}<span class="vkm-lbl">Skor</span>`,
      className: "vkm-round",
      key: this.keys.scoreboard,
      hold: true,
    });
  }

  private createUtilityButtons(): void {
    const hud = this.hud!;

    // T: ganti senjata. Game membacanya dari event keyboard (sama seperti di desktop),
    // jadi dikirim sebagai keydown + keyup sungguhan, bukan virtual key.
    this.makeButton(hud, {
      id: "weap-menu",
      label: "Senjata T",
      html: `${ICON.weaponMenu}<span class="vkm-lbl">Senjata T</span>`,
      className: "vkm-round",
      onTap: () => this.tapKeyEvent(this.keys.dualWeapon, document.body, TAP_MS),
    });

    this.makeButton(hud, {
      id: "drop",
      label: "Buang G",
      html: `${ICON.drop}<span class="vkm-lbl">Buang G</span>`,
      key: this.keys.drop,
      className: "vkm-round vkm-amber",
    });

    this.extBtn = this.makeButton(hud, {
      id: "laser",
      label: "Dual/Laser",
      html: `${ICON.dualLaser}<span class="vkm-lbl">Dual/Laser</span>`,
      className: "vkm-num vkm-weap-btn",
      key: this.keys.extension,
    });

    const ptt = document.createElement("div");
    ptt.className = "vkm-ptt";
    ptt.dataset.vkmId = "ptt";
    this.createPttControls(ptt);
    hud.appendChild(ptt);
  }

  private createWeaponButtons(): void {
    this.weaponSlotBtns = [];
    this.lastActiveSlot = -1;
    this.lastHasC4 = null;

    const slots: Array<{
      id: string;
      code: string;
      label: string;
      caption: string;
      icon: string;
      circle?: boolean;
    }> = [
      { id: "weap-1", code: PB_KEYS.slots[0], label: "1 Utama", caption: "Utama", icon: SLOT_ICONS[0] ?? "" },
      { id: "weap-2", code: PB_KEYS.slots[1], label: "2 Pistol", caption: "Pistol", icon: SLOT_ICONS[1] ?? "" },
      { id: "weap-3", code: PB_KEYS.slots[2], label: "3 Pisau", caption: "Pisau", icon: SLOT_ICONS[2] ?? "" },
      { id: "weap-4", code: PB_KEYS.slots[3], label: "4 Granat", caption: "Granat", icon: SLOT_ICONS[3] ?? "" },
      { id: "weap-5", code: PB_KEYS.slots[4], label: "Khusus 5", caption: "Khusus 5", icon: SLOT_ICONS[4] ?? "", circle: true },
      { id: "weap-6", code: PB_KEYS.slots[5], label: "6 C4", caption: "C4", icon: SLOT_ICONS[5] ?? "" },
    ];

    slots.forEach((slot, index) => {
      const html = slot.circle
        ? `${slot.icon}<span class="vkm-lbl">${slot.caption}</span>`
        : slot.icon
          ? `${slot.icon}<span class="vkm-weap-row"><span class="vkm-badge">${index + 1}</span><span class="vkm-weap-lbl">${slot.caption}</span></span>`
          : `<span class="vkm-badge">${index + 1}</span><span class="vkm-k">${slot.caption}</span>`;

      const btn = this.makeButton(this.hud!, {
        id: slot.id,
        label: slot.label,
        html,
        key: slot.code,
        className: slot.circle ? "vkm-round vkm-weap-btn vkm-medkit-btn" : "vkm-num vkm-weap-btn",
      });

      if (index === 5) {
        btn.style.display = "none";
      }

      this.weaponSlotBtns.push(btn);
    });
  }

  /** Menekan satu key sekali (tap). */
  private pressKey(code: string): void {
    this.input.setVirtualKey(code, true);

    const release = () => {
      window.clearTimeout(timer);
      this.releasers.delete(release);
      this.input.setVirtualKey(code, false);
    };
    const timer = window.setTimeout(release, TAP_MS);
    this.releasers.add(release);
  }

  /** Push-to-Talk bar (bottom-center): Tahan untuk bicara + toggle TIM/ALL + Mute speaker. */
  private createPttControls(box: HTMLDivElement): void {
    this.pttBox = box;

    const talkBtn = document.createElement("button");
    talkBtn.type = "button";
    talkBtn.className = "vkm-ptt-talk";
    talkBtn.setAttribute("aria-label", "Tahan untuk bicara (Push-to-Talk)");
    talkBtn.innerHTML = `<span class="vkm-ptt-ico">${ICON.mic}</span><span class="vkm-ptt-lbl">Bicara</span>`;

    const stopTalk = () => {
      if (this.pttPointerId === null) return;
      this.pttPointerId = null;
      this.releasers.delete(stopTalk);
      this.pttHandlers?.onStop();
    };

    talkBtn.addEventListener("pointerdown", (e) => {
      if (!this.active || this.destroyed) return;
      if (this.pttPointerId !== null) return;
      e.preventDefault();
      e.stopPropagation();
      this.pttPointerId = e.pointerId;
      this.buzz();
      try {
        talkBtn.setPointerCapture(e.pointerId);
      } catch {
        /* ignore */
      }
      this.releasers.add(stopTalk);
      this.pttHandlers?.onStart();
    });

    const endTalk = (e: PointerEvent) => {
      if (e.pointerId !== this.pttPointerId) return;
      e.preventDefault();
      stopTalk();
    };
    talkBtn.addEventListener("pointerup", endTalk);
    talkBtn.addEventListener("pointercancel", endTalk);
    talkBtn.addEventListener("lostpointercapture", endTalk);

    const scopeBtn = document.createElement("button");
    scopeBtn.type = "button";
    scopeBtn.className = "vkm-ptt-scope";
    scopeBtn.textContent = "TIM";
    scopeBtn.setAttribute("aria-label", "Saluran suara Tim atau Semua");
    scopeBtn.addEventListener("pointerdown", (e) => {
      if (!this.active || this.destroyed) return;
      e.preventDefault();
      e.stopPropagation();
      this.buzz();
      this.pttHandlers?.onToggleScope();
    });

    const muteBtn = document.createElement("button");
    muteBtn.type = "button";
    muteBtn.className = "vkm-ptt-mute";
    muteBtn.innerHTML = ICON.speakerOn;
    muteBtn.setAttribute("aria-label", "Bisukan suara pemain lain");
    muteBtn.addEventListener("pointerdown", (e) => {
      if (!this.active || this.destroyed) return;
      e.preventDefault();
      e.stopPropagation();
      this.buzz();
      this.pttHandlers?.onToggleMute();
    });

    box.append(talkBtn, scopeBtn, muteBtn);
    this.pttTalkBtn = talkBtn;
    this.pttScopeBtn = scopeBtn;
    this.pttMuteBtn = muteBtn;

    if (this.latestVoiceState) {
      this.syncVoiceUi(this.latestVoiceState);
    }
  }

  private createActionButtons(): void {
    const hud = this.hud!;

    this.makeButton(hud, {
      id: "fire",
      label: "Tembak",
      html: `${ICON.fire}<span class="vkm-lbl">Tembak</span>`,
      className: "vkm-round vkm-fire",
      mouse: 0,
      hold: true,
      look: true,
    });

    this.makeButton(hud, {
      id: "fire-left",
      label: "Tembak Kiri",
      html: `${ICON.fire}<span class="vkm-lbl">Tembak</span>`,
      className: "vkm-round vkm-fire",
      mouse: 0,
      hold: true,
      look: false,
    });

    this.makeButton(hud, {
      id: "aim",
      label: "Bidik",
      html: `${ICON.aim}<span class="vkm-lbl">Bidik</span>`,
      className: "vkm-round",
      mouse: 2,
      hold: true,
      look: true,
    });

    this.quickScopeBtnEl = this.makeButton(hud, {
      id: "quick-scope",
      label: "Quick Scope",
      html: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="7"/><path d="M12 2v4M12 18v4M2 12h4M18 12h4"/><path d="M13 8l-3 4h3l-2 4" stroke="#fbbf24"/></svg><span class="vkm-lbl">Quick</span>',
      className: "vkm-round vkm-amber",
      onTap: () => this.triggerQuickScope(),
    });
    if (!this.quickScopeBtnEnabled) this.quickScopeBtnEl.style.display = "none";

    this.makeButton(hud, {
      id: "reload",
      label: "Reload",
      html: `${ICON.reload}<span class="vkm-lbl">Reload</span>`,
      className: "vkm-round",
      key: this.keys.reload,
    });

    this.makeButton(hud, {
      id: "jump",
      label: "Lompat",
      html: `${ICON.jump}<span class="vkm-lbl">Lompat</span>`,
      className: "vkm-round",
      key: this.keys.jump,
    });

    this.makeButton(hud, {
      id: "walk",
      label: "Jalan",
      html: `${ICON.walk}<span class="vkm-lbl">Jalan</span>`,
      className: "vkm-round",
      onTap: () => {
        this.walkBtnHeld = true;
        this.syncWalkVirtualKey();
      },
      hold: true,
    });
    const walkBtn = hud.querySelector<HTMLButtonElement>('[data-vkm-id="walk"]');
    if (walkBtn) {
      const clearWalk = () => {
        if (!this.walkBtnHeld) return;
        this.walkBtnHeld = false;
        this.syncWalkVirtualKey();
      };
      walkBtn.addEventListener("pointerup", clearWalk);
      walkBtn.addEventListener("pointercancel", clearWalk);
      walkBtn.addEventListener("lostpointercapture", clearWalk);
    }

    this.crouchBtn = this.makeButton(hud, {
      id: "crouch",
      label: "Jongkok",
      html: `${ICON.crouch}<span class="vkm-lbl">Jongkok</span>`,
      className: "vkm-round",
      onTap: () => this.setCrouchLatched(!this.crouchLatched),
    });

    // Q (last weapon): left of weapon slots at top-right
    this.makeButton(hud, {
      id: "swap",
      label: "Ganti",
      html: `${ICON.swap}<span class="vkm-lbl">Ganti</span>`,
      className: "vkm-round",
      key: this.keys.lastWeapon,
    });

    this.makeButton(hud, {
      id: "turn180",
      label: "Putar 180°",
      html: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><text x="12" y="13" text-anchor="middle" fill="currentColor" stroke="none" font-size="11" font-weight="800" font-style="italic">F</text><path d="M5 15a8 8 0 0 0 14 0" stroke="#f87171"/><path d="M4.5 12.5l.5 3.5 3.2-1.2" stroke="#f87171"/></svg><span class="vkm-lbl">180°</span>',
      className: "vkm-round vkm-crimson",
      key: this.keys.turn180,
    });

    this.makeButton(hud, {
      id: "action",
      label: "Ambil",
      html: `${ICON.action}<span class="vkm-lbl">Ambil</span>`,
      className: "vkm-round",
      key: this.keys.action,
      hold: true,
    });
  }

  // ==========================================================
  // BUTTON FACTORY
  // ==========================================================

  private makeButton(
    parent: HTMLElement,
    cfg: ButtonConfig,
  ): HTMLButtonElement {
    const button = document.createElement("button");

    button.type = "button";
    button.className = `vkm-btn ${cfg.className ?? ""}`;
    button.innerHTML = cfg.html;
    button.setAttribute("aria-label", cfg.label);
    if (cfg.id) button.dataset.vkmId = cfg.id;

    let pid: number | null = null;
    let last = { x: 0, y: 0 };
    let timer = 0;
    let downAt = 0;
    const holderId = cfg.id ?? cfg.label;

    const setDown = (down: boolean) => {
      if (cfg.key) this.input.setVirtualKey(cfg.key, down);
      if (cfg.mouse !== undefined) this.setVirtualMouseHolder(cfg.mouse, holderId, down);
    };

    const finish = () => {
      window.clearTimeout(timer);
      this.releasers.delete(finish);

      pid = null;
      setDown(false);
      button.classList.remove("vkm-on");
    };

    button.addEventListener("pointerdown", (e) => {
      if (pid !== null) return;

      this.syncTransition();

      const allowed = cfg.always
        ? this.enabled && this.playing && !this.input.chatOpen
        : this.active;

      if (!allowed) return;

      e.preventDefault();
      e.stopPropagation();

      pid = e.pointerId;
      downAt = performance.now();
      last = { x: e.clientX, y: e.clientY };

      try {
        button.setPointerCapture(e.pointerId);
      } catch {
        // optional
      }

      button.classList.add("vkm-on");
      this.buzz();

      cfg.onTap?.();
      setDown(true);

      if (cfg.hold) {
        this.releasers.add(finish);
      } else {
        // Short tap: key stays down a few ms so both held() and pressed() style reads see it.
        this.releasers.add(finish);
        timer = window.setTimeout(finish, TAP_MS);
      }
    });

    button.addEventListener("pointermove", (e) => {
      if (!cfg.look || e.pointerId !== pid || !this.active) return;

      e.preventDefault();

      this.addLook(e.clientX - last.x, e.clientY - last.y);
      last = { x: e.clientX, y: e.clientY };
    });

    const end = (e: PointerEvent) => {
      if (e.pointerId !== pid || !cfg.hold) return;

      e.preventDefault();

      // a very short tap on a hold button still keeps the key down for TAP_MS
      const rest = TAP_MS - (performance.now() - downAt);
      if (rest > 0) timer = window.setTimeout(finish, rest);
      else finish();
    };

    button.addEventListener("pointerup", end);
    button.addEventListener("pointercancel", end);
    button.addEventListener("lostpointercapture", end);

    parent.appendChild(button);

    return button;
  }

  // ==========================================================
  // GLOBAL (document-level) GESTURES: joystick + look
  // They never cover the page, so nothing underneath is blocked.
  // ==========================================================

  private bindGlobalEvents(): void {
    const signal = this.abort!.signal;

    document.documentElement.style.touchAction = "none";
    document.documentElement.style.overscrollBehavior = "none";

    // Capture: we only observe, never stop the event, so the page still gets its click.
    document.addEventListener("pointerdown", this.onPointerDown, {
      capture: true,
      passive: true,
      signal,
    });
    document.addEventListener("pointermove", this.onPointerMove, { passive: true, signal });
    document.addEventListener("pointerup", this.onPointerEnd, { passive: true, signal });
    document.addEventListener("pointercancel", this.onPointerEnd, { passive: true, signal });

    // "Click to Play" on touch: dismiss the blocker, start touch play.
    document.addEventListener(
      "click",
      (e) => {
        if (this.playing) return;

        const target = e.target as Element | null;

        if (target?.closest("#blocker .ov-play, #blocker")) {
          if (target.closest("#pbleave")) return; // Leave Match keeps its own handler
          this.startPlay();
        }
      },
      { signal },
    );

    window.addEventListener("blur", this.handleBlur, { signal });
    document.addEventListener("visibilitychange", this.handleVisibility, {
      signal,
    });
    window.addEventListener("orientationchange", () => {
      this.viewW = window.innerWidth;
      this.joyBoundsCached = null;
      this.onFullscreenChange();
    }, {
      signal,
    });

    window.addEventListener(
      "resize",
      () => {
        this.viewW = window.innerWidth;
        this.joyBoundsCached = null;
        // The on-screen keyboard / browser bars also fire resize: never cut a held joystick.
        if (this.joyPointer === null) this.resetJoystick();
        this.applyVars();
        window.setTimeout(() => this.scanHud(), 200);
        this.positionSend();
      },
      { signal },
    );

    // Keep the Send button next to the chat field while the keyboard moves the viewport.
    window.visualViewport?.addEventListener("resize", () => {
      this.joyBoundsCached = null;
      this.applyVars();
      this.positionSend();
    }, {
      signal,
    });
    window.visualViewport?.addEventListener("scroll", () => this.positionSend(), {
      signal,
    });
    document.addEventListener("focusin", () => this.positionSend(), { signal });

    // Fullscreen: keep the controls in the top layer, above the fullscreen element.
    document.addEventListener(
      "fullscreenchange",
      () => this.onFullscreenChange(),
      { signal },
    );

    window.addEventListener(
      HUD_UPDATED_EVENT,
      () => {
        this.loadHudLayout();
        this.applyVars();
      },
      { signal },
    );
  }

  /**
   * Entering / leaving fullscreen (and the rotation that usually comes with it) cancels the
   * touches in progress and resizes the viewport a moment later. Drop everything held, put the
   * controls back on top of the new top layer, then re-check once the new size has settled.
   */
  private onFullscreenChange(): void {
    this.hardReset();
    this.attachRoot(true);

    for (const delay of [120, 400]) {
      window.setTimeout(() => {
        if (this.destroyed) return;

        this.resetJoystick();
        this.attachRoot(true);
        this.applyVars();
        this.scanHud();
      }, delay);
    }
  }

  private isInteractive(start: Element | null): boolean {
    let el: Element | null = start;

    for (let depth = 0; el && depth < 8; depth++, el = el.parentElement) {
      if (el === document.body || el === document.documentElement) break;
      if (el.matches(INTERACTIVE)) return true;

      try {
        if (getComputedStyle(el).cursor === "pointer") return true;
      } catch {
        // ignore
      }
    }

    return false;
  }

  private onPointerDown = (e: PointerEvent): void => {
    if (e.pointerType === "mouse") return;

    if (this.gyroMode !== "off" && !this.gyroActiveListener && !this.gyroPermAttempted) {
      this.gyroPermAttempted = true;
      void this.enableGyroSensor();
    }

    this.syncTransition();

    // A primary touch means no other finger is down. Anything still tracked is stale
    // (a pointerup / pointercancel was lost while chat / menu / fullscreen swapped the UI),
    // so drop it now instead of leaving the analog or a button dead.
    if (e.isPrimary) {
      this.resetJoystick();
      this.lookPointers.clear();

      for (const release of [...this.releasers]) release();
    }

    if (!this.active) return;

    const target = e.target as Element | null;

    // Our own buttons handle themselves; real page UI (HUD buttons, menus…) keeps its touch.
    if (!target || this.root?.contains(target)) return;
    if (this.isInteractive(target)) return;

    const leftZone = e.clientX < this.viewW * 0.42;

    if (leftZone && this.joystickMode === "floating" && this.joyPointer === null) {
      this.startFloatingJoystick(e.pointerId, e.clientX, e.clientY);
      return;
    }

    // Left side belongs to the fixed joystick base (it handles its own touch).
    if (!leftZone) {
      this.lookPointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    }
  };

  private onPointerMove = (e: PointerEvent): void => {
    if (e.pointerId === this.joyPointer && this.joystickMode === "floating") {
      if (this.active) this.moveJoystick(e.clientX, e.clientY);
      return;
    }
    const prev = this.lookPointers.get(e.pointerId);
    if (!prev || !this.active) return;

    this.addLook(e.clientX - prev.x, e.clientY - prev.y);

    prev.x = e.clientX;
    prev.y = e.clientY;
  };

  private onPointerEnd = (e: PointerEvent): void => {
    if (e.pointerId === this.joyPointer && this.joystickMode === "floating") {
      this.resetJoystick();
      return;
    }
    this.lookPointers.delete(e.pointerId);
  };

  private addLook(dx: number, dy: number): void {
    const scale = clamp(this.viewW / 900, 0.82, 1.25) * this.touchSensitivity;

    this.input.addVirtualLook(
      dx * this.sensitivityX * scale,
      dy * this.sensitivityY * scale * (this.invertY ? -1 : 1),
    );
  }

  // ==========================================================
  // CHAT SEND & CLOSE BUTTONS
  // ==========================================================

  private createSendButton(): void {
    const bindChatTap = (
      btn: HTMLButtonElement,
      onAction: () => void,
    ): void => {
      const keepFocus = (e: Event) => e.preventDefault();
      btn.addEventListener("mousedown", keepFocus);
      btn.addEventListener("touchstart", keepFocus, { passive: false });

      let pid: number | null = null;
      btn.addEventListener("pointerdown", (e) => {
        if (pid !== null || !this.input.chatOpen) return;
        e.preventDefault();
        e.stopPropagation();
        pid = e.pointerId;
        btn.classList.add("vkm-on");
      });
      btn.addEventListener("pointerup", (e) => {
        if (e.pointerId !== pid) return;
        e.preventDefault();
        e.stopPropagation();
        pid = null;
        btn.classList.remove("vkm-on");
        onAction();
      });
      const cancel = (e: PointerEvent) => {
        if (e.pointerId !== pid) return;
        pid = null;
        btn.classList.remove("vkm-on");
      };
      btn.addEventListener("pointercancel", cancel);
      btn.addEventListener("pointerleave", cancel);
    };

    const btn = document.createElement("button");
    btn.type = "button";
    btn.tabIndex = -1;
    btn.className = "vkm-send";
    btn.dataset.vkmChatKeep = "1";
    btn.innerHTML = ICON.send;
    btn.setAttribute("aria-label", "Kirim chat");
    bindChatTap(btn, () => this.sendChat());
    this.sendBtn = btn;
    this.root!.appendChild(btn);

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.tabIndex = -1;
    closeBtn.className = "vkm-chat-close";
    closeBtn.dataset.vkmChatKeep = "1";
    closeBtn.innerHTML = ICON_CLOSE;
    closeBtn.setAttribute("aria-label", "Tutup chat");
    bindChatTap(closeBtn, () => this.closeChatFromMobile());
    this.closeChatBtn = closeBtn;
    this.root!.appendChild(closeBtn);
  }

  /** The chat text field: the focused field, else the visible battle chat input on the page. */
  private chatField(): HTMLInputElement | HTMLTextAreaElement | null {
    const a = document.activeElement;

    if (
      (a instanceof HTMLInputElement || a instanceof HTMLTextAreaElement) &&
      !this.root?.contains(a) &&
      !a.closest("#pb-neon-shell, #pb-neon-mobile-shell")
    ) {
      return a;
    }

    const battleInp = document.querySelector<HTMLInputElement | HTMLTextAreaElement>('input[data-battle-chat-input="1"]');
    if (battleInp) return battleInp;

    const candidates = document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>(
      '[id*="chat" i] input, [id*="chat" i] textarea, [class*="chat" i] input, [class*="chat" i] textarea',
    );
    for (const el of candidates) {
      if (this.root?.contains(el) || el.closest("#pb-neon-shell, #pb-neon-mobile-shell")) continue;
      if (el.offsetParent !== null || getComputedStyle(el).position === "fixed") return el;
    }
    return null;
  }

  /** Same as pressing Enter in the chat field. */
  private sendChat(): void {
    if (!this.input.chatOpen || this.destroyed) return;

    this.buzz();

    const field = this.chatField();
    const before = field?.value ?? "";

    this.tapKeyEvent("Enter", field ?? document.body);

    // Fallback for a field the game submits through a <form> instead of a key handler:
    // only when the chat is still open and the text is untouched (so it cannot send twice).
    window.setTimeout(() => {
      if (this.destroyed || !this.input.chatOpen || !field) return;
      if (!before.trim() || field.value !== before) return;

      try {
        field.form?.requestSubmit();
      } catch {
        // ignore
      }
    }, 90);
  }

  /** Close chat reliably on mobile even when keyboard / blur did not dismiss BattleChat. */
  private closeChatFromMobile(): void {
    if (this.destroyed) return;

    this.buzz();

    const field = this.chatField();
    if (field && document.activeElement === field) {
      field.blur();
    }

    this.tapKeyEvent("Escape", field ?? document.body);

    window.setTimeout(() => {
      if (this.destroyed || !this.input.chatOpen) return;
      this.input.setChatOpen(false);
      this.syncState();
    }, 60);
  }

  /** Tombol Send & Tutup Chat di pojok kanan bawah viewport yang terlihat (di atas keyboard). */
  private positionSend(): void {
    const btn = this.sendBtn;

    if (!btn || !this.input.chatOpen || this.destroyed) return;

    const size = 44;
    const m = 12;
    const gap = 10;
    const vv = window.visualViewport;
    const right = (vv ? vv.offsetLeft + vv.width : window.innerWidth) - m;
    const bottom = (vv ? vv.offsetTop + vv.height : window.innerHeight) - m;

    btn.style.left = `${right - size}px`;
    btn.style.top = `${bottom - size}px`;

    if (this.closeChatBtn) {
      this.closeChatBtn.style.left = `${right - size * 2 - gap}px`;
      this.closeChatBtn.style.top = `${bottom - size}px`;
    }
  }

  // ==========================================================
  // LOBBY-CONFIGURED HUD LAYOUT & GYROSCOPE AIMING
  // ==========================================================

  private loadHudLayout(): void {
    const cfg = loadMobileHudConfig();
    this.uiScale = cfg.scale;
    this.hudScales = cfg.scales;
    this.opacity = cfg.opacity;
    this.hudOpacities = cfg.opacities ?? {};
    this.hudOffsets = cfg.offsets;
    this.showFireLeft = cfg.showFireLeft;
    this.hudStyle = cfg.hudStyle ?? "gold";
    this.keymapperClean = !!cfg.keymapperClean;
    this.quickScopeBtnEnabled = !!cfg.quickScopeBtn;
    this.hiddenIds = cfg.hiddenIds ?? [];
    this.joystickMode = cfg.joystickMode ?? "fixed";
    this.autoSprint = !!cfg.autoSprint;
    this.walkThreshold = clamp(cfg.walkThreshold ?? 0.6, 0, 0.85);
    this.standOnMove = cfg.standOnMove !== false;
    this.touchSensitivity = clamp(cfg.touchSensitivity ?? 1.0, 0.3, 2.5);
    this.gyroMode = cfg.gyroMode;
    this.gyroSensitivity = cfg.gyroSensitivity;
    this.gyroInvertX = cfg.gyroInvertX;
    this.gyroInvertY = cfg.gyroInvertY;
    this.gyroSwapAxes = cfg.gyroSwapAxes;
    if (this.root) {
      this.root.dataset.vkmStyle = this.hudStyle;
      this.root.classList.toggle("vkm-keymapper-clean", this.keymapperClean);
    }
    if (this.ghost) this.ghost.classList.toggle("vkm-joy-floating-idle", this.joystickMode === "floating");
    this.syncNativeGyro();
  }

  private async enableGyroSensor(): Promise<boolean> {
    if (typeof window === "undefined" || !("DeviceMotionEvent" in window)) {
      return false;
    }

    const dm = DeviceMotionEvent as unknown as {
      requestPermission?: () => Promise<string>;
    };
    if (typeof dm.requestPermission === "function") {
      try {
        const res = await dm.requestPermission();
        if (res !== "granted") return false;
      } catch {
        return false;
      }
    }

    if (!this.gyroActiveListener) {
      this.gyroActiveListener = true;
      window.addEventListener("devicemotion", this.onDeviceMotion, {
        signal: this.abort?.signal,
      });
    }

    this.lastGyroAt = 0;
    return true;
  }

  private isAimingOrScoped(): boolean {
    const g = this.game();
    return !!(g?.weapons?.getState?.()?.aiming ?? g?.pbWeapons?.()?.getHudState?.()?.aiming);
  }

  private onDeviceMotion = (e: DeviceMotionEvent): void => {
    if (this.nativeGyroActive) return;
    const rr = e.rotationRate;
    if (!rr) return;

    const beta = rr.beta;
    const gamma = rr.gamma;
    const alpha = rr.alpha;
    if (beta === null && gamma === null && alpha === null) return;

    const now = performance.now();
    if (!this.lastGyroAt) {
      this.lastGyroAt = now;
      return;
    }
    const dt = clamp((now - this.lastGyroAt) / 1000, 0.001, 0.05);
    this.lastGyroAt = now;

    const ua = typeof navigator !== "undefined" ? navigator.userAgent : "";
    const isIOS =
      /iP(hone|ad|od)/i.test(ua) ||
      (typeof navigator !== "undefined" &&
        navigator.platform === "MacIntel" &&
        navigator.maxTouchPoints > 1);
    const isFirefox = /Firefox|FxiOS/i.test(ua);
    // Chromium/Blink device_motion_event_pump.cc maps (gyro.x, gyro.y, gyro.z) -> (alpha, beta, gamma).
    // WebKit (iOS Safari/WKWebView) and Gecko (Firefox) follow W3C (alpha=z, beta=x, gamma=y).
    const useChromiumOrder = !isIOS && !isFirefox;
    const wx = (useChromiumOrder ? alpha : beta) ?? 0;
    const wy = (useChromiumOrder ? beta : gamma) ?? 0;
    const wz = (useChromiumOrder ? gamma : alpha) ?? 0;
    this.applyGyroSample(wx, wy, wz, dt);
  };

  private applyGyroSample(wx: number, wy: number, wz: number, dt: number): void {
    if (!this.active || this.gyroMode === "off") return;
    if (this.gyroMode === "scope" && !this.isAimingOrScoped()) return;

    const screenAngle = window.screen?.orientation?.angle;
    const legacyAngle = (window as unknown as { orientation?: number }).orientation;
    let angle: number;
    if (typeof screenAngle === "number" && Number.isFinite(screenAngle)) {
      angle = ((screenAngle % 360) + 360) % 360;
    } else if (typeof legacyAngle === "number" && Number.isFinite(legacyAngle)) {
      angle = ((legacyAngle % 360) + 360) % 360;
    } else if (window.innerWidth > window.innerHeight) {
      const orientType = window.screen?.orientation?.type ?? "";
      angle = orientType === "landscape-secondary" ? 270 : 90;
    } else {
      angle = 0;
    }

    // Blend 0.5*wz into yaw so turning left/right works smoothly both upright (wx)
    // and tilted ~45° in hands (wx + wz), while pitch stays strictly isolated to the horizontal screen axis.
    let yawRate = 0;
    let pitchRate = 0;
    if (angle === 90) {
      yawRate = -wx - 0.5 * wz;
      pitchRate = wy;
    } else if (angle === 270) {
      yawRate = wx - 0.5 * wz;
      pitchRate = -wy;
    } else if (angle === 180) {
      yawRate = wy - 0.5 * wz;
      pitchRate = wx;
    } else {
      yawRate = -wy - 0.5 * wz;
      pitchRate = -wx;
    }
    if (this.gyroSwapAxes) {
      const tmp = yawRate;
      yawRate = pitchRate;
      pitchRate = tmp;
    }

    const dz = (v: number) => (Math.abs(v) < 0.6 ? 0 : v);
    const DEG_TO_PX = 5.2;
    const dx =
      dz(yawRate) * dt * DEG_TO_PX * this.gyroSensitivity * (this.gyroInvertX ? -1 : 1);
    const dy =
      dz(pitchRate) * dt * DEG_TO_PX * this.gyroSensitivity * (this.gyroInvertY ? -1 : 1);

    if (dx !== 0 || dy !== 0) {
      this.input.addVirtualLook(dx, dy);
    }
  }

  private applyOffsets(): void {
    if (!this.root) return;
    this.joyBoundsCached = null;
    const view = readMobileHudViewport(this.root, window.innerWidth, window.innerHeight);
    const layout = mobileHudRects({ scale: this.uiScale, scales: this.hudScales, offsets: this.hudOffsets, showFireLeft: this.showFireLeft }, view, this.joystickSize);
    for (const el of this.root.querySelectorAll<HTMLElement>("[data-vkm-id]")) {
      const id = el.dataset.vkmId!;
      const box = layout.get(id);
      if (!box) continue;
      el.style.left = `${box.x}px`;
      el.style.top = `${box.y}px`;
      el.style.width = `${box.w}px`;
      el.style.height = `${box.h}px`;
      el.style.setProperty("--vkm-item-s", String(this.scaleOf(id) * view.compact));
      el.style.setProperty("--vkm-item-o", String(this.opacityOf(id)));
      if (id === "fire-left") {
        el.style.display = this.showFireLeft && !isItemHidden({ hiddenIds: this.hiddenIds }, id) ? "" : "none";
      } else if (id === "quick-scope") {
        el.style.display = this.quickScopeBtnEnabled && !isItemHidden({ hiddenIds: this.hiddenIds }, id) ? "" : "none";
      } else if (id === "weap-6") {
        el.style.display = this.lastHasC4 && !isItemHidden({ hiddenIds: this.hiddenIds }, id) ? "" : "none";
      } else if (id !== "joy" && id !== "menu") {
        el.style.display = isItemHidden({ hiddenIds: this.hiddenIds }, id) ? "none" : "";
      }
    }
    if (this.floatJoy) {
      const jBox = layout.get("joy");
      if (jBox) {
        this.floatJoy.style.width = `${jBox.w}px`;
        this.floatJoy.style.height = `${jBox.h}px`;
        this.floatJoy.style.setProperty("--vkm-item-o", String(this.opacityOf("joy")));
      }
    }
  }

  private setVirtualMouseHolder(mouse: number, holderId: string, down: boolean): void {
    let set = this.mouseHolders.get(mouse);
    if (!set) {
      set = new Set<string>();
      this.mouseHolders.set(mouse, set);
    }
    if (down) set.add(holderId);
    else set.delete(holderId);
    this.input.setVirtualButton(mouse, set.size > 0);
  }

  // ==========================================================
  // JOYSTICK (floating)
  // ==========================================================

  private setCrouchLatched(on: boolean): void {
    this.crouchLatched = on;
    this.input.setVirtualKey(this.keys.crouch, on);
    this.crouchBtn?.classList.toggle("vkm-active", on);
    if (on) {
      this.autoSprinting = false;
      this.autoSprintHoldSince = 0;
    }
  }

  private syncWalkVirtualKey(): void {
    this.input.setVirtualKey(this.keys.walk, this.walkBtnHeld || this.joyWalking);
  }

  /** Centre of the fixed base as it is drawn right now (always matches what the finger sees). */
  private readJoyCenter(): { x: number; y: number; r: number } | null {
    if (!this.ghost) return null;

    const r = this.ghost.getBoundingClientRect();

    if (r.width < 1 || r.height < 1) return null;

    return { x: r.left + r.width / 2, y: r.top + r.height / 2, r: r.width / 2 };
  }

  private startJoystick(x: number, y: number): void {
    const c = this.readJoyCenter();

    if (!c || !this.ghost) return;

    this.autoSprinting = false;
    this.autoSprintHoldSince = 0;
    if (this.stick && this.stick.parentElement !== this.ghost) this.ghost.appendChild(this.stick);
    this.joy = this.ghost;
    this.joyBoundsCached = c;
    this.joyCenter = { x: c.x, y: c.y };
    this.ghost.classList.add("vkm-show");
    this.moveJoystick(x, y);
  }

  private startFloatingJoystick(pointerId: number, x: number, y: number): void {
    if (!this.floatJoy || !this.stick || !this.ghost) return;
    const gRect = this.ghost.getBoundingClientRect();
    const radius = gRect.width > 10 ? gRect.width / 2 : (this.joystickSize * this.scaleOf("joy")) / 2;
    this.joyPointer = pointerId;
    this.joyCaptured = false;
    this.autoSprinting = false;
    this.autoSprintHoldSince = 0;
    this.floatJoy.style.width = `${radius * 2}px`;
    this.floatJoy.style.height = `${radius * 2}px`;
    this.floatJoy.style.transform = `translate3d(${Math.round(x - radius)}px, ${Math.round(y - radius)}px, 0)`;
    if (this.stick.parentElement !== this.floatJoy) this.floatJoy.appendChild(this.stick);
    this.joy = this.floatJoy;
    this.joyBoundsCached = { x, y, r: radius };
    this.joyCenter = { x, y };
    this.ghost.classList.add("vkm-joy-active-hide");
    this.floatJoy.classList.add("vkm-show");
    this.moveJoystick(x, y);
  }

  /** The fixed base takes its own touches with pointer capture, exactly like the buttons. */
  private bindJoystick(base: HTMLElement): void {
    base.addEventListener("pointerdown", (e) => {
      this.syncTransition();

      if (!this.active || this.joyPointer !== null) return;

      e.preventDefault();
      e.stopPropagation();

      if (this.joystickMode === "floating") {
        this.startFloatingJoystick(e.pointerId, e.clientX, e.clientY);
        return;
      }

      this.joyPointer = e.pointerId;
      this.joyCaptured = false;

      try {
        base.setPointerCapture(e.pointerId);
        this.joyCaptured = true;
      } catch {
        // optional
      }

      this.startJoystick(e.clientX, e.clientY);
    });

    base.addEventListener("pointermove", (e) => {
      if (e.pointerId !== this.joyPointer || this.joystickMode === "floating") return;

      e.preventDefault();
      this.moveJoystick(e.clientX, e.clientY);
    });

    const end = (e: PointerEvent) => {
      if (e.pointerId !== this.joyPointer || this.joystickMode === "floating") return;

      this.resetJoystick();
    };

    base.addEventListener("pointerup", end);
    base.addEventListener("pointercancel", end);
    base.addEventListener("lostpointercapture", end);
  }

  private moveJoystick(x: number, y: number): void {
    if (!this.stick) return;

    // Cached on pointerdown & invalidated on resize/layout change: avoids forced layout reflow at 120Hz+ pointermove.
    const c = this.joyBoundsCached ?? (this.joyBoundsCached = this.readJoyCenter());
    if (!c) return;
    this.joyCenter = { x: c.x, y: c.y };

    const travel = c.r * 0.64;

    let dx = x - this.joyCenter.x;
    let dy = y - this.joyCenter.y;

    const dist = Math.hypot(dx, dy);

    if (dist > travel) {
      const k = travel / dist;
      dx *= k;
      dy *= k;
    }

    this.stick.style.transform = `translate3d(${dx}px, ${dy}px, 0)`;
    this.applyDirection(dx / travel, dy / travel);
  }

  private applyDirection(x: number, y: number): void {
    const mag = Math.hypot(x, y);
    const inside = mag >= this.deadzone;
    const t = this.directionThreshold;

    if (this.autoSprint) {
      if (y <= -0.86 && mag >= 0.88) {
        const now = performance.now();
        if (!this.autoSprintHoldSince) this.autoSprintHoldSince = now;
        else if (now - this.autoSprintHoldSince >= 320) this.autoSprinting = true;
      } else {
        this.autoSprintHoldSince = 0;
        if (inside && y >= 0.35) this.autoSprinting = false;
      }
    } else {
      this.autoSprinting = false;
      this.autoSprintHoldSince = 0;
    }

    const forwardHeld = (inside && y <= -t) || this.autoSprinting;
    const backHeld = inside && y >= t && !this.autoSprinting;

    const silentWalk =
      inside &&
      !this.autoSprinting &&
      this.walkThreshold > this.deadzone &&
      mag <= this.walkThreshold;
    this.joyWalking = silentWalk;
    this.syncWalkVirtualKey();
    this.stick?.classList.toggle("vkm-stick-walk", silentWalk);
    this.stick?.classList.toggle("vkm-stick-sprint", this.autoSprinting);

    if (this.crouchLatched && this.standOnMove && inside && !silentWalk) {
      this.setCrouchLatched(false);
    }

    this.input.setVirtualKey(this.keys.left, inside && x <= -t);
    this.input.setVirtualKey(this.keys.right, inside && x >= t);
    this.input.setVirtualKey(this.keys.forward, forwardHeld);
    this.input.setVirtualKey(this.keys.back, backHeld);
  }

  private resetJoystick(clearAutoSprint = false): void {
    this.joyPointer = null;
    this.joyCaptured = false;
    this.joyWalking = false;
    this.autoSprintHoldSince = 0;
    if (clearAutoSprint) this.autoSprinting = false;
    this.syncWalkVirtualKey();

    this.input.setVirtualKey(this.keys.forward, this.autoSprinting);
    this.input.setVirtualKey(this.keys.back, false);
    this.input.setVirtualKey(this.keys.left, false);
    this.input.setVirtualKey(this.keys.right, false);

    if (this.stick) {
      this.stick.style.transform = "translate3d(0,0,0)";
      this.stick.classList.remove("vkm-stick-walk");
      this.stick.classList.toggle("vkm-stick-sprint", this.autoSprinting);
      if (this.ghost && this.stick.parentElement !== this.ghost) {
        this.ghost.appendChild(this.stick);
      }
    }
    this.joy = this.ghost;
    this.ghost?.classList.remove("vkm-show", "vkm-joy-active-hide");
    this.floatJoy?.classList.remove("vkm-show");
  }

  // ==========================================================
  // RELEASE
  // ==========================================================

  private handleBlur = (): void => {
    this.releaseAll();
  };

  private handleVisibility = (): void => {
    if (document.hidden) {
      this.releaseAll();
    } else if (!this.destroyed && document.visibilityState === "visible") {
      this.attachRoot(false);
      this.syncState();
    }
  };

  private clearQuickScopeTimers(): void {
    for (const t of this.quickScopeTimers) window.clearTimeout(t);
    this.quickScopeTimers.length = 0;
  }

  private triggerQuickScope(): void {
    if (!this.active || this.destroyed) return;
    this.clearQuickScopeTimers();
    this.setVirtualMouseHolder(2, "quick-scope", true);
    const tFire = window.setTimeout(() => {
      if (!this.active || this.destroyed) return;
      this.setVirtualMouseHolder(0, "quick-scope", true);
    }, 110);
    const tFireUp = window.setTimeout(() => {
      this.setVirtualMouseHolder(0, "quick-scope", false);
    }, 165);
    const tAimUp = window.setTimeout(() => {
      this.setVirtualMouseHolder(2, "quick-scope", false);
    }, 185);
    this.quickScopeTimers.push(tFire, tFireUp, tAimUp);

    const g = this.game();
    const ws = g?.weapons?.getState?.() ?? g?.pbWeapons?.()?.getHudState?.();
    if (ws?.family === "SR") {
      const tQ1 = window.setTimeout(() => {
        if (!this.active || this.destroyed) return;
        this.pressKey(this.keys.lastWeapon);
      }, 215);
      const tQ2 = window.setTimeout(() => {
        if (!this.active || this.destroyed) return;
        this.pressKey(this.keys.lastWeapon);
      }, 330);
      this.quickScopeTimers.push(tQ1, tQ2);
    }
  }

  private releaseAll(): void {
    this.clearQuickScopeTimers();
    this.walkBtnHeld = false;
    this.setCrouchLatched(false);
    this.resetJoystick(true);

    for (const release of [...this.releasers]) {
      release();
    }

    this.releasers.clear();
    this.lookPointers.clear();

    this.input.releaseVirtual();
  }
}
