// What a creature sounds like when it appears: a howl for a wolf, a roar for a
// dragon, a hiss for a snake. Chosen by its look, or by its name for one without.

import type { Entity } from "./types";

/// Each voice and the looks and words that use it, first match first.
const VOICES: [string, RegExp][] = [
  ["voice-howl", /wolf|werewolf|hound|jackal|coyote/],
  ["voice-bark", /dog|boar|hyena/],
  ["voice-roar-1", /dragon|wyvern|drake|bear|yeti|lion|tiger|minotaur|cyclops/],
  ["voice-roar-2", /demon|beast|treant|behemoth|giant/],
  ["voice-troll", /troll|ogre|golem/],
  ["voice-grunt-1", /orc|goblin|bandit|brute|thug|cultist|raider|pirate/],
  ["voice-grunt-2", /imp|kobold|gnoll|hobgoblin/],
  ["voice-ghost-1", /ghost|wraith|spirit|phantom|banshee|spectre|specter/],
  ["voice-ghost-2", /vampire|lich|floating-eye|shadow/],
  ["voice-monster-1", /zombie|ghoul|skeleton|mummy|undead|bog-monster/],
  ["voice-alien-1", /alien(?!-)|xeno|alien-tentacled|tentacle/],
  ["voice-alien-2", /alien-brute|alien-flyer|mutant/],
  ["voice-robot", /robot|mech|drone|android|turret|machine/],
  ["voice-bug-1", /spider|beetle|scorpion|insect|ant\b/],
  ["voice-bug-2", /giant-bee|bee|wasp|swarm|fly\b/],
  ["voice-slime", /slime|ooze|jelly|blob|mushroom/],
  ["voice-hiss", /snake|serpent|naga|lizard|basilisk|cat\b/],
  ["voice-squeak", /rat|bat|mouse/],
  ["voice-breath", /mimic|lurker|stalker/],
];

/// The sound a monster makes, or the plain one for a monster nothing matches.
export function voiceOf(entity: Entity): string {
  const words = `${entity.look ?? ""} ${entity.name}`.toLowerCase();
  for (const [voice, pattern] of VOICES) if (pattern.test(words)) return voice;
  return "voice-monster-2";
}
