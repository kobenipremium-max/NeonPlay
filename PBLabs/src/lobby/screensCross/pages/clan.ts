// Cross clan menu (mbClan, Point Blank Cross V-37): ClanNonMemberWin (no clan) or ClanMemberWin (in a clan) of
// UI_Project_Clan.json, and the clan popups of UI_Project_Popup.json (criar clã, registro, pedido de cadastro, pedido
// detalhe). mbClan sets the controller's page "clan" (openClan, the lobby is hidden while it is on); paint() shows the windows
// while that page is on and drops the state when it leaves. Opening runs 769 (ENTER) for the clanId / access; every action is
// a ClanClient request (src/net/clanClient.ts) followed by a redraw. Back / Sair go through the controller (closeMenu, 771).
// Battle tab and its lobby step: clanBattle.ts. Not ported: history (no season data on the server), chat, emblem, rename,
// forum address, rules (868) and the note to members (892) [LACUNA]. The mbClan gate (+0x400) is not applied.
import { ClanClient, type ClanDetail, type ClanEvent, type ClanJoinRequest, type ClanMemberRow, type ClanStatus } from "../../../net/clanClient.ts";
import { findUser } from "../../../net/friendClient.ts";
import { jsonOnce } from "../../../jsonOnce.ts";
import type { GNode, I3Gui } from "../../ui/i3Gui.ts";
import { BASE, buildWindows, locate, loadPack, nickCss, onClick, pageGui, setTab, type PageCtx, type Texts } from "./common.ts";
import { MAIN_BUTTONS } from "../../core/model.ts";
import { CLAN_ACCESS, MEMBER_ACTIONS, canManage, clanDate, clanGradeLabel, failText, isLeader, presence, type ClanOp, type MemberActionDef } from "../clanRules.ts";
import { useEffectOf } from "../../state/singleEquip.ts";
import { openNeonUseItemModal } from "../../neon/views/useItemModal.ts";
import { ClanBrowser, type BrowseNames } from "./clanBrowser.ts";
import { CLAN_MARK_DEFAULT, decodeClanMark } from "../../clanMark.ts";
import { applyClanMark, checkClanMark, clanMarkItem, clanMarkPicker, type MarkHooks } from "../clanMarkPicker.ts";
import { paintMark } from "../clanMarkView.ts";
import { LEVEL_ICON } from "../crossMap.ts";
import { paintIconRect, paintNodeIcons, paintShapeIndex } from "../iconCanvas.ts";
import { BATTLE_TEXTS, ClanBattle } from "./clanBattle.ts";

/** Settings.ini (MinCreateRank / MinCreateGold), the create rule of socialHandlers.ts:644 */
const MIN_CREATE_RANK = 15, MIN_CREATE_GOLD = 25000;
const CREATE_GUIDE = `Syarat mendirikan Clan: minimal Pangkat Level ${MIN_CREATE_RANK} dan biaya ${MIN_CREATE_GOLD.toLocaleString("id-ID")} Gold.`;
const WINDOWS = ["ClanNonMemberWin", "ClanMemberWin"];
const POPUPS = ["clanCreatePopup", "clanInputInfoPopup", "clanSubscriptionPopup", "clanSubscriberInfoPopup", "clanManagementSendNotePopup"];
/** the panels of the two windows (children of the full-design root): the ones that take the pointer */
const PANELS = ["clanSubscriberWin", "clanClanListWin", "clanMyClanWin", "clanManagementWin"];
type Popup = "guide" | "name" | "memo" | "request" | "note";
type Tab = "info" | "search" | "management" | "battle";
type Sub = "writing" | "member" | "subscription" | "others";
type DropdownKind = "member" | "subscription" | "rankLimit" | "joinPerm" | "noteTarget";

const AUTH_BITS = [
  { ctrl: "clanManagementOthersWritingAuthorityCheck", bit: 1 },
  { ctrl: "clanManagementOthersInviteAuthorityCheck", bit: 2 },
  { ctrl: "clanManagementOthersDimissalAuthorityCheck", bit: 4 },
  { ctrl: "clanManagementOthersSubscriptionAuthorityCheck", bit: 8 },
] as const;

const RANK_LIMIT_OPTIONS: readonly [number, string][] = [
  [0, "Bebas"],
  [5, "Lv.5 Kopral"],
  [10, "Lv.10 Sersan"],
  [15, "Lv.15 Stf.Sgt"],
  [20, "Lv.20 Letnan"],
  [25, "Lv.25 Kapten"],
  [30, "Lv.30 Mayor"],
  [35, "Lv.35 Kolonel"],
  [40, "Lv.40 Brigjen"],
];

const JOIN_PERM_OPTIONS: readonly [number, string][] = [
  [0, "Terbuka"],
  [1, "Selektif"],
];

const NOTE_TARGET_OPTIONS: readonly [0 | 1 | 2, string][] = [
  [0, "Semua Member"],
  [1, "Hanya Staff"],
  [2, "Member Biasa"],
];

function rankLimitLabel(rank: number): string {
  const hit = RANK_LIMIT_OPTIONS.find(([r]) => r === rank);
  return hit ? hit[1] : (rank > 0 ? `Lv.${rank}+` : "Bebas");
}

function joinPermLabel(join: number): string {
  return join === 0 ? "Terbuka" : "Selektif";
}

function noteTargetLabel(target: 0 | 1 | 2): string {
  return NOTE_TARGET_OPTIONS.find(([t]) => t === target)?.[1] ?? "Semua Member";
}

const TEXTS: Texts = {
  ...BATTLE_TEXTS,
  clanClanListLeaveButton: ["", "Keluar"],
  clanMemberLeaveButton: ["", "Keluar"],
  // ClanMemberWin: my clan (clanMyClanWin) — matches classic PBMobile layout
  clanMyClanCaption: ["", "Clan Saya"],
  clanMyClanNameStatic: ["", "Nama"],
  clanMyClanPointStatic: ["", "Staff"],
  clanMyClanMasterStatic: ["", "Leader"],
  clanMyClanRankStatic: ["", "Level"],
  clanMyClanStaffStatic: ["", "Member"],
  clanMyClanOrderStatic: ["", "Menang / Kalah"],
  clanMyClanExpStatic: ["", "EXP Clan"],
  clanMyClanAddressStatic: ["", "Dibuat pada"],
  // ClanMemberWin: right window tabs & info view (clanManagementWin)
  clanManagementCaption: ["", "Informasi Clan"],
  clanInfoTab: ["", "Info Clan"],
  clanBattleTab: ["", "Clan War"],
  clanSearchTab: ["", "Cari Clan"],
  clanManagementTab: ["", "Kelola Clan"],
  clanInfoHistory: ["", "Riwayat"],
  clanInfoMember: ["", "Member"],
  clanInfoSecession: ["", "Keluar Clan"],
  clanBestListStatic: ["", "Sorotan"],
  clanBestListHeadCategory: ["", "Kategori"],
  clanBestListHeadSeason: ["", "Terbaik"],
  clanBestListHeadTotal: ["", "Nilai"],
  clanMemberListStatic: ["", "Member"],
  clanMemberListHeadClass: ["", "Jabatan"],
  clanMemberListHeadNick: ["", "Nick"],
  clanMemberListHeadState: ["", "Status"],
  clanInfoHistoryListHeadTitle: ["", "Statistik"],
  clanInfoHistoryListHeadSeasonScore: ["", "Catatan"],
  clanInfoHistoryListHeadTotalScore: ["", "Persentase"],
  clanInfoHistoryNoticeStatic: ["", "Pengumuman Clan"],
  clanManagementWritingBoard: ["", "Pengumuman"],
  clanManagementMember: ["", "Kelola Member"],
  clanManagementSubscription: ["", "Pendaftaran"],
  clanManagementOthers: ["", "Pengaturan Lain"],
  clanManagementWritingBoardNoticeStatic: ["", "Ubah Pengumuman"],
  clanManagementWritingBoardGuideStatic: ["", "Ubah Info Clan"],
  clanManagementWritingBoardNoticeModify: ["", "Simpan"],
  clanManagementWritingBoardGuideModify: ["", "Simpan"],
  clanManagementMemberStatic: ["", "Daftar Member Clan"],
  clanManagementListHeadNick: ["", "Nick"],
  clanManagementListHeadClass: ["", "Jabatan"],
  clanManagementListHeadDay: ["", "Gabung"],
  clanManagementInstructionStatic: ["", "Aksi Member"],
  clanManagementInstructionCombo: ["", "Pilih Aksi"],
  clanManagementSubscriptionStatic: ["", "Daftar Pendaftar"],
  clanSubscriptionListHeadNick: ["", "Nick"],
  clanSubscriptionListHeadDay: ["", "Tanggal Daftar"],
  clanSubscriptionInstructionStatic: ["", "Aksi Pendaftar"],
  clanSubscriptionInstructionCombo: ["", "Pilih Aksi"],
  clanManagementOthersAuthorityStatic: ["", "Hak Akses Staff"],
  clanManagementOthersWritingAuthorityStatic: ["", "Ubah Pengumuman & Info"],
  clanManagementOthersInviteAuthorityStatic: ["", "Undang Pemain"],
  clanManagementOthersDimissalAuthorityStatic: ["", "Keluarkan Member"],
  clanManagementOthersSubscriptionAuthorityStatic: ["", "Terima / Tolak Daftar"],
  clanManagementOthersAdmissionLimitStatic: ["", "Syarat Pendaftaran"],
  clanManagementOthersAdmissionLimitRankStatic: ["", "Pangkat"],
  clanManagementOthersAdmissionLimitAgeStatic: ["", "Status"],
  clanManagementOthersModifyButton: ["", "Simpan"],
  clanManagementOthersSendNoteStatic: ["", "Pesan Kotak Surat"],
  clanManagementOthersSendNoteButton: ["", "Kirim Pesan Massal"],
  clanManagementOthersChangeClanNameStatic: ["", "Ganti Nama Clan"],
  clanManagementOthersChangeClanNameButton: ["", "Ganti Nama Clan"],
  clanManagementOthersChangeClanMarkStatic: ["", "Ganti Emblem"],
  clanManagementOthersChangeClanMarkButton: ["", "Ganti Emblem"],
  clanManagementOthersDissolutionStatic: ["", "Bubarkan Clan"],
  clanManagementOthersDissolutionButton: ["", "Bubarkan Clan"],
  // search (member tab) and no-clan window
  clanSearchClanSearchStatic: ["", "Cari Clan"],
  clanSearchClanNameStatic: ["", "Nama Clan :"], clanSearchClanStaffStatic: ["", "Member :"],
  clanSearchClanMasterStatic: ["", "Leader :"], clanSearchClanRankStatic: ["", "Level :"],
  clanSearchClanExpStatic: ["", "EXP Clan :"], clanSearchClanOrderStatic: ["", "Peringkat :"],
  clanSearchAddressStatic: ["", "Dibuat pada :"],
  clanSearchClanListViewAll: ["", "Lihat Semua"],
  clanSearchClanListHeadRank: ["", "Level"], clanSearchClanListHeadName: ["", "Nama Clan"],
  clanSearchClanListHeadDate: ["", "Tanggal Buat"], clanSearchClanListHeadMember: ["", "Member"],
  clanNonMemberCaption: ["", "Cari Clan"], clanNonMemberSearchStatic: ["", "Cari Nama Clan"],
  clanNonMemberClanSubscription: ["", "Daftar Gabung"], clanNonMemberClanCreate: ["", "Buat Clan"],
  clanNonMemberClanNameStatic: ["", "Nama Clan :"], clanNonMemberClanStaffStatic: ["", "Member :"],
  clanNonMemberClanMasterStatic: ["", "Leader :"], clanNonMemberClanRankStatic: ["", "Level :"],
  clanNonMemberClanExpStatic: ["", "EXP Clan :"], clanNonMemberClanOrderStatic: ["", "Peringkat :"],
  clanNonMemberAddressStatic: ["", "Dibuat pada :"],
  clanClanListCaption: ["", "Daftar Clan"], clanClanListViewAll: ["", "Lihat Semua"],
  clanClanListHeadRank: ["", "Level"], clanClanListHeadClanName: ["", "Nama Clan"],
  clanClanListHeadEntryDay: ["", "Tanggal Buat"], clanClanListHeadEntryMember: ["", "Member"],
  clanUserListHeadTitle: ["", "Pemain Online"],
};
/** popups (UI_Project_Popup): caption / label / button texts */
const POP_TEXTS: Texts = {
  clanCreateCaption: ["", "Buat Clan Baru"], clanCreateOk: ["", "Lanjut"], clanCreateCancel: ["", "Batal"],
  clanInputInfoCaption: ["", "Pendaftaran Clan"], clanInputInfoOk: ["", "Pilih Emblem"],
  clanInputInfoCancel: ["", "Batal"], clanInputInfoClanNameStatic: ["", "Nama Clan"],
  clanInputInfoClanNameGuideStatic: ["", "(Maksimal 16 karakter)"],
  clanInputInfoClanIntroduceStatic: ["", "Perkenalan / Slogan Clan"],
  clanSubscriptionPopupCaption: ["", "Pesan Pendaftaran Clan"], clanSubscriptionPopupOk: ["", "Kirim"],
  clanSubscriptionPopupCancel: ["", "Batal"], clanSubscriptionPopupMessageStatic: ["", "Pesan Perkenalan untuk Ketua/Staff"],
  clanSubscriberInfoPopupCaption: ["", "Detail Pendaftar Clan"], clanSubscriberInfoPopupPrev: ["", "Sebelum"],
  clanSubscriberInfoPopupNext: ["", "Berikut"], clanSubscriberInfoPopupOk: ["", "Tutup"],
  clanSubscriberInfoPopupMessageStatic: ["", "Pesan Pendaftaran"], clanSubscriberInfoPopupNickStatic: ["", "Nick"],
  clanSubscriberInfoPopupWinStatic: ["", "Rekor"], clanSubscriberInfoPopupScoreStatic: ["", "K / D"],
  clanManagementSendNoteCaption: ["", "Kirim Pesan Kotak Surat"],
  clanManagementSendNoteTypeStatic: ["", "Penerima"],
  clanManagementSendNoteSending: ["", "Kirim"],
  clanManagementSendNoteClear: ["", "Hapus"],
  clanManagementSendNoteClose: ["", "Tutup"],
};

