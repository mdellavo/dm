// Draws the map with WebGL2: every tile, sprite, and effect is one instanced quad,
// read from a single atlas texture. Water, mountains, glows, and darkness aren't in
// the tile sheets, so the fragment shader draws them, in the sheets' own pixel
// grid so they sit alongside the sprites. Creatures glide between squares when a
// round moves them, fade in when they appear, and fade out when they go.
//
// Everything is lit by a light map (`lighting.ts`): the sky outdoors, darkness under
// a roof, and the party's lights and the place's fires and glows. Walls have a front
// face and shade the floor beside them, creatures breathe, a round's hits flash and
// shake, and particles (`particles.ts`) burst and drift. Newly seen ground fades in.

import { exploredCount } from "../fog";
import { colour } from "../look";
import type { Tileset, TileRef } from "../tileset";
import type { Entity, GameState } from "../types";
import { happenings, newArea, type Happening } from "./happenings";
import { LightMap, known } from "./lighting";
import { Particles } from "./particles";
import { projection, SPRITE, type Box, type Projection } from "./projection";

const VERTEX = `#version 300 es
layout(location = 0) in vec4 a_dest;   // x, y, w, h in squares
layout(location = 1) in vec4 a_src;    // u0, v0, u1, v1 in the atlas
layout(location = 2) in vec4 a_params; // effect, alpha, flags (1 grey, 2 unlit), seed
layout(location = 3) in vec4 a_colour;
layout(location = 4) in vec4 a_ground; // the square it's on, and how it's placed (MODE)
uniform vec4 u_view; // what's in view, in drawing units: x, y of the top left, then width, height
out vec2 v_uv;
out vec2 v_local;
out vec2 v_world;
flat out vec4 v_params;
flat out vec4 v_colour;
flat out vec4 v_ground;
void main() {
  vec2 corner = vec2(float(gl_VertexID == 1 || gl_VertexID == 2 || gl_VertexID == 4), float(gl_VertexID >= 2 && gl_VertexID != 3));
  vec2 position = a_dest.xy + corner * a_dest.zw;
  v_uv = mix(a_src.xy, a_src.zw, corner);
  v_local = corner;
  v_world = position;
  v_params = a_params;
  v_colour = a_colour;
  v_ground = a_ground;
  vec2 clip = (position - u_view.xy) / u_view.zw * 2.0 - 1.0;
  gl_Position = vec4(clip.x, -clip.y, 0.0, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision mediump float;
in vec2 v_uv;
in vec2 v_local;
in vec2 v_world;
flat in vec4 v_params;
flat in vec4 v_colour;
flat in vec4 v_ground;
uniform sampler2D u_atlas;
uniform sampler2D u_light;
uniform vec2 u_size;  // the map, in squares
uniform float u_time;
uniform vec3 u_water, u_ripple, u_rock, u_snow, u_rock_shade, u_dark, u_glow;
out vec4 colour;

float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }

// The light where this is drawn. Ground the party only remembers is a cold,
// dim memory of itself; ground they've never seen is dark.
vec3 lit(vec3 rgb, vec2 world) {
  vec4 light = texture(u_light, world / u_size);
  vec3 seen = rgb * light.rgb * 2.0;
  float memory = clamp((1.0 - light.a) * 2.0, 0.0, 1.0);
  float luma = dot(rgb, vec3(0.3, 0.59, 0.11));
  return mix(seen, luma * vec3(0.24, 0.26, 0.34), memory);
}

void main() {
  int effect = int(v_params.x + 0.5);
  float alpha = v_params.y;
  int flags = int(v_params.z + 0.5);
  int mode = int(v_ground.z + 0.5);
  // Where on the map this is, for its light, and where in its own square.
  vec2 world = v_world;
  vec2 local = v_local;
  if (mode == 1) {
    // A diamond on the ground: back to the square's own coordinates.
    vec2 square = vec2(v_local.x + v_local.y - 0.5, v_local.y - v_local.x + 0.5);
    if (effect != 0 && (min(square.x, square.y) < 0.0 || max(square.x, square.y) > 1.0)) discard;
    world = v_ground.xy + clamp(square, 0.0, 1.0);
    if (effect != 0) local = square;
  } else if (mode == 4) {
    // A block: each face is lit by the square it faces, as the inside of a wall
    // is dark. The top is lit from the front corner.
    vec2 facing = v_local.y < 0.5 ? vec2(0.6) : v_local.x < 0.5 ? vec2(0.0, 0.9) : vec2(0.9, 0.0);
    world = v_ground.xy + facing;
  } else if (mode >= 2) {
    world = v_ground.xy;
  }
  bool lying = mode == 3;
  // The square's own 16x16 pixel grid, so drawn ground matches the sprites.
  vec2 px = floor(local * 16.0);
  vec4 c;
  if (effect == 0) {                 // a sprite
    c = texture(u_atlas, v_uv);
    if ((flags & 1) != 0) {
      float luma = dot(c.rgb, vec3(0.3, 0.6, 0.1)) * 0.7;
      c.rgb = vec3(luma);
    }
    c.rgb = mix(c.rgb, v_colour.rgb, v_colour.a); // a hit's flash
  } else if (effect == 1) {          // water, with ripples drifting along
    c = vec4(u_water, 1.0);
    float drift = floor(mod(u_time * 2.0 + v_params.w * 7.0, 16.0));
    for (int i = 0; i < 2; i++) {
      float row = i == 0 ? 5.0 : 11.0;
      float start = mod((i == 0 ? 2.0 : 8.0) + drift * (i == 0 ? 1.0 : -1.0), 16.0);
      float along = mod(px.x - start + 16.0, 16.0);
      if (px.y == row && along < 5.0) c.rgb = u_ripple;
    }
    c.rgb += 0.03 * sin(u_time * 1.3 + world.x * 0.9 + world.y * 1.7);
  } else if (effect == 2) {          // a mountain: a snow-capped peak on rock
    c = vec4(u_rock, 1.0);
    float row = px.y - 4.0;
    if (row >= 0.0 && row < 7.0 && abs(px.x + 0.5 - 8.0) <= row + 0.5) {
      c.rgb = row < 2.5 ? u_snow : u_rock_shade;
    }
  } else if (effect == 3) {          // a glowing spot, breathing
    float pulse = 0.5 + 0.5 * sin(u_time * 2.4 + v_params.w * 6.28);
    float d = length(local - 0.5);
    float core = smoothstep(0.17, 0.12, d);
    float halo = smoothstep(0.32 + 0.08 * pulse, 0.05, d);
    c = vec4(mix(u_glow, vec3(1.0, 0.98, 0.86), core), max(core, halo * (0.55 + 0.35 * pulse)));
  } else if (effect == 4) {          // darkness, with a faint shifting murk
    float n = hash(px + floor(u_time * 0.7) + world * 3.1);
    c = vec4(u_dark + n * 0.025, 1.0);
  } else if (effect == 5 || effect == 6 || effect == 7) { // tokens: circle, diamond, square
    vec2 p = local - 0.5;
    float d = effect == 5 ? length(p) : effect == 6 ? (abs(p.x) + abs(p.y)) * 0.75 : max(abs(p.x), abs(p.y)) * 1.15;
    float r = 0.36;
    if (d > r + 0.06) discard;
    c = d > r ? vec4(0.0, 0.0, 0.0, 0.6) : v_colour;
  } else if (effect == 8) {          // a ring under a player, in their colour
    // Lying flat on a diamond it's a plain circle; top-down, an ellipse at the feet.
    vec2 p = lying ? local - 0.5 : (local - vec2(0.5, 0.86)) * vec2(1.0, 3.0);
    float d = length(p);
    if (d > (lying ? 0.47 : 0.42) || d < (lying ? 0.37 : 0.3)) discard;
    c = v_colour;
  } else if (effect == 9) {          // the pulsing ring that marks you
    float pulse = 0.5 + 0.5 * sin(u_time * 3.0);
    float d = length(local - 0.5);
    float r = 0.44 + 0.03 * pulse;
    if (abs(d - r) > 0.035) discard;
    c = vec4(1.0, 1.0, 1.0, 0.55 + 0.4 * pulse);
  } else if (effect == 10) {         // a soft shadow under creatures
    vec2 p = lying ? (local - 0.5) * 1.3 : (local - vec2(0.5, 0.88)) * vec2(1.0, 3.2);
    float d = length(p);
    c = vec4(0.0, 0.0, 0.0, (lying ? 0.45 : 0.32) * smoothstep(0.42, 0.1, d));
  } else if (effect == 11) {         // a particle: dot, streak, mist, or sparkle
    vec2 p = local - 0.5;
    int shape = int(v_params.w + 0.5);
    float a;
    if (shape == 1) a = smoothstep(0.1, 0.0, abs(p.x + p.y * 0.18)) * smoothstep(0.5, 0.2, abs(p.y));
    else if (shape == 2) a = smoothstep(0.5, 0.0, length(p));
    else if (shape == 3) a = max(smoothstep(0.09, 0.0, abs(p.x)) * smoothstep(0.5, 0.0, abs(p.y)), smoothstep(0.09, 0.0, abs(p.y)) * smoothstep(0.5, 0.0, abs(p.x))) + smoothstep(0.16, 0.0, length(p));
    else a = smoothstep(0.5, 0.2, length(p));
    c = vec4(v_colour.rgb, v_colour.a * min(a, 1.0));
  } else if (effect == 12) {         // a wall's front face, and the light on its top edge
    float face = v_colour.x > 0.5 && px.y >= 11.0 ? 0.42 + (px.y - 11.0) * 0.05 : 0.0;
    float edge = v_colour.y > 0.5 && px.y == 0.0 ? 1.0 : 0.0;
    c = edge > 0.0 ? vec4(1.0, 1.0, 1.0, 0.13) : vec4(0.0, 0.0, 0.0, face);
  } else {                           // shade on the floor beside walls: north, east, south, west
    float n = v_colour.x * (1.0 - smoothstep(0.0, 6.0, px.y)) * 0.42;
    float e = v_colour.y * (1.0 - smoothstep(0.0, 3.0, 15.0 - px.x)) * 0.22;
    float s = v_colour.z * (1.0 - smoothstep(0.0, 2.0, 15.0 - px.y)) * 0.16;
    float w = v_colour.w * (1.0 - smoothstep(0.0, 3.0, px.x)) * 0.22;
    c = vec4(0.0, 0.0, 0.0, max(max(n, e), max(s, w)));
  }
  if ((flags & 2) == 0) c.rgb = lit(c.rgb, world);
  colour = vec4(c.rgb, c.a * alpha);
  if (colour.a <= 0.003) discard;
  colour.rgb *= colour.a;
}`;

