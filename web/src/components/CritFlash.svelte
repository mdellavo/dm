<script lang="ts">
  // The screen for a natural 20 (a burst of gold, rays and "Natural 20!") or a 1
  // (a grey slump and "Natural 1…"), as the die lands. It passes in a moment and
  // never takes a click.
  import { crit } from "../lib/crit.svelte";

  let shown = $state<{ kind: "crit" | "fumble"; key: number } | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const still = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

  $effect(() => {
    const key = crit.key;
    const kind = crit.kind;
    if (!kind) return;
    shown = { kind, key };
    clearTimeout(timer);
    timer = setTimeout(() => (shown = null), kind === "crit" ? 1700 : 1900);
  });
</script>

{#if shown}
  {#key shown.key}
    <div class={[['flash ', shown.kind].join(''), { still }]} aria-hidden="true">
      {#if shown.kind === "crit"}<div class="rays"></div>{/if}
      <p class="words">{shown.kind === "crit" ? "Natural 20!" : "Natural 1…"}</p>
    </div>
  {/key}
{/if}

<style>
  .flash { position: fixed; inset: 0; pointer-events: none; z-index: 60; display: grid; place-items: center; overflow: hidden; }
  .crit { background: radial-gradient(circle at 50% 50%, rgba(255, 220, 120, 0.55), rgba(255, 190, 60, 0.18) 40%, transparent 70%); animation: glow 1.7s ease-out forwards; }
  .fumble { background: radial-gradient(circle at 50% 50%, transparent 30%, rgba(20, 20, 30, 0.55) 100%); backdrop-filter: grayscale(0.7); animation: slump 1.9s ease-out forwards; }
  .rays {
    position: absolute; width: 160vmax; height: 160vmax;
    background: repeating-conic-gradient(from 0deg, rgba(255, 225, 140, 0.22) 0deg 6deg, transparent 6deg 18deg);
    mask-image: radial-gradient(circle, black 0%, transparent 60%);
    animation: spin 1.7s ease-out forwards;
  }
  .words { position: relative; margin: 0; font-family: var(--serif); font-weight: 700; font-size: clamp(2.4rem, 8vw, 5rem); letter-spacing: 0.02em; }
  .crit .words { color: #ffe39a; text-shadow: 0 0 18px rgba(255, 200, 80, 0.9), 0 0 48px rgba(255, 160, 40, 0.7), 0 3px 0 #7a4b00; animation: pop 1.7s cubic-bezier(0.2, 1.6, 0.4, 1) forwards; }
  .fumble .words { color: #c9c4d6; text-shadow: 0 3px 0 #2a2633, 0 0 24px rgba(0, 0, 0, 0.8); animation: droop 1.9s ease-in forwards; }
  @keyframes glow { 0% { opacity: 0; } 8% { opacity: 1; } 70% { opacity: 0.8; } 100% { opacity: 0; } }
  @keyframes spin { 0% { transform: rotate(0) scale(0.6); opacity: 0; } 15% { opacity: 1; } 100% { transform: rotate(40deg) scale(1.1); opacity: 0; } }
  @keyframes pop { 0% { transform: scale(0.3); opacity: 0; } 18% { transform: scale(1.12); opacity: 1; } 30% { transform: scale(1); } 80% { opacity: 1; } 100% { transform: scale(1.05) translateY(-12px); opacity: 0; } }
  @keyframes slump { 0% { opacity: 0; } 12% { opacity: 1; } 75% { opacity: 1; } 100% { opacity: 0; } }
  @keyframes droop { 0% { transform: translateY(-20px) rotate(0); opacity: 0; } 15% { transform: translateY(0) rotate(0); opacity: 1; } 60% { transform: translateY(6px) rotate(-4deg); opacity: 1; } 100% { transform: translateY(40px) rotate(-9deg); opacity: 0; } }
  .still, .still * { animation-duration: 0.01ms !important; animation-iteration-count: 1 !important; }
  .still { animation: none !important; opacity: 1; }
  .still .rays { display: none; }
  .still .words { animation: none !important; opacity: 1; transform: none; }
</style>
