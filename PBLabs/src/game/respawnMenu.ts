// Modern HD Tactical Respawn HUD & Weapon Switcher (`T` / Mobile "Ganti Senjata"),
// powered by respawnSelect.ts state & PB Cross/V12 HD icon atlases.
import { lockPointer } from "../lockPointer.ts";
import { iconOf, loadCrossIcons, paintRect, weaponIconFilter } from "../lobby/screens/icons.ts";
import { GLACIER_WEAPONS, glacierStatAlias } from "../weapons/glacierSeries.ts";
import { NEON_WEAPONS, neonStatAlias } from "../weapons/neonSeries.ts";
import { loadStrings, tOr } from "../lobby/ui/i18n.ts";
import { itemName, loadItemNames } from "../lobby/state/itemNames.ts";
import { loadWeaponFx, weaponFxInfo } from "../weapons/sights.ts";
import { cleanItemDisplayName, classifyWeaponItemId } from "../weapons/universalWeaponFallback.ts";
import {
  BAREFIST_ID, CHANGE_WEAPON_KEY, KNUCKLE_STAGE, RESPAWN_SLOTS, RespawnSelection, slotAllowed,
  type RespawnInventory, type WeaponCatalog, type WeaponInfo,
} from "./respawnSelect.ts";
import { testInventory } from "./testLoadout.ts";
import { jsonOnce } from "../jsonOnce.ts";
import { UI_BASE } from "../lobby/ui/assets.ts";

interface WeaponsJson {
  defaultLoadout: { primary: number; secondary: number; melee: number; grenade: number };
  weapons: {
    id: number;
    slot: number;
    className: string;
    classType?: number;
    name: string;
    pb?: { extType?: string; dualId?: number; dualOf?: number; zoomType?: number };
  }[];
}

interface CardInfo {
  classType: number;
  ext: boolean;
  dual: boolean;
  laser: boolean;
  scope: boolean;
}

export interface RespawnHudState {
  dead: boolean;
  /** seconds until respawn, total delay */
  respawnLeft: number;
  respawnTotal: number;
  invincibleSec: number;
  /** panel may open (match live or waiting respawn) */
  canOpen: boolean;
}

const SLOT_LABELS = [
  "Utama",
  "Sekunder",
  "Melee",
  "Granat",
  "Spesial",
] as const;

const PRIMARY_FILTERS: ReadonlyArray<{ id: string; label: string; classes: string[] | null }> = [
  { id: "all", label: "Semua", classes: null },
  { id: "ar", label: "Assault", classes: ["Assault"] },
  { id: "smg", label: "SMG", classes: ["SMG", "DualSMG"] },
  { id: "sr", label: "Sniper", classes: ["Sniper"] },
  { id: "sg", label: "Shotgun", classes: ["Shotgun", "DualShotgun"] },
  { id: "mg", label: "MG", classes: ["Machinegun", "MG"] },
];

const ID_COLLATOR = new Intl.Collator("id", { sensitivity: "base" });

