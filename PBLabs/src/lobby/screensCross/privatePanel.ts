// PB Private Hub: Top Hub bar & on-demand modal for Ranking, VIP Shop, Free Coin, Redeem, Reports, Changelog, and Mode LITE.
import { loadSession } from "../../net/accountApi.ts";
import { cycleGraphicsPreset, getGraphicsPreset, LOBBY_UI_AT_LOAD, switchLobbyUi } from "../../gameplay/settings.ts";
import { APP_VERSION_LABEL, renderChangelogHtml } from "../../ui/changelog.ts";
import { openAssetDownload } from "../../cache/assetDownload.ts";
import { loadCrossIcons, paintIcon } from "../screens/icons.ts";

interface VipCatalogItem {
  itemId: number;
  name: string;
  category: string;
  days: number;
  cash: number;
  minVip: 0 | 1 | 2;
  note: string;
}

interface MedalPackItem {
  id: string;
  name: string;
  category: string;
  cash: number;
  ribbon: number;
  ensign: number;
  medal: number;
  master: number;
  unlockAllTitles: boolean;
  note: string;
}

interface PrivateStatus {
  nickname: string;
  gold: number;
  cash: number;
  vipTier: number;
  freeCoin: { gold: number; cash: number; cooldownSec: number; nextClaimAt: number };
  dailyBonus: { gold: number; cash: number; claimedToday: boolean; vipMultiplier: number };
  vipPrices: Record<string, number>;
  catalog: VipCatalogItem[];
  medals?: {
    ribbon: number;
    ensign: number;
    medal: number;
    master: number;
    titleSlots: number;
    unlockedTitles: number;
  };
  medalCatalog?: MedalPackItem[];
  availableCodes: { code: string; label: string; claimed: boolean }[];
}

interface RankingPlayer {
  position: number;
  nickname: string;
  exp: number;
  kills: number;
  deaths: number;
  headshots: number;
  kdRatio: number;
  hsRate: number;
}

interface CommunityReport {
  id: number;
  reporterNick: string;
  category: string;
  targetNick: string;
  mapName: string;
  description: string;
  status: string;
  createdAt: string;
}

type HubTab = "bonus" | "vipshop" | "titles" | "vip" | "redeem" | "ranking" | "reports" | "changelog";

const API_URL = (import.meta as { env?: Record<string, string | undefined> }).env?.VITE_API_URL;
const ACCOUNT_API_PORT = 8090;

function privateApiUrl(path: string): string {
  if (API_URL) return `${API_URL.replace(/\/+$/, "")}${path}`;
  if (typeof location === "undefined") return `http://127.0.0.1:${ACCOUNT_API_PORT}${path}`;
  if (location.protocol === "https:") return path;
  return `http://${location.hostname}:${ACCOUNT_API_PORT}${path}`;
}

const fmtId = (n: number) => Math.trunc(n).toLocaleString("id-ID");

function escHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" }[c] ?? c));
}

function bytesToBase64(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
  return btoa(s);
}

