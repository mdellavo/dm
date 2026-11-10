// Draws the map with WebGL2: every tile, sprite, and effect is one instanced quad,
// read from a single atlas texture. Water, mountains, glows, and darkness aren't in
// the tile sheets, so the fragment shader draws them, in the sheets' own pixel
// grid so they sit alongside the sprites. Creatures glide between squares when a
// round moves them, fade in when they appear, and fade out when they go.

import { colour } from "../look";
import type { Tileset, TileRef } from "../tileset";
import type { Entity, GameState } from "../types";

const VERTEX = `#version 300 es
layout(location = 0) in vec4 a_dest;   // x, y, w, h in squares
layout(location = 1) in vec4 a_src;    // u0, v0, u1, v1 in the atlas
layout(location = 2) in vec4 a_params; // effect, alpha, grey, seed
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
uniform float u_time;
uniform vec3 u_water, u_ripple, u_rock, u_snow, u_rock_shade, u_dark, u_glow;
out vec4 colour;

float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }

void main() {
  int effect = int(v_params.x + 0.5);
  float alpha = v_params.y;
  // The square's own 16x16 pixel grid, so drawn ground matches the sprites.
  vec2 px = floor(v_local * 16.0);
  vec4 c;
  if (effect == 0) {                 // a sprite
    c = texture(u_atlas, v_uv);
    if (v_params.z > 0.5) {
      float luma = dot(c.rgb, vec3(0.3, 0.6, 0.1)) * 0.7;
      c.rgb = vec3(luma);
    }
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
  } else {                           // a soft shadow under creatures
    vec2 p = (v_local - vec2(0.5, 0.88)) * vec2(1.0, 3.2);
    float d = length(p);
    c = vec4(0.0, 0.0, 0.0, 0.32 * smoothstep(0.42, 0.1, d));
  }
  colour = vec4(c.rgb, c.a * alpha);
  if (colour.a <= 0.003) discard;
  colour.rgb *= colour.a;
}`;

const EFFECT = { sprite: 0, water: 1, mountain: 2, glow: 3, dark: 4, circle: 5, diamond: 6, square: 7, ring: 8, me: 9, shadow: 10 } as const;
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
    for (const name of ["u_view", "u_atlas", "u_time", "u_water", "u_ripple", "u_rock", "u_snow", "u_rock_shade", "u_dark", "u_glow"]) {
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

    gl.useProgram(program);
    gl.uniform1i(this.#uniforms.u_atlas!, 0);
    for (const [key, hex] of Object.entries(this.tileset.manifest.palette)) {
      const location = this.#uniforms[`u_${key}`];
      if (location) gl.uniform3fv(location, rgb(hex));
    }
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  /// Shows a new state of the world, moving what moved.
  update(state: GameState, me: string) {
    const now = performance.now();
    // A new area isn't a move: everything appears where it now is.
    const resized = this.#state !== null && this.#state.rows.join("\n") !== state.rows.join("\n");
    const first = this.#state === null;
    this.#state = state;
    this.#me = me;
    const seen = new Set<string>();
    for (const entity of state.entities) {
      seen.add(entity.id);
      const shown = this.#shown.get(entity.id);
      const at = { x: entity.x, y: entity.y };
      if (!shown || shown.gone !== null) {
        this.#shown.set(entity.id, { entity, from: at, to: at, moved: 0, born: first || this.#still ? 0 : now, gone: null });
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
    this.#resize();
    this.#loop();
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
    const push = (x: number, y: number, w: number, h: number, effect: number, options: { tile?: TileRef; index?: number; alpha?: number; grey?: boolean; seed?: number; colour?: number[] } = {}) => {
      let src = [0, 0, 0, 0];
      if (options.tile) {
        const r = this.tileset.rect(options.tile, options.index);
        const inset = 0.01;
        src = [(r.x + inset) / atlas.width, (r.y + inset) / atlas.height, (r.x + r.w - inset) / atlas.width, (r.y + r.h - inset) / atlas.height];
      }
      quads.push(x, y, w, h, ...src, effect, options.alpha ?? 1, options.grey ? 1 : 0, options.seed ?? 0, ...(options.colour ?? [1, 1, 1, 1]));
    };

    // The ground, then what stands on it, like trees.
    const overs: [number, number, TileRef][] = [];
    for (let y = 0; y < state.height; y++) {
      for (let x = 0; x < state.width; x++) {
        const ground = this.tileset.ground(state.rows[y]?.[x] ?? " ", x, y);
        for (const layer of ground.layers) push(x, y, 1, 1, EFFECT.sprite, { tile: layer });
        if (ground.effect) push(x, y, 1, 1, EFFECT[ground.effect], { seed: ((x * 31 + y * 17) % 13) / 13 });
        if (ground.over) overs.push([x, y, ground.over]);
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
      if (living) push(at.x, at.y, 1, 1, EFFECT.shadow, { alpha });
      if (entity.kind === "player") push(at.x, at.y, 1, 1, EFFECT.ring, { alpha, colour: tint });
      if (entity.id === this.#me && !down) push(at.x, at.y, 1, 1, EFFECT.me, { alpha });
      if (look) {
        if (look.top !== undefined) push(at.x, at.y - 1, 1, 1, EFFECT.sprite, { tile: look, index: look.top, alpha, grey: down });
        push(at.x, at.y, 1, 1, EFFECT.sprite, { tile: look, alpha, grey: down });
      } else {
        const shape = entity.kind === "feature" ? EFFECT.diamond : entity.kind === "item" ? EFFECT.square : EFFECT.circle;
        push(at.x, at.y, 1, 1, shape, { alpha, colour: tint });
      }
    }

    const data = quads.length > this.#data.length ? (this.#data = new Float32Array(quads.length * 2)) : this.#data;
    data.set(quads);
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(this.#program);
    const view = this.#view ?? { x: 0, y: 0, width: state.width, height: state.height };
    gl.uniform4f(this.#uniforms.u_view!, view.x, view.y, view.width, view.height);
    gl.uniform1f(this.#uniforms.u_time!, this.#still ? 0 : (now - this.#start) / 1000);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data.subarray(0, quads.length), gl.DYNAMIC_DRAW);
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, quads.length / FLOATS);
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
