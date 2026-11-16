// Who reads what, with the device's own voices (the Web Speech API): a narrator for
// the story, by its tone or the player's pick, and a voice for each character who
// speaks, chosen by what they are and kept for them by their id. A voice's "tone"
// is which voice it is, its pitch and its speed.
//
// Devices name their voices differently and say nothing of who they sound like, so
// voices are sorted by their names: men and women from the names the big platforms
// use, and the best of them (Siri, "Premium", "Enhanced", "Natural", Google's) first.

import type { Entity } from "../types";

export interface Cast {
  /// The voice's name, or null for the device's default.
  voice: string | null;
  /// 0 to 2; 1 is the voice's own.
  pitch: number;
  /// 0.1 to 10; 1 is the voice's own.
  rate: number;
}

const WOMEN =
  /samantha|karen|moira|tessa|victoria|allison|\bava\b|susan|zoe|serena|fiona|kate|veena|nicky|joelle|female|google us english|zira|aria|jenny|libby|sonia|natasha|emma|amy|joanna|kendra|kimberly|salli|ivy|olivia|catherine|heather|ruby|hazel|susie/i;
const MEN =
  /\balex\b|daniel|oliver|\btom\b|aaron|arthur|gordon|rishi|\blee\b|evan|nathan|\bmale\b|david|guy|mark|ryan|thomas|george|brian|matthew|joey|justin|russell|william|james/i;
/// Old robotic voices (MacInTalk's and Eloquence's), used only if there's nothing
/// else: they're what make a device's reading sound like a machine.
const ROBOTIC = /^(albert|fred|junior|ralph|kathy|eddy|flo|grandma|grandpa|reed|rocko|sandy|shelley)\b/i;
/// Novelty voices some systems have, kept for the creatures they suit.
const NOVELTY = /bad news|bells|boing|bubbles|cellos|wobble|zarvox|trinoids|whisper|jester|organ|superstar|bahh|good news|hysterical|deranged|pipe organ/i;
/// Signs of a better voice in its name.
const BETTER = /siri|premium|enhanced|natural|neural|google|online/i;

export interface Voices {
  all: SpeechSynthesisVoice[];
  /// Every English voice (but the novelty ones), best first.
  english: SpeechSynthesisVoice[];
  women: SpeechSynthesisVoice[];
  men: SpeechSynthesisVoice[];
  /// The best English voice for the narrator.
  best: SpeechSynthesisVoice | null;
}

/// The device's English voices, sorted into women and men, best first.
export function sortVoices(voices: SpeechSynthesisVoice[]): Voices {
  const all = voices.filter((voice) => voice.lang.toLowerCase().startsWith("en") && !NOVELTY.test(voice.name));
  const better = all.filter((voice) => !ROBOTIC.test(voice.name));
  const english = better.length ? better : all;
  const score = (voice: SpeechSynthesisVoice) =>
    (BETTER.test(voice.name) ? 4 : 0) + (/^en[-_](us|gb)/i.test(voice.lang) ? 2 : 0) + (voice.localService ? 1 : 0) + (voice.default ? 1 : 0);
  const ranked = [...english].sort((a, b) => score(b) - score(a) || a.name.localeCompare(b.name));
  return {
    all: voices,
    english: ranked,
    women: ranked.filter((voice) => WOMEN.test(voice.name) && !MEN.test(voice.name)),
    men: ranked.filter((voice) => MEN.test(voice.name)),
    best: ranked[0] ?? null,
  };
}

/// The narrator for a tone (`dm_server::prompts::tone_for`): who reads, and how.
const BY_TONE: Record<string, { who: "woman" | "man" | "best"; pitch: number; rate: number }> = {
  comedy: { who: "woman", pitch: 1.05, rate: 1.05 },
  whimsical: { who: "woman", pitch: 1.05, rate: 1 },
  adventure: { who: "man", pitch: 1, rate: 1 },
  intrigue: { who: "woman", pitch: 0.95, rate: 0.95 },
  mystery: { who: "woman", pitch: 0.95, rate: 0.92 },
  eerie: { who: "man", pitch: 0.85, rate: 0.88 },
  horror: { who: "man", pitch: 0.8, rate: 0.88 },
  "dungeon crawl": { who: "man", pitch: 0.95, rate: 1 },
  survival: { who: "man", pitch: 0.95, rate: 0.97 },
};

