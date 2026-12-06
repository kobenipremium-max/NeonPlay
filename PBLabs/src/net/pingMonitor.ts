// Live Server Ping (WebSocket RTT + HTTP /api/ping fallback + in-match RTT) & FPS telemetry monitor.

import { isMobileDevice } from "../gameplay/settings.ts";

export type PingStatus = "good" | "warn" | "bad" | "offline";

export interface TelemetryState {
  pingMs: number | null;
  status: PingStatus;
  fps: number;
  matchPingMs: number | null;
  matchRoute: string | null;
}

const API_URL = (import.meta as { env?: Record<string, string | undefined> }).env?.VITE_API_URL;
const ACCOUNT_API_PORT = 8090;

function pingEndpoint(): string {
  if (API_URL) return `${API_URL.replace(/\/+$/, "")}/api/ping`;
  if (typeof location === "undefined") return "http://127.0.0.1:8090/api/ping";
  if (location.protocol === "https:") return "/api/ping";
  return `http://${location.hostname}:${ACCOUNT_API_PORT}/api/ping`;
}

const listeners = new Set<(s: TelemetryState) => void>();
let state: TelemetryState = { pingMs: null, status: "offline", fps: 0, matchPingMs: null, matchRoute: null };
let pingTimer: ReturnType<typeof setInterval> | null = null;
let warmupTimer: ReturnType<typeof setTimeout> | null = null;
let rafId = 0;
let frameCount = 0;
let fpsWindowStart = 0;
let prevRafAt = 0;
let lastHitchAt = 0;
let matchExitAt = 0;
let lobbyWsConnected = false;
let lobbyWsFreshUntil = 0;
let inflight = false;
let samples: number[] = [];
let smoothedPing: number | null = null;
let consecutiveHigh = 0;
let firstColdPending = true;

function classify(ms: number | null): PingStatus {
  if (ms === null) return "offline";
  if (ms <= 50) return "good";
  if (ms <= 120) return "warn";
  return "bad";
}

function median(arr: number[]): number {
  const s = [...arr].sort((a, b) => a - b);
  return Math.round(s[Math.floor(s.length / 2)]);
}

function emit(): void {
  for (const cb of listeners) cb(state);
}

function pushPingSample(rawRtt: number, sampleStartedAt: number): void {
  const rtt = Math.max(1, rawRtt);
  const now = performance.now();

  // Discard main-thread teardown/GC hitch spikes right after exiting a match.
  if (matchExitAt > 0 && now - matchExitAt < 2500) {
    const ref = smoothedPing ?? state.pingMs ?? 45;
    if (rtt > Math.max(65, ref * 1.6)) return;
  }

  // Discard samples that got delayed by a heavy main-thread UI/WebGL stall while in flight.
  if (samples.length > 0 && lastHitchAt >= sampleStartedAt - 20) {
    const base = smoothedPing ?? median(samples);
    if (rtt > Math.max(60, base * 1.55)) return;
  }

  if (firstColdPending && samples.length === 1 && samples[0] > rtt * 1.8) {
    samples.shift(); // drop cold TLS/HTTP2 handshake spike once a warm sample arrives
    firstColdPending = false;
  } else if (samples.length >= 1) {
    firstColdPending = false;
  }

  // Require 2 consecutive elevated samples before jumping suddenly (> +45 ms) above steady baseline.
  if (smoothedPing !== null && samples.length >= 2 && rtt > smoothedPing + 45 && rtt > smoothedPing * 1.75) {
    consecutiveHigh++;
    if (consecutiveHigh < 2) return;
  } else {
    consecutiveHigh = 0;
  }

  samples.push(rtt);
  if (samples.length > 5) samples.shift();

  const med = median(samples);
  if (smoothedPing === null) {
    smoothedPing = med;
  } else if (Math.abs(med - smoothedPing) <= 2) {
    smoothedPing = med;
  } else {
    const alpha = med > smoothedPing ? 0.45 : 0.65;
    smoothedPing = Math.round(smoothedPing + (med - smoothedPing) * alpha);
  }
  state = { ...state, pingMs: smoothedPing, status: classify(smoothedPing) };
  if (listeners.size > 0) emit();
}

export function setLobbyPingConnected(on: boolean): void {
  lobbyWsConnected = on;
  if (!on) lobbyWsFreshUntil = 0;
}

export function reportLobbyWsPing(rttMs: number, sampleStartedAt = performance.now() - rttMs): void {
  if (!Number.isFinite(rttMs) || rttMs < 0 || rttMs > 10000) return;
  lobbyWsConnected = true;
  lobbyWsFreshUntil = performance.now() + 6500;
  if (state.matchPingMs !== null) return;
  pushPingSample(rttMs, sampleStartedAt);
}

/** In-match RTT override (e.g. P2P WebRTC candidate-pair RTT or "HOST" 0 ms). Pass null to return to server ping. */
export function setMatchPing(ms: number | null, route: string | null = null): void {
  const cleanMs = ms === null ? null : Math.max(0, Math.round(ms));
  const cleanRoute = ms === null ? null : route;
  if (ms === null && state.matchPingMs !== null) {
    matchExitAt = performance.now();
  }
  if (state.matchPingMs === cleanMs && state.matchRoute === cleanRoute) return;
  state = { ...state, matchPingMs: cleanMs, matchRoute: cleanRoute };
  if (listeners.size > 0) emit();
}

