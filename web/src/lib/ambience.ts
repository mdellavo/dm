// The ambience for where the party is: woods over grass and trees, a river by the
// water, rain or snow in the weather, fire by a campfire, a hum aboard a ship, and
// the hush of a cave indoors. Worked out from the ground the party can see now, so
// it changes as they walk from a wood into a cave.

import type { Bed } from "./sound.svelte";
import type { GameState } from "./types";
import { visible } from "./fog";
import { isOutdoors, lightOf } from "./map/lighting";

/// What each kind of ground sounds like, and how much.
const GROUND: Record<string, Partial<Record<Bed, number>>> = {
  ".": { woods: 1 },
  T: { woods: 1.4 },
  h: { woods: 0.6, wind: 0.4 },
  f: { woods: 0.7 },
  "~": { river: 1, stream: 0.4 },
  W: { river: 1.2 },
  b: { river: 0.6 },
  m: { stream: 0.6, woods: 0.3 },
  s: { river: 0.6, wind: 0.5 },
  S: { snow: 1 },
  "^": { wind: 0.9 },
  ",": { wind: 0.5, woods: 0.3 },
  "=": { city: 0.8 },
  _: { cave: 0.8 },
  "#": { cave: 0.5 },
  c: { cave: 1.2 },
  w: { cave: 0.3 },
  r: { cave: 0.2 },
  l: { fire: 1.2, wind: 0.3 },
};

/// The beds to play for what the party sees, each 0 to 1, for a game in the
/// tileset `tileset` (the future hums).
export function ambienceFor(state: GameState, tileset: string | null): Partial<Record<Bed, number>> {
  const totals = new Map<Bed, number>();
  let seen = 0;
  const add = (bed: Bed, amount: number) => totals.set(bed, (totals.get(bed) ?? 0) + amount);
  const scifi = tileset === "kenney-scifi";
  const present = tileset === "present-day";
  for (let y = 0; y < state.height; y++) {
    for (let x = 0; x < state.width; x++) {
      const char = state.rows[y]?.[x] ?? " ";
      if (char === " " || !visible(state, x, y)) continue;
      seen++;
      for (const [bed, amount] of Object.entries(GROUND[char] ?? {}) as [Bed, number][]) {
        // Indoors in the future is a ship's hum, and in the present a town's.
        if (bed === "cave" && scifi) add("hum", amount);
        else if (bed === "cave" && present) add("city", amount * 0.4);
        else add(bed, amount);
      }
    }
  }
  const beds: Partial<Record<Bed, number>> = {};
  if (!seen) return beds;
  for (const [bed, total] of totals) beds[bed] = Math.min(1, (total / seen) * 1.8);
  // Fire nearby: a campfire, brazier or torch in sight.
  const fires = [...state.entities.filter((entity) => lightOf(entity) === "fire"), ...(state.props ?? []).filter((prop) => /fire|brazier|torch|fireplace/.test(prop.look))].filter((thing) => visible(state, thing.x, thing.y)).length;
  if (fires) beds.fire = Math.min(1, (beds.fire ?? 0) + 0.35 + fires * 0.15);
  // The weather, over open ground.
  const open = outdoorShare(state);
  const weather = state.weather ?? "";
  if (open > 0.2) {
    if (weather === "rain") beds.rain = Math.min(1, 0.4 + open);
    if (weather === "storm") beds.storm = Math.min(1, 0.5 + open);
    if (weather === "snow") beds.snow = Math.max(beds.snow ?? 0, Math.min(1, 0.3 + open));
    if (weather === "rain" || weather === "storm") beds.woods = (beds.woods ?? 0) * 0.3;
  }
  if (scifi && !beds.hum) beds.hum = 0.25;
  return beds;
}

/// The share of the ground in sight that's under the sky.
function outdoorShare(state: GameState): number {
  let seen = 0;
  let open = 0;
  for (let y = 0; y < state.height; y++) {
    for (let x = 0; x < state.width; x++) {
      const char = state.rows[y]?.[x] ?? " ";
      if (char === " " || !visible(state, x, y)) continue;
      seen++;
      if (isOutdoors(char)) open++;
    }
  }
  return seen ? open / seen : 0;
}
