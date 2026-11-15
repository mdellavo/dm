// Background music that matches the game's tone (and battle music in a fight),
// ambience for where the party is, and sound effects for what happens in it, played
// through the Web Audio API: loops without a gap, fades between tracks, and a volume
// for each. Map sounds come from where they happen, left or right. The narration can
// be read aloud: by the Kokoro voice model (`voice/reader.svelte.ts`), a voice for
// the narrator and one for each character, or else by the browser's own voice. The
// files and their credits are in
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

/// Played in any tone while the party is in a fight.
const BATTLE = { file: "battle", title: "Battle Theme A", by: "cynicmusic" };

export type Effect = "dice" | "page" | "hurt" | "heal" | "coins" | "item" | "door" | "chat" | "level-up" | "victory" | "defeat" | "crit" | "fumble";

/// Some sounds have a few takes, picked at random so repeats don't grate.
const TAKES: Record<string, number> = { dice: 3, melee: 3, step: 5, wood: 3, wet: 3 };
/// How loud each effect is next to the others.
const LOUDNESS: Partial<Record<Effect, number>> = { chat: 0.5, page: 0.7, dice: 0.8 };

/// The ambience loops, and how loud each is at full.
export type Bed = "woods" | "river" | "wind" | "rain" | "storm" | "fire" | "city" | "hum" | "cave" | "snow" | "stream";
/// Short loops with no fade of their own: a hair is cut from each end, so they
/// loop without a click.
const TRIMMED = new Set<Bed>(["hum", "cave", "stream", "snow"]);

const FADE_S = 1.5;
const BED_FADE_S = 2.5;
const KEY = "dm.sound";

interface Choices {
  music: boolean;
  effects: boolean;
  ambience: boolean;
  /// Reading each round's narration aloud.
  voice: boolean;
  /// Reading it with the Kokoro model's voices rather than the browser's.
  natural: boolean;
  /// The narrator's voice (`voice/cast.ts`), or "story" for one suiting its tone.
  narrator: string;
  /// Music volume, 0 to 1. Effects play at a fixed level.
  volume: number;
  ambienceVolume: number;
}

/// Where a sound comes from and how: `pan` from -1 (left) to 1 (right), `gain` next
/// to its usual loudness, after `delay` ms.
export interface Cue {
  delay?: number;
  pan?: number;
  gain?: number;
  /// Played a little faster or slower, so repeats differ.
  rate?: number;
}

export function track(tone: string | null | undefined, fight = false) {
  if (fight) return BATTLE;
  return MUSIC[tone ?? ""] ?? MUSIC.adventure!;
}

class Sound {
  music = $state(true);
  effects = $state(true);
  ambience = $state(true);
  voice = $state(false);
  natural = $state(true);
  narrator = $state("story");
  volume = $state(0.4);
  ambienceVolume = $state(0.5);
  /// Whether the party is in a fight, which brings on the battle music.
  fight = $state(false);
  /// Whether this browser can read aloud.
  readonly canSpeak = typeof window !== "undefined" && "speechSynthesis" in window;
  /// Whether the browser has let the page make sound yet.
  unlocked = $state(false);
  /// The tone whose music is wanted, or null for none.
  tone = $state<string | null>(null);

  #context: AudioContext | null = null;
  #musicGain: GainNode | null = null;
  #effectsGain: GainNode | null = null;
  #bedsGain: GainNode | null = null;
  #voiceGain: GainNode | null = null;
  /// The ambience wanted, and how loud each bed of it is.
  #wanted = new Map<Bed, number>();
  #beds = new Map<Bed, { source: AudioBufferSourceNode; gain: GainNode } | "loading">();
  #buffers = new Map<string, Promise<AudioBuffer | null>>();
  #playing: { file: string; source: AudioBufferSourceNode; gain: GainNode } | null = null;