/// The narrator: the voice the player picked, or one suiting the story's tone.
export function narrator(choice: string, tone: string | null, voices: Voices): Cast {
  const style = BY_TONE[tone ?? ""] ?? BY_TONE.adventure!;
  if (choice !== "story" && voices.all.some((voice) => voice.name === choice)) return { voice: choice, pitch: 1, rate: style.rate };
  const pool = style.who === "woman" ? voices.women : style.who === "man" ? voices.men : [];
  return { voice: (pool[0] ?? voices.best)?.name ?? null, pitch: style.pitch, rate: style.rate };
}

/// Who and what sound how, first match first, by look, name and description.
const KINDS: [RegExp, { who: "woman" | "man" | "any"; pitch: number; rate: number; novelty?: RegExp }][] = [
  [/ghost|wraith|spirit|phantom|banshee|spectre|specter|lich/, { who: "any", pitch: 0.7, rate: 0.82, novelty: /whisper/i }],
  [/robot|mech|android|drone|turret|computer|terminal|\bai\b/, { who: "man", pitch: 0.6, rate: 1.05, novelty: /zarvox|trinoids/i }],
  [/dragon|troll|ogre|giant|demon|minotaur|cyclops|golem|treant|yeti|bear|beast/, { who: "man", pitch: 0.2, rate: 0.82 }],
  [/orc|werewolf|wolf|brute|zombie|ghoul|bog/, { who: "man", pitch: 0.45, rate: 0.9 }],
  [/goblin|imp|kobold|gnome|rat|bat|pixie|fairy|sprite|mouse/, { who: "any", pitch: 1.75, rate: 1.2 }],
  [/vampire|cultist|wizard|witch|warlock|necromancer/, { who: "any", pitch: 0.85, rate: 0.92 }],
  [/old-woman|old woman|grandmother|granny|crone|hag/, { who: "woman", pitch: 0.8, rate: 0.85 }],
  [/old-man|old man|grandfather|elder|hermit|sage/, { who: "man", pitch: 0.75, rate: 0.85 }],
  [/\b(woman|girl|lady|queen|princess|mother|sister|priestess|wife|maid|she|her)\b/, { who: "woman", pitch: 1, rate: 1 }],
  [/\b(man|boy|lord|king|prince|father|brother|priest|husband|knight|guard|soldier|he|his)\b/, { who: "man", pitch: 1, rate: 1 }],
];

/// The voice for a character: the same every time for the same one, and not the
/// narrator's when there's another to choose.
export function character(entity: Entity | undefined, id: string, narratorVoice: string | null, voices: Voices): Cast {
  const seed = hash(id);
  const words = `${entity?.look ?? ""} ${entity?.name ?? ""} ${entity?.description ?? ""}`.toLowerCase();
  const kind = KINDS.find(([pattern]) => pattern.test(words))?.[1];
  // A little of their own pitch and pace, so two of a kind don't sound the same.
  const wobble = ((seed >> 8) % 11) / 100 - 0.05;
  if (kind?.novelty) {
    const odd = voices.all.find((voice) => kind.novelty!.test(voice.name));
    if (odd) return { voice: odd.name, pitch: 1, rate: kind.rate };
  }
  const who = kind?.who ?? "any";
  let pool = who === "woman" ? voices.women : who === "man" ? voices.men : voices.english;
  if (!pool.length) pool = voices.english;
  const others = pool.filter((voice) => voice.name !== narratorVoice);
  if (others.length) pool = others;
  const voice = pool.length ? pool[seed % pool.length]!.name : narratorVoice;
  const pitch = (kind?.pitch ?? 1) + wobble;
  return { voice, pitch: Math.min(2, Math.max(0, pitch)), rate: (kind?.rate ?? 1) * (1 + wobble / 2) };
}

function hash(text: string): number {
  let value = 2166136261;
  for (let i = 0; i < text.length; i++) value = Math.imul(value ^ text.charCodeAt(i), 16777619);
  return value >>> 0;
}
