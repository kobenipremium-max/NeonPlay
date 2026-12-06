import type { Lobby2017 } from "../../core/controller.ts";
import { MAIN_BUTTONS } from "../../core/model.ts";
import {
  CLAN_STATE,
  ClanErr,
  type ClanCondition,
  type ClanDetail,
  type ClanJoinRequest,
  type ClanMemberRow,
  type ClanSimple,
  type ClanStatus,
  type ClanSummary,
} from "../../../net/clanClient.ts";
import { findUser } from "../../../net/friendClient.ts";
import {
  CLAN_MARK_BACK_IMAGE_COUNT,
  CLAN_MARK_COLOR_COUNT,
  CLAN_MARK_DEFAULT,
  CLAN_MARK_SHAPE_IMAGE_COUNT,
  CLAN_MARK_USER_COLORS,
  decodeClanMark,
  drawClanMark,
  encodeClanMark,
  type ClanMarkParts,
} from "../../clanMark.ts";
import { canManage, clanDate, isLeader } from "../../screensCross/clanRules.ts";
import { applyClanMark, clanMarkItem, MARK_DEFAULT } from "../../screensCross/clanMarkPicker.ts";
import { markAtlas } from "../../screensCross/clanMarkView.ts";
import { nickCss } from "../../screensCross/pages/common.ts";
import { esc, fmtInt, paintClanMarkEl, rankDisplay, rankIconHtml } from "../helpers.ts";

export type ClanTab = "info" | "members" | "stats" | "search" | "manage" | "chat";

export interface ClanViewState {
  loaded: boolean;
  loading: boolean;
  clanId: number;
  access: number;
  detail: ClanDetail | null;
  pendingSimple: ClanSimple | null;
  members: ClanMemberRow[];
  list: ClanSummary[];
  simpleCache: Map<number, ClanSimple>;
  simpleFetching: Set<number>;
  condition: ClanCondition | null;
  tab: ClanTab;
  search: string;
  memberSearch: string;
  createOpen: boolean;
  createParts: ClanMarkParts;
  markModalOpen: boolean;
  markParts: ClanMarkParts;
  inviteModalOpen: boolean;
  detailModalClanId: number;
  detailModalData: ClanDetail | null;
  detailModalLoading: boolean;
  applyModalClan: { id: number; name: string; logo: number } | null;
  confirmModal: {
    title: string;
    body: string;
    confirmLabel: string;
    danger?: boolean;
    onConfirm: () => Promise<void> | void;
  } | null;
  editingField: "notice" | "intro" | null;
  editDraft: string;
  savingText: boolean;
  requests: ClanJoinRequest[];
  requestsLoaded: boolean;
  noteTarget: 0 | 1 | 2;
  noteDraft: string;
  sendingNote: boolean;
  savingRules: boolean;
  chatLog: { nick: string; nickColor: number; text: string }[];
  chatDraft: string;
  chatBound: boolean;
  boundNet: unknown;
}

function randomMarkParts(): ClanMarkParts {
  return {
    backColor: 1 + Math.floor(Math.random() * CLAN_MARK_COLOR_COUNT),
    backImage: 1 + Math.floor(Math.random() * CLAN_MARK_BACK_IMAGE_COUNT),
    shapeImage: 1 + Math.floor(Math.random() * CLAN_MARK_SHAPE_IMAGE_COUNT),
    shapeColor: 1 + Math.floor(Math.random() * CLAN_MARK_COLOR_COUNT),
  };
}

export function createInitialClanState(): ClanViewState {
  return {
    loaded: false,
    loading: false,
    clanId: 0,
    access: 0,
    detail: null,
    pendingSimple: null,
    members: [],
    list: [],
    simpleCache: new Map(),
    simpleFetching: new Set(),
    condition: null,
    tab: "info",
    search: "",
    memberSearch: "",
    createOpen: false,
    createParts: randomMarkParts(),
    markModalOpen: false,
    markParts: { ...MARK_DEFAULT },
    inviteModalOpen: false,
    detailModalClanId: 0,
    detailModalData: null,
    detailModalLoading: false,
    applyModalClan: null,
    confirmModal: null,
    editingField: null,
    editDraft: "",
    savingText: false,
    requests: [],
    requestsLoaded: false,
    noteTarget: 0,
    noteDraft: "",
    sendingNote: false,
    savingRules: false,
    chatLog: [],
    chatDraft: "",
    chatBound: false,
    boundNet: null,
  };
}

function syncSessionClanProfile(ctl: Lobby2017, clanId: number, access: number, name: string, logo = 0): void {
  const s = ctl.session;
  const pr = s?.player.state.profile;
  if (!s || !pr) return;
  s.player.dispatch({
    type: "profile",
    basic: { ...pr, clanId, clanAccess: access, clanName: name, clanLogo: logo },
  });
}

async function fetchAllMembers(ctl: Lobby2017): Promise<ClanMemberRow[]> {
  const net = ctl.clanNet;
  if (!net) return [];
  const ctx = await net.memberContext();
  const pages = ctx.ok && ctx.data ? Math.max(1, ctx.data.pages) : 1;
  const rows: ClanMemberRow[] = [];
  for (let p = 0; p < pages; p++) {
    const res = await net.memberList(p);
    if (!res.ok || !res.data) break;
    rows.push(...res.data.members);
    if (res.data.members.length < 14) break;
  }
  return rows;
}

async function fetchAllRequests(ctl: Lobby2017): Promise<ClanJoinRequest[]> {
  const net = ctl.clanNet;
  if (!net) return [];
  const ctx = await net.requestContext();
  const pages = ctx.ok && ctx.data ? Math.max(1, ctx.data.pages) : 0;
  const rows: ClanJoinRequest[] = [];
  for (let p = 0; p < pages; p++) {
    const res = await net.requestList(p);
    if (!res.ok || !res.data) break;
    rows.push(...res.data.requests);
  }
  return rows;
}

async function fetchClanDirectoryAll(ctl: Lobby2017): Promise<ClanSummary[]> {
  const net = ctl.clanNet;
  if (!net) return [];
  const out: ClanSummary[] = [];
  const seen = new Set<number>();
  for (let start = 0; start < 225; start += 15) {
    const res = await net.list(start);
    if (!res.ok || !res.data) break;
    for (const c of res.data.clans) {
      if (!seen.has(c.id)) {
        seen.add(c.id);
        out.push(c);
      }
    }
    if (out.length >= res.data.total || res.data.clans.length < 15) break;
  }
  return out;
}

function appendLiveChatDom(nick: string, nickColor: number, text: string): boolean {
  if (typeof document === "undefined") return false;
  const logEl = document.getElementById("ncl-chat-log");
  if (!logEl) return false;
  const empty = logEl.querySelector("[data-empty]");
  if (empty) empty.remove();
  const line = document.createElement("div");
  line.style.cssText = "padding:4px 0;border-bottom:1px solid rgba(255,255,255,0.04);line-height:1.45;";
  const col = nickColor > 0 ? nickCss(nickColor) : "var(--neon-cyan)";
  line.innerHTML = `<strong style="color:${col};">${esc(nick)}:</strong> <span style="color:#F1F5F9;">${esc(text)}</span>`;
  logEl.appendChild(line);
  logEl.scrollTop = logEl.scrollHeight;
  return true;
}

export function ensureClanLoaded(ctl: Lobby2017, st: ClanViewState): void {
  const net = ctl.clanNet;
  if (!net) return;
  if (!st.chatBound || st.boundNet !== net) {
    st.chatBound = true;
    st.boundNet = net;
    net.on((ev) => {
      if (ev.type === "chat" || ev.type === "page-chat") {
        st.chatLog.push({ nick: ev.msg.nick, nickColor: ev.msg.nickColor, text: ev.msg.text });
        if (st.chatLog.length > 100) st.chatLog.splice(0, st.chatLog.length - 100);
        // Append directly if chat tab is mounted so input focus is never lost!
        if (!appendLiveChatDom(ev.msg.nick, ev.msg.nickColor, ev.msg.text) && ctl.page === "clan" && st.tab === "chat") {
          ctl.draw();
        }
      } else if (ev.type === "detail") {
        if (st.access > 0 && ev.detail.id === st.clanId) {
          st.detail = ev.detail;
          if (ctl.page === "clan") ctl.draw();
        }
      } else if (ev.type === "accept-result") {
        st.clanId = ev.clan.id;
        st.access = 3;
        st.pendingSimple = null;
        st.loaded = false;
        syncSessionClanProfile(ctl, ev.clan.id, 3, ev.clan.name, ev.clan.logo);
        ctl.say(`Selamat! Kamu resmi diterima di klan "${ev.clan.name}".`, true);
        if (ctl.page === "clan") ctl.draw();
      } else if (ev.type === "deported") {
        st.clanId = 0;
        st.access = 0;
        st.detail = null;
        st.members = [];
        st.requests = [];
        st.loaded = false;
        syncSessionClanProfile(ctl, 0, 0, "", 0);
        ctl.say("Keanggotaan klan kamu telah berakhir.", true);
        if (ctl.page === "clan") ctl.draw();
      } else if (ev.type === "master" || ev.type === "staff" || ev.type === "regular" || ev.type === "member-insert" || ev.type === "member-leave") {
        st.loaded = false;
        st.requestsLoaded = false;
        if (ctl.page === "clan") ctl.draw();
      } else if (ev.type === "member-status") {
        const row = st.members.find((m) => m.playerId === ev.playerId);
        if (row) {
          row.status = ev.status;
          if (ctl.page === "clan" && st.tab === "members") ctl.draw();
        }
      }
    });
  }
  if (st.loaded || st.loading) return;
  st.loading = true;
  void (async () => {
    try {
      const [ent, cond] = await Promise.all([
        net.enter(),
        st.condition ? Promise.resolve({ ok: true, err: 0, data: st.condition }) : net.createCondition().catch(() => ({ ok: false, err: 1, data: undefined })),
      ]);
      if (cond.ok && cond.data) st.condition = cond.data;
      if (ent.ok && ent.data) {
        st.clanId = ent.data.clanId;
        st.access = ent.data.access;
        // CRITICAL: clanId > 0 && access === 0 means PENDING JOIN REQUEST, NOT an active clan member!
        if (st.clanId > 0 && st.access > 0) {
          const [det, members] = await Promise.all([net.detail(st.clanId), fetchAllMembers(ctl)]);
          if (det.ok && det.data) {
            st.detail = det.data;
            syncSessionClanProfile(ctl, st.clanId, st.access, det.data.name, det.data.logo);
          }
          st.members = members;
          if (canManage(st.access)) {
            st.requests = await fetchAllRequests(ctl);
            st.requestsLoaded = true;
          }
          if (!st.list.length) {
            st.list = await fetchClanDirectoryAll(ctl);
          }
        } else {
          st.detail = null;
          st.members = [];
          st.requests = [];
          st.tab = "search";
          const [dir, pend] = await Promise.all([
            fetchClanDirectoryAll(ctl),
            st.clanId > 0 ? net.simpleInfo(st.clanId) : Promise.resolve({ ok: false, err: 1, data: undefined }),
          ]);
          st.list = dir;
          st.pendingSimple = pend.ok && pend.data ? pend.data : null;
        }
      }
      st.loaded = true;
    } finally {
      st.loading = false;
      ctl.draw();
    }
  })();
}

