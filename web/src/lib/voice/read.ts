// Reading a round aloud: the narration in the narrator's voice, then each line said
// on the map in its speaker's (`cast.ts`), unless characters' voices are off.

import { sound } from "../sound.svelte";
import type { GameState, PlayedRound } from "../types";
import { character, narrator } from "./cast";
import { speaker, type Line } from "./speaker.svelte";

/// Reads a round aloud, stopping whatever was being read. `tone` is the game's.
export function readRound(round: PlayedRound, state: GameState, tone: string | null) {
  const voices = speaker.voices;
  const teller = narrator(sound.narrator, tone, voices);
  const lines: Line[] = [{ text: round.narration, cast: teller }];
  if (sound.characters) {
    for (const said of round.speech ?? []) {
      const who = state.entities.find((entity) => entity.id === said.id);
      lines.push({ text: said.line, cast: character(who, said.id, teller.voice, voices) });
    }
  }
  speaker.read(lines);
}
