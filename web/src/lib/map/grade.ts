// How the finished map looks, by the game's tone: the light on models from the sky
// and the ground, and the colour grade laid over each frame. The map is drawn
// bright enough to go past white (fires, spells, glowing ground), so bright things
// bloom, and then this grade rolls those highlights off smoothly instead of
// clipping them, and sets the tone's saturation, contrast, tint and vignette.
//
// Bright and saturated for comedy and adventure; cooler for mystery; greyer, with
// a heavier vignette, for horror.

import * as THREE from "three";

type Rgb = [number, number, number];

export interface Grade {
  /// Brightness before the highlights are rolled off.
  exposure: number;
  /// Above 1, more colourful, the dullest colours most (vibrance); below 1, greyer.
  saturation: number;
  /// How much of an S-curve: deeper shadows and brighter highlights.
  contrast: number;
  /// Colour added to the shadows, and the highlights multiplied by.
  lift: Rgb;
  gain: Rgb;
  /// How dark the corners go.
  vignette: number;
  /// How strongly bright things glow.
  bloom: number;
  /// The light on models from above and from below (bounced off the ground).
  sky: Rgb;
  ground: Rgb;
}

const BASE: Grade = {
  exposure: 1.05,
  saturation: 1.25,
  contrast: 0.18,
  lift: [0.012, 0.008, 0],
  gain: [1.03, 1, 0.95],
  vignette: 0.25,
  bloom: 0.7,
  sky: [1, 0.96, 0.9],
  ground: [0.62, 0.52, 0.42],
};

const GRADES: Record<string, Partial<Grade>> = {
  comedy: { saturation: 1.38, contrast: 0.14, lift: [0.02, 0.014, 0], gain: [1.03, 1, 0.96], vignette: 0.14, sky: [1, 0.98, 0.92], ground: [0.7, 0.6, 0.45] },
  whimsical: { saturation: 1.42, contrast: 0.12, lift: [0.012, 0, 0.016], gain: [1.02, 0.98, 1.03], vignette: 0.14, bloom: 0.85, sky: [1, 0.94, 1], ground: [0.66, 0.55, 0.62] },
  adventure: { saturation: 1.3, contrast: 0.2 },
  intrigue: { exposure: 1, saturation: 1.1, contrast: 0.25, lift: [0.02, 0.008, 0], gain: [1.05, 0.97, 0.9], vignette: 0.32, sky: [1, 0.9, 0.8], ground: [0.6, 0.45, 0.35] },
  mystery: { exposure: 1, saturation: 1.05, contrast: 0.2, lift: [0, 0.01, 0.03], gain: [0.95, 0.99, 1.06], vignette: 0.34, sky: [0.82, 0.88, 1], ground: [0.45, 0.45, 0.55] },
  "dungeon crawl": { saturation: 1.2, contrast: 0.25, lift: [0.012, 0.006, 0], gain: [1.05, 0.98, 0.9], vignette: 0.36, bloom: 0.8, sky: [0.95, 0.88, 0.8], ground: [0.58, 0.46, 0.36] },
  survival: { exposure: 1, saturation: 1.05, contrast: 0.2, lift: [0, 0.01, 0.02], gain: [0.97, 1, 1.03], vignette: 0.3, sky: [0.88, 0.94, 1], ground: [0.5, 0.5, 0.48] },
  eerie: { exposure: 1, saturation: 0.86, contrast: 0.22, lift: [0, 0.02, 0.03], gain: [0.92, 1, 1.04], vignette: 0.42, bloom: 0.85, sky: [0.75, 0.85, 1], ground: [0.38, 0.45, 0.5] },
  horror: { exposure: 0.96, saturation: 0.72, contrast: 0.3, lift: [0.02, 0, 0], gain: [1, 0.92, 0.9], vignette: 0.48, bloom: 0.8, sky: [0.8, 0.9, 0.78], ground: [0.4, 0.36, 0.34] },
};

export function gradeFor(tone: string | null | undefined): Grade {
  return { ...BASE, ...(GRADES[tone ?? ""] ?? {}) };
}

/// The pass that finishes each frame: the highlights rolled off, then the grade,
/// with a little noise so dark gradients don't band. The backdrop behind the map
/// (where nothing was drawn, alpha 0) is left ungraded but for the vignette.
export const GRADE_SHADER = {
  uniforms: {
    tDiffuse: { value: null as THREE.Texture | null },
    uExposure: { value: BASE.exposure },
    uSaturation: { value: BASE.saturation },
    uContrast: { value: BASE.contrast },
    uLift: { value: new THREE.Vector3(...BASE.lift) },
    uGain: { value: new THREE.Vector3(...BASE.gain) },
    uVignette: { value: BASE.vignette },
  },
  vertexShader: /* glsl */ `
    varying vec2 vUv;
    void main() {
      vUv = uv;
      gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
    }`,
  fragmentShader: /* glsl */ `
    uniform sampler2D tDiffuse;
    uniform float uExposure;
    uniform float uSaturation;
    uniform float uContrast;
    uniform vec3 uLift;
    uniform vec3 uGain;
    uniform float uVignette;
    varying vec2 vUv;

    // Unchanged up to the knee, then eased towards white, never past it.
    vec3 shoulder(vec3 c) {
      const float knee = 0.78;
      vec3 over = max(c - knee, 0.0);
      return min(c, vec3(knee)) + (1.0 - knee) * (1.0 - exp(-over / (1.0 - knee)));
    }

    void main() {
      vec4 drawn = texture2D(tDiffuse, vUv);
      vec3 c = shoulder(drawn.rgb * uExposure);
      c = c * uGain + uLift * (1.0 - c);
      float luma = dot(c, vec3(0.2126, 0.7152, 0.0722));
      float chroma = max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b));
      // Less in the dark, so shadows and remembered ground keep their own cast.
      float boost = (uSaturation - 1.0) * (1.0 - chroma) * (uSaturation > 1.0 ? smoothstep(0.08, 0.4, luma) : 1.0);
      c = mix(vec3(luma), c, 1.0 + boost);
      c = clamp(c, 0.0, 1.0);
      c = mix(c, c * c * (3.0 - 2.0 * c), uContrast);
      // The backdrop (cleared with no alpha) stays the colour it was chosen.
      c = mix(clamp(drawn.rgb, 0.0, 1.0), c, clamp(drawn.a, 0.0, 1.0));
      vec2 off = vUv - 0.5;
      c *= 1.0 - uVignette * dot(off, off) * 2.0;
      c += (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 255.0;
      gl_FragColor = vec4(c, 1.0);
    }`,
};
