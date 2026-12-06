import type { Lobby2017 } from "../../core/controller.ts";
import { canEnterChannel, channelMeta, isMobileClient, publicChannelsForCount } from "../../core/deviceChannels.ts";
import { esc, renderPlayerStatusCardHtml } from "../helpers.ts";

export function renderChannelsView(container: HTMLElement, ctl: Lobby2017): void {
  const wrap = document.createElement("div");
  wrap.className = "neon-lobby-grid";

  // Left: 3D character welcome card
  const left = document.createElement("div");
  left.className = "neon-showroom-col";
  const chr = ctl.chrome();
  const isMobile = isMobileClient();
  left.innerHTML = `
    ${renderPlayerStatusCardHtml(chr, { subNote: `Perangkat: ${isMobile ? "📱 Mobile / HP" : "🖥 PC / Desktop"} · Pilih Channel` })}
    <div></div>`;

  // Right: Server / Channel selection panel
  const right = document.createElement("div");
  right.className = "neon-panel neon-scroll-panel";

  if (!ctl.channels) {
    right.innerHTML = `
      <div class="neon-section-head">
        <h2 class="neon-section-title">Pilih Server</h2>
        <button type="button" class="neon-btn neon-btn-sm" id="neon-srv-refresh">↻ Muat Ulang</button>
      </div>
      <div class="neon-card-grid" id="neon-srv-grid"></div>`;
    const grid = right.querySelector<HTMLElement>("#neon-srv-grid")!;
    right.querySelector<HTMLButtonElement>("#neon-srv-refresh")!.onclick = () => { void ctl.start(); };

    if (!ctl.servers.length) {
      grid.innerHTML = `<div style="color:var(--neon-muted);padding:12px;">Memuat daftar server...</div>`;
    } else {
      for (const sv of ctl.servers) {
        const card = document.createElement("div");
        card.className = "neon-item-card";
        const name = (sv.name ?? "").trim() || `Server ${sv.index}`;
        const pct = sv.maxPlayers > 0 ? Math.min(100, Math.round((sv.players / sv.maxPlayers) * 100)) : 0;
        card.innerHTML = `
          <div style="display:flex;justify-content:space-between;align-items:center;">
            <strong style="font-size:16px;color:#fff;">${esc(name)}</strong>
            <span class="neon-badge-ready">${sv.category ? esc(sv.category) : "Publik"}</span>
          </div>
          <div style="font-size:13px;color:var(--neon-muted);" class="neon-num">${sv.players} / ${sv.maxPlayers || 100} Pemain</div>
          <div style="height:6px;border-radius:4px;background:rgba(255,255,255,0.08);overflow:hidden;">
            <div style="height:100%;width:${pct}%;background:var(--neon-cyan);"></div>
          </div>`;
        card.onclick = () => { void ctl.pickServer(sv); };
        grid.appendChild(card);
      }
    }
  } else {
    const srvName = (ctl.server?.name ?? "").trim() || `Server ${ctl.server?.index ?? 1}`;
    const players = ctl.channels.channelPlayers;
    const maxPer = ctl.channels.maxPerChannel || 100;

    right.innerHTML = `
      <div class="neon-section-head">
        <div>
          <h2 class="neon-section-title">${esc(srvName)}</h2>
          <div style="font-size:13px;color:var(--neon-muted);">Pilih channel untuk masuk ke daftar room</div>
        </div>
        <div style="display:flex;gap:8px;">
          ${ctl.servers.length > 1 ? `<button type="button" class="neon-btn neon-btn-sm" id="neon-ch-back">‹ Daftar Server</button>` : ""}
          <button type="button" class="neon-btn neon-btn-sm" id="neon-ch-refresh">↻ Refresh</button>
        </div>
      </div>
      <div class="neon-card-grid" id="neon-ch-grid"></div>`;

    const backBtn = right.querySelector<HTMLButtonElement>("#neon-ch-back");
    if (backBtn) backBtn.onclick = () => { ctl.channels = null; ctl.draw(); };
    right.querySelector<HTMLButtonElement>("#neon-ch-refresh")!.onclick = () => {
      if (ctl.server) void ctl.pickServer(ctl.server);
    };

    const grid = right.querySelector<HTMLElement>("#neon-ch-grid")!;
    const pubList = publicChannelsForCount(players.length || 10).sort((a, b) => {
      const ca = canEnterChannel(a.index, ctl.server?.channelTypes[a.index] ?? 0, isMobile).allowed ? 0 : 1;
      const cb = canEnterChannel(b.index, ctl.server?.channelTypes[b.index] ?? 0, isMobile).allowed ? 0 : 1;
      return ca - cb || a.slot - b.slot;
    });
    for (const pub of pubList) {
      const i = pub.index;
      const p = players[i] ?? 0;
      const pct = Math.min(100, Math.round((p / maxPer) * 100));
      const chType = ctl.server?.channelTypes[i] ?? 0;
      const meta = channelMeta(i, chType);
      const gate = canEnterChannel(i, chType, isMobile);
      const card = document.createElement("div");
      card.className = `neon-item-card ${ctl.chSelected === i ? "selected" : ""}`;
      if (!gate.allowed) card.style.opacity = "0.52";
      const badgeCls = meta.kind === "mobile"
        ? "neon-badge-host"
        : meta.kind === "clan"
          ? "neon-badge-host"
          : "neon-badge-ready";
      card.innerHTML = `
        <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
          <div style="min-width:0;">
            <strong style="font-size:15px;color:#fff;display:block;">${esc(pub.fullTitle)}</strong>
            <span style="font-size:11px;color:var(--neon-muted);" class="neon-num">Channel 0${pub.slot}</span>
          </div>
          <span class="${badgeCls}">${esc(meta.badgeLabel)}</span>
        </div>
        <div style="font-size:12px;color:var(--neon-muted);">${esc(meta.hint)}</div>
        <div style="font-size:13px;color:var(--neon-muted);" class="neon-num">${p} / ${maxPer} Pemain</div>
        <div style="height:6px;border-radius:4px;background:rgba(255,255,255,0.08);overflow:hidden;">
          <div style="height:100%;width:${pct}%;background:${pct > 80 ? "var(--neon-orange)" : "var(--neon-cyan)"};"></div>
        </div>
        <button type="button" class="neon-btn ${gate.allowed ? "neon-btn-primary" : ""} neon-btn-sm" style="margin-top:4px;width:100%;" ${!gate.allowed ? "disabled" : ""}>
          ${gate.allowed ? "Masuk Channel" : `Khusus ${meta.shortTag}`}
        </button>`;
      card.onclick = () => {
        if (!gate.allowed) {
          ctl.say(gate.reason || "Channel khusus perangkat lain.", true);
          return;
        }
        ctl.chSelected = i;
        void ctl.enterChannel(i);
      };
      grid.appendChild(card);
    }
  }

  wrap.append(left, right);
  container.appendChild(wrap);
}
