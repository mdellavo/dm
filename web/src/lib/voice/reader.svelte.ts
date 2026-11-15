// Reads lines aloud with the Kokoro voice model, each in its own voice (`cast.ts`):
// the narration, then what characters said. The model runs in a worker
// (`worker.ts`) on the GPU; each sentence plays as soon as it's made, one after
// another, while the rest are still being made. The model is about 185 MB with its
// runtime (350 MB on GPUs without half precision), fetched once from this site and
// then kept by the browser.

import { sound } from "../sound.svelte";
import type { Cast } from "./cast";
import type { FromWorker, ToWorker } from "./protocol";

/// A pause between one line and the next, in seconds.
const BETWEEN_LINES_S = 0.35;

export interface Line {
  text: string;
  cast: Cast;
}

class Reader {
  status = $state<"off" | "loading" | "ready" | "failed">("off");
  /// How much of the model has arrived, 0 to 1, while loading.
  progress = $state(0);
  error = $state<string | null>(null);
  /// Whether this browser can run the model: on its GPU, through WebGPU.
  readonly supported = typeof window !== "undefined" && typeof Worker !== "undefined" && "gpu" in navigator && "caches" in window && isSecureContext;

  #worker: Worker | null = null;
  #id = 0;
  /// The lines being read, by id, until they're done or stopped.
  #reading = new Map<number, Cast>();
  /// Lines asked for before the model was ready.
  #waiting: Line[] = [];
  /// When the last scheduled sentence ends, on the audio clock.
  #at = 0;
  #lastLine = -1;
  #playing = new Set<AudioScheduledSourceNode>();
  #quiet: ReturnType<typeof setTimeout> | null = null;

  /// Starts fetching and loading the model, if it isn't already.
  load() {
    if (!this.supported || this.#worker) return;
    this.status = "loading";
    this.error = null;
    this.progress = 0;
    const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    worker.onmessage = (event: MessageEvent<FromWorker>) => this.#heard(event.data);
    worker.onerror = (event) => this.#failed(event.message || "The voice model couldn't start.");
    this.#worker = worker;
    this.#send({ type: "load" });
  }

  /// Reads lines aloud in order, stopping whatever was being read.
  read(lines: Line[]) {
    this.stop();
    const wanted = lines.filter((line) => line.text.trim());
    if (!wanted.length) return;
    if (this.status !== "ready") {
      this.#waiting = wanted;
      this.load();
      return;
    }
    for (const line of wanted) {
      const id = ++this.#id;
      this.#reading.set(id, line.cast);
      this.#send({ type: "say", id, text: line.text, voice: line.cast.voice, speed: line.cast.speed });
    }
  }

  /// Stops reading, now.
  stop() {
    this.#waiting = [];
    if (this.#reading.size) this.#send({ type: "stop" });
    this.#reading.clear();
    for (const source of this.#playing) {
      try {
        source.stop();
      } catch {
        // Already stopped.
      }
    }
    this.#playing.clear();
    this.#at = 0;
    sound.duck(false);
  }

  #send(message: ToWorker) {
    this.#worker?.postMessage(message);
  }

  #heard(message: FromWorker) {
    switch (message.type) {
      case "progress":
        if (message.total) this.progress = message.loaded / message.total;
        break;
      case "ready": {
        this.status = "ready";
        this.progress = 1;
        const waiting = this.#waiting;
        this.#waiting = [];
        if (waiting.length) this.read(waiting);
        break;
      }
      case "audio": {
        const cast = this.#reading.get(message.id);
        if (cast) this.#play(message.id, message.samples, message.sampleRate, cast);
        break;
      }
      case "done":
        this.#reading.delete(message.id);
        break;
      case "error":
        if (message.id === null) this.#failed(message.message);
        else {
          console.warn("Couldn't read a line aloud:", message.message);
          this.#reading.delete(message.id);
        }
        break;
    }
  }

  #failed(message: string) {
    this.status = "failed";
    this.error = message;
    this.#worker?.terminate();
    this.#worker = null;
    console.warn("The voice model failed:", message);
  }

  /// Plays a sentence after whatever's already playing, in its voice's pitch and
  /// effect.
  #play(id: number, samples: Float32Array, sampleRate: number, cast: Cast) {
    const out = sound.voiceOut();
    if (!out || !samples.length) return;
    const { context, destination } = out;
    const buffer = context.createBuffer(1, samples.length, sampleRate);
    buffer.copyToChannel(samples as Float32Array<ArrayBuffer>, 0);
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.playbackRate.value = cast.rate;
    source.connect(effect(context, cast, destination));
    let start = Math.max(context.currentTime + 0.05, this.#at);
    if (id !== this.#lastLine && this.#at > context.currentTime) start += BETWEEN_LINES_S;
    this.#lastLine = id;
    const length = buffer.duration / cast.rate;
    this.#at = start + length;
    source.start(start);
    this.#playing.add(source);
    source.onended = () => this.#playing.delete(source);
    // The music dips while anyone speaks, and comes back a moment after the last.
    sound.duck(true);
    if (this.#quiet) clearTimeout(this.#quiet);
    this.#quiet = setTimeout(() => {
      if (!this.#playing.size && !this.#reading.size) sound.duck(false);
    }, (this.#at - context.currentTime) * 1000 + 600);
  }
}

/// The chain a voice goes through on its way out: an echo for ghosts, a tinny
/// radio for machines, or nothing.
function effect(context: AudioContext, cast: Cast, destination: AudioNode): AudioNode {
  if (cast.effect === "echo") {
    const input = context.createGain();
    const delay = context.createDelay(1);
    delay.delayTime.value = 0.19;
    const feedback = context.createGain();
    feedback.gain.value = 0.38;
    const wet = context.createGain();
    wet.gain.value = 0.5;
    input.connect(destination);
    input.connect(delay).connect(feedback).connect(delay);
    delay.connect(wet).connect(destination);
    return input;
  }
  if (cast.effect === "radio") {
    const band = context.createBiquadFilter();
    band.type = "bandpass";
    band.frequency.value = 1700;
    band.Q.value = 0.9;
    const boost = context.createGain();
    boost.gain.value = 1.6;
    band.connect(boost).connect(destination);
    return band;
  }
  return destination;
}

/// Narration as it should be heard: no markdown, and no line breaks mid-sentence.
export function spoken(text: string): string {
  return text
    .replace(/\*\*|__|[*_`#>]/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

export const reader = new Reader();
