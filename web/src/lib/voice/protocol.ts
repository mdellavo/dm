// What the page and the voice worker (worker.ts) say to each other.

export type ToWorker =
  | { type: "load" }
  | { type: "say"; id: number; text: string; voice: string; speed: number }
  | { type: "stop" };

export type FromWorker =
  | { type: "progress"; loaded: number; total: number }
  | { type: "ready" }
  | { type: "audio"; id: number; samples: Float32Array; sampleRate: number }
  | { type: "done"; id: number }
  | { type: "error"; id: number | null; message: string };