const EFFECT = { sprite: 0, water: 1, mountain: 2, glow: 3, dark: 4, circle: 5, diamond: 6, square: 7, ring: 8, me: 9, shadow: 10, particle: 11, face: 12, shade: 13 } as const;
const GREY = 1;
const UNLIT = 2;
/// What blocks light and casts shade: walls (and doors, which sit in them).
const WALLS = new Set(["#", "+"]);
/// How much a tree or wall in front of something on the map fades: to 35% at most.
const SEE_THROUGH = 0.65;
/// How long a hit flashes and shakes, and newly seen ground takes to fade in.
const HIT_MS = 420;
const REVEAL_MS = 700;
const FLOATS = 20;
/// How a quad is placed, for its light: by where it's drawn (top-down), as a diamond
/// on the ground, standing on a square, lying flat on one, or as a block on one.
const MODE = { drawn: 0, diamond: 1, standing: 2, flat: 3, block: 4 } as const;
/// Matches the CSS transition on the labels over the map.
export const TWEEN_MS = 650;
const FADE_MS = 400;
/// Isometric: how far a particle moves on the screen for a square of its own motion.
const ISO_MOTION = 0.5;

interface Shown {
  entity: Entity;
  from: { x: number; y: number };
  to: { x: number; y: number };
  moved: number;
  /// When it appeared, or when it was removed and started to fade.
  born: number;
  gone: number | null;
  /// When it was last hurt or healed, for the flash.
  hit?: { at: number; colour: number[]; shake: boolean };
  /// Sets its breathing apart from the others'.
  seed: number;
}

