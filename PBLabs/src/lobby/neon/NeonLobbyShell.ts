import "./neon.css";
import { bgmGain, isLiteMode, onSettings, switchLobbyUi } from "../../gameplay/settings.ts";
import type { MapId } from "../../config.ts";
import { clearSession } from "../../net/accountApi.ts";
import type { PbBattleNet } from "../../net/battle.ts";
import { defaultServerUrl, GW_OVERRIDE } from "../../net/connection.ts";
import { chat } from "../../net/chatClient.ts";
import { CrossState, crossState, friendList } from "../../net/friendClient.ts";
import type { MissionClient } from "../../net/missionClient.ts";
import { NoteState, noteList } from "../../net/noteClient.ts";
import type { RoomClient } from "../../net/roomClient.ts";
import { subscribeTelemetry } from "../../net/pingMonitor.ts";
import { allowLeave } from "../../ui/fullscreen.ts";
import { Lobby2017 } from "../core/controller.ts";
import { MAIN_BUTTONS, type Page } from "../core/model.ts";
import { CrossPreview } from "../screensCross/preview.ts";
import { PrivateHub } from "../screensCross/privatePanel.ts";
import { MobileHudModal } from "../screensCross/mobileHudModal.ts";
import { syncMobileHudFromServer } from "../../game/mobileHudConfig.ts";
import { loadCrossIcons } from "../screens/icons.ts";
import type { PlayerStore } from "../state/PlayerStore.ts";
import { brandLogoHtml, currentPingMs, esc, fmtInt, renderSignalHtml, setCurrentPingMs } from "./helpers.ts";
import { renderChannelsView } from "./views/channelsView.ts";
import { renderLobbyView, type LobbyViewUiState } from "./views/lobbyView.ts";
import { renderCreateRoomModal } from "./views/createRoomModal.ts";
import { renderReadyRoomView } from "./views/readyRoomView.ts";
import { renderProfileView } from "./views/profileView.ts";
import { renderInventoryView } from "./views/inventoryView.ts";
import { renderShopView } from "./views/shopView.ts";
import { openNeonUseItemModal } from "./views/useItemModal.ts";
import { createInitialClanState, renderClanView, type ClanViewState } from "./views/clanView.ts";
import { createInitialFriendsState, renderFriendsModal, type FriendsModalState } from "./views/friendsModal.ts";
import { renderSettingsModal, type SettingsModalState } from "./views/settingsModal.ts";
import { openNeonAssetDownload } from "./views/assetsModal.ts";
import { openPracticeModal } from "./views/practiceModal.ts";
import {
  createInitialPlayerActionState,
  openPlayerActionModal,
  renderPlayerActionModal,
  type PlayerActionModalState,
} from "./views/playerActionModal.ts";

export interface NeonLobbyShellOptions {
  session: { token: Uint8Array; username: string };
  onBattle(net: PbBattleNet, room: RoomClient): void;
  onLocalPlay(map: MapId, bots: { botCount: number; botSkill: number }): void;
}

function savedServerUrl(): string {
  if (!GW_OVERRIDE) return defaultServerUrl();
  try { return localStorage.getItem("pbweb.gw") || defaultServerUrl(); } catch { return defaultServerUrl(); }
}

export class NeonLobbyShell {
  private host: HTMLDivElement;
  private stageBg: HTMLDivElement;
  private topbarEl: HTMLElement;
  private mainEl: HTMLElement;
  private overlayEl: HTMLDivElement;
  private bottomNavEl: HTMLElement;
  private toastEl: HTMLDivElement;
  private toastTimer: number | undefined;

  readonly ctl: Lobby2017;
  private readonly onLocalPlayCb: NeonLobbyShellOptions["onLocalPlay"];
  private preview: CrossPreview | null = null;
  private privateHub: PrivateHub;
  private mobileHud: MobileHudModal;

  private bgm: HTMLAudioElement | null = null;
  private bgmVol = 1;
  private paused = false;
  private paintPending = false;
  private lastPage: Page | null = null;

