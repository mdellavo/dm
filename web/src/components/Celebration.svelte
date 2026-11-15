<script lang="ts">
  // Confetti over the game when it ends in victory: once, as it happens, not for a
  // game that was over before the page opened.
  import { untrack } from "svelte";
  import type { GameView, WatchView } from "../lib/types";

  let { game }: { game: GameView | WatchView } = $props();

  const COLOURS = ["var(--accent)", "#ffd65c", "#7cf08a", "#8fd0ff", "#ff8ad8", "#f4efe6"];
  let pieces = $state<{ left: number; delay: number; spin: number; colour: string; drift: number }[]>([]);
  let was = untrack(() => game.status);

  $effect(() => {
    const now = game.status;
    const before = was;
    was = now;
    if (before !== "active" || now !== "over") return;
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const standing = untrack(() => game.state.entities.some((entity) => entity.kind === "player" && (entity.hp ?? 1) > 0));
    if (!standing) return;
    pieces = Array.from({ length: 70 }, (_, i) => ({ left: Math.random() * 100, delay: Math.random() * 900, spin: Math.random() * 720 - 360, colour: COLOURS[i % COLOURS.length]!, drift: Math.random() * 30 - 15 }));
    setTimeout(() => (pieces = []), 4500);
  });
</script>

{#if pieces.length}
  <div class="confetti" aria-hidden="true">
    {#each pieces as piece, index (index)}
      <span style:left="{piece.left}%" style:background={piece.colour} style:animation-delay="{piece.delay}ms" style:--spin="{piece.spin}deg" style:--drift="{piece.drift}vw"></span>
    {/each}
  </div>
{/if}

<style>
  .confetti { position: fixed; inset: 0; pointer-events: none; overflow: hidden; z-index: 50; }
  span { position: absolute; top: -12px; width: 8px; height: 13px; border-radius: 2px; opacity: 0; animation: fall 3.2s cubic-bezier(0.3, 0.6, 0.6, 1) forwards; }
  @keyframes fall {
    0% { opacity: 1; transform: translate(0, 0) rotate(0); }
    85% { opacity: 1; }
    100% { opacity: 0; transform: translate(var(--drift), 105vh) rotate(var(--spin)); }
  }
</style>
