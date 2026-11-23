// Getting about the map, for moving by picking a square: which squares a character
// can reach in a round, and the way to one. Steps go eight ways, a diagonal only
// where neither side is blocked, over ground that can be stood on (as the engine's
// `impassable` says) and the party knows. Others stand in the way, except where the
// way ends.

import type { GameState } from "../types";

/// Squares a character moves in a round, as a fight counts them.
export const REACH = 6;

/// Ground nobody stands on (`dm_engine::state::impassable`), and darkness.
const BLOCKED = new Set(["#", "^", "~", "W", "T", "l", " "]);

type Square = { x: number; y: number };

const STEPS: [number, number][] = [
  [1, 0], [-1, 0], [0, 1], [0, -1],
  [1, 1], [1, -1], [-1, 1], [-1, -1],
];

function open(state: GameState, x: number, y: number): boolean {
  return x >= 0 && y >= 0 && x < state.width && y < state.height && !BLOCKED.has(state.rows[y]?.[x] ?? " ");
}

/// Who stands where, besides `who`, as keys: the fallen and things don't block.
function occupied(state: GameState, who: string): Set<string> {
  return new Set(
    state.entities
      .filter((entity) => entity.id !== who && entity.hp !== 0 && (entity.kind === "player" || entity.kind === "monster" || entity.kind === "npc"))
      .map((entity) => `${entity.x},${entity.y}`),
  );
}

/// Every square `who` can reach from where they stand, with how many steps each
/// takes, up to `limit` steps.
export function reachable(state: GameState, who: string, limit = REACH): Map<string, number> {
  const me = state.entities.find((entity) => entity.id === who);
  const found = new Map<string, number>();
  if (!me) return found;
  const blocked = occupied(state, who);
  found.set(`${me.x},${me.y}`, 0);
  let edge: Square[] = [{ x: me.x, y: me.y }];
  for (let steps = 1; steps <= limit && edge.length; steps++) {
    const next: Square[] = [];
    for (const square of edge) {
      for (const [dx, dy] of STEPS) {
        const x = square.x + dx;
        const y = square.y + dy;
        const key = `${x},${y}`;
        if (found.has(key) || !open(state, x, y) || blocked.has(key)) continue;
        // No squeezing between two blocked corners.
        if (dx && dy && (!open(state, square.x + dx, square.y) || !open(state, square.x, square.y + dy))) continue;
        found.set(key, steps);
        next.push({ x, y });
      }
    }
    edge = next;
  }
  return found;
}

/// The shortest way for `who` to `to`, both ends included, or null if there's
/// none. The square at the end may have someone on it (to walk up to them).
export function route(state: GameState, who: string, to: Square): Square[] | null {
  const me = state.entities.find((entity) => entity.id === who);
  if (!me) return null;
  const blocked = occupied(state, who);
  const goal = `${to.x},${to.y}`;
  const came = new Map<string, string | null>([[`${me.x},${me.y}`, null]]);
  const queue: Square[] = [{ x: me.x, y: me.y }];
  while (queue.length) {
    const square = queue.shift()!;
    const key = `${square.x},${square.y}`;
    if (key === goal) {
      const path: Square[] = [];
      for (let at: string | null = key; at; at = came.get(at) ?? null) {
        const [x, y] = at.split(",").map(Number);
        path.unshift({ x: x!, y: y! });
      }
      return path;
    }
    for (const [dx, dy] of STEPS) {
      const x = square.x + dx;
      const y = square.y + dy;
      const next = `${x},${y}`;
      if (came.has(next) || !open(state, x, y) || (blocked.has(next) && next !== goal)) continue;
      if (dx && dy && (!open(state, square.x + dx, square.y) || !open(state, square.x, square.y + dy))) continue;
      came.set(next, key);
      queue.push({ x, y });
    }
  }
  return null;
}

/// Which way a square lies from another, as a compass point, or "" for the same.
export function heading(from: Square, to: Square): string {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  if (!dx && !dy) return "";
  const angle = Math.atan2(-dy, dx);
  const points = ["east", "north-east", "north", "north-west", "west", "south-west", "south", "south-east"];
  return points[(Math.round(angle / (Math.PI / 4)) + 8) % 8]!;
}
