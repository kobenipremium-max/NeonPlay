import { isGlacierWeaponId, isGlacierWeaponName } from "../../weapons/glacierSeries.ts";

export type KillFeedKind = "kill" | "headshot" | "double" | "triple" | "ultra";
export type KillFeedTeam = 0 | 1 | null | undefined;

export interface GlacierKillFeedEntry {
  weaponId?: string | number;
  weaponName?: string;
  weapon?: string;
  killer?: string | null;
  killerTeam?: KillFeedTeam;
  victim?: string;
  victimTeam?: KillFeedTeam;
  type?: KillFeedKind | string;
  headshot?: boolean;
  mine?: boolean;
  glacier?: boolean;
  message?: string;
  iconCss?: string | null;
}

declare global {
  interface Window {
    PBGlacierKillFeed?: Readonly<{
      push: (data?: GlacierKillFeedEntry) => void;
      clear: () => void;
      isGlacierWeapon: (idOrName: string | number | undefined) => boolean;
    }>;
  }
}

const MAX_MESSAGES = 3;
const LIFETIME_MS = 5800;

const GLACIER_SLUGS = new Set([
  "kar98k_tsr_glacier",
  "pindad_s33_silence_g_glacier",
  "pindad_ss3_silence_glacier",
  "pindad_ss3_glacier",
  "t77_dual_glacier",
  "t77_glacier_dual_mode",
  "t77_glacier_single",
  "t77_glacier",
  "aug_glacier",
  "aug_a3_glacier",
  "p90_silence_glacier",
  "tactilite_t2_glacier",
  "butterfly_knife_glacier",
  "butterfly_glacier",
  "m1887_glacier",
  "kriss_sv_silence_glacier",
]);

const SNOWFLAKE_MINI_SVG = `<svg viewBox="0 0 24 24" width="12" height="12" fill="none" aria-hidden="true"><g stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="12" y1="2" x2="12" y2="22"/><line x1="3.3" y1="7" x2="20.7" y2="17"/><line x1="20.7" y1="7" x2="3.3" y2="17"/></g><circle cx="12" cy="12" r="2.2" fill="currentColor"/></svg>`;

