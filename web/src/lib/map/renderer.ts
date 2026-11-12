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

const VERTEX = `#version 300 es
layout(location = 0) in vec4 a_dest;   // x, y, w, h in squares
layout(location = 1) in vec4 a_src;    // u0, v0, u1, v1 in the atlas
layout(location = 2) in vec4 a_params; // effect, alpha, flags (1 grey, 2 unlit), seed
layout(location = 3) in vec4 a_colour;
uniform vec4 u_view; // the squares in view: x, y of the top left, then width, height
out vec2 v_uv;
out vec2 v_local;
out vec2 v_world;
flat out vec4 v_params;
flat out vec4 v_colour;
void main() {
  vec2 corner = vec2(float(gl_VertexID == 1 || gl_VertexID == 2 || gl_VertexID == 4), float(gl_VertexID >= 2 && gl_VertexID != 3));
  vec2 position = a_dest.xy + corner * a_dest.zw;
  v_uv = mix(a_src.xy, a_src.zw, corner);
  v_local = corner;
  v_world = position;
  v_params = a_params;
  v_colour = a_colour;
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
uniform sampler2D u_atlas;
uniform sampler2D u_light;
uniform vec2 u_size;  // the map, in squares
uniform float u_time;
uniform vec3 u_water, u_ripple, u_rock, u_snow, u_rock_shade, u_dark, u_glow;
out vec4 colour;

float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }

// The light where this is drawn. Ground the party only remembers is a cold,
// dim memory of itself; ground they've never seen is dark.
vec3 lit(vec3 rgb) {
  vec4 light = texture(u_light, v_world / u_size);
  vec3 seen = rgb * light.rgb * 2.0;
  float memory = clamp((1.0 - light.a) * 2.0, 0.0, 1.0);
  float luma = dot(rgb, vec3(0.3, 0.59, 0.11));
  return mix(seen, luma * vec3(0.24, 0.26, 0.34), memory);
}

void main() {
  int effect = int(v_params.x + 0.5);
  float alpha = v_params.y;
  int flags = int(v_params.z + 0.5);
  // The square's own 16x16 pixel grid, so drawn ground matches the sprites.
  vec2 px = floor(v_local * 16.0);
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
    c.rgb += 0.03 * sin(u_time * 1.3 + v_world.x * 0.9 + v_world.y * 1.7);
  } else if (effect == 2) {          // a mountain: a snow-capped peak on rock
    c = vec4(u_rock, 1.0);
    float row = px.y - 4.0;
    if (row >= 0.0 && row < 7.0 && abs(px.x + 0.5 - 8.0) <= row + 0.5) {
      c.rgb = row < 2.5 ? u_snow : u_rock_shade;
    }
  } else if (effect == 3) {          // a glowing spot, breathing
    float pulse = 0.5 + 0.5 * sin(u_time * 2.4 + v_params.w * 6.28);
    float d = length(v_local - 0.5);
    float core = smoothstep(0.17, 0.12, d);
    float halo = smoothstep(0.32 + 0.08 * pulse, 0.05, d);
    c = vec4(mix(u_glow, vec3(1.0, 0.98, 0.86), core), max(core, halo * (0.55 + 0.35 * pulse)));
  } else if (effect == 4) {          // darkness, with a faint shifting murk
    float n = hash(px + floor(u_time * 0.7) + v_world * 3.1);
    c = vec4(u_dark + n * 0.025, 1.0);
  } else if (effect == 5 || effect == 6 || effect == 7) { // tokens: circle, diamond, square
    vec2 p = v_local - 0.5;
    float d = effect == 5 ? length(p) : effect == 6 ? (abs(p.x) + abs(p.y)) * 0.75 : max(abs(p.x), abs(p.y)) * 1.15;
    float r = 0.36;
    if (d > r + 0.06) discard;
    c = d > r ? vec4(0.0, 0.0, 0.0, 0.6) : v_colour;
  } else if (effect == 8) {          // a ring under a player, in their colour
    vec2 p = (v_local - vec2(0.5, 0.86)) * vec2(1.0, 3.0);
    float d = length(p);
    if (d > 0.42 || d < 0.3) discard;
    c = v_colour;
  } else if (effect == 9) {          // the pulsing ring that marks you
    float pulse = 0.5 + 0.5 * sin(u_time * 3.0);
    float d = length(v_local - 0.5);
    float r = 0.44 + 0.03 * pulse;
    if (abs(d - r) > 0.035) discard;
    c = vec4(1.0, 1.0, 1.0, 0.55 + 0.4 * pulse);
  } else if (effect == 10) {         // a soft shadow under creatures
    vec2 p = (v_local - vec2(0.5, 0.88)) * vec2(1.0, 3.2);
    float d = length(p);
    c = vec4(0.0, 0.0, 0.0, 0.32 * smoothstep(0.42, 0.1, d));
  } else if (effect == 11) {         // a particle: dot, streak, mist, or sparkle
    vec2 p = v_local - 0.5;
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
  if ((flags & 2) == 0) c.rgb = lit(c.rgb);
  colour = vec4(c.rgb, c.a * alpha);
  if (colour.a <= 0.003) discard;
  colour.rgb *= colour.a;
}`;

