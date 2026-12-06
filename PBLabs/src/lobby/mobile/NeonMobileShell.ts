import "../neon/neon.css";
import "./mobile.css";
import { bgmGain, isLiteMode, onSettings, setLiteMode, switchLobbyUi } from "../../gameplay/settings.ts";
import type { MapId } from "../../config.ts";
import { clearSession } from "../../net/accountApi.ts";
import type { PbBattleNet } from "../../net/battle.ts";
import { defaultServerUrl, GW_OVERRIDE } from "../../net/connection.ts";
import { CrossState, crossState, friendList } from "../../net/friendClient.ts";
import type { MissionClient } from "../../net/missionClient.ts";
import { NoteState, noteList } from "../../net/noteClient.ts";
import { WIRE_READY, type RoomClient } from "../../net/roomClient.ts";
import { subscribeTelemetry } from "../../net/pingMonitor.ts";
import { allowLeave } from "../../ui/fullscreen.ts";
import { Lobby2017 } from "../core/controller.ts";
import { CHAT_TABS, MAIN_BUTTONS, stageName, type ChatTab, type Page } from "../core/model.ts";
import { conditionText, modeLabel } from "../core/roomModes.ts";
import { STAGE_PASSWORD } from "../core/roomRules.ts";
import { CrossPreview } from "../screensCross/preview.ts";
import { PrivateHub } from "../screensCross/privatePanel.ts";
import { MobileHudModal } from "../screensCross/mobileHudModal.ts";
import { syncMobileHudFromServer } from "../../game/mobileHudConfig.ts";
import { loadCrossIcons } from "../screens/icons.ts";
import type { PlayerStore } from "../state/PlayerStore.ts";
import {
  bindCharaDragZone,
  BRAND_ICON_URL,
  brandLogoHtml,
  currentPingMs,
  esc,
  expProgressInfo,
  fmtInt,
  MAP_FALLBACK_IMG,
  mapThumbUrl,
  rankDisplay,
  rankIconHtml,
  renderPlayerStatusCardHtml,
  renderSignalHtml,
  setCurrentPingMs,
} from "../neon/helpers.ts";
import { canEnterChannel, channelMeta, publicChannelsForCount } from "../core/deviceChannels.ts";
import { renderCreateRoomModal } from "../neon/views/createRoomModal.ts";
import { renderProfileView } from "../neon/views/profileView.ts";
import { renderInventoryView } from "../neon/views/inventoryView.ts";
import { renderShopView } from "../neon/views/shopView.ts";
import { openNeonUseItemModal } from "../neon/views/useItemModal.ts";
import { createInitialClanState, renderClanView, type ClanViewState } from "../neon/views/clanView.ts";
import { createInitialFriendsState, renderFriendsModal, type FriendsModalState } from "../neon/views/friendsModal.ts";
import { renderSettingsModal, type SettingsModalState } from "../neon/views/settingsModal.ts";
import { openNeonAssetDownload } from "../neon/views/assetsModal.ts";
import { openPracticeModal } from "../neon/views/practiceModal.ts";
import {
  createInitialPlayerActionState,
  openPlayerActionModal,
  renderPlayerActionModal,
  type PlayerActionModalState,
} from "../neon/views/playerActionModal.ts";
import { chat } from "../../net/chatClient.ts";

export interface NeonMobileShellOptions {
  session: { token: Uint8Array; username: string };
  onBattle(net: PbBattleNet, room: RoomClient): void;
  onLocalPlay(map: MapId, bots: { botCount: number; botSkill: number }): void;
}

function savedServerUrl(): string {
  if (!GW_OVERRIDE) return defaultServerUrl();
  try { return localStorage.getItem("pbweb.gw") || defaultServerUrl(); } catch { return defaultServerUrl(); }
}

export class NeonMobileShell {
  private host: HTMLDivElement;
  private stageWrapEl: HTMLDivElement;
  private stageBgEl: HTMLDivElement;
  private vignetteEl: HTMLDivElement;
  private railEl: HTMLElement;
  private topbarEl: HTMLElement;
  private mainEl: HTMLElement;
  private chatDrawerEl: HTMLElement;
  private overlayEl: HTMLDivElement;
  private portraitGuardEl: HTMLDivElement;
  private toastEl: HTMLDivElement;
  private toastTimer: number | undefined;

  readonly ctl: Lobby2017;
  private readonly onLocalPlayCb: NeonMobileShellOptions["onLocalPlay"];
  private preview: CrossPreview | null = null;
  private privateHub: PrivateHub;
  private mobileHud: MobileHudModal;

  private bgm: HTMLAudioElement | null = null;
  private bgmVol = 1;
  private paused = false;
  private paintPending = false;
  private lastPage: Page | null = null;
  private statsCollapsed = false;
  private stageRo: ResizeObserver | null = null;
  private framingRaf = 0;

  private filter: "all" | "open" | "waiting" = "all";
  private search = "";
  private chatOpen = false;
  private chatDraft = "";
  private lastSeenChatCount = 0;

  private clanState: ClanViewState = createInitialClanState();
  private friendsState: FriendsModalState = createInitialFriendsState();
  private settingsState: SettingsModalState = { open: false, tab: "control" };
  private playerActionState: PlayerActionModalState = createInitialPlayerActionState();
  private lastOverlaySnap = "";

  private unsubs: (() => void)[] = [];

  constructor(opts: NeonMobileShellOptions) {
    this.onLocalPlayCb = opts.onLocalPlay;
    this.host = document.createElement("div");
    this.host.id = "pb-neon-mobile-shell";
    this.host.className = "nm-root";
    document.body.appendChild(this.host);

    this.stageWrapEl = document.createElement("div");
    this.stageWrapEl.className = "nm-stage-wrap";
    this.stageBgEl = document.createElement("div");
    this.stageBgEl.className = "nm-stage-bg";
    this.stageWrapEl.appendChild(this.stageBgEl);

    this.vignetteEl = document.createElement("div");
    this.vignetteEl.className = "nm-vignette";

    this.railEl = document.createElement("aside");
    this.railEl.className = "nm-rail";

    this.topbarEl = document.createElement("header");
    this.topbarEl.className = "nm-topbar";

    this.mainEl = document.createElement("main");
    this.mainEl.className = "nm-main";

    this.chatDrawerEl = document.createElement("aside");
    this.chatDrawerEl.className = "nm-chat-drawer";
    this.chatDrawerEl.style.display = "none";

    this.overlayEl = document.createElement("div");

    this.portraitGuardEl = document.createElement("div");
    this.portraitGuardEl.className = "nm-portrait-guard";
    this.portraitGuardEl.innerHTML = `
      <div class="nm-portrait-box">
        <div style="font-size:32px;line-height:1;">📱↻</div>
        <div style="font-size:16px;font-weight:900;color:#fff;">Putar HP ke Mode Landscape</div>
        <div style="font-size:13px;color:var(--neon-muted);">
          Tampilan Mobile PB Neon dan kontrol FPS dirancang khusus untuk layar horizontal (landscape) agar lega dan tidak kepotong.
        </div>
        <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="nm-allow-portrait">Tetap Lanjut (Portrait)</button>
      </div>`;
    this.portraitGuardEl.querySelector<HTMLButtonElement>("#nm-allow-portrait")!.onclick = () => {
      this.host.classList.add("allow-portrait");
    };

    this.toastEl = document.createElement("div");
    this.toastEl.className = "neon-toast";
    this.toastEl.style.display = "none";

    this.host.append(
      this.stageWrapEl,
      this.vignetteEl,
      this.railEl,
      this.topbarEl,
      this.mainEl,
      this.chatDrawerEl,
      this.overlayEl,
      this.portraitGuardEl,
      this.toastEl,
    );

    this.privateHub = new PrivateHub(
      this.host,
      (gold, cash) => {
        const p = this.ctl.player;
        if (p) p.dispatch({ type: "wallet", wallet: { gold, cash, tags: p.state.wallet?.tags ?? 0 } });
        this.ctl.draw();
      },
      opts.session.token,
    );
    this.privateHub.setBarVisible(false);

    this.mobileHud = new MobileHudModal(this.host);
    void syncMobileHudFromServer(opts.session.token);

    this.ctl = new Lobby2017({
      serverUrl: savedServerUrl(),
      username: opts.session.username,
      token: opts.session.token,
      render: () => this.schedulePaint(),
      onBattle: (net, room) => { this.bgm?.pause(); opts.onBattle(net, room); },
      onLocalPlay: (map, bots) => { this.bgm?.pause(); opts.onLocalPlay(map, bots); },
      onOptions: () => { this.settingsState.open = true; this.paint(true); },
      onExit: () => {
        this.dispose();
        clearSession();
        allowLeave();
        location.reload();
      },
    });
    this.ctl.cosmeticUse = (it) => openNeonUseItemModal(this.ctl, it);

    this.unsubs.push(
      subscribeTelemetry((t) => { setCurrentPingMs(t.pingMs); if (!this.paused) this.refreshPingOnly(); }),
      friendList.subscribe(() => this.schedulePaint()),
      noteList.subscribe(() => this.schedulePaint()),
    );

    const onActivity = () => this.ctl.touch();
    for (const ev of ["pointerdown", "keydown", "wheel"] as const) {
      window.addEventListener(ev, onActivity, { capture: true, passive: true });
      this.unsubs.push(() => window.removeEventListener(ev, onActivity, { capture: true }));
    }

    this.syncPreviewLifecycle();
    this.stageRo = new ResizeObserver(() => this.scheduleFramingUpdate());
    this.stageRo.observe(this.host);

    void loadCrossIcons().then(() => this.schedulePaint());
    this.startBgm();
    this.paint(true);
    void this.ctl.start();
  }

