import { defineConfig, type Plugin } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// In development the API runs separately (cargo run -p dm-server) and Vite passes
// /api through to it. Start the server with DM_PUBLIC_URL=http://localhost:5173 so
// sign-in links point here and its same-origin check accepts this page.
/// transformers.js points at ONNX Runtime's WebAssembly beside itself, so Vite
/// copies the 21 MB file into the build. The voice worker loads it from the server's
/// /tts/ instead (`wasmPaths`), so the copy is dropped rather than built into every
/// release.
const dropBundledRuntime: Plugin = {
  name: "drop-bundled-onnx-runtime",
  generateBundle(_options, bundle) {
    for (const name of Object.keys(bundle)) if (/ort-wasm.*\.wasm$/.test(name)) delete bundle[name];
  },
};

export default defineConfig({
  plugins: [svelte()],
  server: {
    // Fail rather than move to another port: the server's same-origin check and
    // dev.sh both expect 5173.
    port: 5173,
    strictPort: true,
    proxy: {
      "/api": { target: "http://127.0.0.1:8080" },
      "/tts": { target: "http://127.0.0.1:8080" },
    },
  },
  build: { target: "es2022" },
  // The voice model's worker (lib/voice/worker.ts) is a module, split like the page.
  worker: { format: "es", plugins: () => [dropBundledRuntime] },
});
