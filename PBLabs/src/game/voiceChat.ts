import { isMobileDevice } from "../gameplay/settings.ts";
import {
  VOICE_FLAG_ALL,
  VOICE_FLAG_END,
  VOICE_FRAME_SAMPLES,
  VOICE_HEADER_BYTES,
  VOICE_SAMPLE_RATE,
  VOICE_VERSION,
  VOICE_VERSION_MASK,
  createAdpcmState,
  decodeVoiceFrame,
  encodeVoiceEndFrame,
  encodeVoiceFrame,
  type ImaAdpcmState,
} from "./voiceCodec.ts";

export type VoiceScope = "team" | "all";

export interface VoiceConnectionInfo {
  serverUrl: string;
  matchUrl?: string;
  roomKey: string;
  slot: number;
  signalTicket: string;
  localTeam: number;
  localName: string;
  resolveNick: (slot: number) => string;
}

export interface VoiceSpeakerEntry {
  slot: number;
  name: string;
  team: number;
  isLocal: boolean;
}

export interface VoiceUiState {
  online: boolean;
  connected: boolean;
  talking: boolean;
  scope: VoiceScope;
  muted: boolean;
  micError: string | null;
  level: number;
  speakers: VoiceSpeakerEntry[];
}

interface StoredVoicePrefs {
  scope: VoiceScope;
  muted: boolean;
}

const VOICE_PREFS_KEY = "pb.voice.v1";
const SPEAKER_HOLD_MS = 450;
const WS_MAX_BUFFERED_BYTES = 4096;

function loadVoicePrefs(): StoredVoicePrefs {
  try {
    const raw = localStorage.getItem(VOICE_PREFS_KEY);
    if (!raw) return { scope: "team", muted: false };
    const p = JSON.parse(raw) as Partial<StoredVoicePrefs>;
    return {
      scope: p.scope === "all" ? "all" : "team",
      muted: p.muted === true,
    };
  } catch {
    return { scope: "team", muted: false };
  }
}

function saveVoicePrefs(prefs: StoredVoicePrefs): void {
  try {
    localStorage.setItem(VOICE_PREFS_KEY, JSON.stringify(prefs));
  } catch {
    /* ignore storage quota */
  }
}

export function resolveVoiceWsUrl(
  info: Pick<VoiceConnectionInfo, "serverUrl" | "matchUrl" | "roomKey" | "slot">
): string {
  const baseRaw = (info.matchUrl || info.serverUrl || "").trim();
  const wsBase = baseRaw.replace(/^http:/i, "ws:").replace(/^https:/i, "wss:");
  try {
    const fallback = typeof location !== "undefined" ? location.href : "http://127.0.0.1:8090";
    const u = new URL(wsBase, fallback);
    if (u.protocol === "http:") u.protocol = "ws:";
    if (u.protocol === "https:") u.protocol = "wss:";
    u.pathname = u.pathname.replace(/\/(tcp|match)\/?$/i, "").replace(/\/+$/, "") + "/voice";
    u.search = `room=${encodeURIComponent(info.roomKey)}&slot=${encodeURIComponent(String(info.slot))}`;
    return u.toString();
  } catch {
    const cleanBase = wsBase.replace(/\/(tcp|match)\/?$/i, "").replace(/\/+$/, "");
    return `${cleanBase}/voice?room=${encodeURIComponent(info.roomKey)}&slot=${info.slot}`;
  }
}

/**
 * Self-contained AudioWorklet code running completely off the main JS/WebGL thread:
 * - "pb-voice-capture": downsamples hardware mic rate to 16 kHz mono and encodes 320-sample IMA-ADPCM frames (170 B).
 *   When inactive, process() returns immediately in one branch (0% CPU).
 * - "pb-voice-play": maintains up to 4 per-speaker circular jitter buffers, decodes IMA-ADPCM off-thread,
 *   upsamples cleanly to device sampleRate, and soft-limits output so game SFX/gunshots never clip or duck voice.
 */
