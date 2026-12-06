import * as THREE from "three";
import RAPIER from "@dimforge/rapier3d-compat";
import { lockPointer } from "./lockPointer.ts";
import { Game, type GameDeps } from "./game/game";
import { setCharLodCamera } from "./game/charModel";
import { Input } from "./game/input";
import { createVirtualControls } from "./game/createVirtualControls";
import { ICON } from "./game/virtual-icons";
import { buildTestLevel } from "./testLevel";
import { buildRealLevel } from "./realLevel";
import { setCompressedTextureSupport } from "./render/compressedTex";
import { assetExists } from "./assetProbe";
import { PB_KEYS } from "./game/keymap";
import { AssetPaths, CurrentMap, MAP_LABELS, setCurrentMap, type MapId } from "./config";
import type { LevelBuildResult } from "./testLevel";
import { setBattleProgress } from "./game/battleLoading";
import { configurePbRenderer, pbLighting } from "./render/pbLighting";
import { createProceduralSkyDome } from "./render/skyDome";
import { acquireRenderer, memSnap, releaseMatch, rendererStats } from "./render/sharedRenderer";
import { levelCacheStats } from "./levelCache";
import { getGraphicsPreset, getSettings, isLiteMode, isMobileDevice, onSettings, pixelRatioFor, type GameSettings } from "./gameplay/settings";
import { preloadMatch, type MatchSet } from "./game/matchPreload";
import { warmScene } from "./render/warmup";
import { TEST_EQUIPPED } from "./game/testLoadout";
import { BOT_WEAPON, PRO_BOT_WEAPON_IDS } from "./game/weaponAdapter";

export interface StartGameOptions extends Pick<GameDeps, "net" | "localTeam" | "localName" | "localRank" | "match" | "onMatchEnd" | "respawnInventory" | "localChara" | "itemEffects" | "botCount" | "botSkill" | "botAllies" | "botRoster" | "missions" | "missionPanel" | "clanMatch" | "stageType" | "room"> {
  map?: MapId;
  onLeave?: (reason?: "away") => void;
}

export interface GameHandle {
  game: Game;
  stop(): void;
}

const renderRatio = (r: THREE.WebGLRenderer, s: GameSettings): number => {
  const gl = r.getContext();
  return pixelRatioFor(
    s,
    window.devicePixelRatio,
    Math.max(window.innerWidth, window.innerHeight),
    gl.getParameter(gl.MAX_RENDERBUFFER_SIZE) as number
  );
};

const MOBILE_RENDER = isMobileDevice();
const DYN_STEPS = MOBILE_RENDER ? [0.62, 0.70, 0.78, 0.86, 0.93, 1] : [0.85, 0.92, 1];
const SHARP_DYN_FLOOR = DYN_STEPS.indexOf(0.85);
const MOBILE_DYN_FLOOR = MOBILE_RENDER ? DYN_STEPS.indexOf(0.78) : SHARP_DYN_FLOOR;
const DYN_REFRESH = [30, 48, 60, 75, 90, 120, 144, 165, 240];

const PERF = typeof location !== "undefined" && new URLSearchParams(location.search).has("perf");
let perfN = 0, perfU = 0, perfS = 0, perfR = 0, perfAt = 0;

function perfTick(u: number, s: number, r: number): void {
  if (!PERF) return;

  perfN++;
  perfU += u;
  perfS += s;
  perfR += r;

  const now = performance.now();
  if (now - perfAt < 2000) return;

  const b = (globalThis as { __pbPerfBots?: Record<string, number> }).__pbPerfBots;
  const f = (x: number) => (x / perfN).toFixed(2);
  const parts = b
    ? Object.entries(b).map(([k, v]) => `${k} ${f(v)}`).join(" ")
    : "-";

  console.info(
    `[perf] ${perfN} frames: update ${f(perfU)} [${parts}] · step ${f(perfS)} · render ${f(perfR)} ms`
  );

  if (b) {
    for (const k of Object.keys(b)) b[k] = 0;
  }

  perfN = perfU = perfS = perfR = 0;
  perfAt = now;
}

interface Prepared {
  map: MapId;
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  world: RAPIER.World;
  level: LevelBuildResult;
  levelName: string;
  debugGroup: THREE.Group;
}

let pending: { map: MapId; p: Promise<Prepared> } | null = null;

