// Fog of war, as the server sends it: the party's view of the world, with ground
// it hasn't explored already turned to darkness and anything out of sight left
// out. What's left to draw is ground it remembers but can't see now, which the map's
// light (`map/lighting.ts`) shows as a dim memory.

import type { GameState } from "./types";

const bit = (row: number | undefined, x: number) => ((row ?? 0) >>> x) & 1;

/// Whether a square is remembered but not in sight now.
export function remembered(state: GameState, x: number, y: number): boolean {
  if (!state.explored?.length) return false;
  return bit(state.explored[y], x) === 1 && bit(state.visible?.[y], x) === 0;
}

/// Whether a square is in the party's sight now. A world without fog is all in sight.
export function visible(state: GameState, x: number, y: number): boolean {
  if (!state.explored?.length) return true;
  return bit(state.visible?.[y], x) === 1;
}

/// How many squares the party has explored, which falls when they reach a new map.
export function exploredCount(state: GameState): number {
  return (state.explored ?? []).reduce((sum, row) => {
    let count = 0;
    for (let bits = row >>> 0; bits; bits &= bits - 1) count++;
    return sum + count;
  }, 0);
}