const CSS = `
.pb-kill-feed{
  position:absolute;
  top:40px;
  right:14px;
  z-index:28;
  width:min(356px,40vw);
  display:flex;
  flex-direction:column;
  align-items:stretch;
  gap:6px;
  pointer-events:none;
  font-family:"Inter","Segoe UI",Arial,sans-serif;
}
.pb-kill{
  display:flex;
  align-items:center;
  gap:9px;
  min-height:46px;
  box-sizing:border-box;
  padding:7px 10px;
  border-radius:6px;
  color:#f8fafc;
  background:linear-gradient(95deg,rgba(8,17,27,.94),rgba(19,31,43,.84));
  border:1px solid rgba(203,213,225,.32);
  box-shadow:0 4px 14px rgba(0,0,0,.48);
  text-shadow:0 1px 2px rgba(0,0,0,.92);
  animation:pb-kill-in .18s ease-out both;
}
.pb-kill--mine{
  border-color:rgba(251,191,36,.75);
  box-shadow:inset 2px 0 0 #fbbf24,0 4px 14px rgba(0,0,0,.52);
}
.pb-kill__tag{
  flex:0 0 auto;
  min-width:60px;
  display:inline-flex;
  align-items:center;
  justify-content:center;
  gap:4px;
  text-align:center;
  padding:4px 7px;
  border-radius:4px;
  background:#334155;
  color:#f8fafc;
  font-size:10px;
  font-weight:900;
  letter-spacing:.7px;
  text-transform:uppercase;
}
.pb-kill__tag--headshot{
  background:linear-gradient(135deg,#dc2626,#991b1b);
  color:#fef2f2;
}
.pb-kill__body{
  flex:1 1 auto;
  min-width:0;
  display:flex;
  flex-wrap:wrap;
  align-items:center;
  column-gap:6px;
  row-gap:3px;
  line-height:1.22;
}
.pb-kill__killer,.pb-kill__victim{
  font-size:13px;
  font-weight:800;
  max-width:128px;
  white-space:nowrap;
  overflow:hidden;
  text-overflow:ellipsis;
}
.pb-kill__team-0{color:#ff8b98}
.pb-kill__team-1{color:#7dd3fc}
.pb-kill__team-n{color:#f8fafc}
.pb-kill__action{
  color:#e2e8f0;
  font-size:9.5px;
  font-weight:900;
  letter-spacing:.5px;
  text-transform:uppercase;
  padding:1px 5px;
  border-radius:3px;
  background:rgba(15,23,42,.55);
  border:1px solid rgba(148,163,184,.25);
}
.pb-kill__action--headshot{
  color:#fde047;
  border-color:rgba(250,204,21,.45);
  background:rgba(120,53,15,.42);
}
.pb-kill__action--multi{
  color:#fda4af;
  border-color:rgba(251,113,133,.5);
  background:rgba(136,19,55,.45);
}
.pb-kill__weapon-row{
  flex-basis:100%;
  display:flex;
  align-items:center;
  gap:6px;
  min-width:0;
}
.pb-kill__icon{
  flex:0 0 auto;
  width:46px;
  height:15px;
  background-repeat:no-repeat;
  filter:drop-shadow(0 1px 2px rgba(0,0,0,.9));
}
.pb-kill__weapon{
  color:#cbd5e1;
  font-size:10.5px;
  font-weight:700;
  white-space:nowrap;
  overflow:hidden;
  text-overflow:ellipsis;
}
.pb-kill--glacier{
  background:linear-gradient(100deg,rgba(5,28,45,.96),rgba(17,67,96,.92));
  border:1px solid #8de7ff;
  box-shadow:0 0 12px rgba(56,189,248,.48),inset 0 0 16px rgba(125,211,252,.14);
}
.pb-kill--glacier .pb-kill__tag{
  color:#041e30;
  background:linear-gradient(135deg,#e7fbff,#5ce1ff);
  text-shadow:none;
  box-shadow:0 0 8px rgba(101,215,255,.55);
}
.pb-kill--glacier .pb-kill__action{
  color:#9beaff;
  border-color:rgba(125,211,252,.45);
  background:rgba(7,46,72,.58);
}
.pb-kill--glacier .pb-kill__weapon{color:#c7f3ff}
.pb-kill--leaving{
  opacity:0;
  transform:translateX(18px);
  transition:opacity .22s ease,transform .22s ease;
}
@keyframes pb-kill-in{
  from{opacity:0;transform:translateX(16px)}
  to{opacity:1;transform:translateX(0)}
}
@media (max-width:900px){
  .pb-kill-feed{top:38px;right:10px;width:min(276px,52vw);gap:4px}
  .pb-kill{min-height:38px;padding:5px 8px;gap:7px}
  .pb-kill__tag{min-width:50px;padding:3px 5px;font-size:9px}
  .pb-kill__killer,.pb-kill__victim{font-size:11.5px;max-width:96px}
  .pb-kill__weapon{font-size:9.5px}
}
`;

function normalizeSlug(v: string | number | undefined): string {
  return String(v ?? "")
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "");
}

export function isGlacierKillWeapon(idOrName: string | number | undefined): boolean {
  if (idOrName == null) return false;
  if (typeof idOrName === "number") return isGlacierWeaponId(idOrName);
  const trimmed = idOrName.trim();
  if (/^\d+$/.test(trimmed) && isGlacierWeaponId(Number(trimmed))) return true;
  if (isGlacierWeaponName(trimmed)) return true;
  return GLACIER_SLUGS.has(normalizeSlug(trimmed));
}

function teamClass(team: KillFeedTeam): string {
  return team === 0 ? "pb-kill__team-0" : team === 1 ? "pb-kill__team-1" : "pb-kill__team-n";
}

export class GlacierKillFeed {
  private readonly feedEl: HTMLElement;
  private readonly timers = new Set<number>();
  private readonly onKillEvent: (ev: Event) => void;
  private disposed = false;

  constructor(host: HTMLElement) {
    if (typeof document !== "undefined" && !document.getElementById("pb-glacier-killfeed-css")) {
      const st = document.createElement("style");
      st.id = "pb-glacier-killfeed-css";
      st.textContent = CSS;
      document.head.appendChild(st);
    }
    this.feedEl = document.createElement("section");
    this.feedEl.id = "pb-kill-feed";
    this.feedEl.className = "pb-kill-feed";
    this.feedEl.setAttribute("aria-live", "polite");
    this.feedEl.setAttribute("aria-label", "Kill feed");
    host.appendChild(this.feedEl);

    this.onKillEvent = (ev: Event) => {
      const detail = (ev as CustomEvent<GlacierKillFeedEntry | undefined>).detail;
      if (detail) this.push(detail);
    };
    window.addEventListener("pb:kill", this.onKillEvent);
    window.PBGlacierKillFeed = Object.freeze({
      push: (data?: GlacierKillFeedEntry) => { if (data) this.push(data); },
      clear: () => this.clear(),
      isGlacierWeapon: isGlacierKillWeapon,
    });
  }