function statusBadge(s: ClanStatus): string {
  if (s.state === CLAN_STATE.ROOM) {
    return `<span class="neon-badge-ready">Channel ${s.channel + 1} &middot; Room ${s.room}</span>`;
  }
  if (s.state === CLAN_STATE.ONLINE || s.state === CLAN_STATE.LOBBY) {
    return `<span style="color:#4ADE80;font-weight:700;">&bull; Online</span>`;
  }
  return `<span style="color:var(--neon-dim);">&bull; Offline</span>`;
}

function roleBadge(role: number): string {
  if (role === 1) return `<span style="padding:3px 8px;border-radius:999px;background:rgba(250,204,21,0.16);border:1px solid rgba(250,204,21,0.45);color:#FACC15;font-size:12px;font-weight:800;">Ketua</span>`;
  if (role === 2) return `<span style="padding:3px 8px;border-radius:999px;background:rgba(34,211,238,0.14);border:1px solid rgba(34,211,238,0.4);color:#22D3EE;font-size:12px;font-weight:800;">Staff</span>`;
  return `<span style="padding:3px 8px;border-radius:999px;background:rgba(148,163,184,0.12);border:1px solid rgba(148,163,184,0.25);color:#CBD5E1;font-size:12px;font-weight:700;">Anggota</span>`;
}

function clanErrorMessage(op: string, err: number, minRank = 15, minGold = 25000): string {
  switch (err >>> 0) {
    case ClanErr.CREATE_CONDITION:
      return `Syarat belum terpenuhi: minimal ${rankDisplay(minRank)} (Rank ${minRank}) dan ${fmtInt(minGold)} Gold.`;
    case ClanErr.NAME_IN_USE:
      return "Nama klan tersebut sudah digunakan oleh klan lain.";
    case ClanErr.ALREADY_IN_CLAN:
      return "Kamu sudah berada di dalam klan atau masih memiliki pendaftaran aktif.";
    case ClanErr.OWNER_CANNOT_SECEDE:
      return "Ketua klan tidak bisa langsung keluar. Serahkan jabatan Ketua atau bubarkan klan terlebih dahulu.";
    case ClanErr.CLAN_FULL:
      return "Kapasitas anggota klan tersebut sudah penuh.";
    case ClanErr.RANK_LIMIT:
      return "Pangkat kamu belum memenuhi batas minimum pendaftaran klan ini.";
    case ClanErr.REQUEST_LIMIT:
      return "Kotak pendaftaran klan tujuan sedang penuh.";
    default:
      return `Gagal memproses ${op} (Kode: 0x${(err >>> 0).toString(16)}).`;
  }
}

function renderMarkPickerWidget(
  host: HTMLElement,
  ctl: Lobby2017,
  parts: ClanMarkParts,
): { getLogo: () => number; setStatus: (text: string, ok: boolean) => void } {
  const wrap = document.createElement("div");
  wrap.style.cssText = "display:flex;flex-direction:column;gap:12px;padding:12px;border-radius:8px;background:rgba(7,12,16,0.68);border:1px solid var(--neon-border);";
  wrap.innerHTML = `
    <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;">
      <span style="font-size:14px;font-weight:800;color:#fff;">Desain Emblem Klan (2 Lapis)</span>
      <div style="display:flex;gap:8px;">
        <button type="button" class="neon-btn neon-btn-sm" id="ncm-rand" style="min-height:38px;">Acak Emblem</button>
        <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="ncm-check" style="min-height:38px;">Cek Ketersediaan</button>
      </div>
    </div>
    <div style="display:flex;align-items:center;gap:14px;flex-wrap:wrap;">
      <canvas id="ncm-cv" width="176" height="176" style="width:88px;height:88px;border-radius:10px;background:#070c12;border:1px solid var(--neon-border-strong);flex-shrink:0;"></canvas>
      <div style="flex:1;min-width:200px;display:grid;grid-template-columns:1fr 1fr;gap:10px;">
        <div>
          <label class="neon-label" for="ncm-back" style="display:block;margin-bottom:4px;">Bentuk Latar (1&ndash;${CLAN_MARK_BACK_IMAGE_COUNT})</label>
          <div style="display:flex;gap:4px;align-items:center;">
            <button type="button" class="neon-btn neon-btn-sm" id="ncm-bprev" style="min-width:38px;min-height:40px;padding:0;">&lsaquo;</button>
            <input id="ncm-back" class="neon-input neon-num" type="number" min="1" max="${CLAN_MARK_BACK_IMAGE_COUNT}" value="${parts.backImage}" style="text-align:center;min-height:40px;" />
            <button type="button" class="neon-btn neon-btn-sm" id="ncm-bnext" style="min-width:38px;min-height:40px;padding:0;">&rsaquo;</button>
          </div>
        </div>
        <div>
          <label class="neon-label" for="ncm-shape" style="display:block;margin-bottom:4px;">Simbol Ikon (1&ndash;${CLAN_MARK_SHAPE_IMAGE_COUNT})</label>
          <div style="display:flex;gap:4px;align-items:center;">
            <button type="button" class="neon-btn neon-btn-sm" id="ncm-sprev" style="min-width:38px;min-height:40px;padding:0;">&lsaquo;</button>
            <input id="ncm-shape" class="neon-input neon-num" type="number" min="1" max="${CLAN_MARK_SHAPE_IMAGE_COUNT}" value="${parts.shapeImage}" style="text-align:center;min-height:40px;" />
            <button type="button" class="neon-btn neon-btn-sm" id="ncm-snext" style="min-width:38px;min-height:40px;padding:0;">&rsaquo;</button>
          </div>
        </div>
      </div>
    </div>
    <div>
      <div class="neon-label" style="margin-bottom:6px;">Warna Latar</div>
      <div id="ncm-bcols" style="display:flex;flex-wrap:wrap;gap:8px;"></div>
    </div>
    <div>
      <div class="neon-label" style="margin-bottom:6px;">Warna Simbol</div>
      <div id="ncm-scols" style="display:flex;flex-wrap:wrap;gap:8px;"></div>
    </div>
    <div id="ncm-status" style="font-size:13px;font-weight:700;min-height:18px;color:var(--neon-cyan);"></div>`;

  const cv = wrap.querySelector<HTMLCanvasElement>("#ncm-cv")!;
  const backInp = wrap.querySelector<HTMLInputElement>("#ncm-back")!;
  const shapeInp = wrap.querySelector<HTMLInputElement>("#ncm-shape")!;
  const bCols = wrap.querySelector<HTMLDivElement>("#ncm-bcols")!;
  const sCols = wrap.querySelector<HTMLDivElement>("#ncm-scols")!;
  const statusEl = wrap.querySelector<HTMLDivElement>("#ncm-status")!;

  const setStatus = (text: string, ok: boolean) => {
    statusEl.style.color = ok ? "#4ADE80" : "#FCA5A5";
    statusEl.textContent = text;
  };

  const repaint = () => {
    const g = cv.getContext("2d");
    const atlas = markAtlas(repaint);
    if (!g) return;
    g.clearRect(0, 0, cv.width, cv.height);
    if (!atlas) return;
    drawClanMark(g, encodeClanMark(parts), 8, 8, cv.width - 16, atlas);
  };

  const syncSwatches = (box: HTMLElement, selectedIdx: number) => {
    Array.from(box.children).forEach((el, idx) => {
      const active = idx + 1 === selectedIdx;
      (el as HTMLElement).style.borderColor = active ? "#22D3EE" : "rgba(255,255,255,0.22)";
      (el as HTMLElement).style.boxShadow = active ? "0 0 0 2px rgba(34,211,238,0.45)" : "none";
    });
  };

  const buildPalette = (box: HTMLElement, field: "backColor" | "shapeColor") => {
    for (let k = 1; k <= CLAN_MARK_COLOR_COUNT; k++) {
      const c = CLAN_MARK_USER_COLORS[k];
      const sw = document.createElement("button");
      sw.type = "button";
      sw.style.cssText = `width:36px;height:36px;border-radius:7px;border:2px solid rgba(255,255,255,0.22);background:rgb(${c[0]},${c[1]},${c[2]});cursor:pointer;`;
      sw.ariaLabel = `Warna ${k}`;
      sw.onclick = () => {
        parts[field] = k;
        syncSwatches(box, k);
        statusEl.textContent = "";
        repaint();
      };
      box.appendChild(sw);
    }
    syncSwatches(box, parts[field]);
  };
  buildPalette(bCols, "backColor");
  buildPalette(sCols, "shapeColor");

  const stepField = (field: "backImage" | "shapeImage", max: number, delta: number, inp: HTMLInputElement) => {
    const next = ((parts[field] - 1 + delta + max) % max) + 1;
    parts[field] = next;
    inp.value = String(next);
    statusEl.textContent = "";
    repaint();
  };

  backInp.onkeydown = (e) => e.stopPropagation();
  shapeInp.onkeydown = (e) => e.stopPropagation();
  backInp.oninput = () => {
    parts.backImage = Math.max(1, Math.min(CLAN_MARK_BACK_IMAGE_COUNT, Math.trunc(Number(backInp.value) || 1)));
    statusEl.textContent = "";
    repaint();
  };
  shapeInp.oninput = () => {
    parts.shapeImage = Math.max(1, Math.min(CLAN_MARK_SHAPE_IMAGE_COUNT, Math.trunc(Number(shapeInp.value) || 1)));
    statusEl.textContent = "";
    repaint();
  };
  wrap.querySelector<HTMLButtonElement>("#ncm-bprev")!.onclick = () => stepField("backImage", CLAN_MARK_BACK_IMAGE_COUNT, -1, backInp);
  wrap.querySelector<HTMLButtonElement>("#ncm-bnext")!.onclick = () => stepField("backImage", CLAN_MARK_BACK_IMAGE_COUNT, 1, backInp);
  wrap.querySelector<HTMLButtonElement>("#ncm-sprev")!.onclick = () => stepField("shapeImage", CLAN_MARK_SHAPE_IMAGE_COUNT, -1, shapeInp);
  wrap.querySelector<HTMLButtonElement>("#ncm-snext")!.onclick = () => stepField("shapeImage", CLAN_MARK_SHAPE_IMAGE_COUNT, 1, shapeInp);

  wrap.querySelector<HTMLButtonElement>("#ncm-rand")!.onclick = () => {
    const r = randomMarkParts();
    Object.assign(parts, r);
    backInp.value = String(parts.backImage);
    shapeInp.value = String(parts.shapeImage);
    syncSwatches(bCols, parts.backColor);
    syncSwatches(sCols, parts.shapeColor);
    statusEl.textContent = "";
    repaint();
  };

  const checkBtn = wrap.querySelector<HTMLButtonElement>("#ncm-check")!;
  checkBtn.onclick = async () => {
    if (!ctl.clanNet) return;
    checkBtn.disabled = true;
    try {
      const r = await ctl.clanNet.checkMark(encodeClanMark(parts));
      setStatus(r.ok ? "Emblem tersedia dan siap digunakan!" : "Emblem ini sudah dipakai klan lain, silakan ubah kombinasi.", r.ok);
    } catch {
      setStatus("Gagal memeriksa ketersediaan emblem ke server.", false);
    } finally {
      checkBtn.disabled = false;
    }
  };

  repaint();
  host.appendChild(wrap);
  return { getLogo: () => encodeClanMark(parts), setStatus };
}

