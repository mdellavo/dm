// Light for the map: a small texture, two texels a square, that the renderer
// multiplies everything by. Open sky lights the ground outdoors, by the game's tone
// and the weather; indoors is dark, so what shows is what light reaches. Each
// character carries a light, and fires, glowing spots, and the like shed their own.
// Light goes in straight lines and stops at walls, as sight does (`fog.rs`).
//
// The texture's alpha says what the party knows of each square: in sight, only
// remembered, or never seen, which the shader draws as a cold, dim memory.

import type { Entity, GameState } from "../types";
import { bit } from "../fog";

/// Texels a square, each way. Two gives soft edges without much work.
export const TEXELS = 2;

type Rgb = [number, number, number];

/// How bright and what colour the open sky is, for each tone the server sends.
const SKIES: Record<string, { level: number; tint: Rgb }> = {
  comedy: { level: 0.95, tint: [1, 0.97, 0.9] },
  whimsical: { level: 0.92, tint: [1, 0.95, 0.92] },
  adventure: { level: 0.85, tint: [1, 0.93, 0.82] },
  intrigue: { level: 0.68, tint: [0.95, 0.85, 0.75] },
  mystery: { level: 0.58, tint: [0.75, 0.8, 1] },
  "dungeon crawl": { level: 0.55, tint: [0.9, 0.85, 0.8] },
  survival: { level: 0.6, tint: [0.85, 0.9, 1] },
  eerie: { level: 0.45, tint: [0.7, 0.8, 0.95] },
  horror: { level: 0.36, tint: [0.75, 0.88, 0.72] },
};

const WEATHER: Record<string, { level: number; tint: Rgb }> = {
  rain: { level: 0.75, tint: [0.85, 0.92, 1.05] },
  storm: { level: 0.55, tint: [0.8, 0.88, 1.05] },
  snow: { level: 1, tint: [0.97, 0.99, 1.06] },
  fog: { level: 0.8, tint: [0.92, 0.94, 0.96] },
};

/// Ground under a roof, as far as the map says: floors, wooden floors, rugs, walls,
/// doors, and caves.
const INDOORS = new Set(["_", "w", "r", "#", "+", "c", " "]);
/// What blocks light, as it blocks sight (`dm_engine::fog::blocks_sight`).
const BLOCKS = new Set(["#", "^", "T", "+"]);
/// What the party can always make out in sight, however dark it is.
const SEEN_FLOOR = 0.36;

const FIRE = /\b(fire|camp ?fire|bonfire|torch|brazier|candle|lantern|lamp|forge|hearth|lava|magma|flame|ember|furnace|pyre|beacon|kiln|oven)s?\b/i;
const GLOW = /\b(glow|glowing|crystal|rune|portal|wisp|moon ?well|spirit|ghost|wraith|phantom|altar|shrine|sigil|orb|star|mushroom|fungus|ward|poison|acid|toxic|slime|ooze|venom|holy|blessed|magic|arcane|spell|neon|screen|terminal|console|reactor)s?\b/i;

/// The colour of a light, by what gives it off: a torch is orange, a candle
/// yellow, a forge red; magic is violet, spirits a ghostly cyan, poison green,
/// holy things gold, and machines blue. Anything else of its kind keeps its kind's.
const COLOURS: [RegExp, Rgb][] = [
  [/candle|lantern|lamp|oven/i, [1, 0.78, 0.42]],
  [/forge|lava|magma|furnace|kiln|ember/i, [1, 0.42, 0.16]],
  [/poison|acid|toxic|slime|ooze|venom|mushroom|fungus/i, [0.45, 1, 0.38]],
  [/wisp|spirit|ghost|wraith|phantom|moon ?well/i, [0.48, 0.95, 1]],
  [/holy|blessed|altar|shrine|star/i, [1, 0.88, 0.5]],
  [/neon|screen|terminal|console|reactor/i, [0.35, 0.8, 1]],
  [/crystal|rune|portal|sigil|orb|ward|magic|arcane|spell/i, [0.72, 0.5, 1]],
];
const FIRE_COLOUR: Rgb = [1, 0.6, 0.3];
const GLOW_COLOUR: Rgb = [0.62, 0.78, 1];

