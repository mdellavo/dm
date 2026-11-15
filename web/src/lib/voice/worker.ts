// Runs the Kokoro voice model (kokoro-js, on transformers.js and ONNX Runtime) on
// the GPU, through WebGPU, off the page's thread, and sends back each sentence's
// audio as soon as it's made. On the CPU (WebAssembly) it's several times slower
// than speech, so it isn't used: without WebGPU, the browser's own voice reads. Everything it loads comes from this site's /tts/ (the server's
// tts.rs), never from Hugging Face or a CDN, so the Content Security Policy holds.

import { env } from "@huggingface/transformers";
import { KokoroTTS, TextSplitterStream } from "kokoro-js";
import type { FromWorker, ToWorker } from "./protocol";

const BASE = `${self.location.origin}/tts/`;
env.allowLocalModels = false;
env.remoteHost = BASE;
env.remotePathTemplate = "{model}/";
const wasm = env.backends.onnx.wasm;
if (wasm) {
  wasm.wasmPaths = `${BASE}ort/`;
  // Threads need a cross-origin isolated page, which this isn't.
  wasm.numThreads = 1;
}

/// kokoro-js fetches voices from Hugging Face, looking in this cache first, so each
/// is put there from this site under the address it looks for.
const VOICE_CACHE = "kokoro-voices";
const VOICE_URL = (name: string) => `https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/voices/${name}.bin`;

let tts: KokoroTTS | null = null;
/// Bumped by `stop`, so speech still being made for an old request is dropped.
let generation = 0;
let busy: Promise<void> = Promise.resolve();

const post = (message: FromWorker, transfer: Transferable[] = []) => (self as unknown as Worker).postMessage(message, transfer);

async function load() {
  if (tts) return post({ type: "ready" });
  const adapter = await (navigator as Navigator & { gpu?: { requestAdapter(): Promise<{ features: Set<string> } | null> } }).gpu?.requestAdapter();
  if (!adapter) throw new Error("This browser can't run the voices on its graphics card.");
  // Half precision (163 MB) where the GPU does it, and as fast; else full (326 MB).
  const dtype = adapter.features.has("shader-f16") ? "fp16" : "fp32";
  const files = new Map<string, { loaded: number; total: number }>();
  tts = await KokoroTTS.from_pretrained("kokoro", {
    dtype,
    device: "webgpu",
    progress_callback: (info: { status: string; file?: string; loaded?: number; total?: number }) => {
      if (info.status !== "progress" || !info.file) return;
      files.set(info.file, { loaded: info.loaded ?? 0, total: info.total ?? 0 });
      let loaded = 0;
      let total = 0;
      for (const file of files.values()) {
        loaded += file.loaded;
        total += file.total;
      }
      post({ type: "progress", loaded, total });
    },
  });
  post({ type: "ready" });
}

async function voice(name: string) {
  const cache = await caches.open(VOICE_CACHE);
  const key = VOICE_URL(name);
  if (await cache.match(key)) return;
  const response = await fetch(`${BASE}voices/${name}.bin`);
  if (!response.ok) throw new Error(`The voice ${name} couldn't be fetched.`);
  await cache.put(key, response);
}

async function say(id: number, text: string, name: string, speed: number) {
  const mine = generation;
  if (!tts) throw new Error("The voice model isn't loaded.");
  await voice(name);
  // Given plain text, kokoro-js 1.2.1 never closes its sentence splitter, so it
  // waits forever after the first sentence; a splitter closed here doesn't.
  const sentences = new TextSplitterStream();
  sentences.push(text);
  sentences.close();
  for await (const { audio } of tts.stream(sentences, { voice: name as never, speed })) {
    if (mine !== generation) return;
    // A copy: the model's output can be a view of its own memory, which mustn't be
    // handed over.
    const samples = new Float32Array(audio.audio as Float32Array);
    post({ type: "audio", id, samples, sampleRate: audio.sampling_rate }, [samples.buffer]);
  }
  if (mine === generation) post({ type: "done", id });
}

self.onmessage = (event: MessageEvent<ToWorker>) => {
  const message = event.data;
  if (message.type === "stop") {
    generation++;
    return;
  }
  // One thing at a time, in the order asked.
  busy = busy.then(async () => {
    try {
      if (message.type === "load") await load();
      else if (message.type === "say") await say(message.id, message.text, message.voice, message.speed);
    } catch (error) {
      post({ type: "error", id: message.type === "say" ? message.id : null, message: error instanceof Error ? error.message : String(error) });
    }
  });
};