const SVG_SHIELD = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>`;
const SVG_USERS = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/></svg>`;
const SVG_BAR = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="20" x2="18" y2="10"/><line x1="12" y1="20" x2="12" y2="4"/><line x1="6" y1="20" x2="6" y2="14"/></svg>`;
const SVG_RANK = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9H4.5a2.5 2.5 0 0 1 0-5H6"/><path d="M18 9h1.5a2.5 2.5 0 0 0 0-5H18"/><path d="M4 22h16"/><path d="M10 14.66V17c0 .55-.47.98-.97 1.21C7.85 18.75 7 20.24 7 22"/><path d="M14 14.66V17c0 .55.47.98.97 1.21C16.15 18.75 17 20.24 17 22"/><path d="M18 2H6v7a6 6 0 0 0 12 0V2Z"/></svg>`;
const SVG_COG = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.78 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>`;
const SVG_CHAT = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>`;

export function renderClanView(container: HTMLElement, ctl: Lobby2017, st: ClanViewState): void {
  ensureClanLoaded(ctl, st);

  const inClan = st.clanId > 0 && st.access > 0;
  const pendingClanId = st.clanId > 0 && st.access === 0 ? st.clanId : 0;

  const panel = document.createElement("div");
  panel.className = "neon-panel neon-scroll-panel neon-pbth-panel";

  const head = document.createElement("div");
  head.className = "neon-pbth-head";
  head.innerHTML = `
    <div style="display:flex;align-items:center;gap:12px;">
      <button type="button" class="neon-btn neon-btn-sm" id="ncl-back">&lsaquo; Kembali</button>
      <div class="neon-pbth-crumb"><span>Klan</span></div>
    </div>
    <div style="display:flex;gap:8px;align-items:center;">
      ${inClan && canManage(st.access) ? `<button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="ncl-invite-top">+ Undang Pemain</button>` : ""}
      <button type="button" class="neon-btn neon-btn-sm" id="ncl-refresh">&orarr; Muat Ulang</button>
    </div>`;
  head.querySelector<HTMLButtonElement>("#ncl-back")!.onclick = () => ctl.closeMenu();
  head.querySelector<HTMLButtonElement>("#ncl-refresh")!.onclick = () => {
    st.loaded = false;
    st.requestsLoaded = false;
    ctl.draw();
  };
  head.querySelector<HTMLButtonElement>("#ncl-invite-top")?.addEventListener("click", () => {
    st.inviteModalOpen = true;
    ctl.draw();
  });
  panel.appendChild(head);

  if (st.loading && !st.loaded) {
    const ld = document.createElement("div");
    ld.style.cssText = "padding:36px;text-align:center;color:var(--neon-muted);font-size:14px;";
    ld.textContent = "Memuat data klan...";
    panel.appendChild(ld);
    container.appendChild(panel);
    return;
  }

  if (inClan && st.detail) {
    const d = st.detail;
    const myNick = ctl.chrome().nickname;
    const ownerRole = isLeader(st.access) || myNick === d.ownerNick;
    const staffRole = canManage(st.access) || ownerRole;

    const shell = document.createElement("div");
    shell.className = "neon-pbth-shell";

    const side = document.createElement("aside");
    side.className = "neon-pbth-side";
    const nav = document.createElement("div");
    nav.className = "neon-pbth-nav";
    const reqBadge = staffRole && st.requests.length > 0
      ? ` <span style="margin-left:auto;padding:1px 7px;border-radius:999px;background:#EF4444;color:#fff;font-size:11px;font-weight:800;">${st.requests.length}</span>`
      : "";
    const tabs: [ClanTab, string, string, string][] = [
      ["info", SVG_SHIELD, "Info klan", ""],
      ["members", SVG_USERS, `Anggota (${st.members.length || d.members})`, ""],
      ["stats", SVG_BAR, "Statistik klan", ""],
      ["search", SVG_RANK, "Direktori klan", ""],
      ["manage", SVG_COG, staffRole ? "Kelola klan" : "Keanggotaan", reqBadge],
      ["chat", SVG_CHAT, "Chat klan", ""],
    ];
    for (const [key, svg, lbl, badge] of tabs) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `neon-pbth-nav-btn ${st.tab === key ? "active" : ""}`;
      b.innerHTML = `${svg}<span>${esc(lbl)}</span>${badge}`;
      b.onclick = () => {
        st.tab = key;
        st.editingField = null;
        if (key === "search" && !st.list.length && ctl.clanNet) {
          void fetchClanDirectoryAll(ctl).then((rows) => { st.list = rows; ctl.draw(); });
        } else if (key === "manage" && staffRole && !st.requestsLoaded && ctl.clanNet) {
          st.requestsLoaded = true;
          void fetchAllRequests(ctl).then((reqs) => { st.requests = reqs; ctl.draw(); });
        } else {
          ctl.draw();
        }
      };
      nav.appendChild(b);
    }
    side.appendChild(nav);

    const body = document.createElement("div");
    body.className = "neon-pbth-body";

    if (st.tab === "info") {
      const hero = document.createElement("div");
      hero.className = "neon-clan-hero";
      const nameColorCss = d.nameColor > 0 ? nickCss(d.nameColor) : "#FFFFFF";
      const nextStepExp = Math.max(25000, (d.rank + 1) * 25000);
      const expPct = Math.min(100, Math.round(((d.exp % nextStepExp) / nextStepExp) * 100));
      hero.innerHTML = `
        <div style="display:flex;align-items:center;gap:16px;min-width:0;flex:1;">
          <div id="ncl-hero-logo" class="neon-clan-logo-box"></div>
          <div style="min-width:0;flex:1;">
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
              <div style="font-size:22px;font-weight:900;color:${nameColorCss};">${esc(d.name)}</div>
              <span style="padding:2px 8px;border-radius:999px;background:rgba(34,211,238,0.14);border:1px solid rgba(34,211,238,0.38);color:var(--neon-cyan);font-size:12px;font-weight:800;">Lv.${String(d.rank).padStart(2, "0")}</span>
            </div>
            <div style="font-size:13.5px;color:#CBD5E1;display:flex;align-items:center;gap:6px;margin-top:3px;flex-wrap:wrap;">
              ${rankIconHtml(d.ownerRank, 16)}
              <span>Ketua: <strong style="color:${d.ownerNickColor > 0 ? nickCss(d.ownerNickColor) : "#fff"};">${esc(d.ownerNick)}</strong></span>
              <span style="color:var(--neon-dim);">&middot;</span>
              <span style="color:var(--neon-muted);" class="neon-num">Berdiri ${esc(clanDate(d.createDate))}</span>
            </div>
            <div style="margin-top:8px;max-width:320px;">
              <div style="display:flex;justify-content:space-between;font-size:11.5px;color:var(--neon-muted);margin-bottom:3px;">
                <span>Progres EXP Klan</span>
                <span class="neon-num">${fmtInt(d.exp)} EXP</span>
              </div>
              <div style="height:6px;border-radius:999px;background:rgba(255,255,255,0.09);overflow:hidden;">
                <div style="height:100%;width:${expPct}%;background:linear-gradient(90deg,#06b6d4,#38bdf8);"></div>
              </div>
            </div>
          </div>
        </div>
        <div class="neon-clan-metrics">
          <div class="neon-clan-metric-tile"><span>Anggota</span><strong class="neon-num">${d.members}/${d.maxPlayers}</strong></div>
          <div class="neon-clan-metric-tile"><span>Poin klan</span><strong class="neon-num" style="color:var(--neon-cyan);">${fmtInt(d.points)}</strong></div>
          <div class="neon-clan-metric-tile"><span>Menang / Kalah</span><strong class="neon-num">${d.wins}W / ${d.loses}L</strong></div>
          <div class="neon-clan-metric-tile"><span>Syarat Gabung</span><strong style="font-size:13px;">${d.rankLimit > 0 ? `Min. Rank ${d.rankLimit}` : "Terbuka"}</strong></div>
        </div>`;
      paintClanMarkEl(hero.querySelector<HTMLElement>("#ncl-hero-logo")!, d.logo, 68, () => ctl.draw());
      body.appendChild(hero);

      const renderTextBlock = (field: "notice" | "intro", title: string, value: string, emptyHint: string) => {
        const sec = document.createElement("div");
        sec.className = "neon-clan-text-box";
        const isEditing = st.editingField === field;
        sec.innerHTML = `
          <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;margin-bottom:8px;">
            <span style="font-size:14px;font-weight:800;color:var(--neon-cyan);">${esc(title)}</span>
            ${staffRole && !isEditing ? `<button type="button" class="neon-btn neon-btn-sm" data-edit="${field}">Ubah</button>` : ""}
          </div>
          ${isEditing
            ? `<div style="display:flex;flex-direction:column;gap:8px;">
                 <label class="neon-label" for="ncl-edit-ta">${esc(title)} (Maks 250 karakter)</label>
                 <textarea class="neon-textarea" id="ncl-edit-ta" maxlength="250" rows="3">${esc(st.editDraft)}</textarea>
                 <div style="display:flex;gap:8px;justify-content:flex-end;">
                   <button type="button" class="neon-btn neon-btn-sm" id="ncl-edit-cancel">Batal</button>
                   <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" id="ncl-edit-save" ${st.savingText ? "disabled" : ""}>${st.savingText ? "Menyimpan..." : "Simpan Perubahan"}</button>
                 </div>
               </div>`
            : `<div style="padding:12px 14px;border-radius:6px;background:rgba(7,12,16,0.58);border:1px solid var(--neon-border);color:#E2E8F0;font-size:14px;line-height:1.5;min-height:48px;white-space:pre-wrap;">${esc(value || emptyHint)}</div>`}`;

        sec.querySelector<HTMLButtonElement>("[data-edit]")?.addEventListener("click", () => {
          st.editingField = field;
          st.editDraft = value || "";
          ctl.draw();
        });
        if (isEditing) {
          const ta = sec.querySelector<HTMLTextAreaElement>("#ncl-edit-ta")!;
          ta.oninput = () => { st.editDraft = ta.value; };
          ta.onkeydown = (e) => e.stopPropagation();
          sec.querySelector<HTMLButtonElement>("#ncl-edit-cancel")!.onclick = () => {
            st.editingField = null;
            ctl.draw();
          };
          sec.querySelector<HTMLButtonElement>("#ncl-edit-save")!.onclick = () => {
            if (!ctl.clanNet || st.savingText) return;
            st.savingText = true;
            ctl.draw();
            const txt = st.editDraft.trim();
            const req = field === "notice" ? ctl.clanNet.replaceNotice(txt) : ctl.clanNet.replaceIntro(txt);
            void req.then((r) => {
              st.savingText = false;
              if (r.ok) {
                if (field === "notice") d.news = txt;
                else d.info = txt;
                st.editingField = null;
                ctl.say(`${title} berhasil diperbarui.`, true);
              } else {
                ctl.say(`Gagal memperbarui ${title.toLowerCase()}.`, true);
              }
              ctl.draw();
            });
          };
        }
        body.appendChild(sec);
      };

      renderTextBlock("notice", "Pengumuman Klan", d.news, "Belum ada pengumuman klan.");
      renderTextBlock("intro", "Deskripsi & Perkenalan Klan", d.info, "Bermain tim, solid, dan sportif.");
    } else if (st.tab === "members") {
      renderMembersTab(body, ctl, st, ownerRole, staffRole);
    } else if (st.tab === "stats") {
      const wr = d.matches > 0 ? Math.round((d.wins / d.matches) * 100) : 0;
      const statsWrap = document.createElement("div");
      statsWrap.style.cssText = "display:grid;grid-template-columns:repeat(auto-fit,minmax(170px,1fr));gap:12px;";
      const cards: [string, string, string][] = [
        ["Peringkat Klan", d.clanRank > 0 ? `#${fmtInt(d.clanRank)}` : "Aktif", "var(--neon-gold)"],
        ["Level Klan", `Lv.${String(d.rank).padStart(2, "0")}`, "var(--neon-cyan)"],
        ["Total Pertandingan", fmtInt(d.matches), "#fff"],
        ["Menang / Kalah", `${fmtInt(d.wins)} / ${fmtInt(d.loses)}`, "#4ADE80"],
        ["Rasio Menang", `${wr}%`, "var(--neon-cyan)"],
        ["Poin Klan", fmtInt(d.points), "var(--neon-gold)"],
        ["Total EXP Klan", fmtInt(d.exp), "#fff"],
        ["Kapasitas Anggota", `${d.members} / ${d.maxPlayers}`, "#fff"],
      ];
      statsWrap.innerHTML = cards.map(([lbl, val, col]) => `
        <div class="neon-clan-text-box" style="text-align:center;padding:16px;">
          <div style="font-size:12.5px;color:var(--neon-muted);font-weight:700;">${lbl}</div>
          <div class="neon-num" style="font-size:24px;font-weight:900;color:${col};margin-top:6px;">${val}</div>
        </div>`).join("");
      body.appendChild(statsWrap);
    } else if (st.tab === "search") {
      renderClanDirectory(body, ctl, st, false);
    } else if (st.tab === "manage") {
      renderManageTab(body, ctl, st, d, ownerRole, staffRole);
    } else if (st.tab === "chat") {
      renderClanChatTab(body, ctl, st);
    }

    shell.append(side, body);
    panel.appendChild(shell);
  } else {
    // Outside-clan view (including pending applicant banner!)
    const minRank = st.condition?.minRank ?? 15;
    const minGold = st.condition?.minGold ?? 25000;
    const prof = ctl.session?.player.state.profile;
    const myRank = prof?.rank ?? 0;
    const myGold = prof?.gold ?? 0;
    const rankMet = myRank >= minRank;
    const goldMet = myGold >= minGold;

    if (pendingClanId > 0) {
      const pendName = st.pendingSimple?.name || st.list.find((x) => x.id === pendingClanId)?.name || `Klan #${pendingClanId}`;
      const pendLogo = st.pendingSimple?.logo ?? st.list.find((x) => x.id === pendingClanId)?.logo ?? CLAN_MARK_DEFAULT;
      const pendBanner = document.createElement("div");
      pendBanner.className = "neon-clan-text-box";
      pendBanner.style.cssText += "margin-bottom:12px;border-color:rgba(250,204,21,0.45);background:rgba(250,204,21,0.08);display:flex;align-items:center;justify-content:space-between;gap:14px;flex-wrap:wrap;";
      pendBanner.innerHTML = `
        <div style="display:flex;align-items:center;gap:12px;min-width:0;">
          <div id="ncl-pend-logo"></div>
          <div>
            <div style="font-size:14.5px;font-weight:900;color:#FACC15;">Pendaftaran Menunggu Persetujuan</div>
            <div style="font-size:13.5px;color:#F1F5F9;margin-top:2px;">Kamu sedang mengajukan gabung ke <strong>${esc(pendName)}</strong>. Batalkan jika ingin mendaftar ke klan lain atau membuat klan baru.</div>
          </div>
        </div>
        <button type="button" class="neon-btn neon-btn-danger neon-btn-sm" id="ncl-cancel-join" style="min-height:42px;">Batalkan Pendaftaran</button>`;
      paintClanMarkEl(pendBanner.querySelector<HTMLElement>("#ncl-pend-logo")!, pendLogo, 44, () => ctl.draw());
      pendBanner.querySelector<HTMLButtonElement>("#ncl-cancel-join")!.onclick = async () => {
        if (!ctl.clanNet) return;
        const r = await ctl.clanNet.cancelJoin();
        if (r.ok) {
          st.clanId = 0;
          st.pendingSimple = null;
          ctl.say("Pendaftaran klan berhasil dibatalkan.", true);
        } else {
          ctl.say(clanErrorMessage("pembatalan pendaftaran", r.err), true);
        }
        ctl.draw();
      };
      panel.appendChild(pendBanner);
    }

    const layout = document.createElement("div");
    layout.className = "neon-clan-outside-grid";

    const left = document.createElement("div");
    left.className = "neon-clan-text-box";
    left.style.alignSelf = "start";
    left.innerHTML = `
      <div style="display:flex;align-items:center;gap:12px;margin-bottom:12px;">
        <div id="ncl-noclan-ico"></div>
        <div>
          <div style="font-size:17px;font-weight:900;color:#fff;">Buat atau Gabung Klan</div>
          <div style="font-size:12.5px;color:var(--neon-muted);">Bangun skuad kompetitifmu sendiri</div>
        </div>
      </div>
      <div style="font-size:13.5px;color:#CBD5E1;line-height:1.5;margin-bottom:12px;">
        Pilih salah satu klan di tabel kanan untuk melihat detail &amp; mendaftar, atau dirikan klan baru lengkap dengan emblem kustom.
      </div>
      <div style="display:flex;flex-direction:column;gap:6px;margin-bottom:14px;font-size:13px;">
        <div class="neon-req-chip ${rankMet ? "met" : "unmet"}">
          <span>${rankMet ? "✓" : "✕"} Minimal Pangkat: <strong>${esc(rankDisplay(minRank))} (Rank ${minRank})</strong></span>
        </div>
        <div class="neon-req-chip ${goldMet ? "met" : "unmet"}">
          <span>${goldMet ? "✓" : "✕"} Biaya Pembuatan: <strong class="neon-num">${fmtInt(minGold)} Gold</strong></span>
        </div>
      </div>
      <button type="button" class="neon-btn neon-btn-primary" id="ncl-open-create" style="width:100%;min-height:44px;" ${pendingClanId > 0 ? "disabled" : ""}>+ Buat Klan Baru</button>
      ${pendingClanId > 0 ? `<div style="font-size:12px;color:#FACC15;margin-top:8px;">Batalkan pendaftaran aktif terlebih dahulu untuk membuat klan baru.</div>` : ""}`;
    paintClanMarkEl(left.querySelector<HTMLElement>("#ncl-noclan-ico")!, null, 48);
    left.querySelector<HTMLButtonElement>("#ncl-open-create")!.onclick = () => {
      st.createParts = randomMarkParts();
      st.createOpen = true;
      ctl.draw();
    };

    const right = document.createElement("div");
    right.style.cssText = "display:flex;flex-direction:column;gap:10px;min-height:0;";
    renderClanDirectory(right, ctl, st, pendingClanId === 0);

    layout.append(left, right);
    panel.appendChild(layout);
  }

  container.appendChild(panel);
  renderClanModals(container, ctl, st);
}