const VOICE_WORKLET_SOURCE = `
const STEP_TABLE = new Int16Array([
  7,8,9,10,11,12,13,14,16,17,19,21,23,25,28,31,34,37,41,45,50,55,60,66,73,80,88,97,107,118,
  130,143,157,173,190,209,230,253,279,307,337,371,408,449,494,544,598,658,724,796,876,963,1060,
  1166,1282,1411,1552,1707,1878,2066,2272,2499,2749,3024,3327,3660,4026,4428,4871,5358,5894,6484,
  7132,7845,8630,9493,10442,11487,12635,13899,15289,16818,18500,20350,22385,24623,27086,29794,32767
]);
const INDEX_TABLE = new Int8Array([-1,-1,-1,-1,2,4,6,8,-1,-1,-1,-1,2,4,6,8]);
const TARGET_RATE = 16000;
const FRAME_SAMPLES = 320;
const HEADER_BYTES = 10;

class PbVoiceCaptureProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.active = false;
    this.slot = 0;
    this.all = false;
    this.seq = 0;
    this.predictor = 0;
    this.index = 0;
    this.phase = 0;
    this.lastSample = 0;
    this.buf = new Float32Array(FRAME_SAMPLES);
    this.bufLen = 0;
    this.peak = 0;
    this.port.onmessage = (e) => {
      const d = e.data;
      if (!d) return;
      if (d.cmd === "arm") {
        const was = this.active;
        if (typeof d.active === "boolean") this.active = d.active;
        if (typeof d.slot === "number") this.slot = d.slot | 0;
        if (typeof d.all === "boolean") this.all = d.all;
        if (typeof d.seq === "number") this.seq = d.seq | 0;
        if (this.active && !was) {
          this.predictor = 0;
          this.index = 0;
          this.phase = 0;
          this.bufLen = 0;
          this.peak = 0;
        }
      }
    };
  }

  flushFrame() {
    const n = this.bufLen;
    if (n <= 0) return;
    const pkt = new Uint8Array(HEADER_BYTES + ((n + 1) >> 1));
    const dv = new DataView(pkt.buffer);
    let pred = this.predictor;
    let idx = this.index;
    pkt[0] = 0x10 | (this.all ? 0x01 : 0);
    pkt[1] = this.slot & 0xff;
    dv.setUint16(2, this.seq & 0xffff, true);
    dv.setInt16(4, pred, true);
    pkt[6] = idx & 0xff;
    pkt[7] = 1;
    dv.setUint16(8, n, true);
    this.seq = (this.seq + 1) & 0xffff;

    for (let i = 0; i < n; i++) {
      let s = Math.round(this.buf[i] * 32767);
      if (s > 32767) s = 32767;
      else if (s < -32768) s = -32768;
      let diff = s - pred;
      let code = 0;
      if (diff < 0) { code = 8; diff = -diff; }
      const step = STEP_TABLE[idx];
      let t = step;
      if (diff >= t) { code |= 4; diff -= t; }
      t >>= 1;
      if (diff >= t) { code |= 2; diff -= t; }
      t >>= 1;
      if (diff >= t) { code |= 1; }
      let delta = step >> 3;
      if (code & 4) delta += step;
      if (code & 2) delta += step >> 1;
      if (code & 1) delta += step >> 2;
      pred += (code & 8) ? -delta : delta;
      if (pred > 32767) pred = 32767;
      else if (pred < -32768) pred = -32768;
      idx += INDEX_TABLE[code];
      if (idx < 0) idx = 0;
      else if (idx > 88) idx = 88;
      const bi = HEADER_BYTES + (i >> 1);
      if ((i & 1) === 0) pkt[bi] = code & 0x0f;
      else pkt[bi] |= (code & 0x0f) << 4;
    }
    this.predictor = pred;
    this.index = idx;
    const lvl = this.peak;
    this.bufLen = 0;
    this.peak = 0;
    this.port.postMessage({ pkt: pkt.buffer, level: lvl }, [pkt.buffer]);
  }

  process(inputs) {
    if (!this.active) return true;
    const ch = inputs[0]?.[0];
    if (!ch || ch.length === 0) return true;
    const step = TARGET_RATE / sampleRate;
    for (let i = 0; i < ch.length; i++) {
      const cur = ch[i];
      const abs = cur < 0 ? -cur : cur;
      if (abs > this.peak) this.peak = abs;
      this.phase += step;
      if (this.phase >= 1) {
        this.phase -= 1;
        this.buf[this.bufLen++] = (this.lastSample + cur) * 0.5;
        if (this.bufLen >= FRAME_SAMPLES) {
          this.flushFrame();
        }
      }
      this.lastSample = cur;
    }
    return true;
  }
}

const JITTER_CAP = 4800; // 300 ms @ 16 kHz
const PREROLL_SAMPLES = 480; // 30 ms jitter protection

class PbVoicePlayProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.streams = new Map();
    this.port.onmessage = (e) => {
      const buf = e.data;
      if (!(buf instanceof ArrayBuffer)) return;
      this.enqueuePacket(new Uint8Array(buf));
    };
  }

  getStream(slot) {
    let st = this.streams.get(slot);
    if (st) return st;
    if (this.streams.size >= 4) {
      let oldestKey = -1;
      let oldestTick = Infinity;
      for (const [k, v] of this.streams) {
        if (v.lastAt < oldestTick) { oldestTick = v.lastAt; oldestKey = k; }
      }
      if (oldestKey >= 0) this.streams.delete(oldestKey);
    }
    st = {
      ring: new Float32Array(JITTER_CAP),
      readPos: 0,
      writePos: 0,
      avail: 0,
      primed: false,
      frac: 0,
      curSample: 0,
      nextSample: 0,
      lastAt: currentFrame,
    };
    this.streams.set(slot, st);
    return st;
  }

  enqueuePacket(pkt) {
    if (pkt.byteLength < HEADER_BYTES) return;
    const flags = pkt[0];
    if ((flags & 0xf0) !== 0x10) return;
    const slot = pkt[1];
    const st = this.streams.get(slot);
    if ((flags & 0x02) !== 0) {
      if (st) { st.primed = false; }
      return;
    }
    const dv = new DataView(pkt.buffer, pkt.byteOffset, pkt.byteLength);
    const count = Math.min(dv.getUint16(8, true), (pkt.byteLength - HEADER_BYTES) * 2);
    if (count <= 0) return;
    const stream = st || this.getStream(slot);
    stream.lastAt = currentFrame;

    // Trim oldest excess if buffer backed up > 180 ms (latency cap).
    if (stream.avail + count > 2880) {
      const drop = stream.avail + count - 1280;
      if (drop > 0 && drop <= stream.avail) {
        stream.readPos = (stream.readPos + drop) % JITTER_CAP;
        stream.avail -= drop;
      }
    }

    let pred = dv.getInt16(4, true);
    let idx = pkt[6];
    if (idx < 0) idx = 0;
    else if (idx > 88) idx = 88;

    for (let i = 0; i < count; i++) {
      const b = pkt[HEADER_BYTES + (i >> 1)];
      const code = (i & 1) === 0 ? (b & 0x0f) : ((b >> 4) & 0x0f);
      const step = STEP_TABLE[idx];
      let delta = step >> 3;
      if (code & 4) delta += step;
      if (code & 2) delta += step >> 1;
      if (code & 1) delta += step >> 2;
      pred += (code & 8) ? -delta : delta;
      if (pred > 32767) pred = 32767;
      else if (pred < -32768) pred = -32768;
      idx += INDEX_TABLE[code];
      if (idx < 0) idx = 0;
      else if (idx > 88) idx = 88;

      if (stream.avail < JITTER_CAP) {
        stream.ring[stream.writePos] = pred / 32768;
        stream.writePos = (stream.writePos + 1) % JITTER_CAP;
        stream.avail++;
      }
    }
    if (!stream.primed && stream.avail >= PREROLL_SAMPLES) {
      stream.primed = true;
      stream.curSample = stream.ring[stream.readPos];
      stream.readPos = (stream.readPos + 1) % JITTER_CAP;
      stream.avail--;
      stream.nextSample = stream.avail > 0 ? stream.ring[stream.readPos] : stream.curSample;
      if (stream.avail > 0) {
        stream.readPos = (stream.readPos + 1) % JITTER_CAP;
        stream.avail--;
      }
      stream.frac = 0;
    }
  }

  process(_inputs, outputs) {
    const out = outputs[0]?.[0];
    if (!out) return true;
    out.fill(0);
    if (this.streams.size === 0) return true;

    const rateRatio = TARGET_RATE / sampleRate;
    for (const [slot, st] of this.streams) {
      if (!st.primed) {
        if (st.avail === 0 && currentFrame - st.lastAt > sampleRate * 3) {
          this.streams.delete(slot);
        }
        continue;
      }
      for (let i = 0; i < out.length; i++) {
        st.frac += rateRatio;
        while (st.frac >= 1) {
          st.frac -= 1;
          st.curSample = st.nextSample;
          if (st.avail > 0) {
            st.nextSample = st.ring[st.readPos];
            streamAdvance(st);
          } else {
            st.nextSample = st.curSample * 0.85;
            if (Math.abs(st.nextSample) < 0.0005) {
              st.primed = false;
              break;
            }
          }
        }
        if (!st.primed) break;
        out[i] += st.curSample + (st.nextSample - st.curSample) * st.frac;
      }
    }

    for (let i = 0; i < out.length; i++) {
      const v = out[i];
      if (v > 0.92 || v < -0.92) {
        out[i] = Math.tanh(v);
      }
    }
    return true;
  }
}

function streamAdvance(st) {
  st.readPos = (st.readPos + 1) % JITTER_CAP;
  st.avail--;
}

registerProcessor("pb-voice-capture", PbVoiceCaptureProcessor);
registerProcessor("pb-voice-play", PbVoicePlayProcessor);
`;