  constructor() {
    try {
      const saved = JSON.parse(localStorage.getItem(KEY) ?? "null") as Partial<Choices> | null;
      if (saved) {
        this.music = saved.music ?? this.music;
        this.effects = saved.effects ?? this.effects;
        this.ambience = saved.ambience ?? this.ambience;
        this.voice = saved.voice ?? this.voice;
        this.natural = saved.natural ?? this.natural;
        this.narrator = typeof saved.narrator === "string" ? saved.narrator : this.narrator;
        this.ambienceVolume = typeof saved.ambienceVolume === "number" ? Math.min(1, Math.max(0, saved.ambienceVolume)) : this.ambienceVolume;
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
    if (choices.ambience !== undefined) this.ambience = choices.ambience;
    if (choices.voice !== undefined) this.voice = choices.voice;
    if (choices.natural !== undefined) this.natural = choices.natural;
    if (choices.narrator !== undefined) this.narrator = choices.narrator;
    if (choices.volume !== undefined) this.volume = choices.volume;
    if (choices.ambienceVolume !== undefined) this.ambienceVolume = choices.ambienceVolume;
    if (!this.voice && this.canSpeak) speechSynthesis.cancel();
    try {
      const saved: Choices = { music: this.music, effects: this.effects, ambience: this.ambience, voice: this.voice, natural: this.natural, narrator: this.narrator, volume: this.volume, ambienceVolume: this.ambienceVolume };
      localStorage.setItem(KEY, JSON.stringify(saved));
    } catch {}
    this.#applyVolume();
    this.#score();
    this.#layBeds();
  }

  /// Battle music from now on, or the tone's again.
  fighting(fight: boolean) {
    if (fight === this.fight) return;
    this.fight = fight;
    this.#score();
  }

  /// The ambience to play from now on: each bed and how loud, 0 to 1. Beds fade in
  /// and out as they come and go.
  setAmbience(beds: Partial<Record<Bed, number>>) {
    this.#wanted = new Map(Object.entries(beds).filter(([, level]) => (level ?? 0) > 0.01) as [Bed, number][]);
    this.#layBeds();
  }

  /// Reads words aloud, if reading aloud is on, stopping whatever was being read.
  /// The music dips while it speaks.
  speak(text: string) {
    if (!this.voice || !this.canSpeak || !this.unlocked) return;
    const words = text
      .replace(/\*\*|__|[*_`#>]/g, "")
      .replace(/\s+/g, " ")
      .trim();
    if (!words) return;
    speechSynthesis.cancel();
    const utterance = new SpeechSynthesisUtterance(words);
    utterance.rate = 1;
    utterance.onstart = () => this.#duck(true);
    utterance.onend = utterance.onerror = () => this.#duck(false);
    speechSynthesis.speak(utterance);
  }

  /// Where voices go, once the page may make sound: the audio context and the
  /// voices' own volume, which the effects and music don't touch.
  voiceOut(): { context: AudioContext; destination: AudioNode } | null {
    if (!this.#context || !this.#voiceGain || this.#context.state !== "running") return null;
    return { context: this.#context, destination: this.#voiceGain };
  }

  /// Dips the music and ambience while someone speaks, and back after.
  duck(on: boolean) {
    this.#duck(on);
  }

  /// Stops reading aloud.
  hush() {
    if (this.canSpeak) speechSynthesis.cancel();
    this.#duck(false);
  }

  /// Plays the music for a tone from now on, or none with null.
  play(tone: string | null) {
    this.tone = tone;
    this.#score();
  }

  /// Plays an effect, after `delay` ms. Nothing happens before the page may make sound.
  effect(effect: Effect, delay = 0) {
    return this.cue(effect, { delay, gain: LOUDNESS[effect] ?? 1 });
  }

  /// Plays one of the files in `sfx` by name (a take at random, for those with a
  /// few), as `cue` says. Nothing happens before the page may make sound.
  async cue(name: string, cue: Cue = {}) {
    if (!this.effects || !this.#context || !this.#effectsGain || this.#context.state !== "running") return;
    const takes = TAKES[name];
    const buffer = await this.#load(`sfx/${takes ? `${name}-${1 + Math.floor(Math.random() * takes)}` : name}`);
    const context = this.#context;
    if (!buffer || !context || !this.#effectsGain) return;
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.playbackRate.value = cue.rate ?? 1;
    const gain = context.createGain();
    gain.gain.value = cue.gain ?? 1;
    let out: AudioNode = source.connect(gain);
    if (cue.pan && context.createStereoPanner) {
      const panner = context.createStereoPanner();
      panner.pan.value = Math.max(-1, Math.min(1, cue.pan));
      out = out.connect(panner);
    }
    out.connect(this.#effectsGain);
    source.start(context.currentTime + Math.max(0, cue.delay ?? 0) / 1000);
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
      this.#bedsGain = this.#context.createGain();
      this.#bedsGain.connect(this.#context.destination);
      this.#voiceGain = this.#context.createGain();
      this.#voiceGain.gain.value = 0.95;
      this.#voiceGain.connect(this.#context.destination);
      this.#applyVolume();
    }
    if (document.hidden) return;
    this.#context.resume().then(
      () => {
        this.unlocked = true;
        this.#score();
        this.#layBeds();
      },
      () => {},
    );
  }

  #applyVolume() {
    if (!this.#context || !this.#musicGain) return;
    // Loudness is heard on a curve, so the slider's middle sounds like the middle.
    this.#musicGain.gain.setTargetAtTime(this.volume * this.volume * (this.#ducked ? 0.35 : 1), this.#context.currentTime, this.#ducked ? 0.3 : 0.05);
    this.#bedsGain?.gain.setTargetAtTime(this.ambienceVolume * this.ambienceVolume * 0.8 * (this.#ducked ? 0.5 : 1), this.#context.currentTime, 0.1);
  }

  #ducked = false;
  #duck(on: boolean) {
    this.#ducked = on;
    this.#applyVolume();
  }

  /// Starts, changes and stops the ambience to match what's wanted.
  #layBeds() {
    const context = this.#context;
    if (!context || !this.#bedsGain || !this.unlocked) return;
    const wanted = this.ambience ? this.#wanted : new Map<Bed, number>();
    for (const [bed, playing] of this.#beds) {
      if (wanted.has(bed) || playing === "loading") continue;
      this.#beds.delete(bed);
      playing.gain.gain.cancelScheduledValues(context.currentTime);
      playing.gain.gain.setValueAtTime(playing.gain.gain.value, context.currentTime);
      playing.gain.gain.linearRampToValueAtTime(0, context.currentTime + BED_FADE_S);
      playing.source.stop(context.currentTime + BED_FADE_S + 0.05);
    }
    for (const [bed, level] of wanted) {
      const playing = this.#beds.get(bed);
      if (playing === "loading") continue;
      if (playing) {
        playing.gain.gain.setTargetAtTime(level, context.currentTime, BED_FADE_S / 3);
        continue;
      }
      this.#beds.set(bed, "loading");
      this.#load(`ambience/${bed}`).then((buffer) => {
        this.#beds.delete(bed);
        const now = this.ambience ? this.#wanted.get(bed) : undefined;
        if (!buffer || now === undefined || !this.#bedsGain) return;
        const source = context.createBufferSource();
        source.buffer = buffer;
        source.loop = true;
        if (TRIMMED.has(bed) && buffer.duration > 0.5) {
          source.loopStart = 0.05;
          source.loopEnd = buffer.duration - 0.05;
        }
        const gain = context.createGain();
        gain.gain.setValueAtTime(0, context.currentTime);
        gain.gain.linearRampToValueAtTime(now, context.currentTime + BED_FADE_S);
        source.connect(gain).connect(this.#bedsGain);
        // Each starts somewhere in its loop, so two of a kind never line up.
        source.start(0, TRIMMED.has(bed) ? 0.05 : Math.random() * buffer.duration * 0.8);
        this.#beds.set(bed, { source, gain });
      });
    }
  }

  /// Starts, changes or stops the music to match what's wanted.
  async #score() {
    const context = this.#context;
    if (!context || !this.#musicGain || !this.unlocked) return;
    const wanted = this.music && this.tone !== null ? track(this.tone, this.fight).file : null;
    if (this.#playing?.file === wanted) return;
    this.#fadeOut();
    if (!wanted) return;
    const buffer = await this.#load(`music/${wanted}`);
    // Something else may have been asked for while it loaded.
    const still = this.music && this.tone !== null ? track(this.tone, this.fight).file : null;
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
