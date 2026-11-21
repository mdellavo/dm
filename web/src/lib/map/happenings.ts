// What a round did to the world, as the map shows it: who was hurt or healed, who
// levelled up, who fell, what gained a condition, and what vanished where the party
// could see. The renderer bursts and flashes for these; MapView floats the numbers.

import { exploredCount } from "../fog";
import type { Entity, GameState } from "../types";
import { known } from "./lighting";

export type Happening =
  | { kind: "hurt"; entity: Entity; amount: number }
  | { kind: "healed"; entity: Entity; amount: number }
  | { kind: "levelled"; entity: Entity; level: number }
  | { kind: "condition"; entity: Entity; condition: string }
  | { kind: "fell"; entity: Entity }
  | { kind: "gold"; entity: Entity; amount: number }
  | { kind: "found"; entity: Entity; item: string }
  | { kind: "gone"; entity: Entity };

/// Whether the party is somewhere else now: another map, not just more of this one.
export function newArea(before: GameState, after: GameState): boolean {
  if (before.width !== after.width || before.height !== after.height) return true;
  if (after.explored?.length && before.explored?.length) return exploredCount(after) < exploredCount(before);
  return before.rows.join("\n") !== after.rows.join("\n");
}

/// How much money someone has: their gold, coins and silver, together.
export function gold(entity: Entity): number {
  return Object.entries(entity.stats ?? {})
    .filter(([stat]) => /gold|coin|silver|credit|cash|money/i.test(stat))
    .reduce((sum, [, value]) => sum + value, 0);
}

export function happenings(before: GameState | null, after: GameState): Happening[] {
  if (!before || newArea(before, after)) return [];
  const was = new Map(before.entities.map((entity) => [entity.id, entity]));
  const found: Happening[] = [];
  for (const entity of after.entities) {
    const old = was.get(entity.id);
    was.delete(entity.id);
    if (!old) continue;
    if (old.hp !== undefined && entity.hp !== undefined && entity.hp !== old.hp) {
      if (entity.hp < old.hp) found.push({ kind: "hurt", entity, amount: old.hp - entity.hp });
      else found.push({ kind: "healed", entity, amount: entity.hp - old.hp });
      if (entity.hp === 0) found.push({ kind: "fell", entity });
    }
    const richer = gold(entity) - gold(old);
    if (richer > 0) found.push({ kind: "gold", entity, amount: richer });
    // Things gained: what they carry now that they didn't, one of each name.
    if (entity.kind === "player" || entity.kind === "npc") {
      const had = [...(old.items ?? [])];
      for (const item of entity.items ?? []) {
        const at = had.findIndex((held) => held.toLowerCase() === item.toLowerCase());
        if (at >= 0) had.splice(at, 1);
        else found.push({ kind: "found", entity, item });
      }
    }
    const level = entity.sheet?.level ?? 1;
    if (old.sheet && level > (old.sheet.level ?? 1)) found.push({ kind: "levelled", entity, level });
    const had = new Set(old.sheet?.conditions ?? []);
    for (const condition of entity.sheet?.conditions ?? []) {
      if (!had.has(condition)) found.push({ kind: "condition", entity, condition });
    }
  }
  // Out of sight isn't gone: only what vanished from ground the party can see.
  for (const entity of was.values()) {
    const living = entity.kind === "monster" || entity.kind === "npc";
    if (living && known(after, entity.x, entity.y) === 1) found.push({ kind: "gone", entity });
  }
  return found;
}
