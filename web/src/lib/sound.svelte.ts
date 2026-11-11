// Background music that matches the game's tone, and sound effects for what happens
// in it, played through the Web Audio API: loops without a gap, fades between
// tracks, and one volume for each. The files and their credits are in
// `public/audio` (see its README).
//
// Browsers only let a page make sound after someone has clicked or typed on it, so
// nothing plays until then. Each player's choices are kept in this browser only.

/// The track for each tone the server sends (`dm_server::prompts::tone_for`).
const MUSIC: Record<string, { file: string; title: string; by: string }> = {
  comedy: { file: "town-theme", title: "Town Theme", by: "cynicmusic" },
  whimsical: { file: "bards-tale", title: "The Bard's Tale", by: "RandomMind" },
  adventure: { file: "bards-tale", title: "The Bard's Tale", by: "RandomMind" },
  intrigue: { file: "old-tower-inn", title: "The Old Tower Inn", by: "RandomMind" },
  mystery: { file: "awestruck", title: "Awestruck", by: "isaiah658" },
  eerie: { file: "abandoned-passages", title: "Abandoned Passages", by: "congusbongus" },
  horror: { file: "insistent", title: "Insistent", by: "yd" },
  "dungeon crawl": { file: "dark-cavern", title: "Dark Cavern", by: "Paul Wortmann" },
  survival: { file: "dungeon-ambience", title: "Dungeon Ambience", by: "JaggedStone" },
};

export type Effect = "dice" | "page" | "hurt" | "heal" | "coins" | "item" | "door" | "foe" | "chat" | "level-up" | "victory" | "defeat";

/// Some effects have a few takes, picked at random so repeats don't grate.
const TAKES: Partial<Record<Effect, number>> = { dice: 3 };
/// How loud each effect is next to the others.
const LOUDNESS: Partial<Record<Effect, number>> = { chat: 0.5, page: 0.7, dice: 0.8 };

const FADE_S = 1.5;
const KEY = "dm.sound";

interface Choices {
  music: boolean;
  effects: boolean;
  /// Music volume, 0 to 1. Effects play at a fixed level.
  volume: number;
}

export function track(tone: string | null | undefined) {
  return MUSIC[tone ?? ""] ?? MUSIC.adventure!;
}

class Sound {
  music = $state(true);
  effects = $state(true);
  volume = $state(0.4);
  /// Whether the browser has let the page make sound yet.
  unlocked = $state(false);
  /// The tone whose music is wanted, or null for none.
  tone = $state<string | null>(null);

  #context: AudioContext | null = null;
  #musicGain: GainNode | null = null;
  #effectsGain: GainNode | null = null;
  #buffers = new Map<string, Promise<AudioBuffer | null>>();
  #playing: { file: string; source: AudioBufferSourceNode; gain: GainNode } | null = null;