  get player(): PlayerStore | null { return this.ctl.player; }
  get missions(): MissionClient | null { return this.ctl.missions; }
  get channelType(): number | null { return this.ctl.channelType; }
  get clanPairing(): boolean { return this.ctl.clanPairing; }

  hide(): void {
    this.paused = true;
    this.host.style.display = "none";
    this.preview?.dispose();
    this.preview = null;
    this.bgm?.pause();
    if (this.host.isConnected) this.host.remove();
  }

  show(): void {
    this.paused = false;
    if (!this.host.isConnected) document.body.appendChild(this.host);
    this.host.style.display = "grid";
    this.syncPreviewLifecycle();
    this.preview?.setPaused(false);
    this.preview?.paint();
    this.bgm?.play().catch(() => {});
    this.paint(true);
  }

  private dispose(): void {
    cancelAnimationFrame(this.framingRaf);
    this.stageRo?.disconnect();
    this.stageRo = null;
    this.bgm?.pause();
    this.privateHub.dispose();
    this.mobileHud.dispose();
    this.preview?.dispose();
    this.preview = null;
    this.ctl.dispose();
    for (const u of this.unsubs) u();
    this.unsubs = [];
    this.host.remove();
  }

  private syncPreviewLifecycle(): void {
    const lite = isLiteMode();
    if (!lite && !this.preview) {
      try {
        this.preview = new CrossPreview(this.stageBgEl, this.ctl);
        if (this.paused) this.preview.setPaused(true);
      } catch {
        this.preview = null;
      }
    } else if (lite && this.preview) {
      this.preview.dispose();
      this.preview = null;
    }
  }

  private scheduleFramingUpdate(): void {
    cancelAnimationFrame(this.framingRaf);
    this.framingRaf = requestAnimationFrame(() => {
      this.framingRaf = 0;
      this.updateShowroomFraming();
    });
  }

  private updateShowroomFraming(): void {
    if (!this.preview) return;
    const p = this.ctl.page;
    if (p === "lobby" || p === "room" || p === "inventory" || p === "shop") {
      const hostRect = this.host.getBoundingClientRect();
      const col = this.mainEl.querySelector<HTMLElement>(".neon-showroom-col");
      const colRect = col?.getBoundingClientRect();
      let screenX = 0.23;
      if (hostRect.width > 0 && colRect && colRect.width > 0) {
        const raw = (colRect.left + colRect.width * 0.5 - hostRect.left) / hostRect.width;
        screenX = Math.max(0.16, Math.min(0.34, raw));
      }
      const isStageScreen = p === "lobby" || p === "room";
      this.preview.setFraming({
        screenX,
        shiftY: isStageScreen ? -0.02 : 0.04,
        minHeadY: isStageScreen ? 0.22 : 0.14,
      });
    } else if (p === "channels" || p === "profile") {
      this.preview.setFraming({ screenX: 0.25, shiftY: 0.02, minHeadY: 0.12 });
    } else {
      this.preview.setFraming(null);
    }
  }

  private startBgm(): void {
    try {
      const a = new Audio();
      a.loop = true;
      a.src = "/assets/sfx/cross/PB_BGM_NO4_2.ogg";
      this.bgm = a;
      this.unsubs.push(onSettings((s) => { a.volume = this.bgmVol = bgmGain(s); }));
      a.volume = this.bgmVol;
      const kick = () => {
        if (!this.paused) void a.play().catch(() => {});
        document.removeEventListener("pointerdown", kick);
        document.removeEventListener("keydown", kick);
      };
      void a.play().catch(() => {
        document.addEventListener("pointerdown", kick);
        document.addEventListener("keydown", kick);
      });
    } catch { /* ignore */ }
  }

  private showToast(text: string): void {
    this.toastEl.textContent = text;
    this.toastEl.style.display = "block";
    clearTimeout(this.toastTimer);
    this.toastTimer = window.setTimeout(() => { this.toastEl.style.display = "none"; }, 3200);
  }

  private schedulePaint(): void {
    if (this.paused || this.paintPending) return;
    this.paintPending = true;
    queueMicrotask(() => {
      this.paintPending = false;
      this.paint(false);
    });
  }

  private refreshPingOnly(): void {
    const badge = this.topbarEl.querySelector<HTMLElement>("#nm-top-ping");
    if (badge) badge.innerHTML = renderSignalHtml(currentPingMs());
  }

  private isTypingInMain(): boolean {
    const ae = document.activeElement;
    if (!ae || !this.mainEl.contains(ae)) return false;
    return ae.tagName === "INPUT" || ae.tagName === "TEXTAREA";
  }

  private isTypingInChat(): boolean {
    const ae = document.activeElement;
    if (!ae || !this.chatDrawerEl.contains(ae)) return false;
    return ae.tagName === "INPUT" || ae.tagName === "TEXTAREA";
  }

  private navigate(target: "main" | "profile" | "inventory" | "shop" | "clan"): void {
    const p = this.ctl.page;
    if (p === "channels") return;
    if (target === "main") {
      if (p === "inventory" || p === "shop" || p === "profile" || p === "clan") {
        this.ctl.closeMenu();
      }
      return;
    }
    if (target === "profile") {
      if (p === "profile") return;
      if (p !== "lobby" && p !== "room") this.ctl.closeMenu();
      this.ctl.openProfile();
      return;
    }
    if (target === "clan") {
      if (p === "clan") return;
      if (p !== "lobby" && p !== "room") this.ctl.closeMenu();
      this.clanState.loaded = false;
      this.ctl.openClan();
      return;
    }
    if (p !== target) this.ctl.openMenu(target);
  }

  private inviteFriend(nick: string): void {
    const r = this.ctl.roomScreen?.room;
    if (!r?.isLeader || (r.room?.state ?? 1) > 1 || this.ctl.busy) {
      this.ctl.say("Hanya Host room yang sedang menunggu yang bisa mengirim undangan.", true);
      return;
    }
    const u = (this.ctl.session?.lobby.playerList() ?? []).find((x) => x.nickname === nick);
    if (!u) {
      this.ctl.say("Pemain harus online di channel yang sama untuk diundang.", true);
      return;
    }
    this.ctl.clanNet?.roomInvite(u.sessionId);
    this.showToast(`Undangan room dikirim ke ${nick}`);
  }

  private toggleChat(open?: boolean): void {
    this.chatOpen = open ?? !this.chatOpen;
    if (this.chatOpen) {
      this.lastSeenChatCount = this.ctl.chatRows().length;
    }
    this.paint(true);
  }

  private unreadChatCount(): number {
    if (this.chatOpen) return 0;
    const total = this.ctl.chatRows().length;
    return Math.max(0, total - this.lastSeenChatCount);
  }