/** window controls with no web equivalent: unused chat combos/tabs, legacy bars, search rank columns, age-2 combo, and unused row titles */
const HIDDEN = /ChatCombo|ChatButton|ChatPopup|ChatLang|ChatTab\d|SerchBar|SerchGage|SerchText|[Ff]ocus$|Selection$|ListSelect$|clanSearch.*ListRank\d|clanSearch.*ListTitle\d|clanClanListTitle\d|AdmissionLimitAgeCombo2|clanManagementListTitle\d|clanSubscriptionListTitle\d|clanUserListTab|ClanMemberSerch/;
/** popup rows with no web data */
const POP_HIDDEN = /ReceiverStatic|ReceiverValue|ReceiverBullet|GuideBullet|ClanAddress|ClanNameCheck|clanSubscriptionPopupNickStatic|clanSubscriptionPopupNickValue/;

const SOROTAN_CATS = ["EXP", "Kills", "Menang", "K/D", "Match"] as const;

function formatClanBirth(v: number): string {
  if (!v) return "-";
  const y = Math.floor(v / 1e4);
  const m = Math.floor(v / 100) % 100;
  const d = v % 100;
  return `${String(d).padStart(2, "0")}/${String(m).padStart(2, "0")}/${y}`;
}

function roleInfo(access: number): { label: string; color: string } {
  if (access === CLAN_ACCESS.LEADER) return { label: "Leader", color: "#fbbf24" };
  if (access === CLAN_ACCESS.STAFF) return { label: "Staff", color: "#38bdf8" };
  return { label: "Member", color: "#e2e8f0" };
}

