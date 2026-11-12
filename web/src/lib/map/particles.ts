// Small moving things drawn over the map: bursts when something happens (a hit, a
// heal, a level, a condition, a fall) and the life of the place between rounds
// (embers off fires, sparkles over magic, fireflies among trees, dust in lit rooms,
// mist over water, and the weather). Each is one quad for the renderer, in squares.

import type { GameState } from "../types";
import type { Happening } from "./happenings";
import { known, lightOf, sky, isOutdoors } from "./lighting";

/// How a particle is drawn: a soft dot, a rain streak, a mist blob, or a sparkle.
export const SHAPE = { dot: 0, streak: 1, mist: 2, sparkle: 3 } as const;
type Shape = (typeof SHAPE)[keyof typeof SHAPE];
type Rgba = [number, number, number, number];

export interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  /// Pulls on it, in squares a second squared: gravity, or a rise.
  ay: number;
  born: number;
  life: number;
  size: number;
  colour: Rgba;
  shape: Shape;
  /// Fireflies blink as they drift.
  blink?: boolean;
  /// Snow and motes sway from side to side.
  sway?: number;
  /// Where it started, for an isometric map, which draws its motion from there.
  ox: number;
  oy: number;
}

/// A particle, noting where it starts.
function made(p: Omit<Particle, "ox" | "oy">): Particle {
  return { ...p, ox: p.x, oy: p.y };
}

const MAX = 450;

/// Where the place's own particles come from, worked out once a round.
interface Sources {
  fires: [number, number][];
  glows: [number, number][];
  trees: [number, number][];
  water: [number, number][];
  /// Open ground in sight, for weather.
  outdoors: [number, number][];
  /// Floors in sight near the party, for dust in the light.
  floors: [number, number][];
  weather: string | null;
  night: boolean;
  murky: boolean;
}

const CONDITIONS: [RegExp, Rgba][] = [
  [/burn|fire|flame|ablaze|scorch/i, [1, 0.55, 0.2, 1]],
  [/frozen|freez|ice|chill|frost|cold/i, [0.6, 0.9, 1, 1]],
  [/poison|sick|nause|disease|venom/i, [0.5, 0.95, 0.35, 1]],
  [/bless|holy|inspir|hast|shield|protect|bolster/i, [1, 0.88, 0.45, 1]],
];

export class Particles {
  list: Particle[] = [];
  #sources: Sources | null = null;
  /// Fractions of a particle owed to each source, carried between frames.
  #owed = new Map<string, number>();

  /// Notes where the place's particles come from, for a new state of the world.
  place(state: GameState, tone: string | null | undefined) {
    const inSight = (x: number, y: number) => known(state, x, y) === 1;
    const sources: Sources = { fires: [], glows: [], trees: [], water: [], outdoors: [], floors: [], weather: state.weather ?? null, night: sky(tone, state.weather).level < 0.7, murky: tone === "eerie" || tone === "horror" || state.weather === "fog" };
    const party = state.entities.filter((entity) => entity.kind === "player");
    for (let y = 0; y < state.height; y++) {
      for (let x = 0; x < state.width; x++) {
        if (!inSight(x, y)) continue;
        const tile = state.rows[y]?.[x] ?? " ";
        if (tile === "*") sources.glows.push([x, y]);
        if (tile === "T") sources.trees.push([x, y]);
        if (tile === "~") sources.water.push([x, y]);
        if (isOutdoors(tile)) sources.outdoors.push([x, y]);
        if (tile === "_" && party.some((entity) => Math.hypot(entity.x - x, entity.y - y) < 4)) sources.floors.push([x, y]);
      }
    }
    for (const entity of state.entities) {
      if (!inSight(entity.x, entity.y)) continue;
      const light = lightOf(entity);
      if (light === "fire") sources.fires.push([entity.x, entity.y]);
      if (light === "glow") sources.glows.push([entity.x, entity.y]);
    }
    this.#sources = sources;
  }