export function prepareGame(map: MapId, set: MatchSet, bots = false): Promise<void> {
  discardPrepared();

  const p = prepare(
    map,
    bots ? { ...set, weapons: [...set.weapons, BOT_WEAPON.id, ...PRO_BOT_WEAPON_IDS] } : set
  );

  pending = { map, p };
  return p.then(() => undefined);
}

export function discardPrepared(): void {
  const p = pending;
  pending = null;

  void p?.p.then(
    (x) => {
      releaseMatch(x.renderer, [x.scene, x.camera], "discarded prepare");
      x.world.free();
    },
    () => {}
  );
}

function localMatchSet(opts: StartGameOptions): MatchSet {
  const e = opts.respawnInventory?.equipped ?? TEST_EQUIPPED;

  const team =
    opts.localTeam ??
    (new URLSearchParams(location.search).get("team")?.toLowerCase().startsWith("b") ? 1 : 0);

  const weapons = [
    e.primary,
    e.secondary,
    e.melee,
    e.grenade,
    e.special
  ].filter((id) => id > 0);

  return {
    weapons: [...weapons, BOT_WEAPON.id, ...PRO_BOT_WEAPON_IDS],
    charas: [{ itemId: opts.localChara, team }],
    local: { chara: opts.localChara, team, weapons },
    bomb: opts.match?.mode === "BOMB"
  };
}

async function prepare(map: MapId | undefined, set: MatchSet): Promise<Prepared> {
  if (map) setCurrentMap(map);

  await RAPIER.init();

  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x5b93cc);

  const camera = new THREE.PerspectiveCamera(
    75,
    window.innerWidth / window.innerHeight,
    0.05,
    500
  );

  const renderer = acquireRenderer();

  renderer.setPixelRatio(renderRatio(renderer, getSettings()));
  setCompressedTextureSupport(renderer);
  renderer.setSize(window.innerWidth, window.innerHeight);
  renderer.toneMapping = THREE.NoToneMapping;
  renderer.outputColorSpace = THREE.SRGBColorSpace;

  const gravity = { x: 0.0, y: -9.81, z: 0.0 };
  const world = new RAPIER.World(gravity);

  setBattleProgress(0.05);

  const [hasVisual, hasCollision] = await Promise.all([
    assetExists(AssetPaths.visualGlb),
    assetExists(AssetPaths.collisionGlb)
  ]);

  let level: LevelBuildResult;
  let levelName: string;

  if (hasCollision) {
    try {
      level = await buildRealLevel(world, RAPIER, hasVisual);
      levelName = `${MAP_LABELS[CurrentMap]} (${hasVisual ? "real assets" : "collision only"})`;
    } catch (err) {
      console.error("Failed to load real level, falling back to test level", err);
      level = buildTestLevel(world, RAPIER);
      levelName = "Test level (fallback, load error)";
    }
  } else {
    level = buildTestLevel(world, RAPIER);
    levelName = "Test level (placeholder)";
  }

  setBattleProgress(0.6);

  level.visualGroup.matrixAutoUpdate = false;
  level.visualGroup.updateMatrix();
  scene.add(level.visualGroup);

  configurePbRenderer(renderer, scene);

  const camFar = pbLighting()?.camFar;
  if (camFar) {
    camera.far = camFar;
    camera.updateProjectionMatrix();
  }

  const skyFog = pbLighting()?.fog?.find((f) => f.index === 0 && f.enable);
  const skyDome = createProceduralSkyDome(skyFog?.color);
  scene.add(skyDome);

  const debugGroup = new THREE.Group();
  debugGroup.visible = false;

  for (const mesh of level.colliderMeshes) {
    debugGroup.add(mesh);
  }

  scene.add(debugGroup);

  const withTimeout = <T>(p: Promise<T>, ms: number, fallback: T): Promise<T> =>
    Promise.race([p, new Promise<T>((resolve) => setTimeout(() => resolve(fallback), ms))]);

  const warm = await withTimeout(
    preloadMatch(set).catch((e) => {
      console.warn("[preload]", e);
      return null;
    }),
    10000,
    null,
  );

  setBattleProgress(0.85);

  await withTimeout(
    warmScene(renderer, scene, camera, warm?.objects).catch((e) => {
      console.warn("[warmup]", e);
    }),
    4000,
    undefined,
  );

  warm?.dispose();

  setBattleProgress(0.9);

  return {
    map: CurrentMap,
    renderer,
    scene,
    camera,
    world,
    level,
    levelName,
    debugGroup
  };
}