export interface VoiceChatControllerOptions {
  parent?: HTMLElement;
  isTouchHud: boolean;
  connection: VoiceConnectionInfo | null;
}

export class VoiceChatController {
  private readonly parent: HTMLElement;
  private readonly isTouchHud: boolean;
  private connection: VoiceConnectionInfo | null;
  private prefs: StoredVoicePrefs = loadVoicePrefs();

  private touchTalking = false;
  private keyTalking = false;
  private talking = false;
  private connected = false;
  private micError: string | null = null;
  private micLevel = 0;
  private seq = 0;
  private disposed = false;

  private ws: WebSocket | null = null;
  private reconnectTimer: number | null = null;
  private reconnectAttempt = 0;
  private expiryTimer: number | null = null;

  private ctx: AudioContext | null = null;
  private workletReady = false;
  private workletLoading: Promise<boolean> | null = null;
  private playNode: AudioWorkletNode | null = null;
  private playGain: GainNode | null = null;

  private micStream: MediaStream | null = null;
  private micRequestP: Promise<MediaStream | null> | null = null;
  private capSource: MediaStreamAudioSourceNode | null = null;
  private capNode: AudioWorkletNode | null = null;
  private capSinkGain: GainNode | null = null;

  // Fallback nodes if AudioWorklet is unavailable
  private fallbackProc: ScriptProcessorNode | null = null;
  private fallbackEncState: ImaAdpcmState = createAdpcmState();
  private fallbackBuf = new Float32Array(VOICE_FRAME_SAMPLES);
  private fallbackBufLen = 0;
  private fallbackPhase = 0;
  private fallbackLastSample = 0;
  private fallbackPlayAt = new Map<number, number>();

  private activeSpeakers = new Map<number, { slot: number; name: string; team: number; expiresAt: number }>();
  private listeners = new Set<(st: VoiceUiState) => void>();