  private paint(force: boolean): void {
    if (this.paused) return;
    if (this.chatOpen) {
      this.lastSeenChatCount = this.ctl.chatRows().length;
    }

    const pageChanged = this.lastPage !== this.ctl.page;
    if (!force && !pageChanged && (this.isTypingInMain() || this.isTypingInChat())) {
      if (this.isTypingInChat()) this.refreshChatLogOnly();
      else this.paintChatDrawer();
      this.paintOverlays(false);
      return;
    }
    this.lastPage = this.ctl.page;
    if (pageChanged && this.ctl.page !== "room" && this.playerActionState.target) {
      this.playerActionState.target = null;
    }

    this.syncPreviewLifecycle();
    if (pageChanged) this.preview?.resetYaw();

    const p = this.ctl.page;
    this.stageWrapEl.style.opacity = p === "lobby" || p === "room" || p === "inventory" || p === "shop"
      ? "1"
      : p === "channels" || p === "profile"
        ? "0.42"
        : "0.18";
    this.preview?.paint();

    const cardsTop = !pageChanged ? (this.mainEl.querySelector<HTMLElement>(".neon-shop-cards")?.scrollTop ?? 0) : 0;
    const roomsTop = !pageChanged ? (this.mainEl.querySelector<HTMLElement>(".nm-room-grid")?.scrollTop ?? 0) : 0;
    const bodyTop = !pageChanged ? (this.mainEl.querySelector<HTMLElement>(".nm-scroll-body")?.scrollTop ?? 0) : 0;
    const slotTops = !pageChanged
      ? Array.from(this.mainEl.querySelectorAll<HTMLElement>(".nm-slot-list"), (el) => el.scrollTop)
      : [];

    this.paintRail();
    this.paintTopBar();
    this.paintMain();

    if (!pageChanged) {
      const nextCards = this.mainEl.querySelector<HTMLElement>(".neon-shop-cards");
      if (nextCards && cardsTop > 0) nextCards.scrollTop = cardsTop;
      const nextRooms = this.mainEl.querySelector<HTMLElement>(".nm-room-grid");
      if (nextRooms && roomsTop > 0) nextRooms.scrollTop = roomsTop;
      const nextBody = this.mainEl.querySelector<HTMLElement>(".nm-scroll-body");
      if (nextBody && bodyTop > 0) nextBody.scrollTop = bodyTop;
      if (slotTops.length) {
        this.mainEl.querySelectorAll<HTMLElement>(".nm-slot-list").forEach((el, idx) => {
          if (slotTops[idx] > 0) el.scrollTop = slotTops[idx];
        });
      }
    }

    this.paintChatDrawer();
    this.paintOverlays(force);
    this.scheduleFramingUpdate();
  }

  private paintRail(): void {
    const p = this.ctl.page;
    const inChannel = p !== "channels";
    const activeNav = p === "lobby" || p === "room" ? "main" : p;
    const SVG_PLAY = `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="3"/><line x1="12" y1="3" x2="12" y2="7"/><line x1="12" y1="17" x2="12" y2="21"/><line x1="3" y1="12" x2="7" y2="12"/><line x1="17" y1="12" x2="21" y2="12"/></svg>`;
    const SVG_PROF = `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/></svg>`;
    const SVG_INV = `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="7" width="18" height="13" rx="2"/><path d="M8 7V5a4 4 0 0 1 8 0v2"/><line x1="3" y1="13" x2="21" y2="13"/></svg>`;
    const SVG_SHOP = `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="21" r="1"/><circle cx="20" cy="21" r="1"/><path d="M1 1h4l2.68 13.39a2 2 0 0 0 2 1.61h9.72a2 2 0 0 0 2-1.61L23 6H6"/></svg>`;
    const SVG_CLAN = `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>`;
    const SVG_SET = `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.78 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>`;
    const SVG_EXIT = `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18.36 6.64a9 9 0 1 1-12.73 0"/><line x1="12" y1="2" x2="12" y2="12"/></svg>`;

    const items: [string, string, string][] = [
      ["main", SVG_PLAY, "Main"],
      ["profile", SVG_PROF, "Profil"],
      ["inventory", SVG_INV, "Tas"],
      ["shop", SVG_SHOP, "Toko"],
      ["clan", SVG_CLAN, "Klan"],
    ];

    this.railEl.innerHTML = `
      <div class="nm-brand" title="NEON PLAY Mobile">
        <img src="${BRAND_ICON_URL}" alt="NEON PLAY" style="width:34px;height:34px;border-radius:7px;object-fit:contain;" onerror="this.parentElement.innerHTML='NP<em>M</em>'" />
      </div>
      <nav class="nm-rail-nav">
        ${items.map(([id, ico, lbl]) => `
          <button type="button" class="nm-rail-btn ${activeNav === id ? "active" : ""}" data-nav="${id}" ${!inChannel ? "disabled" : ""}>
            <span class="nm-ico">${ico}</span>
            <span>${lbl}</span>
          </button>`).join("")}
      </nav>
      <div class="nm-rail-foot">
        <button type="button" class="nm-rail-btn" id="nm-rail-settings" title="Pengaturan">
          <span class="nm-ico">${SVG_SET}</span>
          <span>Atur</span>
        </button>
        <button type="button" class="nm-rail-btn" id="nm-rail-exit" title="${inChannel ? "Ganti Server / Keluar" : "Keluar"}">
          <span class="nm-ico">${SVG_EXIT}</span>
          <span>Keluar</span>
        </button>
      </div>`;

    this.railEl.querySelectorAll<HTMLButtonElement>("[data-nav]").forEach((b) => {
      b.onclick = () => this.navigate(b.dataset.nav as "main" | "profile" | "inventory" | "shop" | "clan");
    });
    this.railEl.querySelector<HTMLButtonElement>("#nm-rail-settings")!.onclick = () => {
      this.settingsState.open = true;
      this.paint(true);
    };
    this.railEl.querySelector<HTMLButtonElement>("#nm-rail-exit")!.onclick = () => {
      this.ctl.msg = {
        text: "Keluar kembali ke halaman login?",
        onOk: () => this.ctl.click("main", MAIN_BUTTONS.exit),
        onCancel: () => {},
      };
      this.paint(true);
    };
  }

