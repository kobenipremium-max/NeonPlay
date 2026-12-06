// Character sounds of the 2017 client (Sound_Character_*, Sound_voice_Man, Sound_Object_Helmet): footsteps, jump,
// land, hurt grunt, critical, death, helmet bounce. Real WAVs by name (pb-extract-tools export-charsfx2017.mjs ->
// public/assets/sfx/char/index.json). Other characters are 3D (located by ear), the local one 2D at the listener
// volume, both with the clip's list data (gameplay/soundMix.ts).
import * as THREE from "three";
import { DEFAULT_INFO, OneShotVoices, PbPositionalAudio, VOICE_PRIORITY, VIRTUAL_VOL, audio2D, gain3D, listenerDistance, namedInfo, type SoundInfo } from "../gameplay/soundMix";
import { jsonOnce } from "../jsonOnce";
import { loadClip } from "../audioUrl";
import { terrainSuffix } from "../weapons/terrainSound";

const BASE = "/assets/sfx";

const loader = new THREE.AudioLoader();
/** decoded clips by file, shared by every CharSfx and preloadCharSfx: one fetch + decode per file, also when the same
 * sound starts twice before its first decode ends */
const decoded = new Map<string, AudioBuffer>();
const loading = new Map<string, Promise<AudioBuffer | null>>();
function clip(rel: string): Promise<AudioBuffer | null> {
  let p = loading.get(rel);
  if (!p) {
    const q: Promise<AudioBuffer | null> = loadClip(loader, `${BASE}/${rel}`).then((b) => { decoded.set(rel, b); return b; }, () => {
      // a failed load must not silence the clip for the whole session: forget it so the next play retries
      setTimeout(() => { if (loading.get(rel) === q) loading.delete(rel); }, 2000);
      return null;
    });
    p = q;
    loading.set(rel, p);
  }
  return p;
}
const charIndex = (): Promise<Record<string, string>> =>
  jsonOnce<{ files?: Record<string, string> }>(`${BASE}/char/index.json`).then((j) => j.files ?? {}, () => ({}));

/** Match preload: the clips of the character events (footsteps / jump / land per terrain, hurt, critical, death, helmet);
 * not the UI, BGM and announcer files of the same index. */
export async function preloadCharSfx(): Promise<void> {
  const files = await charIndex();
  await Promise.all(Object.entries(files).filter(([k]) => /^(ch_(?!head_hit_|critical_)|mv_heart_beat|ob_helmet_|ob_beanie_)/.test(k)).map(([, rel]) => clip(rel)));
}

export class CharSfx {
  private files: Record<string, string> = {};
  private readonly voices = new OneShotVoices();

  constructor(private scene: THREE.Scene, private listener: THREE.AudioListener) {
    void charIndex().then((f) => { this.files = f; });
  }

  dispose(): void { this.voices.dispose(); }

  /**
   * One character clip with its Sound/Character.RSC / Voice.RSC / Object.RSC data (soundMix): `own` = the local
   * character, played 2D at the listener volume (CGameSoundManager::StartTerrainTypeSnd / StartCharacterActionSnd take
   * the caller's listener flag, 0x699c50: set3DMode 0x1000000), else 3D at `pos` (volume, min / max distance).
   * `scale`: a web factor on top [RECRIADO where a caller passes one].
   */
  private playAt(key: string, pos: THREE.Vector3, own = false, scale = 1, background = false, infoOverride?: Partial<SoundInfo>): void {
    const rel = this.files[key.toLowerCase()];
    if (!rel) return;
    const baseInfo = namedInfo(key) ?? DEFAULT_INFO;
    const info = infoOverride ? { ...baseInfo, ...infoOverride } : baseInfo;
    const audibility = (p: THREE.Vector3) => (own ? info.lvol / 100 : gain3D(info, listenerDistance(this.listener, p))) * scale;
    if (audibility(pos) < VIRTUAL_VOL) return;
    const p = pos.clone();
    const done = (buf: AudioBuffer) => {
      const priority = own ? VOICE_PRIORITY.critical : background ? VOICE_PRIORITY.background : VOICE_PRIORITY.normal;
      this.voices.play(this.listener.context, audibility(p), priority, buf, () => {
        if (own) return audio2D(this.listener, info, scale);
        const a = new PbPositionalAudio(this.listener, info, scale);
        a.position.copy(p);
        return a;
      }, own ? null : this.scene);
    };
    const buf = decoded.get(rel);
    if (buf) return done(buf);
    void clip(rel).then((b) => { if (b) done(b); });
  }

  /** one footstep (alternating left/right), CH_<Terrain>_Left/Right_1/2 (CGameCharaSoundContext::PlayFootStep 0x8230c0).
   *  `quiet` (crouched) = 0.42 of the clip [RECRIADO: the old 0.25 / 0.6 of the web steps]; remote steps have reduced radius & volume. */
  step(pos: THREE.Vector3, terrain: number, left: boolean, own = false, quiet = false): void {
    const t = terrainSuffix(terrain), side = left ? "Left" : "Right", n = 1 + (Math.random() < 0.5 ? 0 : 1);
    const key = `CH_${t}_${side}_${n}`;
    const baseScale = quiet ? 0.25 / 0.6 : 1;
    if (own) {
      this.playAt(key, pos, true, baseScale, false);
      return;
    }
    const base = namedInfo(key) ?? DEFAULT_INFO;
    this.playAt(key, pos, false, baseScale * 0.55, true, {
      min: Math.min(base.min, Math.max(0.8, base.min * 0.5)),
      max: Math.min(base.max > 0 ? base.max : 14, Math.max(8, (base.max || 28) * 0.45)),
    });
  }
  jump(pos: THREE.Vector3, terrain: number, own = false): void { this.playAt(`CH_${terrainSuffix(terrain)}_Jump`, pos, own); }
  land(pos: THREE.Vector3, terrain: number, own = false): void { this.playAt(`CH_${terrainSuffix(terrain)}_JumpEnd`, pos, own); }
  /** head-hit grunt disabled */
  hurt(_pos: THREE.Vector3, _head: boolean, _own = false): void {}
  /**
   * Low-HP heartbeat only (hurt/critical groan voice disabled).
   */
  ownHurt(pos: THREE.Vector3, _female: boolean, hpAfter: number, dealt: number): void {
    if (hpAfter <= 0 || dealt <= 0) return;
    if (hpAfter + dealt > 20 && hpAfter <= 20) this.playAt("MV_Heart_Beat", pos, true);
  }
  /** Death groan/voice disabled */
  death(_pos: THREE.Vector3, _fall = false, _female = false, _own = false): void {}
  /** HELMET PROTECTION: the bullet stopped by the helmet, OB_Helmet_Hit_Defence_1 (exe sound table 0xbb5b57) */
  helmetDefence(pos: THREE.Vector3): void { this.playAt("OB_Helmet_Hit_Defence_1", pos); }
  /** a helmet hit seen by someone else than the victim: OB_Helmet_Hit_Attack_1 (CEffectManager::AddEquipHitEffect 0x68ff30, sound idx 5, victim not local) */
  helmetAttack(pos: THREE.Vector3): void { this.playAt("OB_Helmet_Hit_Attack_1", pos); }
  helmetBounce(pos: THREE.Vector3, terrain: number): void { this.playAt(`OB_Helmet_Bound_${terrainSuffix(terrain, "helm")}`, pos); }
}
