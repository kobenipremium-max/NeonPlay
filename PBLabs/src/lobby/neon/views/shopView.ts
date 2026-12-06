import type { Lobby2017 } from "../../core/controller.ts";
import { isMobileDevice } from "../../../gameplay/settings.ts";
import { MAX_OPTIONS, optionText, priceText, shopData, shopOffers, type ShopCurrencyFilter, type ShopSort } from "../../screens/model.ts";
import { priceIn, type ShopOffer } from "../../state/ShopStore.ts";
import { type ItemFilter, type ItemTab } from "../../state/itemInfo.ts";
import { itemDesc, itemName } from "../../state/itemNames.ts";
import { weaponStats } from "../../screensCross/pages/common.ts";
import { prefetchModels } from "../../screensCross/preview.ts";
import {
  bindCharaDragZone,
  esc,
  fmtInt,
  paintItemBox,
  renderItemStatsCardHtml,
  type ShowroomViewOpts,
} from "../helpers.ts";

const SORT_OPTIONS: [ShopSort, string][] = [
  ["name-asc", "Nama A–Z"],
  ["name-desc", "Nama Z–A"],
  ["price-asc", "Termurah"],
  ["price-desc", "Termahal"],
  ["featured", "Populer / Spesial"],
];

const CURRENCY_FILTERS: [ShopCurrencyFilter, string][] = [
  ["all", "Semua"],
  ["gold", "🪙 Gold"],
  ["cash", "💎 Cash"],
];

const TABS: { tab?: ItemTab; hot?: boolean; label: string }[] = [
  { hot: true, label: "⭐ Limited & Hot" },
  { tab: "weapon", label: "Senjata" },
  { tab: "chara", label: "Karakter" },
  { tab: "item", label: "Item" },
];

const SUB_FILTERS: Record<ItemTab, [ItemFilter, string][]> = {
  weapon: [["all", "Semua"], ["primary", "Utama"], ["secondary", "Pistol"], ["melee", "Pisau"], ["throw", "Granat"], ["special", "Spesial"]],
  chara: [["all", "Semua"], ["chara", "Karakter"], ["head", "Kepala"], ["face", "Masker"], ["beret", "Baret"]],
  item: [["all", "Semua"], ["maintenance", "Maintenance"], ["expendable", "Sekali Pakai"]],
};

function minPriceHtml(o: ShopOffer, currFilter: ShopCurrencyFilter): string {
  const gPrices = o.options.filter((x) => x.priceGold > 0).map((x) => x.priceGold);
  const cPrices = o.options.filter((x) => x.priceCash > 0).map((x) => x.priceCash);
  if (currFilter === "gold" && gPrices.length) {
    return `<span class="neon-gold">🪙 ${fmtInt(Math.min(...gPrices))}</span>`;
  }
  if (currFilter === "cash" && cPrices.length) {
    return `<span class="neon-cash">💎 ${fmtInt(Math.min(...cPrices))}</span>`;
  }
  if (cPrices.length) {
    return `<span class="neon-cash">💎 ${fmtInt(Math.min(...cPrices))}</span>`;
  }
  if (gPrices.length) {
    return `<span class="neon-gold">🪙 ${fmtInt(Math.min(...gPrices))}</span>`;
  }
  return "-";
}

