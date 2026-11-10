<script lang="ts">
  // In place of the action box, for someone watching through the spectator link:
  // what the party has said this round, and what's happening.
  import type { LiveGame } from "../lib/game.svelte";
  import type { WatchView } from "../lib/types";

  let { live, game }: { live: LiveGame; game: WatchView } = $props();
</script>

<div class="card watching">
  {#if game.pending.length}
    <ul class="pending">
      {#each game.pending as action, index (index)}
        <li><strong>{action.name ?? "Someone"}</strong> {action.text}</li>
      {/each}
    </ul>
  {/if}
  <p class="faint status">
    <span aria-hidden="true">👁</span>
    {#if live.thinking !== null}
      The DM is playing the round.
    {:else if live.notice}
      {live.notice}
    {:else if game.pending.length}
      The party is deciding what to do.
    {:else}
      You're watching. The party's own chat stays with them.
    {/if}
  </p>
</div>

<style>
  .watching { padding: 0.75rem 0.9rem; }
  .pending { list-style: none; margin: 0 0 0.5rem; padding: 0; font-size: 0.88rem; color: var(--muted); display: grid; gap: 0.2rem; }
  .pending strong { color: var(--text); }
  .status { margin: 0; font-size: 0.85rem; }
  @media (max-width: 959px) {
    .pending { font-size: 0.82rem; max-height: 4.5em; overflow-y: auto; }
  }
</style>
