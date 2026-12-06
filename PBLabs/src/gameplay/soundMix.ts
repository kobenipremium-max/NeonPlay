// Sound mix of the 2017 client (i3SoundDx.dll over FMOD Ex 4.08, Clients/PBKaybo/GameData/Apps/PB), shared by every
// game sound: per-clip volume / distance, the slider groups, the 3D attenuation and the voice limit.
// Addresses: i3SoundDx.dll (base 0x10000000), i3FrameworkDx.dll, PointBlank.exe 2017. Table: 
//
// * per clip: the i3GameResSound data of Sound.i3Pack Sound/*.RSC (pb-extract-tools export-sound-rsc.mjs -> data/soundRsc2017.json):
//   min / max distance, volume (3D) and listener volume (2D).
// * channel volume = type volume x main volume x clip volume / 1e6 (i3SoundPlayState::_calcCtxVolume 0x100155c0),
//   then Channel::setVolume(v * 0.01) (i3SoundPlayStateFMOD::SetVolume 0x10016a89): linear everywhere.
// * 2D (3D mode 0x1000000: the own 1PV shot, own steps, announcer, radio, UI) takes the listener volume, 3D the volume.
import * as THREE from "three";
import rsc from "../game/data/soundRsc2017.json" with { type: "json" };
import { isMobileDevice, onSettings, sfxGain } from "./settings.ts";

export interface SoundInfo {
  /** FMOD min distance (m): full volume inside it */
  min: number;
  /** past it the sound is muted (setMuteAtMaxDistance) */
  max: number;
  /** 0..100, 3D sounds */
  vol: number;
  /** 0..100, 2D sounds (played at the listener) */
  lvol: number;
}

/** i3SoundPlayInfo constructor (i3SoundDx 0x10013cb0): min 3, max 50, volume and listener volume 100 */
export const DEFAULT_INFO: SoundInfo = { min: 3, max: 50, vol: 100, lvol: 100 };
/** System::setSoftwareChannels(0x30) (0x1000eaff): the voices FMOD mixes. init(0xff, 0x82) (0x1000eb15) keeps up to
 *  255 channels, the rest virtual (silent) */
export const REAL_CHANNELS = 48;
/** FMOD_INIT_VOL0_BECOMES_VIRTUAL (init flags 0x82) + FMOD_ADVANCEDSETTINGS.vol0virtualvol 0.0125 (0x1000eb70):
 *  a channel quieter than this is virtual */
export const VIRTUAL_VOL = 0.0125;
/** set3DMinMaxDistance(min, 10000) (i3SoundPlayStateFMOD::Set3DParams 0x10015818): FMOD's own max is never reached,
 *  the list's max only mutes */
const FMOD_MAX_DISTANCE = 10000;

const table: Record<string, number[]> = rsc.files;

/** the list's data of a clip by name (no path, no .wav, any case), undefined when no list has it */
export function namedInfo(name: string | undefined): SoundInfo | undefined {
  const r = name ? table[name.toLowerCase()] : undefined;
  return r ? { min: r[0], max: r[1], vol: r[2], lvol: r[3] } : undefined;
}

/** the list's data of a clip file ("char/CH_Concrete_Left_1.wav"...);
 *  `fallback` for a clip no list names (the 3.123 packs' 000.wav ...) */
export function soundInfo(file: string | undefined, fallback: SoundInfo = DEFAULT_INFO): SoundInfo {
  const base = file?.split(/[\\/]/).pop()?.replace(/\.(wav|ogg)$/i, "");
  return namedInfo(base) ?? fallback;
}

/** FMOD needs min > 0; a list min of 0 keeps FMOD's default 1 m [INFERIDO] */
const minOf = (i: SoundInfo): number => (i.min > 0 ? i.min : 1);
/** isAudioable (0x10004580): audible while d^2 < max^2; a max of 0 never mutes (comiss 0, max -> audible) */
const muted = (i: SoundInfo, d: number): boolean => i.max > 0 && d >= i.max;

/** gain (0..1) of a 3D clip at distance d before the sliders: FMOD_3D_LOGROLLOFF (createSound mode 0x100852,
 *  i3SoundFMOD::Get3DSound 0x10010f0e) with no set3DSettings (rolloff scale 1) = min / d past min, 0 past max */
export function gain3D(info: SoundInfo, d: number): number {
  if (muted(info, d)) return 0;
  const min = minOf(info);
  return (info.vol / 100) * (d > min ? min / d : 1);
}