export class MapRenderer {
  #gl: WebGL2RenderingContext;
  #program!: WebGLProgram;
  #buffer!: WebGLBuffer;
  #texture!: WebGLTexture;
  #uniforms: Record<string, WebGLUniformLocation | null> = {};
  #data = new Float32Array(0);
  #state: GameState | null = null;
  #me = "";
  #shown = new Map<string, Shown>();
  #frame = 0;
  #start = performance.now();
  #still: boolean;
  #visible = true;
  /// What's in view, in drawing units, or null for the whole map.
  #view: { x: number; y: number; width: number; height: number } | null = null;
  /// Where the map's squares are drawn (`projection.ts`).
  #projection: Projection | null = null;
  #tone: string | null = null;
  #lightTexture!: WebGLTexture;
  #lightMap: LightMap | null = null;
  /// The light texture's size on the GPU, to know when it must be made again.
  #lightSize = "";
  #lightDrawn = -1;
  #particles = new Particles();
  #lastFrame = 0;
  /// When each square first came into sight, for its fade from the dark.
  #revealed = new Map<number, number>();

  constructor(
    readonly canvas: HTMLCanvasElement,
    private tileset: Tileset,
  ) {
    const gl = canvas.getContext("webgl2", { premultipliedAlpha: true, antialias: false, alpha: true });
    if (!gl) throw new Error("WebGL2 isn't available");
    this.#gl = gl;
    this.#still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    this.#setup();
  }