const CSS = `
.pbrsp-wait {
  position: fixed;
  left: 50%;
  bottom: max(84px, 12vh);
  transform: translateX(-50%);
  z-index: 45;
  display: none;
  flex-direction: column;
  gap: 8px;
  width: min(440px, calc(100vw - 24px));
  padding: 12px 16px;
  border-radius: 12px;
  background: linear-gradient(165deg, rgba(11, 18, 28, 0.92), rgba(7, 11, 18, 0.96));
  border: 1px solid rgba(34, 229, 245, 0.36);
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.65), inset 0 1px 0 rgba(255, 255, 255, 0.08);
  color: #f1f5f9;
  font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
  pointer-events: auto;
}
.pbrsp-wait.open { display: flex; }
.pbrsp-wait-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}
.pbrsp-wait-title {
  font-size: 14px;
  font-weight: 800;
  color: #e2e8f0;
  letter-spacing: 0.01em;
}
.pbrsp-wait-time {
  font-size: 16px;
  font-weight: 900;
  color: #22e5f5;
  font-variant-numeric: tabular-nums;
}
.pbrsp-wait-bar-bg {
  position: relative;
  height: 7px;
  border-radius: 999px;
  background: rgba(148, 163, 184, 0.2);
  overflow: hidden;
}
.pbrsp-wait-bar-fill {
  height: 100%;
  width: 0%;
  border-radius: 999px;
  background: linear-gradient(90deg, #06b6d4, #22e5f5);
  box-shadow: 0 0 10px rgba(34, 229, 245, 0.55);
  transition: width 80ms linear;
}
.pbrsp-wait-bot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}
.pbrsp-wait-sub {
  font-size: 12px;
  font-weight: 600;
  color: #94a3b8;
}
.pbrsp-wait-btn {
  min-height: 36px;
  padding: 0 14px;
  border-radius: 8px;
  border: 1px solid rgba(34, 229, 245, 0.6);
  background: rgba(34, 229, 245, 0.16);
  color: #a5f3fc;
  font-size: 13px;
  font-weight: 800;
  cursor: pointer;
  pointer-events: auto;
  touch-action: manipulation;
}
.pbrsp-wait-btn:hover { background: rgba(34, 229, 245, 0.28); color: #fff; }

.pbrsp-backdrop {
  position: fixed;
  inset: 0;
  z-index: 2147483642;
  display: none;
  align-items: center;
  justify-content: center;
  padding: max(10px, env(safe-area-inset-top)) max(12px, env(safe-area-inset-right)) max(10px, env(safe-area-inset-bottom)) max(12px, env(safe-area-inset-left));
  background: rgba(5, 9, 15, 0.88);
  font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
  color: #f8fafc;
  margin: 0;
  border: 0;
  max-width: none;
  max-height: none;
  width: 100%;
  height: 100%;
  box-sizing: border-box;
}
.pbrsp-backdrop.open { display: flex; }

.pbrsp-panel {
  width: min(980px, 100%);
  height: min(640px, 100%);
  display: flex;
  flex-direction: column;
  background: linear-gradient(170deg, #0e1722 0%, #091018 100%);
  border: 1px solid rgba(148, 179, 200, 0.28);
  border-radius: 14px;
  box-shadow: 0 24px 64px rgba(0, 0, 0, 0.78);
  overflow: hidden;
}

.pbrsp-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 18px;
  background: rgba(7, 12, 18, 0.94);
  border-bottom: 1px solid rgba(148, 179, 200, 0.16);
  flex-shrink: 0;
}
.pbrsp-head-left { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
.pbrsp-title { font-size: 18px; font-weight: 900; color: #fff; letter-spacing: 0.01em; }
.pbrsp-sub { font-size: 13px; color: #94a3b8; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.pbrsp-limit-pill {
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 800;
  background: rgba(245, 158, 11, 0.18);
  border: 1px solid rgba(245, 158, 11, 0.5);
  color: #fcd34d;
}
.pbrsp-close-x {
  min-width: 40px;
  min-height: 40px;
  border-radius: 10px;
  border: 1px solid rgba(148, 179, 200, 0.24);
  background: rgba(15, 25, 36, 0.9);
  color: #cbd5e1;
  font-size: 18px;
  font-weight: 800;
  cursor: pointer;
}
.pbrsp-close-x:hover { border-color: #22e5f5; color: #fff; }

.pbrsp-main {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: hidden;
}

.pbrsp-slots {
  width: 236px;
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px;
  background: rgba(8, 13, 20, 0.72);
  border-right: 1px solid rgba(148, 179, 200, 0.14);
  overflow-y: auto;
}
.pbrsp-slot-btn {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px 11px;
  border-radius: 10px;
  border: 1px solid rgba(148, 179, 200, 0.18);
  background: rgba(16, 25, 37, 0.78);
  color: #e2e8f0;
  text-align: left;
  cursor: pointer;
  transition: border-color 120ms, background 120ms;
}
.pbrsp-slot-btn:hover { border-color: rgba(34, 229, 245, 0.5); }
.pbrsp-slot-btn.active {
  border-color: #22e5f5;
  background: linear-gradient(155deg, rgba(34, 229, 245, 0.16), rgba(14, 24, 36, 0.96));
  box-shadow: 0 0 18px rgba(34, 229, 245, 0.18);
}
.pbrsp-slot-btn.locked { opacity: 0.48; }
.pbrsp-slot-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  font-size: 11px;
  font-weight: 800;
  color: #94a3b8;
  text-transform: uppercase;
  letter-spacing: 0.04em;
}
.pbrsp-slot-btn.active .pbrsp-slot-top { color: #67e8f9; }
.pbrsp-slot-badge {
  padding: 1px 6px;
  border-radius: 4px;
  font-size: 10px;
  font-weight: 800;
}
.pbrsp-slot-badge.changed { background: rgba(255, 107, 0, 0.24); color: #fdba74; border: 1px solid rgba(255, 107, 0, 0.5); }
.pbrsp-slot-badge.locked { background: rgba(239, 68, 68, 0.18); color: #fca5a5; border: 1px solid rgba(239, 68, 68, 0.4); }
.pbrsp-slot-mid {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 28px;
}
.pbrsp-slot-ico-wrap {
  position: relative;
  width: 68px;
  height: 24px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
}
.pbrsp-slot-name {
  font-size: 13px;
  font-weight: 700;
  color: #f8fafc;
  line-height: 1.25;
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}

.pbrsp-content {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 12px 14px;
  gap: 10px;
}

.pbrsp-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
  flex-shrink: 0;
}
.pbrsp-filters {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.pbrsp-pill {
  min-height: 34px;
  padding: 0 11px;
  border-radius: 999px;
  border: 1px solid rgba(148, 179, 200, 0.22);
  background: rgba(15, 24, 35, 0.88);
  color: #cbd5e1;
  font-size: 12px;
  font-weight: 700;
  cursor: pointer;
}
.pbrsp-pill:hover { border-color: rgba(34, 229, 245, 0.5); color: #fff; }
.pbrsp-pill.on { border-color: #22e5f5; background: rgba(34, 229, 245, 0.18); color: #22e5f5; }

.pbrsp-search-wrap {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: 1;
  min-width: 190px;
  max-width: 310px;
  margin-left: auto;
}
.pbrsp-search {
  flex: 1;
  min-height: 36px;
  padding: 0 11px;
  border-radius: 8px;
  border: 1px solid rgba(148, 179, 200, 0.26);
  background: #070d14;
  color: #f8fafc;
  font-size: 13px;
  font-weight: 600;
  outline: none;
}
.pbrsp-search:focus { border-color: #22e5f5; }
.pbrsp-clear {
  min-height: 36px;
  padding: 0 10px;
  border-radius: 8px;
  border: 1px solid rgba(148, 179, 200, 0.22);
  background: #101a26;
  color: #cbd5e1;
  font-size: 12px;
  font-weight: 700;
  cursor: pointer;
}
.pbrsp-count {
  font-size: 12px;
  font-weight: 700;
  color: #94a3b8;
  white-space: nowrap;
}

.pbrsp-grid {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  touch-action: pan-y;
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
  gap: 10px;
  align-content: start;
  padding-right: 4px;
}
.pbrsp-card {
  position: relative;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  gap: 6px;
  padding: 10px;
  min-height: 112px;
  border-radius: 10px;
  border: 1px solid rgba(148, 179, 200, 0.2);
  background: linear-gradient(170deg, rgba(19, 30, 44, 0.9), rgba(11, 18, 28, 0.96));
  color: #f1f5f9;
  text-align: left;
  cursor: pointer;
  transition: border-color 110ms, transform 90ms, background 110ms;
}
.pbrsp-card:hover { border-color: rgba(34, 229, 245, 0.65); }
.pbrsp-card:active { transform: scale(0.985); }
.pbrsp-card.selected {
  border-color: #22e5f5;
  background: linear-gradient(165deg, rgba(34, 229, 245, 0.2), rgba(12, 22, 34, 0.98));
  box-shadow: 0 0 0 1px rgba(34, 229, 245, 0.45), 0 8px 22px rgba(0, 0, 0, 0.4);
}
.pbrsp-card.disabled { opacity: 0.45; cursor: not-allowed; }
.pbrsp-card-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  min-height: 18px;
}
.pbrsp-card-cls {
  font-size: 10px;
  font-weight: 800;
  color: #94a3b8;
  text-transform: uppercase;
  letter-spacing: 0.04em;
}
.pbrsp-card-tags {
  display: flex;
  gap: 4px;
  flex-wrap: wrap;
}
.pbrsp-tag {
  padding: 1px 6px;
  border-radius: 4px;
  font-size: 10px;
  font-weight: 800;
}
.pbrsp-tag.sel { background: rgba(34, 229, 245, 0.22); color: #67e8f9; border: 1px solid rgba(34, 229, 245, 0.5); }
.pbrsp-tag.eq { background: rgba(16, 185, 129, 0.18); color: #6ee7b7; border: 1px solid rgba(16, 185, 129, 0.4); }
.pbrsp-tag.feat { background: rgba(251, 191, 36, 0.16); color: #fde68a; border: 1px solid rgba(251, 191, 36, 0.4); }

.pbrsp-card-ico-box {
  position: relative;
  width: 100%;
  height: 44px;
  display: flex;
  align-items: center;
  justify-content: center;
  margin: 2px 0;
}
.pbrsp-noico {
  padding: 4px 10px;
  border-radius: 6px;
  border: 1px dashed rgba(148, 179, 200, 0.35);
  font-size: 11px;
  font-weight: 800;
  color: #94a3b8;
}
.pbrsp-card-name {
  font-size: 13px;
  font-weight: 800;
  color: #f8fafc;
  line-height: 1.25;
  word-break: break-word;
}
.pbrsp-empty {
  grid-column: 1 / -1;
  padding: 36px 16px;
  text-align: center;
  color: #94a3b8;
  font-size: 14px;
  font-weight: 600;
}

.pbrsp-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 18px;
  background: rgba(7, 12, 18, 0.94);
  border-top: 1px solid rgba(148, 179, 200, 0.16);
  flex-shrink: 0;
  flex-wrap: wrap;
}
.pbrsp-hint { font-size: 12px; color: #94a3b8; }
.pbrsp-actions { display: flex; align-items: center; gap: 10px; margin-left: auto; }
.pbrsp-btn {
  min-height: 44px;
  padding: 0 18px;
  border-radius: 10px;
  border: 1px solid rgba(148, 179, 200, 0.28);
  background: #111c29;
  color: #f1f5f9;
  font-size: 14px;
  font-weight: 800;
  cursor: pointer;
}
.pbrsp-btn:hover { border-color: #22e5f5; }
.pbrsp-btn.primary {
  border-color: #ff6b00;
  background: linear-gradient(160deg, #ff7d1a, #ea580c);
  color: #fff;
  box-shadow: 0 6px 20px rgba(255, 107, 0, 0.38);
}
.pbrsp-btn.primary:hover { filter: brightness(1.08); }

@media (max-width: 780px), (max-height: 520px) {
  .pbrsp-head { padding: 8px 12px; }
  .pbrsp-title { font-size: 15px; }
  .pbrsp-sub { font-size: 11px; }
  .pbrsp-main { flex-direction: column; }
  .pbrsp-slots {
    width: auto;
    flex-direction: row;
    overflow-x: auto;
    overflow-y: hidden;
    border-right: 0;
    border-bottom: 1px solid rgba(148, 179, 200, 0.14);
    padding: 8px 10px;
    gap: 6px;
  }
  .pbrsp-slot-btn {
    min-width: 124px;
    padding: 6px 9px;
    gap: 3px;
  }
  .pbrsp-slot-ico-wrap { width: 44px; height: 18px; }
  .pbrsp-slot-name { font-size: 12px; }
  .pbrsp-content { padding: 8px 10px; gap: 8px; }
  .pbrsp-grid { grid-template-columns: repeat(auto-fill, minmax(144px, 1fr)); gap: 8px; }
  .pbrsp-card { min-height: 98px; padding: 8px; }
  .pbrsp-card-ico-box { height: 34px; }
  .pbrsp-foot { padding: 8px 12px; }
  .pbrsp-hint { display: none; }
  .pbrsp-btn { min-height: 40px; padding: 0 14px; font-size: 13px; }
}
`;