async function samplePing(): Promise<void> {
  if (inflight || typeof fetch !== "function" || state.matchPingMs !== null) return;
  const now = performance.now();
  // Prefer persistent TCP_NODELAY game WebSocket ping when active, avoiding redundant HTTP polls & lobby asset head-of-line contention.
  if (lobbyWsConnected && now < lobbyWsFreshUntil) return;
  // During immediate match -> lobby teardown/mount transition, wait for DOM/WebGL unmount to settle before timing HTTP fetch.
  if (matchExitAt > 0 && now - matchExitAt < 1800) return;

  inflight = true;
  const ctrl = typeof AbortController !== "undefined" ? new AbortController() : null;
  const tid = ctrl ? setTimeout(() => ctrl.abort(), 3500) : null;
  const t0 = performance.now();
  try {
    const res = await fetch(pingEndpoint(), { cache: "no-store", signal: ctrl?.signal });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const rtt = Math.max(1, performance.now() - t0);
    pushPingSample(rtt, t0);
  } catch {
    samples = [];
    smoothedPing = null;
    consecutiveHigh = 0;
    state = { ...state, pingMs: null, status: "offline" };
    if (listeners.size > 0) emit();
  } finally {
    if (tid !== null) clearTimeout(tid);
    inflight = false;
  }
}

function tickFps(now: number): void {
  if (listeners.size === 0) {
    rafId = 0;
    prevRafAt = 0;
    return;
  }
  if (prevRafAt > 0 && now - prevRafAt > 45) {
    lastHitchAt = now;
  }
  prevRafAt = now;
  frameCount++;
  const elapsed = now - fpsWindowStart;
  if (elapsed >= 500) {
    const fps = Math.round((frameCount * 1000) / elapsed);
    frameCount = 0;
    fpsWindowStart = now;
    if (fps !== state.fps) {
      state = { ...state, fps };
      emit();
    }
  }
  rafId = requestAnimationFrame(tickFps);
}

function start(): void {
  if (pingTimer === null) {
    samples = [];
    smoothedPing = null;
    consecutiveHigh = 0;
    firstColdPending = true;
    void samplePing().then(() => {
      if (listeners.size > 0) warmupTimer = setTimeout(() => void samplePing(), 350);
    });
    pingTimer = setInterval(() => void samplePing(), 4000);
  }
  if (!rafId && typeof requestAnimationFrame === "function") {
    frameCount = 0;
    prevRafAt = 0;
    fpsWindowStart = performance.now();
    rafId = requestAnimationFrame(tickFps);
  }
}

function stop(): void {
  if (warmupTimer !== null) {
    clearTimeout(warmupTimer);
    warmupTimer = null;
  }
  if (pingTimer !== null) {
    clearInterval(pingTimer);
    pingTimer = null;
  }
  if (rafId && typeof cancelAnimationFrame === "function") {
    cancelAnimationFrame(rafId);
    rafId = 0;
  }
}

export function subscribeTelemetry(cb: (s: TelemetryState) => void): () => void {
  listeners.add(cb);
  cb(state);
  if (listeners.size === 1) start();
  return () => {
    listeners.delete(cb);
    if (listeners.size === 0) stop();
  };
}

const DOT_COLOR: Record<PingStatus, string> = {
  good: "#4ade80",
  warn: "#facc15",
  bad: "#f87171",
  offline: "#94a3b8",
};

export interface TelemetryPillHandle {
  setServer(label: string): void;
  setVisible(on: boolean): void;
  dispose(): void;
}

