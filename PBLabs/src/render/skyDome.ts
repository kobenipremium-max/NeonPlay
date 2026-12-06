import * as THREE from "three";
import { isHdMode, isLiteMode, isMobileDevice } from "../gameplay/settings";
import { pbBrightnessUniform } from "./pbLighting";

/**
 * Lightweight procedural sky dome. The vertex shader pins every fragment to the far plane, so the dome can
 * never be sliced by camera.far (the old 420 radius vs far 300 cut a camera-following round hole in the sky).
 * The gradient, sun and clouds depend on the world-space direction only: the sky never swims with the camera.
 */
export function createProceduralSkyDome(fogRgb?: readonly number[] | null): THREE.Mesh {
  const zenith = new THREE.Color(0x1f5ea8);
  const midSky = new THREE.Color(0x5898d8);
  const horizon = new THREE.Color(0xcce2f5);
  const ground = new THREE.Color(0x56616e);

  if (fogRgb && fogRgb.length >= 3) {
    const fr = Math.min(1, Math.max(0, fogRgb[0] / 255));
    const fg = Math.min(1, Math.max(0, fogRgb[1] / 255));
    const fb = Math.min(1, Math.max(0, fogRgb[2] / 255));
    const luma = 0.2126 * fr + 0.7152 * fg + 0.0722 * fb;
    if (luma > 0.04) {
      const fogCol = new THREE.Color(fr, fg, fb);
      horizon.lerp(fogCol, 0.35);
      midSky.lerp(fogCol, 0.12);
      ground.lerp(fogCol, 0.35);
    }
  }

  const simpleSky = isLiteMode() || (isMobileDevice() && !isHdMode());
  const geom = new THREE.SphereGeometry(120, simpleSky ? 16 : 32, simpleSky ? 10 : 20);
  const mat = new THREE.ShaderMaterial({
    side: THREE.BackSide,
    depthWrite: false,
    depthTest: true,
    depthFunc: THREE.LessEqualDepth,
    fog: false,
    uniforms: {
      uZenith: { value: zenith },
      uMidSky: { value: midSky },
      uHorizon: { value: horizon },
      uGround: { value: ground },
      pbBrightness: pbBrightnessUniform,
    },
    vertexShader: /* glsl */ `
      varying vec3 vDir;
      void main() {
        vDir = normalize(position);
        vec4 clip = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        gl_Position = vec4(clip.xy, clip.w * 0.999999, clip.w);
      }
    `,
    fragmentShader: simpleSky
      ? /* glsl */ `
        precision mediump float;
        uniform vec3 uZenith;
        uniform vec3 uMidSky;
        uniform vec3 uHorizon;
        uniform vec3 uGround;
        uniform float pbBrightness;
        varying vec3 vDir;

        void main() {
          vec3 d = normalize(vDir);
          float y = clamp(d.y, -1.0, 1.0);
          vec3 col;
          if (y >= 0.0) {
            float t1 = smoothstep(0.0, 0.30, y);
            float t2 = smoothstep(0.20, 0.90, y);
            col = mix(uHorizon, uMidSky, t1);
            col = mix(col, uZenith, t2);
            vec3 sunDir = normalize(vec3(0.45, 0.42, -0.78));
            float s = max(dot(d, sunDir), 0.0);
            float s2 = s * s;
            float s4 = s2 * s2;
            float s16 = s4 * s4 * s4 * s4;
            col += vec3(1.0, 0.92, 0.75) * (s16 * 0.28 + s16 * s16 * 0.45);
          } else {
            col = mix(uHorizon, uGround, smoothstep(0.0, -0.35, y));
          }
          gl_FragColor = vec4(clamp(col * pbBrightness, 0.0, 1.0), 1.0);
        }
      `
      : /* glsl */ `
        precision mediump float;
        uniform vec3 uZenith;
        uniform vec3 uMidSky;
        uniform vec3 uHorizon;
        uniform vec3 uGround;
        uniform float pbBrightness;
        varying vec3 vDir;

        float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
        float vnoise(vec2 p) {
          vec2 i = floor(p), f = fract(p);
          f = f * f * (3.0 - 2.0 * f);
          return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x),
                     mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
        }

        void main() {
          vec3 d = normalize(vDir);
          float y = clamp(d.y, -1.0, 1.0);
          vec3 col;
          if (y >= 0.0) {
            float t1 = smoothstep(0.0, 0.30, y);
            float t2 = smoothstep(0.20, 0.90, y);
            col = mix(uHorizon, uMidSky, t1);
            col = mix(col, uZenith, t2);
            vec3 sunDir = normalize(vec3(0.45, 0.42, -0.78));
            float s = max(dot(d, sunDir), 0.0);
            col += vec3(1.0, 0.92, 0.75) * (pow(s, 24.0) * 0.30 + pow(s, 400.0) * 0.9);
            col += vec3(1.0, 0.9, 0.7) * pow(1.0 - y, 6.0) * 0.06;
            if (y > 0.05) {
              vec2 uv = d.xz / (y + 0.35) * 2.2;
              float n = vnoise(uv) * 0.65 + vnoise(uv * 2.3) * 0.35;
              float c = smoothstep(0.52, 0.78, n) * smoothstep(0.05, 0.28, y);
              col = mix(col, vec3(1.0), c * 0.55);
            }
          } else {
            col = mix(uHorizon, uGround, smoothstep(0.0, -0.35, y));
          }
          gl_FragColor = vec4(clamp(col * pbBrightness, 0.0, 1.0), 1.0);
        }
      `,
  });

  const mesh = new THREE.Mesh(geom, mat);
  mesh.name = "PbProceduralSkyDome";
  // Fill background pixels after opaque geometry has populated the depth buffer.
  mesh.renderOrder = 1000;
  mesh.frustumCulled = false;
  return mesh;
}