const CSS = `
.pbpriv-bar{position:fixed;top:6px;left:8px;z-index:52;max-width:calc(100vw - 380px);display:flex;align-items:center;gap:5px;flex-wrap:wrap;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;background:linear-gradient(90deg,rgba(8,12,20,0.96) 0%,rgba(8,12,20,0.88) 88%,transparent 100%);padding:3px 10px 3px 5px;border-radius:6px;}
.pbpriv-top-row{display:flex;align-items:center;gap:5px;flex-wrap:nowrap;}
.pbpriv-items{display:flex;align-items:center;gap:5px;flex-wrap:wrap;}
.pbpriv-mobile-toggle{display:none;height:28px;padding:0 9px;font-size:11px;font-weight:900;letter-spacing:0.06em;border-radius:5px;border:1px solid rgba(34,211,238,0.55);background:rgba(8,14,24,0.92);color:#f8fafc;align-items:center;gap:5px;cursor:pointer;box-shadow:0 0 10px rgba(34,211,238,0.2);}
.pbpriv-mobile-toggle em{font-style:normal;color:#22d3ee;}
.pbpriv-brand{height:30px;padding:0 10px;border-radius:4px;border:1px solid rgba(34,211,238,0.55);background:linear-gradient(135deg,rgba(8,51,68,0.95),rgba(12,18,30,0.95));color:#f8fafc;font-size:12px;font-weight:900;letter-spacing:0.08em;display:inline-flex;align-items:center;gap:4px;box-shadow:0 0 12px rgba(34,211,238,0.22);user-select:none;}
.pbpriv-brand em{font-style:normal;color:#22d3ee;}
.pbpriv-btn{height:30px;padding:0 11px;border-radius:4px;border:1px solid rgba(255,255,255,0.16);background:rgba(12,16,22,0.86);color:#e2e8f0;font-size:12px;font-weight:700;cursor:pointer;display:inline-flex;align-items:center;gap:6px;letter-spacing:0.02em;transition:background .12s,border-color .12s;}
.pbpriv-btn:hover{background:rgba(24,32,42,0.95);border-color:rgba(245,196,81,0.6);}
.pbpriv-btn.accent{border-color:rgba(245,196,81,0.55);color:#f5c451;}
.pbpriv-btn.neon-cta{border-color:rgba(34,229,245,0.8);background:rgba(34,229,245,0.2);color:#22E5F5;font-weight:800;box-shadow:0 0 12px rgba(34,229,245,0.26);}
.pbpriv-btn.neon-cta:hover{background:rgba(34,229,245,0.34);color:#fff;border-color:#22E5F5;}
.pbpriv-btn.emerald{border-color:rgba(74,222,128,0.55);background:rgba(21,128,61,0.88);color:#fff;}
.pbpriv-btn.emerald:hover{background:#16a34a;}
.pbpriv-btn.lite-on{border-color:#4ade80;background:rgba(21,128,61,0.9);color:#fff;}
.pbpriv-dot{width:7px;height:7px;border-radius:50%;background:#4ade80;box-shadow:0 0 6px #4ade80;display:none;}
.pbpriv-dot.on{display:inline-block;}
@media (max-width:960px),(max-height:560px),(pointer:coarse){
  .pbpriv-bar{top:4px;left:4px;padding:0;background:transparent;border-radius:6px;flex-direction:column;align-items:flex-start;gap:4px;}
  .pbpriv-brand{display:none;}
  .pbpriv-mobile-toggle{display:inline-flex;}
  .pbpriv-items{display:none;flex-direction:column;align-items:stretch;gap:4px;padding:6px;border-radius:6px;background:rgba(8,12,20,0.96);border:1px solid rgba(255,255,255,0.16);box-shadow:0 10px 28px rgba(0,0,0,0.65);min-width:152px;}
  .pbpriv-bar.menu-open .pbpriv-items{display:flex;}
  .pbpriv-items .pbpriv-btn{width:100%;justify-content:flex-start;height:34px;}
}

.pbpriv-backdrop{position:fixed;inset:0;z-index:65;background:rgba(4,7,11,0.74);backdrop-filter:blur(4px);display:none;align-items:center;justify-content:center;padding:20px;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;}
.pbpriv-backdrop.open{display:flex;}
.pbpriv-modal{width:min(920px,96vw);max-height:88vh;display:flex;flex-direction:column;background:#10151c;border:1px solid rgba(245,196,81,0.28);border-radius:8px;box-shadow:0 20px 60px rgba(0,0,0,0.7);color:#e2e8f0;overflow:hidden;}
.pbpriv-head{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:14px 18px;background:#0b0f14;border-bottom:1px solid rgba(255,255,255,0.08);}
.pbpriv-title{font-size:18px;font-weight:800;color:#f8fafc;display:flex;align-items:center;gap:10px;}
.pbpriv-badge{font-size:11px;font-weight:700;padding:3px 8px;border-radius:4px;background:rgba(148,163,184,0.18);color:#cbd5e1;}
.pbpriv-badge.silver{background:rgba(148,163,184,0.28);color:#f1f5f9;border:1px solid rgba(226,232,240,0.35);}
.pbpriv-badge.gold{background:rgba(245,196,81,0.2);color:#f5c451;border:1px solid rgba(245,196,81,0.5);}
.pbpriv-wallet{display:flex;align-items:center;gap:14px;font-size:14px;font-weight:700;}
.pbpriv-gold{color:#ffd260;}
.pbpriv-cash{color:#7ee8ff;}
.pbpriv-close{min-width:44px;min-height:44px;border-radius:6px;border:1px solid rgba(255,255,255,0.14);background:transparent;color:#cbd5e1;font-size:18px;cursor:pointer;}
.pbpriv-close:hover{background:rgba(255,255,255,0.08);color:#fff;}

.pbpriv-tabs{display:flex;gap:8px;padding:10px 18px;background:#0e1319;border-bottom:1px solid rgba(255,255,255,0.08);flex-wrap:wrap;}
.pbpriv-tab{min-height:44px;padding:0 14px;border-radius:6px;border:1px solid rgba(255,255,255,0.1);background:transparent;color:#94a3b8;font-size:13px;font-weight:700;cursor:pointer;}
.pbpriv-tab.active{background:rgba(245,196,81,0.14);border-color:#f5c451;color:#f5c451;}

.pbpriv-msg{margin:12px 18px 0;padding:10px 14px;border-radius:6px;font-size:14px;font-weight:600;display:none;}
.pbpriv-msg.ok{display:block;background:rgba(34,197,94,0.14);border:1px solid rgba(74,222,128,0.45);color:#86efac;}
.pbpriv-msg.err{display:block;background:rgba(239,68,68,0.14);border:1px solid rgba(248,113,113,0.45);color:#fca5a5;}

.pbpriv-body{padding:18px;overflow-y:auto;flex:1;}
.pbpriv-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:14px;}
.pbpriv-card{background:#161d26;border:1px solid rgba(255,255,255,0.09);border-radius:8px;padding:14px;display:flex;flex-direction:column;gap:10px;}
.pbpriv-preview{height:64px;border-radius:6px;background:radial-gradient(circle at 50% 50%,rgba(30,58,95,0.38),rgba(10,15,24,0.94));border:1px solid rgba(148,184,224,0.16);display:flex;align-items:center;justify-content:center;position:relative;overflow:hidden;}
.pbpriv-preview-inner{position:relative;width:184px;height:52px;}
.pbpriv-preview-inner .pbui-noicon{width:100%;height:100%;display:flex;align-items:center;justify-content:center;font-size:12px;color:#94a3b8;font-weight:700;}
.pbpriv-card h3{margin:0;font-size:16px;font-weight:800;color:#f8fafc;}
.pbpriv-sub{font-size:13px;color:#94a3b8;line-height:1.45;}
.pbpriv-row{display:flex;align-items:center;justify-content:space-between;gap:8px;font-size:14px;}
.pbpriv-price{font-size:15px;font-weight:800;color:#7ee8ff;text-align:right;}
.pbpriv-action{min-height:44px;width:100%;border-radius:6px;border:none;background:#f5c451;color:#0b0f14;font-size:14px;font-weight:800;cursor:pointer;padding:0 14px;}
.pbpriv-action:hover:not(:disabled){background:#ffd46b;}
.pbpriv-action:disabled{opacity:0.45;cursor:not-allowed;background:#334155;color:#94a3b8;}
.pbpriv-input-wrap{display:flex;flex-direction:column;gap:6px;margin-bottom:12px;}
.pbpriv-label{font-size:13px;font-weight:700;color:#cbd5e1;}
.pbpriv-input,.pbpriv-select,.pbpriv-textarea{padding:10px 12px;border-radius:6px;border:1px solid rgba(255,255,255,0.18);background:#0b0f14;color:#fff;font-size:14px;box-sizing:border-box;width:100%;}
.pbpriv-input,.pbpriv-select{height:44px;}
.pbpriv-textarea{min-height:84px;resize:vertical;font-family:inherit;}
.pbpriv-chips{display:flex;flex-wrap:wrap;gap:8px;margin-top:14px;}
.pbpriv-chip{min-height:36px;padding:0 12px;border-radius:6px;border:1px solid rgba(255,255,255,0.14);background:#161d26;color:#cbd5e1;font-size:13px;font-weight:700;cursor:pointer;}
.pbpriv-chip:hover,.pbpriv-chip.active{border-color:#f5c451;color:#f5c451;}
.pbpriv-table{width:100%;border-collapse:collapse;font-size:14px;margin-top:10px;}
.pbpriv-table th{text-align:left;padding:10px 8px;border-bottom:1px solid rgba(255,255,255,0.12);color:#94a3b8;font-size:12px;text-transform:uppercase;}
.pbpriv-table td{padding:9px 8px;border-bottom:1px solid rgba(255,255,255,0.06);color:#f1f5f9;}
.pbpriv-table tr:nth-child(even) td{background:rgba(255,255,255,0.02);}
.pbpriv-table th.num,.pbpriv-table td.num{text-align:right;font-variant-numeric:tabular-nums;}
.pbpriv-mgrid{display:grid;grid-template-columns:repeat(auto-fill,minmax(145px,1fr));gap:10px;margin:10px 0 14px;}
.pbpriv-mcard{border:2px solid rgba(255,255,255,0.14);border-radius:8px;overflow:hidden;background:#0d131f;cursor:pointer;padding:0;text-align:left;display:flex;flex-direction:column;}
.pbpriv-mcard.active{border-color:#f5c451;box-shadow:0 0 14px rgba(245,196,81,0.4);}
.pbpriv-mcard img{width:100%;height:78px;object-fit:cover;display:block;}
.pbpriv-mcard-info{padding:6px 8px;}
.pbpriv-mcard-name{font-size:13px;font-weight:800;color:#f8fafc;}
.pbpriv-mcard-mode{font-size:11px;color:#f5c451;font-weight:700;}
`;