  // HUD overlay DOM
  private root: HTMLDivElement;
  private styleEl: HTMLStyleElement;
  private speakersEl: HTMLDivElement;
  private toastEl: HTMLDivElement;
  private desktopPill: HTMLDivElement | null = null;
  private desktopTalkEl: HTMLDivElement | null = null;
  private desktopScopeBtn: HTMLButtonElement | null = null;
  private desktopMuteBtn: HTMLButtonElement | null = null;
  private toastTimer = 0;
  private lastUiEmitAt = 0;

  private readonly onWindowBlur = () => {
    this.keyTalking = false;
    this.touchTalking = false;
    void this.syncTalkingState();
  };

  private readonly onVisibilityChange = () => {
    if (document.hidden) {
      this.keyTalking = false;
      this.touchTalking = false;
      void this.syncTalkingState();
    }
  };

  constructor(opts: VoiceChatControllerOptions) {
    this.parent = opts.parent ?? document.body;
    this.isTouchHud = opts.isTouchHud;
    this.connection = opts.connection;

    this.styleEl = document.createElement("style");
    this.styleEl.textContent = `
      .pbv-root{
        position:fixed;inset:0;pointer-events:none;z-index:2147483580;
        font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;
      }
      .pbv-speakers{
        position:fixed;left:50%;bottom:58px;transform:translateX(-50%);
        display:flex;flex-direction:column-reverse;align-items:center;gap:4px;
        pointer-events:none;max-width:72vw;
      }
      .pbv-speakers.pbv-desktop-pos{bottom:54px;}
      .pbv-pill{
        display:inline-flex;align-items:center;gap:6px;
        padding:4px 10px;border-radius:999px;
        background:rgba(9,14,22,0.86);border:1px solid rgba(52,211,153,0.72);
        color:#ecfdf5;font-size:12px;font-weight:700;letter-spacing:0.01em;
        box-shadow:0 4px 14px rgba(0,0,0,0.42);backdrop-filter:blur(6px);
        white-space:nowrap;
      }
      .pbv-pill.pbv-enemy{border-color:rgba(251,191,36,0.8);color:#fef3c7;}
      .pbv-dot{
        width:7px;height:7px;border-radius:50%;background:#10b981;
        box-shadow:0 0 8px #10b981;flex:none;
      }
      .pbv-pill.pbv-enemy .pbv-dot{background:#f59e0b;box-shadow:0 0 8px #f59e0b;}
      .pbv-tag{
        font-size:9.5px;font-weight:800;padding:1px 5px;border-radius:999px;
        background:rgba(16,185,129,0.2);color:#6ee7b7;
      }
      .pbv-pill.pbv-enemy .pbv-tag{background:rgba(245,158,11,0.2);color:#fcd34d;}
      .pbv-toast{
        position:fixed;left:50%;bottom:96px;transform:translateX(-50%);
        padding:6px 12px;border-radius:8px;
        background:rgba(15,23,42,0.92);border:1px solid rgba(248,113,113,0.65);
        color:#fecaca;font-size:12px;font-weight:700;
        opacity:0;transition:opacity 0.16s ease;pointer-events:none;
        max-width:86vw;text-align:center;
      }
      .pbv-toast.pbv-show{opacity:1;}
      .pbv-deskbar{
        position:fixed;left:50%;bottom:12px;transform:translateX(-50%);
        display:inline-flex;align-items:center;gap:6px;
        padding:4px 6px;border-radius:999px;
        background:rgba(9,14,22,0.82);border:1px solid rgba(148,163,184,0.28);
        color:#e2e8f0;font-size:11.5px;font-weight:700;
        box-shadow:0 6px 18px rgba(0,0,0,0.45);backdrop-filter:blur(6px);
        pointer-events:auto;
      }
      .pbv-desktalk{
        display:inline-flex;align-items:center;gap:6px;padding:3px 9px;border-radius:999px;
        background:rgba(30,41,59,0.75);color:#cbd5e1;transition:background 0.12s,color 0.12s;
      }
      .pbv-deskbar.pbv-talking .pbv-desktalk{
        background:rgba(16,185,129,0.28);color:#6ee7b7;box-shadow:0 0 12px rgba(16,185,129,0.38);
      }
      .pbv-deskbtn{
        border:1px solid rgba(148,163,184,0.26);background:rgba(15,23,42,0.9);
        color:#cbd5e1;border-radius:999px;padding:3px 8px;font-size:10.5px;font-weight:800;
        cursor:pointer;line-height:1.2;
      }
      .pbv-deskbtn:hover{border-color:#38bdf8;color:#fff;}
      .pbv-deskbtn.pbv-all{border-color:rgba(245,158,11,0.7);color:#fcd34d;}
      .pbv-deskbtn.pbv-muted{border-color:rgba(239,68,68,0.72);color:#fca5a5;}
    `;

    this.root = document.createElement("div");
    this.root.className = "pbv-root";
    this.root.dataset.vkmIgnore = "1";

    this.speakersEl = document.createElement("div");
    this.speakersEl.className = `pbv-speakers${this.isTouchHud ? "" : " pbv-desktop-pos"}`;

    this.toastEl = document.createElement("div");
    this.toastEl.className = "pbv-toast";

    this.root.append(this.speakersEl, this.toastEl);

    if (!this.isTouchHud && !isMobileDevice()) {
      this.mountDesktopBar();
    }

    document.head.appendChild(this.styleEl);
    this.parent.appendChild(this.root);

    window.addEventListener("blur", this.onWindowBlur);
    document.addEventListener("visibilitychange", this.onVisibilityChange);

    if (this.connection?.signalTicket) {
      this.connectWS();
    }
    this.expiryTimer = window.setInterval(() => this.pruneSpeakers(), 150);
    this.renderUi();
  }