export class RespawnMenu {
  readonly sel: RespawnSelection;
  readonly catalog: WeaponCatalog;
  private host: HTMLElement;
  private cards: Map<number, CardInfo>;
  private equippedRef: Record<string, number>;
  private abort = new AbortController();
  private dirty = true;
  private canOpen = false;
  private primaryFilterId = "all";
  private searchQuery = "";

  private waitEl!: HTMLDivElement;
  private waitTitleEl!: HTMLSpanElement;
  private waitTimeEl!: HTMLSpanElement;
  private waitFillEl!: HTMLDivElement;
  private waitSubEl!: HTMLSpanElement;
  private waitBtn!: HTMLButtonElement;

  private backdrop!: HTMLDivElement;
  private limitPill!: HTMLSpanElement;
  private slotsEl!: HTMLDivElement;
  private filtersEl!: HTMLDivElement;
  private searchInput!: HTMLInputElement;
  private clearSearchBtn!: HTMLButtonElement;
  private countEl!: HTMLSpanElement;
  private gridEl!: HTMLDivElement;

  private constructor(
    host: HTMLElement,
    sel: RespawnSelection,
    catalog: WeaponCatalog,
    cards: Map<number, CardInfo>,
    equipped: Record<string, number>,
  ) {
    this.host = host;
    this.sel = sel;
    this.catalog = catalog;
    this.cards = cards;
    this.equippedRef = { ...equipped };
    this.buildDom();
    this.wire();
  }