export function renderShopView(
  container: HTMLElement,
  ctl: Lobby2017,
  onOpenVipShop: () => void,
  opts?: ShowroomViewOpts,
): void {
  const s = ctl.session;
  if (!s) return;

  const grid = document.createElement("div");
  grid.className = "neon-lobby-grid neon-shop-grid";

  const chr = ctl.chrome();
  const offers = shopOffers(s.shop, ctl.menu);
  const data = shopData(s.player, s.shop, ctl.menu);
  const currFilter: ShopCurrencyFilter = ctl.menu.currencyFilter ?? "all";
  const sortMode: ShopSort = ctl.menu.sort ?? (ctl.menu.hot ? "featured" : "name-asc");
  const defaultSort: ShopSort = ctl.menu.hot ? "featured" : "name-asc";
  const ownedIds = new Set<number>(s.player.items().map((x) => x.itemId));
  const picked = offers.find((x) => x.itemId === ctl.menu.selected) ?? offers[0] ?? null;

  // Left: 3D Showroom Exposure + Back/Team Top + Drag Zone + Bottom Item Info & Stats Card
  const left = document.createElement("div");
  left.className = "neon-showroom-col";

  const topRow = document.createElement("div");
  topRow.className = "neon-showroom-top";
  topRow.innerHTML = `
    <button type="button" class="neon-back-chip" id="nsh-showroom-back">‹ Kembali</button>
    ${!ctl.menu.hot && ctl.menu.tab === "chara" ? `
      <div class="neon-pills">
        <button type="button" class="neon-pill ${ctl.menu.team === 0 ? "active-orange" : ""}" id="nsh-team-red" style="min-height:28px;padding:0 8px;font-size:11px;">Oranye</button>
        <button type="button" class="neon-pill ${ctl.menu.team === 1 ? "active" : ""}" id="nsh-team-blue" style="min-height:28px;padding:0 8px;font-size:11px;">Biru</button>
      </div>` : ""}`;
  topRow.querySelector<HTMLButtonElement>("#nsh-showroom-back")!.onclick = () => ctl.closeMenu();
  topRow.querySelector<HTMLButtonElement>("#nsh-team-red")?.addEventListener("click", () => ctl.setMenu({ team: 0 }));
  topRow.querySelector<HTMLButtonElement>("#nsh-team-blue")?.addEventListener("click", () => ctl.setMenu({ team: 1 }));

  const dragZone = document.createElement("div");
  dragZone.className = "neon-chara-drag-zone";
  dragZone.title = "Geser kiri/kanan untuk memutar karakter";
  bindCharaDragZone(dragZone, opts?.onRotateChara, opts?.onResetChara);
  if (opts?.liteMode) {
    dragZone.innerHTML = `<button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm" id="nsh-enable-3d">Aktifkan Preview 3D</button>`;
    dragZone.querySelector<HTMLButtonElement>("#nsh-enable-3d")!.onclick = () => opts.onEnable3d?.();
  }

  const statsHost = document.createElement("div");
  statsHost.className = "neon-showroom-bottom";
  let currentPickedId = picked?.itemId ?? 0;
  const renderStatsHost = (item: ShopOffer | null): void => {
    currentPickedId = item?.itemId ?? 0;
    if (!item) {
      statsHost.innerHTML = "";
      return;
    }
    const owned = ownedIds.has(item.itemId);
    const pickedStats = weaponStats(item.itemId, () => {
      if (currentPickedId === item.itemId && statsHost.isConnected) renderStatsHost(item);
    });
    statsHost.innerHTML = renderItemStatsCardHtml({
      name: itemName(item.itemId).name,
      subline: `<span class="neon-num">${minPriceHtml(item, currFilter)}</span>`,
      badgeHtml: owned ? `<span class="neon-owned-tag" style="font-size:9.5px;padding:1px 5px;">✓ Dimiliki</span>` : "",
      desc: itemDesc(item.itemId),
      stats: pickedStats,
      collapsed: opts?.statsCollapsed,
    });
    statsHost.querySelector<HTMLButtonElement>("[data-istats-toggle]")?.addEventListener("click", () => opts?.onToggleStats?.());
  };
  renderStatsHost(picked);

  left.append(topRow, dragZone, statsHost);

  // Right: Shop Catalog (maximized catalog area with single compact top bar)
  const panel = document.createElement("div");
  panel.className = "neon-panel neon-scroll-panel neon-shop-panel";

  const head = document.createElement("div");
  head.className = "neon-shop-head";
  head.innerHTML = `
    <div class="neon-shop-head-left">
      <h2 class="neon-section-title neon-shop-title">Toko</h2>
      <div class="neon-pills neon-shop-tabs" id="nsh-tabs"></div>
    </div>
    <div class="neon-shop-head-right">
      <div class="neon-search-wrap neon-shop-search" id="nsh-search-wrap">
        <span class="neon-search-ico">🔍</span>
      </div>
      <button type="button" class="neon-btn neon-btn-outline-cyan neon-btn-sm neon-shop-vip-btn" id="nsh-vip-top" title="Buka VIP &amp; Edisi Terbatas">★ VIP</button>
      <button type="button" class="neon-btn neon-btn-sm" id="nsh-back" title="Kembali ke Lobby">↩</button>
    </div>`;

  const tabsEl = head.querySelector<HTMLElement>("#nsh-tabs")!;
  for (const t of TABS) {
    const isAct = t.hot ? !!ctl.menu.hot : (!ctl.menu.hot && ctl.menu.tab === t.tab);
    const b = document.createElement("button");
    b.type = "button";
    b.className = `neon-pill ${isAct ? "active" : ""}`;
    b.textContent = t.label;
    b.onclick = () => {
      if (t.hot) ctl.setMenu({ hot: true, filter: "all", top: 0, selected: null, sort: "featured" });
      else ctl.setMenu({ tab: t.tab!, hot: false, filter: "all", top: 0, selected: null, sort: ctl.menu.hot ? "name-asc" : (ctl.menu.sort ?? "name-asc") });
    };
    tabsEl.appendChild(b);
  }
  const searchInp = document.createElement("input");
  searchInp.type = "text";
  searchInp.className = "neon-input";
  searchInp.placeholder = "Cari senjata / item...";
  searchInp.value = ctl.menu.search;
  searchInp.oninput = () => ctl.input("search", searchInp.value);
  searchInp.onkeydown = (e) => e.stopPropagation();
  head.querySelector<HTMLElement>("#nsh-search-wrap")!.appendChild(searchInp);
  head.querySelector<HTMLButtonElement>("#nsh-vip-top")!.onclick = onOpenVipShop;
  head.querySelector<HTMLButtonElement>("#nsh-back")!.onclick = () => ctl.closeMenu();
  panel.appendChild(head);

  const subbar = document.createElement("div");
  subbar.className = "neon-shop-subbar";

  if (!ctl.menu.hot) {
    const subs = document.createElement("div");
    subs.className = "neon-pills neon-shop-subpills";
    for (const [f, label] of SUB_FILTERS[ctl.menu.tab]) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `neon-pill ${ctl.menu.filter === f ? "active" : ""}`;
      b.textContent = label;
      b.onclick = () => ctl.setMenu({ filter: f, top: 0, selected: null });
      subs.appendChild(b);
    }
    subbar.appendChild(subs);
  } else {
    const hotLabel = document.createElement("span");
    hotLabel.className = "neon-shop-hot-label";
    hotLabel.textContent = "Edisi Terbatas & Koleksi Spesial";
    subbar.appendChild(hotLabel);
  }

  const controls = document.createElement("div");
  controls.className = "neon-shop-controls";

  const currWrap = document.createElement("div");
  currWrap.className = "neon-pills neon-shop-curr";
  for (const [cf, label] of CURRENCY_FILTERS) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `neon-pill ${currFilter === cf ? "active" : ""}`;
    b.textContent = label;
    b.onclick = () => ctl.setMenu({ currencyFilter: cf, top: 0, selected: null });
    currWrap.appendChild(b);
  }
  controls.appendChild(currWrap);

  const sortSel = document.createElement("select");
  sortSel.className = "neon-select neon-shop-sort";
  sortSel.setAttribute("aria-label", "Urutkan item toko");
  for (const [val, label] of SORT_OPTIONS) {
    const opt = document.createElement("option");
    opt.value = val;
    opt.textContent = label;
    opt.selected = sortMode === val;
    sortSel.appendChild(opt);
  }
  sortSel.onchange = () => ctl.setMenu({ sort: sortSel.value as ShopSort, sortAZ: sortSel.value === "name-asc", top: 0, selected: null });
  controls.appendChild(sortSel);

  const resetBtn = document.createElement("button");
  resetBtn.type = "button";
  resetBtn.className = "neon-btn neon-btn-sm neon-shop-reset";
  resetBtn.textContent = "Reset";
  resetBtn.onclick = () => ctl.setMenu({ search: "", filter: "all", currencyFilter: "all", sort: defaultSort, sortAZ: !ctl.menu.hot, top: 0, selected: null });
  controls.appendChild(resetBtn);

  const countBadge = document.createElement("span");
  countBadge.className = "neon-shop-count neon-num";
  controls.appendChild(countBadge);

  subbar.appendChild(controls);
  panel.appendChild(subbar);

  const cardGrid = document.createElement("div");
  cardGrid.className = "neon-card-grid neon-shop-cards";

  const foot = document.createElement("div");
  foot.className = "neon-inv-foot neon-shop-foot";

  const renderShopFoot = (item: ShopOffer | null): void => {
    if (!item) {
      foot.innerHTML = `<span style="font-size:12px;color:var(--neon-muted);">Pilih item untuk melihat detail &amp; membeli</span>`;
      return;
    }
    const owned = ownedIds.has(item.itemId);
    foot.innerHTML = `
      <div style="min-width:0;flex:1;">
        <div style="display:flex;align-items:center;gap:6px;min-width:0;">
          <strong style="font-size:13.5px;font-weight:900;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(itemName(item.itemId).name)}</strong>
          ${owned ? `<span class="neon-owned-tag" style="font-size:10px;padding:1px 5px;">✓ Dimiliki</span>` : ""}
        </div>
        <div class="neon-num" style="font-size:11.5px;color:var(--neon-muted);margin-top:1px;">Mulai ${minPriceHtml(item, currFilter)}</div>
      </div>
      <button type="button" class="neon-btn neon-btn-primary neon-btn-sm" id="nsh-foot-buy" style="min-width:104px;">Beli</button>`;
    foot.querySelector<HTMLButtonElement>("#nsh-foot-buy")!.onclick = () => {
      if (ctl.menu.selected !== item.itemId) {
        ctl.setMenu({ selected: item.itemId, option: 0, confirming: false });
      }
      ctl.openBuy();
    };
  };

  const BATCH_SIZE = 48;
  let batchObserver: IntersectionObserver | null = null;

  const renderShopCards = (): void => {
    batchObserver?.disconnect();
    batchObserver = null;
    const liveOffers = shopOffers(s.shop, ctl.menu);
    prefetchModels(ctl.menu.tab, liveOffers.slice(0, 8).map((x) => x.itemId));
    resetBtn.style.display = (ctl.menu.search || currFilter !== "all" || sortMode !== defaultSort) ? "" : "none";
    countBadge.textContent = `${fmtInt(liveOffers.length)} item`;
    cardGrid.innerHTML = "";

    const curPicked = liveOffers.find((x) => x.itemId === ctl.menu.selected) ?? liveOffers[0] ?? null;
    renderStatsHost(curPicked);
    renderShopFoot(curPicked);

    if (s.shop.status === "loading") {
      cardGrid.innerHTML = `<div style="grid-column:1/-1;text-align:center;padding:32px;color:var(--neon-muted);">Memuat katalog toko...</div>`;
      return;
    }
    if (!liveOffers.length) {
      cardGrid.innerHTML = `<div style="grid-column:1/-1;text-align:center;padding:32px;color:var(--neon-muted);">Item tidak ditemukan.</div>`;
      return;
    }

    const mobileCard = isMobileDevice();
    const buildCard = (o: ShopOffer): HTMLElement => {
      const selected = ctl.menu.selected === o.itemId;
      const owned = ownedIds.has(o.itemId);
      const minText = minPriceHtml(o, currFilter);

      const card = document.createElement("div");
      card.className = `neon-item-card neon-shop-card ${selected ? "selected" : ""}`;
      card.innerHTML = `
        <div class="neon-shop-card-top">
          <strong class="neon-shop-item-name">${esc(itemName(o.itemId).name)}</strong>
          ${owned ? `<span class="neon-owned-tag">✓ Dimiliki</span>` : ""}
        </div>
        <div class="neon-item-iconbox"></div>
        <div class="neon-shop-card-foot">
          <span class="neon-shop-price neon-num">${minText}</span>
        </div>`;
      paintItemBox(card.querySelector<HTMLElement>(".neon-item-iconbox")!, o.itemId, mobileCard ? 116 : 156, mobileCard ? 50 : 58);
      card.onclick = () => {
        if (ctl.menu.selected === o.itemId) {
          ctl.setMenu({ selected: o.itemId, option: 0, confirming: false });
          ctl.openBuy();
        } else {
          ctl.menu = { ...ctl.menu, selected: o.itemId, option: 0, confirming: false };
          cardGrid.querySelector<HTMLElement>(".neon-shop-card.selected")?.classList.remove("selected");
          card.classList.add("selected");
          renderStatsHost(o);
          renderShopFoot(o);
          opts?.onPreviewChange?.();
        }
      };
      card.ondblclick = () => {
        ctl.setMenu({ selected: o.itemId, option: 0, confirming: false });
        ctl.openBuy();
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
      const end = Math.min(liveOffers.length, offset + BATCH_SIZE);
      if (offset >= end) {
        sentinel.remove();
        batchObserver?.disconnect();
        batchObserver = null;
        return;
      }
      const frag = document.createDocumentFragment();
      for (; offset < end; offset++) {
        frag.appendChild(buildCard(liveOffers[offset]));
      }
      if (sentinel.parentNode === cardGrid) {
        cardGrid.insertBefore(frag, sentinel);
      } else {
        cardGrid.appendChild(frag);
      }
      if (offset >= liveOffers.length) {
        sentinel.remove();
        batchObserver?.disconnect();
        batchObserver = null;
      }
    };

    appendNextBatch();
    if (offset < liveOffers.length) {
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
        while (offset < liveOffers.length) appendNextBatch();
      }
    }
  };

  searchInp.oninput = () => {
    ctl.menu = { ...ctl.menu, search: searchInp.value, top: 0, selected: null };
    renderShopCards();
  };
  renderShopCards();
  panel.append(cardGrid, foot);

  // Buy Modal (if ctl.buy is open)
  if (ctl.buy && data.selectedItemId) {
    const offer = s.shop.offer(data.selectedItemId);
    if (offer) {
      const b = ctl.buy;
      const back = document.createElement("div");
      back.className = "neon-backdrop";
      back.onclick = (e) => { if (e.target === back && !b.busy) ctl.click("buy", "SBN_Cancel"); };

      const modal = document.createElement("div");
      modal.className = "neon-modal";
      modal.style.width = "min(480px, 95vw)";

      const hasGold = offer.options.some((o) => priceIn(o, "gold") > 0);
      const hasCash = offer.options.some((o) => priceIn(o, "cash") > 0);
      const chosen = offer.options[b.option];
      const cost = chosen ? priceIn(chosen, b.currency) : 0;

      modal.innerHTML = `
        <div class="neon-modal-head">
          <h3 class="neon-modal-title">Konfirmasi Pembelian</h3>
          <button type="button" class="neon-icon-btn" id="nb-close" style="min-height:36px;">✕</button>
        </div>
        <div class="neon-modal-body">
          <div style="display:flex;align-items:center;gap:14px;">
            <div class="neon-item-iconbox" id="nb-icon" style="width:140px;height:68px;flex-shrink:0;"></div>
            <div>
              <div style="font-size:16px;font-weight:900;color:#fff;">${esc(itemName(offer.itemId).name)}</div>
              <div style="font-size:12px;color:var(--neon-muted);margin-top:2px;">${esc(itemDesc(offer.itemId) || "Item resmi PB Neon")}</div>
            </div>
          </div>

          <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;padding:8px 12px;border-radius:8px;background:#0A1219;border:1px solid var(--neon-border);font-size:12px;">
            <span style="color:var(--neon-muted);font-weight:700;">Saldo Anda:</span>
            <span class="neon-num" style="display:inline-flex;gap:12px;font-weight:800;">
              <span class="neon-gold">🪙 ${fmtInt(chr.gold)}</span>
              <span class="neon-cash">💎 ${fmtInt(chr.cash)}</span>
            </span>
          </div>

          <div class="neon-pills">
            ${hasGold ? `<button type="button" class="neon-pill ${b.currency === "gold" ? "active" : ""}" id="nb-cur-gold">Bayar pakai Gold</button>` : ""}
            ${hasCash ? `<button type="button" class="neon-pill ${b.currency === "cash" ? "active" : ""}" id="nb-cur-cash">Bayar pakai Cash</button>` : ""}
          </div>

          <div style="display:flex;flex-direction:column;gap:8px;" id="nb-opts"></div>
        </div>
        <div class="neon-modal-foot">
          <button type="button" class="neon-btn" id="nb-cancel">Batal</button>
          <button type="button" class="neon-btn neon-btn-primary" id="nb-buy" ${cost <= 0 || b.busy ? "disabled" : ""}>
            ${b.busy ? "Membeli..." : `Beli (${cost > 0 ? priceText(cost, b.currency) : "-"})`}
          </button>
        </div>`;

      paintItemBox(modal.querySelector<HTMLElement>("#nb-icon")!, offer.itemId, 130, 58);
      modal.querySelector<HTMLButtonElement>("#nb-cur-gold")?.addEventListener("click", () => ctl.click("buy", "i3UITab"));
      modal.querySelector<HTMLButtonElement>("#nb-cur-cash")?.addEventListener("click", () => ctl.click("buy", "i3UITab0"));

      const optsEl = modal.querySelector<HTMLElement>("#nb-opts")!;
      offer.options.slice(0, MAX_OPTIONS).forEach((opt, i) => {
        const p = priceIn(opt, b.currency);
        if (p <= 0) return;
        const row = document.createElement("button");
        row.type = "button";
        row.className = `neon-buy-opt ${b.option === i ? "selected" : ""}`;
        const priceClr = b.currency === "gold" ? "var(--neon-gold)" : "#38F2FF";
        row.innerHTML = `
          <span class="neon-buy-opt-left">
            <span class="neon-buy-radio"></span>
            <strong>${esc(optionText(opt, offer))}</strong>
          </span>
          <span class="neon-num neon-buy-price" style="color:${priceClr};">${esc(priceText(p, b.currency))}</span>`;
        row.onclick = () => ctl.click("hit", `buy:${i}`);
        optsEl.appendChild(row);
      });

      const cancel = () => ctl.click("buy", "SBN_Cancel");
      modal.querySelector<HTMLButtonElement>("#nb-close")!.onclick = cancel;
      modal.querySelector<HTMLButtonElement>("#nb-cancel")!.onclick = cancel;
      modal.querySelector<HTMLButtonElement>("#nb-buy")!.onclick = () => ctl.click("buy", "SBN_Buy");

      back.appendChild(modal);
      container.appendChild(back);
    }
  }

  grid.append(left, panel);
  container.appendChild(grid);
}