export async function startGame(opts: StartGameOptions = {}): Promise<GameHandle> {
  let prepP: Promise<Prepared>;

  if (opts.net && pending && pending.map === (opts.map ?? CurrentMap)) {
    prepP = pending.p;
    pending = null;
  } else {
    discardPrepared();
    prepP = prepare(opts.map, localMatchSet(opts));
  }

  const {
    map,
    renderer,
    scene,
    camera,
    world,
    level,
    levelName,
    debugGroup
  } = await prepP;

  const ac = new AbortController();
  const signal = ac.signal;

  const app = document.getElementById("app")!;
  const blocker = document.getElementById("blocker")!;

  app.appendChild(renderer.domElement);

  camera.aspect = window.innerWidth / window.innerHeight;
  camera.updateProjectionMatrix();
  renderer.setSize(window.innerWidth, window.innerHeight);

  let dynMinLevel = MOBILE_RENDER ? (isLiteMode() ? 0 : MOBILE_DYN_FLOOR) : SHARP_DYN_FLOOR;
  const dynScaleKey = `pb.dynScaleV2.${getGraphicsPreset()}`;
  const matchStartedAt = performance.now();
  let dynLevel = DYN_STEPS.length - 1;
  if (MOBILE_RENDER && getSettings().dynamicRes) {
    try {
      const savedScale = Number(localStorage.getItem(dynScaleKey));
      if (Number.isFinite(savedScale) && savedScale > 0) {
        let bestIdx = DYN_STEPS.length - 1;
        let bestDiff = Infinity;
        for (let i = dynMinLevel; i < DYN_STEPS.length; i++) {
          const d = Math.abs(DYN_STEPS[i] - savedScale);
          if (d < bestDiff) { bestDiff = d; bestIdx = i; }
        }
        dynLevel = bestIdx;
      }
    } catch { /* ignore */ }
  }
  const persistDynScale = () => {
    if (!MOBILE_RENDER) return;
    try { localStorage.setItem(dynScaleKey, String(DYN_STEPS[dynLevel])); } catch { /* ignore */ }
  };

  const applyRes = (s: GameSettings) => {
    dynMinLevel = MOBILE_RENDER ? (isLiteMode() ? 0 : MOBILE_DYN_FLOOR) : SHARP_DYN_FLOOR;
    dynLevel = s.dynamicRes ? Math.max(dynLevel, dynMinLevel) : DYN_STEPS.length - 1;

    const ratio = renderRatio(renderer, s) * DYN_STEPS[dynLevel];
    if (Math.abs(renderer.getPixelRatio() - ratio) >= 0.03) renderer.setPixelRatio(ratio);
  };

  let dynN = 0;
  let dynSum = 0;
  let dynCpuSum = 0;
  let dynGpuSum = 0;
  let dynGpuCount = 0;
  let dynGood = 0;
  let dynSlow = 0;
  let dynHold = MOBILE_RENDER ? 16 : 6;
  let dynLastUp = 0;
  let dynFloorMs = Infinity;
  let thermalCap60 = false;
  let thermalSlowStreak = 0;
  let thermalCoolStreak = 0;

  interface GpuTimerExt {
    TIME_ELAPSED_EXT: number;
    GPU_DISJOINT_EXT: number;
    beginQueryEXT(target: number, query: WebGLQuery): void;
    endQueryEXT(target: number): void;
    getQueryObjectEXT(query: WebGLQuery, pname: number): unknown;
  }
  const glCtx = renderer.getContext() as WebGL2RenderingContext;
  const gpuExt = MOBILE_RENDER ? (glCtx.getExtension("EXT_disjoint_timer_query_webgl2") as GpuTimerExt | null) : null;
  let gpuQuery: WebGLQuery | null = null;
  let gpuFrameCounter = 0;
  let lastGpuMs = 0;

  const pollGpuTimer = () => {
    if (!gpuExt || !gpuQuery) return;
    const avail = glCtx.getQueryParameter(gpuQuery, glCtx.QUERY_RESULT_AVAILABLE);
    if (!avail) return;
    const disjoint = Boolean(glCtx.getParameter(gpuExt.GPU_DISJOINT_EXT));
    if (!disjoint) {
      const ns = Number(glCtx.getQueryParameter(gpuQuery, glCtx.QUERY_RESULT) ?? 0);
      if (ns > 0 && ns < 250_000_000) {
        const ms = ns / 1_000_000;
        lastGpuMs = lastGpuMs > 0 ? lastGpuMs * 0.65 + ms * 0.35 : ms;
        dynGpuSum += ms;
        dynGpuCount++;
      }
    }
    glCtx.deleteQuery(gpuQuery);
    gpuQuery = null;
  };

  const dynTick = (raw: number, cpu: number): void => {
    const s = getSettings();

    if (!s.dynamicRes || document.hidden || raw > 0.25 || performance.now() - matchStartedAt < 3500) {
      dynN = dynSum = dynCpuSum = dynGpuSum = dynGpuCount = 0;
      return;
    }

    dynN++;
    dynSum += raw * 1000;
    dynCpuSum += cpu;

    if (dynSum < (MOBILE_RENDER ? 1200 : 900)) return;

    const avg = dynSum / dynN;
    const cpuAvg = dynCpuSum / dynN;
    const gpuAvg = dynGpuCount > 0 ? dynGpuSum / dynGpuCount : lastGpuMs;

    dynN = dynSum = dynCpuSum = dynGpuSum = dynGpuCount = 0;
    dynFloorMs = Math.min(dynFloorMs, avg);

    const detectedHz = DYN_REFRESH.find((hz) => 1000 / hz <= dynFloorMs * 1.05) ?? 240;
    // A slow first match cannot distinguish 30 FPS from a 30 Hz display.
    const target = MOBILE_RENDER ? 1000 / 60 : 1000 / detectedHz;

    const dropThresh = MOBILE_RENDER ? 1.18 : 1.15;
    const upThresh = MOBILE_RENDER ? 0.92 : 1.05;
    const gpuHeavy = gpuAvg > target * 0.95;
    const loadMs = Math.max(avg, gpuAvg);

    if (loadMs > target * dropThresh) {
      dynGood = 0;
      const needSlow = MOBILE_RENDER && loadMs > target * 1.45 ? 1 : 2;
      if (++dynSlow >= needSlow) {
        if (dynLevel > dynMinLevel && (gpuHeavy || cpuAvg < avg * (MOBILE_RENDER ? 0.85 : 0.7))) {
          if (performance.now() - dynLastUp < 25000) {
            dynHold = Math.min(dynHold * 2, 60);
          }
          dynSlow = 0;
          dynLevel--;
          persistDynScale();
          applyRes(s);
        }
      }
      if (MOBILE_RENDER && !thermalCap60 && detectedHz > 75 && dynLevel <= dynMinLevel + 1 && avg > 17.8) {
        if (++thermalSlowStreak >= 5) {
          thermalCap60 = true;
          thermalCoolStreak = 0;
        }
      }
    } else if (
      loadMs < target * upThresh &&
      dynLevel < DYN_STEPS.length - 1 &&
      ++dynGood >= dynHold
    ) {
      dynSlow = 0;
      dynGood = 0;
      thermalSlowStreak = 0;
      dynLevel++;
      dynLastUp = performance.now();
      persistDynScale();
      applyRes(s);
    } else if (loadMs <= target * dropThresh) {
      dynSlow = 0;
      thermalSlowStreak = 0;
    }

    if (thermalCap60 && avg < 11.5 && gpuAvg < 10.5) {
      if (++thermalCoolStreak >= 10) {
        thermalCap60 = false;
        thermalCoolStreak = 0;
      }
    } else {
      thermalCoolStreak = 0;
    }
  };

  const unsubRes = onSettings(applyRes);

  renderer.domElement.style.filter = "";
  const unsubBrightness = () => {};

  window.addEventListener(
    "resize",
    () => {
      camera.aspect = window.innerWidth / window.innerHeight;
      camera.updateProjectionMatrix();
      applyRes(getSettings());
      renderer.setSize(window.innerWidth, window.innerHeight);
    },
    { signal }
  );

  const row = (k: string, t: string) =>
    `<div class="ov-row"><span class="ov-key">${k}</span><span>${t}</span></div>`;

  const kn = (k: string, fallback = "?") =>
    ((PB_KEYS as unknown as Record<string, string[] | undefined>)[k]?.[0] ?? fallback)
      .replace(/^(Key|Digit)/, "")
      .replace(/(Left|Right)$/, "")
      .replace("Control", "Ctrl")
      .replace("Space", "Espaço");

  // Panel info desktop + mobile dari satu tabel: sama dengan kontrol virtual (game/virtual-keymapping.ts).
  // Desktop = nama tombol keyboard / mouse; layar sentuh = icon tombol yang sama persis dengan di layar.
  const touch = navigator.maxTouchPoints > 0 || window.matchMedia("(pointer: coarse)").matches;
  const ctl = (desktop: string, icon: string, text: string) => row(touch ? icon : desktop, text);

  // "Click to Play" panel: compact on every screen (desktop too), like the rest of the HUD.
  // (the .ov-* rules live in the page CSS, so these overrides win with !important)
  if (!document.getElementById("pb-ov-mobile")) {
    const st = document.createElement("style");
    st.id = "pb-ov-mobile";
    st.textContent = `
      #blocker .ov-panel { display: flex !important; flex-direction: column !important; align-items: center !important; text-align: center !important; box-sizing: border-box !important; width: min(96vw, 620px) !important; max-width: 96vw !important; max-height: calc(100dvh - 12px) !important; padding: 8px 12px !important; gap: 4px !important; overflow: auto !important; }
      #blocker .ov-logo { margin: 0 !important; }
      #blocker .ov-logo img { height: 26px !important; max-height: 26px !important; width: auto !important; }
      #blocker .ov-wordmark { display: inline-block; font: 900 22px/1 system-ui,sans-serif; letter-spacing: 0.08em; color: #fff; text-shadow: 0 0 14px rgba(34,211,238,0.65); }
      #blocker .ov-wordmark em { font-style: normal; color: #22d3ee; }
      #blocker .ov-meta { margin: 0 !important; gap: 4px !important; font-size: 10px !important; }
      #blocker .ov-play { display: block !important; align-self: center !important; margin: 4px auto !important; padding: 6px 18px !important; min-height: 0 !important; font-size: 12px !important; }
      #blocker .ov-controls { display: grid !important; grid-template-columns: repeat(4, minmax(0, 1fr)) !important; gap: 6px !important; width: 100% !important; margin: 2px 0 0 !important; }
      #blocker .ov-group { min-width: 0 !important; margin: 0 !important; padding: 4px 6px !important; }
      #blocker .ov-group h3 { margin: 0 0 2px !important; font-size: 9px !important; }
      #blocker .ov-group { text-align: left !important; }
      #blocker .ov-row { gap: 4px !important; padding: 0 !important; font-size: 9px !important; line-height: 1.25 !important; }
      #blocker .ov-key { min-width: 0 !important; padding: 1px 4px !important; font-size: 8px !important; }
      #blocker .ov-key svg { width: 11px !important; height: 11px !important; display: block !important; fill: none !important; stroke: currentColor !important; stroke-width: 2.2 !important; stroke-linecap: round !important; stroke-linejoin: round !important; }
      #blocker .ov-leave { margin-top: 4px !important; padding: 4px 12px !important; min-height: 0 !important; font-size: 10px !important; }
    `;
    document.head.appendChild(st);
  }

  blocker.innerHTML =
    `<div class="ov-panel"><div class="ov-logo"><span class="ov-wordmark">PB <em>NEON</em></span></div>` +
    `<div class="ov-meta"><span>${MAP_LABELS[map]}</span><span class="ov-sep">·</span><span>${opts.match?.mode === "BOMB" ? "Bomb Mission" : "Deathmatch"}</span></div>` +
    `<button class="ov-play" type="button">${touch ? "Tap to Play" : "Click to Play"}</button><div class="ov-controls">` +
    `<div class="ov-group"><h3>Movement</h3>` +
      `${row(touch ? "Analog" : "WASD", "Move")}` +
      `${touch ? row("Drag", "Look") : ""}` +
      `${ctl(kn("walk"), ICON.walk, "Walk (Silent)")}` +
      `${ctl(kn("crouch"), ICON.crouch, "Crouch")}` +
      `${ctl(kn("jump"), ICON.jump, "Jump")}</div>` +
    `<div class="ov-group"><h3>Combat</h3>` +
      `${ctl("L. Click", ICON.fire, "Fire")}` +
      `${ctl("R. Click", ICON.aim, "Aim")}` +
      `${ctl(kn("reload"), ICON.reload, "Reload")}` +
      `${ctl(kn("action"), ICON.action, "Action (Bomb)")}` +
      `${ctl(kn("drop"), ICON.drop, "Drop Weapon")}</div>` +
    `<div class="ov-group"><h3>Weapons</h3>` +
      `${ctl("1-5", ICON.rifle, "Select")}` +
      `${touch ? "" : row("Wheel", "Switch")}` +
      `${ctl(kn("lastWeapon"), ICON.swap, "Last Weapon")}` +
      `${ctl(kn("change", "KeyT"), ICON.weaponMenu, "Change Weapon")}` +
      `${ctl(kn("extension"), ICON.laser, "Extension (Laser)")}` +
      `${ctl(kn("extension2"), ICON.dual, "Dual")}</div>` +
    `<div class="ov-group"><h3>Interface</h3>` +
      `${ctl("Tab", ICON.score, "Scoreboard")}` +
      `${ctl("Esc", ICON.menu, "Menu")}` +
      `${ctl("Enter", ICON.chat, "Chat")}` +
      `${ctl("C / K", ICON.mic, touch ? "Mic (Tahan Bicara)" : "Push-to-Talk (Voice)")}</div></div>` +
    (opts.onLeave ? `<button id="pbleave" class="ov-leave" type="button">Leave Match</button>` : "") +
    `</div>`;

  blocker.classList.remove("hidden");

  // Input desktop + mobile.
  const input = new Input(document.body);

  // Mount virtual controls only on touch-capable devices.
  const virtualControls = createVirtualControls(input, {
    sensitivityX: 1.8,
    sensitivityY: 1.4,
    invertY: false,
    joystickSize: 140,
    deadzone: 0.16,
    directionThreshold: 0.3
  });

  let game: Game;

  try {
    game = await Game.create({
      scene,
      camera,
      world,
      R: RAPIER,
      input,
      levelName,
      levelSpawn: level.spawn,
      collisionJsonUrl: AssetPaths.collisionJson,
      net: opts.net,
      localTeam: opts.localTeam,
      localName: opts.localName,
      localRank: opts.localRank,
      match: opts.match,
      onMatchEnd: opts.onMatchEnd,
      onLeave: opts.onLeave,
      respawnInventory: opts.respawnInventory,
      localChara: opts.localChara,
      itemEffects: opts.itemEffects,
      botCount: opts.botCount,
      botSkill: opts.botSkill,
      botAllies: opts.botAllies,
      botRoster: opts.botRoster,
      missions: opts.missions,
      missionPanel: opts.missionPanel,
      stageType: opts.stageType,
      room: opts.room,
      clanMatch: opts.clanMatch
    });
  } catch (error) {
    virtualControls?.destroy();
    input.dispose();
    ac.abort();
    unsubRes();
    unsubBrightness();
    blocker.classList.add("hidden");
    throw error;
  }

  await new Promise((r) => setTimeout(r, 0));

  await warmScene(renderer, scene, camera).catch((e) => {
    console.warn("[warmup]", e);
  });

  let debugVisible = false;
  const unsubVoice = virtualControls
    ? (() => {
        virtualControls.setPttHandlers({
          onStart: () => game.setTouchPtt(true),
          onStop: () => game.setTouchPtt(false),
          onToggleScope: () => game.toggleVoiceScope(),
          onToggleMute: () => game.toggleVoiceMute(),
        });
        return game.onVoiceUiChange((st) => virtualControls.syncVoiceUi(st));
      })()
    : null;

  window.addEventListener(
    "keydown",
    (e) => {
      if (e.code === "F4") {
        e.preventDefault();
        debugVisible = !debugVisible;
        debugGroup.visible = debugVisible;
      }
    },
    { signal }
  );

  document.body.addEventListener(
    "click",
    (e) => {
      const target = e.target as HTMLElement | null;

      if (target?.id === "pbleave") {
        opts.onLeave?.();
        return;
      }

      // Virtual control clicks must not request pointer lock.
      if (target?.closest(".pb-virtual-controls")) return;

      const hasTouch =
        navigator.maxTouchPoints > 0 ||
        window.matchMedia("(pointer: coarse)").matches;

      if (hasTouch) return;

      if (game.finalOn) return;

      if (document.pointerLockElement !== document.body) {
        void lockPointer();
      }
    },
    { signal }
  );

  const clock = new THREE.Clock();

  const skyObj = scene.getObjectByName("PbProceduralSkyDome");
  let raf = 0;
  let lastStep = performance.now();
  let lastRenderAt = lastStep;
  let lastCpu = 0;

  function animate() {
    raf = requestAnimationFrame(animate);

    const nowMs = performance.now();
    if (thermalCap60 && nowMs - lastRenderAt < 15.8) return;
    lastRenderAt = nowMs;
    lastStep = nowMs;

    pollGpuTimer();

    const raw = clock.getDelta();
    const dt = Math.min(raw, 0.05);

    dynTick(raw, lastCpu);

    world.timestep = dt;

    const t0 = performance.now();

    opts.net?.stepInterpolation?.();
    setCharLodCamera(camera);
    game.update(dt, raw);

    const t1 = performance.now();

    world.step();

    const t2 = performance.now();

    if (skyObj) skyObj.position.copy(camera.position);

    const sampleGpu = gpuExt !== null && gpuQuery === null && (++gpuFrameCounter % 15 === 0);
    if (sampleGpu) {
      gpuQuery = glCtx.createQuery();
      if (gpuQuery) gpuExt.beginQueryEXT(gpuExt.TIME_ELAPSED_EXT, gpuQuery);
    }
    renderer.render(scene, camera);
    if (sampleGpu && gpuQuery) {
      gpuExt!.endQueryEXT(gpuExt!.TIME_ELAPSED_EXT);
    }

    const t3 = performance.now();

    lastCpu = t3 - t0;

    perfTick(t1 - t0, t2 - t1, t3 - t2);
  }

  (window as unknown as { __pb?: Game }).__pb = game;
  (window as unknown as { __pbR?: THREE.WebGLRenderer }).__pbR = renderer;

  animate();

  const stepOnly = () => {
    const raw = clock.getDelta();
    const dt = Math.min(raw, 0.05);

    world.timestep = dt;

    game.update(dt, raw);
    world.step();
  };

  const bg = setInterval(() => {
    if (document.hidden && performance.now() - lastStep > 400) {
      lastStep = performance.now();
      stepOnly();
    }
  }, 250);

  let stopped = false;
  let successor: GameHandle | null = null;

  const w = window as unknown as {
    __pb?: Game;
    __pbRestart?: (map?: MapId) => Promise<unknown>;
    __pbMem?: () => unknown;
  };

  const handle: GameHandle = {
    game,

    stop() {
      if (stopped) {
        successor?.stop();
        return;
      }

      stopped = true;

      cancelAnimationFrame(raf);
      clearInterval(bg);
      if (gpuQuery) {
        try { glCtx.deleteQuery(gpuQuery); } catch { /* ignore */ }
        gpuQuery = null;
      }

      unsubRes();
      unsubBrightness();

      ac.abort();

      // Destroy touchscreen controls and release all virtual input.
      unsubVoice?.();
      virtualControls?.destroy();

      // Remove physical and virtual Input listeners/state.
      input.dispose();

      if (document.pointerLockElement) {
        document.exitPointerLock();
      }

      releaseMatch(renderer, [scene, camera]);

      game.dispose();
      world.free();

      blocker.classList.add("hidden");

      if (w.__pb === game) delete w.__pb;
      if (w.__pbRestart === restart) delete w.__pbRestart;
    }
  };

  const restart = async (map?: MapId) => {
    if (opts.net) {
      throw new Error("__pbRestart: local match only");
    }

    const t0 = performance.now();
    const before = memSnap(renderer);

    handle.stop();

    const next = await startGame({
      ...opts,
      map: map ?? opts.map ?? CurrentMap
    });

    successor = next;

    const nr = (window as unknown as {
      __pbR: THREE.WebGLRenderer
    }).__pbR;

    return {
      ms: Math.round(performance.now() - t0),
      sameRenderer: nr === renderer,
      before,
      after: memSnap(nr),
      level: { ...levelCacheStats },
      renderer: { ...rendererStats }
    };
  };

  if (PERF || import.meta.env.DEV) {
    w.__pbRestart = restart;

    w.__pbMem = () => ({
      ...memSnap(renderer),
      level: { ...levelCacheStats },
      renderer: { ...rendererStats }
    });
  }

  return handle;
}
