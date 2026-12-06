import { strict as assert } from "node:assert";
import { test } from "node:test";
import { PbBattleNet } from "../battle.ts";
import { DedicatedTransport } from "../../p2p/dedicated.ts";
import { RtcGuestTransport } from "../../p2p/guest.ts";
import { selectedIcePair } from "../../p2p/ice.ts";
import type { GuestSignaling } from "../../p2p/signaling.ts";

test("guest sends the offer before a candidate gathered inside setLocalDescription", async () => {
  const order: string[] = [];
  class FakePeer {
    localDescription: { sdp: string } | null = null;
    onicecandidate?: (event: { candidate: { toJSON: () => RTCIceCandidateInit } }) => void;
    channels: { readyState: string; onopen?: () => void }[] = [];
    createDataChannel() {
      const channel = { readyState: "connecting" };
      this.channels.push(channel);
      return channel;
    }
    async createOffer() { return { sdp: "offer" }; }
    async setLocalDescription(offer: { sdp: string }) {
      this.localDescription = offer;
      this.onicecandidate?.({ candidate: { toJSON: () => ({ candidate: "early" }) } });
      setTimeout(() => {
        for (const channel of this.channels) {
          channel.readyState = "open";
          channel.onopen?.();
        }
      }, 0);
    }
    close() {}
  }

  const signaling: GuestSignaling = {
    hostReady: async () => {},
    onAnswer: null, onCandidate: null, onBye: null,
    offer: () => { order.push("offer"); },
    candidate: () => { order.push("candidate"); },
    bye: () => {},
    close: () => {},
  };
  const rtc = await RtcGuestTransport.connect(signaling, {}, {
    RTCPeerConnection: FakePeer as unknown as typeof RTCPeerConnection,
    timeoutMs: 500,
  });
  rtc.close();
  assert.deepEqual(order, ["offer", "candidate"]);
});

test("dedicated backpressure drops superseded movement frames and retains match events", () => {
  const frames: Uint8Array[] = [];
  const ws = {
    readyState: WebSocket.OPEN,
    bufferedAmount: 9000,
    send: (data: Uint8Array) => frames.push(data),
    close: () => {},
  };
  const transport = new DedicatedTransport(ws as unknown as WebSocket);
  transport.markReady(() => {});
  try {
    transport.send(Uint8Array.of(1), false);
    transport.send(Uint8Array.of(2), true);
    assert.deepEqual(frames, [Uint8Array.of(2)]);
  } finally {
    transport.close();
  }
});

test("ping follows the current ICE pair even when the old pair remains nominated", () => {
  const report = new Map<string, Record<string, unknown>>([
    ["transport", { type: "transport", selectedCandidatePairId: "current" }],
    ["current", { id: "current", type: "candidate-pair", state: "succeeded", currentRoundTripTime: .02 }],
    ["previous", { id: "previous", type: "candidate-pair", state: "succeeded", nominated: true, currentRoundTripTime: .4 }],
  ]);
  assert.equal(selectedIcePair(report as unknown as RTCStatsReport)?.currentRoundTripTime, .02);
});

test("a legacy p2p URL cannot override a server-issued dedicated match endpoint", (t) => {
  t.mock.method(globalThis, "fetch", async () => new Response("{}"));
  const previousLocation = Object.getOwnPropertyDescriptor(globalThis, "location");
  Object.defineProperty(globalThis, "location", {
    configurable: true, value: new URL("https://pb.example/?match=p2p"),
  });
  const battle = new PbBattleNet({
    session: { uniqueRoomId: 1, roomSeed: 2, slot: 0, accountId: 3, matchUrl: "wss://match.example" },
    roster: [], serverUrl: "wss://pb.example",
  });
  try {
    assert.equal(Reflect.get(battle, "useDedicated").call(battle), true);
  } finally {
    battle.dispose();
    if (previousLocation) Object.defineProperty(globalThis, "location", previousLocation);
    else Reflect.deleteProperty(globalThis, "location");
  }
});
