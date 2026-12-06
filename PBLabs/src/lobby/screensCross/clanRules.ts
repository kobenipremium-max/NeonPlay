// Clan menu rules: who may run which action, the text of each failure, and the display of
// dates / presence. Pure functions only: the page (pages/clan.ts) asks here before it sends, the server checks again.
import { ClanErr, CLAN_STATE, type ClanStatus } from "../../net/clanClient.ts";

/** clanAccess of the account (server: 1 leader = system_clan.owner_id, 2 staff, 3 normal, 0 outside the clan) */
export const CLAN_ACCESS = { OUTSIDE: 0, LEADER: 1, STAFF: 2, NORMAL: 3 } as const;

/** staff() of the server: leader or staff (kick, accept / deny requests, notice and intro) */
export const canManage = (access: number): boolean => access === CLAN_ACCESS.LEADER || access === CLAN_ACCESS.STAFF;
export const isLeader = (access: number): boolean => access === CLAN_ACCESS.LEADER;

/** member-list actions (clanHandlers.ts 830 / 836 / 839 / 833): who may run each, and the access the target must have */
export type MemberAction = "deport" | "staff" | "regular" | "master";
export interface MemberActionDef { id: MemberAction; key: [string, string]; can: (access: number) => boolean; target: number }
export const MEMBER_ACTIONS: MemberActionDef[] = [
  { id: "deport", key: ["", "Keluarkan Member"], can: canManage, target: CLAN_ACCESS.NORMAL },
  { id: "staff", key: ["", "Angkat Jadi Staff"], can: isLeader, target: CLAN_ACCESS.NORMAL },
  { id: "regular", key: ["", "Turunkan Jadi Member"], can: canManage, target: CLAN_ACCESS.STAFF },
  { id: "master", key: ["", "Serahkan Ketua Clan"], can: isLeader, target: CLAN_ACCESS.STAFF },
];

const CLAN_UNITS = ["Regu", "Peleton", "Kompi", "Skuadron", "Batalyon", "Resimen", "Brigade", "Divisi"];

/** Grade label for a clan (`rank` 0..50, `unit` 0..7) matching classic Point Blank tiers. */
export function clanGradeLabel(rank: number, unit: number): string {
  const letters = ["D", "C", "B", "A", "H", "S"];
  const tier = letters[Math.min(letters.length - 1, Math.floor(Math.max(0, rank) / 5))];
  const step = (Math.max(0, rank) % 5) + 1;
  const unitName = CLAN_UNITS[Math.max(0, Math.min(CLAN_UNITS.length - 1, unit))] ?? "Regu";
  return `${tier}${step} - ${unitName}`;
}

/** failure caption of each action (the exe's CAPTION_*_FAIL) */
export type ClanOp = "create" | "join" | "cancelJoin" | "secede" | "close" | "accept" | "deny" | "deport" | "staff" | "regular" | "master" | "notice" | "intro" | "manage" | "note" | "invite";
const FAIL_CAPTION: Record<ClanOp, [string, string]> = {
  create: ["", "Gagal membuat clan."],
  join: ["", "Pendaftaran ke clan gagal dikirim."],
  cancelJoin: ["", "Gagal membatalkan pendaftaran clan."],
  secede: ["", "Gagal keluar dari clan."],
  close: ["", "Gagal membubarkan clan."],
  accept: ["", "Gagal menerima pendaftar."],
  deny: ["", "Gagal menolak pendaftar."],
  deport: ["", "Gagal mengeluarkan member."],
  staff: ["", "Gagal mengangkat member menjadi Staff."],
  regular: ["", "Gagal menurunkan jabatan ke Member biasa."],
  master: ["", "Gagal menyerahkan jabatan Ketua Clan."],
  notice: ["", "Gagal menyimpan pengumuman clan."],
  intro: ["", "Gagal menyimpan info clan."],
  manage: ["", "Gagal menyimpan pengaturan clan."],
  note: ["", "Gagal mengirim pesan kotak surat clan."],
  invite: ["", "Gagal mengirim undangan clan."],
};
/** the specific server errors that have their own text; any other error gets the action's caption */
const SPECIFIC: Record<number, [string, string]> = {
  [ClanErr.CREATE_CONDITION]: ["", "Pangkat belum mencukupi untuk membuat clan."],
  [ClanErr.NAME_IN_USE]: ["", "Gagal membuat clan: nama clan sudah digunakan."],
  [ClanErr.ALREADY_IN_CLAN]: ["", "Kamu sudah tergabung atau sedang menunggu persetujuan clan."],
  [ClanErr.OWNER_CANNOT_SECEDE]: ["", "Ketua clan tidak bisa keluar begitu saja. Serahkan jabatan atau bubarkan clan."],
  [ClanErr.MASTER_RANK]: ["", "Pangkat kandidat belum mencukupi untuk menjadi Ketua Clan."],
  [ClanErr.RANK_LIMIT]: ["", "Tidak bisa mendaftar: pangkatmu masih di bawah batas syarat clan."],
  [ClanErr.CLAN_FULL]: ["", "Kapasitas anggota clan sudah penuh."],
  [ClanErr.REQUEST_LIMIT]: ["", "Daftar antrean pendaftar clan tersebut sedang penuh."],
  [ClanErr.ALREADY_MEMBER]: ["", "Pemain tersebut sudah menjadi anggota clan."],
  [ClanErr.DEPORT_FAIL]: ["", "Gagal mengeluarkan member tersebut."],
};

/** text of a failed clan request: the server's special case, else the action's caption */
export function failText(op: ClanOp, err: number): [string, string] {
  return SPECIFIC[err] ?? FAIL_CAPTION[op];
}

/** clan dates (create / join / request: server fmtDate "yyyyMMdd", e.g. 20261012) as STBL_IDX_CLAN_DECLARE_DATE: "%04d/%02d/%02d".
 * A 10-digit "yyMMddHHmm" value (item expiry format) is read too. */
export function clanDate(v: number): string {
  if (!v) return "-";
  const [y, m, d] = v >= 1e9
    ? [2000 + (Math.floor(v / 1e8) % 100), Math.floor(v / 1e6) % 100, Math.floor(v / 1e4) % 100]
    : [Math.floor(v / 1e4), Math.floor(v / 100) % 100, v % 100];
  return `${y}/${String(m).padStart(2, "0")}/${String(d).padStart(2, "0")}`;
}

/** presence of a member row: the key and fallback of the state text (CLAN_STATE codes of clanClient.ts) */
export function presence(status: ClanStatus): [string, string] {
  switch (status.state) {
    case CLAN_STATE.ONLINE: return ["", "Online"];
    case CLAN_STATE.ROOM: return ["", "Ch.%d Room %d"];
    case CLAN_STATE.LOBBY: return ["", "Online"];
    default: return ["", "Offline"];
  }
}
