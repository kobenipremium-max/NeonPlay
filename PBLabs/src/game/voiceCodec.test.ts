import assert from "node:assert/strict";
import test from "node:test";
import {
  VOICE_FLAG_ALL,
  VOICE_FLAG_END,
  VOICE_FRAME_SAMPLES,
  VOICE_HEADER_BYTES,
  VOICE_SAMPLE_RATE,
  createAdpcmState,
  decodeVoiceFrame,
  encodeVoiceEndFrame,
  encodeVoiceFrame,
} from "./voiceCodec.ts";

test("IMA-ADPCM voice frame encodes 320 samples into 170 bytes with clean SNR", () => {
  const state = createAdpcmState();
  const makeSine = (offset: number) => {
    const buf = new Float32Array(VOICE_FRAME_SAMPLES);
    for (let i = 0; i < buf.length; i++) {
      buf[i] = 0.45 * Math.sin((2 * Math.PI * 440 * (offset + i)) / VOICE_SAMPLE_RATE);
    }
    return buf;
  };
  const snr = (a: Float32Array, b: Float32Array) => {
    let sigPow = 0;
    let errPow = 0;
    for (let i = 0; i < a.length; i++) {
      const diff = a[i] - b[i];
      sigPow += a[i] * a[i];
      errPow += diff * diff;
    }
    return 10 * Math.log10(sigPow / Math.max(errPow, 1e-12));
  };

  const frame0 = makeSine(0);
  const pkt0 = encodeVoiceFrame(frame0, state, { slot: 3, seq: 42, all: true });
  assert.equal(pkt0.byteLength, VOICE_HEADER_BYTES + VOICE_FRAME_SAMPLES / 2);
  const dec0 = decodeVoiceFrame(pkt0);
  assert.ok(dec0);
  assert.equal(dec0.slot, 3);
  assert.equal(dec0.seq, 42);
  assert.equal(dec0.all, true);
  assert.equal(dec0.end, false);
  assert.equal(dec0.sampleRate, VOICE_SAMPLE_RATE);
  assert.equal(dec0.samples.length, VOICE_FRAME_SAMPLES);
  assert.ok(snr(frame0, dec0.samples) > 15, "cold-start SNR should exceed 15 dB");

  const frame1 = makeSine(VOICE_FRAME_SAMPLES);
  const pkt1 = encodeVoiceFrame(frame1, state, { slot: 3, seq: 43, all: true });
  const dec1 = decodeVoiceFrame(pkt1);
  assert.ok(dec1);
  const steadySnr = snr(frame1, dec1.samples);
  assert.ok(steadySnr > 28, `expected steady-state SNR > 28 dB, got ${steadySnr.toFixed(2)} dB`);
});

test("packet loss recovery: dropping middle packet preserves accurate decoding on next packet", () => {
  const state = createAdpcmState();
  const makeChunk = (offset: number) => {
    const buf = new Float32Array(VOICE_FRAME_SAMPLES);
    for (let i = 0; i < buf.length; i++) {
      buf[i] = 0.5 * Math.sin((2 * Math.PI * 300 * (offset + i)) / VOICE_SAMPLE_RATE);
    }
    return buf;
  };

  const chunk0 = makeChunk(0);
  const chunk1 = makeChunk(VOICE_FRAME_SAMPLES);
  const chunk2 = makeChunk(VOICE_FRAME_SAMPLES * 2);

  encodeVoiceFrame(chunk0, state, { slot: 1, seq: 1, all: false });
  encodeVoiceFrame(chunk1, state, { slot: 1, seq: 2, all: false }); // simulated lost packet
  const pkt2 = encodeVoiceFrame(chunk2, state, { slot: 1, seq: 3, all: false });

  // Decode packet 3 alone without seeing packet 1 or 2.
  const dec2 = decodeVoiceFrame(pkt2);
  assert.ok(dec2);
  assert.equal(dec2.all, false);
  assert.equal(dec2.seq, 3);
  assert.equal(dec2.samples.length, VOICE_FRAME_SAMPLES);

  let maxErr = 0;
  for (let i = 0; i < chunk2.length; i++) {
    maxErr = Math.max(maxErr, Math.abs(chunk2[i] - dec2.samples[i]));
  }
  assert.ok(maxErr < 0.12, `expected bounded decode error after packet loss, got ${maxErr}`);
});

test("end-of-talk frame serializes to 10 bytes with VOICE_FLAG_END", () => {
  const endPkt = encodeVoiceEndFrame(5, 99, false);
  assert.equal(endPkt.byteLength, VOICE_HEADER_BYTES);
  assert.ok((endPkt[0] & VOICE_FLAG_END) !== 0);
  assert.equal(endPkt[0] & VOICE_FLAG_ALL, 0);

  const decoded = decodeVoiceFrame(endPkt);
  assert.ok(decoded);
  assert.equal(decoded.end, true);
  assert.equal(decoded.slot, 5);
  assert.equal(decoded.seq, 99);
  assert.equal(decoded.samples.length, 0);
});