  private mountDesktopBar(): void {
    const bar = document.createElement("div");
    bar.className = "pbv-deskbar";
    bar.dataset.vkmIgnore = "1";

    const talk = document.createElement("div");
    talk.className = "pbv-desktalk";
    talk.textContent = "Mic [C]";

    const scope = document.createElement("button");
    scope.type = "button";
    scope.className = "pbv-deskbtn";
    scope.title = "Ganti saluran suara Tim / Semua";
    scope.addEventListener("click", (e) => {
      e.stopPropagation();
      this.toggleScope();
    });

    const mute = document.createElement("button");
    mute.type = "button";
    mute.className = "pbv-deskbtn";
    mute.title = "Matikan / nyalakan suara pemain lain";
    mute.addEventListener("click", (e) => {
      e.stopPropagation();
      this.toggleMute();
    });

    bar.append(talk, scope, mute);
    this.root.appendChild(bar);
    this.desktopPill = bar;
    this.desktopTalkEl = talk;
    this.desktopScopeBtn = scope;
    this.desktopMuteBtn = mute;
  }

  getState(): VoiceUiState {
    const now = performance.now();
    const speakers: VoiceSpeakerEntry[] = [];
    if (this.talking && this.connection) {
      speakers.push({
        slot: this.connection.slot,
        name: this.connection.localName || "Kamu",
        team: this.connection.localTeam,
        isLocal: true,
      });
    }
    for (const entry of this.activeSpeakers.values()) {
      if (entry.expiresAt > now) {
        speakers.push({
          slot: entry.slot,
          name: entry.name,
          team: entry.team,
          isLocal: false,
        });
      }
    }
    return {
      online: Boolean(this.connection?.signalTicket),
      connected: this.connected,
      talking: this.talking,
      scope: this.prefs.scope,
      muted: this.prefs.muted,
      micError: this.micError,
      level: this.talking ? this.micLevel : 0,
      speakers,
    };
  }

  onChange(cb: (st: VoiceUiState) => void): () => void {
    this.listeners.add(cb);
    cb(this.getState());
    return () => this.listeners.delete(cb);
  }

  private emitChange(force = false): void {
    const now = performance.now();
    if (!force && now - this.lastUiEmitAt < 75) return;
    this.lastUiEmitAt = now;
    this.renderUi();
    const st = this.getState();
    for (const cb of this.listeners) cb(st);
  }

  setTouchTalking(on: boolean): void {
    if (this.disposed || this.touchTalking === on) return;
    this.touchTalking = on;
    void this.syncTalkingState();
  }

  setKeyTalking(on: boolean): void {
    if (this.disposed || this.keyTalking === on) return;
    this.keyTalking = on;
    void this.syncTalkingState();
  }

  toggleScope(): void {
    this.prefs = {
      ...this.prefs,
      scope: this.prefs.scope === "team" ? "all" : "team",
    };
    saveVoicePrefs(this.prefs);
    if (this.capNode) {
      this.capNode.port.postMessage({ cmd: "arm", all: this.prefs.scope === "all" });
    }
    this.emitChange(true);
  }

  toggleMute(): void {
    this.prefs = {
      ...this.prefs,
      muted: !this.prefs.muted,
    };
    saveVoicePrefs(this.prefs);
    if (this.playGain && this.ctx) {
      try {
        this.playGain.gain.setTargetAtTime(this.prefs.muted ? 0 : 1.15, this.ctx.currentTime, 0.01);
      } catch {
        this.playGain.gain.value = this.prefs.muted ? 0 : 1.15;
      }
    }
    if (this.prefs.muted) {
      this.activeSpeakers.clear();
    }
    this.emitChange(true);
  }

  private showToast(msg: string): void {
    this.micError = msg;
    this.toastEl.textContent = msg;
    this.toastEl.classList.add("pbv-show");
    window.clearTimeout(this.toastTimer);
    this.toastTimer = window.setTimeout(() => {
      this.toastEl.classList.remove("pbv-show");
      this.micError = null;
      this.emitChange(true);
    }, 2800);
    this.emitChange(true);
  }

  private async syncTalkingState(): Promise<void> {
    const want = (this.touchTalking || this.keyTalking) && !this.disposed;
    if (!want) {
      const wasTalking = this.talking;
      this.talking = false;
      this.micLevel = 0;
      this.disarmCapture();
      if (wasTalking) {
        this.sendEndOfTalk();
      }
      this.emitChange(true);
      return;
    }

    if (!this.connection?.signalTicket) {
      this.touchTalking = false;
      this.keyTalking = false;
      this.showToast("Voice chat aktif di match online");
      return;
    }

    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
      this.connectWS();
    }

