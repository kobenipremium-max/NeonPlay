import { registerAccount, loginAccount, saveSession, tokenToBytes, AccountApiError, rememberedUsername, rememberUsername } from "../net/accountApi.js";
import { cycleGraphicsPreset, getGraphicsPreset, getSettings, isLiteMode, saveSettings } from "../gameplay/settings.ts";
import { APP_VERSION_LABEL, CHANGELOG_ENTRIES, renderChangelogHtml } from "./changelog.ts";
import { allowLeave } from "./fullscreen.ts";

export interface AccountSession {
  token: Uint8Array;
  username: string;
}

export interface AccountScreenOptions {}

interface LiveMatchDTO {
  roomId: number;
  roomKey: string;
  name: string;
  mapId: number;
  mapName: string;
  mode: string;
  players: number;
  maxPlayers: number;
  redScore: number;
  blueScore: number;
  state: string;
  isBot: boolean;
  hasPassword: boolean;
}

interface RankingPlayerDTO {
  position: number;
  nickname: string;
  rank: number;
  exp: number;
  kills: number;
  deaths: number;
  headshots: number;
  kdRatio: number;
  hsRate: number;
  vipTier: number;
}

interface ReportDTO {
  id: number;
  reporterNick: string;
  category: string;
  targetNick: string;
  mapName: string;
  description: string;
  status: string;
  createdAt: string;
}

const API_URL = (import.meta as { env?: Record<string, string | undefined> }).env?.VITE_API_URL;
const ACCOUNT_API_PORT = 8090;
function apiUrl(path: string): string {
  if (API_URL) return `${API_URL.replace(/\/+$/, "")}${path}`;
  if (typeof location === "undefined") return `http://127.0.0.1:${ACCOUNT_API_PORT}${path}`;
  if (location.protocol === "https:") return path;
  return `http://${location.hostname}:${ACCOUNT_API_PORT}${path}`;
}

const LOGIN_ART = "/assets/ui/cross/brand/login-bg.jpg";
const BRAND_LOGO_URL = "/assets/ui/cross/brand/logo.png?v=20261201b";
const WA_GROUP_URL = "https://chat.whatsapp.com/FFWsAPigckI04wOUWLVDLv?s=cl&p=a&iam=2";
const WA_SVG = `<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true"><path d="M12.04 2C6.58 2 2.13 6.45 2.13 11.91c0 1.75.46 3.45 1.32 4.95L2 22l5.25-1.38c1.45.79 3.08 1.21 4.79 1.21 5.46 0 9.91-4.45 9.91-9.91C21.95 6.45 17.5 2 12.04 2zm5.82 14.01c-.25.7-1.44 1.34-2 1.42-.51.08-1.15.11-1.86-.12-.43-.14-.98-.32-1.69-.63-2.98-1.29-4.92-4.29-5.07-4.49-.15-.2-1.21-1.61-1.21-3.07 0-1.46.77-2.18 1.04-2.48.27-.3.59-.37.79-.37.2 0 .4 0 .57.01.18.01.43-.07.67.51.25.6.85 2.08.92 2.23.08.15.13.32.02.52-.1.2-.15.32-.3.5-.15.17-.31.39-.45.52-.15.15-.3.31-.13.61.17.3.77 1.27 1.65 2.05 1.14 1.01 2.09 1.33 2.39 1.48.3.15.48.13.65-.08.18-.2.75-.87.95-1.17.2-.3.4-.25.67-.15.27.1 1.74.82 2.04.97.3.15.5.22.57.35.08.13.08.73-.17 1.43z"/></svg>`;
const STYLE_ID = "pb-neon-portal-style";

const PORTAL_MAPS: { id: string; name: string; slug: string; mode: string }[] = [
  { id: "nstation", name: "M. Station", slug: "nstation", mode: "Deathmatch" },
  { id: "burninghall", name: "Burning Hall", slug: "burninghall", mode: "Deathmatch" },
  { id: "luxville", name: "Luxville", slug: "luxville", mode: "Bomb Mission" },
  { id: "downtown", name: "Downtown", slug: "downtown", mode: "Bomb Mission" },
  { id: "construction", name: "Red Rock", slug: "redrock", mode: "Deathmatch" },
  { id: "crackdown", name: "Crackdown", slug: "crackdown", mode: "Deathmatch" },
  { id: "new_library", name: "Library", slug: "new_library", mode: "Deathmatch" },
  { id: "blowcity", name: "Blow City", slug: "blowcity", mode: "Bomb Mission" },
  { id: "sandstorm", name: "Sandstorm", slug: "sandstorm", mode: "Bomb Mission" },
  { id: "stormtube", name: "Storm Tube", slug: "stormtube", mode: "Bomb Mission" },
  { id: "nport", name: "Port Akaba", slug: "nport", mode: "Deathmatch" },
  { id: "supplybase", name: "Supply Base", slug: "supplybase", mode: "Bomb Mission" },
];

function escHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" }[c] ?? c));
}

const fmtInt = (n: number): string => Math.trunc(n).toLocaleString("id-ID");

