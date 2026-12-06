// Dedicated Match Server WebSocket + WebRTC DataChannel (UDP) transport.
import type { MatchTransport } from "../net/matchTransport.ts";
import { setMatchPing } from "../net/pingMonitor.ts";
import type { MatchSession } from "../net/matchUdpLink.ts";
import type { RoomClient } from "../net/roomClient.ts";
import { iceConfig } from "./ice.ts";
import { signalRoomKey } from "./signaling.ts";

export interface DedicatedOptions {
  session: MatchSession;
  serverUrl: string;
  room: RoomClient | null;
  log?: (line: string) => void;
}

export interface DedicatedHandle {
  transport: MatchTransport;
  stop(): void;
}

function resolveMatchWsUrl(serverUrl: string, session: MatchSession, key: string): string {
  const baseRaw = (session.matchUrl || serverUrl || "").trim();
  let wsBase = baseRaw.replace(/^http:/i, "ws:").replace(/^https:/i, "wss:");
  try {
    const u = new URL(wsBase, typeof location !== "undefined" ? location.href : "http://127.0.0.1:8090");
    if (u.protocol === "http:") u.protocol = "ws:";
    if (u.protocol === "https:") u.protocol = "wss:";
    u.pathname = u.pathname.replace(/\/tcp\/?$/, "").replace(/\/+$/, "") + "/match";
    u.search = `room=${encodeURIComponent(key)}&slot=${encodeURIComponent(String(session.slot))}`;
    return u.toString();
  } catch {
    return `${wsBase.replace(/\/+$/, "")}/match?room=${encodeURIComponent(key)}&slot=${session.slot}`;
  }
}

export class DedicatedTransport implements MatchTransport {
  onopen: (() => void) | null = null;
  onmessage: ((data: Uint8Array, reliable: boolean) => void) | null = null;
  onclose: ((reason: string) => void) | null = null;
  onerror: ((err: Error) => void) | null = null;

  private readonly ws: WebSocket;
  private ready = false;
  private closed = false;
  private pingTimer: ReturnType<typeof setInterval> | null = null;
  private pc: RTCPeerConnection | null = null;
  private dcRel: RTCDataChannel | null = null;
  private dcUnrel: RTCDataChannel | null = null;
  private rtcOpen = false;

  constructor(ws: WebSocket) {
    this.ws = ws;
  }

  get isOpen(): boolean {
    return this.ready && !this.closed && (this.ws.readyState === WebSocket.OPEN || this.isRtcActive);
  }

  get isRtcActive(): boolean {
    return (
      this.rtcOpen &&
      !this.closed &&
      this.dcRel?.readyState === "open" &&
      this.dcUnrel?.readyState === "open"
    );
  }

  attachRtc(pc: RTCPeerConnection, dcRel: RTCDataChannel, dcUnrel: RTCDataChannel): void {
    if (this.closed) {
      try { pc.close(); } catch { /* ignore */ }
      return;
    }
    this.pc = pc;
    this.dcRel = dcRel;
    this.dcUnrel = dcUnrel;
    this.rtcOpen = true;
  }

  detachRtc(closePc = true): void {
    this.rtcOpen = false;
    const rel = this.dcRel;
    const unrel = this.dcUnrel;
    const pc = this.pc;
    this.dcRel = null;
    this.dcUnrel = null;
    this.pc = null;
    if (closePc) {
      try { rel?.close(); } catch { /* ignore */ }
      try { unrel?.close(); } catch { /* ignore */ }
      try { pc?.close(); } catch { /* ignore */ }
    }
  }

  sendRtcPing(payload: string): boolean {
    if (!this.isRtcActive) return false;
    try {
      this.dcUnrel!.send(payload);
      return true;
    } catch {
      this.detachRtc(true);
      return false;
    }
  }

  send(data: Uint8Array, reliable: boolean): void {
    if (!this.ready || this.closed) return;
    if (this.isRtcActive) {
      try {
        const b = data as Uint8Array<ArrayBuffer>;
        if (reliable) {
          this.dcRel!.send(b);
        } else if (this.dcUnrel!.bufferedAmount <= 4096) {
          this.dcUnrel!.send(b);
        }
        return;
      } catch {
        this.detachRtc(true);
      }
    }
    if (this.ws.readyState === WebSocket.OPEN) {
      // Position updates can be replaced by the next frame. Match events cannot.
      if (!reliable && this.ws.bufferedAmount > 8192) return;
      this.ws.send(data);
    }
  }

