// WebRTC DataChannel bridge for Pure Rust pb-client (WASM).
// Exposes window.__pbRtcBridge with negotiated channels:
//   id 0: "rel"   (ordered: true)
//   id 1: "unrel" (ordered: false, maxRetransmits: 0)
(function () {
  "use strict";

  const events = [];
  let pc = null;
  let dcRel = null;
  let dcUnrel = null;
  let rtcOpen = false;
  let activeKey = "";
  const pendingIce = [];

  function pushEvent(obj) {
    try {
      events.push(JSON.stringify(obj));
      if (events.length > 512) events.shift();
    } catch (_) {
      // ignore serialization failure
    }
  }

  function uint8ToBase64(bytes) {
    let bin = "";
    const chunk = 0x8000;
    for (let i = 0; i < bytes.length; i += chunk) {
      bin += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
    }
    return btoa(bin);
  }

  function isRtcReady() {
    return (
      rtcOpen &&
      dcRel &&
      dcRel.readyState === "open" &&
      dcUnrel &&
      dcUnrel.readyState === "open"
    );
  }

  function stop() {
    const wasOpen = rtcOpen;
    rtcOpen = false;
    activeKey = "";
    pendingIce.length = 0;
    try {
      if (dcRel) dcRel.close();
    } catch (_) {}
    try {
      if (dcUnrel) dcUnrel.close();
    } catch (_) {}
    try {
      if (pc) pc.close();
    } catch (_) {}
    dcRel = null;
    dcUnrel = null;
    pc = null;
    if (wasOpen) {
      pushEvent({ t: "rtc_close" });
    }
  }

  function handleChannelPayload(data) {
    if (typeof data === "string") {
      try {
        const msg = JSON.parse(data);
        if (msg && msg.t === "pong" && typeof msg.t0 === "number") {
          pushEvent({ t: "rtc_pong", t0: msg.t0, route: "UDP" });
        }
      } catch (_) {}
      return;
    }
    if (data instanceof ArrayBuffer) {
      pushEvent({ t: "rtc_data", data_b64: uint8ToBase64(new Uint8Array(data)) });
    } else if (data instanceof Blob) {
      void data.arrayBuffer().then((buf) => {
        pushEvent({ t: "rtc_data", data_b64: uint8ToBase64(new Uint8Array(buf)) });
      });
    }
  }

  async function start(sessionKey, iceServersJson) {
    stop();
    if (typeof window.RTCPeerConnection !== "function") return;
    try {
      const qs = new URLSearchParams(window.location.search || "");
      if (qs.get("ws") === "1") return;
    } catch (_) {}

    activeKey = String(sessionKey || "");
    const keySnapshot = activeKey;
    let iceServers = [];
    try {
      const parsed = JSON.parse(iceServersJson || "[]");
      if (Array.isArray(parsed)) iceServers = parsed;
    } catch (_) {}

    try {
      const conn = new RTCPeerConnection({ iceServers });
      pc = conn;
      dcRel = conn.createDataChannel("rel", { negotiated: true, id: 0, ordered: true });
      dcUnrel = conn.createDataChannel("unrel", {
        negotiated: true,
        id: 1,
        ordered: false,
        maxRetransmits: 0,
      });
      dcRel.binaryType = "arraybuffer";
      dcUnrel.binaryType = "arraybuffer";

      let relReady = false;
      let unrelReady = false;

      const maybeActivate = () => {
        if (activeKey !== keySnapshot || pc !== conn) return;
        if (relReady && unrelReady && !rtcOpen) {
          rtcOpen = true;
          pushEvent({ t: "rtc_open" });
        }
      };

      const onDrop = () => {
        if (activeKey === keySnapshot && pc === conn) {
          stop();
        }
      };

      const wireDc = (dc, isRel) => {
        dc.onopen = () => {
          if (isRel) relReady = true;
          else unrelReady = true;
          maybeActivate();
        };
        dc.onclose = onDrop;
        dc.onerror = onDrop;
        dc.onmessage = (ev) => handleChannelPayload(ev.data);
      };

      wireDc(dcRel, true);
      wireDc(dcUnrel, false);

      conn.onconnectionstatechange = () => {
        const st = conn.connectionState;
        if (st === "failed" || st === "disconnected" || st === "closed") {
          onDrop();
        }
      };

      conn.onicecandidate = (ev) => {
        if (ev.candidate && activeKey === keySnapshot && pc === conn) {
          pushEvent({ t: "rtc_ice", candidate: ev.candidate.toJSON() });
        }
      };

      const offer = await conn.createOffer();
      await conn.setLocalDescription(offer);
      if (offer.sdp && activeKey === keySnapshot && pc === conn) {
        pushEvent({ t: "rtc_offer", sdp: offer.sdp });
      }
    } catch (err) {
      console.warn("[pb-rtc] WebRTC upgrade unavailable:", err);
      stop();
    }
  }

  async function setRemoteAnswer(sdp) {
    if (!pc || !sdp) return;
    try {
      await pc.setRemoteDescription({ type: "answer", sdp: String(sdp) });
      while (pendingIce.length) {
        const cand = pendingIce.shift();
        await pc.addIceCandidate(cand).catch(() => {});
      }
    } catch (err) {
      console.warn("[pb-rtc] setRemoteAnswer failed:", err);
    }
  }

  async function addRemoteIce(candidateJson) {
    if (!pc || !candidateJson) return;
    try {
      const cand = JSON.parse(candidateJson);
      if (pc.remoteDescription) {
        await pc.addIceCandidate(cand).catch(() => {});
      } else {
        pendingIce.push(cand);
      }
    } catch (_) {}
  }

  function sendBytes(u8, reliable) {
    if (!isRtcReady()) return false;
    try {
      if (reliable) {
        dcRel.send(u8);
      } else {
        if (dcUnrel.bufferedAmount > 16384) return true;
        dcUnrel.send(u8);
      }
      return true;
    } catch (_) {
      stop();
      return false;
    }
  }

  function sendText(text) {
    if (!isRtcReady()) return false;
    try {
      dcUnrel.send(String(text));
      return true;
    } catch (_) {
      stop();
      return false;
    }
  }

  function drainEvents() {
    if (!events.length) return [];
    const copy = events.slice();
    events.length = 0;
    return copy;
  }

  window.__pbRtcBridge = {
    start,
    stop,
    setRemoteAnswer,
    addRemoteIce,
    sendBytes,
    sendText,
    drainEvents,
  };
})();