  #setup() {
    const gl = this.#gl;
    const compile = (type: number, source: string) => {
      const shader = gl.createShader(type)!;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "shader failed");
      return shader;
    };
    const program = gl.createProgram()!;
    gl.attachShader(program, compile(gl.VERTEX_SHADER, VERTEX));
    gl.attachShader(program, compile(gl.FRAGMENT_SHADER, FRAGMENT));
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? "link failed");
    this.#program = program;
    for (const name of ["u_view", "u_atlas", "u_light", "u_size", "u_time", "u_water", "u_ripple", "u_rock", "u_snow", "u_rock_shade", "u_dark", "u_glow"]) {
      this.#uniforms[name] = gl.getUniformLocation(program, name);
    }

    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    this.#buffer = gl.createBuffer()!;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#buffer);
    for (let i = 0; i < 5; i++) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 4, gl.FLOAT, false, FLOATS * 4, i * 16);
      gl.vertexAttribDivisor(i, 1);
    }

    this.#texture = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, this.#texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, this.tileset.atlas);
    // Isometric art is drawn smaller than its pixels until zoomed in, so it's
    // smoothed on the way down; magnified, it stays crisp.
    if (this.tileset.iso) gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, this.tileset.iso ? gl.LINEAR_MIPMAP_LINEAR : gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);

    // The light map, smoothed between texels so light spreads softly.
    this.#lightTexture = gl.createTexture()!;
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.#lightTexture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.activeTexture(gl.TEXTURE0);
    this.#lightSize = "";
    this.#lightDrawn = -1;

    gl.useProgram(program);
    gl.uniform1i(this.#uniforms.u_atlas!, 0);
    gl.uniform1i(this.#uniforms.u_light!, 1);
    for (const [key, hex] of Object.entries(this.tileset.manifest.palette)) {
      const location = this.#uniforms[`u_${key}`];
      if (location) gl.uniform3fv(location, rgb(hex));
    }
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  /// Shows a new state of the world, moving what moved, in a game of `tone`.
  update(state: GameState, me: string, tone: string | null = null) {
    const now = performance.now();
    const before = this.#state;
    const changed = before !== state || tone !== this.#tone;
    // A new area isn't a move: everything appears where it now is.
    const resized = before !== null && newArea(before, state);
    const first = before === null;
    this.#state = state;
    this.#me = me;
    this.#tone = tone;
    this.#projection = projection(this.tileset.manifest, state.width, state.height);
    if (changed) {
      this.#lightMap = new LightMap(state, tone);
      this.#lightDrawn = -1;
      this.#particles.place(state, tone);
      this.#noteRevealed(before, state, now, first || resized);
      if (!this.#still && before !== state) for (const happening of happenings(before, state)) this.#happen(happening, now);
    }
    const seen = new Set<string>();
    for (const entity of state.entities) {
      seen.add(entity.id);
      const shown = this.#shown.get(entity.id);
      const at = { x: entity.x, y: entity.y };
      if (!shown || shown.gone !== null) {
        this.#shown.set(entity.id, { entity, from: at, to: at, moved: 0, born: first || this.#still ? 0 : now, gone: null, seed: Math.random() * 10, hit: shown?.hit });
        continue;
      }
      const current = this.#position(shown, now);
      const jump = resized || this.#still;
      shown.entity = entity;
      shown.from = jump ? at : current;
      shown.to = at;
      shown.moved = now;
    }
    for (const [id, shown] of this.#shown) {
      if (!seen.has(id) && shown.gone === null) {
        if (this.#still) this.#shown.delete(id);
        else shown.gone = now;
      }
    }
    for (const [id, hit] of this.#pendingHits) {
      const shown = this.#shown.get(id);
      if (shown) shown.hit = hit;
    }
    this.#pendingHits.clear();
    this.#resize();
    this.#loop();
  }

  /// A round's happening: a burst, and a flash and shake for hits and heals.
  #happen(happening: Happening, now: number) {
    this.#particles.burst(happening, now);
    const shown = this.#shown.get(happening.entity.id);
    if (happening.kind === "hurt") {
      const hit = { at: now, colour: [1, 0.2, 0.15, 0.75], shake: true };
      if (shown) shown.hit = hit;
      else this.#pendingHits.set(happening.entity.id, hit);
    }
    if (happening.kind === "healed") {
      const hit = { at: now, colour: [0.5, 1, 0.55, 0.5], shake: false };
      if (shown) shown.hit = hit;
      else this.#pendingHits.set(happening.entity.id, hit);
    }
  }
  #pendingHits = new Map<string, NonNullable<Shown["hit"]>>();

  /// Notes the squares that have just come into sight, to fade them in. A new map
  /// fades in whole; the first look doesn't fade at all.
  #noteRevealed(before: GameState | null, state: GameState, now: number, fresh: boolean) {
    if (this.#still || !state.explored?.length) return;
    if (fresh) this.#revealed.clear();
    if (before === null) return;
    const wasKnown = (x: number, y: number) => !fresh && before.explored?.length && exploredCount(before) > 0 && known(before, x, y) > 0;
    for (let y = 0; y < state.height; y++) {
      for (let x = 0; x < state.width; x++) {
        if (known(state, x, y) > 0 && !wasKnown(x, y)) this.#revealed.set(y * state.width + x, now);
      }
    }
  }

  #position(shown: Shown, now: number) {
    const t = Math.min(1, (now - shown.moved) / TWEEN_MS);
    const eased = t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
    return { x: shown.from.x + (shown.to.x - shown.from.x) * eased, y: shown.from.y + (shown.to.y - shown.from.y) * eased };
  }

  #resize() {
    const drawing = this.#projection;
    if (!drawing) return;
    const width = this.canvas.clientWidth;
    const scale = devicePixelRatio || 1;
    const pixels = Math.max(1, Math.round(width * scale));
    const height = Math.max(1, Math.round((pixels * drawing.height) / drawing.width));
    if (this.canvas.width !== pixels || this.canvas.height !== height) {
      this.canvas.width = pixels;
      this.canvas.height = height;
    }
  }

  /// Draws only part of the map, zoomed in: from (x, y), `width` across and `height`
  /// down, in drawing units. Null draws all of it.
  setView(view: { x: number; y: number; width: number; height: number } | null) {
    this.#view = view;
    this.#loop();
  }

  /// Whether the map is on screen; off screen, it stops drawing.
  set visible(visible: boolean) {
    this.#visible = visible;
    if (visible) this.#loop();
  }

  #loop() {
    if (this.#frame || !this.#visible) return;
    let last = 0;
    const tick = (time: number) => {
      this.#frame = 0;
      if (!this.#visible || document.hidden) return;
      // About 30 frames a second is plenty for water and glows.
      if (time - last >= 32 || last === 0) {
        last = time;
        this.#draw(time);
      }
      if (!this.#still || this.#animating(time)) this.#frame = requestAnimationFrame(tick);
    };
    this.#frame = requestAnimationFrame(tick);
  }

  #animating(now: number): boolean {
    for (const shown of this.#shown.values()) {
      if (now - shown.moved < TWEEN_MS || now - shown.born < FADE_MS || shown.gone !== null) return true;
    }
    return false;
  }

  #draw(now: number) {
    const state = this.#state;
    const drawing = this.#projection;
    const gl = this.#gl;
    if (!state || !drawing || gl.isContextLost()) return;
    this.#resize();
    const iso = drawing.iso;
    const quads: number[] = [];
    const atlas = this.tileset.atlas;
    // Smoothed isometric art reads half a pixel past a tile's edge; its sheets leave gaps.
    const inset = iso ? 0.5 : 0.01;
    type Options = { tile?: TileRef; index?: number; alpha?: number; grey?: boolean; unlit?: boolean; seed?: number; colour?: number[]; ground?: [number, number, number] };
    const push = (x: number, y: number, w: number, h: number, effect: number, options: Options = {}) => {
      let src = [0, 0, 0, 0];
      if (options.tile) {
        const r = this.tileset.rect(options.tile, options.index);
        src = [(r.x + inset) / atlas.width, (r.y + inset) / atlas.height, (r.x + r.w - inset) / atlas.width, (r.y + r.h - inset) / atlas.height];
      }
      const flags = (options.grey ? GREY : 0) | (options.unlit ? UNLIT : 0);
      // A sprite's colour is a flash over it, none unless it's hit.
      const fallback = effect === EFFECT.sprite ? [0, 0, 0, 0] : [1, 1, 1, 1];
      quads.push(x, y, w, h, ...src, effect, options.alpha ?? 1, flags, options.seed ?? 0, ...(options.colour ?? fallback), ...(options.ground ?? [0, 0, MODE.drawn]), 0);
    };
    const pushBox = (box: Box, effect: number, options: Options = {}) => push(box.x, box.y, box.w, box.h, effect, options);
    const tileAt = (x: number, y: number) => state.rows[y]?.[x] ?? " ";
    const seconds = this.#still ? 0 : (now - this.#start) / 1000;
    // One of the art's pixels, in drawing units, for bobbing and shaking.
    const pixel = 1 / this.tileset.size;
    // A tile's size in drawing units.
    const sizeOf = (tile: TileRef) => {
      const { w, h } = this.tileset.tileSize(this.tileset.manifest.sheets[tile.sheet]!);
      const scale = tile.scale ?? 1;
      return { w: (w / this.tileset.size) * scale, h: (h / this.tileset.size) * scale };
    };
    // Isometric: what stands up is drawn back to front, once the ground is down.
    // Trees and walls (`hides`) fade where they stand in front of what's on the map
    // (`seen`): creatures, items, and places with a picture.
    const standing: { depth: number; draw: (alpha: number) => void; box?: Box; hides?: boolean; seen?: boolean }[] = [];
    // Places drawn as a mark on the ground, which a tree in front can hide as well.
    const marks: { depth: number; box: Box }[] = [];

    // The ground, then what stands on it, like trees.
    const overs: [number, number, TileRef][] = [];
    for (let y = 0; y < state.height; y++) {
      for (let x = 0; x < state.width; x++) {
        const char = tileAt(x, y);
        const ground = this.tileset.ground(char, x, y);
        const seed = ((x * 31 + y * 17) % 13) / 13;
        const unlit = ground.effect === "glow" || ground.effect === "dark";
        if (!iso) {
          for (const layer of ground.layers) push(x, y, 1, 1, EFFECT.sprite, { tile: layer });
          if (ground.effect) push(x, y, 1, 1, EFFECT[ground.effect], { seed, unlit });
          if (ground.over) overs.push([x, y, ground.over]);
          continue;
        }
        const square = drawing.square(x, y);
        const on: [number, number, number] = [x, y, MODE.diamond];
        for (const layer of ground.layers) pushBox(square, EFFECT.sprite, { tile: layer, ground: on });
        if (ground.effect) pushBox(square, EFFECT[ground.effect], { seed, unlit, ground: on });
        const block = ground.block && this.#blockFor(state, x, y, ground.block, ground.half);
        if (block) {
          const size = sizeOf(block);
          // Its foot fills the square's diamond; the rest rises above it.
          const box = { x: square.x + (square.w - size.w) / 2, y: square.y + square.h - size.h, w: size.w, h: size.h };
          standing.push({ depth: x + y, box, hides: true, draw: (alpha) => pushBox(box, EFFECT.sprite, { tile: block, alpha, ground: [x + 0.5, y + 0.5, MODE.block] }) });
        }
        if (ground.over) {
          const over = ground.over;
          const size = sizeOf(over);
          const box = drawing.standing(x, y, size.w, size.h);
          standing.push({ depth: x + y, box, hides: true, draw: (alpha) => pushBox(box, EFFECT.sprite, { tile: over, alpha, ground: [x + 0.5, y + 0.5, MODE.standing] }) });
        }
      }
    }
    if (!iso) this.#depth(state, push);
    for (const [x, y, tile] of overs) push(x, y, 1, 1, EFFECT.sprite, { tile });

    // Isometric: ground just come into sight fades in before anything stands on it.
    if (iso) this.#reveal(state, now, (x, y, alpha) => pushBox(drawing.square(x, y), EFFECT.dark, { alpha, unlit: true, ground: [x, y, MODE.diamond] }));

    // Things on the map: places and items first, the living on top.
    const order = [...this.#shown.values()].sort((a, b) => rank(a.entity) - rank(b.entity) || a.to.y - b.to.y);
    for (const shown of order) {
      const { entity } = shown;
      const at = this.#position(shown, now);
      let alpha = Math.min(1, (now - shown.born) / FADE_MS);
      if (shown.gone !== null) {
        alpha = 1 - (now - shown.gone) / FADE_MS;
        if (alpha <= 0) {
          this.#shown.delete(entity.id);
          continue;
        }
      }
      const down = entity.hp === 0;
      const tint = rgba(colour(state, entity), 1);
      const look = this.tileset.lookOf(state, entity);
      const living = entity.kind === "player" || entity.kind === "monster" || entity.kind === "npc";
      // The living breathe, a pixel up and down, unless they're moving or down.
      const still = this.#still || down || !living || now - shown.moved < TWEEN_MS;
      const bob = still ? 0 : -Math.max(0, Math.round(Math.sin(seconds * 2.2 + shown.seed))) * pixel;
      // A hit flashes, and shakes what was hurt.
      let flash: number[] | undefined;
      let shake = 0;
      const hit = shown.hit;
      if (hit && now - hit.at < HIT_MS) {
        const t = (now - hit.at) / HIT_MS;
        flash = [hit.colour[0]!, hit.colour[1]!, hit.colour[2]!, hit.colour[3]! * (1 - t)];
        if (hit.shake) shake = Math.round(Math.sin((now - hit.at) / 22) * 1.5 * (1 - t)) * pixel;
      }
      const token = entity.kind === "feature" ? EFFECT.diamond : entity.kind === "item" ? EFFECT.square : EFFECT.circle;
      const tokenColour = flash ? [Math.min(1, tint[0]! + flash[3]!), tint[1]!, tint[2]!, 1] : tint;

      if (!iso) {
        const sx = at.x + shake;
        const sy = at.y + bob;
        if (living) push(at.x, at.y, 1, 1, EFFECT.shadow, { alpha });
        if (entity.kind === "player") push(at.x, at.y, 1, 1, EFFECT.ring, { alpha, colour: tint, unlit: true });
        if (entity.id === this.#me && !down) push(at.x, at.y, 1, 1, EFFECT.me, { alpha, unlit: true });
        if (look) {
          if (look.top !== undefined) push(sx, sy - 1, 1, 1, EFFECT.sprite, { tile: look, index: look.top, alpha, grey: down, colour: flash });
          push(sx, sy, 1, 1, EFFECT.sprite, { tile: look, alpha, grey: down, colour: flash });
        } else {
          push(sx, sy, 1, 1, token, { alpha, colour: tokenColour });
        }
        continue;
      }

      // Isometric: shadows and rings lie on the ground; the rest stands, in depth order.
      const lying: [number, number, number] = [at.x + 0.5, at.y + 0.5, MODE.flat];
      const floor = drawing.square(at.x, at.y);
      if (living) pushBox(floor, EFFECT.shadow, { alpha, ground: lying });
      if (entity.kind === "player") pushBox(floor, EFFECT.ring, { alpha, colour: tint, unlit: true, ground: lying });
      if (entity.id === this.#me && !down) pushBox(floor, EFFECT.me, { alpha, unlit: true, ground: lying });
      // A place without a picture is a mark on the ground, under whoever stands there.
      if (!look && entity.kind === "feature") {
        const mark = { x: floor.x + floor.w * 0.15, y: floor.y + floor.h * 0.15, w: floor.w * 0.7, h: floor.h * 0.7 };
        pushBox(mark, token, { alpha, colour: tokenColour, ground: lying });
        if (alpha > 0) marks.push({ depth: at.x + at.y + 0.01, box: mark });
        continue;
      }
      const size = look ? sizeOf(look) : { w: SPRITE, h: SPRITE };
      const box = drawing.standing(at.x, at.y, size.w, size.h);
      box.x += shake;
      box.y += bob;
      const upright: [number, number, number] = [at.x + 0.5, at.y + 0.5, MODE.standing];
      standing.push({
        // In front of what else stands on its square, like a door; the living in front of things.
        depth: at.x + at.y + 0.01 + rank(entity) * 0.001,
        box: look?.top !== undefined ? { ...box, y: box.y - box.h, h: box.h * 2 } : box,
        seen: alpha > 0,
        draw: () => {
          if (look) {
            if (look.top !== undefined) pushBox({ ...box, y: box.y - box.h }, EFFECT.sprite, { tile: look, index: look.top, alpha, grey: down, colour: flash, ground: upright });
            pushBox(box, EFFECT.sprite, { tile: look, alpha, grey: down, colour: flash, ground: upright });
          } else {
            pushBox(box, token, { alpha, colour: tokenColour, ground: upright });
          }
        },
      });
    }
    standing.sort((a, b) => a.depth - b.depth);
    const behind = [...standing.filter((thing) => thing.seen), ...marks];
    for (const thing of standing) thing.draw(thing.hides && thing.box ? seeThrough(thing.box, thing.depth, behind) : 1);

    // Ground just come into sight, fading in from the dark.
    if (!iso) this.#reveal(state, now, (x, y, alpha) => push(x, y, 1, 1, EFFECT.dark, { alpha, unlit: true }));

    // Particles, over everything. They move in squares; isometric, each moves on the
    // screen from where it started, so rain still falls and embers still rise.
    if (!this.#still) {
      this.#particles.step(now, this.#lastFrame ? now - this.#lastFrame : 0);
      for (const p of this.#particles.list) {
        const a = Particles.alpha(p, now);
        if (a <= 0) continue;
        const colour = [p.colour[0], p.colour[1], p.colour[2], p.colour[3] * a];
        const x = p.x + Particles.offset(p, now);
        if (!iso) {
          push(x - p.size / 2, p.y - p.size / 2, p.size, p.size, EFFECT.particle, { unlit: true, seed: p.shape, colour });
          continue;
        }
        const start = drawing.toScreen(p.ox, p.oy);
        const size = p.size * ISO_MOTION;
        push(start.x + (x - p.ox) * ISO_MOTION - size / 2, start.y + (p.y - p.oy) * ISO_MOTION - size / 2, size, size, EFFECT.particle, { unlit: true, seed: p.shape, colour, ground: [p.ox, p.oy, MODE.standing] });
      }
    }
    this.#lastFrame = now;
    this.#drawLight(seconds);

    const data = quads.length > this.#data.length ? (this.#data = new Float32Array(quads.length * 2)) : this.#data;
    data.set(quads);
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(this.#program);
    const view = this.#view ?? { x: 0, y: 0, width: drawing.width, height: drawing.height };
    gl.uniform4f(this.#uniforms.u_view!, view.x, view.y, view.width, view.height);
    gl.uniform2f(this.#uniforms.u_size!, state.width, state.height);
    gl.uniform1f(this.#uniforms.u_time!, this.#still ? 0 : (now - this.#start) / 1000);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data.subarray(0, quads.length), gl.DYNAMIC_DRAW);
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, quads.length / FLOATS);
  }

  /// Top-down depth: a wall has a front face where open ground lies below it and a
  /// lit top edge where it lies above, and open ground beside walls is in their shade.
  #depth(state: GameState, push: (x: number, y: number, w: number, h: number, effect: number, options: { colour: number[] }) => void) {
    const tileAt = (x: number, y: number) => state.rows[y]?.[x] ?? " ";
    for (let y = 0; y < state.height; y++) {
      for (let x = 0; x < state.width; x++) {
        const here = tileAt(x, y);
        if (here === " ") continue;
        const wall = (dx: number, dy: number) => (WALLS.has(tileAt(x + dx, y + dy)) ? 1 : 0);
        if (here === "#") {
          const face = y + 1 < state.height && !wall(0, 1) && tileAt(x, y + 1) !== " ";
          const top = y > 0 && !wall(0, -1) && tileAt(x, y - 1) !== " ";
          if (face || top) push(x, y, 1, 1, EFFECT.face, { colour: [face ? 1 : 0, top ? 1 : 0, 0, 0] });
        } else if (!WALLS.has(here)) {
          const sides = [wall(0, -1), wall(1, 0), wall(0, 1), wall(-1, 0)];
          if (sides.some(Boolean)) push(x, y, 1, 1, EFFECT.shade, { colour: sides });
        }
      }
    }
  }

  /// Isometric: the block standing on a square, if it faces anything. One with open
  /// ground behind it is the lower kind, so it never hides who stands there.
  #blockFor(state: GameState, x: number, y: number, full: TileRef, half: TileRef | null): TileRef | null {
    const open = (dx: number, dy: number) => {
      const char = state.rows[y + dy]?.[x + dx] ?? " ";
      return char !== " " && !this.tileset.manifest.ground[char]?.block;
    };
    const near = [[-1, 0], [1, 0], [0, -1], [0, 1], [-1, -1], [1, 1], [-1, 1], [1, -1]].some(([dx, dy]) => open(dx!, dy!));
    if (!near) return null;
    return half && (open(-1, 0) || open(0, -1) || open(-1, -1)) ? half : full;
  }

  /// Each square still fading in from the dark, with how dark it still is.
  #reveal(state: GameState, now: number, draw: (x: number, y: number, alpha: number) => void) {
    for (const [index, at] of this.#revealed) {
      const t = (now - at) / REVEAL_MS;
      if (t >= 1) {
        this.#revealed.delete(index);
        continue;
      }
      draw(index % state.width, Math.floor(index / state.width), 1 - t * t);
    }
  }

  /// Brings the light texture up to the moment. Lights that don't move are drawn
  /// once a state.
  #drawLight(seconds: number) {
    const map = this.#lightMap;
    if (!map) return;
    const gl = this.#gl;
    const moving = map.moving && !this.#still;
    if (!moving && this.#lightDrawn >= 0) return;
    const data = map.frame(seconds, this.#still);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.#lightTexture);
    const size = `${map.width}x${map.height}`;
    if (size !== this.#lightSize) {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, map.width, map.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, data);
      this.#lightSize = size;
    } else {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, map.width, map.height, gl.RGBA, gl.UNSIGNED_BYTE, data);
    }
    gl.activeTexture(gl.TEXTURE0);
    this.#lightDrawn = seconds;
  }

  /// After the context is lost and restored, everything on the GPU is gone.
  restore() {
    this.#setup();
    this.#loop();
  }

  destroy() {
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
    this.#visible = false;
  }
}

function rank(entity: Entity): number {
  const alive = entity.hp === 0 ? 0 : 10;
  return entity.kind === "feature" ? 0 : entity.kind === "item" ? 1 : alive + (entity.kind === "player" ? 3 : 2);
}

function rgb(hex: string): number[] {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

/// How solid a tree or wall is drawn: faded by how much of the most hidden thing
/// behind it it covers (a creature, an item, a place), so it shows through, and the
/// fade comes and goes as they move.
function seeThrough(box: Box, depth: number, behind: { depth: number; box?: Box }[]): number {
  let covered = 0;
  for (const thing of behind) {
    if (thing.depth >= depth || !thing.box) continue;
    const c = thing.box;
    const w = Math.min(box.x + box.w, c.x + c.w) - Math.max(box.x, c.x);
    const h = Math.min(box.y + box.h, c.y + c.h) - Math.max(box.y, c.y);
    if (w > 0 && h > 0) covered = Math.max(covered, (w * h) / (c.w * c.h));
  }
  return 1 - SEE_THROUGH * Math.min(1, covered / 0.25);
}

function rgba(hex: string, alpha: number): number[] {
  return [...rgb(hex), alpha];
}