  /**
   * Loads weapon stats, names, strings, HD icon atlases, and FX metadata.
   * Ensures every owned weapon ID in 100000..599999 has a catalog entry even if absent from legacy weapons.json.
   */
  static async create(
    host: HTMLElement,
    opts: { inventory?: RespawnInventory; equippedOnly?: boolean; weaponsFlag?: number; stage?: number } = {},
  ): Promise<RespawnMenu> {
    const W = `${UI_BASE.replace(/\/ui$/, "")}/weapons`;
    const [weapons] = await Promise.all([
      jsonOnce<WeaponsJson>(`${W.replace(/\/weapons$/, "/cross/weapons")}/weapons.json`),
      loadCrossIcons(),
      loadStrings(),
      loadItemNames(),
      loadWeaponFx().catch(() => null),
    ]);
    const byId = new Map(weapons.weapons.map((w) => [w.id, w]));
    const glacierEntries = GLACIER_WEAPONS
      .filter((g) => !g.hiddenFromShop)
      .map((g) => {
        const base = byId.get(Number(glacierStatAlias(g.id)));
        return {
          id: g.id,
          slot: g.slot,
          className: g.className,
          classType: g.classType,
          name: g.name,
          pb: g.dualId !== undefined || base?.pb?.extType
            ? { extType: g.dualId !== undefined ? "Dual" : base?.pb?.extType, dualId: g.dualId, dualOf: g.dualOf, zoomType: base?.pb?.zoomType }
            : undefined,
        };
      });
    const neonEntries: WeaponsJson["weapons"] = NEON_WEAPONS
      .filter((n) => !n.inWeaponsJson)
      .map((n) => {
        const base = byId.get(Number(neonStatAlias(n.id)));
        return {
          id: n.id,
          slot: n.slot,
          className: n.className,
          classType: n.classType,
          name: n.name,
          pb: base?.pb?.extType
            ? { extType: base.pb.extType, zoomType: base.pb.zoomType }
            : undefined,
        };
      });
    const extraAliases: WeaponsJson["weapons"] = [];
    const kriss54 = byId.get(104054);
    if (kriss54 && !byId.has(104055)) extraAliases.push({ ...kriss54, id: 104055 });
    const bone315 = byId.get(315005);
    if (bone315 && !byId.has(301040)) extraAliases.push({ ...bone315, id: 301040 });

    const allWeapons = [...weapons.weapons, ...glacierEntries, ...neonEntries, ...extraAliases];
    const staticMap = new Map<number, WeaponInfo>(allWeapons.map((w) => [w.id, w]));
    const cards = new Map<number, CardInfo>(
      allWeapons.map((w) => {
        const fx = weaponFxInfo(w.id);
        return [
          w.id,
          {
            classType: w.classType ?? 0,
            ext: !!(w.pb?.extType || fx?.ext),
            dual: !!(w.pb?.dualId || w.pb?.dualOf || w.className === "DualSMG" || w.className === "DualHandGun" || w.className === "DualKnife"),
            laser: !!(fx?.laser || fx?.laserDummy),
            scope: !!(fx?.scopePng || w.pb?.zoomType === 3 || w.pb?.extType === "Scope"),
          },
        ];
      }),
    );

    const catalog: WeaponCatalog = (id: number): WeaponInfo | undefined => {
      const hit = staticMap.get(id);
      if (hit) return hit;
      const meta = classifyWeaponItemId(id);
      if (!meta) return undefined;
      const nm = itemName(id);
      const cleanName = nm.source !== "none" ? cleanItemDisplayName(nm.name) : `Senjata #${id}`;
      const synth: WeaponInfo = { id, slot: meta.slot, className: meta.className, name: cleanName || `Senjata #${id}` };
      staticMap.set(id, synth);
      if (!cards.has(id)) {
        const fx = weaponFxInfo(id);
        cards.set(id, {
          classType: meta.classType,
          ext: !!fx?.ext,
          dual: meta.className === "DualSMG" || meta.className === "DualHandGun" || meta.className === "DualKnife",
          laser: !!(fx?.laser || fx?.laserDummy),
          scope: !!fx?.scopePng,
        });
      }
      return synth;
    };

    const d = weapons.defaultLoadout;
    const inv = opts.inventory ?? (opts.equippedOnly
      ? { items: [], equipped: { ...d, special: 0 } }
      : testInventory());
    const sel = new RespawnSelection(catalog, inv, opts.weaponsFlag, opts.stage === KNUCKLE_STAGE ? BAREFIST_ID : null);
    return new RespawnMenu(host, sel, catalog, cards, inv.equipped);
  }