export class PrivateHub {
  private bar: HTMLDivElement;
  private dot: HTMLSpanElement;
  private mobileDot: HTMLSpanElement;
  private liteBtn: HTMLButtonElement;
  private backdrop: HTMLDivElement;
  private closePacks?: () => void;
  private onDocPointerDown: (e: PointerEvent) => void;
  private badgeEl!: HTMLSpanElement;
  private goldEl!: HTMLSpanElement;
  private cashEl!: HTMLSpanElement;
  private msgEl!: HTMLDivElement;
  private bodyEl!: HTMLDivElement;
  private tabBtns = new Map<HubTab, HTMLButtonElement>();
  private tab: HubTab = "bonus";
  private status: PrivateStatus | null = null;
  private rankingSort: "exp" | "kills" | "hs" = "exp";
  private rankingRows: RankingPlayer[] = [];
  private reportsRows: CommunityReport[] = [];
  private loadError: string | null = null;
  private sessionTokenB64: string;
  private busy = false;
  private ticker: number | undefined;
  private onWallet: (gold: number, cash: number) => void;

  constructor(host: HTMLElement, onWallet: (gold: number, cash: number) => void, sessionToken?: Uint8Array) {
    this.onWallet = onWallet;
    this.sessionTokenB64 = sessionToken ? bytesToBase64(sessionToken) : "";
    if (!document.getElementById("pbpriv-css")) {
      const st = document.createElement("style");
      st.id = "pbpriv-css";
      st.textContent = CSS;
      document.head.appendChild(st);
    }

    this.bar = document.createElement("div");
    this.bar.className = "pbpriv-bar";

    const brand = document.createElement("span");
    brand.className = "pbpriv-brand";
    brand.innerHTML = "PB <em>NEON</em>";

    const mobileToggle = document.createElement("button");
    mobileToggle.type = "button";
    mobileToggle.className = "pbpriv-mobile-toggle";
    this.mobileDot = document.createElement("span");
    this.mobileDot.className = "pbpriv-dot";
    const mobileLabel = document.createElement("span");
    mobileLabel.innerHTML = "PB <em>NEON</em> ▾";
    mobileToggle.append(this.mobileDot, mobileLabel);
    mobileToggle.onclick = (e) => {
      e.stopPropagation();
      this.bar.classList.toggle("menu-open");
    };

    const itemsWrap = document.createElement("div");
    itemsWrap.className = "pbpriv-items";
    const closeMobileMenu = () => this.bar.classList.remove("menu-open");

    const bRank = document.createElement("button");
    bRank.type = "button";
    bRank.className = "pbpriv-btn";
    bRank.textContent = "🏆 Ranking";
    bRank.onclick = () => { closeMobileMenu(); this.open("ranking"); };

    const bVip = document.createElement("button");
    bVip.type = "button";
    bVip.className = "pbpriv-btn accent";
    this.dot = document.createElement("span");
    this.dot.className = "pbpriv-dot";
    bVip.append(this.dot, document.createTextNode("★ VIP & Hadiah"));
    bVip.onclick = () => { closeMobileMenu(); this.open("bonus"); };

    const bRep = document.createElement("button");
    bRep.type = "button";
    bRep.className = "pbpriv-btn";
    bRep.textContent = "🚨 Laporan";
    bRep.onclick = () => { closeMobileMenu(); this.open("reports"); };

    this.liteBtn = document.createElement("button");
    this.liteBtn.type = "button";
    this.updateLiteButton();
    this.liteBtn.onclick = () => {
      cycleGraphicsPreset();
      this.updateLiteButton();
      closeMobileMenu();
    };

    const bAssets = document.createElement("button");
    bAssets.type = "button";
    bAssets.className = "pbpriv-btn";
    bAssets.textContent = "Download Semua";
    bAssets.onclick = () => {
      closeMobileMenu();
      this.closePacks?.();
      this.closePacks = openAssetDownload(host);
    };

    const bNeon = document.createElement("button");
    bNeon.type = "button";
    bNeon.className = "pbpriv-btn neon-cta";
    bNeon.textContent = "✦ UI Baru";
    bNeon.title = "Beralih ke Tampilan Baru PB Neon";
    bNeon.onclick = () => {
      closeMobileMenu();
      switchLobbyUi("neon");
    };
    const topRow = document.createElement("div");
    topRow.className = "pbpriv-top-row";
    topRow.append(brand, mobileToggle, bNeon);
    itemsWrap.append(bRank, bVip, bRep, this.liteBtn, bAssets);
    this.bar.append(topRow, itemsWrap);
    this.onDocPointerDown = (e: PointerEvent) => {
      if (!this.bar.contains(e.target as Node)) closeMobileMenu();
    };
    document.addEventListener("pointerdown", this.onDocPointerDown);

    this.backdrop = document.createElement("div");
    this.backdrop.className = "pbpriv-backdrop";
    this.backdrop.onclick = (e) => { if (e.target === this.backdrop) this.close(); };

    const modal = document.createElement("div");
    modal.className = "pbpriv-modal";

    const head = document.createElement("div");
    head.className = "pbpriv-head";
    const title = document.createElement("div");
    title.className = "pbpriv-title";
    title.textContent = "PB Neon Hub";
    const verBadge = document.createElement("span");
    verBadge.className = "pbpriv-badge gold";
    verBadge.textContent = APP_VERSION_LABEL;
    this.badgeEl = document.createElement("span");
    this.badgeEl.className = "pbpriv-badge";
    this.badgeEl.textContent = "Regular";
    title.append(verBadge, this.badgeEl);

    const rightHead = document.createElement("div");
    rightHead.style.cssText = "display:flex;align-items:center;gap:14px;";
    const wallet = document.createElement("div");
    wallet.className = "pbpriv-wallet";
    this.goldEl = document.createElement("span");
    this.goldEl.className = "pbpriv-gold";
    this.cashEl = document.createElement("span");
    this.cashEl.className = "pbpriv-cash";
    wallet.append(this.goldEl, this.cashEl);

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "pbpriv-close";
    closeBtn.textContent = "✕";
    closeBtn.onclick = () => this.close();
    if (LOBBY_UI_AT_LOAD === "cross") {
      const hubNeonBtn = document.createElement("button");
      hubNeonBtn.type = "button";
      hubNeonBtn.className = "pbpriv-btn neon-cta";
      hubNeonBtn.textContent = "✦ UI Baru";
      hubNeonBtn.title = "Beralih ke Tampilan Baru PB Neon";
      hubNeonBtn.onclick = () => switchLobbyUi("neon");
      rightHead.append(wallet, hubNeonBtn, closeBtn);
    } else {
      rightHead.append(wallet, closeBtn);
    }
    head.append(title, rightHead);

    const tabs = document.createElement("div");
    tabs.className = "pbpriv-tabs";
    const tabDefs: [HubTab, string][] = [
      ["bonus", "Free Coin & Bonus"],
      ["vipshop", "VIP Shop"],
      ["titles", "Title & Medal"],
      ["vip", "Status VIP"],
      ["redeem", "Redeem Kode"],
      ["ranking", "Ranking"],
      ["reports", "Laporan"],
      ["changelog", `Update ${APP_VERSION_LABEL}`],
    ];
    for (const [id, label] of tabDefs) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "pbpriv-tab";
      btn.textContent = label;
      btn.onclick = () => {
        this.tab = id;
        this.clearMsg();
        this.render();
        if (id === "ranking") void this.refreshRanking();
        else if (id === "reports") void this.refreshReports();
      };
      this.tabBtns.set(id, btn);
      tabs.appendChild(btn);
    }