  push(data: GlacierKillFeedEntry): void {
    if (this.disposed) return;
    const rawWeapon = data.weaponId ?? data.weaponName ?? data.weapon ?? "";
    const isGlacier = !!data.glacier
      || isGlacierKillWeapon(data.weaponId)
      || isGlacierKillWeapon(data.weaponName)
      || isGlacierKillWeapon(data.weapon);

    let kind = normalizeSlug(data.type || (data.headshot ? "headshot" : "kill"));
    if (kind !== "headshot" && kind !== "double" && kind !== "triple" && kind !== "ultra") {
      kind = data.headshot ? "headshot" : "kill";
    }

    const card = document.createElement("div");
    card.className = `pb-kill ${isGlacier ? "pb-kill--glacier" : "pb-kill--normal"}${data.mine ? " pb-kill--mine" : ""}`;
    card.dataset.weapon = normalizeSlug(rawWeapon);
    card.dataset.kind = kind;

    const tag = document.createElement("span");
    tag.className = `pb-kill__tag${!isGlacier && kind === "headshot" ? " pb-kill__tag--headshot" : ""}`;
    if (isGlacier) {
      tag.innerHTML = `${SNOWFLAKE_MINI_SVG}<span>GLACIER</span>`;
    } else {
      tag.textContent = kind === "headshot" ? "HEAD" : "KILL";
    }

    const body = document.createElement("div");
    body.className = "pb-kill__body";

    const killerName = (data.killer ?? "").trim();
    if (killerName) {
      const killerEl = document.createElement("strong");
      killerEl.className = `pb-kill__killer ${teamClass(data.killerTeam)}`;
      killerEl.textContent = killerName;
      body.appendChild(killerEl);
    }

    const actionText = (data.message || "").trim() || (
      kind === "ultra" ? "ULTRA KILL!" :
      kind === "triple" ? "TRIPLE KILL!" :
      kind === "double" ? "DOUBLE KILL!" :
      kind === "headshot" ? "HEADSHOT!" :
      killerName ? "ELIMINATED" : "FALLEN"
    );
    const actionEl = document.createElement("span");
    const isMulti = kind === "double" || kind === "triple" || kind === "ultra";
    actionEl.className = `pb-kill__action${kind === "headshot" ? " pb-kill__action--headshot" : isMulti ? " pb-kill__action--multi" : ""}`;
    actionEl.textContent = actionText;
    body.appendChild(actionEl);

    const victimEl = document.createElement("strong");
    victimEl.className = `pb-kill__victim ${teamClass(data.victimTeam)}`;
    victimEl.textContent = (data.victim || "Opponent").trim();
    body.appendChild(victimEl);

    const weaponRow = document.createElement("div");
    weaponRow.className = "pb-kill__weapon-row";
    if (data.iconCss) {
      const ic = document.createElement("span");
      ic.className = "pb-kill__icon";
      ic.style.cssText = data.iconCss;
      weaponRow.appendChild(ic);
    }
    const wLabel = document.createElement("small");
    wLabel.className = "pb-kill__weapon";
    wLabel.textContent = String(data.weaponName || data.weapon || data.weaponId || "Senjata");
    weaponRow.appendChild(wLabel);
    body.appendChild(weaponRow);

    card.append(tag, body);
    this.feedEl.prepend(card);
    while (this.feedEl.children.length > MAX_MESSAGES) {
      this.feedEl.lastElementChild?.remove();
    }

    const fadeTimer = window.setTimeout(() => {
      this.timers.delete(fadeTimer);
      card.classList.add("pb-kill--leaving");
      const removeTimer = window.setTimeout(() => {
        this.timers.delete(removeTimer);
        card.remove();
      }, 240);
      this.timers.add(removeTimer);
    }, LIFETIME_MS);
    this.timers.add(fadeTimer);
  }

  clear(): void {
    for (const id of this.timers) window.clearTimeout(id);
    this.timers.clear();
    this.feedEl.innerHTML = "";
  }

  dispose(): void {
    this.disposed = true;
    this.clear();
    window.removeEventListener("pb:kill", this.onKillEvent);
    if (window.PBGlacierKillFeed) delete window.PBGlacierKillFeed;
    this.feedEl.remove();
  }
}
