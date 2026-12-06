import type { Lobby2017 } from "../../core/controller.ts";
import { isMobileDevice } from "../../../gameplay/settings.ts";
import { ItemEquipType, type InventoryItem } from "../../types.ts";
import { inventoryData, inventoryItems, isUnequippableSlot, termText } from "../../screens/model.ts";
import { equipSlotOf, itemTerm, type ItemFilter, type ItemTab } from "../../state/itemInfo.ts";
import { itemDesc, itemName } from "../../state/itemNames.ts";
import { weaponStats } from "../../screensCross/pages/common.ts";
import { prefetchModels } from "../../screensCross/preview.ts";
import { isInteractiveUseItem } from "./useItemModal.ts";
import {
  bindCharaDragZone,
  esc,
  fmtInt,
  paintItemBox,
  renderItemStatsCardHtml,
  type ShowroomViewOpts,
} from "../helpers.ts";

const TABS: [ItemTab, string][] = [["weapon", "Senjata"], ["chara", "Karakter"], ["item", "Item"]];

const SUB_FILTERS: Record<ItemTab, [ItemFilter, string][]> = {
  weapon: [["all", "Semua"], ["primary", "Utama"], ["secondary", "Sekunder"], ["melee", "Jarak dekat"], ["throw", "Lempar"], ["special", "Spesial"]],
  chara: [["all", "Semua"], ["chara", "Karakter"], ["head", "Kepala"], ["face", "Masker"], ["beret", "Baret"]],
  item: [["all", "Semua"], ["maintenance", "Maintenance"], ["expendable", "Sekali Pakai"]],
};

const SLOT_FILTERS: Record<ItemTab, ItemFilter[]> = {
  weapon: ["primary", "secondary", "melee", "throw", "special"],
  chara: ["chara", "chara", "head", "face", "beret"],
  item: ["all"],
};