  constructor() {
    try {
      const saved = JSON.parse(localStorage.getItem(KEY) ?? "null") as Partial<Choices> | null;
      if (saved) {
        this.music = saved.music ?? this.music;
        this.effects = saved.effects ?? this.effects;
        this.volume = typeof saved.volume === "number" ? Math.min(1, Math.max(0, saved.volume)) : this.volume;
      }
    } catch {}
    if (typeof window === "undefined") return;
    const unlock = () => {
      this.#start();
      if (this.#context?.state === "running") {
        removeEventListener("pointerdown", unlock, true);
        removeEventListener("keydown", unlock, true);
      }
    };
    addEventListener("pointerdown", unlock, true);
    addEventListener("keydown", unlock, true);
    // Quiet while the page is out of sight; back where it was on return.
    document.addEventListener("visibilitychange", () => {
      if (!this.#context) return;
      if (document.hidden) this.#context.suspend().catch(() => {});
      else if (this.unlocked) this.#context.resume().catch(() => {});
    });
  }

  /// Changes a choice and remembers it.
  set(choices: Partial<Choices>) {
    if (choices.music !== undefined) this.music = choices.music;
    if (choices.effects !== undefined) this.effects = choices.effects;
    if (choices.volume !== undefined) this.volume = choices.volume;
    try {
      localStorage.setItem(KEY, JSON.stringify({ music: this.music, effects: this.effects, volume: this.volume }));
    } catch {}
    this.#applyVolume();
    this.#score();
  }

  /// Plays the music for a tone from now on, or none with null.
  play(tone: string | null) {
    this.tone = tone;
    this.#score();
  }

  /// Plays an effect, after `delay` ms. Nothing happens before the page may make sound.
  async effect(effect: Effect, delay = 0) {
    if (!this.effects || !this.#context || !this.#effectsGain || this.#context.state !== "running") return;
    const takes = TAKES[effect];
    const file = `sfx/${takes ? `${effect}-${1 + Math.floor(Math.random() * takes)}` : effect}`;
    const buffer = await this.#load(file);
    if (!buffer || !this.#context || !this.#effectsGain) return;
    const source = this.#context.createBufferSource();
    source.buffer = buffer;
    const gain = this.#context.createGain();
    gain.gain.value = LOUDNESS[effect] ?? 1;
    source.connect(gain).connect(this.#effectsGain);
    source.start(this.#context.currentTime + delay / 1000);
  }

  #start() {
    if (!this.#context) {
      const Context = window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!Context) return;
      this.#context = new Context();
      this.#musicGain = this.#context.createGain();
      this.#musicGain.connect(this.#context.destination);
      this.#effectsGain = this.#context.createGain();
      this.#effectsGain.gain.value = 0.7;
      this.#effectsGain.connect(this.#context.destination);
      this.#applyVolume();
    }
    if (document.hidden) return;
    this.#context.resume().then(
      () => {
        this.unlocked = true;
        this.#score();
      },
      () => {},
    );
  }

  #applyVolume() {
    if (!this.#context || !this.#musicGain) return;
    // Loudness is heard on a curve, so the slider's middle sounds like the middle.
    this.#musicGain.gain.setTargetAtTime(this.volume * this.volume, this.#context.currentTime, 0.05);
  }

  /// Starts, changes or stops the music to match what's wanted.
  async #score() {
    const context = this.#context;
    if (!context || !this.#musicGain || !this.unlocked) return;
    const wanted = this.music && this.tone !== null ? track(this.tone).file : null;
    if (this.#playing?.file === wanted) return;
    this.#fadeOut();
    if (!wanted) return;
    const buffer = await this.#load(`music/${wanted}`);
    // Something else may have been asked for while it loaded.
    const still = this.music && this.tone !== null ? track(this.tone).file : null;
    if (!buffer || still !== wanted || this.#playing?.file === wanted || !this.#musicGain) return;
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.loop = true;
    const gain = context.createGain();
    gain.gain.setValueAtTime(0, context.currentTime);
    gain.gain.linearRampToValueAtTime(1, context.currentTime + FADE_S);
    source.connect(gain).connect(this.#musicGain);
    source.start();
    this.#playing = { file: wanted, source, gain };
  }

  #fadeOut() {
    const playing = this.#playing;
    const context = this.#context;
    if (!playing || !context) return;
    this.#playing = null;
    playing.gain.gain.cancelScheduledValues(context.currentTime);
    playing.gain.gain.setValueAtTime(playing.gain.gain.value, context.currentTime);
    playing.gain.gain.linearRampToValueAtTime(0, context.currentTime + FADE_S);
    playing.source.stop(context.currentTime + FADE_S + 0.05);
  }

  #load(file: string): Promise<AudioBuffer | null> {
    let buffer = this.#buffers.get(file);
    if (!buffer) {
      buffer = fetch(`/audio/${file}.mp3`)
        .then((response) => (response.ok ? response.arrayBuffer() : Promise.reject(new Error(response.statusText))))
        .then((data) => this.#context!.decodeAudioData(data))
        .catch(() => {
          this.#buffers.delete(file);
          return null;
        });
      this.#buffers.set(file, buffer);
    }
    return buffer;
  }
}

export const sound = new Sound();
