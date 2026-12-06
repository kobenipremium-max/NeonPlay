import {
  DEFAULT_SETTINGS,
  LOBBY_UI_AT_LOAD,
  MOUSE_SENS_MAX,
  MOUSE_SENS_MIN,
  MOUSE_SENS_STEP,
  RENDER_SCALES,
  getGraphicsPreset,
  getSettings,
  saveSettings,
  setGraphicsPreset,
  switchLobbyUi,
  type GameSettings,
  type GraphicsPreset,
  type RenderScale,
} from "../../../gameplay/settings.ts";
import { clearAllCachesAndReload, getCacheUsageSummary } from "../../../cache/clearCache.ts";

export interface SettingsModalState {
  open: boolean;
  tab: "control" | "video" | "audio" | "hud";
}

export function renderSettingsModal(
  container: HTMLElement,
  st: SettingsModalState,
  onRedraw: () => void,
  onOpenMobileHud: () => void,
): void {
  if (!st.open) return;

  const s: GameSettings = { ...getSettings() };
  const back = document.createElement("div");
  back.className = "neon-backdrop";
  back.onclick = (e) => { if (e.target === back) { st.open = false; onRedraw(); } };

  const modal = document.createElement("div");
  modal.className = "neon-modal";
  modal.style.width = "min(680px, 96vw)";

  modal.innerHTML = `
    <div class="neon-modal-head">
      <h2 class="neon-modal-title">Pengaturan</h2>
      <button type="button" class="neon-icon-btn" id="nst-close" style="min-height:38px;">✕</button>
    </div>
    <div style="padding:12px 18px 0;border-bottom:1px solid var(--neon-border);background:#091016;">
      <div class="neon-pills" style="padding-bottom:12px;">
        <button type="button" class="neon-pill ${st.tab === "control" ? "active" : ""}" data-tab="control">Kontrol</button>
        <button type="button" class="neon-pill ${st.tab === "video" ? "active" : ""}" data-tab="video">Video &amp; Grafik</button>
        <button type="button" class="neon-pill ${st.tab === "audio" ? "active" : ""}" data-tab="audio">Audio</button>
        <button type="button" class="neon-pill ${st.tab === "hud" ? "active" : ""}" data-tab="hud">HUD &amp; Tampilan</button>
      </div>
    </div>
    <div class="neon-modal-body" id="nst-body"></div>
    <div class="neon-modal-foot">
      <button type="button" class="neon-btn" id="nst-reset">Reset Default</button>
      <button type="button" class="neon-btn neon-btn-primary" id="nst-save">Simpan</button>
    </div>`;

  modal.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((b) => {
    b.onclick = () => {
      st.tab = (b.dataset.tab as SettingsModalState["tab"]) || "control";
      onRedraw();
    };
  });

  const body = modal.querySelector<HTMLElement>("#nst-body")!;
  const draft: GameSettings = { ...s };

  const commitLive = () => saveSettings(draft);

  if (st.tab === "control") {
    body.innerHTML = `
      <div class="neon-field">
        <div style="display:flex;justify-content:space-between;"><label class="neon-label">Sensitivitas Mouse</label><strong class="neon-num" id="nst-sens-val">${draft.sensitivity.toFixed(2)}</strong></div>
        <input type="range" class="neon-range" id="nst-sens" min="${MOUSE_SENS_MIN}" max="${MOUSE_SENS_MAX}" step="${MOUSE_SENS_STEP}" value="${draft.sensitivity}" />
      </div>
      <div class="neon-field">
        <div style="display:flex;justify-content:space-between;"><label class="neon-label">Sensitivitas Scope / Aim</label><strong class="neon-num" id="nst-aim-val">${draft.aimSensitivity}</strong></div>
        <input type="range" class="neon-range" id="nst-aim" min="0" max="100" step="1" value="${draft.aimSensitivity}" />
      </div>
      <div class="neon-field">
        <div style="display:flex;justify-content:space-between;"><label class="neon-label">Field of View (FOV)</label><strong class="neon-num" id="nst-fov-val">${draft.fov}°</strong></div>
        <input type="range" class="neon-range" id="nst-fov" min="35" max="85" step="1" value="${draft.fov}" />
      </div>
      <label style="display:flex;align-items:center;gap:10px;cursor:pointer;">
        <input type="checkbox" id="nst-inv" ${draft.invertMouse ? "checked" : ""} style="width:18px;height:18px;accent-color:var(--neon-cyan);" />
        <span>Balik Sumbu Y (Invert Mouse)</span>
      </label>`;

    const sensEl = body.querySelector<HTMLInputElement>("#nst-sens")!;
    const aimEl = body.querySelector<HTMLInputElement>("#nst-aim")!;
    const fovEl = body.querySelector<HTMLInputElement>("#nst-fov")!;
    sensEl.oninput = () => { draft.sensitivity = Number(sensEl.value); body.querySelector("#nst-sens-val")!.textContent = draft.sensitivity.toFixed(2); commitLive(); };
    aimEl.oninput = () => { draft.aimSensitivity = Number(aimEl.value); body.querySelector("#nst-aim-val")!.textContent = String(draft.aimSensitivity); commitLive(); };
    fovEl.oninput = () => { draft.fov = Number(fovEl.value); body.querySelector("#nst-fov-val")!.textContent = `${draft.fov}°`; commitLive(); };
    body.querySelector<HTMLInputElement>("#nst-inv")!.onchange = (e) => { draft.invertMouse = (e.target as HTMLInputElement).checked; commitLive(); };
  } else if (st.tab === "video") {
    const preset = getGraphicsPreset();
    const presetDesc: Record<GraphicsPreset, string> = {
      lite: "FPS maksimal: skala 70%, tekstur ringan 256px, shader detail mati — cocok untuk semua HP.",
      standard: "Seimbang: skala 100%, tekstur penuh, normal & specular aktif untuk visual tajam tetap lancar.",
      hd: "Grafik maksimal: resolusi Native DPR, MSAA, 16x Anisotropik, refleksi, rim light & IBL aktif.",
    };
    body.innerHTML = `
      <div style="display:flex;flex-direction:column;padding:12px;border-radius:8px;background:var(--neon-card);border:1px solid var(--neon-border);gap:10px;">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;">
          <div>
            <strong style="color:#fff;">Preset Grafik</strong>
            <div style="font-size:12px;color:var(--neon-muted);">${presetDesc[preset]}</div>
          </div>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <button type="button" class="neon-btn ${preset === "lite" ? "neon-btn-cyan" : "neon-btn-outline-cyan"} neon-btn-sm" data-gfx-preset="lite" style="min-height:44px;">⚡ Lite</button>
            <button type="button" class="neon-btn ${preset === "standard" ? "neon-btn-cyan" : "neon-btn-outline-cyan"} neon-btn-sm" data-gfx-preset="standard" style="min-height:44px;">◆ Standar</button>
            <button type="button" class="neon-btn ${preset === "hd" ? "neon-btn-cyan" : "neon-btn-outline-cyan"} neon-btn-sm" data-gfx-preset="hd" style="min-height:44px;">✦ HD</button>
          </div>
        </div>
        <div style="font-size:11.5px;color:#94A3B8;">Perubahan Antialias &amp; Tekstur berlaku penuh mulai match berikutnya.</div>
      </div>
      <div class="neon-field">
        <label class="neon-label">Render Scale</label>
        <select class="neon-select" id="nst-scale"></select>
      </div>
      <div class="neon-field">
        <div style="display:flex;justify-content:space-between;"><label class="neon-label">Kecerahan (Brightness)</label><strong class="neon-num" id="nst-br-val">${draft.brightness}%</strong></div>
        <input type="range" class="neon-range" id="nst-br" min="0" max="100" step="1" value="${draft.brightness}" />
      </div>
      <div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(160px,1fr));gap:10px;">
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-lowtex" ${draft.lowTextures ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Tekstur Ringan</label>
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-dyn" ${draft.dynamicRes ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Resolusi Dinamis</label>
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-aa" ${draft.antialias ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Antialias (MSAA)</label>
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-norm" ${draft.normalMap ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Normal Map</label>
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-spec" ${draft.specularMap ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Specular</label>
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-refl" ${draft.reflection ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Refleksi &amp; Kilau</label>
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-rim" ${draft.rimLight ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Rim Light</label>
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-ibl" ${draft.ibl ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Image Based Light</label>
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-aniso" ${draft.anisotropic ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Anisotropik 16x</label>
      </div>`;

    const scSel = body.querySelector<HTMLSelectElement>("#nst-scale")!;
    const labels: Record<RenderScale, string> = { "70": "70% (Ringan)", "100": "100% (Standar)", native: "Native DPR", "150": "150% (Tajam)", "200": "200% (Ultra)" };
    for (const sc of RENDER_SCALES) scSel.add(new Option(labels[sc], sc, false, draft.renderScale === sc));
    scSel.onchange = () => { draft.renderScale = scSel.value as RenderScale; commitLive(); };

    const brEl = body.querySelector<HTMLInputElement>("#nst-br")!;
    brEl.oninput = () => { draft.brightness = Number(brEl.value); body.querySelector("#nst-br-val")!.textContent = `${draft.brightness}%`; commitLive(); };
    body.querySelectorAll<HTMLButtonElement>("[data-gfx-preset]").forEach((btn) => {
      btn.onclick = () => {
        const next = btn.dataset.gfxPreset as GraphicsPreset;
        if (next === "lite" || next === "standard" || next === "hd") {
          setGraphicsPreset(next);
          onRedraw();
        }
      };
    });
    const bindChk = (id: string, key: "lowTextures" | "dynamicRes" | "antialias" | "normalMap" | "specularMap" | "reflection" | "rimLight" | "ibl" | "anisotropic") => {
      body.querySelector<HTMLInputElement>(id)!.onchange = (e) => {
        draft[key] = (e.target as HTMLInputElement).checked;
        commitLive();
      };
    };
    bindChk("#nst-lowtex", "lowTextures");
    bindChk("#nst-dyn", "dynamicRes");
    bindChk("#nst-aa", "antialias");
    bindChk("#nst-norm", "normalMap");
    bindChk("#nst-spec", "specularMap");
    bindChk("#nst-refl", "reflection");
    bindChk("#nst-rim", "rimLight");
    bindChk("#nst-ibl", "ibl");
    bindChk("#nst-aniso", "anisotropic");
  } else if (st.tab === "audio") {
    body.innerHTML = `
      <div class="neon-field">
        <div style="display:flex;justify-content:space-between;">
          <label style="display:inline-flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-bgm-on" ${draft.bgmOn ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Musik Lobi (BGM)</label>
          <strong class="neon-num" id="nst-bgm-val">${draft.bgmVolume}%</strong>
        </div>
        <input type="range" class="neon-range" id="nst-bgm" min="0" max="100" value="${draft.bgmVolume}" />
      </div>
      <div class="neon-field">
        <div style="display:flex;justify-content:space-between;">
          <label style="display:inline-flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-sfx-on" ${draft.sfxOn ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Efek Suara (SFX)</label>
          <strong class="neon-num" id="nst-sfx-val">${draft.sfxVolume}%</strong>
        </div>
        <input type="range" class="neon-range" id="nst-sfx" min="0" max="100" value="${draft.sfxVolume}" />
      </div>
      <div class="neon-field">
        <div style="display:flex;justify-content:space-between;">
          <label style="display:inline-flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-ui-on" ${draft.uiOn ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Suara Antarmuka (UI)</label>
          <strong class="neon-num" id="nst-ui-val">${draft.uiVolume}%</strong>
        </div>
        <input type="range" class="neon-range" id="nst-ui" min="0" max="100" value="${draft.uiVolume}" />
      </div>
      <label style="display:flex;align-items:center;gap:8px;cursor:pointer;">
        <input type="checkbox" id="nst-radio" ${draft.radioMessage ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Pesan Radio dalam Match
      </label>`;

    const wireAudio = (id: string, valId: string, key: "bgmVolume" | "sfxVolume" | "uiVolume", onId: string, onKey: "bgmOn" | "sfxOn" | "uiOn") => {
      const r = body.querySelector<HTMLInputElement>(id)!;
      r.oninput = () => { draft[key] = Number(r.value); body.querySelector(valId)!.textContent = `${draft[key]}%`; commitLive(); };
      body.querySelector<HTMLInputElement>(onId)!.onchange = (e) => { draft[onKey] = (e.target as HTMLInputElement).checked; commitLive(); };
    };
    wireAudio("#nst-bgm", "#nst-bgm-val", "bgmVolume", "#nst-bgm-on", "bgmOn");
    wireAudio("#nst-sfx", "#nst-sfx-val", "sfxVolume", "#nst-sfx-on", "sfxOn");
    wireAudio("#nst-ui", "#nst-ui-val", "uiVolume", "#nst-ui-on", "uiOn");
    body.querySelector<HTMLInputElement>("#nst-radio")!.onchange = (e) => { draft.radioMessage = (e.target as HTMLInputElement).checked; commitLive(); };
  } else {
    const needsReload = draft.lobbyUi !== LOBBY_UI_AT_LOAD;
    body.innerHTML = `
      <div style="display:flex;align-items:center;justify-content:space-between;padding:12px;border-radius:8px;background:var(--neon-card);border:1px solid var(--neon-border);gap:12px;flex-wrap:wrap;">
        <div>
          <strong style="color:#fff;">Editor HUD Mobile &amp; Gyroscope</strong>
          <div style="font-size:12px;color:var(--neon-muted);">Geser, ubah ukuran, dan atur opasitas tombol sentuh saat main di HP.</div>
        </div>
        <button type="button" class="neon-btn neon-btn-cyan neon-btn-sm" id="nst-open-hud">Atur HUD Mobile</button>
      </div>
      <div style="display:flex;align-items:center;justify-content:space-between;padding:12px;border-radius:8px;background:var(--neon-card);border:1px solid var(--neon-border);gap:12px;flex-wrap:wrap;">
        <div style="min-width:0;flex:1 1 240px;">
          <strong style="color:#fff;">Penyimpanan &amp; Cache</strong>
          <div style="font-size:13px;color:var(--neon-muted);margin-top:2px;">Hapus semua cache aset, Service Worker, dan file lama lalu muat ulang halaman. Akun &amp; layout HUD tetap aman.</div>
          <div id="nst-cache-info" style="font-size:13px;color:var(--neon-cyan);margin-top:4px;font-weight:600;">Memeriksa penyimpanan…</div>
        </div>
        <button type="button" class="neon-btn neon-btn-danger" id="nst-clear-cache" style="min-height:44px;white-space:nowrap;">Bersihkan Cache Total</button>
      </div>
      <div class="neon-field">
        <label class="neon-label">Tema Antarmuka Lobby</label>
        <div class="neon-pills">
          <button type="button" class="neon-pill ${draft.lobbyUi === "neon" ? "active" : ""}" id="nst-ui-neon">PB Neon (Modern)</button>
          <button type="button" class="neon-pill ${draft.lobbyUi === "cross" ? "active" : ""}" id="nst-ui-cross">Classic (Cross)</button>
        </div>
        ${needsReload ? `<div style="font-size:12px;color:var(--neon-amber);margin-top:4px;">Perubahan tema lobby aktif setelah muat ulang halaman. <button type="button" class="neon-btn neon-btn-sm" id="nst-reload" style="margin-left:8px;min-height:28px;">Muat Ulang</button></div>` : ""}
      </div>
      <div style="display:flex;gap:16px;flex-wrap:wrap;">
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-blood" ${draft.showBlood ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Tampilkan Efek Darah</label>
        <label style="display:flex;align-items:center;gap:8px;cursor:pointer;"><input type="checkbox" id="nst-txt" ${draft.textEffect ? "checked" : ""} style="accent-color:var(--neon-cyan);" /> Banner Kill Streak</label>
      </div>`;

    body.querySelector<HTMLButtonElement>("#nst-open-hud")!.onclick = () => {
      st.open = false;
      onRedraw();
      onOpenMobileHud();
    };
    const cacheInfoEl = body.querySelector<HTMLElement>("#nst-cache-info")!;
    void getCacheUsageSummary().then((summary) => {
      if (!cacheInfoEl.isConnected) return;
      const filesSuffix = summary.nativeFiles !== undefined ? ` (${summary.nativeFiles} file lokal APK)` : "";
      cacheInfoEl.textContent = `Cache terpakai: ${summary.label}${filesSuffix}`;
    });
    const clearBtn = body.querySelector<HTMLButtonElement>("#nst-clear-cache")!;
    let confirmArmed = false;
    let resetConfirmTimer: number | undefined;
    clearBtn.onclick = () => {
      if (!confirmArmed) {
        confirmArmed = true;
        clearBtn.textContent = "Konfirmasi Hapus & Muat Ulang";
        resetConfirmTimer = window.setTimeout(() => {
          confirmArmed = false;
          if (clearBtn.isConnected) clearBtn.textContent = "Bersihkan Cache Total";
        }, 5000);
        return;
      }
      if (resetConfirmTimer) clearTimeout(resetConfirmTimer);
      clearBtn.disabled = true;
      clearBtn.textContent = "Membersihkan cache…";
      void clearAllCachesAndReload();
    };
    body.querySelector<HTMLButtonElement>("#nst-ui-neon")!.onclick = () => { draft.lobbyUi = "neon"; commitLive(); onRedraw(); };
    body.querySelector<HTMLButtonElement>("#nst-ui-cross")!.onclick = () => { draft.lobbyUi = "cross"; commitLive(); onRedraw(); };
    body.querySelector<HTMLButtonElement>("#nst-reload")?.addEventListener("click", () => switchLobbyUi(draft.lobbyUi));
    body.querySelector<HTMLInputElement>("#nst-blood")!.onchange = (e) => { draft.showBlood = (e.target as HTMLInputElement).checked; commitLive(); };
    body.querySelector<HTMLInputElement>("#nst-txt")!.onchange = (e) => { draft.textEffect = (e.target as HTMLInputElement).checked; commitLive(); };
  }

  modal.querySelector<HTMLButtonElement>("#nst-close")!.onclick = () => { st.open = false; onRedraw(); };
  modal.querySelector<HTMLButtonElement>("#nst-reset")!.onclick = () => { saveSettings({ ...DEFAULT_SETTINGS }); onRedraw(); };
  modal.querySelector<HTMLButtonElement>("#nst-save")!.onclick = () => { commitLive(); st.open = false; onRedraw(); };

  back.appendChild(modal);
  container.appendChild(back);
}
