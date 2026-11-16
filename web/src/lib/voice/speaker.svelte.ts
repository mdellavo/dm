// Reads lines aloud with the device's own voices, each line as `cast.ts` casts it:
// the narration, then what characters said. Lines are spoken a sentence at a time,
// since some browsers (Chrome with Google's voices) stop a long utterance part way.
// The music dips while anyone speaks.

import { sound } from "../sound.svelte";
import { sortVoices, type Cast, type Voices } from "./cast";

export interface Line {
  text: string;
  cast: Cast;
}

class Speaker {
  readonly supported = typeof window !== "undefined" && "speechSynthesis" in window;
  /// The device's voices, sorted, once it has said what they are.
  voices = $state<Voices>(sortVoices([]));
  #speaking = 0;

  constructor() {
    if (!this.supported) return;
    const load = () => (this.voices = sortVoices(speechSynthesis.getVoices()));
    load();
    // Some browsers list their voices only after a moment.
    speechSynthesis.addEventListener?.("voiceschanged", load);
    // iPhones and iPads let a page speak only once it has spoken during a tap, and
    // rounds arrive without one, so a silent word is said on the first tap or key.
    const unlock = () => {
      const hush = new SpeechSynthesisUtterance(" ");
      hush.volume = 0;
      speechSynthesis.speak(hush);
      removeEventListener("pointerdown", unlock, true);
      removeEventListener("keydown", unlock, true);
    };
    addEventListener("pointerdown", unlock, true);
    addEventListener("keydown", unlock, true);
  }

  /// Reads lines aloud in order, stopping whatever was being read.
  read(lines: Line[]) {
    if (!this.supported) return;
    this.stop();
    const byName = new Map(speechSynthesis.getVoices().map((voice) => [voice.name, voice]));
    for (const line of lines) {
      for (const sentence of sentences(line.text)) {
        const utterance = new SpeechSynthesisUtterance(sentence);
        const voice = line.cast.voice ? byName.get(line.cast.voice) : undefined;
        if (voice) {
          utterance.voice = voice;
          utterance.lang = voice.lang;
        }
        utterance.pitch = line.cast.pitch;
        utterance.rate = line.cast.rate;
        utterance.onstart = () => {
          this.#speaking++;
          sound.duck(true);
        };
        utterance.onend = utterance.onerror = () => {
          this.#speaking = Math.max(0, this.#speaking - 1);
          if (!this.#speaking && !speechSynthesis.pending) sound.duck(false);
        };
        speechSynthesis.speak(utterance);
      }
    }
  }

  stop() {
    if (!this.supported) return;
    speechSynthesis.cancel();
    this.#speaking = 0;
    sound.duck(false);
  }
}

/// Text as it should be heard, a sentence at a time: no markdown, no line breaks.
function sentences(text: string): string[] {
  const plain = text
    .replace(/\*\*|__|[*_`#>]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  return plain.match(/[^.!?…]+[.!?…]+["'”’)]*|[^.!?…]+$/g)?.map((sentence) => sentence.trim()).filter(Boolean) ?? [];
}

export const speaker = new Speaker();