function ensureStyles(): void {
  if (document.getElementById(STYLE_ID)) return;
  const st = document.createElement("style");
  st.id = STYLE_ID;
  st.textContent = `
    .pbn-portal{position:fixed;inset:0;z-index:10000;background:#070C10 url(${LOGIN_ART}) center/cover no-repeat;color:#F1F5F9;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;overflow:hidden;user-select:none;display:flex;flex-direction:column;}
    .pbn-portal *,.pbn-portal *::before,.pbn-portal *::after{box-sizing:border-box;}
    .pbn-stage{position:absolute;inset:0;z-index:1;pointer-events:auto;}
    .pbn-vignette{position:absolute;inset:0;z-index:2;pointer-events:none;background:linear-gradient(180deg,rgba(7,12,16,0.88) 0%,rgba(7,12,16,0.18) 20%,rgba(7,12,16,0.3) 78%,rgba(7,12,16,0.94) 100%),linear-gradient(90deg,rgba(7,12,16,0.55) 0%,rgba(7,12,16,0.22) 50%,rgba(7,12,16,0.82) 100%);}

    .pbn-top{position:relative;z-index:10;height:58px;min-height:58px;padding:0 20px;background:rgba(7,12,16,0.86);backdrop-filter:blur(12px);border-bottom:1px solid rgba(148,179,200,0.18);display:flex;align-items:center;justify-content:space-between;gap:14px;}
    .pbn-top-left{display:flex;align-items:center;gap:20px;min-width:0;}
    .pbn-brand{display:inline-flex;align-items:center;font-size:22px;font-weight:900;font-style:italic;letter-spacing:0.04em;color:#fff;white-space:nowrap;}
    .pbn-brand img{height:36px;width:auto;object-fit:contain;filter:drop-shadow(0 2px 8px rgba(0,0,0,0.65));}
    .pbn-brand em{font-style:italic;color:#FF6B00;}
    .pbn-nav{display:flex;align-items:center;gap:6px;overflow-x:auto;scrollbar-width:none;}
    .pbn-nav::-webkit-scrollbar{display:none;}
    .pbn-nav-btn{position:relative;height:58px;padding:0 12px;border:none;background:transparent;color:#94A3B8;font-size:14px;font-weight:700;cursor:pointer;white-space:nowrap;}
    .pbn-nav-btn:hover{color:#F1F5F9;}
    .pbn-nav-btn.active{color:#22E5F5;}
    .pbn-nav-btn.active::after{content:"";position:absolute;left:8px;right:8px;bottom:0;height:3px;border-radius:3px 3px 0 0;background:#22E5F5;}

    .pbn-top-right{display:flex;align-items:center;gap:8px;flex-shrink:0;}
    .pbn-status-pill{display:inline-flex;align-items:center;gap:7px;padding:6px 12px;border-radius:6px;background:rgba(17,28,36,0.9);border:1px solid rgba(148,179,200,0.2);font-size:13px;font-weight:700;color:#E2E8F0;}
    .pbn-dot{width:8px;height:8px;border-radius:50%;background:#22C55E;box-shadow:0 0 8px #22C55E;display:inline-block;}
    .pbn-top-btn{min-height:38px;padding:0 12px;border-radius:6px;border:1px solid rgba(148,179,200,0.22);background:#111C24;color:#E2E8F0;font-size:13px;font-weight:700;cursor:pointer;text-decoration:none;display:inline-flex;align-items:center;gap:6px;white-space:nowrap;}
    .pbn-top-btn:hover{border-color:#22E5F5;color:#fff;}
    .pbn-top-btn.lite-on{border-color:#22C55E;background:rgba(34,197,94,0.18);color:#86EFAC;}
    .pbn-top-btn.pbn-wa-top{border-color:rgba(37,211,102,0.42);background:rgba(37,211,102,0.12);color:#86EFAC;}
    .pbn-top-btn.pbn-wa-top:hover{border-color:#25D366;background:rgba(37,211,102,0.22);color:#fff;}

    .pbn-content{position:relative;z-index:8;flex:1;min-height:0;padding:24px 36px;display:flex;align-items:center;justify-content:space-between;gap:28px;overflow-y:auto;}
    .pbn-hero{max-width:520px;display:flex;flex-direction:column;gap:14px;pointer-events:none;}
    .pbn-hero-tag{align-self:flex-start;padding:5px 12px;border-radius:999px;background:rgba(34,229,245,0.14);border:1px solid rgba(34,229,245,0.4);color:#22E5F5;font-size:12px;font-weight:800;letter-spacing:0.06em;text-transform:uppercase;}
    .pbn-hero-title{margin:0;font-size:clamp(34px,4.5vw,56px);font-weight:900;font-style:italic;letter-spacing:0.03em;line-height:1.02;color:#fff;text-shadow:0 8px 28px rgba(0,0,0,0.7);}
    .pbn-hero-title em{font-style:italic;color:#FF6B00;}
    .pbn-hero-sub{margin:0;font-size:16px;color:#CBD5E1;line-height:1.5;text-shadow:0 2px 10px rgba(0,0,0,0.85);}
    .pbn-live-strip{pointer-events:auto;margin-top:6px;padding:12px 14px;border-radius:10px;background:rgba(11,18,24,0.84);backdrop-filter:blur(10px);border:1px solid rgba(148,179,200,0.18);display:flex;flex-direction:column;gap:8px;max-width:460px;}
    .pbn-live-head{display:flex;align-items:center;justify-content:space-between;font-size:12px;font-weight:800;color:#22E5F5;text-transform:uppercase;letter-spacing:0.05em;}
    .pbn-live-row{display:flex;align-items:center;justify-content:space-between;gap:10px;font-size:13px;padding:6px 8px;border-radius:6px;background:rgba(17,28,36,0.8);}

    /* Right Login Card matching 4.jpeg */
    .pbn-login-card{width:min(410px,100%);background:rgba(11,18,24,0.92);backdrop-filter:blur(16px);border:1px solid rgba(148,179,200,0.24);border-radius:12px;padding:26px 24px;box-shadow:0 24px 64px rgba(0,0,0,0.78);display:flex;flex-direction:column;gap:16px;margin-left:auto;}
    .pbn-card-brand{text-align:center;font-size:26px;font-weight:900;font-style:italic;letter-spacing:0.04em;color:#fff;}
    .pbn-card-brand em{font-style:italic;color:#FF6B00;}
    .pbn-card-sub{text-align:center;font-size:13px;color:#94A3B8;margin-top:-8px;}
    .pbn-field{display:flex;flex-direction:column;gap:6px;}
    .pbn-field[hidden]{display:none !important;}
    .pbn-field label{font-size:13px;font-weight:700;color:#CBD5E1;}
    .pbn-inp-wrap{position:relative;display:flex;align-items:center;}
    .pbn-inp{width:100%;min-height:44px;padding:0 12px;border-radius:6px;border:1px solid rgba(148,179,200,0.26);background:#0D161E;color:#F8FAFC;font-size:14px;outline:none;transition:border-color 0.15s,box-shadow 0.15s;}
    .pbn-inp:focus{border-color:#22E5F5;box-shadow:0 0 0 2px rgba(34,229,245,0.18);}
    .pbn-eye-btn{position:absolute;right:6px;min-width:34px;min-height:34px;border:none;background:transparent;color:#94A3B8;cursor:pointer;font-size:15px;display:flex;align-items:center;justify-content:center;border-radius:4px;}
    .pbn-eye-btn:hover{color:#F1F5F9;background:rgba(255,255,255,0.06);}
    .pbn-check-row{display:flex;align-items:center;justify-content:space-between;gap:10px;font-size:13px;color:#CBD5E1;}
    .pbn-check{display:inline-flex;align-items:center;gap:8px;cursor:pointer;}
    .pbn-check input{width:17px;height:17px;accent-color:#22E5F5;cursor:pointer;}
    .pbn-btn-orange{min-height:46px;width:100%;border-radius:6px;border:1px solid #FF6B00;background:#FF6B00;color:#fff;font-size:15px;font-weight:900;letter-spacing:0.03em;cursor:pointer;box-shadow:0 8px 24px rgba(255,107,0,0.3);}
    .pbn-btn-orange:hover:not(:disabled){background:#FF8224;border-color:#FF8224;}
    .pbn-btn-orange:disabled{opacity:0.55;cursor:not-allowed;}
    .pbn-btn-ghost{min-height:44px;width:100%;border-radius:6px;border:1px solid rgba(148,179,200,0.28);background:rgba(17,28,36,0.75);color:#F1F5F9;font-size:14px;font-weight:800;cursor:pointer;}
    .pbn-btn-ghost:hover{border-color:#22E5F5;color:#fff;}
    .pbn-btn-wa{min-height:44px;width:100%;padding:0 14px;border-radius:6px;border:1px solid rgba(37,211,102,0.42);background:rgba(37,211,102,0.12);color:#86EFAC;font-size:14px;font-weight:800;text-decoration:none;display:inline-flex;align-items:center;justify-content:center;gap:8px;transition:background 0.15s,border-color 0.15s,color 0.15s;}
    .pbn-btn-wa:hover{border-color:#25D366;background:rgba(37,211,102,0.22);color:#fff;}
    .pbn-err{padding:10px 12px;border-radius:6px;background:rgba(239,68,68,0.16);border:1px solid rgba(239,68,68,0.48);color:#FCA5A5;font-size:13px;font-weight:600;display:none;}
    .pbn-err.visible{display:block;}

    /* Info / Ranking / Maps / Reports / Changelog Modal */
    .pbn-modal-back{position:fixed;inset:0;z-index:10050;background:rgba(4,8,12,0.8);backdrop-filter:blur(6px);display:none;align-items:center;justify-content:center;padding:16px;}
    .pbn-modal-back.open{display:flex;}
    .pbn-modal{width:min(680px,96vw);max-height:86vh;display:flex;flex-direction:column;background:#0B1218;border:1px solid rgba(148,179,200,0.28);border-radius:10px;box-shadow:0 24px 64px rgba(0,0,0,0.85);overflow:hidden;}
    .pbn-modal-head{padding:14px 18px;background:#080E13;border-bottom:1px solid rgba(148,179,200,0.16);display:flex;align-items:center;justify-content:space-between;gap:10px;}
    .pbn-modal-title{margin:0;font-size:18px;font-weight:900;color:#fff;}
    .pbn-modal-close{min-width:44px;min-height:44px;border-radius:6px;border:1px solid rgba(148,179,200,0.2);background:transparent;color:#CBD5E1;font-size:18px;cursor:pointer;}
    .pbn-modal-close:hover{background:rgba(255,255,255,0.08);color:#fff;}
    .pbn-modal-body{padding:18px;overflow-y:auto;display:flex;flex-direction:column;gap:12px;}
    .pbn-table{width:100%;border-collapse:collapse;font-size:13px;}
    .pbn-table th{text-align:left;padding:8px;border-bottom:1px solid rgba(148,179,200,0.2);color:#94A3B8;font-size:11px;text-transform:uppercase;}
    .pbn-table td{padding:8px;border-bottom:1px solid rgba(148,179,200,0.08);color:#E2E8F0;}
    .pbn-table th.num,.pbn-table td.num{text-align:right;font-variant-numeric:tabular-nums;}
    .pbn-pill-row{display:flex;gap:8px;flex-wrap:wrap;}
    .pbn-pill{min-height:36px;padding:0 12px;border-radius:6px;border:1px solid rgba(148,179,200,0.2);background:#111C24;color:#94A3B8;font-size:13px;font-weight:700;cursor:pointer;}
    .pbn-pill.active{border-color:#22E5F5;background:rgba(34,229,245,0.14);color:#22E5F5;}
    .pbn-map-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(190px,1fr));gap:10px;}
    .pbn-map-card{position:relative;border-radius:8px;overflow:hidden;border:1px solid rgba(148,179,200,0.18);background:#111C24;aspect-ratio:16/9;}
    .pbn-map-card img{width:100%;height:100%;object-fit:cover;display:block;}
    .pbn-map-cap{position:absolute;inset:auto 0 0 0;padding:16px 8px 6px;background:linear-gradient(180deg,transparent,rgba(5,8,13,0.92));display:flex;align-items:flex-end;justify-content:space-between;gap:4px;}

    @media (max-width: 900px){
      .pbn-top{padding:0 12px;}
      .pbn-status-pill{display:none;}
      .pbn-content{padding:16px;flex-direction:column;justify-content:center;}
      .pbn-hero{display:none;}
      .pbn-login-card{margin:0 auto;}
    }
  `;
  document.head.appendChild(st);
}