  private paintTopBar(): void {
    const chr = this.ctl.chrome();
    const p = this.ctl.page;
    const inChannel = p !== "channels";
    const unreadNotes = noteList.list.filter((n) => n.state === NoteState.UNREAD).length;
    const friendReqs = friendList.list.filter((f) => !!f && crossState(f.status) === CrossState.RECEIVED).length;
    const notifBadge = unreadNotes + friendReqs;
    const unreadChat = this.unreadChatCount();

    let title = "Pilih Server & Channel";
    let sub = chr.nickname || "Prajurit";
    if (p === "lobby") {
      title = chr.serverLabel || "Lobby Room";
      sub = "";
    } else if (p === "room") {
      const info = this.ctl.roomScreen?.room?.room;
      title = info ? `#${String(info.roomId + 1).padStart(3, "0")} ${info.name}` : "Ready Room";
      sub = info ? stageName(info.mapId) : "";
    } else if (p === "profile") title = "Profil Pemain";
    else if (p === "inventory") title = "Inventaris & Loadout";
    else if (p === "shop") title = "Toko Perlengkapan";
    else if (p === "clan") title = "Klan";

    this.topbarEl.innerHTML = `
      <div class="nm-top-left">
        ${p === "channels" ? brandLogoHtml(20) : ""}
        <span class="nm-top-title">${esc(title)}</span>
        ${sub ? `<span class="nm-top-sub" style="display:inline-flex;align-items:center;gap:5px;">${p === "lobby" ? rankIconHtml(chr.rank, 16) : ""}<span>${esc(sub)}</span></span>` : ""}
      </div>
      <div class="nm-top-right">
        ${inChannel ? `
          <div class="nm-wallet-chip neon-num">
            <span class="neon-gold">🪙 ${fmtInt(chr.gold)}</span>
            <span class="neon-cash">💎 ${fmtInt(chr.cash)}</span>
          </div>` : ""}
        <button type="button" class="nm-chip-btn vip" id="nm-btn-vip" title="VIP Shop, Bonus &amp; Redeem">★ VIP</button>
        <button type="button" class="nm-chip-btn" id="nm-btn-friends" title="Teman &amp; Pesan">
          👥${notifBadge > 0 ? `<span class="nm-badge-count">${notifBadge}</span>` : ""}
        </button>
        ${inChannel ? `
          <button type="button" class="nm-chip-btn ${this.chatOpen ? "active" : ""}" id="nm-btn-chat" title="Buka/Tutup Chat">
            💬${unreadChat > 0 ? `<span class="nm-badge-dot"></span>` : ""}
          </button>` : ""}
        <button type="button" class="nm-chip-btn" id="nm-btn-practice" title="Latihan Aim Offline">🎯 Latihan</button>
        <button type="button" class="nm-chip-btn" id="nm-btn-assets" title="Unduh Aset Offline">⬇</button>
        <div class="neon-ping-badge" id="nm-top-ping">${renderSignalHtml(currentPingMs())}</div>
        <button type="button" class="nm-chip-btn" id="nm-btn-classic" title="Beralih ke UI Lama">⇄ UI Lama</button>
      </div>`;

    this.topbarEl.querySelector<HTMLButtonElement>("#nm-btn-vip")!.onclick = () => this.privateHub.open("bonus");
    this.topbarEl.querySelector<HTMLButtonElement>("#nm-btn-friends")!.onclick = () => {
      this.friendsState.open = true;
      this.paint(true);
    };
    this.topbarEl.querySelector<HTMLButtonElement>("#nm-btn-chat")?.addEventListener("click", () => this.toggleChat());
    this.topbarEl.querySelector<HTMLButtonElement>("#nm-btn-practice")!.onclick = () =>
      openPracticeModal(this.host, (map, bots) => {
        this.bgm?.pause();
        this.onLocalPlayCb(map, bots);
      });
    this.topbarEl.querySelector<HTMLButtonElement>("#nm-btn-assets")!.onclick = () => openNeonAssetDownload(this.host);
    this.topbarEl.querySelector<HTMLButtonElement>("#nm-btn-classic")!.onclick = () => switchLobbyUi("cross");
  }

  private paintMain(): void {
    this.mainEl.innerHTML = "";
    switch (this.ctl.page) {
      case "channels":
        this.paintChannels(this.mainEl);
        break;
      case "lobby":
        this.paintLobby(this.mainEl);
        break;
      case "room":
        this.paintReadyRoom(this.mainEl);
        break;
      case "profile": {
        const scroll = document.createElement("div");
        scroll.className = "nm-scroll-body";
        renderProfileView(scroll, this.ctl);
        this.mainEl.appendChild(scroll);
        break;
      }
      case "inventory": {
        const scroll = document.createElement("div");
        scroll.className = "nm-scroll-body";
        renderInventoryView(scroll, this.ctl, {
          onRotateChara: (d) => this.preview?.addYaw(d),
          onResetChara: () => this.preview?.resetYaw(),
          onPreviewChange: () => this.preview?.paint(),
          statsCollapsed: this.statsCollapsed,
          onToggleStats: () => { this.statsCollapsed = !this.statsCollapsed; this.paint(true); },
          liteMode: isLiteMode(),
          onEnable3d: () => { setLiteMode(false); this.syncPreviewLifecycle(); this.paint(true); },
        });
        this.mainEl.appendChild(scroll);
        break;
      }
      case "shop": {
        const scroll = document.createElement("div");
        scroll.className = "nm-scroll-body";
        renderShopView(scroll, this.ctl, () => this.privateHub.open("vipshop"), {
          onRotateChara: (d) => this.preview?.addYaw(d),
          onResetChara: () => this.preview?.resetYaw(),
          onPreviewChange: () => this.preview?.paint(),
          statsCollapsed: this.statsCollapsed,
          onToggleStats: () => { this.statsCollapsed = !this.statsCollapsed; this.paint(true); },
          liteMode: isLiteMode(),
          onEnable3d: () => { setLiteMode(false); this.syncPreviewLifecycle(); this.paint(true); },
        });
        this.mainEl.appendChild(scroll);
        break;
      }
      case "clan": {
        const scroll = document.createElement("div");
        scroll.className = "nm-scroll-body";
        renderClanView(scroll, this.ctl, this.clanState);
        this.mainEl.appendChild(scroll);
        break;
      }
    }
  }

  private paintChannels(container: HTMLElement): void {
    const wrap = document.createElement("div");
    wrap.className = "nm-ch-wrap";

    const chr = this.ctl.chrome();
    if (chr.nickname) {
      const strip = document.createElement("div");
      strip.className = "nm-player-strip";
      strip.innerHTML = renderPlayerStatusCardHtml(chr, { compact: true });
      wrap.appendChild(strip);
    }

    if (!this.ctl.channels) {
      const barHead = document.createElement("div");
      barHead.className = "nm-bar-head";
      barHead.innerHTML = `
        <strong style="font-size:15px;color:#fff;">Pilih Server</strong>
        <button type="button" class="neon-btn neon-btn-sm" id="nm-srv-refresh">↻ Muat Ulang</button>`;
      const grid = document.createElement("div");
      grid.className = "nm-ch-grid";
      grid.id = "nm-srv-grid";
      wrap.append(barHead, grid);
      barHead.querySelector<HTMLButtonElement>("#nm-srv-refresh")!.onclick = () => { void this.ctl.start(); };
      if (!this.ctl.servers.length) {
        grid.innerHTML = `<div style="color:var(--neon-muted);padding:12px;">Memuat daftar server...</div>`;
      } else {
        for (const sv of this.ctl.servers) {
          const card = document.createElement("div");
          card.className = "nm-ch-card";
          const name = (sv.name ?? "").trim() || `Server ${sv.index}`;
          const pct = sv.maxPlayers > 0 ? Math.min(100, Math.round((sv.players / sv.maxPlayers) * 100)) : 0;
          card.innerHTML = `
            <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
              <strong style="font-size:14px;color:#fff;">${esc(name)}</strong>
              <span class="neon-badge-ready">${sv.category ? esc(sv.category) : "Publik"}</span>
            </div>
            <div style="font-size:12px;color:var(--neon-muted);" class="neon-num">${sv.players} / ${sv.maxPlayers || 100} Pemain</div>
            <div style="height:5px;border-radius:3px;background:rgba(255,255,255,0.08);overflow:hidden;">
              <div style="height:100%;width:${pct}%;background:var(--neon-cyan);"></div>
            </div>`;
          card.onclick = () => { void this.ctl.pickServer(sv); };
          grid.appendChild(card);
        }
      }
    } else {
      const srvName = (this.ctl.server?.name ?? "").trim() || `Server ${this.ctl.server?.index ?? 1}`;
      const players = this.ctl.channels.channelPlayers;
      const maxPer = this.ctl.channels.maxPerChannel || 100;

      const barHead = document.createElement("div");
      barHead.className = "nm-bar-head";
      barHead.innerHTML = `
        <strong style="font-size:15px;color:#fff;">${esc(srvName)} · Pilih Channel</strong>
        <div style="display:flex;gap:6px;">
          ${this.ctl.servers.length > 1 ? `<button type="button" class="neon-btn neon-btn-sm" id="nm-ch-back">‹ Server</button>` : ""}
          <button type="button" class="neon-btn neon-btn-sm" id="nm-ch-refresh">↻ Refresh</button>
        </div>`;
      const grid = document.createElement("div");
      grid.className = "nm-ch-grid";
      grid.id = "nm-ch-grid";
      wrap.append(barHead, grid);
      barHead.querySelector<HTMLButtonElement>("#nm-ch-back")?.addEventListener("click", () => {
        this.ctl.channels = null;
        this.ctl.draw();
      });
      barHead.querySelector<HTMLButtonElement>("#nm-ch-refresh")!.onclick = () => {
        if (this.ctl.server) void this.ctl.pickServer(this.ctl.server);
      };
      const pubList = publicChannelsForCount(players.length || 10).sort((a, b) => {
        const ca = canEnterChannel(a.index, this.ctl.server?.channelTypes[a.index] ?? 0, true).allowed ? 0 : 1;
        const cb = canEnterChannel(b.index, this.ctl.server?.channelTypes[b.index] ?? 0, true).allowed ? 0 : 1;
        return ca - cb || a.slot - b.slot;
      });
      for (const pub of pubList) {
        const i = pub.index;
        const p = players[i] ?? 0;
        const pct = Math.min(100, Math.round((p / maxPer) * 100));
        const chType = this.ctl.server?.channelTypes[i] ?? 0;
        const meta = channelMeta(i, chType);
        const gate = canEnterChannel(i, chType, true);
        const badgeCls = meta.kind === "mobile" || meta.kind === "clan" ? "neon-badge-host" : "neon-badge-ready";
        const card = document.createElement("div");
        card.className = `nm-ch-card ${this.ctl.chSelected === i ? "selected" : ""}`;
        if (!gate.allowed) card.style.opacity = "0.48";
        card.innerHTML = `
          <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
            <div style="min-width:0;">
              <strong style="font-size:13px;color:#fff;display:block;">${esc(pub.fullTitle)}</strong>
              <span style="font-size:10px;color:var(--neon-muted);" class="neon-num">CH 0${pub.slot}</span>
            </div>
            <span class="${badgeCls}">${esc(meta.badgeLabel)}</span>
          </div>
          <div style="font-size:11px;color:var(--neon-muted);">${gate.allowed ? esc(meta.hint) : `Terkunci (${esc(meta.shortTag)} saja)`}</div>
          <div style="font-size:12px;color:var(--neon-muted);" class="neon-num">${p} / ${maxPer} Pemain</div>
          <div style="height:5px;border-radius:3px;background:rgba(255,255,255,0.08);overflow:hidden;">
            <div style="height:100%;width:${pct}%;background:${pct > 80 ? "var(--neon-orange)" : "var(--neon-cyan)"};"></div>
          </div>`;
        card.onclick = () => {
          if (!gate.allowed) {
            this.ctl.say(gate.reason || "Channel khusus perangkat PC.", true);
            return;
          }
          this.ctl.chSelected = i;
          void this.ctl.enterChannel(i);
        };
        grid.appendChild(card);
      }
    }

    container.appendChild(wrap);
  }