  get isOpen(): boolean { return this.sel.isOpen; }

  private buildDom(): void {
    if (!document.getElementById("pbrsp-hd-css")) {
      const st = document.createElement("style");
      st.id = "pbrsp-hd-css";
      st.textContent = CSS;
      document.head.appendChild(st);
    }

    // 1. Sleek Respawn Countdown Overlay
    this.waitEl = document.createElement("div");
    this.waitEl.className = "pbrsp-wait pb-virtual-controls";
    const wTop = document.createElement("div");
    wTop.className = "pbrsp-wait-top";
    this.waitTitleEl = document.createElement("span");
    this.waitTitleEl.className = "pbrsp-wait-title";
    this.waitTitleEl.textContent = "Menunggu Respawn";
    this.waitTimeEl = document.createElement("span");
    this.waitTimeEl.className = "pbrsp-wait-time";
    wTop.append(this.waitTitleEl, this.waitTimeEl);

    const barBg = document.createElement("div");
    barBg.className = "pbrsp-wait-bar-bg";
    this.waitFillEl = document.createElement("div");
    this.waitFillEl.className = "pbrsp-wait-bar-fill";
    barBg.appendChild(this.waitFillEl);

    const wBot = document.createElement("div");
    wBot.className = "pbrsp-wait-bot";
    this.waitSubEl = document.createElement("span");
    this.waitSubEl.className = "pbrsp-wait-sub";
    this.waitBtn = document.createElement("button");
    this.waitBtn.type = "button";
    this.waitBtn.className = "pbrsp-wait-btn";
    this.waitBtn.textContent = `[${CHANGE_WEAPON_KEY.name}] Ganti Senjata`;
    this.waitBtn.onclick = (e) => {
      e.stopPropagation();
      if (this.canOpen) this.open();
    };
    wBot.append(this.waitSubEl, this.waitBtn);
    this.waitEl.append(wTop, barBg, wBot);
    this.host.appendChild(this.waitEl);

    // 2. Full HD Weapon Switcher Modal
    this.backdrop = document.createElement("div");
    this.backdrop.className = "pbrsp-backdrop pb-virtual-controls";

    const panel = document.createElement("div");
    panel.className = "pbrsp-panel";

    const head = document.createElement("div");
    head.className = "pbrsp-head";
    const hLeft = document.createElement("div");
    hLeft.className = "pbrsp-head-left";
    const title = document.createElement("div");
    title.className = "pbrsp-title";
    title.textContent = "Ganti Senjata & Loadout";
    const sub = document.createElement("div");
    sub.className = "pbrsp-sub";
    const subTxt = document.createElement("span");
    subTxt.textContent = "Pilihan senjata berlaku saat hidup kembali (respawn) berikutnya.";
    this.limitPill = document.createElement("span");
    this.limitPill.className = "pbrsp-limit-pill";
    this.limitPill.textContent = "Mode Room Terbatas";
    this.limitPill.style.display = "none";
    sub.append(subTxt, this.limitPill);
    hLeft.append(title, sub);

    const closeX = document.createElement("button");
    closeX.type = "button";
    closeX.className = "pbrsp-close-x";
    closeX.textContent = "✕";
    closeX.setAttribute("aria-label", "Tutup ganti senjata");
    closeX.onclick = () => this.close(false);
    head.append(hLeft, closeX);

    const main = document.createElement("div");
    main.className = "pbrsp-main";

    this.slotsEl = document.createElement("div");
    this.slotsEl.className = "pbrsp-slots";

    const content = document.createElement("div");
    content.className = "pbrsp-content";

    const toolbar = document.createElement("div");
    toolbar.className = "pbrsp-toolbar";
    this.filtersEl = document.createElement("div");
    this.filtersEl.className = "pbrsp-filters";
    const sWrap = document.createElement("div");
    sWrap.className = "pbrsp-search-wrap";
    this.searchInput = document.createElement("input");
    this.searchInput.type = "search";
    this.searchInput.className = "pbrsp-search";
    this.searchInput.placeholder = "Cari senjata (AUG, Kriss, Kar98...)";
    this.clearSearchBtn = document.createElement("button");
    this.clearSearchBtn.type = "button";
    this.clearSearchBtn.className = "pbrsp-clear";
    this.clearSearchBtn.textContent = "Reset";
    this.clearSearchBtn.style.display = "none";
    this.clearSearchBtn.onclick = () => {
      this.searchQuery = "";
      this.primaryFilterId = "all";
      this.searchInput.value = "";
      this.dirty = true;
      this.renderPanel();
    };
    this.countEl = document.createElement("span");
    this.countEl.className = "pbrsp-count";
    sWrap.append(this.searchInput, this.clearSearchBtn, this.countEl);
    toolbar.append(this.filtersEl, sWrap);

    this.gridEl = document.createElement("div");
    this.gridEl.className = "pbrsp-grid";
    content.append(toolbar, this.gridEl);

    main.append(this.slotsEl, content);

    const foot = document.createElement("div");
    foot.className = "pbrsp-foot";
    const hint = document.createElement("div");
    hint.className = "pbrsp-hint";
    hint.textContent = "[1–5] Slot · [↑↓←→] Geser · [Enter] Pakai · [Esc] Batal";
    const actions = document.createElement("div");
    actions.className = "pbrsp-actions";
    const cancelBtn = document.createElement("button");
    cancelBtn.type = "button";
    cancelBtn.className = "pbrsp-btn";
    cancelBtn.textContent = "Batal";
    cancelBtn.onclick = () => this.close(false);
    const confirmBtn = document.createElement("button");
    confirmBtn.type = "button";
    confirmBtn.className = "pbrsp-btn primary";
    confirmBtn.textContent = "Pakai Saat Respawn";
    confirmBtn.onclick = () => this.close(true);
    actions.append(cancelBtn, confirmBtn);
    foot.append(hint, actions);

    panel.append(head, main, foot);
    this.backdrop.appendChild(panel);
    this.host.appendChild(this.backdrop);
  }