    this.msgEl = document.createElement("div");
    this.msgEl.className = "pbpriv-msg";
    this.bodyEl = document.createElement("div");
    this.bodyEl.className = "pbpriv-body";

    modal.append(head, tabs, this.msgEl, this.bodyEl);
    this.backdrop.appendChild(modal);
    host.append(this.bar, this.backdrop);

    void this.refreshStatus();
    this.ticker = window.setInterval(() => {
      if (this.backdrop.classList.contains("open") && this.tab === "bonus") this.render();
      this.updateReadyDot();
    }, 1000);
  }

  private updateLiteButton(): void {
    const preset = getGraphicsPreset();
    this.liteBtn.className = `pbpriv-btn ${preset === "lite" ? "lite-on" : ""}`;
    if (preset === "lite") {
      this.liteBtn.textContent = "⚡ Grafik: Lite";
      this.liteBtn.title = "Preset Lite aktif (FPS maksimal). Klik untuk beralih ke Standar / HD.";
    } else if (preset === "hd") {
      this.liteBtn.textContent = "✦ Grafik: HD";
      this.liteBtn.title = "Preset HD aktif (grafik maksimal). Klik untuk kembali ke Lite.";
    } else {
      this.liteBtn.textContent = "◆ Grafik: Standar";
      this.liteBtn.title = "Preset Standar aktif (seimbang). Klik untuk beralih ke HD.";
    }
  }

  private token(): string {
    return this.sessionTokenB64 || loadSession()?.token || "";
  }

  private async api<T>(path: string, method: "GET" | "POST" = "GET", body?: unknown): Promise<T> {
    const tok = this.token();
    const res = await fetch(privateApiUrl(path), {
      method,
      headers: {
        ...(body ? { "Content-Type": "application/json" } : {}),
        ...(tok ? { Authorization: `Bearer ${tok}` } : {}),
      },
      ...(body ? { body: JSON.stringify(body) } : {}),
    });
    const data = (await res.json().catch(() => ({}))) as T & { error?: string };
    if (!res.ok) throw new Error(data.error ?? `Gagal (${res.status})`);
    return data;
  }

  private async refreshStatus(): Promise<void> {
    this.loadError = null;
    if (!this.token()) {
      this.loadError = "Sesi login tidak ditemukan. Silakan muat ulang dan login kembali.";
      if (this.backdrop.classList.contains("open")) this.render();
      return;
    }
    try {
      this.status = await this.api<PrivateStatus>("/api/private/status");
      this.loadError = null;
      this.updateReadyDot();
      if (this.backdrop.classList.contains("open")) this.render();
    } catch (e) {
      this.loadError = e instanceof Error ? e.message : "Gagal memuat data Private Server.";
      if (this.backdrop.classList.contains("open")) this.render();
    }
  }

  private async refreshRanking(): Promise<void> {
    try {
      const res = await this.api<{ players?: RankingPlayer[] }>(`/api/ranking?sort=${this.rankingSort}&limit=50`);
      this.rankingRows = res.players ?? [];
      if (this.backdrop.classList.contains("open") && this.tab === "ranking") this.render();
    } catch (e) {
      this.showMsg("err", e instanceof Error ? e.message : "Gagal memuat ranking.");
    }
  }

  private async refreshReports(): Promise<void> {
    try {
      const res = await this.api<{ reports?: CommunityReport[] }>("/api/reports");
      this.reportsRows = res.reports ?? [];
      if (this.backdrop.classList.contains("open") && this.tab === "reports") this.render();
    } catch (e) {
      this.showMsg("err", e instanceof Error ? e.message : "Gagal memuat laporan.");
    }
  }

  private updateReadyDot(): void {
    const s = this.status;
    const ready = !!s && (s.freeCoin.nextClaimAt <= Date.now() || !s.dailyBonus.claimedToday);
    this.dot.classList.toggle("on", ready);
    this.mobileDot.classList.toggle("on", ready);
  }

  setBarVisible(on: boolean): void {
    this.bar.style.display = on ? "" : "none";
  }

  open(tab: HubTab): void {
    this.bar.classList.remove("menu-open");
    this.tab = tab;
    this.clearMsg();
    this.backdrop.classList.add("open");
    this.render();
    void loadCrossIcons().then(() => { if (this.backdrop.classList.contains("open")) this.render(); });
    void this.refreshStatus();
    if (tab === "ranking") void this.refreshRanking();
    else if (tab === "reports") void this.refreshReports();
  }

  close(): void {
    this.backdrop.classList.remove("open");
  }

  setVisible(on: boolean): void {
    this.bar.style.display = on ? "flex" : "none";
    if (!on) {
      this.bar.classList.remove("menu-open");
      this.closePacks?.();
      this.close();
    }
  }

  dispose(): void {
    this.closePacks?.();
    clearInterval(this.ticker);
    document.removeEventListener("pointerdown", this.onDocPointerDown);
    this.bar.remove();
    this.backdrop.remove();
  }

  private clearMsg(): void {
    this.msgEl.className = "pbpriv-msg";
    this.msgEl.textContent = "";
  }

  private showMsg(kind: "ok" | "err", text: string): void {
    this.msgEl.className = `pbpriv-msg ${kind}`;
    this.msgEl.textContent = text;
  }

  private async runAction(fn: () => Promise<{ message?: string; gold?: number; cash?: number }>): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.render();
    try {
      const r = await fn();
      if (typeof r.gold === "number" && typeof r.cash === "number") this.onWallet(r.gold, r.cash);
      await this.refreshStatus();
      if (r.message) this.showMsg("ok", r.message);
    } catch (e) {
      this.showMsg("err", e instanceof Error ? e.message : String(e));
    } finally {
      this.busy = false;
      this.render();
    }
  }

  private render(): void {
    for (const [id, btn] of this.tabBtns) btn.classList.toggle("active", id === this.tab);
    const s = this.status;
    this.goldEl.textContent = s ? `Gold: ${fmtId(s.gold)}` : "Gold: -";
    this.cashEl.textContent = s ? `Cash: ${fmtId(s.cash)}` : "Cash: -";
    this.badgeEl.className = !s ? "pbpriv-badge" : s.vipTier >= 2 ? "pbpriv-badge gold" : s.vipTier === 1 ? "pbpriv-badge silver" : "pbpriv-badge";
    this.badgeEl.textContent = !s ? (this.loadError ? "Gagal" : "Memuat...") : s.vipTier >= 2 ? "VIP Gold" : s.vipTier === 1 ? "VIP Silver" : "Regular";

    this.bodyEl.innerHTML = "";
    if (this.tab === "ranking") { this.renderRanking(); return; }
    if (this.tab === "reports") { this.renderReports(); return; }
    if (this.tab === "changelog") { this.renderChangelog(); return; }

    if (!s) {
      if (this.loadError) {
        const err = document.createElement("div");
        err.className = "pbpriv-sub";
        err.style.marginBottom = "12px";
        err.style.color = "#fca5a5";
        err.textContent = this.loadError;
        const retry = document.createElement("button");
        retry.type = "button";
        retry.className = "pbpriv-action";
        retry.style.width = "auto";
        retry.textContent = "Coba Lagi";
        retry.onclick = () => { this.loadError = null; this.render(); void this.refreshStatus(); };
        this.bodyEl.append(err, retry);
      } else {
        this.bodyEl.innerHTML = '<div class="pbpriv-sub">Memuat data akun Private Server...</div>';
      }
      return;
    }

    if (this.tab === "bonus") this.renderBonus(s);
    else if (this.tab === "vipshop") this.renderVipShop(s);
    else if (this.tab === "titles") this.renderTitlesTab(s);
    else if (this.tab === "vip") this.renderVip(s);
    else this.renderRedeem(s);
  }

  private renderBonus(s: PrivateStatus): void {
    const grid = document.createElement("div");
    grid.className = "pbpriv-grid";

    const leftSec = Math.max(0, Math.ceil((s.freeCoin.nextClaimAt - Date.now()) / 1000));
    const hours = Math.floor(leftSec / 3600), min = Math.floor((leftSec % 3600) / 60), sec = leftSec % 60;
    const interval = s.freeCoin.cooldownSec >= 3600
      ? `${Math.round(s.freeCoin.cooldownSec / 3600)} jam`
      : `${Math.round(s.freeCoin.cooldownSec / 60)} menit`;
    const c1 = document.createElement("div");
    c1.className = "pbpriv-card";
    c1.innerHTML = `<h3>Free Coin</h3>
      <div class="pbpriv-sub">Klaim <strong class="pbpriv-gold">+${fmtId(s.freeCoin.gold)} Gold</strong>${s.freeCoin.cash > 0 ? ` dan <strong class="pbpriv-cash">+${fmtId(s.freeCoin.cash)} Cash</strong>` : ""} setiap ${interval}.</div>`;
    const b1 = document.createElement("button");
    b1.type = "button";
    b1.className = "pbpriv-action";
    b1.disabled = this.busy || leftSec > 0;
    b1.textContent = hours > 0 ? `Tunggu ${hours}j ${min}m` : leftSec > 0 ? `Tunggu ${min}:${String(sec).padStart(2, "0")}` : "Klaim Free Coin";
    b1.onclick = () => void this.runAction(() => this.api("/api/private/free-coin", "POST"));
    c1.appendChild(b1);

    const c2 = document.createElement("div");
    c2.className = "pbpriv-card";
    c2.innerHTML = `<h3>Bonus Login Harian</h3>
      <div class="pbpriv-sub"><strong class="pbpriv-gold">+${fmtId(s.dailyBonus.gold)} Gold</strong> dan <strong class="pbpriv-cash">+${fmtId(s.dailyBonus.cash)} Cash</strong> per hari. VIP Silver dan Gold mendapat Gold 2×.</div>`;
    const b2 = document.createElement("button");
    b2.type = "button";
    b2.className = "pbpriv-action";
    b2.disabled = this.busy || s.dailyBonus.claimedToday;
    b2.textContent = s.dailyBonus.claimedToday ? "Sudah Diklaim Hari Ini" : "Klaim Bonus Harian";
    b2.onclick = () => void this.runAction(() => this.api("/api/private/daily-bonus", "POST"));
    c2.appendChild(b2);

    grid.append(c1, c2);
    this.bodyEl.appendChild(grid);
  }

  private renderVipShop(s: PrivateStatus): void {
    const grid = document.createElement("div");
    grid.className = "pbpriv-grid";
    for (const it of s.catalog) {
      const card = document.createElement("div");
      card.className = "pbpriv-card";
      const tierTag = it.minVip >= 2 ? "VIP Gold" : it.minVip === 1 ? "VIP Silver+" : "Semua Pemain";
      const locked = s.vipTier < it.minVip;
      const canPay = s.cash >= it.cash;
      card.innerHTML = `
        <div class="pbpriv-preview"><div class="pbpriv-preview-inner"></div></div>
        <div class="pbpriv-row">
          <span class="pbpriv-badge ${it.minVip === 1 ? "silver" : it.minVip === 2 ? "gold" : ""}">${tierTag}</span>
          <span class="pbpriv-sub">${it.days} Hari</span>
        </div>
        <h3>${escHtml(it.name)}</h3>
        <div class="pbpriv-sub">${escHtml(it.category)}<br>${escHtml(it.note)}</div>
        <div class="pbpriv-row">
          <span class="pbpriv-sub">Harga</span>
          <span class="pbpriv-price">${fmtId(it.cash)} Cash</span>
        </div>`;
      const ico = card.querySelector<HTMLElement>(".pbpriv-preview-inner");
      if (ico) paintIcon(ico, it.itemId, 184, 52);
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "pbpriv-action";
      btn.disabled = this.busy || locked || !canPay;
      btn.textContent = locked ? `Butuh ${tierTag}` : !canPay ? "Cash Kurang" : "Beli Sekarang";
      btn.onclick = () => void this.runAction(() => this.api("/api/private/vip-buy", "POST", { itemId: it.itemId }));
      card.appendChild(btn);
      grid.appendChild(card);
    }
    this.bodyEl.appendChild(grid);
  }

  private renderTitlesTab(s: PrivateStatus): void {
    const m = s.medals ?? { ribbon: 0, ensign: 0, medal: 0, master: 0, titleSlots: 1, unlockedTitles: 0 };
    const summary = document.createElement("div");
    summary.className = "pbpriv-card";
    summary.style.marginBottom = "14px";
    summary.innerHTML = `
      <div class="pbpriv-row">
        <h3>Status Title &amp; Medal Akun</h3>
        <span class="pbpriv-badge gold">Slot ${m.titleSlots}/3 · Title ${m.unlockedTitles}/44</span>
      </div>
      <div class="pbpriv-row" style="flex-wrap:wrap;gap:12px;">
        <span class="pbpriv-sub">Bros (Ribbon): <strong class="pbpriv-gold">${fmtId(m.ribbon)}</strong></span>
        <span class="pbpriv-sub">Insignia: <strong class="pbpriv-gold">${fmtId(m.ensign)}</strong></span>
        <span class="pbpriv-sub">Medal: <strong class="pbpriv-gold">${fmtId(m.medal)}</strong></span>
        <span class="pbpriv-sub">Blue Order (Master): <strong class="pbpriv-cash">${fmtId(m.master)}</strong></span>
      </div>`;
    this.bodyEl.appendChild(summary);

    const grid = document.createElement("div");
    grid.className = "pbpriv-grid";
    for (const pk of s.medalCatalog ?? []) {
      const card = document.createElement("div");
      card.className = "pbpriv-card";
      const allDone = pk.unlockAllTitles && m.unlockedTitles >= 44 && m.titleSlots >= 3;
      const canPay = s.cash >= pk.cash;
      card.innerHTML = `
        <div class="pbpriv-row">
          <span class="pbpriv-badge ${pk.unlockAllTitles ? "gold" : ""}">${escHtml(pk.category)}</span>
        </div>
        <h3>${escHtml(pk.name)}</h3>
        <div class="pbpriv-sub">${escHtml(pk.note)}</div>
        <div class="pbpriv-row">
          <span class="pbpriv-sub">Harga</span>
          <span class="pbpriv-price">${fmtId(pk.cash)} Cash</span>
        </div>`;
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "pbpriv-action";
      btn.disabled = this.busy || allDone || !canPay;
      btn.textContent = allDone ? "Sudah Terbuka Semua" : !canPay ? "Cash Kurang" : "Beli Pakai Cash";
      btn.onclick = () => void this.runAction(() => this.api("/api/private/buy-medals", "POST", { packId: pk.id }));
      card.appendChild(btn);
      grid.appendChild(card);
    }
    this.bodyEl.appendChild(grid);
  }

  private renderVip(s: PrivateStatus): void {
    const grid = document.createElement("div");
    grid.className = "pbpriv-grid";
    const tiers: { tier: 1 | 2; title: string; exp: number; gold: number }[] = [
      { tier: 1, title: "VIP Silver", exp: 25, gold: 200 },
      { tier: 2, title: "VIP Gold", exp: 50, gold: 500 },
    ];
    for (const t of tiers) {
      const price = s.vipPrices[String(t.tier)] ?? 0;
      const owned = s.vipTier >= t.tier;
      const card = document.createElement("div");
      card.className = "pbpriv-card";
      card.innerHTML = `
        <h3>${t.title}</h3>
        <div class="pbpriv-sub">• Bonus +${fmtId(t.exp)}% EXP &amp; +${fmtId(t.gold)} Gold per match<br>• Bonus Login Harian 2× lipat<br>• Akses penuh senjata eksklusif VIP Shop</div>
        <div class="pbpriv-row"><span class="pbpriv-sub">Biaya Upgrade</span><span class="pbpriv-price">${fmtId(price)} Cash</span></div>`;
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "pbpriv-action";
      btn.disabled = this.busy || owned || s.cash < price;
      btn.textContent = owned ? "Sudah Aktif" : s.cash < price ? "Cash Kurang" : `Aktifkan ${t.title}`;
      btn.onclick = () => void this.runAction(() => this.api("/api/private/vip-upgrade", "POST", { tier: t.tier }));
      card.appendChild(btn);
      grid.appendChild(card);
    }
    this.bodyEl.appendChild(grid);
  }

  private renderRedeem(s: PrivateStatus): void {
    const wrap = document.createElement("div");
    wrap.className = "pbpriv-card";
    const field = document.createElement("div");
    field.className = "pbpriv-input-wrap";
    const lbl = document.createElement("label");
    lbl.className = "pbpriv-label";
    lbl.textContent = "Masukkan Kode Redeem";
    const inp = document.createElement("input");
    inp.className = "pbpriv-input";
    inp.style.textTransform = "uppercase";
    inp.placeholder = "Contoh: PBNEON2026";
    field.append(lbl, inp);

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "pbpriv-action";
    btn.disabled = this.busy;
    btn.textContent = "Tukarkan Kode";
    btn.onclick = () => void this.runAction(() => this.api("/api/private/redeem", "POST", { code: inp.value }));

    const chipsTitle = document.createElement("div");
    chipsTitle.className = "pbpriv-sub";
    chipsTitle.style.marginTop = "14px";
    chipsTitle.textContent = "Kode Aktif Server (klik untuk isi otomatis):";

    const chips = document.createElement("div");
    chips.className = "pbpriv-chips";
    for (const c of s.availableCodes) {
      const ch = document.createElement("button");
      ch.type = "button";
      ch.className = "pbpriv-chip";
      ch.disabled = c.claimed;
      ch.textContent = c.claimed ? `${c.code} (Sudah dipakai)` : `${c.code} · ${c.label}`;
      ch.onclick = () => { inp.value = c.code; };
      chips.appendChild(ch);
    }

    wrap.append(field, btn, chipsTitle, chips);
    this.bodyEl.appendChild(wrap);
  }

  private renderRanking(): void {
    const chips = document.createElement("div");
    chips.className = "pbpriv-chips";
    chips.style.marginTop = "0";
    for (const [k, label] of [["exp", "EXP Tertinggi"], ["kills", "Kill Terbanyak"], ["hs", "Headshot %"]] as const) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `pbpriv-chip ${this.rankingSort === k ? "active" : ""}`;
      b.textContent = label;
      b.onclick = () => { this.rankingSort = k; void this.refreshRanking(); };
      chips.appendChild(b);
    }
    this.bodyEl.appendChild(chips);

    if (!this.rankingRows.length) {
      const msg = document.createElement("div");
      msg.className = "pbpriv-sub";
      msg.style.marginTop = "12px";
      msg.textContent = "Memuat papan peringkat pemain...";
      this.bodyEl.appendChild(msg);
      return;
    }

    const tbl = document.createElement("table");
    tbl.className = "pbpriv-table";
    tbl.innerHTML = `<thead><tr><th>#</th><th>Pemain</th><th class="num">EXP</th><th class="num">Kill</th><th class="num">Mati</th><th class="num">K/D</th><th class="num">HS%</th></tr></thead>`;
    const tb = document.createElement("tbody");
    for (const r of this.rankingRows) {
      const tr = document.createElement("tr");
      const medal = r.position === 1 ? "🥇" : r.position === 2 ? "🥈" : r.position === 3 ? "🥉" : String(r.position);
      tr.innerHTML = `<td>${medal}</td><td><strong>${escHtml(r.nickname)}</strong></td><td class="num">${fmtId(r.exp)}</td><td class="num">${fmtId(r.kills)}</td><td class="num">${fmtId(r.deaths)}</td><td class="num">${r.kdRatio}%</td><td class="num">${r.hsRate}%</td>`;
      tb.appendChild(tr);
    }
    tbl.appendChild(tb);
    this.bodyEl.appendChild(tbl);
  }

  private renderReports(): void {
    const form = document.createElement("div");
    form.className = "pbpriv-card";
    form.style.marginBottom = "14px";
    form.innerHTML = `<h3>Kirim Laporan Baru</h3>`;

    const fCat = document.createElement("div");
    fCat.className = "pbpriv-input-wrap";
    fCat.innerHTML = `<label class="pbpriv-label" for="pbrep-cat">Kategori Laporan</label>`;
    const sel = document.createElement("select");
    sel.id = "pbrep-cat";
    sel.className = "pbpriv-select";
    sel.innerHTML = `<option value="bug">Bug / Glitch</option><option value="cheat">Pemain Curang / Cheat</option><option value="suggestion">Saran &amp; Masukan</option>`;
    fCat.appendChild(sel);

    const fTarget = document.createElement("div");
    fTarget.className = "pbpriv-input-wrap";
    fTarget.innerHTML = `<label class="pbpriv-label" for="pbrep-target">Nickname Terlapor (Opsional)</label>`;
    const targetInp = document.createElement("input");
    targetInp.id = "pbrep-target";
    targetInp.className = "pbpriv-input";
    targetInp.placeholder = "Kosongkan jika laporan bug umum";
    fTarget.appendChild(targetInp);

    const fMap = document.createElement("div");
    fMap.className = "pbpriv-input-wrap";
    fMap.innerHTML = `<label class="pbpriv-label" for="pbrep-map">Nama Map / Lokasi (Opsional)</label>`;
    const mapInp = document.createElement("input");
    mapInp.id = "pbrep-map";
    mapInp.className = "pbpriv-input";
    mapInp.placeholder = "Contoh: M. Station / Lobby / Shop";
    fMap.appendChild(mapInp);

    const fDesc = document.createElement("div");
    fDesc.className = "pbpriv-input-wrap";
    fDesc.innerHTML = `<label class="pbpriv-label" for="pbrep-desc">Detail Laporan (Min. 5 karakter)</label>`;
    const descInp = document.createElement("textarea");
    descInp.id = "pbrep-desc";
    descInp.className = "pbpriv-textarea";
    descInp.maxLength = 500;
    descInp.placeholder = "Jelaskan masalah atau saran kamu dengan singkat dan jelas...";
    fDesc.appendChild(descInp);

    for (const el of [targetInp, mapInp, descInp]) {
      el.addEventListener("keydown", (e) => e.stopPropagation());
    }

    const submitBtn = document.createElement("button");
    submitBtn.type = "button";
    submitBtn.className = "pbpriv-action";
    submitBtn.disabled = this.busy;
    submitBtn.textContent = "Kirim Laporan";
    submitBtn.onclick = () => {
      void this.runAction(async () => {
        const res = await this.api<{ message?: string }>("/api/reports", "POST", {
          category: sel.value,
          targetNick: targetInp.value,
          mapName: mapInp.value,
          description: descInp.value,
        });
        targetInp.value = "";
        mapInp.value = "";
        descInp.value = "";
        await this.refreshReports();
        return res;
      });
    };

    form.append(fCat, fTarget, fMap, fDesc, submitBtn);
    this.bodyEl.appendChild(form);

    const listTitle = document.createElement("div");
    listTitle.className = "pbpriv-label";
    listTitle.style.marginBottom = "8px";
    listTitle.textContent = `Daftar Laporan Terbaru (${this.reportsRows.length})`;
    this.bodyEl.appendChild(listTitle);

    const grid = document.createElement("div");
    grid.className = "pbpriv-grid";
    for (const r of this.reportsRows) {
      const card = document.createElement("div");
      card.className = "pbpriv-card";
      const meta = [r.targetNick ? `Target: ${r.targetNick}` : "", r.mapName ? `Map: ${r.mapName}` : ""].filter(Boolean).join(" · ");
      card.innerHTML = `
        <div class="pbpriv-row">
          <span class="pbpriv-badge gold">${escHtml(r.category.toUpperCase())}</span>
          <span class="pbpriv-sub">${escHtml(r.createdAt)}</span>
        </div>
        <div style="font-size:13px;font-weight:700;color:#cbd5e1;">Dari: ${escHtml(r.reporterNick)}${meta ? ` (${escHtml(meta)})` : ""}</div>
        <div style="font-size:14px;color:#f8fafc;line-height:1.45;">${escHtml(r.description)}</div>`;
      grid.appendChild(card);
    }
    this.bodyEl.appendChild(grid);
  }

  private renderChangelog(): void {
    const wrap = document.createElement("div");
    wrap.innerHTML = renderChangelogHtml();
    this.bodyEl.appendChild(wrap);
  }
}