  private paintLobby(container: HTMLElement): void {
    const split = document.createElement("div");
    split.className = "nm-lobby-split";

    // Left Column: Transparent 3D Character Stage + Compact Player Chip + Quick Actions
    const stageCol = document.createElement("div");
    stageCol.className = "nm-lobby-stage neon-showroom-col";

    const chr = this.ctl.chrome();
    const expInfo = expProgressInfo(chr.expText, chr.rank);
    const rName = rankDisplay(chr.rank);
    const recStr = (chr.record || "0M / 0K").replace(/^(\d+)\s*[Vv]\s+(\d+)\s*[Dd]$/, "$1M / $2K");
    const kdStr = chr.kd || "0/0";

    const playerChip = document.createElement("div");
    playerChip.className = "nm-lobby-player-chip";
    playerChip.innerHTML = `
      <div class="nm-lpc-head">
        ${rankIconHtml(chr.rank, 22)}
        <div style="min-width:0;flex:1;">
          <div style="display:flex;align-items:center;gap:4px;min-width:0;">
            <strong class="nm-lpc-nick">${esc(chr.nickname || "Prajurit")}</strong>
            ${chr.clan ? `<span class="neon-badge-ready" style="font-size:9.5px;padding:0 4px;">[${esc(chr.clan)}]</span>` : ""}
          </div>
          <div class="nm-lpc-rank">${esc(rName)}</div>
        </div>
      </div>
      <div class="nm-lpc-exp">
        <div class="nm-exp-bar"><div class="nm-exp-fill" style="width:${expInfo.pct}%;"></div></div>
        <div class="nm-lpc-stats neon-num">
          <span>M/K <strong>${esc(recStr)}</strong></span>
          <span>K/D <strong>${esc(kdStr)}</strong></span>
          <span>EXP <strong>${esc(expInfo.pctLabel)}</strong></span>
        </div>
      </div>`;

    const dragZone = document.createElement("div");
    dragZone.className = "neon-chara-drag-zone";
    dragZone.title = "Geser kiri/kanan untuk memutar karakter";
    bindCharaDragZone(dragZone, (d) => this.preview?.addYaw(d), () => this.preview?.resetYaw());
    if (isLiteMode()) {
      dragZone.innerHTML = `<button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="nm-lobby-enable-3d">Aktifkan Preview 3D</button>`;
      dragZone.querySelector<HTMLButtonElement>("#nm-lobby-enable-3d")!.onclick = () => {
        setLiteMode(false);
        this.syncPreviewLifecycle();
        this.paint(true);
      };
    }

    const quickRow = document.createElement("div");
    quickRow.className = "nm-lobby-quick-actions";
    quickRow.innerHTML = `
      <button type="button" class="neon-btn neon-btn-sm" id="nm-quick-chara">⇄ Karakter</button>
      <button type="button" class="neon-btn neon-btn-sm" id="nm-quick-loadout">🎒 Loadout</button>`;
    quickRow.querySelector<HTMLButtonElement>("#nm-quick-chara")!.onclick = () => {
      this.ctl.openMenu("inventory");
      this.ctl.setMenu({ tab: "chara", filter: "all", top: 0, selected: null });
    };
    quickRow.querySelector<HTMLButtonElement>("#nm-quick-loadout")!.onclick = () => {
      this.ctl.openMenu("inventory");
      this.ctl.setMenu({ tab: "weapon", filter: "all", top: 0, selected: null });
    };

    stageCol.append(playerChip, dragZone, quickRow);

    // Right Column: Floating Glass Room List Panel
    const roomPanel = document.createElement("div");
    roomPanel.className = "nm-lobby-panel neon-panel";

    const bar = document.createElement("div");
    bar.className = "nm-lobby-bar";

    const barTop = document.createElement("div");
    barTop.className = "nm-lobby-bar-top";
    const pills = document.createElement("div");
    pills.className = "neon-pills nm-lobby-pills";
    for (const [k, label] of [["all", "Semua"], ["open", "Terbuka"], ["waiting", "Menunggu"]] as const) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `neon-pill ${this.filter === k ? "active" : ""}`;
      b.style.minHeight = "28px";
      b.style.padding = "0 8px";
      b.style.fontSize = "11px";
      b.textContent = label;
      b.onclick = () => { this.filter = k; this.paint(true); };
      pills.appendChild(b);
    }

    const countSpan = document.createElement("span");
    countSpan.className = "nm-lobby-count neon-num";

    const grid = document.createElement("div");
    grid.className = "nm-room-grid";

    const fillRoomGrid = () => {
      grid.innerHTML = "";
      const allRooms = this.ctl.sortedRooms();
      const q = this.search.trim().toLowerCase();
      const filtered = allRooms
        .map((r, idx) => ({ r, idx }))
        .filter(({ r }) => {
          if (this.filter === "open" && ((r.flag & STAGE_PASSWORD) !== 0 || r.players >= r.slots)) return false;
          if (this.filter === "waiting" && r.state > 1) return false;
          if (q) {
            const num = String(r.roomId + 1);
            const mapN = stageName(r.mapId).toLowerCase();
            if (!num.includes(q) && !r.name.toLowerCase().includes(q) && !mapN.includes(q)) return false;
          }
          return true;
        });

      countSpan.textContent = `${filtered.length} room`;

      if (!filtered.length) {
        grid.innerHTML = `
          <div style="grid-column:1 / -1;padding:24px;text-align:center;color:var(--neon-muted);">
            Belum ada room yang sesuai. Tekan <strong>+ Buat Room</strong> atau <strong>⚡ Cepat</strong> untuk langsung bermain!
          </div>`;
        return;
      }

      for (const { r, idx } of filtered) {
        const card = document.createElement("div");
        card.className = `nm-room-card ${this.ctl.roomSel === idx ? "selected" : ""}`;
        const locked = (r.flag & STAGE_PASSWORD) !== 0;
        const numStr = String(r.roomId + 1).padStart(3, "0");
        const mapTitle = stageName(r.mapId);
        const modeStr = modeLabel(r.rule, r.stage, r.roomType);
        const playing = r.state > 1;
        card.innerHTML = `
          <img class="nm-room-card-thumb" src="${mapThumbUrl(r.mapId)}" alt="${esc(mapTitle)}" onerror="this.src='${MAP_FALLBACK_IMG}'">
          <div class="nm-room-card-body">
            <div class="nm-room-card-title">
              <span style="color:var(--neon-cyan);">#${numStr}</span> ${locked ? "🔒 " : ""}${esc(r.name || `Room ${numStr}`)}
            </div>
            <div class="nm-room-card-meta">${esc(mapTitle)} · ${esc(modeStr)}</div>
          </div>
          <div class="nm-room-card-right">
            <span class="${playing ? "neon-badge-host" : "neon-badge-ready"}">${playing ? "MAIN" : "MENUNGGU"}</span>
            <span class="neon-num nm-room-card-players">👥 ${r.players}/${r.slots}</span>
          </div>`;
        card.onclick = () => {
          this.ctl.listSelect("rooms", idx);
          this.ctl.listActivate("rooms", idx);
        };
        grid.appendChild(card);
      }
    };