  /// Moves everything on, makes the place's new particles, and forgets dead ones.
  step(now: number, dt: number) {
    const seconds = dt / 1000;
    this.list = this.list.filter((p) => now - p.born < p.life);
    for (const p of this.list) {
      p.vy += p.ay * seconds;
      p.x += p.vx * seconds;
      p.y += p.vy * seconds;
    }
    const s = this.#sources;
    if (!s || seconds <= 0 || seconds > 0.5) return;
    // Each source makes about `rate` a second, at a random spot on its squares.
    const emit = (key: string, squares: [number, number][], rate: number, make: (x: number, y: number) => Omit<Particle, "ox" | "oy">) => {
      if (!squares.length) return;
      let owed = (this.#owed.get(key) ?? 0) + rate * squares.length * seconds;
      while (owed >= 1 && this.list.length < MAX) {
        owed -= 1;
        const [x, y] = squares[Math.floor(Math.random() * squares.length)]!;
        this.list.push(made(make(x, y)));
      }
      this.#owed.set(key, Math.min(owed, 4));
    };
    const r = Math.random;
    emit("embers", s.fires, 5, (x, y) => ({ x: x + 0.35 + r() * 0.3, y: y + 0.55, vx: (r() - 0.5) * 0.3, vy: -0.6 - r() * 0.5, ay: -0.2, born: now, life: 900 + r() * 700, size: 0.09 + r() * 0.05, colour: [1, 0.55 + r() * 0.3, 0.2, 1], shape: SHAPE.dot }));
    emit("glows", s.glows, 1.6, (x, y) => ({ x: x + 0.2 + r() * 0.6, y: y + 0.3 + r() * 0.5, vx: 0, vy: -0.15, ay: 0, born: now, life: 1200 + r() * 800, size: 0.18, colour: [0.82, 0.72, 1, 0.9], shape: SHAPE.sparkle }));
    if (s.night) emit("fireflies", s.trees, 0.12, (x, y) => ({ x: x + r(), y: y + r(), vx: (r() - 0.5) * 0.3, vy: (r() - 0.5) * 0.3, ay: 0, born: now, life: 3000 + r() * 2000, size: 0.1, colour: [0.85, 1, 0.45, 1], shape: SHAPE.dot, blink: true }));
    if (s.murky) emit("mist", s.water, 0.06, (x, y) => ({ x: x + r(), y: y + r(), vx: 0.08 + r() * 0.08, vy: 0, ay: 0, born: now, life: 6000, size: 1.4, colour: [0.85, 0.9, 0.95, 0.16], shape: SHAPE.mist }));
    emit("dust", s.floors, 0.04, (x, y) => ({ x: x + r(), y: y + r(), vx: (r() - 0.5) * 0.06, vy: 0.03, ay: 0, born: now, life: 4000, size: 0.07, colour: [1, 0.95, 0.85, 0.5], shape: SHAPE.dot, sway: r() * 6 }));
    if (s.weather === "rain" || s.weather === "storm") {
      const heavy = s.weather === "storm";
      emit("rain", s.outdoors, heavy ? 1.4 : 0.7, (x, y) => ({ x: x + r(), y: y - 0.6 + r() * 0.4, vx: heavy ? -1.2 : -0.6, vy: 6 + r() * 2, ay: 0, born: now, life: 220 + r() * 160, size: 0.32, colour: [0.7, 0.8, 1, 0.45], shape: SHAPE.streak }));
    }
    if (s.weather === "snow") emit("snow", s.outdoors, 0.3, (x, y) => ({ x: x + r(), y: y - 0.5 + r() * 0.4, vx: (r() - 0.5) * 0.15, vy: 0.35 + r() * 0.2, ay: 0, born: now, life: 2500 + r() * 1500, size: 0.09 + r() * 0.05, colour: [1, 1, 1, 0.85], shape: SHAPE.dot, sway: r() * 6 }));
    if (s.weather === "fog") emit("fog", s.outdoors, 0.03, (x, y) => ({ x: x + r(), y: y + r(), vx: 0.1 + r() * 0.1, vy: 0, ay: 0, born: now, life: 7000, size: 2.2, colour: [0.85, 0.87, 0.9, 0.12], shape: SHAPE.mist }));
  }

  /// A burst for something that happened, centred on its square.
  burst(happening: Happening, now: number) {
    const { x, y } = happening.entity;
    const cx = x + 0.5;
    const cy = y + 0.5;
    const r = Math.random;
    const spray = (count: number, make: (angle: number) => Omit<Particle, "ox" | "oy">) => {
      for (let i = 0; i < count && this.list.length < MAX; i++) this.list.push(made(make((i / count) * Math.PI * 2 + r() * 0.5)));
    };
    switch (happening.kind) {
      case "hurt":
        spray(12, (a) => ({ x: cx, y: cy, vx: Math.cos(a) * (1 + r()), vy: Math.sin(a) * (1 + r()) - 1, ay: 5, born: now, life: 550 + r() * 200, size: 0.1, colour: [0.9, 0.15, 0.12, 1], shape: SHAPE.dot }));
        break;
      case "healed":
        spray(12, (a) => ({ x: cx + Math.cos(a) * 0.35, y: cy + 0.2, vx: 0, vy: -0.7 - r() * 0.5, ay: 0, born: now + r() * 300, life: 900 + r() * 400, size: 0.2, colour: [0.45, 1, 0.55, 1], shape: SHAPE.sparkle }));
        break;
      case "levelled":
        spray(26, (a) => ({ x: cx, y: cy, vx: Math.cos(a) * 1.8, vy: Math.sin(a) * 1.8, ay: 0.6, born: now, life: 1100 + r() * 400, size: 0.22, colour: [1, 0.85, 0.35, 1], shape: SHAPE.sparkle }));
        break;
      case "condition": {
        const colour = CONDITIONS.find(([pattern]) => pattern.test(happening.condition))?.[1] ?? [0.75, 0.5, 1, 1];
        spray(16, (a) => ({ x: cx + Math.cos(a) * 0.5, y: cy + Math.sin(a) * 0.5, vx: -Math.cos(a) * 0.6, vy: -Math.sin(a) * 0.6 - 0.3, ay: 0, born: now, life: 800, size: 0.16, colour: [...colour] as Rgba, shape: SHAPE.sparkle }));
        break;
      }
      case "fell":
      case "gone":
        spray(10, (a) => ({ x: cx + Math.cos(a) * 0.2, y: cy + 0.25, vx: Math.cos(a) * 0.5, vy: -0.25 - r() * 0.2, ay: 0, born: now, life: 900 + r() * 300, size: 0.45, colour: [0.6, 0.58, 0.55, 0.45], shape: SHAPE.mist }));
        break;
    }
  }

  /// How strong a particle looks now: it fades in and out, and fireflies blink.
  static alpha(p: Particle, now: number): number {
    const t = (now - p.born) / p.life;
    if (t < 0) return 0;
    const fade = Math.min(1, t * 6, (1 - t) * 3);
    return p.blink ? fade * (0.5 + 0.5 * Math.sin((now - p.born) / 180)) ** 2 : fade;
  }

  /// Where a particle is drawn, with its sway.
  static offset(p: Particle, now: number): number {
    return p.sway === undefined ? 0 : Math.sin((now - p.born) / 600 + p.sway) * 0.12;
  }
}