/// What colour something's light is, given the words for it and its kind.
export function lightColour(words: string, kind: "fire" | "glow"): Rgb {
  return COLOURS.find(([pattern]) => pattern.test(words))?.[1] ?? (kind === "fire" ? FIRE_COLOUR : GLOW_COLOUR);
}
const CARRIED_LIGHT = /\b(torch|lantern|lamp|candle|light)\b/i;

export interface Light {
  x: number;
  y: number;
  radius: number;
  colour: Rgb;
  strength: number;
  /// How it moves: fire wavers, magic breathes.
  kind: "fire" | "glow" | "carried";
  seed: number;
  /// Something on the map gives it off (a campfire, a crystal), so the map draws
  /// a halo there; a character's own light and glowing ground have none.
  source?: boolean;
}

export function isOutdoors(tile: string): boolean {
  return !INDOORS.has(tile);
}

export function blocksLight(tile: string): boolean {
  return BLOCKS.has(tile);
}

/// The sky's light outdoors.
export function sky(tone: string | null | undefined, weather: string | null | undefined): { level: number; tint: Rgb } {
  const base = SKIES[tone ?? ""] ?? SKIES.adventure!;
  const extra = WEATHER[weather ?? ""];
  if (!extra) return base;
  return { level: base.level * extra.level, tint: base.tint.map((value, index) => value * extra.tint[index]!) as Rgb };
}

/// Whether something gives off light, and what kind.
export function lightOf(entity: Entity): "fire" | "glow" | null {
  if (entity.kind === "player") return null;
  const words = `${entity.name} ${entity.look ?? ""}`;
  if (FIRE.test(words)) return "fire";
  if (GLOW.test(words) && (entity.kind === "feature" || entity.kind === "item" || /wisp|ghost|wraith|spirit|phantom/i.test(words))) return "glow";
  return null;
}

/// Every light on the map.
export function lights(state: GameState): Light[] {
  const found: Light[] = [];
  state.entities.forEach((entity, index) => {
    const seed = (index * 0.618) % 1;
    if (entity.kind === "player") {
      const carried = [...(entity.items ?? []), ...(entity.sheet?.equipped ?? [])].some((item) => CARRIED_LIGHT.test(item));
      if (entity.hp === 0) return;
      found.push({ x: entity.x, y: entity.y, radius: carried ? 6 : 5, colour: [1, 0.84, 0.62], strength: carried ? 0.7 : 0.6, kind: "carried", seed });
      return;
    }
    const kind = lightOf(entity);
    const words = `${entity.name} ${entity.look ?? ""}`;
    if (kind === "fire") found.push({ x: entity.x, y: entity.y, radius: 4.5, colour: lightColour(words, kind), strength: 0.9, kind, seed, source: true });
    if (kind === "glow") found.push({ x: entity.x, y: entity.y, radius: 3.2, colour: lightColour(words, kind), strength: 0.75, kind, seed, source: true });
  });
  // Props light as things do: a campfire, a lamp, a crystal.
  (state.props ?? []).forEach((prop, index) => {
    const kind = lightOf({ id: "", kind: "feature", name: prop.look, look: prop.look, x: prop.x, y: prop.y } as Entity);
    const seed = ((index + 7) * 0.618) % 1;
    if (kind === "fire") found.push({ x: prop.x, y: prop.y, radius: 4, colour: lightColour(prop.look, kind), strength: 0.8, kind, seed, source: true });
    if (kind === "glow") found.push({ x: prop.x, y: prop.y, radius: 2.8, colour: lightColour(prop.look, kind), strength: 0.65, kind, seed, source: true });
  });
  for (let y = 0; y < state.height; y++) {
    for (let x = 0; x < state.width; x++) {
      const tile = state.rows[y]?.[x];
      const seed = ((x * 7 + y * 13) % 10) / 10;
      if (tile === "*") found.push({ x, y, radius: 2.6, colour: [0.78, 0.62, 1], strength: 0.65, kind: "glow", seed });
      // Lava glows, every other square of it, which is light enough and fewer lights.
      if (tile === "l" && (x + y) % 2 === 0) found.push({ x, y, radius: 2.4, colour: [1, 0.45, 0.18], strength: 0.75, kind: "fire", seed });
    }
  }
  return found;
}