    const rightBar = document.createElement("div");
    rightBar.className = "nm-lobby-bar-right";
    rightBar.innerHTML = `
      <button type="button" class="neon-btn neon-btn-sm" id="nm-room-refresh" title="Refresh">↻</button>
      <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="nm-quick-start">⚡ Cepat</button>
      <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" id="nm-btn-create">+ Buat Room</button>`;
    rightBar.querySelector<HTMLButtonElement>("#nm-room-refresh")!.onclick = () => this.ctl.click("roomlist", "btn03");
    rightBar.querySelector<HTMLButtonElement>("#nm-quick-start")!.onclick = () => this.ctl.click("roomlist", "btn02");
    rightBar.querySelector<HTMLButtonElement>("#nm-btn-create")!.onclick = () => this.ctl.click("roomlist", "btn04");

    barTop.append(pills, rightBar);

    const searchRow = document.createElement("div");
    searchRow.className = "nm-lobby-bar-search";
    const searchInp = document.createElement("input");
    searchInp.type = "text";
    searchInp.className = "nm-search";
    searchInp.placeholder = "Cari nomor, nama room, atau map...";
    searchInp.value = this.search;
    searchInp.oninput = () => {
      this.search = searchInp.value;
      fillRoomGrid();
    };
    searchRow.append(searchInp, countSpan);

    bar.append(barTop, searchRow);
    fillRoomGrid();
    roomPanel.append(bar, grid);