  private lobbyUi: LobbyViewUiState = { filter: "all", search: "", chatOpen: true, chatDraft: "" };
  private roomChatDraft = { text: "" };
  private clanState: ClanViewState = createInitialClanState();
  private friendsState: FriendsModalState = createInitialFriendsState();
  private settingsState: SettingsModalState = { open: false, tab: "control" };
  private playerActionState: PlayerActionModalState = createInitialPlayerActionState();
  private statsCollapsed = false;
  private lastOverlaySnap = "";

  private unsubs: (() => void)[] = [];

  constructor(opts: NeonLobbyShellOptions) {
    this.onLocalPlayCb = opts.onLocalPlay;
    this.host = document.createElement("div");
    this.host.id = "pb-neon-shell";
    this.host.className = "neon-root";
    document.body.appendChild(this.host);

    this.stageBg = document.createElement("div");
    this.stageBg.className = "neon-stage-bg";
    const vig = document.createElement("div");
    vig.className = "neon-vignette";

    this.topbarEl = document.createElement("header");
    this.topbarEl.className = "neon-topbar";

    this.mainEl = document.createElement("main");
    this.mainEl.className = "neon-main";

    this.bottomNavEl = document.createElement("nav");
    this.bottomNavEl.className = "neon-bottom-nav";

    this.overlayEl = document.createElement("div");
    this.toastEl = document.createElement("div");
    this.toastEl.className = "neon-toast";
    this.toastEl.style.display = "none";

    this.host.append(this.stageBg, vig, this.topbarEl, this.mainEl, this.bottomNavEl, this.overlayEl, this.toastEl);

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

    if (!isLiteMode()) {
      try {
        this.preview = new CrossPreview(this.stageBg, this.ctl);
      } catch {
        this.preview = null;
      }
    }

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
    this.host.style.display = "flex";
    if (!isLiteMode() && !this.preview) {
      try {
        this.preview = new CrossPreview(this.stageBg, this.ctl);
      } catch {
        this.preview = null;
      }
    }
    this.preview?.setPaused(false);
    this.preview?.paint();
    this.bgm?.play().catch(() => {});
    this.paint(true);
  }

  private dispose(): void {
    this.bgm?.pause();
    this.privateHub.dispose();
    this.mobileHud.dispose();
    this.preview?.dispose();
    this.ctl.dispose();
    for (const u of this.unsubs) u();
    this.unsubs = [];
    this.host.remove();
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
    const badge = this.topbarEl.querySelector<HTMLElement>("#neon-top-ping");
    if (badge) badge.innerHTML = renderSignalHtml(currentPingMs());
  }

