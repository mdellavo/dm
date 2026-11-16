// The command palette's commands: ready-made actions for this round and this game,
// so a player can pick one (and change it) instead of typing it all out.
//
// They come from what the DM suggested at the end of the last round, what's near
// your character on the map, your talents, what you carry, and who in the party is
// hurt, with a few that fit anywhere. Picking one sends it as the player's action,
// like typing it and pressing Act.

import { itemDescription } from "./look";
import type { Entity, GameView } from "./types";

export type Group = "dm" | "near" | "talent" | "pack" | "party" | "any";

export interface Command {
  text: string;
  group: Group;
  icon: string;
  /// A little more about it: how far away, or what an item is.
  hint?: string;
}

export const GROUPS: Record<Group, string> = {
  dm: "Suggested by the DM",
  near: "Around you",
  talent: "Your talents",
  pack: "In your pack",
  party: "Your party",
  any: "Anything",
};

/// How many things nearby get a command, nearest first.
const NEAR = 6;
/// Within this many squares, a monster counts as a fight.
const FIGHTING = 3;

/// Squares between two things on the map, counting diagonal steps as one.
function distance(a: Entity, b: Entity): number {
  return Math.max(Math.abs(a.x - b.x), Math.abs(a.y - b.y));
}

function away(squares: number): string {
  return squares <= 1 ? "next to you" : `${squares} squares away`;
}

function verb(entity: Entity): { text: string; icon: string } {
  switch (entity.kind) {
    case "monster":
      return { text: `Attack ${entity.name}`, icon: "⚔️" };
    case "npc":
      return { text: `Talk to ${entity.name}`, icon: "💬" };
    case "item":
      return { text: `Pick up ${entity.name}`, icon: "✋" };
    default:
      return { text: `Examine ${entity.name}`, icon: "🔍" };
  }
}

/// Everything on offer for you this round, in the order it's shown.
export function commands(game: GameView): Command[] {
  const state = game.state;
  const me = state.entities.find((entity) => entity.id === game.me.entity_id);
  const found: Command[] = [];

  const latest = game.rounds[game.rounds.length - 1];
  for (const suggestion of latest?.suggestions ?? []) found.push({ text: suggestion, group: "dm", icon: "✨" });

  if (me) {
    const others = state.entities
      .filter((entity) => entity.id !== me.id && entity.kind !== "player" && !(entity.kind === "monster" && entity.hp === 0))
      .map((entity) => ({ entity, squares: distance(me, entity) }))
      .sort((a, b) => a.squares - b.squares)
      .slice(0, NEAR);
    for (const { entity, squares } of others) found.push({ ...verb(entity), group: "near", hint: entity.description ? `${away(squares)} · ${entity.description}` : away(squares) });

    for (const talent of me.sheet?.talents ?? []) found.push({ text: `Use ${talent.name}`, group: "talent", icon: "✴️", hint: talent.description });

    for (const item of me.items ?? []) found.push({ text: `Use ${item}`, group: "pack", icon: "🎒", hint: itemDescription(state, item) });

    for (const ally of state.entities.filter((entity) => entity.kind === "player" && entity.id !== me.id)) {
      const hurt = ally.hp !== undefined && ally.max_hp !== undefined && ally.hp < ally.max_hp;
      if (hurt) found.push({ text: `Help ${ally.name}`, group: "party", icon: "🩹", hint: `${ally.hp} / ${ally.max_hp} hp` });
      else if (distance(me, ally) > 2) found.push({ text: `Go to ${ally.name}`, group: "party", icon: "👣", hint: away(distance(me, ally)) });
    }

    const fighting = state.entities.some((entity) => entity.kind === "monster" && entity.hp !== 0 && distance(me, entity) <= FIGHTING);
    if (fighting) {
      found.push({ text: "Defend myself", group: "any", icon: "🛡️" }, { text: "Fall back", group: "any", icon: "↩️" });
    }
  }
  found.push(
    { text: "Look around", group: "any", icon: "👀" },
    { text: "Search the area", group: "any", icon: "🔦" },
    { text: "Move carefully ahead", group: "any", icon: "👣" },
    { text: "Hide", group: "any", icon: "🫥" },
    { text: "Rest for a moment", group: "any", icon: "⏸️" },
  );

  // The same action twice is offered once, where it first appears.
  const seen = new Set<string>();
  return found.filter((command) => {
    const key = command.text.toLowerCase();
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

/// Commands whose text has every word typed, in any order.
export function filter(all: Command[], query: string): Command[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return all;
  return all.filter((command) => {
    const text = `${command.text} ${command.hint ?? ""}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
}

/// Adds a picked command to what's already written: it replaces nothing, so a
/// player can string a few together.
export function addTo(text: string, command: string): string {
  const before = text.trimEnd();
  if (!before) return command;
  return `${before}${/[.!?;,]$/.test(before) ? "" : "."} ${command}`;
}
