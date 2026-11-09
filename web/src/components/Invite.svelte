<script lang="ts">
  import type { LiveGame } from "../lib/game.svelte";

  let { live, prominent = false }: { live: LiveGame; prominent?: boolean } = $props();
  let url = $state<string | null>(null);
  let copied = $state(false);
  let error = $state<string | null>(null);

  async function make() {
    error = null;
    try {
      url = await live.invite();
      await copy();
    } catch (e) {
      error = (e as Error).message;
    }
  }

  async function copy() {
    if (!url) return;
    try {
      await navigator.clipboard.writeText(url);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      copied = false;
    }
  }
</script>

<div class="invite" class:prominent>
  {#if url}
    <div class="link">
      <input readonly value={url} aria-label="Invite link" onfocus={(event) => event.currentTarget.select()} />
      <button onclick={copy}>{copied ? "Copied" : "Copy"}</button>
    </div>
    <p class="faint hint">Good for 5 people, for a week.</p>
  {:else}
    <button class={prominent ? "primary" : ""} onclick={make}>Invite players</button>
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  .link { display: flex; gap: 0.5rem; min-width: min(420px, 80vw); }
  .link input { font-family: var(--mono); font-size: 0.8rem; }
  .hint { font-size: 0.8rem; margin: 0.3rem 0 0; }
  .invite:not(.prominent) .hint { display: none; }
</style>