export function showAccountScreen(_opts?: AccountScreenOptions): Promise<AccountSession> {
  ensureStyles();

  return new Promise((resolve) => {
    const root = document.createElement("div");
    root.className = "pbn-portal";

    root.innerHTML = `
      <div class="pbn-stage" id="pbp-stage"></div>
      <div class="pbn-vignette"></div>

      <header class="pbn-top">
        <div class="pbn-top-left">
          <div class="pbn-brand"><img src="${BRAND_LOGO_URL}" alt="NEON PLAY" onerror="this.parentElement.innerHTML='NEON <em>PLAY</em>'" /></div>
          <nav class="pbn-nav">
            <button type="button" class="pbn-nav-btn active" data-nav="home">Beranda</button>
            <button type="button" class="pbn-nav-btn" data-nav="ranking">Ranking</button>
            <button type="button" class="pbn-nav-btn" data-nav="maps">Mode &amp; Map</button>
            <button type="button" class="pbn-nav-btn" data-nav="reports">Laporan</button>
            <button type="button" class="pbn-nav-btn" data-nav="changelog">${APP_VERSION_LABEL}</button>
          </nav>
        </div>
        <div class="pbn-top-right">
          <div class="pbn-status-pill">
            <span class="pbn-dot"></span>
            <span id="pbp-online-txt">Online · Memuat...</span>
          </div>
          <button type="button" class="pbn-top-btn" id="pbp-btn-ui" title="Pilih tema lobby saat masuk">✦ UI Baru</button>
          <button type="button" class="pbn-top-btn" id="pbp-btn-lite">⚡ Mode LITE</button>
          <a class="pbn-top-btn pbn-wa-top" href="${WA_GROUP_URL}" target="_blank" rel="noopener noreferrer" title="Gabung Grup WhatsApp Komunitas NEON PLAY">${WA_SVG}<span>Grup WA</span></a>
          <a class="pbn-top-btn" id="pbp-btn-install" href="/download">⬇ APK Android</a>
        </div>
      </header>

      <main class="pbn-content">
        <section class="pbn-hero">
          <span class="pbn-hero-tag" id="pbp-event-txt">EXP ×25 · Gold ×25 · VIP 3 Hari</span>
          <h1 class="pbn-hero-title"><img src="${BRAND_LOGO_URL}" alt="NEON PLAY" style="height:clamp(72px,8.5vw,118px);width:auto;max-width:100%;object-fit:contain;filter:drop-shadow(0 8px 24px rgba(0,0,0,0.75));" onerror="this.parentElement.innerHTML='NEON <em>PLAY</em>'" /></h1>
          <p class="pbn-hero-sub">Tactical FPS Klasik 3D di Browser &amp; Android — Server Indonesia, Low Latency, Kontrol Sentuh &amp; Gyro Lengkap.</p>
          <div class="pbn-live-strip" id="pbp-live-strip">
            <div class="pbn-live-head">
              <span>● Pertandingan Live</span>
              <span id="pbp-live-count">Memuat...</span>
            </div>
            <div id="pbp-live-list" style="display:flex;flex-direction:column;gap:6px;"></div>
          </div>
        </section>

        <section class="pbn-login-card" aria-label="Form Masuk NEON PLAY">
          <div class="pbn-card-brand"><img src="${BRAND_LOGO_URL}" alt="NEON PLAY" style="height:56px;width:auto;max-width:100%;object-fit:contain;margin:0 auto;display:block;filter:drop-shadow(0 4px 12px rgba(0,0,0,0.65));" onerror="this.parentElement.innerHTML='NEON <em>PLAY</em>'" /></div>
          <div class="pbn-card-sub" id="pbp-auth-sub">Masuk ke Lobby Server Indonesia</div>

          <div class="pbn-field">
            <label for="pb-acc-username">ID Pemain</label>
            <input class="pbn-inp" id="pb-acc-username" type="text" autocomplete="username" maxlength="16" placeholder="Masukkan ID Pemain" />
          </div>

          <div class="pbn-field" id="pb-acc-email-group" hidden>
            <label for="pb-acc-email">Email</label>
            <input class="pbn-inp" id="pb-acc-email" type="email" autocomplete="email" maxlength="255" placeholder="nama@email.com" />
          </div>

          <div class="pbn-field">
            <label for="pb-acc-password">Kata Sandi</label>
            <div class="pbn-inp-wrap">
              <input class="pbn-inp" id="pb-acc-password" type="password" autocomplete="current-password" maxlength="64" placeholder="Masukkan Kata Sandi" style="padding-right:42px;" />
              <button type="button" class="pbn-eye-btn" id="pbp-eye" aria-label="Tampilkan kata sandi">👁</button>
            </div>
          </div>

          <div class="pbn-check-row" id="pbp-remember-row">
            <label class="pbn-check">
              <input type="checkbox" id="pbp-remember" checked />
              <span>Ingat ID</span>
            </label>
            <span style="font-size:12px;color:#64748B;">${APP_VERSION_LABEL}</span>
          </div>

          <div style="display:flex;flex-direction:column;gap:10px;margin-top:2px;">
            <button type="button" class="pbn-btn-orange" id="pb-acc-submit">Masuk</button>
            <button type="button" class="pbn-btn-ghost" id="pb-acc-mode">Daftar</button>
            <a class="pbn-btn-wa" href="${WA_GROUP_URL}" target="_blank" rel="noopener noreferrer">${WA_SVG}<span>Gabung Grup WhatsApp Komunitas</span></a>
          </div>

          <div class="pbn-err" id="pb-acc-error"></div>
        </section>
      </main>

      <div class="pbn-modal-back" id="pbp-info-back">
        <div class="pbn-modal">
          <div class="pbn-modal-head">
            <h2 class="pbn-modal-title" id="pbp-info-title">Info</h2>
            <button type="button" class="pbn-modal-close" id="pbp-info-close" aria-label="Tutup">✕</button>
          </div>
          <div class="pbn-modal-body" id="pbp-info-msg"></div>
        </div>
      </div>
    `;
    document.body.appendChild(root);

    let disposed = false;
    let showroomDispose: (() => void) | null = null;
    const mountShowroom = async () => {
      if (isLiteMode() || disposed || showroomDispose) return;
      const stage = root.querySelector<HTMLElement>("#pbp-stage");
      if (!stage) return;
      try {
        const [{ ItemPreview }, { CrossShowroom }] = await Promise.all([
          import("../lobby/screens/preview3d.ts"),
          import("../lobby/screensCross/showroom.ts"),
        ]);
        if (disposed || isLiteMode()) return;
        const sr = new CrossShowroom();
        sr.setLook(1);
        const pv = new ItemPreview(stage.clientWidth || window.innerWidth, stage.clientHeight || window.innerHeight, sr);
        pv.el.style.left = "0px";
        pv.el.style.top = "0px";
        stage.innerHTML = "";
        stage.appendChild(pv.el);
        const fit = () => pv.resize(stage.clientWidth || window.innerWidth, stage.clientHeight || window.innerHeight);
        const ro = new ResizeObserver(fit);
        ro.observe(stage);
        fit();
        void pv.show(602009, true, 103063).catch(() => {});
        showroomDispose = () => {
          ro.disconnect();
          pv.dispose();
          stage.innerHTML = "";
          showroomDispose = null;
        };
      } catch {
        // fallback ke login-bg.jpg jika WebGL tidak tersedia
      }
    };
    const unmountShowroom = () => {
      showroomDispose?.();
      showroomDispose = null;
    };
    void mountShowroom();

    let modalTab: "home" | "ranking" | "maps" | "reports" | "changelog" = "home";
    let rankSort: "exp" | "kills" | "hs" = "exp";
    let liveData: { onlinePlayers: number; eventLabel: string; matches: LiveMatchDTO[] } = {
      onlinePlayers: 0,
      eventLabel: "EXP ×25 · Gold ×25 · VIP 3 Hari",
      matches: [],
    };
    let rankingRows: RankingPlayerDTO[] = [];
    let reportRows: ReportDTO[] = [];

    const onlineTxt = root.querySelector<HTMLElement>("#pbp-online-txt")!;
    const eventTxt = root.querySelector<HTMLElement>("#pbp-event-txt")!;
    const liveCountEl = root.querySelector<HTMLElement>("#pbp-live-count")!;
    const liveListEl = root.querySelector<HTMLElement>("#pbp-live-list")!;
    const liteBtn = root.querySelector<HTMLButtonElement>("#pbp-btn-lite")!;
    const uiBtn = root.querySelector<HTMLButtonElement>("#pbp-btn-ui")!;

    const syncUiBtn = () => {
      const neon = getSettings().lobbyUi !== "cross";
      uiBtn.textContent = neon ? "✦ UI Baru" : "⇄ UI Lama";
      uiBtn.style.borderColor = neon ? "#22E5F5" : "rgba(245,196,81,0.55)";
      uiBtn.style.color = neon ? "#22E5F5" : "#F5C451";
    };
    syncUiBtn();
    uiBtn.onclick = () => {
      const cur = getSettings();
      saveSettings({ ...cur, lobbyUi: cur.lobbyUi === "cross" ? "neon" : "cross" });
      syncUiBtn();
    };

    const syncLiteBtn = () => {
      const preset = getGraphicsPreset();
      liteBtn.classList.toggle("lite-on", preset === "lite");
      if (preset === "lite") {
        liteBtn.textContent = "⚡ Grafik: Lite";
        liteBtn.style.borderColor = "";
        liteBtn.style.color = "";
      } else if (preset === "hd") {
        liteBtn.textContent = "✦ Grafik: HD";
        liteBtn.style.borderColor = "#22E5F5";
        liteBtn.style.color = "#22E5F5";
      } else {
        liteBtn.textContent = "◆ Grafik: Standar";
        liteBtn.style.borderColor = "";
        liteBtn.style.color = "";
      }
    };
    syncLiteBtn();
    liteBtn.onclick = () => {
      const next = cycleGraphicsPreset();
      syncLiteBtn();
      if (next === "lite") unmountShowroom();
      else void mountShowroom();
    };

    const infoBack = root.querySelector<HTMLElement>("#pbp-info-back")!;
    const infoTitle = root.querySelector<HTMLElement>("#pbp-info-title")!;
    const infoMsg = root.querySelector<HTMLElement>("#pbp-info-msg")!;
    const closeInfoModal = () => {
      infoBack.classList.remove("open");
      modalTab = "home";
      root.querySelectorAll<HTMLButtonElement>(".pbn-nav-btn").forEach((b) => {
        b.classList.toggle("active", b.dataset.nav === "home");
      });
    };
    root.querySelector<HTMLButtonElement>("#pbp-info-close")!.onclick = closeInfoModal;
    infoBack.onclick = (e) => { if (e.target === infoBack) closeInfoModal(); };

    const renderModal = () => {
      if (modalTab === "home") { closeInfoModal(); return; }
      root.querySelectorAll<HTMLButtonElement>(".pbn-nav-btn").forEach((b) => {
        b.classList.toggle("active", b.dataset.nav === modalTab);
      });
      infoMsg.innerHTML = "";
      if (modalTab === "ranking") {
        infoTitle.textContent = "Peringkat Pemain PB Neon";
        const filters = document.createElement("div");
        filters.className = "pbn-pill-row";
        for (const [k, label] of [["exp", "EXP Tertinggi"], ["kills", "Total Kill"], ["hs", "HS %"]] as const) {
          const b = document.createElement("button");
          b.type = "button";
          b.className = `pbn-pill ${rankSort === k ? "active" : ""}`;
          b.textContent = label;
          b.onclick = () => { rankSort = k; void loadRanking(); };
          filters.appendChild(b);
        }
        infoMsg.appendChild(filters);
        if (!rankingRows.length) {
          const empty = document.createElement("div");
          empty.style.color = "#94A3B8";
          empty.textContent = "Memuat peringkat pemain...";
          infoMsg.appendChild(empty);
        } else {
          const tbl = document.createElement("table");
          tbl.className = "pbn-table";
          tbl.innerHTML = `<thead><tr><th>#</th><th>Pemain</th><th class="num">EXP</th><th class="num">Kill</th><th class="num">K/D</th></tr></thead>`;
          const tb = document.createElement("tbody");
          for (const p of rankingRows.slice(0, 25)) {
            const tr = document.createElement("tr");
            const medal = p.position === 1 ? "🥇" : p.position === 2 ? "🥈" : p.position === 3 ? "🥉" : String(p.position);
            tr.innerHTML = `<td>${medal}</td><td><strong>${escHtml(p.nickname)}</strong></td><td class="num">${fmtInt(p.exp)}</td><td class="num">${fmtInt(p.kills)}</td><td class="num">${p.kdRatio}%</td>`;
            tb.appendChild(tr);
          }
          tbl.appendChild(tb);
          infoMsg.appendChild(tbl);
        }
      } else if (modalTab === "maps") {
        infoTitle.textContent = "Mode & Daftar Map";
        const grid = document.createElement("div");
        grid.className = "pbn-map-grid";
        for (const mp of PORTAL_MAPS) {
          const card = document.createElement("div");
          card.className = "pbn-map-card";
          card.innerHTML = `<img src="/assets/ui/cross/loading/${mp.slug}_red.png" alt="${escHtml(mp.name)}" onerror="this.src='/assets/ui/cross/loading/loading.png'"><div class="pbn-map-cap"><span style="font-size:13px;font-weight:800;color:#fff;">${escHtml(mp.name)}</span><span style="font-size:11px;font-weight:700;color:#22E5F5;">${escHtml(mp.mode)}</span></div>`;
          grid.appendChild(card);
        }
        infoMsg.appendChild(grid);
      } else if (modalTab === "reports") {
        infoTitle.textContent = "Laporan Komunitas";
        const tip = document.createElement("div");
        tip.style.cssText = "padding:12px;border-radius:8px;background:#111C24;border:1px solid rgba(148,179,200,0.18);font-size:13px;color:#CBD5E1;";
        tip.textContent = "Masuk ke akunmu untuk mengirim laporan bug atau pemain curang langsung dari Lobby.";
        infoMsg.appendChild(tip);
        if (!reportRows.length) {
          const empty = document.createElement("div");
          empty.style.color = "#94A3B8";
          empty.textContent = "Belum ada laporan terbaru.";
          infoMsg.appendChild(empty);
        } else {
          for (const r of reportRows.slice(0, 12)) {
            const c = document.createElement("div");
            c.style.cssText = "padding:10px 12px;border-radius:8px;background:#111C24;border:1px solid rgba(148,179,200,0.15);";
            c.innerHTML = `<div style="display:flex;justify-content:space-between;font-size:12px;color:#22E5F5;font-weight:800;margin-bottom:4px;"><span>${escHtml(r.category.toUpperCase())} · ${escHtml(r.reporterNick)}</span><span style="color:#94A3B8;">${escHtml(r.createdAt)}</span></div><div style="font-size:13px;color:#E2E8F0;">${escHtml(r.description)}</div>`;
            infoMsg.appendChild(c);
          }
        }
      } else if (modalTab === "changelog") {
        infoTitle.textContent = `Catatan Update (${APP_VERSION_LABEL})`;
        const wrap = document.createElement("div");
        wrap.innerHTML = renderChangelogHtml();
        infoMsg.appendChild(wrap);
      }
      infoBack.classList.add("open");
    };

    root.querySelectorAll<HTMLButtonElement>(".pbn-nav-btn").forEach((b) => {
      b.onclick = () => {
        const nav = (b.dataset.nav as typeof modalTab) || "home";
        modalTab = nav;
        if (nav === "home") closeInfoModal();
        else {
          renderModal();
          if (nav === "ranking") void loadRanking();
          else if (nav === "reports") void loadReports();
        }
      };
    });

    root.querySelector<HTMLAnchorElement>("#pbp-btn-install")!.onclick = (event) => {
      if (event.button === 0 && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey) {
        allowLeave();
      }
    };

    let mode: "login" | "register" = "login";
    const authSub = root.querySelector<HTMLElement>("#pbp-auth-sub")!;
    const modeBtn = root.querySelector<HTMLButtonElement>("#pb-acc-mode")!;
    const submitBtn = root.querySelector<HTMLButtonElement>("#pb-acc-submit")!;
    const usernameInput = root.querySelector<HTMLInputElement>("#pb-acc-username")!;
    const emailGroup = root.querySelector<HTMLElement>("#pb-acc-email-group")!;
    const emailInput = root.querySelector<HTMLInputElement>("#pb-acc-email")!;
    const passwordInput = root.querySelector<HTMLInputElement>("#pb-acc-password")!;
    const rememberRow = root.querySelector<HTMLElement>("#pbp-remember-row")!;
    const rememberCheck = root.querySelector<HTMLInputElement>("#pbp-remember")!;
    const eyeBtn = root.querySelector<HTMLButtonElement>("#pbp-eye")!;
    const errorBox = root.querySelector<HTMLElement>("#pb-acc-error")!;

    eyeBtn.onclick = () => {
      const show = passwordInput.type === "password";
      passwordInput.type = show ? "text" : "password";
      eyeBtn.textContent = show ? "🙈" : "👁";
    };

    const hideError = () => errorBox.classList.remove("visible");
    const showError = (msg: string) => { errorBox.textContent = msg; errorBox.classList.add("visible"); };
    const setMode = (next: "login" | "register") => {
      mode = next;
      authSub.textContent = next === "login" ? "Masuk ke Lobby Server Indonesia" : "Buat akun gratis & dapat modal awal Gold + Cash";
      submitBtn.textContent = next === "login" ? "Masuk" : "Daftar Sekarang";
      modeBtn.textContent = next === "login" ? "Daftar" : "Sudah Punya Akun? Masuk";
      passwordInput.autocomplete = next === "login" ? "current-password" : "new-password";
      emailGroup.hidden = next === "login";
      emailGroup.style.display = next === "login" ? "none" : "flex";
      rememberRow.style.display = next === "login" ? "flex" : "none";
      if (next === "login" && !usernameInput.value) usernameInput.value = rememberedUsername();
      hideError();
    };
    setMode("login");
    modeBtn.onclick = () => setMode(mode === "login" ? "register" : "login");

    const renderLive = () => {
      if (disposed) return;
      onlineTxt.textContent = `Online · ${liveData.onlinePlayers} Pemain`;
      eventTxt.textContent = liveData.eventLabel;
      liveCountEl.textContent = `${liveData.matches.length} room aktif`;
      liveListEl.innerHTML = "";
      if (!liveData.matches.length) {
        const latest = CHANGELOG_ENTRIES[0];
        liveListEl.innerHTML = `<div style="font-size:13px;color:#CBD5E1;">Update ${APP_VERSION_LABEL}: ${latest.items[0]?.text ?? "Lobby & match siap dimainkan."}</div>`;
        return;
      }
      for (const m of liveData.matches.slice(0, 3)) {
        const row = document.createElement("div");
        row.className = "pbn-live-row";
        row.innerHTML = `
          <div style="min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">
            <strong style="color:#F8FAFC;">${escHtml(m.name || `Room #${m.roomId + 1}`)}</strong>
            <span style="color:#94A3B8;font-size:12px;"> · ${escHtml(m.mapName || m.mode)} (${m.players}/${m.maxPlayers})</span>
          </div>
          <div style="font-weight:800;font-size:12px;white-space:nowrap;"><span style="color:#60B5FF;">${m.blueScore}</span> : <span style="color:#FF9E5E;">${m.redScore}</span></div>`;
        liveListEl.appendChild(row);
      }
    };

    const loadLive = async () => {
      try {
        const res = await fetch(apiUrl("/api/live-matches"));
        if (!res.ok) return;
        const data = await res.json() as { onlinePlayers?: number; event?: { label?: string }; matches?: LiveMatchDTO[] };
        if (disposed) return;
        liveData = {
          onlinePlayers: data.onlinePlayers ?? 0,
          eventLabel: data.event?.label || "EXP ×25 · Gold ×25 · VIP 3 Hari",
          matches: data.matches ?? [],
        };
        renderLive();
      } catch { /* ignore */ }
    };

    const loadRanking = async () => {
      try {
        const res = await fetch(apiUrl(`/api/ranking?sort=${rankSort}&limit=30`));
        if (!res.ok) return;
        const data = await res.json() as { players?: RankingPlayerDTO[] };
        if (disposed) return;
        rankingRows = data.players ?? [];
        if (modalTab === "ranking") renderModal();
      } catch { /* ignore */ }
    };

    const loadReports = async () => {
      try {
        const res = await fetch(apiUrl("/api/reports"));
        if (!res.ok) return;
        const data = await res.json() as { reports?: ReportDTO[] };
        if (disposed) return;
        reportRows = data.reports ?? [];
        if (modalTab === "reports") renderModal();
      } catch { /* ignore */ }
    };

    renderLive();
    void loadLive();
    const pollTimer = window.setInterval(() => void loadLive(), 10000);

    const cleanupPortal = () => {
      disposed = true;
      clearInterval(pollTimer);
      unmountShowroom();
      root.remove();
    };

    async function submit(): Promise<void> {
      hideError();
      const username = usernameInput.value.trim();
      const email = emailInput.value.trim();
      const password = passwordInput.value;

      if (!/^[a-zA-Z0-9_]{3,16}$/.test(username)) {
        showError("ID Pemain harus 3–16 karakter (huruf, angka, atau garis bawah _).");
        return;
      }
      if (password.length < 6) {
        showError("Kata sandi minimal 6 karakter.");
        return;
      }
      if (mode === "register" && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
        showError("Masukkan alamat email yang valid.");
        return;
      }

      submitBtn.disabled = true;
      submitBtn.textContent = "Menghubungkan...";
      try {
        const loggingIn = mode === "login";
        const result = loggingIn
          ? await loginAccount(username, password)
          : await registerAccount(username, password, email);
        if (loggingIn) rememberUsername(rememberCheck.checked ? username : "");
        saveSession(result);
        cleanupPortal();
        resolve({ token: tokenToBytes(result.token), username: result.nickname });
      } catch (err) {
        const message = err instanceof AccountApiError ? err.message : "Koneksi ke server autentikasi gagal.";
        showError(message);
        submitBtn.disabled = false;
        submitBtn.textContent = mode === "login" ? "Masuk" : "Daftar Sekarang";
      }
    }

    submitBtn.addEventListener("click", () => void submit());
    for (const input of [usernameInput, emailInput, passwordInput]) {
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter") void submit();
      });
    }
    setTimeout(() => (usernameInput.value ? passwordInput : usernameInput).focus(), 40);
  });
}