function renderMembersTab(
  body: HTMLElement,
  ctl: Lobby2017,
  st: ClanViewState,
  ownerRole: boolean,
  staffRole: boolean,
): void {
  const topBar = document.createElement("div");
  topBar.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;margin-bottom:10px;";
  const searchWrap = document.createElement("div");
  searchWrap.className = "neon-search-wrap";
  searchWrap.style.cssText = "flex:1;min-width:200px;max-width:360px;";
  searchWrap.innerHTML = `<span class="neon-search-ico">🔍</span>`;
  const sInp = document.createElement("input");
  sInp.type = "text";
  sInp.className = "neon-input";
  sInp.ariaLabel = "Cari anggota klan";
  sInp.placeholder = "Cari nama anggota...";
  sInp.value = st.memberSearch;
  sInp.onkeydown = (e) => e.stopPropagation();
  searchWrap.appendChild(sInp);

  const countInfo = document.createElement("div");
  countInfo.style.cssText = "font-size:13px;color:var(--neon-muted);font-weight:700;";
  topBar.append(searchWrap, countInfo);
  body.appendChild(topBar);

  const tblWrap = document.createElement("div");
  tblWrap.className = "neon-table-scroll";
  const tbl = document.createElement("table");
  tbl.className = "neon-table";
  tbl.innerHTML = `<thead><tr>
    <th>#</th>
    <th>Anggota</th>
    <th>Pangkat</th>
    <th>Jabatan</th>
    <th>Tgl Gabung</th>
    <th>Status</th>
    ${staffRole ? `<th class="num">Tindakan</th>` : ""}
  </tr></thead>`;
  const tb = document.createElement("tbody");
  tbl.appendChild(tb);
  tblWrap.appendChild(tbl);
  body.appendChild(tblWrap);

  const myNick = ctl.chrome().nickname;

  const paintRows = () => {
    const q = st.memberSearch.trim().toLowerCase();
    const sorted = [...st.members]
      .filter((m) => !q || m.nick.toLowerCase().includes(q))
      .sort((a, b) => {
        if (a.access !== b.access) return a.access - b.access;
        const aOn = a.status.state !== CLAN_STATE.OFFLINE ? 0 : 1;
        const bOn = b.status.state !== CLAN_STATE.OFFLINE ? 0 : 1;
        if (aOn !== bOn) return aOn - bOn;
        if (b.rank !== a.rank) return b.rank - a.rank;
        return a.nick.localeCompare(b.nick, "id");
      });

    countInfo.textContent = `Menampilkan ${sorted.length} dari ${st.members.length} anggota`;
    tb.innerHTML = "";
    if (!sorted.length) {
      tb.innerHTML = `<tr><td colspan="${staffRole ? 7 : 6}" style="text-align:center;color:var(--neon-muted);padding:24px;">Tidak ada anggota yang cocok.</td></tr>`;
      return;
    }

    sorted.forEach((m, i) => {
      const tr = document.createElement("tr");
      const isMe = m.nick === myNick;
      const targetIsOwner = m.access === 1;
      const targetIsStaff = m.access === 2;
      const canKick = !isMe && !targetIsOwner && (ownerRole || (staffRole && !targetIsStaff));
      const canPromote = ownerRole && !isMe && m.access === 3;
      const canDemote = ownerRole && !isMe && m.access === 2;
      const canHandMaster = ownerRole && !isMe && !targetIsOwner;

      const actionsHtml = staffRole
        ? `<td class="num">
             <div style="display:inline-flex;gap:6px;flex-wrap:wrap;justify-content:flex-end;">
               ${canPromote ? `<button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" data-act="staff">Angkat Staff</button>` : ""}
               ${canDemote ? `<button type="button" class="neon-btn neon-btn-sm" data-act="regular">Turunkan</button>` : ""}
               ${canHandMaster ? `<button type="button" class="neon-btn neon-btn-sm" data-act="master" style="border-color:rgba(250,204,21,0.45);color:#FACC15;">Jadikan Ketua</button>` : ""}
               ${canKick ? `<button type="button" class="neon-btn neon-btn-danger neon-btn-sm" data-act="kick">Keluarkan</button>` : ""}
             </div>
           </td>`
        : "";

      tr.innerHTML = `
        <td class="neon-num">${i + 1}</td>
        <td><strong style="color:${m.nickColor > 0 ? nickCss(m.nickColor) : "#fff"};">${esc(m.nick)}</strong>${isMe ? ` <span style="font-size:11px;color:var(--neon-cyan);">(Kamu)</span>` : ""}</td>
        <td><span style="display:inline-flex;align-items:center;gap:6px;">${rankIconHtml(m.rank, 18)}<span>${esc(rankDisplay(m.rank))}</span></span></td>
        <td>${roleBadge(m.access)}</td>
        <td class="neon-num" style="color:var(--neon-muted);">${esc(clanDate(m.joinDate))}</td>
        <td>${statusBadge(m.status)}</td>
        ${actionsHtml}`;

      tr.querySelector<HTMLButtonElement>('[data-act="staff"]')?.addEventListener("click", async () => {
        if (!ctl.clanNet) return;
        const r = await ctl.clanNet.commissionStaff([m.playerId]);
        if (r.ok && r.data && r.data.count > 0) {
          m.access = 2;
          ctl.say(`${m.nick} diangkat menjadi Staff Klan.`, true);
          paintRows();
        } else {
          ctl.say(clanErrorMessage("pengangkatan staff", r.err), true);
        }
      });

      tr.querySelector<HTMLButtonElement>('[data-act="regular"]')?.addEventListener("click", async () => {
        if (!ctl.clanNet) return;
        const r = await ctl.clanNet.commissionRegular([m.playerId]);
        if (r.ok && r.data && r.data.count > 0) {
          m.access = 3;
          ctl.say(`${m.nick} diturunkan menjadi Anggota biasa.`, true);
          paintRows();
        } else {
          ctl.say(clanErrorMessage("penurunan jabatan", r.err), true);
        }
      });

      tr.querySelector<HTMLButtonElement>('[data-act="master"]')?.addEventListener("click", () => {
        st.confirmModal = {
          title: "Serahkan Jabatan Ketua Klan",
          body: `Yakin ingin menyerahkan kepemimpinan klan kepada "${m.nick}"? Setelah diserahkan, jabatanmu akan berubah menjadi Staff.`,
          confirmLabel: "Ya, Serahkan Ketua",
          onConfirm: async () => {
            if (!ctl.clanNet) return;
            const r = await ctl.clanNet.commissionMaster(m.playerId);
            if (r.ok) {
              st.loaded = false;
              ctl.say(`Kepemimpinan klan berhasil diserahkan kepada ${m.nick}.`, true);
            } else {
              ctl.say(clanErrorMessage("penyerahan ketua", r.err), true);
            }
            ctl.draw();
          },
        };
        ctl.draw();
      });

      tr.querySelector<HTMLButtonElement>('[data-act="kick"]')?.addEventListener("click", () => {
        st.confirmModal = {
          title: "Keluarkan Anggota Klan",
          body: `Keluarkan "${m.nick}" dari klan?`,
          confirmLabel: "Keluarkan",
          danger: true,
          onConfirm: async () => {
            if (!ctl.clanNet) return;
            const r = await ctl.clanNet.deport([m.playerId]);
            if (r.ok && r.data && r.data.count > 0) {
              st.loaded = false;
              ctl.say(`${m.nick} telah dikeluarkan dari klan.`, true);
            } else {
              ctl.say(clanErrorMessage("pengeluaran anggota", r.err), true);
            }
            ctl.draw();
          },
        };
        ctl.draw();
      });

      tb.appendChild(tr);
    });
  };

  sInp.oninput = () => {
    st.memberSearch = sInp.value;
    paintRows();
  };
  paintRows();
}

function renderManageTab(
  body: HTMLElement,
  ctl: Lobby2017,
  st: ClanViewState,
  d: ClanDetail,
  ownerRole: boolean,
  staffRole: boolean,
): void {
  const mBox = document.createElement("div");
  mBox.style.cssText = "display:flex;flex-direction:column;gap:14px;";

  if (staffRole) {
    const reqCard = document.createElement("div");
    reqCard.className = "neon-clan-text-box";
    reqCard.innerHTML = `
      <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap;margin-bottom:10px;">
        <div>
          <strong style="font-size:15px;color:#fff;">Permintaan Gabung Masuk (${st.requests.length})</strong>
          <div style="font-size:12.5px;color:var(--neon-muted);">Terima atau tolak pemain yang mendaftar ke klan</div>
        </div>
        <div style="display:flex;gap:8px;">
          ${st.requests.length > 1 ? `<button type="button" class="neon-btn neon-btn-primary neon-btn-sm" id="ncl-req-accept-all">Terima Semua (${st.requests.length})</button>` : ""}
          <button type="button" class="neon-btn neon-btn-sm" id="ncl-req-reload">&orarr; Muat Ulang</button>
        </div>
      </div>`;
    reqCard.querySelector<HTMLButtonElement>("#ncl-req-reload")!.onclick = () => {
      void fetchAllRequests(ctl).then((reqs) => { st.requests = reqs; st.requestsLoaded = true; ctl.draw(); });
    };
    reqCard.querySelector<HTMLButtonElement>("#ncl-req-accept-all")?.addEventListener("click", async () => {
      if (!ctl.clanNet || !st.requests.length) return;
      const r = await ctl.clanNet.accept(st.requests.map((q) => q.playerId));
      if (r.ok) ctl.say(`${r.data?.count ?? st.requests.length} anggota baru diterima!`, true);
      st.loaded = false;
      st.requestsLoaded = false;
      ctl.draw();
    });

    if (!st.requests.length) {
      const empty = document.createElement("div");
      empty.style.cssText = "font-size:13.5px;color:var(--neon-muted);padding:12px 0;";
      empty.textContent = "Tidak ada permintaan gabung yang sedang menunggu.";
      reqCard.appendChild(empty);
    } else {
      for (const req of st.requests) {
        const kdDenom = req.kills + req.deaths;
        const kdPct = kdDenom > 0 ? Math.round((req.kills / kdDenom) * 100) : 0;
        const row = document.createElement("div");
        row.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:12px;padding:10px 12px;border-radius:7px;background:rgba(7,12,16,0.58);border:1px solid var(--neon-border);margin-top:8px;flex-wrap:wrap;";
        row.innerHTML = `
          <div style="display:flex;align-items:center;gap:10px;min-width:0;flex:1;">
            ${rankIconHtml(req.rank, 20)}
            <div style="min-width:0;">
              <div style="font-size:14px;font-weight:800;color:${req.nickColor > 0 ? nickCss(req.nickColor) : "#fff"};">
                ${esc(req.nick)}
                <span style="font-size:12px;font-weight:600;color:var(--neon-muted);margin-left:6px;" class="neon-num">Match ${fmtInt(req.matches)} &middot; K/D ${kdPct}% &middot; ${esc(clanDate(req.inviteDate))}</span>
              </div>
              <div style="font-size:13px;color:#CBD5E1;margin-top:2px;">"${esc(req.text || "Ingin bergabung ke klan.")}"</div>
            </div>
          </div>
          <div style="display:flex;gap:8px;flex-shrink:0;">
            <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" data-acc="1">Terima</button>
            <button type="button" class="neon-btn neon-btn-danger neon-btn-sm" data-acc="0">Tolak</button>
          </div>`;
        row.querySelector<HTMLButtonElement>('[data-acc="1"]')!.onclick = async () => {
          if (!ctl.clanNet) return;
          const r = await ctl.clanNet.accept([req.playerId]);
          if (r.ok && r.data && r.data.count > 0) ctl.say(`${req.nick} resmi diterima ke klan!`, true);
          else ctl.say(clanErrorMessage("penerimaan anggota", r.err), true);
          st.loaded = false;
          st.requestsLoaded = false;
          ctl.draw();
        };
        row.querySelector<HTMLButtonElement>('[data-acc="0"]')!.onclick = async () => {
          if (!ctl.clanNet) return;
          const r = await ctl.clanNet.deny([req.playerId]);
          if (r.ok) ctl.say(`Pendaftaran ${req.nick} ditolak.`, true);
          st.requests = st.requests.filter((x) => x.playerId !== req.playerId);
          ctl.draw();
        };
        reqCard.appendChild(row);
      }
    }
    mBox.appendChild(reqCard);
  }

  if (ownerRole) {
    const hasMarkCoupon = ctl.session ? !!clanMarkItem(ctl.session) : false;
    const emblemCard = document.createElement("div");
    emblemCard.className = "neon-clan-text-box";
    emblemCard.innerHTML = `
      <div style="display:flex;align-items:center;justify-content:space-between;gap:14px;flex-wrap:wrap;">
        <div style="display:flex;align-items:center;gap:12px;">
          <div id="ncl-mg-logo"></div>
          <div>
            <div style="font-size:15px;font-weight:800;color:#fff;">Identitas &amp; Emblem Klan</div>
            <div style="font-size:12.5px;color:var(--neon-muted);">
              ${hasMarkCoupon ? "Kupon Ganti Emblem tersedia di inventori dan siap dipakai." : "Pratinjau & ganti emblem 2-lapis klan (memerlukan kupon Change Clan Mark di Toko)."}
            </div>
          </div>
        </div>
        <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="ncl-open-mark" style="min-height:40px;">Ubah Emblem Klan</button>
      </div>`;
    paintClanMarkEl(emblemCard.querySelector<HTMLElement>("#ncl-mg-logo")!, d.logo, 48, () => ctl.draw());
    emblemCard.querySelector<HTMLButtonElement>("#ncl-open-mark")!.onclick = () => {
      st.markParts = decodeClanMark(d.logo) ?? { ...MARK_DEFAULT };
      st.markModalOpen = true;
      ctl.draw();
    };
    mBox.appendChild(emblemCard);

    const rulesCard = document.createElement("div");
    rulesCard.className = "neon-clan-text-box";
    let rankOpts = "";
    for (let r = 0; r <= 50; r++) {
      rankOpts += `<option value="${r}" ${d.rankLimit === r ? "selected" : ""}>Rank ${r} &mdash; ${esc(rankDisplay(r))}</option>`;
    }
    rulesCard.innerHTML = `
      <div style="font-size:15px;font-weight:800;color:#fff;margin-bottom:4px;">Syarat Pendaftaran Anggota</div>
      <div style="font-size:12.5px;color:var(--neon-muted);margin-bottom:12px;">Atur batas pangkat minimum pemain yang dapat mengajukan pendaftaran ke klan.</div>
      <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:12px;align-items:end;">
        <div>
          <label class="neon-label" for="ncl-rule-rank" style="display:block;margin-bottom:6px;">Batas Pangkat Minimum</label>
          <select id="ncl-rule-rank" class="neon-input" style="min-height:42px;">${rankOpts}</select>
        </div>
        <div>
          <label class="neon-label" for="ncl-rule-perm" style="display:block;margin-bottom:6px;">Status Rekrutmen</label>
          <select id="ncl-rule-perm" class="neon-input" style="min-height:42px;">
            <option value="0" ${d.joinPermission === 0 ? "selected" : ""}>Terbuka untuk Pendaftaran</option>
            <option value="1" ${d.joinPermission !== 0 ? "selected" : ""}>Selektif / Khusus Undangan</option>
          </select>
        </div>
        <div style="display:flex;justify-content:flex-end;">
          <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" id="ncl-rule-save" style="min-height:42px;" ${st.savingRules ? "disabled" : ""}>Simpan Aturan</button>
        </div>
      </div>`;
    rulesCard.querySelector<HTMLButtonElement>("#ncl-rule-save")!.onclick = async () => {
      if (!ctl.clanNet || st.savingRules) return;
      const rankLimit = Number(rulesCard.querySelector<HTMLSelectElement>("#ncl-rule-rank")!.value) || 0;
      const join = Number(rulesCard.querySelector<HTMLSelectElement>("#ncl-rule-perm")!.value) || 0;
      st.savingRules = true;
      ctl.draw();
      const r = await ctl.clanNet.replaceManagement({
        authority: d.authority,
        rankLimit,
        maxAge: d.maxAge,
        minAge: d.minAge,
        join,
      });
      st.savingRules = false;
      if (r.ok) {
        d.rankLimit = rankLimit;
        d.joinPermission = join;
        ctl.say("Aturan pendaftaran klan berhasil disimpan.", true);
      } else {
        ctl.say(clanErrorMessage("penyimpanan aturan", r.err), true);
      }
      ctl.draw();
    };
    mBox.appendChild(rulesCard);

    const noteCard = document.createElement("div");
    noteCard.className = "neon-clan-text-box";
    noteCard.innerHTML = `
      <div style="font-size:15px;font-weight:800;color:#fff;margin-bottom:4px;">Kirim Pesan Kotak Surat Anggota</div>
      <div style="font-size:12.5px;color:var(--neon-muted);margin-bottom:10px;">Kirim pengumuman langsung ke kotak pesan seluruh anggota klan (maks 120 karakter).</div>
      <div style="display:flex;flex-direction:column;gap:10px;">
        <div style="max-width:260px;">
          <label class="neon-label" for="ncl-note-target" style="display:block;margin-bottom:5px;">Penerima Pesan</label>
          <select id="ncl-note-target" class="neon-input" style="min-height:40px;">
            <option value="0" ${st.noteTarget === 0 ? "selected" : ""}>Semua Anggota Klan</option>
            <option value="1" ${st.noteTarget === 1 ? "selected" : ""}>Hanya Staff Klan</option>
            <option value="2" ${st.noteTarget === 2 ? "selected" : ""}>Hanya Anggota Biasa</option>
          </select>
        </div>
        <div>
          <label class="neon-label" for="ncl-note-txt" style="display:block;margin-bottom:5px;">Isi Pesan</label>
          <textarea id="ncl-note-txt" class="neon-textarea" maxlength="120" rows="2" placeholder="Contoh: Kumpul Clan War malam ini pukul 20.00 WIB!">${esc(st.noteDraft)}</textarea>
        </div>
        <div style="display:flex;justify-content:flex-end;">
          <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" id="ncl-note-send" style="min-height:40px;" ${st.sendingNote ? "disabled" : ""}>${st.sendingNote ? "Mengirim..." : "Kirim Pesan Massal"}</button>
        </div>
      </div>`;
    const ntSel = noteCard.querySelector<HTMLSelectElement>("#ncl-note-target")!;
    const ntTa = noteCard.querySelector<HTMLTextAreaElement>("#ncl-note-txt")!;
    ntSel.onchange = () => { st.noteTarget = Number(ntSel.value) as 0 | 1 | 2; };
    ntTa.onkeydown = (e) => e.stopPropagation();
    ntTa.oninput = () => { st.noteDraft = ntTa.value; };
    noteCard.querySelector<HTMLButtonElement>("#ncl-note-send")!.onclick = async () => {
      const msg = st.noteDraft.trim();
      if (!msg || !ctl.clanNet || st.sendingNote) return;
      st.sendingNote = true;
      ctl.draw();
      const r = await ctl.clanNet.clanNote(st.noteTarget, msg);
      st.sendingNote = false;
      if (r.ok) {
        st.noteDraft = "";
        ctl.say(`Pesan kotak surat terkirim ke ${r.data?.count ?? 0} anggota.`, true);
      } else {
        ctl.say(clanErrorMessage("pengiriman pesan klan", r.err), true);
      }
      ctl.draw();
    };
    mBox.appendChild(noteCard);
  }

  const leaveCard = document.createElement("div");
  leaveCard.className = "neon-clan-text-box";
  leaveCard.style.borderColor = "rgba(239,68,68,0.32)";
  if (ownerRole) {
    leaveCard.innerHTML = `
      <div style="display:flex;align-items:center;justify-content:space-between;gap:14px;flex-wrap:wrap;">
        <div>
          <div style="font-size:15px;font-weight:800;color:#FCA5A5;">Zona Berbahaya &mdash; Bubarkan Klan</div>
          <div style="font-size:12.5px;color:var(--neon-muted);margin-top:2px;">
            Sebagai Ketua, kamu dapat menyerahkan jabatan di tab <strong>Anggota</strong> atau membubarkan klan <strong>${esc(d.name)}</strong> secara permanen.
          </div>
        </div>
        <button type="button" class="neon-btn neon-btn-danger neon-btn-sm" id="ncl-disband" style="min-height:42px;">Bubarkan Klan</button>
      </div>`;
    leaveCard.querySelector<HTMLButtonElement>("#ncl-disband")!.onclick = () => {
      st.confirmModal = {
        title: "Bubarkan Klan Permanen",
        body: `Yakin ingin membubarkan klan "${d.name}" secara permanen? Seluruh poin, level, dan daftar anggota klan akan dihapus dan tidak bisa dikembalikan.`,
        confirmLabel: "Ya, Bubarkan Klan",
        danger: true,
        onConfirm: async () => {
          if (!ctl.clanNet) return;
          const r = await ctl.clanNet.close();
          if (r.ok) {
            st.clanId = 0;
            st.access = 0;
            st.detail = null;
            st.members = [];
            st.requests = [];
            st.loaded = false;
            syncSessionClanProfile(ctl, 0, 0, "", 0);
            ctl.say(`Klan "${d.name}" telah resmi dibubarkan.`, true);
          } else {
            ctl.say(clanErrorMessage("pembubaran klan", r.err), true);
          }
          ctl.draw();
        },
      };
      ctl.draw();
    };
  } else {
    leaveCard.innerHTML = `
      <div style="display:flex;align-items:center;justify-content:space-between;gap:14px;flex-wrap:wrap;">
        <div>
          <div style="font-size:15px;font-weight:800;color:#fff;">Keluar dari Klan</div>
          <div style="font-size:12.5px;color:var(--neon-muted);margin-top:2px;">Akhiri keanggotaanmu dari klan <strong>${esc(d.name)}</strong>.</div>
        </div>
        <button type="button" class="neon-btn neon-btn-danger neon-btn-sm" id="ncl-leave" style="min-height:42px;">Keluar dari Klan</button>
      </div>`;
    leaveCard.querySelector<HTMLButtonElement>("#ncl-leave")!.onclick = () => {
      st.confirmModal = {
        title: "Keluar dari Klan",
        body: `Yakin ingin keluar dari klan "${d.name}"?`,
        confirmLabel: "Ya, Keluar",
        danger: true,
        onConfirm: async () => {
          if (!ctl.clanNet) return;
          const r = await ctl.clanNet.secede();
          if (r.ok) {
            st.clanId = 0;
            st.access = 0;
            st.detail = null;
            st.members = [];
            st.loaded = false;
            syncSessionClanProfile(ctl, 0, 0, "", 0);
            ctl.say("Kamu telah keluar dari klan.", true);
          } else {
            ctl.say(clanErrorMessage("keluar klan", r.err), true);
          }
          ctl.draw();
        },
      };
      ctl.draw();
    };
  }
  mBox.appendChild(leaveCard);
  body.appendChild(mBox);
}

function renderClanChatTab(body: HTMLElement, ctl: Lobby2017, st: ClanViewState): void {
  const chatBox = document.createElement("div");
  chatBox.className = "neon-clan-text-box";
  chatBox.style.cssText += "display:flex;flex-direction:column;gap:10px;height:100%;min-height:280px;";

  const logEl = document.createElement("div");
  logEl.id = "ncl-chat-log";
  logEl.style.cssText = "flex:1;min-height:180px;max-height:340px;overflow-y:auto;padding:12px;border-radius:6px;background:rgba(7,12,16,0.68);border:1px solid var(--neon-border);display:flex;flex-direction:column;gap:4px;font-size:14px;";
  if (!st.chatLog.length) {
    logEl.innerHTML = `<div data-empty="1" style="color:var(--neon-muted);">Belum ada percakapan klan di sesi ini. Mulai sapa anggota klanmu!</div>`;
  } else {
    for (const m of st.chatLog) {
      const line = document.createElement("div");
      line.style.cssText = "padding:4px 0;border-bottom:1px solid rgba(255,255,255,0.04);line-height:1.45;";
      const col = m.nickColor > 0 ? nickCss(m.nickColor) : "var(--neon-cyan)";
      line.innerHTML = `<strong style="color:${col};">${esc(m.nick)}:</strong> <span style="color:#F1F5F9;">${esc(m.text)}</span>`;
      logEl.appendChild(line);
    }
    queueMicrotask(() => { logEl.scrollTop = logEl.scrollHeight; });
  }

  const form = document.createElement("form");
  form.style.cssText = "display:flex;gap:8px;align-items:end;";
  const fieldWrap = document.createElement("div");
  fieldWrap.style.cssText = "flex:1;min-width:0;";
  fieldWrap.innerHTML = `<label class="neon-label" for="ncl-chat-inp" style="display:block;margin-bottom:4px;">Pesan Chat Klan (Maks 60 karakter)</label>`;
  const inp = document.createElement("input");
  inp.id = "ncl-chat-inp";
  inp.type = "text";
  inp.className = "neon-input";
  inp.maxLength = 60;
  inp.placeholder = "Ketik pesan untuk anggota klan yang sedang online...";
  inp.value = st.chatDraft;
  inp.style.minHeight = "44px";
  inp.oninput = () => { st.chatDraft = inp.value; };
  inp.onkeydown = (e) => e.stopPropagation();
  fieldWrap.appendChild(inp);

  const sendBtn = document.createElement("button");
  sendBtn.type = "submit";
  sendBtn.className = "neon-btn neon-btn-primary";
  sendBtn.style.minHeight = "44px";
  sendBtn.textContent = "Kirim";
  form.onsubmit = (e) => {
    e.preventDefault();
    const msg = st.chatDraft.trim();
    if (!msg || !ctl.clanNet) return;
    ctl.clanNet.chat(msg);
    st.chatDraft = "";
    inp.value = "";
    inp.focus();
  };
  form.append(fieldWrap, sendBtn);
  chatBox.append(logEl, form);
  body.appendChild(chatBox);
}

function renderClanDirectory(
  host: HTMLElement,
  ctl: Lobby2017,
  st: ClanViewState,
  canApply: boolean,
): void {
  const topRow = document.createElement("div");
  topRow.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;";

  const searchWrap = document.createElement("div");
  searchWrap.className = "neon-search-wrap";
  searchWrap.style.cssText = "flex:1;min-width:200px;max-width:420px;";
  searchWrap.innerHTML = `<span class="neon-search-ico">🔍</span>`;
  const inp = document.createElement("input");
  inp.type = "text";
  inp.className = "neon-input";
  inp.ariaLabel = "Cari nama klan";
  inp.placeholder = "Cari nama atau deskripsi klan...";
  inp.value = st.search;
  inp.onkeydown = (e) => e.stopPropagation();
  searchWrap.appendChild(inp);

  const totalLbl = document.createElement("div");
  totalLbl.style.cssText = "font-size:13px;color:var(--neon-muted);font-weight:700;";
  topRow.append(searchWrap, totalLbl);
  host.appendChild(topRow);

  const tblWrap = document.createElement("div");
  tblWrap.className = "neon-table-scroll";
  const tbl = document.createElement("table");
  tbl.className = "neon-table";
  tbl.innerHTML = `<thead><tr>
    <th style="width:46px;">Emblem</th>
    <th>Nama Klan</th>
    <th>Level</th>
    <th class="num">Anggota</th>
    <th class="num">Poin</th>
    <th class="num">Aksi</th>
  </tr></thead>`;
  const tb = document.createElement("tbody");
  tbl.appendChild(tb);
  tblWrap.appendChild(tbl);
  host.appendChild(tblWrap);

  const paintDirRows = () => {
    const q = st.search.trim().toLowerCase();
    const filtered = st.list.filter((c) => !q || c.name.toLowerCase().includes(q) || (c.info || "").toLowerCase().includes(q));
    totalLbl.textContent = `${filtered.length} klan ditemukan`;
    tb.innerHTML = "";
    if (!filtered.length) {
      tb.innerHTML = `<tr><td colspan="6" style="text-align:center;color:var(--neon-muted);padding:28px;">Tidak ada klan yang cocok dengan pencarian.</td></tr>`;
      return;
    }

    const net = ctl.clanNet;
    if (net) {
      for (const c of filtered.slice(0, 25)) {
        if (!st.simpleCache.has(c.id) && !st.simpleFetching.has(c.id)) {
          st.simpleFetching.add(c.id);
          void net.simpleInfo(c.id).then((res) => {
            st.simpleFetching.delete(c.id);
            if (res.ok && res.data) {
              st.simpleCache.set(c.id, res.data);
              if (tb.isConnected) paintDirRows();
            }
          }).catch(() => { st.simpleFetching.delete(c.id); });
        }
      }
    }

    for (const c of filtered) {
      const sim = st.simpleCache.get(c.id);
      const tr = document.createElement("tr");
      tr.style.cursor = "pointer";
      const nameCol = sim && sim.nameColor > 0 ? nickCss(sim.nameColor) : "#fff";
      tr.innerHTML = `
        <td style="width:46px;"><div class="ncl-row-logo"></div></td>
        <td>
          <div style="font-weight:800;font-size:14px;color:${nameCol};">${esc(c.name)}</div>
          <div style="font-size:12px;color:var(--neon-muted);max-width:280px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${esc(c.info || "Klik untuk melihat detail klan")}</div>
        </td>
        <td class="neon-num">${sim ? `Lv.${String(sim.rank).padStart(2, "0")}` : "-"}</td>
        <td class="num neon-num">${sim ? `${sim.members}/${sim.maxPlayers}` : "-"}</td>
        <td class="num neon-num" style="color:var(--neon-gold);font-weight:800;">${sim ? fmtInt(sim.points) : "-"}</td>
        <td class="num">
          <div style="display:inline-flex;gap:6px;justify-content:flex-end;">
            <button type="button" class="neon-btn neon-btn-sm" data-detail="${c.id}">Detail</button>
            ${canApply ? `<button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" data-apply="${c.id}">Daftar Gabung</button>` : ""}
          </div>
        </td>`;
      paintClanMarkEl(tr.querySelector<HTMLElement>(".ncl-row-logo")!, sim?.logo ?? c.logo, 32, () => {
        if (tr.isConnected) paintClanMarkEl(tr.querySelector<HTMLElement>(".ncl-row-logo")!, sim?.logo ?? c.logo, 32);
      });

      const openDetail = () => {
        if (!ctl.clanNet) return;
        st.detailModalClanId = c.id;
        st.detailModalData = null;
        st.detailModalLoading = true;
        ctl.draw();
        void ctl.clanNet.detail(c.id).then((r) => {
          if (st.detailModalClanId !== c.id) return;
          st.detailModalLoading = false;
          st.detailModalData = r.ok && r.data ? r.data : null;
          ctl.draw();
        }).catch(() => {
          st.detailModalLoading = false;
          ctl.draw();
        });
      };

      tr.onclick = (e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        openDetail();
      };
      tr.querySelector<HTMLButtonElement>("[data-detail]")!.onclick = (e) => {
        e.stopPropagation();
        openDetail();
      };
      tr.querySelector<HTMLButtonElement>("[data-apply]")?.addEventListener("click", async (e) => {
        e.stopPropagation();
        if (!ctl.clanNet) return;
        const auth = await ctl.clanNet.checkJoinAuthority(c.id);
        if (!auth.ok) {
          ctl.say(clanErrorMessage("pendaftaran klan", auth.err), true);
          return;
        }
        st.applyModalClan = { id: c.id, name: c.name, logo: sim?.logo ?? c.logo };
        ctl.draw();
      });

      tb.appendChild(tr);
    }
  };

  inp.oninput = () => {
    st.search = inp.value;
    paintDirRows();
  };
  paintDirRows();
}

function renderClanModals(container: HTMLElement, ctl: Lobby2017, st: ClanViewState): void {
  if (st.createOpen) {
    const minRank = st.condition?.minRank ?? 15;
    const minGold = st.condition?.minGold ?? 25000;
    const back = document.createElement("div");
    back.className = "neon-backdrop";
    back.style.zIndex = "120";
    back.onclick = (e) => { if (e.target === back) { st.createOpen = false; ctl.draw(); } };
    back.innerHTML = `
      <div class="neon-modal" style="width:min(520px,95vw);max-height:92vh;display:flex;flex-direction:column;">
        <div class="neon-modal-head">
          <h3 class="neon-modal-title">Buat Klan Baru</h3>
        </div>
        <div class="neon-modal-body" id="ncc-body" style="overflow-y:auto;display:flex;flex-direction:column;gap:12px;">
          <div class="neon-field">
            <label class="neon-label" for="ncc-name">Nama Klan (1&ndash;16 karakter)</label>
            <input class="neon-input" id="ncc-name" maxlength="16" placeholder="Contoh: GarudaSquad" style="min-height:44px;" />
          </div>
          <div class="neon-field">
            <label class="neon-label" for="ncc-info">Perkenalan / Slogan Klan</label>
            <textarea class="neon-textarea" id="ncc-info" maxlength="160" rows="2" placeholder="Kompak, aktif mabar setiap malam, dan sportif!"></textarea>
          </div>
          <div id="ncc-mark-slot"></div>
          <div id="ncc-err" style="font-size:13.5px;font-weight:700;color:#FCA5A5;min-height:18px;"></div>
        </div>
        <div class="neon-modal-foot">
          <button type="button" class="neon-btn" id="ncc-cancel" style="min-height:44px;">Batal</button>
          <button type="button" class="neon-btn neon-btn-primary" id="ncc-ok" style="min-height:44px;">Dirikan Klan (${fmtInt(minGold)} Gold)</button>
        </div>
      </div>`;
    const nInp = back.querySelector<HTMLInputElement>("#ncc-name")!;
    const iInp = back.querySelector<HTMLTextAreaElement>("#ncc-info")!;
    const errEl = back.querySelector<HTMLDivElement>("#ncc-err")!;
    const okBtn = back.querySelector<HTMLButtonElement>("#ncc-ok")!;
    nInp.onkeydown = (e) => e.stopPropagation();
    iInp.onkeydown = (e) => e.stopPropagation();

    const picker = renderMarkPickerWidget(back.querySelector<HTMLElement>("#ncc-mark-slot")!, ctl, st.createParts);

    back.querySelector<HTMLButtonElement>("#ncc-cancel")!.onclick = () => { st.createOpen = false; ctl.draw(); };
    okBtn.onclick = async () => {
      const name = nInp.value.trim();
      if (!name) {
        errEl.textContent = "Masukkan nama klan terlebih dahulu (1–16 karakter).";
        nInp.focus();
        return;
      }
      if (!ctl.clanNet) return;
      okBtn.disabled = true;
      errEl.textContent = "";
      const logo = picker.getLogo();
      try {
        const chk = await ctl.clanNet.checkMark(logo);
        if (!chk.ok) {
          errEl.textContent = "Emblem tersebut sudah digunakan klan lain. Klik 'Acak Emblem' atau ubah warna/simbol.";
          okBtn.disabled = false;
          return;
        }
        const r = await ctl.clanNet.create(name, iInp.value.trim(), logo);
        if (r.ok) {
          st.createOpen = false;
          st.loaded = false;
          st.tab = "info";
          if (r.data) {
            syncSessionClanProfile(ctl, r.data.id, 1, r.data.name, r.data.logo);
          }
          ctl.say(`Klan "${name}" berhasil didirikan!`, true);
          ctl.draw();
        } else {
          errEl.textContent = clanErrorMessage("pembuatan klan", r.err, minRank, minGold);
          okBtn.disabled = false;
        }
      } catch {
        errEl.textContent = "Koneksi ke server klan terputus, silakan coba lagi.";
        okBtn.disabled = false;
      }
    };
    container.appendChild(back);
    setTimeout(() => nInp.focus(), 20);
  }

  if (st.markModalOpen) {
    const s = ctl.session;
    const item = s ? clanMarkItem(s) : undefined;
    const back = document.createElement("div");
    back.className = "neon-backdrop";
    back.style.zIndex = "120";
    back.onclick = (e) => { if (e.target === back) { st.markModalOpen = false; ctl.draw(); } };
    back.innerHTML = `
      <div class="neon-modal" style="width:min(520px,95vw);max-height:92vh;display:flex;flex-direction:column;">
        <div class="neon-modal-head"><h3 class="neon-modal-title">Ubah Emblem Klan</h3></div>
        <div class="neon-modal-body" style="overflow-y:auto;display:flex;flex-direction:column;gap:12px;">
          <div id="ncm-modal-slot"></div>
          ${item
            ? `<div style="font-size:13px;color:#4ADE80;font-weight:700;">✓ Kupon Change Clan Mark ditemukan di inventori.</div>`
            : `<div style="padding:10px 12px;border-radius:8px;background:rgba(250,204,21,0.1);border:1px solid rgba(250,204,21,0.38);font-size:13px;color:#FDE047;line-height:1.45;">
                 Kamu belum memiliki item <strong>Change Clan Mark</strong> di inventori. Kamu tetap bisa menguji desain emblem di atas, lalu beli kuponnya di menu <strong>Toko &rarr; Item</strong>.
               </div>`}
          <div id="ncm-modal-err" style="font-size:13.5px;font-weight:700;color:#FCA5A5;min-height:18px;"></div>
        </div>
        <div class="neon-modal-foot">
          <button type="button" class="neon-btn" id="ncm-modal-close" style="min-height:44px;">Tutup</button>
          ${item
            ? `<button type="button" class="neon-btn neon-btn-primary" id="ncm-modal-save" style="min-height:44px;">Pasang Emblem Baru</button>`
            : `<button type="button" class="neon-btn neon-btn-primary" id="ncm-modal-shop" style="min-height:44px;">Buka Toko Item</button>`}
        </div>
      </div>`;
    const picker = renderMarkPickerWidget(back.querySelector<HTMLElement>("#ncm-modal-slot")!, ctl, st.markParts);
    const errEl = back.querySelector<HTMLDivElement>("#ncm-modal-err")!;
    back.querySelector<HTMLButtonElement>("#ncm-modal-close")!.onclick = () => { st.markModalOpen = false; ctl.draw(); };
    back.querySelector<HTMLButtonElement>("#ncm-modal-shop")?.addEventListener("click", () => {
      st.markModalOpen = false;
      ctl.click("main", MAIN_BUTTONS.shop);
    });
    back.querySelector<HTMLButtonElement>("#ncm-modal-save")?.addEventListener("click", async (ev) => {
      if (!s || !item) return;
      const btn = ev.currentTarget as HTMLButtonElement;
      btn.disabled = true;
      errEl.textContent = "";
      const logo = picker.getLogo();
      const err = await applyClanMark(s, item, logo);
      if (!err) {
        if (st.detail) st.detail.logo = logo;
        const pr = s.player.state.profile;
        if (pr) s.player.dispatch({ type: "profile", basic: { ...pr, clanLogo: logo } });
        st.markModalOpen = false;
        ctl.say("Emblem klan berhasil diperbarui!", true);
        ctl.draw();
      } else {
        errEl.textContent = err;
        btn.disabled = false;
      }
    });
    container.appendChild(back);
  }

  if (st.detailModalClanId > 0) {
    const d = st.detailModalData;
    const canApply = st.clanId === 0;
    const back = document.createElement("div");
    back.className = "neon-backdrop";
    back.style.zIndex = "120";
    back.onclick = (e) => { if (e.target === back) { st.detailModalClanId = 0; ctl.draw(); } };
    back.innerHTML = `
      <div class="neon-modal" style="width:min(500px,95vw);">
        <div class="neon-modal-head"><h3 class="neon-modal-title">Informasi Klan</h3></div>
        <div class="neon-modal-body" id="ncd-body" style="display:flex;flex-direction:column;gap:12px;">
          ${st.detailModalLoading
            ? `<div style="padding:24px;text-align:center;color:var(--neon-muted);">Memuat informasi klan...</div>`
            : !d
              ? `<div style="padding:24px;text-align:center;color:#FCA5A5;">Informasi klan tidak ditemukan.</div>`
              : `<div style="display:flex;align-items:center;gap:14px;">
                   <div id="ncd-logo" class="neon-clan-logo-box"></div>
                   <div>
                     <div style="font-size:20px;font-weight:900;color:${d.nameColor > 0 ? nickCss(d.nameColor) : "#fff"};">${esc(d.name)}</div>
                     <div style="font-size:13.5px;color:#CBD5E1;display:flex;align-items:center;gap:6px;margin-top:2px;">
                       ${rankIconHtml(d.ownerRank, 16)}
                       <span>Ketua: <strong>${esc(d.ownerNick)}</strong></span>
                     </div>
                     <div style="font-size:12px;color:var(--neon-muted);margin-top:2px;" class="neon-num">Lv.${String(d.rank).padStart(2, "0")} &middot; Berdiri ${esc(clanDate(d.createDate))}</div>
                   </div>
                 </div>
                 <div class="neon-clan-metrics">
                   <div class="neon-clan-metric-tile"><span>Anggota</span><strong class="neon-num">${d.members}/${d.maxPlayers}</strong></div>
                   <div class="neon-clan-metric-tile"><span>Poin</span><strong class="neon-num" style="color:var(--neon-gold);">${fmtInt(d.points)}</strong></div>
                   <div class="neon-clan-metric-tile"><span>Rekor</span><strong class="neon-num">${d.wins}W / ${d.loses}L</strong></div>
                   <div class="neon-clan-metric-tile"><span>Min. Rank</span><strong style="font-size:13px;">${d.rankLimit > 0 ? `Rank ${d.rankLimit}` : "Bebas"}</strong></div>
                 </div>
                 <div>
                   <div class="neon-label" style="margin-bottom:4px;">Perkenalan Klan</div>
                   <div style="padding:10px 12px;border-radius:7px;background:rgba(7,12,16,0.65);border:1px solid var(--neon-border);font-size:13.5px;color:#E2E8F0;white-space:pre-wrap;">${esc(d.info || "Tidak ada deskripsi klan.")}</div>
                 </div>`}
        </div>
        <div class="neon-modal-foot">
          <button type="button" class="neon-btn" id="ncd-close" style="min-height:44px;">Tutup</button>
          ${d && canApply ? `<button type="button" class="neon-btn neon-btn-primary" id="ncd-apply" style="min-height:44px;">Daftar Gabung</button>` : ""}
        </div>
      </div>`;
    if (d) paintClanMarkEl(back.querySelector<HTMLElement>("#ncd-logo")!, d.logo, 60);
    back.querySelector<HTMLButtonElement>("#ncd-close")!.onclick = () => { st.detailModalClanId = 0; ctl.draw(); };
    back.querySelector<HTMLButtonElement>("#ncd-apply")?.addEventListener("click", async () => {
      if (!d || !ctl.clanNet) return;
      const auth = await ctl.clanNet.checkJoinAuthority(d.id);
      if (!auth.ok) {
        ctl.say(clanErrorMessage("pendaftaran klan", auth.err), true);
        return;
      }
      st.detailModalClanId = 0;
      st.applyModalClan = { id: d.id, name: d.name, logo: d.logo };
      ctl.draw();
    });
    container.appendChild(back);
  }

  if (st.applyModalClan) {
    const target = st.applyModalClan;
    const back = document.createElement("div");
    back.className = "neon-backdrop";
    back.style.zIndex = "122";
    back.onclick = (e) => { if (e.target === back) { st.applyModalClan = null; ctl.draw(); } };
    back.innerHTML = `
      <div class="neon-modal" style="width:min(440px,95vw);">
        <div class="neon-modal-head"><h3 class="neon-modal-title">Daftar ke ${esc(target.name)}</h3></div>
        <div class="neon-modal-body" style="display:flex;flex-direction:column;gap:12px;">
          <div style="display:flex;align-items:center;gap:12px;">
            <div id="nca-logo"></div>
            <div style="font-size:13.5px;color:#CBD5E1;line-height:1.45;">Tulis pesan perkenalan singkat kepada Ketua/Staff klan <strong>${esc(target.name)}</strong>.</div>
          </div>
          <div>
            <label class="neon-label" for="nca-memo" style="display:block;margin-bottom:6px;">Pesan Pendaftaran (Maks 100 karakter)</label>
            <textarea id="nca-memo" class="neon-textarea" maxlength="100" rows="3">Halo kak, izin bergabung dan aktif mabar bareng!</textarea>
          </div>
          <div id="nca-err" style="font-size:13.5px;font-weight:700;color:#FCA5A5;min-height:18px;"></div>
        </div>
        <div class="neon-modal-foot">
          <button type="button" class="neon-btn" id="nca-cancel" style="min-height:44px;">Batal</button>
          <button type="button" class="neon-btn neon-btn-primary" id="nca-send" style="min-height:44px;">Kirim Pendaftaran</button>
        </div>
      </div>`;
    paintClanMarkEl(back.querySelector<HTMLElement>("#nca-logo")!, target.logo, 48);
    const ta = back.querySelector<HTMLTextAreaElement>("#nca-memo")!;
    const errEl = back.querySelector<HTMLDivElement>("#nca-err")!;
    const sendBtn = back.querySelector<HTMLButtonElement>("#nca-send")!;
    ta.onkeydown = (e) => e.stopPropagation();
    back.querySelector<HTMLButtonElement>("#nca-cancel")!.onclick = () => { st.applyModalClan = null; ctl.draw(); };
    sendBtn.onclick = async () => {
      if (!ctl.clanNet) return;
      sendBtn.disabled = true;
      errEl.textContent = "";
      const r = await ctl.clanNet.requestJoin(target.id, ta.value.trim() || "Halo, izin bergabung!");
      if (r.ok) {
        st.applyModalClan = null;
        st.clanId = target.id;
        st.access = 0;
        st.loaded = false;
        ctl.say(`Pendaftaran ke klan "${target.name}" berhasil dikirim!`, true);
        ctl.draw();
      } else {
        errEl.textContent = clanErrorMessage("pendaftaran klan", r.err);
        sendBtn.disabled = false;
      }
    };
    container.appendChild(back);
  }

  if (st.inviteModalOpen) {
    const back = document.createElement("div");
    back.className = "neon-backdrop";
    back.style.zIndex = "122";
    back.onclick = (e) => { if (e.target === back) { st.inviteModalOpen = false; ctl.draw(); } };
    back.innerHTML = `
      <div class="neon-modal" style="width:min(420px,95vw);">
        <div class="neon-modal-head"><h3 class="neon-modal-title">Undang Pemain ke Klan</h3></div>
        <div class="neon-modal-body" style="display:flex;flex-direction:column;gap:12px;">
          <div>
            <label class="neon-label" for="nci-nick" style="display:block;margin-bottom:6px;">Nickname Pemain</label>
            <input id="nci-nick" class="neon-input" type="text" maxlength="16" placeholder="Masukkan nickname pemain..." style="min-height:44px;" />
          </div>
          <div id="nci-msg" style="font-size:13.5px;font-weight:700;min-height:18px;"></div>
        </div>
        <div class="neon-modal-foot">
          <button type="button" class="neon-btn" id="nci-close" style="min-height:44px;">Tutup</button>
          <button type="button" class="neon-btn neon-btn-primary" id="nci-send" style="min-height:44px;">Kirim Undangan</button>
        </div>
      </div>`;
    const inp = back.querySelector<HTMLInputElement>("#nci-nick")!;
    const msgEl = back.querySelector<HTMLDivElement>("#nci-msg")!;
    const sendBtn = back.querySelector<HTMLButtonElement>("#nci-send")!;
    inp.onkeydown = (e) => { e.stopPropagation(); if (e.key === "Enter") sendBtn.click(); };
    back.querySelector<HTMLButtonElement>("#nci-close")!.onclick = () => { st.inviteModalOpen = false; ctl.draw(); };
    sendBtn.onclick = async () => {
      const nick = inp.value.trim();
      const conn = ctl.session?.connection;
      if (!nick || !conn?.isOpen || !ctl.clanNet) {
        msgEl.style.color = "#FCA5A5";
        msgEl.textContent = "Masukkan nickname pemain yang valid.";
        return;
      }
      sendBtn.disabled = true;
      msgEl.style.color = "var(--neon-cyan)";
      msgEl.textContent = `Mencari pemain "${nick}"...`;
      try {
        const found = await findUser(conn, nick);
        if (!found) {
          msgEl.style.color = "#FCA5A5";
          msgEl.textContent = `Pemain "${nick}" tidak ditemukan atau sedang offline.`;
          sendBtn.disabled = false;
          return;
        }
        const r = await ctl.clanNet.invite();
        if (r.ok) {
          msgEl.style.color = "#4ADE80";
          msgEl.textContent = `Undangan klan berhasil dikirim ke kotak pesan "${nick}"!`;
          inp.value = "";
        } else {
          msgEl.style.color = "#FCA5A5";
          msgEl.textContent = "Tidak dapat mengundang pemain (mungkin sudah memiliki klan).";
        }
      } catch {
        msgEl.style.color = "#FCA5A5";
        msgEl.textContent = "Gagal mengirim undangan klan.";
      } finally {
        sendBtn.disabled = false;
      }
    };
    container.appendChild(back);
    setTimeout(() => inp.focus(), 20);
  }

  if (st.confirmModal) {
    const cm = st.confirmModal;
    const back = document.createElement("div");
    back.className = "neon-backdrop";
    back.style.zIndex = "125";
    back.onclick = (e) => { if (e.target === back) { st.confirmModal = null; ctl.draw(); } };
    back.innerHTML = `
      <div class="neon-modal" style="width:min(420px,95vw);">
        <div class="neon-modal-head"><h3 class="neon-modal-title">${esc(cm.title)}</h3></div>
        <div class="neon-modal-body" style="font-size:14.5px;line-height:1.5;color:#E2E8F0;">${esc(cm.body)}</div>
        <div class="neon-modal-foot">
          <button type="button" class="neon-btn" id="nccm-cancel" style="min-height:44px;">Batal</button>
          <button type="button" class="neon-btn ${cm.danger ? "neon-btn-danger" : "neon-btn-primary"}" id="nccm-ok" style="min-height:44px;">${esc(cm.confirmLabel)}</button>
        </div>
      </div>`;
    back.querySelector<HTMLButtonElement>("#nccm-cancel")!.onclick = () => { st.confirmModal = null; ctl.draw(); };
    back.querySelector<HTMLButtonElement>("#nccm-ok")!.onclick = async (ev) => {
      const btn = ev.currentTarget as HTMLButtonElement;
      btn.disabled = true;
      const fn = cm.onConfirm;
      st.confirmModal = null;
      await fn();
    };
    container.appendChild(back);
  }
}