  private wire(): void {
    const signal = this.abort.signal;
    this.backdrop.addEventListener("click", (ev) => {
      ev.stopPropagation();
      if (ev.target === this.backdrop) this.close(false);
    }, { signal });
    this.waitEl.addEventListener("click", (ev) => ev.stopPropagation(), { signal });

    this.searchInput.addEventListener("input", () => {
      this.searchQuery = this.searchInput.value;
      this.dirty = true;
      this.renderPanel();
    }, { signal });

    window.addEventListener("keydown", (e) => {
      const inInput = (e.target as HTMLElement | null)?.closest?.("input,textarea");
      if (inInput) {
        if (e.code === "Escape" && this.sel.isOpen) {
          e.preventDefault();
          e.stopPropagation();
          if (this.searchQuery) {
            this.searchQuery = "";
            this.searchInput.value = "";
            this.dirty = true;
            this.renderPanel();
          } else {
            this.searchInput.blur();
            this.close(false);
          }
        } else if ((e.code === "Enter" || e.code === "NumpadEnter") && this.sel.isOpen) {
          e.preventDefault();
          e.stopPropagation();
          this.close(true);
        }
        return;
      }

      if (e.code === CHANGE_WEAPON_KEY.code && !e.repeat) {
        if (this.sel.isOpen) this.close(false);
        else if (this.canOpen) this.open();
        e.preventDefault();
        return;
      }
      if (!this.sel.isOpen) return;

      const digitMatch = /^Digit([1-5])$/.exec(e.code);
      if (digitMatch) {
        e.preventDefault();
        e.stopPropagation();
        this.sel.focus = Number(digitMatch[1]) - 1;
        this.dirty = true;
        this.renderPanel();
        return;
      }
      if (this.sel.key(e.code)) {
        e.preventDefault();
        e.stopPropagation();
        if (!this.sel.isOpen) this.afterClose();
        this.dirty = true;
        if (this.sel.isOpen) this.renderPanel();
      }
    }, { signal, capture: true });

    document.addEventListener("pointerlockchange", () => {
      if (this.sel.isOpen) document.getElementById("blocker")?.classList.add("hidden");
    }, { signal });
  }

  private syncPopoverHost(open: boolean): void {
    const pop = this.backdrop as HTMLElement & { showPopover?: () => void; hidePopover?: () => void };
    if (open) {
      if (document.fullscreenElement && typeof pop.showPopover === "function") {
        this.backdrop.setAttribute("popover", "manual");
        try { pop.showPopover(); } catch { this.backdrop.removeAttribute("popover"); }
      } else {
        this.backdrop.removeAttribute("popover");
      }
      return;
    }
    if (this.backdrop.hasAttribute("popover")) {
      try { pop.hidePopover?.(); } catch { /* ignore */ }
      this.backdrop.removeAttribute("popover");
    }
  }

