// Lightweight 4-bit IMA-ADPCM voice packet codec (16 kHz mono, 20 ms = 320 samples -> 170 B total).
// Designed for zero main-thread overhead and packet-loss resilience: every packet carries the
// predictor & step index snapshot right before its first sample, so lost packets never corrupt the stream.

export const VOICE_VERSION_MASK = 0xf0;
export const VOICE_VERSION = 0x10;
export const VOICE_FLAG_ALL = 0x01;
export const VOICE_FLAG_END = 0x02;
export const VOICE_HEADER_BYTES = 10;
export const VOICE_SAMPLE_RATE = 16000;
export const VOICE_FRAME_SAMPLES = 320; // 20 ms @ 16 kHz -> 160 B payload + 10 B header = 170 B (8.5 KB/s)

export interface ImaAdpcmState {
  predictor: number;
  index: number;
}

export const IMA_INDEX_TABLE = new Int8Array([
  -1, -1, -1, -1, 2, 4, 6, 8,
  -1, -1, -1, -1, 2, 4, 6, 8,
]);

export const IMA_STEP_TABLE = new Int16Array([
  7, 8, 9, 10, 11, 12, 13, 14, 16, 17,
  19, 21, 23, 25, 28, 31, 34, 37, 41, 45,
  50, 55, 60, 66, 73, 80, 88, 97, 107, 118,
  130, 143, 157, 173, 190, 209, 230, 253, 279, 307,
  337, 371, 408, 449, 494, 544, 598, 658, 724, 796,
  876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066,
  2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358,
  5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899,
  15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
]);

const EMPTY_F32 = new Float32Array(0);

export function createAdpcmState(): ImaAdpcmState {
  return { predictor: 0, index: 0 };
}

export function encodeVoiceFrame(
  samples: Float32Array,
  state: ImaAdpcmState,
  meta: { slot: number; seq: number; all: boolean }
): Uint8Array {
  const n = Math.min(samples.length, 480);
  const payloadBytes = (n + 1) >> 1;
  const pkt = new Uint8Array(VOICE_HEADER_BYTES + payloadBytes);
  const dv = new DataView(pkt.buffer, pkt.byteOffset, pkt.byteLength);

  let predictor = Math.max(-32768, Math.min(32767, state.predictor | 0));
  let index = Math.max(0, Math.min(88, state.index | 0));

  pkt[0] = VOICE_VERSION | (meta.all ? VOICE_FLAG_ALL : 0);
  pkt[1] = meta.slot & 0xff;
  dv.setUint16(2, meta.seq & 0xffff, true);
  dv.setInt16(4, predictor, true);
  pkt[6] = index & 0xff;
  pkt[7] = 1; // 1 = 16000 Hz
  dv.setUint16(8, n, true);

  for (let i = 0; i < n; i++) {
    const raw = Math.round(samples[i] * 32767);
    const pcm = raw > 32767 ? 32767 : raw < -32768 ? -32768 : raw;
    let diff = pcm - predictor;
    let code = 0;
    if (diff < 0) {
      code = 8;
      diff = -diff;
    }
    const step = IMA_STEP_TABLE[index];
    let tempStep = step;
    if (diff >= tempStep) {
      code |= 4;
      diff -= tempStep;
    }
    tempStep >>= 1;
    if (diff >= tempStep) {
      code |= 2;
      diff -= tempStep;
    }
    tempStep >>= 1;
    if (diff >= tempStep) {
      code |= 1;
    }

    let delta = step >> 3;
    if (code & 4) delta += step;
    if (code & 2) delta += step >> 1;
    if (code & 1) delta += step >> 2;
    predictor += (code & 8) ? -delta : delta;
    if (predictor > 32767) predictor = 32767;
    else if (predictor < -32768) predictor = -32768;

    index += IMA_INDEX_TABLE[code];
    if (index < 0) index = 0;
    else if (index > 88) index = 88;

    const byteIdx = VOICE_HEADER_BYTES + (i >> 1);
    if ((i & 1) === 0) {
      pkt[byteIdx] = code & 0x0f;
    } else {
      pkt[byteIdx] |= (code & 0x0f) << 4;
    }
  }

  state.predictor = predictor;
  state.index = index;
  return pkt;
}

export function encodeVoiceEndFrame(slot: number, seq: number, all: boolean): Uint8Array {
  const pkt = new Uint8Array(VOICE_HEADER_BYTES);
  const dv = new DataView(pkt.buffer);
  pkt[0] = VOICE_VERSION | VOICE_FLAG_END | (all ? VOICE_FLAG_ALL : 0);
  pkt[1] = slot & 0xff;
  dv.setUint16(2, seq & 0xffff, true);
  pkt[7] = 1;
  return pkt;
}

export interface DecodedVoiceFrame {
  slot: number;
  seq: number;
  all: boolean;
  end: boolean;
  sampleRate: number;
  samples: Float32Array;
}

export function decodeVoiceFrame(pkt: Uint8Array): DecodedVoiceFrame | null {
  if (pkt.byteLength < VOICE_HEADER_BYTES) return null;
  const flags = pkt[0];
  if ((flags & VOICE_VERSION_MASK) !== VOICE_VERSION) return null;

  const dv = new DataView(pkt.buffer, pkt.byteOffset, pkt.byteLength);
  const slot = pkt[1];
  const seq = dv.getUint16(2, true);
  const all = (flags & VOICE_FLAG_ALL) !== 0;
  const end = (flags & VOICE_FLAG_END) !== 0;
  const sampleRate = pkt[7] === 1 ? VOICE_SAMPLE_RATE : VOICE_SAMPLE_RATE;
  const sampleCount = dv.getUint16(8, true);

  if (end || sampleCount === 0) {
    return { slot, seq, all, end: true, sampleRate, samples: EMPTY_F32 };
  }

  const maxAvailableSamples = (pkt.byteLength - VOICE_HEADER_BYTES) * 2;
  const n = Math.min(sampleCount, maxAvailableSamples);
  if (n <= 0) {
    return { slot, seq, all, end: false, sampleRate, samples: EMPTY_F32 };
  }

  let predictor = dv.getInt16(4, true);
  let index = pkt[6];
  if (index < 0) index = 0;
  else if (index > 88) index = 88;

  const out = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    const b = pkt[VOICE_HEADER_BYTES + (i >> 1)];
    const code = (i & 1) === 0 ? (b & 0x0f) : ((b >> 4) & 0x0f);
    const step = IMA_STEP_TABLE[index];

    let delta = step >> 3;
    if (code & 4) delta += step;
    if (code & 2) delta += step >> 1;
    if (code & 1) delta += step >> 2;
    predictor += (code & 8) ? -delta : delta;
    if (predictor > 32767) predictor = 32767;
    else if (predictor < -32768) predictor = -32768;

    index += IMA_INDEX_TABLE[code];
    if (index < 0) index = 0;
    else if (index > 88) index = 88;

    out[i] = predictor / 32768;
  }

  return { slot, seq, all, end: false, sampleRate, samples: out };
}
