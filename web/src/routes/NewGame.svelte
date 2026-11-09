<script lang="ts">
  import { post } from "../lib/api";
  import { router } from "../lib/router.svelte";
  import type { GameView } from "../lib/types";

  let premise = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);

  const ideas = [
    "You found a cave in the woods where villagers say a light glows at night.",
    "A lighthouse keeper has gone silent on a storm-wracked island.",
    "The baron's feast is tonight, and someone means to poison him.",
    "Your ship ran aground on an island that isn't on any chart.",
  ];

  async function create(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = null;
    try {
      const game = await post<GameView>("/games", { premise });
      router.navigate(`/g/${game.slug}`);
    } catch (e) {
      error = (e as Error).message;
      busy = false;
    }
  }
</script>

<div class="page narrow wide">
  <form class="card stack" onsubmit={create}>
    <h1>A new adventure</h1>
    <div>
      <label for="premise">How does it begin?</label>
      <textarea id="premise" rows="4" maxlength="1000" bind:value={premise} placeholder="Where are the characters, and what's going on?" required></textarea>
    </div>
    <div>
      <p class="muted small">Or start from one of these:</p>
      <div class="ideas">
        {#each ideas as idea}
          <button type="button" class="idea" onclick={() => (premise = idea)}>{idea}</button>
        {/each}
      </div>
    </div>
    {#if error}<p class="error">{error}</p>{/if}
    <button class="primary" disabled={busy || !premise.trim()}>Create the game</button>
    <p class="faint small">You'll get a link to invite your party before the story starts.</p>
  </form>
</div>

<style>
  .wide { max-width: 640px; }
  .small { font-size: 0.9rem; margin: 0 0 0.5rem; }
  .ideas { display: grid; gap: 0.5rem; }
  .idea { text-align: left; font-family: var(--serif); background: var(--bg); }
</style>