  open(): void {
    this.sel.open();
    this.dirty = true;
    document.documentElement.dataset.pbRespawnOpen = "1";
    document.getElementById("blocker")?.classList.add("hidden");
    this.waitEl.classList.remove("open");
    this.backdrop.classList.add("open");
    this.syncPopoverHost(true);
    if (document.pointerLockElement) document.exitPointerLock();
    this.renderPanel();
  }

  close(confirm: boolean): void {
    this.sel.close(confirm);
    this.afterClose();
  }

  private afterClose(): void {
    delete document.documentElement.dataset.pbRespawnOpen;
    this.syncPopoverHost(false);
    this.backdrop.classList.remove("open");
    if (this.searchInput) {
      this.searchInput.blur();
    }
    const touchDevice = typeof window !== "undefined" && window.matchMedia?.("(pointer: coarse)")?.matches;
    if (!touchDevice && document.pointerLockElement !== document.body) {
      try { void lockPointer(); } catch { /* main.ts blocker handles manual click re-lock */ }
    }
  }

  update(s: RespawnHudState): void {
    this.canOpen = s.canOpen;
    if (!s.canOpen && this.sel.isOpen) this.close(false);

    const showWait = s.dead && !this.sel.isOpen;
    this.waitEl.classList.toggle("open", showWait);
    if (showWait) {
      const left = Math.max(0, s.respawnLeft);
      const frac = s.respawnTotal > 0 ? Math.min(1, Math.max(0, 1 - left / s.respawnTotal)) : 1;
      this.waitTitleEl.textContent = left <= 0.15 ? "Bersiap Hidup Kembali..." : "Menunggu Respawn";
      this.waitTimeEl.textContent = `${left.toFixed(1)} dtk`;
      this.waitFillEl.style.width = `${(frac * 100).toFixed(1)}%`;
      const protect = Math.max(0, Math.round(s.invincibleSec));
      this.waitSubEl.textContent = protect > 0 ? `Kebal respawn ${protect} dtk` : "Siap bertempur";
    }

    if (this.sel.isOpen && this.dirty) {
      this.renderPanel();
    }
  }

  private name(id: number): string {
    const cat = this.catalog(id);
    if (cat?.name) return cat.name;
    const n = itemName(id);
    return n.source === "none" ? `#${id}` : cleanItemDisplayName(n.name);
  }

  private renderIconBox(box: HTMLElement, id: number | null, bw: number, bh: number, fallbackLabel: string): void {
    box.textContent = "";
    const r = id ? iconOf(id) : null;
    if (!id || !r) {
      const fb = document.createElement("span");
      fb.className = "pbrsp-noico";
      fb.textContent = fallbackLabel;
      box.appendChild(fb);
      return;
    }
    const ico = document.createElement("div");
    ico.style.cssText = "position:relative;pointer-events:none;flex:none;";
    paintRect(ico, r, bw, bh);
    ico.style.filter = weaponIconFilter(id);
    box.appendChild(ico);
  }