  private isTypingInMain(): boolean {
    const ae = document.activeElement;
    if (!ae || !this.host.contains(ae)) return false;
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

  private paint(force: boolean): void {
    if (this.paused) return;

    // Preserve active text input focus during background polling updates on same page
    const pageChanged = this.lastPage !== this.ctl.page;
    if (!force && !pageChanged && this.isTypingInMain()) {
      this.paintOverlays(false);
      return;
    }
    this.lastPage = this.ctl.page;
    if (pageChanged && this.ctl.page !== "room" && this.playerActionState.target) {
      this.playerActionState.target = null;
    }

    // 3D Showroom camera & visibility
    const show3d = this.ctl.page === "channels" || this.ctl.page === "lobby" || this.ctl.page === "inventory" || this.ctl.page === "shop";
    this.stageBg.style.opacity = show3d ? "1" : "0.22";
    this.preview?.paint();

    this.paintTopBar();
    this.paintBottomNav();
    this.paintMain();
    this.paintOverlays(force);
  }

  private paintTopBar(): void {
    const chr = this.ctl.chrome();
    const p = this.ctl.page;
    const inChannel = p !== "channels";
    const activeNav = p === "lobby" || p === "room" ? "main" : p;
    const unreadNotes = noteList.list.filter((n) => n.state === NoteState.UNREAD).length;
    const friendReqs = friendList.list.filter((f) => !!f && crossState(f.status) === CrossState.RECEIVED).length;
    const notifBadge = unreadNotes + friendReqs;

    this.topbarEl.innerHTML = `
      <div class="neon-brand-wrap">
        ${brandLogoHtml(30)}
        ${chr.serverLabel ? `<div class="neon-server-sub">${esc(chr.serverLabel)}</div>` : ""}
      </div>

      <nav class="neon-nav">
        <button type="button" class="neon-nav-btn ${activeNav === "main" ? "active" : ""}" data-nav="main" ${!inChannel ? "disabled" : ""}>Main</button>
        <button type="button" class="neon-nav-btn ${activeNav === "profile" ? "active" : ""}" data-nav="profile" ${!inChannel ? "disabled" : ""}>Profil</button>
        <button type="button" class="neon-nav-btn ${activeNav === "inventory" ? "active" : ""}" data-nav="inventory" ${!inChannel ? "disabled" : ""}>Inventaris</button>
        <button type="button" class="neon-nav-btn ${activeNav === "shop" ? "active" : ""}" data-nav="shop" ${!inChannel ? "disabled" : ""}>Toko</button>
        <button type="button" class="neon-nav-btn ${activeNav === "clan" ? "active" : ""}" data-nav="clan" ${!inChannel ? "disabled" : ""}>Klan</button>
      </nav>

      <div class="neon-topbar-right">
        ${inChannel ? `
          <div class="neon-wallet-pill neon-num">
            <span class="neon-gold">🪙 ${fmtInt(chr.gold)}</span>
            <span class="neon-cash neon-hide-sm">💎 ${fmtInt(chr.cash)}</span>
          </div>` : ""}
        <button type="button" class="neon-icon-btn" id="ntb-friends" title="Teman, Pesan &amp; Chat">
          👥 ${notifBadge > 0 ? `<span class="neon-badge-host" style="padding:1px 6px;">${notifBadge}</span>` : ""}
        </button>
        <button type="button" class="neon-icon-btn" id="ntb-vip" title="VIP Shop, Bonus &amp; Redeem">★ VIP</button>
        <button type="button" class="neon-icon-btn" id="ntb-practice" title="Latihan Aim Offline">🎯 Latihan</button>
        <button type="button" class="neon-icon-btn" id="ntb-assets" title="Unduh Aset Offline">⬇</button>
        <div class="neon-ping-badge" id="neon-top-ping">${renderSignalHtml(currentPingMs())}</div>
        <button type="button" class="neon-icon-btn" id="ntb-classic" title="Beralih ke UI Lama">⇄ UI Lama</button>
        <button type="button" class="neon-icon-btn" id="ntb-settings" title="Pengaturan">⚙</button>
        <button type="button" class="neon-icon-btn" id="ntb-exit" title="${inChannel ? "Ganti Server / Keluar" : "Keluar"}">⏻</button>
      </div>`;

    this.topbarEl.querySelectorAll<HTMLButtonElement>("[data-nav]").forEach((b) => {
      b.onclick = () => this.navigate(b.dataset.nav as "main" | "profile" | "inventory" | "shop" | "clan");
    });
    this.topbarEl.querySelector<HTMLButtonElement>("#ntb-friends")!.onclick = () => {
      this.friendsState.open = true;
      this.paint(true);
    };
    this.topbarEl.querySelector<HTMLButtonElement>("#ntb-vip")!.onclick = () => this.privateHub.open("bonus");
    this.topbarEl.querySelector<HTMLButtonElement>("#ntb-practice")!.onclick = () =>
      openPracticeModal(this.host, (map, bots) => {
        this.bgm?.pause();
        this.onLocalPlayCb(map, bots);
      });
    this.topbarEl.querySelector<HTMLButtonElement>("#ntb-assets")!.onclick = () => openNeonAssetDownload(this.host);
    this.topbarEl.querySelector<HTMLButtonElement>("#ntb-classic")!.onclick = () => switchLobbyUi("cross");
    this.topbarEl.querySelector<HTMLButtonElement>("#ntb-settings")!.onclick = () => {
      this.settingsState.open = true;
      this.paint(true);
    };
    this.topbarEl.querySelector<HTMLButtonElement>("#ntb-exit")!.onclick = () => {
      this.ctl.msg = {
        text: "Keluar kembali ke halaman login?",
        onOk: () => this.ctl.click("main", MAIN_BUTTONS.exit),
        onCancel: () => {},
      };
      this.paint(true);
    };
  }

  private paintBottomNav(): void {
    const p = this.ctl.page;
    const inChannel = p !== "channels";
    const activeNav = p === "lobby" || p === "room" ? "main" : p;
    const items: [string, string, string][] = [
      ["main", "🎮", "Main"],
      ["profile", "👤", "Profil"],
      ["inventory", "🎒", "Inventaris"],
      ["shop", "🛒", "Toko"],
      ["clan", "🛡", "Klan"],
    ];
    this.bottomNavEl.innerHTML = items
      .map(([id, ico, lbl]) => `
        <button type="button" class="neon-bottom-nav-btn ${activeNav === id ? "active" : ""}" data-bnav="${id}" ${!inChannel ? "disabled" : ""}>
          <span style="font-size:16px;">${ico}</span>
          <span>${lbl}</span>
        </button>`)
      .join("");
    this.bottomNavEl.querySelectorAll<HTMLButtonElement>("[data-bnav]").forEach((b) => {
      b.onclick = () => this.navigate(b.dataset.bnav as "main" | "profile" | "inventory" | "shop" | "clan");
    });
  }

  private paintMain(): void {
    this.mainEl.innerHTML = "";
    switch (this.ctl.page) {
      case "channels":
        renderChannelsView(this.mainEl, this.ctl);
        break;
      case "lobby":
        renderLobbyView(
          this.mainEl,
          this.ctl,
          this.lobbyUi,
          () => this.paint(true),
          () => this.privateHub.open("vipshop"),
        );
        break;
      case "room":
        renderReadyRoomView(
          this.mainEl,
          this.ctl,
          this.roomChatDraft,
          () => { this.friendsState.open = true; this.friendsState.tab = "friends"; this.paint(true); },
          (target) => openPlayerActionModal(this.playerActionState, target, () => this.paint(true)),
        );
        break;
      case "profile":
        renderProfileView(this.mainEl, this.ctl);
        break;
      case "inventory":
        renderInventoryView(this.mainEl, this.ctl, {
          onRotateChara: (d) => this.preview?.addYaw(d),
          onResetChara: () => this.preview?.resetYaw(),
          onPreviewChange: () => this.preview?.paint(),
          statsCollapsed: this.statsCollapsed,
          onToggleStats: () => { this.statsCollapsed = !this.statsCollapsed; this.paint(true); },
        });
        break;
      case "shop":
        renderShopView(this.mainEl, this.ctl, () => this.privateHub.open("vipshop"), {
          onRotateChara: (d) => this.preview?.addYaw(d),
          onResetChara: () => this.preview?.resetYaw(),
          onPreviewChange: () => this.preview?.paint(),
          statsCollapsed: this.statsCollapsed,
          onToggleStats: () => { this.statsCollapsed = !this.statsCollapsed; this.paint(true); },
        });
        break;
      case "clan":
        renderClanView(this.mainEl, this.ctl, this.clanState);
        break;
    }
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
          this.paint(true);
          setTimeout(() => this.mainEl.querySelector<HTMLInputElement>("#nrr-chat-input")?.focus(), 20);
        },
        onToast: (msg) => this.showToast(msg),
      });
    }

    // Room Password Prompt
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

    // Mission Complete Popup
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

    // Controller Message / Confirm Box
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

    // Loading Overlay
    if (this.ctl.loading) {
      const back = document.createElement("div");
      back.className = "neon-backdrop";
      back.style.zIndex = "120";
      back.innerHTML = `
        <div class="neon-panel" style="padding:22px 30px;display:flex;align-items:center;gap:14px;">
          <span class="neon-dot"></span>
          <strong style="font-size:15px;">${esc(this.ctl.loading)}</strong>
        </div>`;
      this.overlayEl.appendChild(back);
    }

    if (prevScrollTop > 0) {
      const nextBody = this.overlayEl.querySelector<HTMLElement>(".neon-modal-body");
      if (nextBody) nextBody.scrollTop = prevScrollTop;
    }
  }
}

// Re-export chat for debug/diagnostics if needed
void chat;