export function renderInventoryView(container: HTMLElement, ctl: Lobby2017, opts?: ShowroomViewOpts): void {
  const s = ctl.session;
  if (!s) return;

  const grid = document.createElement("div");
  grid.className = "neon-lobby-grid neon-inv-grid neon-shop-grid";

  const data = inventoryData(s.player, ctl.menu);
  const items = inventoryItems(s.player, ctl.menu);
  prefetchModels(ctl.menu.tab, items.slice(0, 18).map((x) => x.itemId));

  // Left: 3D Showroom Exposure + Back/Team Top + Drag Zone + Bottom Item Info & Stats Card
  const left = document.createElement("div");
  left.className = "neon-showroom-col";
  const picked = items.find((x) => x.objectId === ctl.menu.selected) ?? items[0] ?? null;
  const pickedEquipped = picked ? s.player.isEquipped(picked) : false;
  const now = Date.now();
  const isActiveBuff = (it: InventoryItem) =>
    equipSlotOf(it.itemId) === null &&
    !isInteractiveUseItem(it.itemId) &&
    (it.equip === ItemEquipType.Temporary || it.equip === ItemEquipType.Permanent) &&
    itemTerm(it, now).kind !== "expired";

  const topRow = document.createElement("div");
  topRow.className = "neon-showroom-top";
  topRow.innerHTML = `
    <button type="button" class="neon-back-chip" id="nin-showroom-back">‹ Kembali</button>
    ${ctl.menu.tab === "chara" ? `
      <div class="neon-pills">
        <button type="button" class="neon-pill ${ctl.menu.team === 0 ? "active-orange" : ""}" id="nin-team-red" style="min-height:28px;padding:0 8px;font-size:11px;">Oranye</button>
        <button type="button" class="neon-pill ${ctl.menu.team === 1 ? "active" : ""}" id="nin-team-blue" style="min-height:28px;padding:0 8px;font-size:11px;">Biru</button>
      </div>` : ""}`;
  topRow.querySelector<HTMLButtonElement>("#nin-showroom-back")!.onclick = () => ctl.closeMenu();
  topRow.querySelector<HTMLButtonElement>("#nin-team-red")?.addEventListener("click", () => ctl.setMenu({ team: 0 }));
  topRow.querySelector<HTMLButtonElement>("#nin-team-blue")?.addEventListener("click", () => ctl.setMenu({ team: 1 }));

  const dragZone = document.createElement("div");
  dragZone.className = "neon-chara-drag-zone";
  dragZone.title = "Geser kiri/kanan untuk memutar karakter";
  bindCharaDragZone(dragZone, opts?.onRotateChara, opts?.onResetChara);
  if (opts?.liteMode) {
    dragZone.innerHTML = `<button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="nin-enable-3d">Aktifkan Preview 3D</button>`;
    dragZone.querySelector<HTMLButtonElement>("#nin-enable-3d")!.onclick = () => opts.onEnable3d?.();
  }

  const statsHost = document.createElement("div");
  statsHost.className = "neon-showroom-bottom";
  let currentPickedObjId = picked?.objectId ?? 0;
  const renderStatsHost = (it: InventoryItem | null): void => {
    currentPickedObjId = it?.objectId ?? 0;
    if (!it) {
      statsHost.innerHTML = "";
      return;
    }
    const itEquipped = s.player.isEquipped(it);
    const pickedStats = weaponStats(it.itemId, () => {
      if (currentPickedObjId === it.objectId && statsHost.isConnected) renderStatsHost(it);
    });
    statsHost.innerHTML = renderItemStatsCardHtml({
      name: itemName(it.itemId).name,
      subline: `<span style="color:var(--neon-cyan);">${esc(termText(itemTerm(it, now)))}</span>`,
      badgeHtml: itEquipped
        ? `<span class="neon-badge-ready" style="font-size:10px;padding:1px 5px;">✓ Dipakai</span>`
        : isActiveBuff(it)
          ? `<span class="neon-badge-ready" style="font-size:10px;padding:1px 5px;">✓ Aktif</span>`
          : "",
      desc: itemDesc(it.itemId),
      stats: pickedStats,
      collapsed: opts?.statsCollapsed,
    });
    statsHost.querySelector<HTMLButtonElement>("[data-istats-toggle]")?.addEventListener("click", () => opts?.onToggleStats?.());
  };
  renderStatsHost(picked);

  left.append(topRow, dragZone, statsHost);

  // Right: Reference-style Equipped Strip + Filter Bar + Catalog Grid + Sticky Foot
  const panel = document.createElement("div");
  panel.className = "neon-panel neon-scroll-panel neon-shop-panel neon-inv-panel";

  // 1. Horizontal 5-slot Equipped Strip
  if (ctl.menu.tab !== "item") {
    const strip = document.createElement("div");
    strip.className = "neon-inv-slots";
    data.loadoutTitles.forEach((title, idx) => {
      const id = data.loadoutItems[idx] ?? 0;
      const targetFilter = SLOT_FILTERS[ctl.menu.tab][idx] ?? "all";
      const isCharaSlot = ctl.menu.tab === "chara" && (idx === 0 || idx === 1);
      const isAct = isCharaSlot
        ? (ctl.menu.filter === "chara" && ctl.menu.team === idx)
        : ctl.menu.filter === targetFilter;
      const box = document.createElement("button");
      box.type = "button";
      box.className = `neon-inv-slot ${isAct ? "active" : ""}`;
      box.innerHTML = `
        <span class="neon-inv-slot-lbl">${esc(title)}</span>
        <div class="neon-inv-slot-ico"></div>`;
      const mobileSlot = isMobileDevice();
      if (id) paintItemBox(box.querySelector<HTMLElement>(".neon-inv-slot-ico")!, id, mobileSlot ? 76 : 94, mobileSlot ? 22 : 34);
      else box.querySelector<HTMLElement>(".neon-inv-slot-ico")!.innerHTML = `<span style="font-size:11px;color:var(--neon-dim);">-</span>`;
      box.onclick = () => {
        if (isCharaSlot) {
          ctl.setMenu({ filter: "chara", team: idx as 0 | 1, top: 0, selected: null, confirming: false });
        } else {
          ctl.setMenu({ filter: targetFilter, top: 0, selected: null, confirming: false });
        }
      };
      strip.appendChild(box);
    });
    panel.appendChild(strip);
  }

  // 2. Compact Single Header Bar (Tabs + Search + Back)
  const head = document.createElement("div");
  head.className = "neon-shop-head";
  head.innerHTML = `
    <div class="neon-shop-head-left">
      <div class="neon-pills neon-shop-tabs" id="nin-tabs"></div>
    </div>
    <div class="neon-shop-head-right">
      <div class="neon-search-wrap neon-shop-search" id="nin-search-wrap">
        <span class="neon-search-ico">🔍</span>
      </div>
      <button type="button" class="neon-btn neon-btn-sm" id="nin-back" title="Kembali ke Lobby">↩</button>
    </div>`;

  const tabsEl = head.querySelector<HTMLElement>("#nin-tabs")!;
  for (const [tab, label] of TABS) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `neon-pill ${ctl.menu.tab === tab ? "active" : ""}`;
    b.textContent = label;
    b.onclick = () => ctl.setMenu({ tab, filter: "all", top: 0, selected: null, confirming: false });
    tabsEl.appendChild(b);
  }
  const searchInp = document.createElement("input");
  searchInp.type = "text";
  searchInp.className = "neon-input";
  searchInp.placeholder = "Cari item...";
  searchInp.value = ctl.menu.search;
  searchInp.oninput = () => ctl.input("search", searchInp.value);
  searchInp.onkeydown = (e) => e.stopPropagation();
  head.querySelector<HTMLElement>("#nin-search-wrap")!.appendChild(searchInp);
  head.querySelector<HTMLButtonElement>("#nin-back")!.onclick = () => ctl.closeMenu();
  panel.appendChild(head);

  // 3. Sub-filter Row + Item Count
  const subbar = document.createElement("div");
  subbar.className = "neon-shop-subbar";
  const subs = document.createElement("div");
  subs.className = "neon-pills neon-shop-subpills";
  for (const [f, label] of SUB_FILTERS[ctl.menu.tab]) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `neon-pill ${ctl.menu.filter === f ? "active" : ""}`;
    b.textContent = label;
    b.onclick = () => ctl.setMenu({ filter: f, top: 0, selected: null, confirming: false });
    subs.appendChild(b);
  }
  const countBadge = document.createElement("span");
  countBadge.className = "neon-shop-count neon-num";
  countBadge.textContent = `${fmtInt(items.length)} item`;
  subbar.append(subs, countBadge);
  panel.appendChild(subbar);

  // 4. Clean Item Grid + 5. Sticky Bottom Bar for Selected Item + Primary Action
  const cardGrid = document.createElement("div");
  cardGrid.className = "neon-card-grid neon-shop-cards";

  const foot = document.createElement("div");
  foot.className = "neon-inv-foot";

  const renderInvFoot = (it: InventoryItem | null): void => {
    if (!it) {
      foot.innerHTML = `<span style="font-size:12px;color:var(--neon-muted);">Pilih item untuk memasang ke loadout</span>`;
      return;
    }
    const equipped = s.player.isEquipped(it);
    const activeBuff = !equipped && isActiveBuff(it);
    const slot = equipSlotOf(it.itemId);
    const canUnequip = equipped && slot !== null && isUnequippableSlot(slot);
    const isConsumable = slot === null;
    const lockedActive = (equipped && !canUnequip) || activeBuff;
    const btnClass = canUnequip
      ? "neon-btn-danger"
      : lockedActive
        ? "neon-btn-outline-cyan"
        : "neon-btn-primary";
    const btnText = canUnequip
      ? "Lepas"
      : equipped
        ? "✓ Sedang Dipakai"
        : activeBuff
          ? "✓ Sedang Aktif"
          : isConsumable
            ? "Gunakan"
            : "Pakai";
    foot.innerHTML = `
      <div style="min-width:0;">
        <div style="font-size:14px;font-weight:900;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(itemName(it.itemId).name)}</div>
        <div style="font-size:11px;color:var(--neon-muted);">${esc(termText(itemTerm(it, now)))}</div>
      </div>
      <button type="button" class="neon-btn ${btnClass} neon-btn-sm" id="nin-use-btn" style="min-width:118px;" ${lockedActive ? "disabled" : ""}>
        ${btnText}
      </button>`;
    foot.querySelector<HTMLButtonElement>("#nin-use-btn")!.onclick = () => {
      if (ctl.menu.selected !== it.objectId) ctl.setMenu({ selected: it.objectId, confirming: false });
      if (ctl.cosmeticUse?.(it)) return;
      void ctl.equip();
    };
  };

  const BATCH_SIZE = 48;
  let batchObserver: IntersectionObserver | null = null;

  const renderInventoryCards = (): void => {
    batchObserver?.disconnect();
    batchObserver = null;
    const liveItems = inventoryItems(s.player, ctl.menu);
    prefetchModels(ctl.menu.tab, liveItems.slice(0, 8).map((x) => x.itemId));
    countBadge.textContent = `${fmtInt(liveItems.length)} item`;
    cardGrid.innerHTML = "";

    const curPicked = liveItems.find((x) => x.objectId === ctl.menu.selected) ?? liveItems[0] ?? null;
    renderStatsHost(curPicked);
    renderInvFoot(curPicked);

    if (!liveItems.length) {
      cardGrid.innerHTML = `<div style="grid-column:1/-1;text-align:center;padding:32px;color:var(--neon-muted);">Tidak ada item yang cocok.</div>`;
      return;
    }

    const mobileCard = isMobileDevice();
    const buildCard = (it: InventoryItem): HTMLElement => {
      const equipped = s.player.isEquipped(it);
      const activeBuff = !equipped && isActiveBuff(it);
      const selected = ctl.menu.selected === it.objectId;
      const card = document.createElement("div");
      card.className = `neon-item-card neon-shop-card ${selected ? "selected" : ""}`;
      card.innerHTML = `
        <div class="neon-shop-card-top">
          <strong class="neon-shop-item-name">${esc(itemName(it.itemId).name)}</strong>
        </div>
        <div class="neon-item-iconbox"></div>
        <div class="neon-inv-card-foot">
          <span class="neon-inv-eq-lbl">${equipped ? "✓ Dipakai" : activeBuff ? "✓ Aktif" : ""}</span>
          <span style="font-size:11px;color:var(--neon-muted);">${esc(termText(itemTerm(it, now)))}</span>
        </div>`;
      paintItemBox(card.querySelector<HTMLElement>(".neon-item-iconbox")!, it.itemId, mobileCard ? 116 : 152, mobileCard ? 50 : 54);
      card.onclick = () => {
        if (ctl.menu.selected === it.objectId) return;
        ctl.menu = { ...ctl.menu, selected: it.objectId, confirming: false };
        cardGrid.querySelector<HTMLElement>(".neon-shop-card.selected")?.classList.remove("selected");
        card.classList.add("selected");
        renderStatsHost(it);
        renderInvFoot(it);
        opts?.onPreviewChange?.();
      };
      card.ondblclick = () => {
        if (ctl.menu.selected !== it.objectId) ctl.setMenu({ selected: it.objectId, confirming: false });
        if (ctl.cosmeticUse?.(it)) return;
        if (isActiveBuff(it)) return;
        void ctl.equip();
      };
      return card;
    };

    let offset = 0;
    const sentinel = document.createElement("div");
    sentinel.className = "neon-grid-sentinel";

    const appendNextBatch = () => {
      if (!cardGrid.isConnected && offset > 0) {
        batchObserver?.disconnect();
        batchObserver = null;
        return;
      }
      const end = Math.min(liveItems.length, offset + BATCH_SIZE);
      if (offset >= end) {
        sentinel.remove();
        batchObserver?.disconnect();
        batchObserver = null;
        return;
      }
      const frag = document.createDocumentFragment();
      for (; offset < end; offset++) {
        frag.appendChild(buildCard(liveItems[offset]));
      }
      if (sentinel.parentNode === cardGrid) {
        cardGrid.insertBefore(frag, sentinel);
      } else {
        cardGrid.appendChild(frag);
      }
      if (offset >= liveItems.length) {
        sentinel.remove();
        batchObserver?.disconnect();
        batchObserver = null;
      }
    };

    appendNextBatch();
    if (offset < liveItems.length) {
      if (typeof IntersectionObserver !== "undefined") {
        cardGrid.appendChild(sentinel);
        batchObserver = new IntersectionObserver(
          (entries) => {
            if (entries.some((e) => e.isIntersecting)) appendNextBatch();
          },
          { rootMargin: "400px 0px" },
        );
        batchObserver.observe(sentinel);
      } else {
        while (offset < liveItems.length) appendNextBatch();
      }
    }
  };

  searchInp.oninput = () => {
    ctl.menu = { ...ctl.menu, search: searchInp.value, top: 0, selected: null };
    renderInventoryCards();
  };
  renderInventoryCards();
  panel.append(cardGrid, foot);

  grid.append(left, panel);
  container.appendChild(grid);
}