    const ready = await this.ensureMicReady();
    if (!ready || this.disposed || !(this.touchTalking || this.keyTalking)) {
      this.talking = false;
      this.micLevel = 0;
      this.disarmCapture();
      this.emitChange(true);
      return;
    }

    this.talking = true;
    this.armCapture();
    this.emitChange(true);
  }

  private async ensureAudioEngine(): Promise<boolean> {
    if (this.disposed) return false;
    if (!this.ctx) {
      const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!AudioCtx) return false;
      this.ctx = new AudioCtx({ latencyHint: "interactive" });
      this.playGain = this.ctx.createGain();
      this.playGain.gain.value = this.prefs.muted ? 0 : 1.15;
      this.playGain.connect(this.ctx.destination);
    }
    if (this.ctx.state === "suspended") {
      try {
        await this.ctx.resume();
      } catch {
        /* resume will retry on user gesture */
      }
    }
    if (this.workletReady) return true;
    if (this.workletLoading) return this.workletLoading;

    this.workletLoading = (async () => {
      if (!this.ctx?.audioWorklet || typeof AudioWorkletNode === "undefined") {
        return false;
      }
      const blob = new Blob([VOICE_WORKLET_SOURCE], { type: "application/javascript" });
      const url = URL.createObjectURL(blob);
      try {
        await this.ctx.audioWorklet.addModule(url);
        if (this.disposed) return false;
        this.playNode = new AudioWorkletNode(this.ctx, "pb-voice-play", {
          numberOfInputs: 0,
          numberOfOutputs: 1,
          outputChannelCount: [1],
        });
        if (this.playGain) {
          this.playNode.connect(this.playGain);
        }
        this.workletReady = true;
        return true;
      } catch (err) {
        console.warn("[voice] AudioWorklet init failed, using fallback", err);
        return false;
      } finally {
        URL.revokeObjectURL(url);
      }
    })();

    return this.workletLoading;
  }

  private async ensureMicReady(): Promise<boolean> {
    if (this.disposed) return false;
    const engineOk = await this.ensureAudioEngine();
    if (!this.ctx) {
      this.showToast("Audio browser tidak tersedia");
      return false;
    }

    if (!this.micStream) {
      if (!navigator.mediaDevices?.getUserMedia) {
        this.showToast("Mikrofon tidak didukung di perangkat ini");
        return false;
      }
      if (!this.micRequestP) {
        this.micRequestP = navigator.mediaDevices
          .getUserMedia({
            audio: {
              echoCancellation: true,
              noiseSuppression: true,
              autoGainControl: true,
              channelCount: 1,
            },
          })
          .then((stream) => {
            if (this.disposed) {
              for (const t of stream.getTracks()) t.stop();
              return null;
            }
            this.micStream = stream;
            for (const t of stream.getAudioTracks()) {
              t.enabled = false;
            }
            return stream;
          })
          .catch((err: unknown) => {
            const name = (err as { name?: string })?.name ?? "";
            if (name === "NotAllowedError" || name === "PermissionDeniedError") {
              this.showToast("Izin mic ditolak — aktifkan izin mikrofon di HP/browser");
            } else if (name === "NotFoundError") {
              this.showToast("Mikrofon tidak ditemukan");
            } else {
              this.showToast("Gagal membuka mikrofon");
            }
            return null;
          })
          .finally(() => {
            this.micRequestP = null;
          });
      }
      const stream = await this.micRequestP;
      if (!stream || this.disposed) return false;
    }

    if (!this.capSource && this.ctx && this.micStream) {
      this.capSource = this.ctx.createMediaStreamSource(this.micStream);
      this.capSinkGain = this.ctx.createGain();
      this.capSinkGain.gain.value = 0;
      this.capSinkGain.connect(this.ctx.destination);

      if (engineOk && this.workletReady) {
        this.capNode = new AudioWorkletNode(this.ctx, "pb-voice-capture", {
          numberOfInputs: 1,
          numberOfOutputs: 1,
          outputChannelCount: [1],
        });
        this.capNode.port.onmessage = (ev: MessageEvent<{ pkt?: ArrayBuffer; level?: number }>) => {
          if (this.disposed || !this.talking) return;
          const d = ev.data;
          if (!d) return;
          if (typeof d.level === "number") {
            this.micLevel = Math.min(1, d.level * 3);
            this.emitChange(false);
          }
          if (d.pkt instanceof ArrayBuffer && this.ws?.readyState === WebSocket.OPEN && this.connected) {
            if (this.ws.bufferedAmount <= WS_MAX_BUFFERED_BYTES) {
              this.ws.send(d.pkt);
            }
          }
        };
        this.capSource.connect(this.capNode).connect(this.capSinkGain);
      } else {
        // Fallback for environments without AudioWorklet
        const proc = this.ctx.createScriptProcessor(1024, 1, 1);
        proc.onaudioprocess = (ev) => {
          if (!this.talking || this.disposed || !this.ctx || !this.connection) return;
          const ch = ev.inputBuffer.getChannelData(0);
          const step = VOICE_SAMPLE_RATE / this.ctx.sampleRate;
          let peak = 0;
          for (let i = 0; i < ch.length; i++) {
            const cur = ch[i];
            const abs = cur < 0 ? -cur : cur;
            if (abs > peak) peak = abs;
            this.fallbackPhase += step;
            if (this.fallbackPhase >= 1) {
              this.fallbackPhase -= 1;
              this.fallbackBuf[this.fallbackBufLen++] = (this.fallbackLastSample + cur) * 0.5;
              if (this.fallbackBufLen >= VOICE_FRAME_SAMPLES) {
                const pkt = encodeVoiceFrame(this.fallbackBuf, this.fallbackEncState, {
                  slot: this.connection.slot,
                  seq: this.seq++,
                  all: this.prefs.scope === "all",
                });
                this.fallbackBufLen = 0;
                if (this.ws?.readyState === WebSocket.OPEN && this.connected && this.ws.bufferedAmount <= WS_MAX_BUFFERED_BYTES) {
                  this.ws.send(pkt);
                }
              }
            }
            this.fallbackLastSample = cur;
          }
          this.micLevel = Math.min(1, peak * 3);
          this.emitChange(false);
        };
        this.fallbackProc = proc;
        this.capSource.connect(proc).connect(this.capSinkGain);
      }
    }

    return true;
  }

  private armCapture(): void {
    if (this.micStream) {
      for (const t of this.micStream.getAudioTracks()) t.enabled = true;
    }
    if (this.capNode && this.connection) {
      this.capNode.port.postMessage({
        cmd: "arm",
        active: true,
        slot: this.connection.slot,
        all: this.prefs.scope === "all",
        seq: this.seq,
      });
    } else {
      this.fallbackEncState = createAdpcmState();
      this.fallbackPhase = 0;
      this.fallbackBufLen = 0;
    }
  }

  private disarmCapture(): void {
    if (this.capNode) {
      this.capNode.port.postMessage({ cmd: "arm", active: false });
    }
    if (this.micStream) {
      for (const t of this.micStream.getAudioTracks()) t.enabled = false;
    }
  }

  private sendEndOfTalk(): void {
    if (!this.connection || !this.ws || this.ws.readyState !== WebSocket.OPEN || !this.connected) return;
    const pkt = encodeVoiceEndFrame(this.connection.slot, this.seq++, this.prefs.scope === "all");
    try {
      this.ws.send(pkt);
    } catch {
      /* ignore */
    }
  }

  private connectWS(): void {
    if (this.disposed || !this.connection?.signalTicket) return;
    if (this.ws && (this.ws.readyState === WebSocket.OPEN || this.ws.readyState === WebSocket.CONNECTING)) return;

    const info = this.connection;
    const url = resolveVoiceWsUrl(info);
    let ws: WebSocket;
    try {
      ws = new WebSocket(url);
    } catch {
      this.scheduleReconnect();
      return;
    }
    ws.binaryType = "arraybuffer";
    this.ws = ws;

    ws.onopen = () => {
      if (this.disposed || this.ws !== ws) return;
      ws.send(JSON.stringify({ t: "auth", ticket: info.signalTicket }));
    };

    ws.onmessage = (ev) => {
      if (this.disposed || this.ws !== ws) return;
      if (typeof ev.data === "string") {
        try {
          const msg = JSON.parse(ev.data) as { t?: string };
          if (msg.t === "ready") {
            this.connected = true;
            this.reconnectAttempt = 0;
            this.emitChange(true);
          }
        } catch {
          /* ignore */
        }
        return;
      }
      if (ev.data instanceof ArrayBuffer) {
        void this.handleIncomingBinary(ev.data);
      } else if (ev.data instanceof Blob) {
        void ev.data.arrayBuffer().then((buf) => {
          if (!this.disposed) void this.handleIncomingBinary(buf);
        });
      }
    };

    ws.onclose = (ev) => {
      if (this.ws !== ws) return;
      this.ws = null;
      this.connected = false;
      this.activeSpeakers.clear();
      this.emitChange(true);
      if (!this.disposed && ev.code !== 4001 && ev.code !== 4003 && ev.code !== 4005) {
        this.scheduleReconnect();
      }
    };

    ws.onerror = () => {
      /* onclose will schedule reconnect */
    };
  }

  private scheduleReconnect(): void {
    if (this.disposed || this.reconnectTimer !== null || !this.connection?.signalTicket) return;
    const delay = Math.min(8000, 1000 * Math.pow(2, this.reconnectAttempt));
    this.reconnectAttempt = Math.min(4, this.reconnectAttempt + 1);
    this.reconnectTimer = window.setTimeout(() => {
      this.reconnectTimer = null;
      this.connectWS();
    }, delay);
  }

  private async handleIncomingBinary(buf: ArrayBuffer): Promise<void> {
    if (this.prefs.muted || this.disposed) return;
    if (buf.byteLength < VOICE_HEADER_BYTES) return;
    const view = new Uint8Array(buf);
    const flags = view[0];
    if ((flags & VOICE_VERSION_MASK) !== VOICE_VERSION) return;

    const slot = view[1];
    if (this.connection && slot === this.connection.slot) return;

    const isEnd = (flags & VOICE_FLAG_END) !== 0;
    if (isEnd) {
      this.activeSpeakers.delete(slot);
      this.emitChange(true);
    } else if (this.connection) {
      const name = this.connection.resolveNick(slot) || `Slot ${slot + 1}`;
      const prev = this.activeSpeakers.get(slot);
      const isNew = !prev;
      this.activeSpeakers.set(slot, {
        slot,
        name,
        team: slot & 1,
        expiresAt: performance.now() + SPEAKER_HOLD_MS,
      });
      if (isNew) this.emitChange(true);
    }

    const ok = await this.ensureAudioEngine();
    if (!ok && !this.ctx) return;

    if (this.workletReady && this.playNode) {
      this.playNode.port.postMessage(buf, [buf]);
      return;
    }

    if (isEnd || !this.ctx || !this.playGain) return;
    const dec = decodeVoiceFrame(view);
    if (!dec || dec.samples.length === 0) return;

    const abuf = this.ctx.createBuffer(1, dec.samples.length, dec.sampleRate);
    abuf.copyToChannel(dec.samples as Float32Array<ArrayBuffer>, 0);
    const src = this.ctx.createBufferSource();
    src.buffer = abuf;
    src.connect(this.playGain);
    const now = this.ctx.currentTime;
    const prevAt = this.fallbackPlayAt.get(slot) ?? 0;
    const startAt = prevAt > now + 0.004 && prevAt < now + 0.25 ? prevAt : now + 0.03;
    src.start(startAt);
    this.fallbackPlayAt.set(slot, startAt + abuf.duration);
  }

  private pruneSpeakers(): void {
    if (this.activeSpeakers.size === 0) return;
    const now = performance.now();
    let removed = false;
    for (const [slot, entry] of this.activeSpeakers) {
      if (entry.expiresAt <= now) {
        this.activeSpeakers.delete(slot);
        removed = true;
      }
    }
    if (removed) {
      this.emitChange(true);
    }
  }

  private renderUi(): void {
    const st = this.getState();
    this.speakersEl.textContent = "";
    for (const sp of st.speakers) {
      const pill = document.createElement("div");
      const enemy = !sp.isLocal && this.connection && sp.team !== this.connection.localTeam;
      pill.className = `pbv-pill${enemy ? " pbv-enemy" : ""}`;

      const dot = document.createElement("span");
      dot.className = "pbv-dot";

      const txt = document.createElement("span");
      txt.textContent = sp.isLocal ? `${sp.name} (Kamu)` : sp.name;

      const tag = document.createElement("span");
      tag.className = "pbv-tag";
      tag.textContent = sp.isLocal ? (st.scope === "all" ? "ALL" : "TIM") : (enemy ? "ALL" : "TIM");

      pill.append(dot, txt, tag);
      this.speakersEl.appendChild(pill);
    }

    if (this.desktopPill && this.desktopTalkEl && this.desktopScopeBtn && this.desktopMuteBtn) {
      this.desktopPill.style.display = st.online ? "inline-flex" : "none";
      this.desktopPill.classList.toggle("pbv-talking", st.talking);
      this.desktopTalkEl.textContent = st.talking
        ? `Bicara (${st.scope === "all" ? "ALL" : "TIM"})`
        : "Tahan [C] Mic";
      this.desktopScopeBtn.textContent = st.scope === "all" ? "ALL" : "TIM";
      this.desktopScopeBtn.classList.toggle("pbv-all", st.scope === "all");
      this.desktopMuteBtn.textContent = st.muted ? "Mute" : "Suara";
      this.desktopMuteBtn.classList.toggle("pbv-muted", st.muted);
    }
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.touchTalking = false;
    this.keyTalking = false;
    this.talking = false;
    this.sendEndOfTalk();

    window.removeEventListener("blur", this.onWindowBlur);
    document.removeEventListener("visibilitychange", this.onVisibilityChange);

    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    if (this.expiryTimer !== null) {
      clearInterval(this.expiryTimer);
      this.expiryTimer = null;
    }
    window.clearTimeout(this.toastTimer);

    try {
      this.ws?.close(1000, "match disposed");
    } catch {
      /* ignore */
    }
    this.ws = null;

    if (this.capNode) {
      try { this.capNode.port.postMessage({ cmd: "arm", active: false }); } catch { /* ignore */ }
      try { this.capNode.disconnect(); } catch { /* ignore */ }
      this.capNode = null;
    }
    if (this.fallbackProc) {
      try { this.fallbackProc.disconnect(); } catch { /* ignore */ }
      this.fallbackProc.onaudioprocess = null;
      this.fallbackProc = null;
    }
    if (this.capSource) {
      try { this.capSource.disconnect(); } catch { /* ignore */ }
      this.capSource = null;
    }
    if (this.capSinkGain) {
      try { this.capSinkGain.disconnect(); } catch { /* ignore */ }
      this.capSinkGain = null;
    }
    if (this.playNode) {
      try { this.playNode.disconnect(); } catch { /* ignore */ }
      this.playNode = null;
    }
    if (this.playGain) {
      try { this.playGain.disconnect(); } catch { /* ignore */ }
      this.playGain = null;
    }
    if (this.micStream) {
      for (const t of this.micStream.getTracks()) t.stop();
      this.micStream = null;
    }
    if (this.ctx) {
      void this.ctx.close().catch(() => {});
      this.ctx = null;
    }

    this.activeSpeakers.clear();
    this.listeners.clear();
    this.root.remove();
    this.styleEl.remove();
  }
}