/** Compact non-intrusive dark tactical status pill showing Server label (optional), live Ping / P2P RTT, and optionally FPS. */
export function mountTelemetryPill(
  parent: HTMLElement,
  opts: { fixed?: boolean; zIndex?: number; showFps?: boolean; compact?: boolean } = {},
): TelemetryPillHandle {
  const compact = !!opts.compact;
  const mobile = isMobileDevice();
  const shortViewport = typeof window !== "undefined" && window.innerHeight > 0 && window.innerHeight < 500;
  const el = document.createElement("div");
  el.dataset.telemetryPill = "1";
  el.style.cssText = compact
    ? `position:${opts.fixed ? "fixed" : "absolute"};top:6px;right:8px;z-index:${opts.zIndex ?? 25};` +
      "display:flex;align-items:center;gap:6px;padding:3px 8px;border-radius:999px;" +
      (mobile
        ? "background:rgba(7,12,18,0.68);border:1px solid rgba(255,255,255,0.12);"
        : "background:rgba(7,12,18,0.36);border:1px solid rgba(255,255,255,0.08);backdrop-filter:blur(4px);") +
      "color:rgba(241,245,249,0.9);font:600 10.5px/1 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;" +
      "letter-spacing:0.02em;pointer-events:none;user-select:none;" +
      "text-shadow:0 1px 2px rgba(0,0,0,0.85);-webkit-font-smoothing:antialiased;"
    : shortViewport
      ? `position:${opts.fixed ? "fixed" : "absolute"};top:4px;right:6px;z-index:${opts.zIndex ?? 52};` +
        "display:flex;align-items:center;gap:6px;padding:2px 7px;border-radius:4px;" +
        "background:rgba(10,14,18,0.78);border:1px solid rgba(255,255,255,0.12);" +
        "color:#e2e8f0;font:600 10px/1 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;" +
        "letter-spacing:0.02em;pointer-events:none;user-select:none;" +
        "text-shadow:0 1px 1px rgba(0,0,0,0.9);-webkit-font-smoothing:antialiased;"
      : `position:${opts.fixed ? "fixed" : "absolute"};top:8px;right:10px;z-index:${opts.zIndex ?? 52};` +
        "display:flex;align-items:center;gap:8px;padding:4px 9px;border-radius:4px;" +
        "background:rgba(10,14,18,0.76);border:1px solid rgba(255,255,255,0.12);" +
        "color:#e2e8f0;font:600 11px/1 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;" +
        "letter-spacing:0.03em;pointer-events:none;user-select:none;" +
        "text-shadow:0 1px 1px rgba(0,0,0,0.9);-webkit-font-smoothing:antialiased;";

  const dot = document.createElement("span");
  dot.style.cssText = compact
    ? "width:6px;height:6px;border-radius:50%;flex:none;background:#94a3b8;"
    : "width:7px;height:7px;border-radius:50%;flex:none;background:#94a3b8;";

  const pingSpan = document.createElement("span");
  const fpsSpan = document.createElement("span");
  fpsSpan.style.color = compact ? "rgba(226,232,240,0.92)" : "#cbd5e1";

  const srvSpan = document.createElement("span");
  srvSpan.style.cssText = "color:#ffd260;display:none;max-width:190px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;";

  const sep1 = document.createElement("span");
  sep1.textContent = compact ? "·" : "|";
  sep1.style.color = compact ? "rgba(255,255,255,0.35)" : "rgba(255,255,255,0.22)";
  if (opts.showFps === false) {
    sep1.style.display = "none";
    fpsSpan.style.display = "none";
  }

  const sep2 = document.createElement("span");
  sep2.textContent = compact ? "·" : "|";
  sep2.style.cssText = `color:${compact ? "rgba(255,255,255,0.35)" : "rgba(255,255,255,0.22)"};display:none;`;

  if (compact) {
    el.append(dot, fpsSpan, sep1, pingSpan, sep2, srvSpan);
  } else {
    el.append(dot, pingSpan, sep1, fpsSpan, sep2, srvSpan);
  }
  parent.appendChild(el);

  let unsub: (() => void) | null = null;
  let lastDotBg = "";
  let lastDotShadow = "";
  let lastPingColor = "";
  let lastPingText = "";
  let lastFpsText = "";
  const render = (s: TelemetryState) => {
    const activeMs = s.matchPingMs !== null ? s.matchPingMs : s.pingMs;
    const activeStatus = classify(activeMs);
    const c = DOT_COLOR[activeStatus];
    const shadow = activeStatus === "offline" ? "none" : `0 0 6px ${c}`;
    const pColor = activeStatus === "good" ? (compact ? "rgba(241,245,249,0.92)" : "#e2e8f0") : c;
    const pText = s.matchPingMs !== null
      ? `${s.matchRoute ? `${s.matchRoute} ` : "P2P "}${s.matchPingMs} ms`
      : compact
        ? (s.pingMs === null ? "-- ms" : `${s.pingMs} ms`)
        : (s.pingMs === null ? "PING --" : `PING ${s.pingMs} ms`);
    const fText = compact ? (s.fps > 0 ? `${s.fps} FPS` : "-- FPS") : (s.fps > 0 ? `FPS ${s.fps}` : "FPS --");
    if (lastDotBg !== c) { lastDotBg = c; dot.style.background = c; }
    if (lastDotShadow !== shadow) { lastDotShadow = shadow; dot.style.boxShadow = shadow; }
    if (lastPingColor !== pColor) { lastPingColor = pColor; pingSpan.style.color = pColor; }
    if (lastPingText !== pText) { lastPingText = pText; pingSpan.textContent = pText; }
    if (lastFpsText !== fText) { lastFpsText = fText; fpsSpan.textContent = fText; }
  };

  const attach = () => {
    if (!unsub) unsub = subscribeTelemetry(render);
  };
  const detach = () => {
    unsub?.();
    unsub = null;
  };

  attach();

  return {
    setServer(label: string) {
      const clean = label.trim();
      srvSpan.textContent = clean;
      const show = !!clean;
      srvSpan.style.display = show ? "" : "none";
      sep2.style.display = show ? "" : "none";
    },
    setVisible(on: boolean) {
      el.style.display = on ? "flex" : "none";
      if (on) attach();
      else detach();
    },
    dispose() {
      detach();
      el.remove();
    },
  };
}