/// What the party knows of a square: 1 in sight, 0.5 remembered, 0 never seen.
/// Without fog, everything is in sight.
export function known(state: GameState, x: number, y: number): number {
  if (!state.explored?.length) return 1;
  if (bit(state.visible?.[y], x)) return 1;
  return bit(state.explored[y], x) ? 0.5 : 0;
}

/// Whether nothing between two squares blocks light. The squares at either end
/// don't count, so a wall is lit but what's behind it isn't.
function clear(state: GameState, x0: number, y0: number, x1: number, y1: number): boolean {
  let x = x0;
  let y = y0;
  const dx = Math.abs(x1 - x0);
  const dy = -Math.abs(y1 - y0);
  const sx = x0 < x1 ? 1 : -1;
  const sy = y0 < y1 ? 1 : -1;
  let error = dx + dy;
  for (;;) {
    if (x === x1 && y === y1) return true;
    if ((x !== x0 || y !== y0) && BLOCKS.has(state.rows[y]?.[x] ?? " ")) return false;
    const twice = 2 * error;
    if (twice >= dy) {
      error += dy;
      x += sx;
    }
    if (twice <= dx) {
      error += dx;
      y += sy;
    }
  }
}

/// The light map for one state, ready to be drawn at any moment: lights waver, and
/// storms flash, so `frame` works it out again each time.
export class LightMap {
  readonly width: number;
  readonly height: number;
  readonly data: Uint8Array;
  #ambient: Float32Array;
  #known: Float32Array;
  #outdoors: Uint8Array;
  #lights: { light: Light; reach: Float32Array }[] = [];
  #storm: boolean;

  constructor(state: GameState, tone: string | null | undefined) {
    this.width = state.width * TEXELS;
    this.height = state.height * TEXELS;
    const count = this.width * this.height;
    this.data = new Uint8Array(count * 4);
    this.#ambient = new Float32Array(count * 3);
    this.#known = new Float32Array(count);
    this.#outdoors = new Uint8Array(count);
    this.#storm = state.weather === "storm";
    const open = sky(tone, state.weather);
    // Under a roof it's dark, whatever the sky; a little gets in all the same.
    const roofed = Math.max(0.16, open.level * 0.3);
    for (let ty = 0; ty < this.height; ty++) {
      for (let tx = 0; tx < this.width; tx++) {
        const x = Math.floor(tx / TEXELS);
        const y = Math.floor(ty / TEXELS);
        const index = ty * this.width + tx;
        const tile = state.rows[y]?.[x] ?? " ";
        const outdoors = isOutdoors(tile);
        this.#outdoors[index] = outdoors ? 1 : 0;
        const level = outdoors ? open.level : roofed;
        for (let c = 0; c < 3; c++) this.#ambient[index * 3 + c] = level * (outdoors ? open.tint[c]! : 1);
        this.#known[index] = known(state, x, y);
      }
    }
    for (const light of lights(state)) {
      const reach = new Float32Array(count);
      const r = light.radius;
      for (let y = Math.max(0, Math.floor(light.y - r)); y <= Math.min(state.height - 1, Math.ceil(light.y + r)); y++) {
        for (let x = Math.max(0, Math.floor(light.x - r)); x <= Math.min(state.width - 1, Math.ceil(light.x + r)); x++) {
          if (!clear(state, light.x, light.y, x, y)) continue;
          for (let sy = 0; sy < TEXELS; sy++) {
            for (let sx = 0; sx < TEXELS; sx++) {
              const px = x + (sx + 0.5) / TEXELS - 0.5;
              const py = y + (sy + 0.5) / TEXELS - 0.5;
              const falloff = Math.max(0, 1 - Math.hypot(px - light.x, py - light.y) / r);
              if (falloff > 0) reach[(y * TEXELS + sy) * this.width + x * TEXELS + sx] = falloff ** 1.6;
            }
          }
        }
      }
      this.#lights.push({ light, reach });
    }
  }