// ---- the "Efeitos sonoros" group ----------------------------------------------------------------------------------
// InitSound (exe 0x6d4410, called by the Option popup's apply 0x889180) sets i3SoundContext::SetTypeVolume (vtable +0x1c,
// i3SoundDx 0x10002130) of types 0x40000 and 0x20000 to (int)env+0xec (effects gauge, 0..100), 0 when its box (env+0xd8)
// is off, and type 0x10000 to env+0xe8 (BGM gauge, env+0xd4 box). Every clip of the lists is type 0x40000 (ctor style
// 0x1040000), so the effects gauge drives weapons, steps, voices, radio, announcer and UI alike; only the BGM stream is
// type 0x10000 (0x69a648). Web: one GainNode between every game sound and the speakers, live on every settings change.
let bus: GainNode | null = null, busCtx: BaseAudioContext | null = null;
export function effectsBus(ctx: BaseAudioContext = THREE.AudioContext.getContext()): GainNode {
  if (bus && busCtx === ctx) return bus;
  busCtx = ctx;
  const b = (bus = ctx.createGain());
  if (typeof (ctx as AudioContext).createDynamicsCompressor === "function") {
    const headroom = ctx.createGain();
    headroom.gain.value = 0.85;
    const limiter = (ctx as AudioContext).createDynamicsCompressor();
    limiter.threshold.value = -6;
    limiter.knee.value = 6;
    limiter.ratio.value = 12;
    limiter.attack.value = 0.002;
    limiter.release.value = 0.08;
    b.connect(headroom).connect(limiter).connect(ctx.destination);
  } else {
    b.connect(ctx.destination);
  }
  onSettings((s) => {
    if (bus !== b) return;
    try { b.gain.setTargetAtTime(sfxGain(s), ctx.currentTime, 0.01); } catch { b.gain.value = sfxGain(s); }
  });
  return b;
}

/** puts a three.js listener's output under the effects group (its own gain stays free for the flash duck) */
export function routeListener(listener: THREE.AudioListener): void {
  const g = listener.gain;
  try { g.disconnect(); } catch { /* not connected */ }
  g.connect(effectsBus(listener.context));
}

// ---- voice limit ----------------------------------------------------------------------------------------------------
interface Voice { aud: number; priority: number; stop: () => void }
const live = new Set<Voice>();
const fading = new Set<() => void>();
const FADE_SECONDS = 0.030;
const MAX_FADING = 8;
const MAX_BACKGROUND_VOICES = 16;

export const VOICE_PRIORITY = { background: 0, normal: 1, critical: 2 } as const;
let backgroundVoices = 0;

/**
 * Room for a new voice of audibility `aud` (its gain now). null = FMOD would make it virtual: under VIRTUAL_VOL, or the
 * 48 real channels all hold louder voices. Otherwise, at 48, the quietest voice gives its channel up. FMOD keeps a
 * virtual channel and brings it back when it gets louder; a one-shot is dropped instead [INFERIDO].
 */
export function claimVoice(aud: number, stop: () => void, priority: number = VOICE_PRIORITY.normal): Voice | null {
  if (!(aud >= VIRTUAL_VOL)) return null;
  const mobile = isMobileDevice();
  const maxChannels = mobile ? 20 : REAL_CHANNELS;
  const maxBg = mobile ? 6 : MAX_BACKGROUND_VOICES;
  const cappedBackground = priority === VOICE_PRIORITY.background && backgroundVoices >= maxBg;
  if (live.size >= maxChannels || cappedBackground) {
    let q: Voice | null = null;
    for (const v of live) {
      if (cappedBackground && v.priority !== VOICE_PRIORITY.background) continue;
      if (!q || v.priority < q.priority || (v.priority === q.priority && v.aud < q.aud)) q = v;
    }
    if (q && (q.priority > priority || (q.priority === priority && q.aud >= aud))) return null;
    if (q) { releaseVoice(q); q.stop(); }
  }
  const v = { aud, priority, stop };
  live.add(v);
  if (priority === VOICE_PRIORITY.background) backgroundVoices++;
  return v;
}
export function releaseVoice(v: Voice | null | undefined): void {
  if (v && live.delete(v) && v.priority === VOICE_PRIORITY.background) backgroundVoices--;
}
/** voices holding a real channel (smokes) */
export const liveVoices = (): number => live.size;

export interface PlayingOneShot {
  fadeOut(): void;
  stop(): void;
}

/** Owns active and fading clips for one sound producer, including cleanup on match exit. */
export class OneShotVoices {
  private active = new Set<PlayingOneShot>();
  private disposed = false;

