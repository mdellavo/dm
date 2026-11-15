// Who reads what: a narrator's voice for the story, by its tone, and a voice for
// each character who speaks, chosen by what they are and kept for them by their id.
// Kokoro has no setting for mood, so a voice's "tone" is its choice, its speed, a
// lower or higher pitch (`rate`, played slower or faster), and an `effect` for the
// uncanny: an echo for ghosts, a tinny radio for machines.
//
// Every voice here must be one the server serves (`FILES` in dm-server's tts.rs).

import type { Entity } from "../types";

export type Effect = "echo" | "radio" | null;

export interface Cast {
  voice: string;
  /// Kokoro's speed: 1 is its own.
  speed: number;
  /// Played this much faster (higher) or slower (deeper). 1 is as made.
  rate: number;
  effect: Effect;
}

/// The narrator voices offered, best first (the model card's grades).
export const NARRATORS: { id: string; label: string }[] = [
  { id: "story", label: "Suits the story" },
  { id: "af_heart", label: "Heart (American)" },
  { id: "af_bella", label: "Bella (American)" },
  { id: "bf_emma", label: "Emma (British)" },
  { id: "bm_george", label: "George (British)" },
  { id: "am_michael", label: "Michael (American)" },
  { id: "bm_fable", label: "Fable (British)" },
];

/// The narrator for a tone (`dm_server::prompts::tone_for`), when it suits the story.
const BY_TONE: Record<string, Cast> = {
  comedy: plain("af_heart", 1.05),
  whimsical: plain("af_heart"),
  adventure: plain("bm_george"),
  intrigue: plain("bf_emma", 0.97),
  mystery: plain("bf_emma", 0.95),
  eerie: plain("bm_fable", 0.92),
  horror: plain("bm_george", 0.9),
  "dungeon crawl": plain("am_michael"),
  survival: plain("am_michael", 0.97),
};

export function narrator(choice: string, tone: string | null): Cast {
  if (choice !== "story" && NARRATORS.some((narrator) => narrator.id === choice)) return plain(choice);
  return BY_TONE[tone ?? ""] ?? BY_TONE.adventure!;
}

const WOMEN = ["af_bella", "af_nicole", "af_sarah", "af_kore", "af_aoede", "bf_isabella", "bf_alice", "bf_lily"];
const MEN = ["am_michael", "am_fenrir", "am_puck", "am_echo", "am_eric", "am_liam", "bm_lewis", "bm_daniel", "bm_fable"];

/// Who and what sound how, first match first, by look and name together.
const KINDS: [RegExp, (seed: number) => Cast][] = [
  [/santa|jolly/, () => plain("am_santa")],
  [/ghost|wraith|spirit|phantom|banshee|spectre|specter|lich/, (seed) => ({ ...plain(pick(["bf_alice", "bm_lewis"], seed), 0.9), rate: 0.9, effect: "echo" })],
  [/robot|mech|android|drone|turret|computer|terminal|\bai\b/, () => ({ ...plain("am_echo", 0.95), effect: "radio" })],
  [/dragon|troll|ogre|giant|demon|minotaur|cyclops|golem|treant|yeti|bear|beast/, () => ({ ...plain("am_onyx", 0.85), rate: 0.78 })],
  [/orc|werewolf|wolf|brute|zombie|ghoul|bog/, () => ({ ...plain("am_fenrir", 0.92), rate: 0.86 })],
  [/goblin|imp|kobold|gnome|rat|bat|pixie|fairy|sprite|mouse/, () => ({ ...plain("am_puck", 1.1), rate: 1.18 })],
  [/vampire|cultist|wizard|witch|warlock|necromancer/, (seed) => plain(pick(["bm_fable", "bf_isabella"], seed), 0.95)],
  [/old-woman|old woman|grandmother|granny|crone|hag/, () => plain("bf_lily", 0.88)],
  [/old-man|old man|grandfather|elder|hermit|sage/, () => plain("bm_lewis", 0.88)],
  [/\b(woman|girl|lady|queen|princess|mother|sister|priestess|wife|maid|she|her)\b/, (seed) => plain(pick(WOMEN, seed))],
  [/\b(man|boy|lord|king|prince|father|brother|priest|husband|knight|guard|soldier|he|his)\b/, (seed) => plain(pick(MEN, seed))],
];

/// The voice for a character, the same every time for the same one, and never the
/// narrator's.
export function character(entity: Entity | undefined, id: string, narratorVoice: string): Cast {
  const seed = hash(id);
  const words = `${entity?.look ?? ""} ${entity?.name ?? ""} ${entity?.description ?? ""}`.toLowerCase();
  for (const [pattern, cast] of KINDS) if (pattern.test(words)) return cast(seed);
  // Anyone else, like a player's character: a voice of their own from either list.
  const anyone = [...WOMEN, ...MEN].filter((voice) => voice !== narratorVoice);
  const monster = entity?.kind === "monster";
  const cast = plain(pick(anyone, seed));
  return monster ? { ...cast, rate: 0.9 } : cast;
}

function plain(voice: string, speed = 1): Cast {
  return { voice, speed, rate: 1, effect: null };
}

function pick<T>(list: T[], seed: number): T {
  return list[seed % list.length]!;
}

function hash(text: string): number {
  let value = 2166136261;
  for (let i = 0; i < text.length; i++) value = Math.imul(value ^ text.charCodeAt(i), 16777619);
  return value >>> 0;
}
