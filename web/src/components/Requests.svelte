<script lang="ts">
  // People waiting to be let in. Any member can say yes or no.
  import type { LiveGame } from "../lib/game.svelte";
  import type { JoinRequest } from "../lib/types";
  import { relativeTime } from "../lib/format";

  let { live, requests }: { live: LiveGame; requests: JoinRequest[] } = $props();
  let busy = $state<number | null>(null);
  let error = $state<string | null>(null);

  async function decide(request: JoinRequest, approve: boolean) {
    busy = request.id;
    error = null;
    try {
      await live.decide(request.id, approve);
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = null;
    }
  }
</script>

{#if requests.length || error}
  <div class="requests card" role="region" aria-label="Asking to join">
    {#each requests as request (request.id)}
      <div class="request">
        <span class="who"><strong>{request.name}</strong> <span class="muted">wants to join · {relativeTime(request.created_at)}</span></span>
        <span class="row">
          <button class="quiet" disabled={busy !== null} onclick={() => decide(request, false)}>Turn away</button>
          <button class="primary" disabled={busy !== null} onclick={() => decide(request, true)}>Let in</button>
        </span>
      </div>
    {/each}
    {#if error}<p class="error">{error}</p>{/if}
  </div>
{/if}

<style>
  .requests { padding: 0.75rem 1rem; border-color: color-mix(in srgb, var(--accent) 55%, var(--line)); display: grid; gap: 0.5rem; }
  .request { display: flex; justify-content: space-between; align-items: center; gap: 0.75rem; flex-wrap: wrap; }
  .who { min-width: 0; }
  .error { margin: 0; font-size: 0.9rem; }
</style>