const EFFECT = { sprite: 0, water: 1, mountain: 2, glow: 3, dark: 4, circle: 5, diamond: 6, square: 7, ring: 8, me: 9, shadow: 10, particle: 11, face: 12, shade: 13 } as const;
const GREY = 1;
const UNLIT = 2;
/// What blocks light and casts shade: walls (and doors, which sit in them).
const WALLS = new Set(["#", "+"]);
/// How long a hit flashes and shakes, and newly seen ground takes to fade in.
const HIT_MS = 420;
const REVEAL_MS = 700;
const FLOATS = 16;
/// Matches the CSS transition on the labels over the map.
export const TWEEN_MS = 650;
const FADE_MS = 400;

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
  /// The squares in view, or null for the whole map.
  #view: { x: number; y: number; width: number; height: number } | null = null;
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
    for (let i = 0; i < 4; i++) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 4, gl.FLOAT, false, FLOATS * 4, i * 16);
      gl.vertexAttribDivisor(i, 1);
    }

    this.#texture = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, this.#texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, this.tileset.atlas);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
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
    const state = this.#state;
    if (!state) return;
    const width = this.canvas.clientWidth;
    const scale = devicePixelRatio || 1;
    const pixels = Math.max(1, Math.round(width * scale));
    const height = Math.max(1, Math.round((pixels * state.height) / state.width));
    if (this.canvas.width !== pixels || this.canvas.height !== height) {
      this.canvas.width = pixels;
      this.canvas.height = height;
    }
  }

  /// Draws only part of the map, zoomed in: the squares from (x, y), `width` across
  /// and `height` down. Null draws all of it.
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
    const gl = this.#gl;
    if (!state || gl.isContextLost()) return;
    this.#resize();
    const quads: number[] = [];
    const atlas = this.tileset.atlas;
    const push = (x: number, y: number, w: number, h: number, effect: number, options: { tile?: TileRef; index?: number; alpha?: number; grey?: boolean; unlit?: boolean; seed?: number; colour?: number[] } = {}) => {
      let src = [0, 0, 0, 0];
      if (options.tile) {
        const r = this.tileset.rect(options.tile, options.index);
        const inset = 0.01;
        src = [(r.x + inset) / atlas.width, (r.y + inset) / atlas.height, (r.x + r.w - inset) / atlas.width, (r.y + r.h - inset) / atlas.height];
      }
      const flags = (options.grey ? GREY : 0) | (options.unlit ? UNLIT : 0);
      // A sprite's colour is a flash over it, none unless it's hit.
      const fallback = effect === EFFECT.sprite ? [0, 0, 0, 0] : [1, 1, 1, 1];
      quads.push(x, y, w, h, ...src, effect, options.alpha ?? 1, flags, options.seed ?? 0, ...(options.colour ?? fallback));
    };
    const tileAt = (x: number, y: number) => state.rows[y]?.[x] ?? " ";
    const seconds = this.#still ? 0 : (now - this.#start) / 1000;

    // The ground, then what stands on it, like trees.
    const overs: [number, number, TileRef][] = [];
    for (let y = 0; y < state.height; y++) {
      for (let x = 0; x < state.width; x++) {
        const ground = this.tileset.ground(state.rows[y]?.[x] ?? " ", x, y);
        for (const layer of ground.layers) push(x, y, 1, 1, EFFECT.sprite, { tile: layer });
        if (ground.effect) push(x, y, 1, 1, EFFECT[ground.effect], { seed: ((x * 31 + y * 17) % 13) / 13, unlit: ground.effect === "glow" || ground.effect === "dark" });
        if (ground.over) overs.push([x, y, ground.over]);
      }
    }
    // Depth: a wall has a front face where open ground lies below it and a lit top
    // edge where it lies above, and open ground beside walls is in their shade.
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
    for (const [x, y, tile] of overs) push(x, y, 1, 1, EFFECT.sprite, { tile });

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
      const bob = still ? 0 : -Math.max(0, Math.round(Math.sin(seconds * 2.2 + shown.seed))) / 16;
      // A hit flashes, and shakes what was hurt.
      let flash: number[] | undefined;
      let shake = 0;
      const hit = shown.hit;
      if (hit && now - hit.at < HIT_MS) {
        const t = (now - hit.at) / HIT_MS;
        flash = [hit.colour[0]!, hit.colour[1]!, hit.colour[2]!, hit.colour[3]! * (1 - t)];
        if (hit.shake) shake = Math.round(Math.sin((now - hit.at) / 22) * 1.5 * (1 - t)) / 16;
      }
      const sx = at.x + shake;
      const sy = at.y + bob;
      if (living) push(at.x, at.y, 1, 1, EFFECT.shadow, { alpha });
      if (entity.kind === "player") push(at.x, at.y, 1, 1, EFFECT.ring, { alpha, colour: tint, unlit: true });
      if (entity.id === this.#me && !down) push(at.x, at.y, 1, 1, EFFECT.me, { alpha, unlit: true });
      if (look) {
        if (look.top !== undefined) push(sx, sy - 1, 1, 1, EFFECT.sprite, { tile: look, index: look.top, alpha, grey: down, colour: flash });
        push(sx, sy, 1, 1, EFFECT.sprite, { tile: look, alpha, grey: down, colour: flash });
      } else {
        const shape = entity.kind === "feature" ? EFFECT.diamond : entity.kind === "item" ? EFFECT.square : EFFECT.circle;
        push(sx, sy, 1, 1, shape, { alpha, colour: flash ? [Math.min(1, tint[0]! + flash[3]!), tint[1]!, tint[2]!, 1] : tint });
      }
    }

    // Ground just come into sight, fading in from the dark.
    for (const [index, at] of this.#revealed) {
      const t = (now - at) / REVEAL_MS;
      if (t >= 1) {
        this.#revealed.delete(index);
        continue;
      }
      push(index % state.width, Math.floor(index / state.width), 1, 1, EFFECT.dark, { alpha: 1 - t * t, unlit: true });
    }

    // Particles, over everything.
    if (!this.#still) {
      this.#particles.step(now, this.#lastFrame ? now - this.#lastFrame : 0);
      for (const p of this.#particles.list) {
        const a = Particles.alpha(p, now);
        if (a <= 0) continue;
        const x = p.x + Particles.offset(p, now);
        push(x - p.size / 2, p.y - p.size / 2, p.size, p.size, EFFECT.particle, { unlit: true, seed: p.shape, colour: [p.colour[0], p.colour[1], p.colour[2], p.colour[3] * a] });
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
    const view = this.#view ?? { x: 0, y: 0, width: state.width, height: state.height };
    gl.uniform4f(this.#uniforms.u_view!, view.x, view.y, view.width, view.height);
    gl.uniform2f(this.#uniforms.u_size!, state.width, state.height);
    gl.uniform1f(this.#uniforms.u_time!, this.#still ? 0 : (now - this.#start) / 1000);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data.subarray(0, quads.length), gl.DYNAMIC_DRAW);
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, quads.length / FLOATS);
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

function rgba(hex: string, alpha: number): number[] {
  return [...rgb(hex), alpha];
}