  markReady(sendPing: () => void): void {
    this.ready = true;
    sendPing();
    this.pingTimer = setInterval(sendPing, 2000);
    this.onopen?.();
  }

  dispatchMessage(data: Uint8Array): void {
    this.onmessage?.(data, true);
  }

  dispatchError(err: Error): void {
    this.onerror?.(err);
  }

  dispatchClose(reason: string): void {
    this.closed = true;
    this.detachRtc(true);
    if (this.pingTimer) clearInterval(this.pingTimer);
    this.pingTimer = null;
    setMatchPing(null, null);
    this.onclose?.(reason);
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    this.detachRtc(true);
    if (this.pingTimer) clearInterval(this.pingTimer);
    this.pingTimer = null;
    setMatchPing(null, null);
    try { this.ws.close(1000, "client close"); } catch { /* ignore */ }
  }
}

export function openDedicatedMatch(o: DedicatedOptions): Promise<DedicatedHandle> {
  const { session, room } = o;
  const key = signalRoomKey(session.uniqueRoomId, session.roomSeed);
  const url = resolveMatchWsUrl(o.serverUrl, session, key);
  const log = o.log ?? ((l: string) => console.log(`[match-ded] ${l}`));

  return new Promise((resolve, reject) => {
    const ws = new WebSocket(url);
    ws.binaryType = "arraybuffer";
    const transport = new DedicatedTransport(ws);
    let ready = false;
    const pingSamples: number[] = [];
    let activePc: RTCPeerConnection | null = null;
    const pendingRemoteIce: RTCIceCandidateInit[] = [];

    const authTimeout = setTimeout(() => {
      if (!ready) {
        try { ws.close(); } catch { /* ignore */ }
        reject(new Error("dedicated match: ready timeout"));
      }
    }, 8000);

    const recordPing = (rawRtt: number, route: "UDP" | "SRV") => {
      pingSamples.push(Math.max(1, rawRtt));
      if (pingSamples.length > 3) pingSamples.shift();
      const sorted = [...pingSamples].sort((a, b) => a - b);
      setMatchPing(sorted[Math.floor(sorted.length / 2)], route);
    };

    const sendPing = () => {
      if (!transport.isOpen) return;
      const msg = JSON.stringify({ t: "ping", t0: performance.now() });
      if (transport.sendRtcPing(msg)) return;
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(msg);
      }
    };

    const startRtcUpgrade = async (serverIce: RTCIceServer[]) => {
      try {
        if (typeof globalThis.RTCPeerConnection !== "function") return;
        const forceWs = typeof location !== "undefined" && new URLSearchParams(location.search).get("ws") === "1";
        if (forceWs) return;

        const pc = new RTCPeerConnection(iceConfig(serverIce));
        activePc = pc;
        const dcRel = pc.createDataChannel("rel", { negotiated: true, id: 0, ordered: true });
        const dcUnrel = pc.createDataChannel("unrel", { negotiated: true, id: 1, ordered: false, maxRetransmits: 0 });
        dcRel.binaryType = "arraybuffer";
        dcUnrel.binaryType = "arraybuffer";

        let relReady = false;
        let unrelReady = false;
        const maybeActivate = () => {
          if (!relReady || !unrelReady || transport.isRtcActive || activePc !== pc) return;
          transport.attachRtc(pc, dcRel, dcUnrel);
          pingSamples.length = 0;
          sendPing();
          log(`room ${key}: upgraded to WebRTC UDP DataChannels (slot ${session.slot})`);
        };
        const onDrop = () => {
          if (transport.isRtcActive) {
            transport.detachRtc(true);
            pingSamples.length = 0;
            log(`room ${key}: UDP DataChannel closed, continuing on WebSocket fallback`);
            sendPing();
          } else {
            try { pc.close(); } catch { /* ignore */ }
          }
        };

        const wireDc = (dc: RTCDataChannel, isRel: boolean) => {
          dc.onopen = () => {
            if (isRel) relReady = true;
            else unrelReady = true;
            maybeActivate();
          };
          dc.onclose = onDrop;
          dc.onerror = onDrop;
          dc.onmessage = (ev) => {
            if (typeof ev.data === "string") {
              try {
                const msg = JSON.parse(ev.data) as { t?: string; t0?: number };
                if (msg.t === "pong" && typeof msg.t0 === "number") {
                  recordPing(performance.now() - msg.t0, "UDP");
                }
              } catch { /* ignore */ }
              return;
            }
            if (ev.data instanceof ArrayBuffer) {
              transport.dispatchMessage(new Uint8Array(ev.data));
            } else if (ev.data instanceof Blob) {
              void ev.data.arrayBuffer().then((buf) => transport.dispatchMessage(new Uint8Array(buf)));
            }
          };
        };

        wireDc(dcRel, true);
        wireDc(dcUnrel, false);

        pc.onconnectionstatechange = () => {
          const st = pc.connectionState;
          if (st === "failed" || st === "disconnected" || st === "closed") {
            onDrop();
          }
        };
        pc.onicecandidate = (ev) => {
          if (ev.candidate && ws.readyState === WebSocket.OPEN) {
            ws.send(JSON.stringify({ t: "rtc_ice", candidate: ev.candidate.toJSON() }));
          }
        };

        const offer = await pc.createOffer();
        await pc.setLocalDescription(offer);
        if (ws.readyState === WebSocket.OPEN && offer.sdp) {
          ws.send(JSON.stringify({ t: "rtc_offer", sdp: offer.sdp }));
        }
      } catch (e) {
        log(`room ${key}: UDP upgrade skipped (${(e as Error).message})`);
      }
    };

    ws.onopen = () => {
      ws.send(JSON.stringify({ t: "auth", ticket: session.signalTicket ?? "" }));
    };

    ws.onerror = () => {
      const err = new Error("dedicated match WebSocket error");
      if (!ready) {
        clearTimeout(authTimeout);
        reject(err);
      } else {
        transport.dispatchError(err);
      }
    };

    ws.onclose = (ev) => {
      clearTimeout(authTimeout);
      const wasReady = ready;
      const reason = `${ev.code}${ev.reason ? ` ${ev.reason}` : ""}`;
      if (!wasReady) {
        transport.close();
        reject(new Error(`dedicated match closed before ready (${reason})`));
      } else {
        transport.dispatchClose(reason);
      }
    };

    ws.onmessage = (ev) => {
      if (typeof ev.data === "string") {
        try {
          const msg = JSON.parse(ev.data) as {
            t?: string;
            t0?: number;
            rtc?: boolean;
            iceServers?: RTCIceServer[];
            sdp?: string;
            candidate?: RTCIceCandidateInit;
            msg?: { t?: string; bar1?: number; bar2?: number; slotDamage?: number[] };
          };
          if (msg.t === "ready" && !ready) {
            ready = true;
            clearTimeout(authTimeout);
            log(`room ${key}: connected dedicated server (slot ${session.slot})`);
            resolve({
              transport,
              stop: () => transport.close(),
            });
            transport.markReady(sendPing);
            if (msg.rtc) {
              void startRtcUpgrade(msg.iceServers ?? []);
            }
          } else if (msg.t === "pong" && typeof msg.t0 === "number") {
            if (!transport.isRtcActive) {
              recordPing(performance.now() - msg.t0, "SRV");
            }
          } else if (msg.t === "rtc_answer" && msg.sdp && activePc) {
            const pc = activePc;
            void pc.setRemoteDescription({ type: "answer", sdp: msg.sdp }).then(async () => {
              while (pendingRemoteIce.length) {
                const c = pendingRemoteIce.shift()!;
                await pc.addIceCandidate(c).catch(() => {});
              }
            }).catch(() => {});
          } else if (msg.t === "rtc_ice" && msg.candidate && activePc) {
            if (activePc.remoteDescription) {
              void activePc.addIceCandidate(msg.candidate).catch(() => {});
            } else {
              pendingRemoteIce.push(msg.candidate);
            }
          } else if (msg.t === "gameSync" && msg.msg?.t === "sabotage" && room?.isLeader) {
            room.generatorInfo(msg.msg.bar1 ?? 0, msg.msg.bar2 ?? 0, msg.msg.slotDamage ?? []);
          }
        } catch { /* ignore */ }
        return;
      }
      if (ev.data instanceof ArrayBuffer) {
        transport.dispatchMessage(new Uint8Array(ev.data));
      } else if (ev.data instanceof Blob) {
        void ev.data.arrayBuffer().then((buf) => transport.dispatchMessage(new Uint8Array(buf)));
      }
    };
  });
}