    split.append(stageCol, roomPanel);
    container.appendChild(split);
  }

  private paintReadyRoom(container: HTMLElement): void {
    const rs = this.ctl.roomScreen;
    const r = rs?.room;
    if (!rs || !r || !r.room) {
      container.innerHTML = `<div class="neon-panel" style="padding:24px;text-align:center;">Memuat Room...</div>`;
      return;
    }

    const info = r.room;
    const isRounds = [8, 12, 16, 20, 32].includes(info.roomType);
    const mySlot = r.mySlot;
    const myTeam = mySlot % 2;
    const isLeader = r.isLeader;
    const isReady = r.slots[mySlot]?.state === WIRE_READY;
    const countdownSec = rs.countdown?.running ? Math.ceil(rs.countdown.count) : 0;
    const unreadChat = this.unreadChatCount();
    const inspectedSlot = this.ctl.inspect?.slot ?? -1;
    const totalPlayers = r.slots.filter((s) => !!(s && s.nick)).length;
    const numStr = String(info.roomId + 1).padStart(3, "0");

    const split = document.createElement("div");
    split.className = "nm-ready-split";

    // Left Column: Open 3D Character Showcase + Compact Map Info + Quick Swap/Loadout
    const stageCol = document.createElement("div");
    stageCol.className = "nm-ready-stage neon-showroom-col";

    const mapChip = document.createElement("div");
    mapChip.className = "nm-ready-map-chip";
    mapChip.innerHTML = `
      <div class="nm-ready-map">
        <img src="${mapThumbUrl(info.mapId)}" alt="${esc(stageName(info.mapId))}" onerror="this.src='${MAP_FALLBACK_IMG}'">
        <div style="min-width:0;flex:1;">
          <div style="font-size:12px;font-weight:900;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(stageName(info.mapId))}</div>
          <div style="font-size:10.5px;color:var(--neon-muted);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(modeLabel(info.rule, info.stage, info.roomType))}</div>
          <div style="font-size:10px;color:#CBD5E1;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${info.slotCount} Pemain · ${esc(conditionText(info.killTime, isRounds))}${r.ai ? ` · 🤖 ${r.ai.count}` : ""}</div>
        </div>
      </div>
      ${countdownSec > 0 ? `<div class="neon-badge-host" style="align-self:flex-start;font-size:10.5px;padding:2px 7px;">Mulai dalam ${countdownSec}d...</div>` : ""}
      ${this.ctl.inspect ? `<button type="button" class="nm-ready-inspect-pill" id="nmrr-clear-inspect" title="Kembali ke karakter sendiri">👁 ${esc(this.ctl.inspect.nick || `Slot ${this.ctl.inspect.slot + 1}`)} ✕</button>` : ""}`;
    mapChip.querySelector<HTMLButtonElement>("#nmrr-clear-inspect")?.addEventListener("click", () => {
      this.ctl.inspect = null;
      this.ctl.draw();
    });

    const dragZone = document.createElement("div");
    dragZone.className = "neon-chara-drag-zone";
    dragZone.title = "Geser kiri/kanan untuk memutar karakter";
    bindCharaDragZone(dragZone, (d) => this.preview?.addYaw(d), () => this.preview?.resetYaw());
    if (isLiteMode()) {
      dragZone.innerHTML = `<button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="nmrr-enable-3d">Aktifkan Preview 3D</button>`;
      dragZone.querySelector<HTMLButtonElement>("#nmrr-enable-3d")!.onclick = () => {
        setLiteMode(false);
        this.syncPreviewLifecycle();
        this.paint(true);
      };
    }

    const quickRow = document.createElement("div");
    quickRow.className = "nm-lobby-quick-actions";
    quickRow.innerHTML = `
      <button type="button" class="neon-btn neon-btn-sm" id="nmrr-swap">⇄ Pindah Tim</button>
      <button type="button" class="neon-btn neon-btn-sm" id="nmrr-loadout">🎒 Loadout</button>`;
    quickRow.querySelector<HTMLButtonElement>("#nmrr-swap")!.onclick = () => {
      this.ctl.click("team", myTeam === 0 ? "i3UIButton_BlueTeam" : "i3UIButton");
    };
    quickRow.querySelector<HTMLButtonElement>("#nmrr-loadout")!.onclick = () => {
      this.ctl.openMenu("inventory");
    };

    stageCol.append(mapChip, dragZone, quickRow);

    // Right Column: Floating Glass Ready Room Panel (Header + 2-Team Roster + Sticky CTA Footer)
    const panel = document.createElement("div");
    panel.className = "nm-ready-panel neon-panel";

    const panelHead = document.createElement("div");
    panelHead.className = "nm-ready-panel-head";
    panelHead.innerHTML = `
      <div class="nm-ready-head-title">
        <span style="color:var(--neon-cyan);">#${numStr}</span>
        <strong style="color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(info.name)}</strong>
        <span class="neon-num" style="font-size:11px;color:var(--neon-muted);flex-shrink:0;">👥 ${totalPlayers}/${info.slotCount}</span>
      </div>
      <div class="nm-ready-head-actions">
        <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="nmrr-invite">+ Undang</button>
        <button type="button" class="neon-btn neon-btn-sm" id="nmrr-chat">💬${unreadChat > 0 ? ` (${unreadChat})` : ""}</button>
        ${isLeader ? `<button type="button" class="neon-btn neon-btn-sm" id="nmrr-settings" title="Pengaturan Room">⚙ Room</button>` : ""}
        <button type="button" class="neon-btn neon-btn-danger neon-btn-sm" id="nmrr-leave">↩ Keluar</button>
      </div>`;

    panelHead.querySelector<HTMLButtonElement>("#nmrr-invite")!.onclick = () => {
      this.friendsState.open = true;
      this.friendsState.tab = "friends";
      this.paint(true);
    };
    panelHead.querySelector<HTMLButtonElement>("#nmrr-chat")!.onclick = () => this.toggleChat(true);
    panelHead.querySelector<HTMLButtonElement>("#nmrr-settings")?.addEventListener("click", () => this.ctl.click("mapinfo", "i3UIButtonRoomSet"));
    panelHead.querySelector<HTMLButtonElement>("#nmrr-leave")!.onclick = () => { void this.ctl.leaveRoom(); };

    const teamsEl = document.createElement("div");
    teamsEl.className = "nm-teams";

    const makeTeam = (teamIdx: 0 | 1, title: string, cssClass: "blue" | "orange", listKey: "red" | "blue") => {
      const card = document.createElement("div");
      card.className = `nm-team-card ${cssClass}`;
      const maxPerTeam = Math.max(1, Math.min(8, Math.ceil((info.slotCount || 16) / 2)));
      let occupied = 0;
      for (let i = 0; i < maxPerTeam; i++) {
        if (r.slots[teamIdx + i * 2]?.nick) occupied++;
      }

      card.innerHTML = `
        <div class="nm-team-head">
          <span>${title}</span>
          <span class="neon-num">${occupied}/${maxPerTeam}</span>
        </div>
        <div class="nm-slot-list"></div>`;

      const listEl = card.querySelector<HTMLElement>(".nm-slot-list")!;
      for (let i = 0; i < maxPerTeam; i++) {
        const slotIdx = teamIdx + i * 2;
        const s = r.slots[slotIdx];
        const isMe = slotIdx === mySlot;
        const isHost = slotIdx === r.leaderSlot;
        const isInspected = slotIdx === inspectedSlot;
        const hasPlayer = !!(s && s.nick);
        const row = document.createElement("div");
        row.className = `nm-slot-row ${isMe ? "me" : ""} ${isInspected ? "inspected" : ""} ${!hasPlayer ? "empty" : ""}`;

        if (hasPlayer) {
          const badge = isHost
            ? `<span class="neon-badge-host">HOST</span>`
            : s.state === WIRE_READY
              ? `<span class="neon-badge-ready">SIAP</span>`
              : s.state >= 14
                ? `<span class="neon-badge-host">MAIN</span>`
                : `<span style="font-size:10.5px;color:var(--neon-muted);">Tunggu</span>`;
          row.innerHTML = `
            <div style="display:flex;align-items:center;gap:5px;min-width:0;">
              ${rankIconHtml(s.rank ?? 0, 16)}
              <strong style="font-size:12px;color:${isMe ? "var(--neon-cyan)" : "#F8FAFC"};overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${esc(s.nick)}</strong>
            </div>
            <div style="display:flex;align-items:center;gap:4px;flex-shrink:0;">
              ${badge}
              ${isLeader && !isMe ? `<button type="button" class="neon-btn neon-btn-danger" data-kick="${slotIdx}" style="min-height:22px;padding:0 5px;font-size:9.5px;">Kick</button>` : ""}
            </div>`;
          row.querySelector<HTMLButtonElement>("[data-kick]")?.addEventListener("click", (ev) => {
            ev.stopPropagation();
            r.changeSlot(slotIdx);
          });
        } else {
          row.innerHTML = `<span style="font-size:11px;">+ Pindah ke slot ini</span>`;
        }

        if (hasPlayer && !isMe) {
          row.onclick = () =>
            openPlayerActionModal(
              this.playerActionState,
              {
                slot: slotIdx,
                nick: s.nick,
                team: teamIdx,
                seatNum: i + 1,
                rank: s.rank ?? 0,
                clan: s.clan ?? "",
                isHostTarget: isHost,
              },
              () => this.paint(true),
            );
        } else {
          row.onclick = () => this.ctl.listSelect(listKey, i);
        }
        listEl.appendChild(row);
      }
      return card;
    };

    teamsEl.append(
      makeTeam(1, "TIM BIRU", "blue", "blue"),
      makeTeam(0, "TIM ORANYE", "orange", "red"),
    );

    const panelFoot = document.createElement("div");
    panelFoot.className = "nm-ready-panel-foot";
    panelFoot.innerHTML = `
      <div style="display:flex;align-items:center;gap:6px;min-width:0;">
        <span class="${myTeam === 1 ? "neon-badge-ready" : "neon-badge-host"}" style="font-size:10.5px;">${myTeam === 1 ? "Tim Biru" : "Tim Oranye"}</span>
        <span class="nm-ready-status-txt">${isLeader ? "Anda Host Room" : isReady ? "Status: Siap" : "Menunggu Siap"}</span>
      </div>
      ${isLeader
        ? `<button type="button" class="neon-btn neon-btn-primary neon-btn-sm nm-ready-cta" id="nmrr-main">${countdownSec > 0 ? `Batal (${countdownSec}d)` : "MULAI MATCH"}</button>`
        : `<button type="button" class="neon-btn ${isReady ? "neon-btn-cyan" : "neon-btn-primary"} neon-btn-sm nm-ready-cta" id="nmrr-main">${isReady ? "✓ SIAP (Batal)" : "SIAP"}</button>`
      }`;
    panelFoot.querySelector<HTMLButtonElement>("#nmrr-main")!.onclick = () => {
      this.ctl.click("team", isLeader ? "btnStart" : "btnReady");
    };

    panel.append(panelHead, teamsEl, panelFoot);
    split.append(stageCol, panel);
    container.appendChild(split);
  }

  private paintChatDrawer(): void {
    if (!this.chatOpen || this.ctl.page === "channels") {
      this.chatDrawerEl.style.display = "none";
      this.chatDrawerEl.innerHTML = "";
      return;
    }

    this.chatDrawerEl.style.display = "flex";
    this.chatDrawerEl.innerHTML = "";

    const head = document.createElement("div");
    head.className = "nm-chat-drawer-head";
    const tabsEl = document.createElement("div");
    tabsEl.className = "neon-pills";
    const tabDefs: [ChatTab, string][] = this.ctl.page === "room"
      ? [["all", "Room"], ["team", "Tim"], ["clan", "Klan"], ["whisper", "Bisik"]]
      : [["all", "Umum"], ["clan", "Klan"], ["whisper", "Bisik"]];
    for (const [t, label] of tabDefs) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `neon-pill ${this.ctl.chatTab === t ? "active" : ""}`;
      b.style.minHeight = "30px";
      b.style.padding = "0 10px";
      b.textContent = label;
      b.onclick = () => this.ctl.click("chat", CHAT_TABS[t]);
      tabsEl.appendChild(b);
    }

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "nm-chip-btn";
    closeBtn.textContent = "✕";
    closeBtn.onclick = () => this.toggleChat(false);
    head.append(tabsEl, closeBtn);

    const logBox = document.createElement("div");
    logBox.className = "nm-chat-drawer-log";
    logBox.id = "nm-chat-log-box";
    this.fillChatLog(logBox);

    const inputRow = document.createElement("div");
    inputRow.className = "neon-chat-input-row";
    const chatInp = document.createElement("input");
    chatInp.type = "text";
    chatInp.id = "nm-chat-input";
    chatInp.className = "neon-input";
    chatInp.style.minHeight = "38px";
    chatInp.placeholder = this.ctl.chatTab === "whisper"
      ? (chat.lastWhisper ? `Bisik ke ${chat.lastWhisper}...` : "Pilih pemain atau /w <nick>...")
      : this.ctl.page === "room"
        ? "Ketik pesan room..."
        : "Ketik pesan lobi...";
    chatInp.value = this.chatDraft;
    chatInp.oninput = () => { this.chatDraft = chatInp.value; };
    const sendBtn = document.createElement("button");
    sendBtn.type = "button";
    sendBtn.className = "neon-btn neon-btn-cyan neon-btn-sm";
    sendBtn.style.minHeight = "38px";
    sendBtn.textContent = "Kirim";

    const doSend = () => {
      const val = chatInp.value;
      if (!val.trim()) return;
      if (this.ctl.submit("chat", val)) {
        this.chatDraft = "";
        chatInp.value = "";
        this.refreshChatLogOnly();
      }
    };
    sendBtn.onclick = doSend;
    chatInp.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === "Enter") doSend();
    };
    inputRow.append(chatInp, sendBtn);

    this.chatDrawerEl.append(head, logBox, inputRow);
  }

  private fillChatLog(logBox: HTMLElement): void {
    logBox.innerHTML = "";
    const rows = this.ctl.chatRows();
    if (!rows.length) {
      logBox.innerHTML = `<div style="color:var(--neon-dim);">Belum ada pesan...</div>`;
      return;
    }
    for (const r of rows.slice(-40)) {
      const line = document.createElement("div");
      const [cr, cg, cb] = r.color;
      line.style.color = `rgb(${cr},${cg},${cb})`;
      line.textContent = r.text;
      logBox.appendChild(line);
    }
    requestAnimationFrame(() => { logBox.scrollTop = logBox.scrollHeight; });
  }

  private refreshChatLogOnly(): void {
    const logBox = this.chatDrawerEl.querySelector<HTMLElement>("#nm-chat-log-box");
    if (logBox) this.fillChatLog(logBox);
  }

  private overlaySnapshot(): string {
    return JSON.stringify({
      create: this.ctl.create ?? null,
      friendsOpen: this.friendsState.open,
      friendsTab: this.friendsState.tab,
      friendsCount: friendList.list.length,
      notesCount: noteList.list.length,
      settingsOpen: this.settingsState.open,
      settingsTab: this.settingsState.tab,
      playerActionSlot: this.playerActionState.target?.slot ?? null,
      playerActionNick: this.playerActionState.target?.nick ?? null,
      playerActionView: this.playerActionState.view,
      playerActionLoading: this.playerActionState.loadingInfo,
      playerActionHasInfo: !!this.playerActionState.info,
      playerActionInfoErr: this.playerActionState.infoError,
      playerActionStatsTab: this.playerActionState.statsTab,
      playerActionFeedback: this.playerActionState.feedback?.text ?? null,
      playerActionBusy: this.playerActionState.busy,
      pwd: this.ctl.pwdPrompt ? this.ctl.pwdPrompt.text : null,
      missionDone: this.ctl.missionDone ?? null,
      msg: this.ctl.msg?.text ?? null,
      loading: this.ctl.loading ?? null,
    });
  }

  private paintOverlays(force = true): void {
    const snap = this.overlaySnapshot();
    if (!force && snap === this.lastOverlaySnap) return;
    this.lastOverlaySnap = snap;

    const prevBody = this.overlayEl.querySelector<HTMLElement>(".neon-modal-body");
    const prevScrollTop = prevBody?.scrollTop ?? 0;

    this.overlayEl.innerHTML = "";

    if (this.ctl.create) {
      renderCreateRoomModal(this.overlayEl, this.ctl);
    }

    if (this.friendsState.open) {
      renderFriendsModal(
        this.overlayEl,
        this.ctl,
        this.friendsState,
        () => { this.friendsState.open = false; this.paint(true); },
        (nick) => this.inviteFriend(nick),
      );
    }

    if (this.settingsState.open) {
      renderSettingsModal(
        this.overlayEl,
        this.settingsState,
        () => this.paint(true),
        () => this.mobileHud.open(),
      );
    }

    if (this.playerActionState.target) {
      renderPlayerActionModal(this.overlayEl, this.ctl, this.playerActionState, {
        onClose: () => {
          this.playerActionState.target = null;
          this.paint(true);
        },
        onRedraw: () => this.paint(true),
        onWhisper: () => {
          this.toggleChat(true);
          setTimeout(() => this.chatDrawerEl.querySelector<HTMLInputElement>("#nm-chat-input")?.focus(), 30);
        },
        onToast: (msg) => this.showToast(msg),
      });
    }

    if (this.ctl.pwdPrompt) {
      const q = this.ctl.pwdPrompt;
      const back = document.createElement("div");
      back.className = "neon-backdrop";
      back.innerHTML = `
        <div class="neon-modal" style="width:min(380px,94vw);">
          <div class="neon-modal-head"><h3 class="neon-modal-title">Room Terkunci</h3></div>
          <div class="neon-modal-body">
            <div class="neon-field">
              <label class="neon-label">Masukkan Password Room (Maks 4 karakter)</label>
              <input class="neon-input" id="npw-inp" type="password" maxlength="4" value="${esc(q.text)}" placeholder="••••" />
            </div>
          </div>
          <div class="neon-modal-foot">
            <button type="button" class="neon-btn" id="npw-cancel">Batal</button>
            <button type="button" class="neon-btn neon-btn-primary" id="npw-ok">Masuk Room</button>
          </div>
        </div>`;
      const inp = back.querySelector<HTMLInputElement>("#npw-inp")!;
      inp.oninput = () => this.ctl.input("joinPassword", inp.value);
      inp.onkeydown = (e) => {
        e.stopPropagation();
        if (e.key === "Enter") this.ctl.click("pwd", "i3UIButtonOK");
      };
      back.querySelector<HTMLButtonElement>("#npw-cancel")!.onclick = () => this.ctl.click("pwd", "i3UIButtonComposed3");
      back.querySelector<HTMLButtonElement>("#npw-ok")!.onclick = () => this.ctl.click("pwd", "i3UIButtonOK");
      this.overlayEl.appendChild(back);
      setTimeout(() => inp.focus(), 20);
    }

    if (this.ctl.missionDone) {
      const md = this.ctl.missionDone;
      const back = document.createElement("div");
      back.className = "neon-backdrop";
      back.innerHTML = `
        <div class="neon-modal" style="width:min(420px,94vw);">
          <div class="neon-modal-head"><h3 class="neon-modal-title">🎉 Misi Selesai!</h3></div>
          <div class="neon-modal-body">
            <div>Selamat! Kamu mendapatkan hadiah penyelesaian kartu misi:</div>
            <div style="display:flex;gap:14px;font-weight:900;font-size:16px;">
              <span style="color:var(--neon-cyan);">${esc(md.exp)}</span>
              <span style="color:var(--neon-gold);">${esc(md.point)}</span>
            </div>
          </div>
          <div class="neon-modal-foot">
            <button type="button" class="neon-btn neon-btn-primary" id="nmd-ok">Mantap</button>
          </div>
        </div>`;
      back.querySelector<HTMLButtonElement>("#nmd-ok")!.onclick = () => this.ctl.click("mdone", "i3UIButtonOK");
      this.overlayEl.appendChild(back);
    }

    if (this.ctl.msg) {
      const m = this.ctl.msg;
      const back = document.createElement("div");
      back.className = "neon-backdrop";
      back.style.zIndex = "110";
      back.innerHTML = `
        <div class="neon-modal" style="width:min(420px,94vw);">
          <div class="neon-modal-head"><h3 class="neon-modal-title">Pemberitahuan</h3></div>
          <div class="neon-modal-body" style="white-space:pre-line;font-size:14px;">${esc(m.text)}</div>
          <div class="neon-modal-foot">
            ${m.onCancel ? `<button type="button" class="neon-btn" id="nmg-cancel">Batal</button>` : ""}
            <button type="button" class="neon-btn neon-btn-primary" id="nmg-ok">OK</button>
          </div>
        </div>`;
      back.querySelector<HTMLButtonElement>("#nmg-cancel")?.addEventListener("click", () => this.ctl.click("popup", "btnCancel"));
      back.querySelector<HTMLButtonElement>("#nmg-ok")!.onclick = () => this.ctl.click("popup", "btnOK");
      this.overlayEl.appendChild(back);
    }

    if (this.ctl.loading) {
      const back = document.createElement("div");
      back.className = "neon-backdrop";
      back.style.zIndex = "120";
      back.innerHTML = `
        <div class="neon-panel" style="padding:18px 24px;display:flex;align-items:center;gap:12px;">
          <span class="neon-dot"></span>
          <strong style="font-size:14px;">${esc(this.ctl.loading)}</strong>
        </div>`;
      this.overlayEl.appendChild(back);
    }

    if (prevScrollTop > 0) {
      const nextBody = this.overlayEl.querySelector<HTMLElement>(".neon-modal-body");
      if (nextBody) nextBody.scrollTop = prevScrollTop;
    }
  }
}