function escapeHtml(s: string): string {
  return s.replace(/[&<>"]/g, (ch) => (ch === "&" ? "&amp;" : ch === "<" ? "&lt;" : ch === ">" ? "&gt;" : "&quot;"));
}

const NON_MEMBER: BrowseNames = {
  rows: 15,
  name: (i) => `clanClanLisClanName${i}`, day: (i) => `clanClanListEntryDay${i}`, members: (i) => `clanClanListEntryMember${i}`,
  scroll: "clanClanListScrollList", viewAll: "clanClanListViewAll",
  info: { name: "clanNonMemberClanNameValue", master: "clanNonMemberClanMasterValue", rank: "clanNonMemberClanRankValue", staff: "clanNonMemberClanStaffValue", order: "clanNonMemberClanOrderValue", exp: "clanNonMemberClanExpValue", address: "clanNonMemberAddressValue", intro: "clanNonMemberClanIntroduceValue" },
  search: { edit: "clanNonMemberSearchEdit", button: "clanNonMemberSearchButton" },
  mark: { row: (i) => `clanClanListClanMarkImage${i}`, panel: "clanNonMemberClanMark" },
};
const SEARCH: BrowseNames = {
  rows: 8,
  name: (i) => `clanSearchClanLisClanName${i}`, day: (i) => `clanSearchClanListEntryDay${i}`, members: (i) => `clanSearchClanListEntryMember${i}`,
  scroll: "clanSearchClanListScrollList", viewAll: "clanSearchClanListViewAll",
  info: { name: "clanSearchClanNameValue", master: "clanSearchClanMasterValue", rank: "clanSearchClanRankValue", staff: "clanSearchClanStaffValue", order: "clanSearchClanOrderValue", exp: "clanSearchClanExpValue", address: "clanSearchAddressValue", intro: null },
  search: { edit: "clanSearchClanSearchInput", button: "clanSearchClanSearchButton" },
  mark: { row: (i) => `clanSearchClanListClanMarkImage${i}`, panel: "clanSearchClanMark" },
};

/** rows of the member list (info tab: 7) and of the management lists (12) */
const INFO_ROWS = 7, MANAGE_ROWS = 12;

/** a row's presence text (CLAN_STATE): "Canal%d Sala%d" for a room, channel shown 1-based [INFERIDO] */
function presenceText(str: (k: string, f: string) => string, st: ClanStatus): string {
  const [k, f] = presence(st);
  return k.endsWith("DECLARE_ROOM") ? str(k, f).replace("%d", String(st.channel + 1)).replace("%d", String(st.room)) : str(k, f);
}

export class ClanPage {
  private gui: I3Gui;
  private pop: I3Gui;
  private client: ClanClient | null = null;
  private conn: unknown = null;
  private off: (() => void) | null = null;
  private visible = false;
  private busy = false;
  // my account's clan (ENTER 770) and the lists of my clan
  private clanId = 0;
  private access = 0;
  private pending = 0;
  private detail: ClanDetail | null = null;
  private members: ClanMemberRow[] = [];
  private requests: ClanJoinRequest[] = [];
  private checked = new Set<string>();
  private reqChecked = new Set<string>();
  private memberTop = 0;
  private manageMemberTop = 0;
  private reqTop = 0;
  private reqSel = -1;
  private tab: Tab = "info";
  private infoSub: "member" | "history" = "member";
  private sub: Sub = "member";
  private dropdown: DropdownKind | null = null;
  private popup: Popup | null = null;
  private memo = 0;
  private authDraft = 0;
  private rankLimitDraft = 0;
  private joinPermDraft = 0;
  private noteTarget: 0 | 1 | 2 = 0;
  private inviteModalEl: HTMLDivElement | null = null;
  private nameBox: HTMLInputElement | null = null;
  private introBox: HTMLTextAreaElement | null = null;
  private memoBox: HTMLTextAreaElement | null = null;
  private noteMemoBox: HTMLTextAreaElement | null = null;
  private noticeBox: HTMLTextAreaElement | null = null;
  private guideBox: HTMLTextAreaElement | null = null;
  private chatInput: HTMLInputElement | null = null;
  private chatLogEl: HTMLElement | null = null;
  private chatLog: { nick: string; gm: boolean; nickColor: number; text: string }[] = [];
  private memberThumb: ((top: number, total: number, page: number) => void) | null = null;
  private manageThumb: ((top: number, total: number, page: number) => void) | null = null;
  private reqThumb: ((top: number, total: number, page: number) => void) | null = null;
  private outside: ClanBrowser;
  private search: ClanBrowser;
  private battle: ClanBattle;
  /** repaint of every button (its state sprite follows the access) */
  private repaints: (() => void)[] = [];

  static async create(ctx: PageCtx): Promise<ClanPage> {
    const [root, popRoot] = await Promise.all([loadPack("UI_Project_Clan"), jsonOnce<{ root: GNode }>(`${BASE}/UI_Project_Popup.json`)]);
    return new ClanPage(ctx, root.root, popRoot.root);
  }

  private constructor(private ctx: PageCtx, root: GNode, popRoot: GNode) {
    this.gui = pageGui(ctx, TEXTS);
    this.pop = pageGui(ctx, POP_TEXTS);
    buildWindows(this.gui, ctx, root, WINDOWS);
    buildWindows(this.pop, ctx, popRoot, POPUPS);
    for (const w of WINDOWS) this.hideMatching(this.gui, root, w, HIDDEN);
    for (const p of POPUPS) this.hideMatching(this.pop, popRoot, p, POP_HIDDEN);
    // the window roots cover the whole design and pass the pointer through; pointer-events is inherited, so the panels (and
    // every control in them) must say `auto` themselves or the controls get no clicks
    for (const w of WINDOWS) { const el = this.gui.get(w)?.el; if (el) el.style.pointerEvents = "none"; }
    for (const p of PANELS) { const el = this.gui.get(p)?.el; if (el) el.style.pointerEvents = "auto"; }
    const call = () => this.ctx.ctl.draw();
    const api = () => this.api();
    this.outside = new ClanBrowser(this.gui, NON_MEMBER, api, call, (what) => console.warn("[cross] clan list", what));
    this.search = new ClanBrowser(this.gui, SEARCH, api, call, (what) => console.warn("[cross] clan search", what));
    this.battle = new ClanBattle(this.ctx, this.gui, root, () => this.detail);
    this.wire();
  }

  /** hides the controls of window `name` (under `root`) whose names match `re` */
  private hideMatching(gui: I3Gui, root: GNode, name: string, re: RegExp): void {
    const f = locate(root, name);
    const walk = (n: GNode) => { if (re.test(n.name)) gui.hide(n.name); n.children?.forEach(walk); };
    if (f) walk(f.node);
  }

  private str(key: string, fallback: string): string { return this.ctx.str(key, fallback); }
  private say(text: string): void { this.ctx.ctl.say(text, true); }
  private draw(): void { this.ctx.ctl.draw(); }

  /** a button whose state sprite the paint refreshes (`on` false = greyed) */
  private button(gui: I3Gui, name: string, fn: () => void, on: () => boolean = () => true): void {
    this.repaints.push(gui.button(name, fn, on));
  }

  /** one-time wiring of every control (the handlers read the state when they run) */
  private wire(): void {
    const g = this.gui, p = this.pop;
    this.button(g, "clanClanListLeaveButton", () => this.close());
    this.button(g, "clanMemberLeaveButton", () => this.close());
    // no clan: create / join; the user tab is not ready (the exe's)
    this.button(g, "clanNonMemberClanCreate", () => this.openPopup("guide"));
    this.button(g, "clanNonMemberClanSubscription", () => this.joinButton());
    this.button(g, "clanUserListTab", () => this.say(this.str("STBL_IDX_CLAN_PREPARE_PLAN", "Daftar pengguna terhubung segera hadir.")));
    // member: tabs
    this.button(g, "clanInfoTab", () => this.setTab("info"));
    this.button(g, "clanBattleTab", () => this.setTab("battle"));
    this.button(g, "clanSearchTab", () => this.setTab("search"));
    this.button(g, "clanManagementTab", () => this.setTab("management"));
    this.button(g, "clanInfoHistory", () => { this.infoSub = "history"; this.draw(); });
    this.button(g, "clanInfoMember", () => { this.infoSub = "member"; this.draw(); });
    this.button(g, "clanInfoSecession", () => { if (isLeader(this.access)) this.askDissolve(); else this.askSecede(); });
    const scrollFn = g.scrollList("clanMemberListScrollList", (d) => {
      const max = Math.max(0, this.members.length - INFO_ROWS);
      this.memberTop = Math.max(0, Math.min(max, this.memberTop + d));
      this.draw();
    });
    this.memberThumb = (top, total, page) => scrollFn(top, total, page);
    const mlFrame = g.get("clanMemberListFrame")?.el;
    if (mlFrame) {
      mlFrame.addEventListener("wheel", (e) => {
        e.preventDefault();
        const max = Math.max(0, this.members.length - INFO_ROWS);
        this.memberTop = Math.max(0, Math.min(max, this.memberTop + Math.sign(e.deltaY)));
        this.draw();
      }, { passive: false });
    }
    this.chatLogEl = g.get("clanMyClanChatTextBox")?.el ?? null;
    this.renderChatLog();
    this.chatInput = g.edit("clanMyClanChatBox", {
      maxLength: 60,
      onEnter: (v) => {
        const msg = v.trim();
        if (!msg) return;
        this.api()?.chat(msg);
        if (this.chatInput) this.chatInput.value = "";
      },
    });
    if (this.chatInput) this.chatInput.placeholder = "Pesan untuk Clan (Enter)";
    // management sub-tabs
    this.button(g, "clanManagementWritingBoard", () => this.setSub("writing"));
    this.button(g, "clanManagementMember", () => this.setSub("member"));
    this.button(g, "clanManagementSubscription", () => this.setSub("subscription"));
    this.button(g, "clanManagementOthers", () => this.setSub("others"));
    this.button(g, "clanManagementWritingBoardNoticeModify", () => void this.saveText("notice"), () => canManage(this.access));
    this.button(g, "clanManagementWritingBoardGuideModify", () => void this.saveText("intro"), () => canManage(this.access));
    this.button(g, "clanManagementOthersDissolutionButton", () => this.askDissolve(), () => isLeader(this.access));
    this.button(g, "clanManagementOthersChangeClanMarkButton", () => void this.openChangeMark(), () => isLeader(this.access));
    this.button(g, "clanManagementOthersChangeClanNameButton", () => this.openChangeClanName(), () => isLeader(this.access));
    this.button(g, "clanManagementOthersSendNoteButton", () => this.openPopup("note"), () => isLeader(this.access));
    this.button(g, "clanManagementOthersModifyButton", () => void this.saveManagementRules(), () => isLeader(this.access));
    for (const { ctrl, bit } of AUTH_BITS) {
      onClick(g, ctrl, () => {
        if (!isLeader(this.access)) return;
        this.authDraft ^= bit;
        this.draw();
      });
    }
    this.button(g, "clanManagementOthersAdmissionLimitRankButton", () => this.toggleDropdown("rankLimit"), () => isLeader(this.access));
    onClick(g, "clanManagementOthersAdmissionLimitRankCombo", () => { if (isLeader(this.access)) this.toggleDropdown("rankLimit"); });
    this.button(g, "clanManagementOthersAdmissionLimitAgeButton1", () => this.toggleDropdown("joinPerm"), () => isLeader(this.access));
    onClick(g, "clanManagementOthersAdmissionLimitAgeCombo1", () => { if (isLeader(this.access)) this.toggleDropdown("joinPerm"); });
    // management member & subscription scrolling
    const manageScrollFn = g.scrollList("clanManagementListScrollList", (d) => {
      const max = Math.max(0, this.members.length - MANAGE_ROWS);
      this.manageMemberTop = Math.max(0, Math.min(max, this.manageMemberTop + d));
      this.draw();
    });
    this.manageThumb = (top, total, page) => manageScrollFn(top, total, page);
    g.get("clanManagementListFrame")?.el.addEventListener("wheel", (e) => {
      e.preventDefault();
      const max = Math.max(0, this.members.length - MANAGE_ROWS);
      this.manageMemberTop = Math.max(0, Math.min(max, this.manageMemberTop + Math.sign(e.deltaY)));
      this.draw();
    }, { passive: false });
    const reqScrollFn = g.scrollList("clanSubscriptionListScrollList", (d) => {
      const max = Math.max(0, this.requests.length - MANAGE_ROWS);
      this.reqTop = Math.max(0, Math.min(max, this.reqTop + d));
      this.draw();
    });
    this.reqThumb = (top, total, page) => reqScrollFn(top, total, page);
    g.get("clanSubscriptionListFrame")?.el.addEventListener("wheel", (e) => {
      e.preventDefault();
      const max = Math.max(0, this.requests.length - MANAGE_ROWS);
      this.reqTop = Math.max(0, Math.min(max, this.reqTop + Math.sign(e.deltaY)));
      this.draw();
    }, { passive: false });
    // member and request lists: check boxes (a row's name click checks it too)
    for (let i = 1; i <= MANAGE_ROWS; i++) {
      const member = () => this.members[this.manageMemberTop + i - 1]?.playerId.toString();
      const request = () => this.requests[this.reqTop + i - 1]?.playerId.toString();
      onClick(g, `clanManagementListCheck${i}`, () => this.toggle(this.checked, member()));
      onClick(g, `clanManagementListNick${i}`, () => this.toggle(this.checked, member()));
      onClick(g, `clanSubscriptionListCheck${i}`, () => this.toggle(this.reqChecked, request()));
      onClick(g, `clanSubscriptionListNick${i}`, () => { this.reqSel = this.reqTop + i - 1; this.toggle(this.reqChecked, request()); });
    }
    onClick(g, "clanManagementListHeadCheckAll", () => this.toggleAll(this.checked, this.members.map((m) => m.playerId.toString())));
    onClick(g, "clanSubscriptionListHeadCheckAll", () => this.toggleAll(this.reqChecked, this.requests.map((q) => q.playerId.toString())));
    this.button(g, "clanManagementInstructionButton", () => this.toggleDropdown("member"));
    onClick(g, "clanManagementInstructionCombo", () => this.toggleDropdown("member"));
    this.button(g, "clanSubscriptionInstructionButton", () => this.toggleDropdown("subscription"));
    onClick(g, "clanSubscriptionInstructionCombo", () => this.toggleDropdown("subscription"));
    // popups
    this.button(p, "clanCreateOk", () => this.openPopup("name"));
    this.button(p, "clanCreateCancel", () => this.openPopup(null));
    this.button(p, "clanInputInfoOk", () => this.nameNext());
    this.button(p, "clanInputInfoCancel", () => this.openPopup(null));
    this.button(p, "clanSubscriptionPopupOk", () => void this.join());
    this.button(p, "clanSubscriptionPopupCancel", () => this.openPopup(null));
    this.button(p, "clanSubscriberInfoPopupOk", () => this.openPopup(null));
    this.button(p, "clanSubscriberInfoPopupPrev", () => this.stepRequest(-1));
    this.button(p, "clanSubscriberInfoPopupNext", () => this.stepRequest(1));
    this.button(p, "clanManagementSendNoteTypeButton", () => this.toggleDropdown("noteTarget"));
    onClick(p, "clanManagementSendNoteTypeCombo", () => this.toggleDropdown("noteTarget"));
    this.button(p, "clanManagementSendNoteSending", () => void this.sendClanNote());
    this.button(p, "clanManagementSendNoteClear", () => { if (this.noteMemoBox) this.noteMemoBox.value = ""; });
    this.button(p, "clanManagementSendNoteClose", () => this.openPopup(null));
    this.nameBox = p.edit("clanInputInfoClanNameEdit", { maxLength: 17 });
    this.introBox = this.area(p, "clanInpuIntroduceValue", 255);
    this.memoBox = this.area(p, "clanSubscriptionPopupMemoEdit", 127);
    this.noteMemoBox = this.area(p, "clanManagementSendNoteMemoEdit", 120);
    this.noticeBox = this.area(g, "clanManagementWritingBoardNoticeTextBox", 255);
    this.guideBox = this.area(g, "clanManagementWritingBoardGuideTextBox", 255);
  }

  /** a multi-line box over an EditBox control (the exe's TextBox); `max` characters (the server's byte limit / 2) */
  private area(gui: I3Gui, name: string, max: number): HTMLTextAreaElement | null {
    const b = gui.get(name);
    if (!b) return null;
    const t = document.createElement("textarea");
    t.maxLength = max;
    t.style.cssText = `position:absolute;left:3px;top:2px;width:${b.node.w - 6}px;height:${b.node.h - 4}px;box-sizing:border-box;padding:0;border:0;outline:0;resize:none;background:transparent;font:inherit;color:#e4e4e4;`;
    t.addEventListener("click", (e) => e.stopPropagation());
    t.addEventListener("keydown", (e) => e.stopPropagation());
    b.el.appendChild(t);
    return t;
  }

  /** page "clan" (mbClan): the menu opens at the info tab; the membership is read from the server each time */
  private enter(): void {
    // no Game connection yet (the lobby is still connecting): the list and the clan cannot be read, so the page goes back
    // (deferred: say() and the back click redraw, and a redraw inside paint would come back here; visible keeps it to one back click)
    if (!this.api()) {
      this.visible = true;
      queueMicrotask(() => { this.say(this.str("STBL_IDX_CLAN_MESSAGE_PLEASE_WAIT", "Please wait a moment.")); this.close(); });
      return;
    }
    this.visible = true;
    this.tab = "info";
    this.infoSub = "member";
    this.sub = "member";
    void this.refresh();
  }

  /** page left (Sair / back, or the controller's close): the popups and the lists dropped; the controller sends the clan leave (771) */
  private leave(): void {
    this.visible = false;
    this.popup = null;
    this.dropdown = null;
    this.closeInviteModal();
    this.checked.clear(); this.reqChecked.clear();
    this.outside.reset(); this.search.reset();
  }

  /** Sair / back: the controller's back button closes the page (closeMenu: clan leave 771, then the lobby) */
  private close(): void { this.ctx.ctl.click("main", MAIN_BUTTONS.back); }

  /** ClanClient on the live Game connection: one per connection, its pushes (824, 832, 835..) reach the page at any time */
  private api(): ClanClient | null {
    const conn = this.ctx.ctl.session?.connection ?? null;
    if (!conn || !conn.isOpen) return null;
    if (conn !== this.conn) {
      this.off?.(); this.client?.dispose();
      this.conn = conn;
      this.client = new ClanClient(conn);
      this.off = this.client.on((ev) => this.onPush(ev));
    }
    return this.client;
  }

  /** pushes: 824 puts me in the clan; a removal or a role change reads the clan again */
  private onPush(ev: ClanEvent): void {
    switch (ev.type) {
      case "accept-result":
        this.pending = 0;
        this.clanId = ev.clan.id; this.access = CLAN_ACCESS.NORMAL;
        this.syncProfile(ev.clan.id, CLAN_ACCESS.NORMAL, ev.clan.name);
        break;
      case "deported":
        this.clanLost();
        return;
      case "master": case "staff": case "regular": case "member-insert": case "member-leave": case "member-status":
        break;
      case "chat": case "page-chat":
        this.chatLog.push(ev.msg);
        if (this.chatLog.length > 80) this.chatLog.shift();
        this.renderChatLog();
        return;
      default:
        return;
    }
    if (this.visible) void this.refresh();
    this.draw();
  }

  /** the account has no clan (kicked, left, dissolved): the lists dropped, the profile cleared */
  private clanLost(): void {
    this.clanId = 0; this.access = 0; this.detail = null; this.members = []; this.requests = [];
    this.checked.clear(); this.reqChecked.clear();
    this.syncProfile(0, 0, "");
    this.outside.reset(); this.search.reset();
    this.battle.reset();
    this.tab = "info";
    this.draw();
  }

  /** the account's clan fields in the profile (the chrome's clan label reads clanName): clanId, clanAccess, clanName */
  private syncProfile(clanId: number, access: number, name: string): void {
    const s = this.ctx.ctl.session, p = s?.player.state.profile;
    if (!s || !p) return;
    s.player.dispatch({ type: "profile", basic: { ...p, clanId, clanAccess: access, clanName: name } });
  }

  /** 769: the membership (clanId, access; a pending applicant has an id with access 0) and the data of the menu */
  private async refresh(): Promise<void> {
    const c = this.api();
    if (!c || this.busy) return;
    const r = await c.enter();
    if (!r.ok || !r.data) { this.draw(); return; }
    const e = r.data;
    const had = this.clanId;
    this.clanId = e.clanId; this.access = e.access;
    this.pending = e.clanId && !e.access ? e.clanId : 0;
    if (e.clanId && e.access) {
      await this.loadMine(c);
    } else {
      this.detail = null; this.members = []; this.requests = [];
      this.checked.clear(); this.reqChecked.clear();
      if (had) this.syncProfile(0, 0, "");
      if (!this.outside.count) void this.outside.loadNext();
    }
    this.draw();
  }

  /** my clan: detail (800), every member page (802 / 804), the requests when leader or staff (816 / 818) */
  private async loadMine(c: ClanClient): Promise<void> {
    const d = await c.detail(this.clanId);
    this.detail = d.ok && d.data ? d.data : null;
    if (this.detail) this.syncRuleDrafts(this.detail);
    const mc = await c.memberContext();
    const pages = mc.ok && mc.data ? mc.data.pages : 0;
    const rows: ClanMemberRow[] = [];
    for (let p = 0; p < pages; p++) {
      const m = await c.memberList(p);
      if (!m.ok || !m.data) break;
      rows.push(...m.data.members);
    }
    rows.sort((a, b) => {
      const ra = a.access === CLAN_ACCESS.LEADER ? 0 : a.access === CLAN_ACCESS.STAFF ? 1 : 2;
      const rb = b.access === CLAN_ACCESS.LEADER ? 0 : b.access === CLAN_ACCESS.STAFF ? 1 : 2;
      if (ra !== rb) return ra - rb;
      const oa = a.status.state !== 3 ? 0 : 1;
      const ob = b.status.state !== 3 ? 0 : 1;
      if (oa !== ob) return oa - ob;
      if (b.rank !== a.rank) return b.rank - a.rank;
      return a.nick.localeCompare(b.nick);
    });
    this.members = rows;
    this.requests = [];
    if (canManage(this.access)) {
      const rc = await c.requestContext();
      const pg = rc.ok && rc.data ? rc.data.pages : 0;
      for (let p = 0; p < pg; p++) {
        const q = await c.requestList(p);
        if (!q.ok || !q.data) break;
        this.requests.push(...q.data.requests);
      }
    }
    if (this.detail) this.syncProfile(this.clanId, this.access, this.detail.name);
  }

  // ---- no-clan window ----

  /** Aliste-se: a pending applicant cancels it (814); otherwise the picked clan gets the request memo (812) */
  private joinButton(): void {
    if (this.pending) {
      this.confirm(this.str("STBL_IDX_CLAN_MESSAGE_CANCEL_SUBSCRIPTION_Q", "Do you wish to cancel the pending order?"), () => void this.cancelJoin());
      return;
    }
    const id = this.outside.pickedId;
    if (!id) { this.say(this.str("STBL_IDX_CLAN_CHOOSE_CLAN", "Please choose a clan to join.")); return; }
    this.memo = id;
    this.openPopup("memo");
  }

  private async cancelJoin(): Promise<void> {
    const c = this.api();
    if (!c || this.busy) return;
    this.busy = true;
    try {
      const r = await c.cancelJoin();
      if (r.ok) { this.pending = 0; this.say(this.str("STBL_IDX_CLAN_CAPTION_CANCEL_REQUEST_SUCCESS", "Registration request cancellation completed.")); }
      else this.say(this.str(...failText("cancelJoin", r.err)));
    } catch (e) { console.warn("[cross] clan cancel", e); this.say(this.str(...failText("cancelJoin", 0))); }
    finally { this.busy = false; this.draw(); }
  }

  /** 812: the request for the picked clan with its memo */
  private async join(): Promise<void> {
    const c = this.api();
    if (!c || this.busy) return;
    const text = this.memoBox?.value ?? "";
    this.busy = true;
    try {
      const r = await c.requestJoin(this.memo, text);
      if (r.ok) {
        this.pending = this.memo;
        this.openPopup(null);
        this.say(this.str("STBL_IDX_CLAN_CAPTION_SUBSCRIPTION_SUCCESS", "The clan registration was completed successfully."));
      } else this.say(this.str(...failText("join", r.err)));
    } catch (e) { console.warn("[cross] clan join", e); this.say(this.str(...failText("join", 0))); }
    finally { this.busy = false; this.draw(); }
  }

  /** name popup OK: the name is checked here, then the emblem picker; its OK sends the create (806) */
  private nameNext(): void {
    if (!(this.nameBox?.value ?? "").trim()) { this.say(this.str("STBL_IDX_CLAN_MESSAGE_PLEASE_INPUT_NAME", "Enter the clan name.")); return; }
    this.openPopup(null);
    void clanMarkPicker(this.ctx).then((p) => p.show("create", null, this.markHooks((logo) => void this.create(logo))));
  }

  /** the picker's OK and its overlap check (856) for this page; `ok` is the action the OK runs */
  private markHooks(ok: (logo: number) => void): MarkHooks {
    return { ok, check: (logo) => void this.checkMark(logo) };
  }

  /** 856 from the emblem picker: the message says whether the emblem is free */
  private async checkMark(logo: number): Promise<void> {
    const s = this.ctx.ctl.session;
    if (s) this.say(await checkClanMark(s, logo));
  }

  private syncRuleDrafts(d: ClanDetail): void {
    this.authDraft = d.authority;
    this.rankLimitDraft = d.rankLimit;
    this.joinPermDraft = d.joinPermission;
  }

  /** management "Ganti emblem": requires 1600052 coupon; opens picker on clan's current emblem */
  private async openChangeMark(): Promise<void> {
    const s = this.ctx.ctl.session;
    if (!s) return;
    if (!clanMarkItem(s)) {
      this.confirm("Kamu belum memiliki item kupon Change Clan Mark (Ganti Emblem) di Inventori. Buka Toko sekarang?", () => this.ctx.ctl.click("main", MAIN_BUTTONS.shop));
      return;
    }
    const p = await clanMarkPicker(this.ctx);
    p.show("change", decodeClanMark(this.detail?.logo ?? CLAN_MARK_DEFAULT), this.markHooks((logo) => void this.changeMark(logo)));
  }

  /** management "Ganti Nama Clan": uses 1600051 coupon via Neon item modal or offers Shop shortcut */
  private openChangeClanName(): void {
    const s = this.ctx.ctl.session;
    if (!s) return;
    const item = [...s.player.state.inventory.values()].find((it) => useEffectOf(it.itemId) === 1600051);
    if (!item) {
      this.confirm("Kamu belum memiliki item kupon Change Clan Name (Ganti Nama Clan) di Inventori. Buka Toko sekarang?", () => this.ctx.ctl.click("main", MAIN_BUTTONS.shop));
      return;
    }
    openNeonUseItemModal(this.ctx.ctl, item);
  }

  /** 868: save authority / rank limit / join permission (leader only) */
  private async saveManagementRules(): Promise<void> {
    const c = this.api();
    const d = this.detail;
    if (!c || !d || this.busy || !isLeader(this.access)) return;
    this.busy = true;
    try {
      const r = await c.replaceManagement({
        authority: this.authDraft,
        rankLimit: this.rankLimitDraft,
        maxAge: d.maxAge,
        minAge: d.minAge,
        join: this.joinPermDraft,
      });
      if (r.ok) {
        d.authority = this.authDraft;
        d.rankLimit = this.rankLimitDraft;
        d.joinPermission = this.joinPermDraft;
        this.say("Pengaturan clan berhasil disimpan.");
      } else {
        this.say(this.str(...failText("manage", r.err)));
      }
    } catch (e) {
      console.warn("[cross] clan manage", e);
      this.say(this.str(...failText("manage", 0)));
    } finally {
      this.busy = false;
      this.draw();
    }
  }

  /** 892: send mass clan note to members (leader only) */
  private async sendClanNote(): Promise<void> {
    const c = this.api();
    if (!c || this.busy || !isLeader(this.access)) return;
    const text = (this.noteMemoBox?.value ?? "").trim();
    if (!text) {
      this.say("Masukkan isi pesan terlebih dahulu.");
      return;
    }
    this.busy = true;
    try {
      const r = await c.clanNote(this.noteTarget, text);
      if (r.ok) {
        if (this.noteMemoBox) this.noteMemoBox.value = "";
        this.openPopup(null);
        this.say(`Pesan kotak surat terkirim ke ${r.data?.count ?? 0} anggota clan.`);
      } else {
        this.say(this.str(...failText("note", r.err)));
      }
    } catch (e) {
      console.warn("[cross] clan note", e);
      this.say(this.str(...failText("note", 0)));
    } finally {
      this.busy = false;
      this.draw();
    }
  }

  private closeInviteModal(): void {
    this.inviteModalEl?.remove();
    this.inviteModalEl = null;
  }

  /** Opens inline dialog to search & invite an online player (888). */
  private openInviteModal(): void {
    this.closeInviteModal();
    const back = document.createElement("div");
    back.style.cssText = "position:fixed;inset:0;z-index:130;background:rgba(4,7,12,0.78);display:flex;align-items:center;justify-content:center;padding:16px;";
    back.innerHTML = `
      <div style="width:min(380px,92vw);background:#121b29;border:1px solid rgba(148,163,184,0.35);border-radius:8px;color:#f1f5f9;font-family:Arial,sans-serif;box-shadow:0 18px 48px rgba(0,0,0,0.75);overflow:hidden;">
        <div style="padding:12px 16px;background:#0b121d;border-bottom:1px solid rgba(255,255,255,0.1);font-weight:700;font-size:15px;">Undang Pemain ke Clan</div>
        <div style="padding:14px 16px;display:flex;flex-direction:column;gap:10px;">
          <label for="cx-cl-inv-nick" style="font-size:13px;font-weight:700;color:#cbd5e1;">Nickname Pemain</label>
          <input id="cx-cl-inv-nick" type="text" maxlength="16" placeholder="Masukkan nickname pemain..." style="width:100%;box-sizing:border-box;min-height:44px;padding:8px 12px;border-radius:6px;border:1px solid rgba(255,255,255,0.2);background:#090f18;color:#f8fafc;font-size:14px;" />
          <div id="cx-cl-inv-msg" style="font-size:12.5px;min-height:1.2em;color:#67e8f9;font-weight:600;"></div>
        </div>
        <div style="padding:10px 16px;background:#0b121d;border-top:1px solid rgba(255,255,255,0.1);display:flex;justify-content:flex-end;gap:8px;">
          <button type="button" id="cx-cl-inv-close" style="min-height:44px;padding:0 16px;border-radius:6px;border:1px solid rgba(255,255,255,0.2);background:#1e293b;color:#f1f5f9;font-weight:700;cursor:pointer;">Tutup</button>
          <button type="button" id="cx-cl-inv-send" style="min-height:44px;padding:0 16px;border-radius:6px;border:1px solid #06b6d4;background:#0891b2;color:#fff;font-weight:700;cursor:pointer;">Kirim Undangan</button>
        </div>
      </div>`;
    const inp = back.querySelector<HTMLInputElement>("#cx-cl-inv-nick")!;
    const msgEl = back.querySelector<HTMLDivElement>("#cx-cl-inv-msg")!;
    const sendBtn = back.querySelector<HTMLButtonElement>("#cx-cl-inv-send")!;
    back.onclick = (e) => { if (e.target === back) this.closeInviteModal(); };
    back.querySelector<HTMLButtonElement>("#cx-cl-inv-close")!.onclick = () => this.closeInviteModal();
    inp.onkeydown = (e) => { e.stopPropagation(); if (e.key === "Enter") sendBtn.click(); };
    sendBtn.onclick = async () => {
      const nick = inp.value.trim();
      const conn = this.ctx.ctl.session?.connection;
      const c = this.api();
      if (!nick || !conn?.isOpen || !c) {
        msgEl.style.color = "#fca5a5";
        msgEl.textContent = "Masukkan nickname pemain yang valid.";
        return;
      }
      sendBtn.disabled = true;
      msgEl.style.color = "#67e8f9";
      msgEl.textContent = `Mencari "${nick}"...`;
      try {
        const found = await findUser(conn, nick);
        if (!found) {
          msgEl.style.color = "#fca5a5";
          msgEl.textContent = `Pemain "${nick}" tidak ditemukan atau sedang offline.`;
          return;
        }
        const r = await c.invite();
        if (r.ok) {
          msgEl.style.color = "#4ade80";
          msgEl.textContent = `Undangan clan berhasil dikirim ke "${nick}"!`;
          inp.value = "";
        } else {
          msgEl.style.color = "#fca5a5";
          msgEl.textContent = this.str(...failText("invite", r.err));
        }
      } catch {
        msgEl.style.color = "#fca5a5";
        msgEl.textContent = "Gagal mengirim undangan clan.";
      } finally {
        sendBtn.disabled = false;
      }
    };
    this.ctx.layer.appendChild(back);
    this.inviteModalEl = back;
    setTimeout(() => inp.focus(), 20);
  }

  /** 1052 with the emblem (the change item 1600052 is needed; the server checks the owner and that the emblem is free) */
  private async changeMark(logo: number): Promise<void> {
    const s = this.ctx.ctl.session;
    if (!s) return;
    const item = clanMarkItem(s);
    if (!item) { this.say(this.str("STBL_IDX_CLAN_CHANGE_CLAN_MARK_NEED_ITEM", "You need the emblem exchange item.")); return; }
    const err = await applyClanMark(s, item, logo);
    if (err) { this.say(err); return; }
    if (this.detail) this.detail.logo = logo;
    const p = s.player.state.profile;
    if (p) s.player.dispatch({ type: "profile", basic: { ...p, clanLogo: logo } });
    void clanMarkPicker(this.ctx).then((pk) => pk.close());
    this.say(this.str("STBL_IDX_CLAN_CHANGE_CLAN_MARK_OK", "Emblem changed."));
    this.draw();
  }

  /** 806: name + intro + emblem (server socialHandlers.ts reads the emblem after the intro [INFERIDO]) */
  private async create(logo: number): Promise<void> {
    const c = this.api();
    if (!c || this.busy) return;
    const name = (this.nameBox?.value ?? "").trim(), intro = this.introBox?.value ?? "";
    if (!name) { this.say(this.str("STBL_IDX_CLAN_MESSAGE_PLEASE_INPUT_NAME", "Enter the clan name.")); return; }
    this.busy = true;
    try {
      const r = await c.create(name, intro, logo);
      if (!r.ok || !r.data) { this.say(this.str(...failText("create", r.err))); return; }
      void clanMarkPicker(this.ctx).then((p) => p.close());
      this.openPopup(null);
      this.clanId = r.data.id; this.access = CLAN_ACCESS.LEADER; this.pending = 0;
      this.outside.reset();
      this.syncProfile(r.data.id, CLAN_ACCESS.LEADER, r.data.name);
      await this.loadMine(c);
      this.say(this.str("STBL_IDX_CLAN_CAPTION_COMPLETE_CREATING", "Clan created!"));
    } catch (e) {
      // timeout / socket error (a duplicate name gets 807 0x8000105a: failText above)
      console.warn("[cross] clan create", e);
      this.say(this.str(...failText("create", 0)));
    } finally { this.busy = false; this.draw(); }
  }

  // ---- member window ----

  private setTab(t: Tab): void {
    if (t === "management" && !canManage(this.access)) { this.say(this.str("STBL_IDX_CLAN_REQUIRE_MASTER_OR_STAFF", "Requires authorization from the Leader or Assistant.")); return; }
    this.tab = t;
    if (t === "search") { this.search.reset(); void this.search.loadNext(); }
    if (t === "battle") this.battle.enter();
    this.draw();
  }

  private setSub(s: Sub): void {
    if (s === "others" && !isLeader(this.access)) { this.say("Hanya Ketua Clan yang dapat mengubah pengaturan ini."); return; }
    this.sub = s;
    this.tab = "management";
    if (s === "writing" && this.detail) {
      if (this.noticeBox) this.noticeBox.value = this.detail.news;
      if (this.guideBox) this.guideBox.value = this.detail.info;
    }
    if (s === "others" && this.detail) {
      this.syncRuleDrafts(this.detail);
    }
    this.dropdown = null;
    this.draw();
  }

  private toggle(set: Set<string>, key: string | undefined): void {
    if (!key) return;
    if (set.has(key)) set.delete(key); else set.add(key);
    this.draw();
  }

  private toggleAll(set: Set<string>, keys: string[]): void {
    const all = keys.length > 0 && keys.every((k) => set.has(k));
    set.clear();
    if (!all) keys.forEach((k) => set.add(k));
    this.draw();
  }

  private askSecede(): void {
    if (!this.clanId) return;
    this.confirm(this.str("STBL_IDX_CLAN_MESSAGE_SECESSION_Q", "Do you want to leave the clan?"), () => void this.secede());
  }

  /** 828: a member leaves; the owner cannot (the server answers 0x8000105e) */
  private async secede(): Promise<void> {
    const c = this.api();
    if (!c || this.busy) return;
    this.busy = true;
    try {
      const r = await c.secede();
      if (r.ok) { this.clanLost(); this.say(this.str("STBL_IDX_CLAN_CAPTION_SECESSION_SUCCESS", "Successfully left the clan.")); void this.refresh(); }
      else this.say(this.str(...failText("secede", r.err)));
    } catch (e) { console.warn("[cross] clan secede", e); this.say(this.str(...failText("secede", 0))); }
    finally { this.busy = false; this.draw(); }
  }

  private askDissolve(): void {
    if (!isLeader(this.access)) return;
    this.confirm(this.str("STBL_IDX_CLAN_MESSAGE_DISSOLUTION_Q", "Are you sure you want to delete the clan?"), () => void this.dissolve());
  }

  /** 808: the owner deletes the clan */
  private async dissolve(): Promise<void> {
    const c = this.api();
    if (!c || this.busy) return;
    this.busy = true;
    try {
      const r = await c.close();
      if (r.ok) { this.clanLost(); this.say(this.str("STBL_IDX_CLAN_CAPTION_DISSOLUTION_SUCCESS", "The clan was broken up.")); void this.refresh(); }
      else this.say(this.str(...failText("close", r.err)));
    } catch (e) { console.warn("[cross] clan close", e); this.say(this.str(...failText("close", 0))); }
    finally { this.busy = false; this.draw(); }
  }

  /** 858 notice / 860 intro: the leader or staff; the detail is read again after the save */
  private async saveText(which: "notice" | "intro"): Promise<void> {
    const c = this.api();
    if (!c || this.busy || !canManage(this.access)) return;
    const text = (which === "notice" ? this.noticeBox?.value : this.guideBox?.value) ?? "";
    this.busy = true;
    try {
      const r = which === "notice" ? await c.replaceNotice(text) : await c.replaceIntro(text);
      if (r.ok) { await this.loadMine(c); this.say(this.str("STBL_IDX_CLAN_CAPTION_MODIFY_SUCCESS", "Change made.")); }
      else this.say(this.str(...failText(which, r.err)));
    } catch (e) { console.warn("[cross] clan text", e); this.say(this.str(...failText(which, 0))); }
    finally { this.busy = false; this.draw(); }
  }

  private toggleDropdown(which: DropdownKind): void {
    this.dropdown = this.dropdown === which ? null : which;
    this.draw();
  }

  /** 830 / 836 / 839 / 833 on the checked rows; each row must have the access the action's target needs */
  private async memberAction(a: MemberActionDef): Promise<void> {
    const c = this.api();
    if (!c || this.busy) return;
    const picked = this.members.filter((m) => this.checked.has(m.playerId.toString()) && m.access !== CLAN_ACCESS.LEADER && (a.id === "deport" || a.id === "master" || m.access === a.target));
    if (!picked.length) { this.say(this.str("STBL_IDX_CLAN_SELECTED_MEMBER", "Pilih anggota terlebih dahulu.")); return; }
    if (a.id === "master" && picked.length !== 1) { this.say(this.str("STBL_IDX_CLAN_MESSAGE_COMMISSION_MASTER_ONLY", "Pilih tepat satu anggota untuk menyerahkan jabatan Ketua.")); return; }
    const ids = picked.map((m) => m.playerId);
    const runAction = async () => {
      this.busy = true;
      try {
        if (a.id === "master") {
          const r = await c.commissionMaster(ids[0]);
          if (r.ok) { this.checked.clear(); this.say(this.str("STBL_IDX_CLAN_CAPTION_COMMISION_MASTER_SUCCESS", "Kepemimpinan clan berhasil diserahkan.")); await this.refresh(); }
          else this.say(this.str(...failText("master", r.err)));
        } else {
          const r = a.id === "deport" ? await c.deport(ids) : a.id === "staff" ? await c.commissionStaff(ids) : await c.commissionRegular(ids);
          if (r.ok && r.data && r.data.count > 0) { this.checked.clear(); await this.loadMine(c); }
          else this.say(this.str(...failText(a.id, r.err)));
        }
      } catch (e) { console.warn("[cross] clan member action", e); this.say(this.str(...failText(a.id, 0))); }
      finally { this.busy = false; this.draw(); }
    };
    if (a.id === "master") {
      this.confirm(`Serahkan jabatan Ketua Clan kepada ${picked[0].nick}?`, () => void runAction());
      return;
    }
    await runAction();
  }

  /** 822 accept / 825 deny of the checked requests */
  private async requestAction(accept: boolean): Promise<void> {
    const c = this.api();
    if (!c || this.busy) return;
    const ids = this.requests.filter((q) => this.reqChecked.has(q.playerId.toString())).map((q) => q.playerId);
    if (!ids.length) { this.say(this.str("STBL_IDX_CLAN_SELECTED_USER", "Select an order.")); return; }
    const op: ClanOp = accept ? "accept" : "deny";
    this.busy = true;
    try {
      const r = accept ? await c.accept(ids) : await c.deny(ids);
      if (r.ok && r.data && r.data.count > 0) { this.reqChecked.clear(); await this.loadMine(c); }
      else this.say(this.str(...failText(op, r.err)));
    } catch (e) { console.warn("[cross] clan request", e); this.say(this.str(...failText(op, 0))); }
    finally { this.busy = false; this.draw(); }
  }

  /** the request detail popup: Informações (the picked request), Prev / Next walk the list */
  private openRequest(): void {
    if (this.reqSel < 0) this.reqSel = this.requests.findIndex((q) => this.reqChecked.has(q.playerId.toString()));
    if (this.reqSel < 0 || !this.requests[this.reqSel]) { this.say(this.str("STBL_IDX_CLAN_SELECTED_USER", "Select an order.")); return; }
    this.openPopup("request");
  }

  private stepRequest(d: number): void {
    const n = this.requests.length;
    if (!n) return;
    this.reqSel = (this.reqSel + d + n) % n;
    this.draw();
  }

  private confirm(text: string, go: () => void): void {
    this.ctx.ctl.msg = { text, onOk: go, onCancel: () => {} };
    this.draw();
  }

  /** the popup on top (or none); a new input popup starts empty */
  private openPopup(p: Popup | null): void {
    this.popup = p;
    this.dropdown = null;
    if (p === "name") { if (this.nameBox) this.nameBox.value = ""; if (this.introBox) this.introBox.value = ""; }
    if (p === "memo" && this.memoBox) this.memoBox.value = "";
    if (p === "note" && this.noteMemoBox) { this.noteMemoBox.value = ""; this.noteTarget = 0; }
    this.draw();
  }

  // ---- paint ----

  /** the windows, popups and lists as the state says; the controller draws once per change. Shown while the page is "clan" */
  paint(): void {
    const on = this.ctx.ctl.page === "clan";
    if (on && !this.visible) this.enter();
    else if (!on && this.visible) this.leave();
    this.api();
    const member = !!this.clanId && !!this.access;
    // the battle lobby step replaces the clan window while the battle tab has a team
    const lobby = this.visible && member && this.tab === "battle" && this.battle.inLobby();
    this.gui.show("ClanNonMemberWin", this.visible && !member);
    this.gui.show("ClanMemberWin", this.visible && member && !lobby);
    this.battle.paintLobby(lobby);
    this.pop.show("clanCreatePopup", this.visible && this.popup === "guide");
    this.pop.show("clanInputInfoPopup", this.visible && this.popup === "name");
    this.pop.show("clanSubscriptionPopup", this.visible && this.popup === "memo");
    this.pop.show("clanSubscriberInfoPopup", this.visible && this.popup === "request");
    this.pop.show("clanManagementSendNotePopup", this.visible && this.popup === "note");
    if (!this.visible) return;
    for (const r of this.repaints) r();
    this.pop.setText("clanCreateGuideValue", CREATE_GUIDE);
    if (member) this.paintMember(); else this.paintOutside();
    this.paintPopup();
    // clan grade / master rank cells (static sprites, clanMyClanRankImage and the like) drawn at the screen size
    paintNodeIcons(this.gui);
    paintNodeIcons(this.pop);
  }

  private paintOutside(): void {
    const g = this.gui;
    g.show("clanClanListPhase", true);
    g.show("clanUserListPhase", false);
    this.outside.paint();
    g.setText("clanNonMemberClanSubscription", this.pending ? "Batalkan Daftar" : this.str("STBL_IDX_CLAN_JOINING", "Daftar Gabung"));
    if (this.pending) {
      g.setText("clanNonMemberClanIntroduceValue", `Pendaftaran kamu ke Clan #${this.pending} sedang menunggu persetujuan. Klik 'Batalkan Daftar' untuk membatalkan.`);
    } else if (!this.outside.detail) {
      g.setText("clanNonMemberClanIntroduceValue", this.str("STBL_IDX_CLAN_CHOOSE_CLAN_IN_LIST", "Pilih clan dari daftar untuk melihat info & mendaftar."));
    }
  }

  private setActiveMark(name: string, active: boolean): void {
    const el = this.gui.get(name)?.el;
    if (el) el.dataset.active = active ? "1" : "0";
  }

  private renderChatLog(): void {
    const el = this.chatLogEl;
    if (!el) return;
    const lines = [`<div class="cx-clan-chat-hint">Chat Clan: hanya anggota online yang lihat.</div>`];
    for (const m of this.chatLog) {
      const col = m.gm ? "#fbbf24" : nickCss(m.nickColor);
      lines.push(`<div class="cx-clan-chat-line"><span style="color:${col};font-weight:700">[${escapeHtml(m.nick)}]</span> ${escapeHtml(m.text)}</div>`);
    }
    el.innerHTML = lines.join("");
    el.scrollTop = el.scrollHeight;
  }

  private paintMember(): void {
    const g = this.gui, d = this.detail;
    const pr = this.ctx.ctl.session?.player.state.profile;
    if (d && pr) {
      if (pr.clanName && d.name !== pr.clanName) d.name = pr.clanName;
      if (pr.clanLogo && d.logo !== pr.clanLogo) d.logo = pr.clanLogo;
    }
    g.setText("clanManagementCaption", d?.name || "Informasi Clan");
    setTab(g, "clanInfoTab", this.tab === "info");
    setTab(g, "clanSearchTab", this.tab === "search");
    setTab(g, "clanManagementTab", this.tab === "management");
    setTab(g, "clanBattleTab", this.tab === "battle");
    this.setActiveMark("clanInfoTab", this.tab === "info");
    this.setActiveMark("clanBattleTab", this.tab === "battle");
    this.setActiveMark("clanSearchTab", this.tab === "search");
    this.setActiveMark("clanManagementTab", this.tab === "management");
    g.show("clanInfoPhase", this.tab === "info");
    g.show("clanSearchPhase", this.tab === "search");
    g.show("clanManagementPhase", this.tab === "management");
    g.show("clanBattlePhase", this.tab === "battle");
    // my clan (left window)
    const staffCount = this.members.filter((m) => m.access === CLAN_ACCESS.STAFF).length;
    g.setText("clanMyClanNameValue", d?.name ?? "");
    g.setColor("clanMyClanNameValue", d ? (d.nameColor ? nickCss(d.nameColor) : "#fbbf24") : "#f8fafc");
    g.setText("clanMyClanPointValue", d ? String(staffCount) : "");
    g.setColor("clanMyClanPointValue", "#f8fafc");
    g.setText("clanMyClanMasterValue", d?.ownerNick ?? "");
    g.setColor("clanMyClanMasterValue", d ? nickCss(d.ownerNickColor) : "#f8fafc");
    g.show("clanMyClanMasterRankImage", !!d);
    if (d) paintShapeIndex(g, "clanMyClanMasterRankImage", d.ownerRank, LEVEL_ICON.cell, LEVEL_ICON.tex);
    g.setText("clanMyClanRankValue", d ? clanGradeLabel(d.rank, d.unit) : "");
    g.setColor("clanMyClanRankValue", "#f8fafc");
    g.show("clanMyClanRankImage", !!d);
    if (d) {
      const rb = g.get("clanMyClanRankImage");
      const imgs = rb?.node.images;
      const im = imgs?.[Math.max(0, Math.min(imgs.length - 1, d.rank))];
      if (rb && im) paintIconRect(g, "clanMyClanRankImage", { tex: im[0], u: im[3], v: im[4], w: im[5], h: im[6] });
    }
    g.setText("clanMyClanStaffValue", d ? `${d.members} / ${d.maxPlayers}` : "");
    g.setColor("clanMyClanStaffValue", "#f8fafc");
    g.setText("clanMyClanOrderValue", d ? `${d.wins} M / ${d.loses} K` : "");
    g.setColor("clanMyClanOrderValue", "#f8fafc");
    const prevExp = d?.prevExp ?? 0;
    const nextExp = d?.nextExp && d.nextExp > 0 ? d.nextExp : Math.max((d?.exp ?? 0) + 10000, ((d?.rank ?? 0) + 1) * 50000);
    const pct = d ? Math.max(0, Math.min(1, (d.exp - prevExp) / Math.max(1, nextExp - prevExp))) : 0;
    const expBar = g.get("clanMyClanExpBar")?.el;
    if (expBar) expBar.style.width = `${Math.round(pct * 202)}px`;
    g.setText("clanMyClanExpValue", d ? `${d.exp} / ${nextExp}` : "");
    g.setColor("clanMyClanExpValue", "#e2e8f0");
    g.setText("clanMyClanAddressValue", d ? formatClanBirth(d.createDate) : "");
    g.setColor("clanMyClanAddressValue", "#e2e8f0");
    paintMark(g, "clanMyClanClanMark", d ? d.logo : null);
    if (this.tab === "info") {
      g.setText("clanInfoSecession", isLeader(this.access) ? "Bubarkan Clan" : "Keluar Clan");
      this.setActiveMark("clanInfoMember", this.infoSub === "member");
      this.setActiveMark("clanInfoHistory", this.infoSub === "history");
      g.show("clanInfoMemberPhase", this.infoSub === "member");
      g.show("clanInfoHistoryPhase", this.infoSub === "history");
      if (this.infoSub === "member") {
        this.paintBestList();
        this.paintInfoList();
      } else {
        this.paintInfoHistory();
      }
    }
    if (this.tab === "search") this.search.paint();
    if (this.tab === "management") this.paintManagement();
    if (this.tab === "battle") this.battle.paintPhase();
  }

  private paintBestList(): void {
    const g = this.gui, d = this.detail;
    const hi = d?.highlights;
    for (let i = 1; i <= 5; i++) {
      const cat = SOROTAN_CATS[i - 1];
      const h = hi?.[i - 1];
      const nick = h?.nick || d?.ownerNick || "-";
      const val = h ? (i === 4 ? (h.value / 100).toFixed(2) : String(h.value)) : (i === 4 ? "0.00" : "0");
      g.setText(`clanBestListTitle${i}`, cat);
      g.setColor(`clanBestListTitle${i}`, "#cbd5e1");
      g.setText(`clanBestListSeasonMember${i}`, nick);
      g.setColor(`clanBestListSeasonMember${i}`, h?.nickColor ? nickCss(h.nickColor) : "#fbbf24");
      g.setText(`clanBestListTopMember${i}`, val);
      g.setColor(`clanBestListTopMember${i}`, "#f8fafc");
    }
  }

  private paintInfoHistory(): void {
    const g = this.gui, d = this.detail;
    const matches = d?.matches ?? 0, wins = d?.wins ?? 0, loses = d?.loses ?? 0;
    const wr = matches > 0 ? `${Math.round((wins * 100) / matches)}%` : "0%";
    const rows: [string, string, string][] = [
      ["Match", `${matches} Pertandingan`, wr],
      ["Menang", `${wins} Kemenangan`, `${d ? d.wins : 0} Total`],
      ["Kalah", `${loses} Kekalahan`, `${d ? d.loses : 0} Total`],
      ["EXP Clan", d ? String(d.exp) : "0", d?.clanRank ? `#${d.clanRank}` : "-"],
    ];
    for (let i = 1; i <= 4; i++) {
      const [t, s, r] = rows[i - 1];
      g.setText(`clanInfoHistoryListTitle${i}`, t);
      g.setColor(`clanInfoHistoryListTitle${i}`, "#cbd5e1");
      g.setText(`clanInfoHistoryListSeasonScore${i}`, s);
      g.setColor(`clanInfoHistoryListSeasonScore${i}`, "#f8fafc");
      g.setText(`clanInfoHistoryListTotalScore${i}`, r);
      g.setColor(`clanInfoHistoryListTotalScore${i}`, "#38bdf8");
    }
    const notice = (d?.news || d?.info || "").trim() || "Belum ada pengumuman clan.";
    g.setText("clanInfoHistoryNoticeTextBox", notice);
    g.setColor("clanInfoHistoryNoticeTextBox", "#e2e8f0");
  }

  private paintInfoList(): void {
    const g = this.gui;
    const top = Math.max(0, Math.min(this.members.length - INFO_ROWS, this.memberTop));
    this.memberTop = top;
    for (let i = 1; i <= INFO_ROWS; i++) {
      const m = this.members[top + i - 1];
      g.show(`clanMemberListNick${i}`, !!m);
      g.show(`clanMemberListClass${i}`, !!m);
      g.show(`clanMemberListState${i}`, !!m);
      g.show(`clanMemberListRank${i}`, !!m);
      if (m) {
        const role = roleInfo(m.access);
        g.setText(`clanMemberListClass${i}`, role.label);
        g.setColor(`clanMemberListClass${i}`, role.color);
        paintShapeIndex(g, `clanMemberListRank${i}`, m.rank, LEVEL_ICON.cell, LEVEL_ICON.tex);
        g.setText(`clanMemberListNick${i}`, m.nick);
        g.setColor(`clanMemberListNick${i}`, nickCss(m.nickColor));
        const stText = presenceText((k, f) => this.str(k, f), m.status);
        const online = m.status.state !== 3;
        g.setText(`clanMemberListState${i}`, stText);
        g.setColor(`clanMemberListState${i}`, online ? "#4ade80" : "#94a3b8");
      } else {
        g.setText(`clanMemberListClass${i}`, "");
        g.setText(`clanMemberListNick${i}`, "");
        g.setText(`clanMemberListState${i}`, "");
      }
    }
    this.memberThumb?.(this.memberTop, this.members.length, INFO_ROWS);
  }

  private paintManagement(): void {
    const g = this.gui;
    setTab(g, "clanManagementWritingBoard", this.sub === "writing");
    setTab(g, "clanManagementMember", this.sub === "member");
    setTab(g, "clanManagementSubscription", this.sub === "subscription");
    setTab(g, "clanManagementOthers", this.sub === "others");
    g.show("clanManagementWritingBoardPhase", this.sub === "writing");
    g.show("clanManagementMemberPhase", this.sub === "member");
    g.show("clanManagementSubscriptionPhase", this.sub === "subscription");
    g.show("clanManagementOthersPhase", this.sub === "others");
    if (this.sub === "member") this.paintMembers();
    if (this.sub === "subscription") this.paintRequests();
    if (this.sub === "others") this.paintOthers();
    this.paintDropdown();
  }

  private paintMembers(): void {
    const g = this.gui;
    const top = Math.max(0, Math.min(this.members.length - MANAGE_ROWS, this.manageMemberTop));
    this.manageMemberTop = top;
    g.paintCheck("clanManagementListHeadCheckAll", this.members.length > 0 && this.members.every((m) => this.checked.has(m.playerId.toString())));
    for (let i = 1; i <= MANAGE_ROWS; i++) {
      const m = this.members[top + i - 1];
      for (const k of ["Nick", "Class", "Day", "Check", "Rank"]) g.show(`clanManagementList${k}${i}`, !!m);
      g.setText(`clanManagementListNick${i}`, m?.nick ?? "");
      g.setColor(`clanManagementListNick${i}`, nickCss(m?.nickColor));
      if (m) {
        const role = roleInfo(m.access);
        g.setText(`clanManagementListClass${i}`, role.label);
        g.setColor(`clanManagementListClass${i}`, role.color);
        paintShapeIndex(g, `clanManagementListRank${i}`, m.rank, LEVEL_ICON.cell, LEVEL_ICON.tex);
      } else {
        g.setText(`clanManagementListClass${i}`, "");
      }
      g.setText(`clanManagementListDay${i}`, m ? clanDate(m.joinDate) : "");
      g.paintCheck(`clanManagementListCheck${i}`, !!m && this.checked.has(m.playerId.toString()));
    }
    this.manageThumb?.(this.manageMemberTop, this.members.length, MANAGE_ROWS);
  }

  private paintRequests(): void {
    const g = this.gui;
    const top = Math.max(0, Math.min(this.requests.length - MANAGE_ROWS, this.reqTop));
    this.reqTop = top;
    g.paintCheck("clanSubscriptionListHeadCheckAll", this.requests.length > 0 && this.requests.every((q) => this.reqChecked.has(q.playerId.toString())));
    for (let i = 1; i <= MANAGE_ROWS; i++) {
      const q = this.requests[top + i - 1];
      for (const k of ["Nick", "Day", "Check", "Rank"]) g.show(`clanSubscriptionList${k}${i}`, !!q);
      g.setText(`clanSubscriptionListNick${i}`, q?.nick ?? "");
      g.setColor(`clanSubscriptionListNick${i}`, nickCss(q?.nickColor));
      if (q) paintShapeIndex(g, `clanSubscriptionListRank${i}`, q.rank, LEVEL_ICON.cell, LEVEL_ICON.tex);
      g.setText(`clanSubscriptionListDay${i}`, q ? clanDate(q.inviteDate) : "");
      g.paintCheck(`clanSubscriptionListCheck${i}`, !!q && this.reqChecked.has(q.playerId.toString()));
    }
    this.reqThumb?.(this.reqTop, this.requests.length, MANAGE_ROWS);
  }

  private paintOthers(): void {
    const g = this.gui;
    for (const { ctrl, bit } of AUTH_BITS) {
      g.paintCheck(ctrl, (this.authDraft & bit) !== 0);
    }
    g.setText("clanManagementOthersAdmissionLimitRankCombo", rankLimitLabel(this.rankLimitDraft));
    g.setText("clanManagementOthersAdmissionLimitAgeCombo1", joinPermLabel(this.joinPermDraft));
  }

  private renderDropdownBox(gui: I3Gui, popupName: string, open: boolean, items: [string, () => void][], maxHeight = 0): void {
    gui.show(popupName, open);
    const box = gui.get(popupName);
    if (!box) return;
    const el = box.el;
    el.innerHTML = "";
    if (!open) return;
    const fullH = items.length * 22 + 4;
    el.style.height = `${maxHeight > 0 ? Math.min(maxHeight, fullH) : fullH}px`;
    el.style.overflowY = maxHeight > 0 && fullH > maxHeight ? "auto" : "visible";
    el.style.zIndex = "8";
    for (const [label, fn] of items) {
      const row = document.createElement("div");
      row.textContent = label;
      row.style.cssText = "position:relative;height:22px;line-height:22px;padding:0 6px;color:#fff;font:12px Arial,sans-serif;background:#1d2a3a;cursor:pointer;white-space:nowrap;";
      row.addEventListener("click", (e) => { e.stopPropagation(); this.dropdown = null; fn(); this.draw(); });
      el.appendChild(row);
    }
  }

  /** the instruction & rule dropdown lists: rebuilt on paint, picking an item runs the action and closes the list */
  private paintDropdown(): void {
    const g = this.gui;
    const member = this.tab === "management" && this.sub === "member" && this.dropdown === "member";
    const sub = this.tab === "management" && this.sub === "subscription" && this.dropdown === "subscription";
    const rankLim = this.tab === "management" && this.sub === "others" && this.dropdown === "rankLimit";
    const joinPerm = this.tab === "management" && this.sub === "others" && this.dropdown === "joinPerm";
    const noteTgt = this.popup === "note" && this.dropdown === "noteTarget";

    const memberItems: [string, () => void][] = [
      ...MEMBER_ACTIONS.filter((a) => a.can(this.access)).map((a): [string, () => void] => [this.str(...a.key), () => void this.memberAction(a)]),
      ...(canManage(this.access) ? [["Undang Pemain...", () => this.openInviteModal()] as [string, () => void]] : []),
    ];
    this.renderDropdownBox(g, "clanManagementInstructionPopup", member, memberItems);
    this.renderDropdownBox(g, "clanSubscriptionInstructionPopup", sub, [
      ["Terima Pendaftar", () => void this.requestAction(true)],
      ["Tolak Pendaftar", () => void this.requestAction(false)],
      ["Lihat Detail Pendaftar", () => this.openRequest()],
    ]);
    this.renderDropdownBox(
      g,
      "clanManagementOthersAdmissionLimitRankPopup",
      rankLim,
      RANK_LIMIT_OPTIONS.map(([r, label]) => [label, () => { this.rankLimitDraft = r; }]),
      154,
    );
    this.renderDropdownBox(
      g,
      "clanManagementOthersAdmissionLimitAgePopup1",
      joinPerm,
      JOIN_PERM_OPTIONS.map(([j, label]) => [label, () => { this.joinPermDraft = j; }]),
    );
    this.renderDropdownBox(
      this.pop,
      "clanManagementSendNoteTypePopup",
      noteTgt,
      NOTE_TARGET_OPTIONS.map(([t, label]) => [label, () => { this.noteTarget = t; }]),
    );
  }

  private paintPopup(): void {
    if (this.popup === "note") {
      this.pop.setText("clanManagementSendNoteTypeCombo", noteTargetLabel(this.noteTarget));
      return;
    }
    if (this.popup !== "request") return;
    const q = this.requests[this.reqSel];
    if (!q) return;
    this.pop.setText("clanSubscriberInfoPopupNickValue", q.nick);
    this.pop.setColor("clanSubscriberInfoPopupNickValue", nickCss(q.nickColor));
    paintShapeIndex(this.pop, "clanSubscriberInfoPopupRankImage", q.rank, LEVEL_ICON.cell, LEVEL_ICON.tex);
    this.pop.setText("clanSubscriberInfoPopupWinValue", `${q.wins}M / ${q.loses}K (${q.matches} Match)`);
    this.pop.setText("clanSubscriberInfoPopupScoreValue", `${q.kills} Kill / ${q.deaths} Death`);
    this.pop.setText("clanSubscriberInfoPopupMemoEdit", q.text || "Ingin bergabung ke clan.");
    this.pop.setText("clanSubscriberInfoPopupPageValue", `${this.reqSel + 1}/${this.requests.length}`);
  }
}