  private renderPanel(): void {
    this.dirty = false;
    const sel = this.sel;
    const limited = sel.limited();
    this.limitPill.style.display = limited ? "" : "none";
    this.limitPill.textContent = tOr("STR_TBL_BATTLEGUI_NOTICE_WEAPON_LIMIT", "Senjata dibatasi aturan room");

    const draft = sel.current();

    // 1. Render 5 Loadout Slot Tabs
    this.slotsEl.textContent = "";
    RESPAWN_SLOTS.forEach((slotKey, i) => {
      const allowed = slotAllowed(slotKey, sel.weaponsFlag);
      const curId = draft[slotKey];
      const baseId = this.equippedRef[slotKey] ?? curId;
      const changed = curId !== baseId && !!curId;

      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `pbrsp-slot-btn${i === sel.focus ? " active" : ""}${!allowed ? " locked" : ""}`;
      btn.onclick = () => {
        sel.focus = i;
        this.dirty = true;
        this.renderPanel();
      };

      const top = document.createElement("div");
      top.className = "pbrsp-slot-top";
      const lbl = document.createElement("span");
      lbl.textContent = `${i + 1} · ${SLOT_LABELS[i]}`;
      top.appendChild(lbl);
      if (!allowed) {
        const b = document.createElement("span");
        b.className = "pbrsp-slot-badge locked";
        b.textContent = "Terkunci";
        top.appendChild(b);
      } else if (changed) {
        const b = document.createElement("span");
        b.className = "pbrsp-slot-badge changed";
        b.textContent = "Diganti";
        top.appendChild(b);
      }

      const mid = document.createElement("div");
      mid.className = "pbrsp-slot-mid";
      const icoWrap = document.createElement("div");
      icoWrap.className = "pbrsp-slot-ico-wrap";
      this.renderIconBox(icoWrap, curId || null, 68, 24, SLOT_LABELS[i].toUpperCase());
      const nm = document.createElement("span");
      nm.className = "pbrsp-slot-name";
      nm.textContent = curId ? this.name(curId) : "Kosong";
      mid.append(icoWrap, nm);

      btn.append(top, mid);
      this.slotsEl.appendChild(btn);
    });

    // 2. Render Toolbar Class Filters (Primary slot only)
    const activeRow = sel.focus;
    const activeSlot = RESPAWN_SLOTS[activeRow];
    const rowView = sel.view(activeRow);
    const allSlotIds = rowView.list.filter((id) => id > 0);
    const activeAllowed = slotAllowed(activeSlot, sel.weaponsFlag);

    this.filtersEl.textContent = "";
    if (activeRow === 0) {
      for (const f of PRIMARY_FILTERS) {
        const count = f.classes
          ? allSlotIds.filter((id) => f.classes!.includes(this.catalog(id)?.className ?? "")).length
          : allSlotIds.length;
        if (f.id !== "all" && count === 0) continue;
        const pBtn = document.createElement("button");
        pBtn.type = "button";
        pBtn.className = `pbrsp-pill${this.primaryFilterId === f.id ? " on" : ""}`;
        pBtn.textContent = `${f.label} (${count})`;
        pBtn.onclick = () => {
          this.primaryFilterId = f.id;
          this.dirty = true;
          this.renderPanel();
        };
        this.filtersEl.appendChild(pBtn);
      }
    }

    const activeFilter = activeRow === 0
      ? PRIMARY_FILTERS.find((f) => f.id === this.primaryFilterId) ?? PRIMARY_FILTERS[0]
      : PRIMARY_FILTERS[0];
    const q = this.searchQuery.trim().toLowerCase();
    this.clearSearchBtn.style.display = q || (activeRow === 0 && activeFilter.id !== "all") ? "" : "none";

    // Filter + deterministically sort (Selected -> Equipped -> A-Z)
    const filteredIds = allSlotIds
      .filter((id) => {
        const info = this.catalog(id);
        if (activeFilter.classes && !activeFilter.classes.includes(info?.className ?? "")) return false;
        if (q && !this.name(id).toLowerCase().includes(q) && !String(id).includes(q)) return false;
        return true;
      })
      .sort((a, b) => {
        const pa = a === rowView.cur ? 0 : a === this.equippedRef[activeSlot] ? 1 : 2;
        const pb = b === rowView.cur ? 0 : b === this.equippedRef[activeSlot] ? 1 : 2;
        if (pa !== pb) return pa - pb;
        return ID_COLLATOR.compare(this.name(a), this.name(b));
      });

    this.countEl.textContent = `${filteredIds.length} senjata`;

    // 3. Render Weapon Cards Grid
    this.gridEl.textContent = "";
    if (!activeAllowed) {
      const empty = document.createElement("div");
      empty.className = "pbrsp-empty";
      empty.textContent = `Slot ${SLOT_LABELS[activeRow]} dikunci oleh aturan senjata room ini.`;
      this.gridEl.appendChild(empty);
      return;
    }
    if (filteredIds.length === 0) {
      const empty = document.createElement("div");
      empty.className = "pbrsp-empty";
      empty.textContent = q
        ? `Tidak ada senjata yang cocok dengan "${this.searchQuery.trim()}".`
        : `Belum ada senjata di slot ${SLOT_LABELS[activeRow]}.`;
      this.gridEl.appendChild(empty);
      return;
    }

    for (const id of filteredIds) {
      const info = this.catalog(id);
      const cInfo = this.cards.get(id);
      const isSelected = id === rowView.cur;
      const isEquipped = id === this.equippedRef[activeSlot];

      const card = document.createElement("button");
      card.type = "button";
      card.className = `pbrsp-card${isSelected ? " selected" : ""}`;
      card.onclick = () => {
        if (sel.selectItem(activeRow, id)) {
          this.dirty = true;
          this.renderPanel();
        }
      };
      card.ondblclick = () => {
        if (sel.selectItem(activeRow, id)) this.close(true);
      };

      const top = document.createElement("div");
      top.className = "pbrsp-card-top";
      const clsLbl = document.createElement("span");
      clsLbl.className = "pbrsp-card-cls";
      clsLbl.textContent = info?.className ?? SLOT_LABELS[activeRow];
      const tags = document.createElement("div");
      tags.className = "pbrsp-card-tags";
      const addTag = (txt: string, kind: "sel" | "eq" | "feat") => {
        const sp = document.createElement("span");
        sp.className = `pbrsp-tag ${kind}`;
        sp.textContent = txt;
        tags.appendChild(sp);
      };
      if (isSelected) addTag("Dipilih", "sel");
      else if (isEquipped) addTag("Aktif", "eq");
      if (cInfo?.dual) addTag("Dual", "feat");
      else if (cInfo?.laser) addTag("Laser", "feat");
      else if (cInfo?.scope) addTag("Scope", "feat");
      else if (cInfo?.ext) addTag("+Ext", "feat");
      top.append(clsLbl, tags);

      const icoBox = document.createElement("div");
      icoBox.className = "pbrsp-card-ico-box";
      this.renderIconBox(icoBox, id, 140, 40, info?.className ?? SLOT_LABELS[activeRow]);

      const nm = document.createElement("div");
      nm.className = "pbrsp-card-name";
      nm.textContent = this.name(id);

      card.append(top, icoBox, nm);
      this.gridEl.appendChild(card);
    }
  }

  dispose(): void {
    delete document.documentElement.dataset.pbRespawnOpen;
    this.abort.abort();
    this.waitEl.remove();
    this.backdrop.remove();
  }
}