  play(ctx: AudioContext, aud: number, priority: number, buffer: AudioBuffer,
    create: () => THREE.Audio<GainNode | PannerNode>, scene: THREE.Scene | null,
    previous?: PlayingOneShot, onEnd?: () => void): PlayingOneShot | null {
    if (this.disposed || ctx.state === "suspended" || ctx.state === "closed" || !(aud >= VIRTUAL_VOL)) return null;
    previous?.fadeOut();
    const voice = claimVoice(aud, () => playback.fadeOut(), priority);
    if (!voice) return null;
    const a = create();
    let ended = false;
    const end = () => {
      if (ended) return;
      ended = true;
      releaseVoice(voice);
      fading.delete(playback.stop);
      this.active.delete(playback);
      a.onEnded();
    };
    const cleanup = () => {
      a.isPlaying = false;
      a.source?.disconnect();
      if (a instanceof THREE.PositionalAudio) a.panner.disconnect();
      a.gain.disconnect();
      a.parent?.remove(a);
      onEnd?.();
    };
    const playback: PlayingOneShot = {
      fadeOut: () => {
        if (ended || fading.has(playback.stop)) return;
        releaseVoice(voice);
        const source = a.source;
        if (!source) { end(); return; }
        if (fading.size >= MAX_FADING) fading.values().next().value?.();
        fading.add(playback.stop);
        a.parent?.remove(a);
        const now = ctx.currentTime;
        a.gain.gain.cancelScheduledValues?.(now);
        if (typeof a.gain.gain.setValueAtTime === "function" && typeof a.gain.gain.linearRampToValueAtTime === "function") {
          a.gain.gain.setValueAtTime(a.gain.gain.value, now);
          a.gain.gain.linearRampToValueAtTime(0, now + FADE_SECONDS);
        } else {
          a.gain.gain.setTargetAtTime(0, now, FADE_SECONDS / 5);
        }
        source.stop(now + FADE_SECONDS);
      },
      stop: () => {
        if (ended) return;
        if (a.isPlaying) a.stop();
        end();
      },
    };
    this.active.add(playback);
    a.setBuffer(buffer);
    scene?.add(a);
    a.onEnded = cleanup;
    a.play();
    if (a.source) a.source.onended = end;
    if (scene) a.updateMatrixWorld(true);
    return playback;
  }

  dispose(): void {
    this.disposed = true;
    for (const playback of this.active) playback.stop();
  }
}

const _s = new THREE.Vector3(), _l = new THREE.Vector3();

/** distance from the listener to a world point (the listener's matrixWorld of the last render) */
export function listenerDistance(listener: THREE.AudioListener, p: THREE.Vector3): number {
  return _l.setFromMatrixPosition(listener.matrixWorld).distanceTo(p);
}

/**
 * THREE.PositionalAudio with the i3Sound distance rules: inverse rolloff from the clip's min distance with factor 1
 * (= FMOD log rolloff, scale 1, max 10000), silent past the clip's max distance, re-checked every frame while it plays
 * (i3SoundPlayStateFMOD::UpdateMuteState 0x10015a20 -> Mute).
 */
export class PbPositionalAudio extends THREE.PositionalAudio {
  private far = false;
  private level = 1;

  constructor(listener: THREE.AudioListener, readonly info: SoundInfo, scale = 1) {
    super(listener);
    this.panner.panningModel = "equalpower";
    this.setDistanceModel("inverse");
    this.setRolloffFactor(1);
    this.setRefDistance(minOf(info));
    this.setMaxDistance(FMOD_MAX_DISTANCE);
    this.level = (info.vol / 100) * scale;
    this.setVolume(this.level);
  }

  /** the clip gain while in range */
  setLevel(v: number): this {
    this.level = v;
    if (!this.far) this.setVolume(v);
    return this;
  }

  override updateMatrixWorld(force?: boolean): void {
    super.updateMatrixWorld(force);
    if (!(this.info.max > 0)) return;
    const far = muted(this.info, _s.setFromMatrixPosition(this.matrixWorld).distanceTo(_l.setFromMatrixPosition(this.listener.matrixWorld)));
    if (far === this.far) return;
    this.far = far;
    this.setVolume(far ? 0 : this.level);
  }
}

/** a 2D (listener) clip at its listener volume */
export function audio2D(listener: THREE.AudioListener, info: SoundInfo, scale = 1): THREE.Audio {
  const a = new THREE.Audio(listener);
  a.setVolume((info.lvol / 100) * scale);
  return a;
}
