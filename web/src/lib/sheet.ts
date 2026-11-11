// Reading a character's sheet: ability modifiers, progress to the next level, and
// the actions a player can take with what's on it. The DM keeps the sheet; these
// actions only fill the action box, like the command palette's.

import type { Ability, Entity, Sheet } from "./types";

export const ABILITIES: { id: Ability; short: string; name: string }[] = [
  { id: "str", short: "Str", name: "Strength" },
  { id: "dex", short: "Dex", name: "Dexterity" },
  { id: "con", short: "Con", name: "Constitution" },
  { id: "int", short: "Int", name: "Intelligence" },
  { id: "wis", short: "Wis", name: "Wisdom" },
  { id: "cha", short: "Cha", name: "Charisma" },
];

/// The XP each level starts at, from level 1, as in `dm_engine::sheet::LEVEL_XP`.
export const LEVEL_XP = [0, 300, 900, 2700, 6500, 14000, 23000, 34000, 48000, 64000, 85000, 100000, 120000, 140000, 165000, 195000, 225000, 265000, 305000, 355000];

/// The modifier for an ability score: 10 and 11 are +0, and each two more or less is one.
export function modifier(score: number): number {
  return Math.floor((score - 10) / 2);
}

export function signed(value: number): string {
  return value >= 0 ? `+${value}` : `−${-value}`;
}

/// How far a character is from their next level: XP into this level, out of what
/// it takes. `null` at the top level.
export function progress(sheet: Sheet): { into: number; needed: number; next: number } | null {
  const level = Math.min(Math.max(sheet.level, 1), LEVEL_XP.length);
  const next = LEVEL_XP[level];
  if (next === undefined) return null;
  const start = LEVEL_XP[level - 1] ?? 0;
  return { into: Math.max(0, Math.min(sheet.xp, next) - start), needed: next - start, next };
}

export function isEquipped(sheet: Sheet | undefined, item: string): boolean {
  return !!sheet?.equipped?.some((held) => held.toLowerCase() === item.toLowerCase());
}

export interface ItemAction {
  label: string;
  text: string;
}

/// What can be done with something you carry, as actions for the box.
export function itemActions(me: Entity, item: string, allies: Entity[]): { main: ItemAction[]; give: ItemAction[] } {
  const equipped = isEquipped(me.sheet, item);
  return {
    main: [
      { label: "Use", text: `Use ${item}` },
      equipped ? { label: "Put away", text: `Put away ${item}` } : { label: "Equip", text: `Equip ${item}` },
      { label: "Drop", text: `Drop ${item}` },
    ],
    give: allies.map((ally) => ({ label: ally.name, text: `Give ${item} to ${ally.name}` })),
  };
}