  /// The light map at a moment, in seconds: `data`, ready to upload. Still, it
  /// doesn't move.
  frame(seconds: number, still: boolean) {
    const strengths = this.#lights.map(({ light }) => light.strength * (still ? 1 : waver(light, seconds)));
    const flash = this.#storm && !still ? lightning(seconds) : 0;
    const data = this.data;
    const count = this.width * this.height;
    for (let i = 0; i < count; i++) {
      let r = this.#ambient[i * 3]!;
      let g = this.#ambient[i * 3 + 1]!;
      let b = this.#ambient[i * 3 + 2]!;
      if (flash && this.#outdoors[i]) {
        r += flash * 0.9;
        g += flash * 0.95;
        b += flash;
      }
      for (let l = 0; l < this.#lights.length; l++) {
        const amount = this.#lights[l]!.reach[i]!;
        if (!amount) continue;
        const { colour } = this.#lights[l]!.light;
        const strength = strengths[l]! * amount;
        r += colour[0] * strength;
        g += colour[1] * strength;
        b += colour[2] * strength;
      }
      const knownHere = this.#known[i]!;
      if (knownHere === 1) {
        // In sight, the party can always make out the ground.
        const luma = 0.3 * r + 0.59 * g + 0.11 * b;
        if (luma < SEEN_FLOOR) {
          const lift = SEEN_FLOOR - luma;
          r += lift;
          g += lift;
          b += lift;
        }
      }
      // Stored at half, so light can be brighter than the tiles; past full light it
      // rolls off, so lights that overlap glow rather than wash everything out.
      data[i * 4] = shoulder(r) * 127.5;
      data[i * 4 + 1] = shoulder(g) * 127.5;
      data[i * 4 + 2] = shoulder(b) * 127.5;
      data[i * 4 + 3] = knownHere * 255;
    }
    return data;
  }

  /// Whether anything in it moves, so it needs drawing again over time.
  get moving(): boolean {
    return this.#storm || this.#lights.length > 0;
  }
}

/// Light past full brightness, eased towards 1.5 and never beyond 2.
function shoulder(value: number): number {
  if (value <= 1) return value;
  const over = value - 1;
  return Math.min(2, 1 + (over / (1 + over)) * 0.5);
}

/// How strong a light is at a moment: fire flickers, magic breathes slowly.
export function waver(light: Light, seconds: number): number {
  const t = seconds + light.seed * 10;
  if (light.kind === "glow") return 1 + 0.14 * Math.sin(t * 2.1);
  const flicker = 0.07 * Math.sin(t * 9.7) + 0.05 * Math.sin(t * 15.3 + 1.7) + 0.04 * Math.sin(t * 4.1);
  return light.kind === "fire" ? 1 + flicker * 1.4 : 1 + flicker * 0.6;
}

/// A storm's lightning: a bright double flash every so often, otherwise nothing.
export function lightning(seconds: number): number {
  const period = 9;
  const n = Math.floor(seconds / period);
  const at = n * period + 2 + ((Math.sin(n * 12.9898) * 43758.5453) % 1 + 1) % 1 * 5;
  const since = seconds - at;
  if (since < 0 || since > 0.5) return 0;
  return since < 0.08 ? 1 : since < 0.16 ? 0.15 : since < 0.24 ? 0.7 : Math.max(0, 0.7 - (since - 0.24) * 2.7);
}
