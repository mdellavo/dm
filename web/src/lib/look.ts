// How things are coloured and marked until the WebGL map draws them from tiles.

import type { Entity, GameState, Kind } from "./types";

export const PLAYER_COLOURS = ["#5aa9e6", "#f2a541", "#8bd17c", "#c792ea", "#ef6f6c", "#4ecdc4"];

const KIND_COLOURS: Record<Kind, string> = {
  player: "#5aa9e6",
  monster: "#d64545",
  npc: "#f08cb5",
  item: "#d4af37",
  feature: "#b06fd8",
};

export const TILES: Record<string, { name: string; colour: string; glyph?: string }> = {
  ".": { name: "grass", colour: "#4f7a45" },
  ",": { name: "dirt or path", colour: "#8a6a45" },
  _: { name: "stone floor", colour: "#77746e" },
  "#": { name: "wall", colour: "#3a3836" },
  "^": { name: "rock or mountain", colour: "#6b5e55", glyph: "▲" },
  T: { name: "tree", colour: "#2f5a2d", glyph: "♣" },
  "~": { name: "water", colour: "#3a72b0", glyph: "≈" },
  "+": { name: "door", colour: "#a0682f", glyph: "▯" },
  c: { name: "cave mouth", colour: "#24201e", glyph: "◖" },
  "*": { name: "glowing or magical spot", colour: "#7d5bd6", glyph: "✦" },
  s: { name: "sand or beach", colour: "#d6c08a" },
  S: { name: "snow or ice", colour: "#e6edf3" },
  m: { name: "mud or swamp", colour: "#4b3e2a" },
  l: { name: "lava", colour: "#e8521a", glyph: "≋" },
  f: { name: "farmland or crops", colour: "#6a5a2a", glyph: "≡" },
  "=": { name: "paved road or cobbles", colour: "#8a8782" },
  w: { name: "wooden floor or deck", colour: "#8a5e36" },
  r: { name: "rug or carpet", colour: "#7a2632" },
  b: { name: "bridge", colour: "#9a6b3c", glyph: "═" },
  W: { name: "deep water", colour: "#1f4a86", glyph: "≈" },
  h: { name: "high ground: a hill, ledge, or raised platform", colour: "#6f8f4f", glyph: "◢" },
  " ": { name: "darkness or unexplored", colour: "#0d0d10" },
};

export function tile(char: string) {
  return TILES[char] ?? { name: "unknown", colour: "#222" };
}

/// Each player's colour, by the order their characters are on the map.
export function playerColour(state: GameState, entityId: string): string {
  const players = state.entities.filter((entity) => entity.kind === "player");
  const index = players.findIndex((entity) => entity.id === entityId);
  return PLAYER_COLOURS[(index < 0 ? 0 : index) % PLAYER_COLOURS.length]!;
}

export function colour(state: GameState, entity: Entity): string {
  if (entity.hp === 0) return "#6e6e6e";
  return entity.kind === "player" ? playerColour(state, entity.id) : KIND_COLOURS[entity.kind];
}

/// Words a name's letter skips, so "The Pilot" is P, not T.
const LEADING = /^(the|a|an)\s+/i;

/// One or two characters to mark each entity: its initial, numbered when several
/// share one, like W1 and W2 for two wolves. Players are numbered among themselves,
/// since they're told apart by colour, and places have no letter at all.
export function markers(state: GameState): Map<string, string> {
  const marks = new Map<string, string>();
  const groups = [state.entities.filter((entity) => entity.kind === "player"), state.entities.filter((entity) => entity.kind !== "player" && entity.kind !== "feature")];
  for (const group of groups) {
    const byInitial = new Map<string, Entity[]>();
    for (const entity of group) {
      const initial = (entity.name.trim().replace(LEADING, "").match(/[\p{L}\p{N}]/u)?.[0] ?? "?").toUpperCase();
      byInitial.set(initial, [...(byInitial.get(initial) ?? []), entity]);
    }
    for (const [initial, entities] of byInitial) {
      entities.forEach((entity, index) => marks.set(entity.id, entities.length > 1 ? `${initial}${index + 1}` : initial));
    }
  }
  return marks;
}

export function health(entity: Entity): { ratio: number; tone: "good" | "hurt" | "bad" | "down" } {
  const max = Math.max(entity.max_hp ?? entity.hp ?? 1, 1);
  const hp = Math.max(entity.hp ?? max, 0);
  const ratio = hp / max;
  return { ratio, tone: hp === 0 ? "down" : ratio <= 1 / 3 ? "bad" : ratio <= 2 / 3 ? "hurt" : "good" };
}

/// The DM's description of a carried item, if there is one.
export function itemDescription(state: GameState, item: string): string | undefined {
  return state.item_descriptions?.[item.trim().toLowerCase()];
}
