<script lang="ts">
  import { onMount, tick } from "svelte";
  import { get, post } from "../lib/api";
  import { router } from "../lib/router.svelte";
  import { DEFAULT_TILESET } from "../lib/tileset";
  import type { GameView, Prompt } from "../lib/types";
  import TilesetPicker from "../components/TilesetPicker.svelte";

  let prompts = $state<Prompt[]>([]);
  let picked = $state<Prompt | null>(null);
  let premise = $state("");
  let tileset = $state(DEFAULT_TILESET);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let details: HTMLElement | undefined = $state();

  onMount(async () => {
    try {
      prompts = (await get<{ prompts: Prompt[] }>("/prompts")).prompts;
    } catch {
      prompts = [];
    }
  });

  function pick(prompt: Prompt) {
    picked = prompt;
    premise = prompt.premise;
    if (prompt.tileset) tileset = prompt.tileset;
    // On a phone the library is one long column; go on to the rest of the form.
    if (matchMedia("(max-width: 700px)").matches) tick().then(() => details?.scrollIntoView({ behavior: "smooth", block: "start" }));
  }

  // Writing your own premise leaves the library behind.
  const edited = $derived(picked !== null && premise.trim() !== picked.premise.trim());

  async function create(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = null;
    try {
      const game = await post<GameView>("/games", { premise, tileset, prompt_id: picked && !edited ? picked.id : null });
      router.navigate(`/g/${game.slug}`);
    } catch (e) {
      error = (e as Error).message;
      busy = false;
    }
  }
</script>

<div class="page new">
  <form class="stack" onsubmit={create}>
    <h1>A new adventure</h1>

    {#if prompts.length}
      <section>
        <h2>Pick a beginning</h2>
        <div class="library">
          {#each prompts as prompt (prompt.id)}
            <button type="button" class="prompt card" class:chosen={picked?.id === prompt.id} aria-pressed={picked?.id === prompt.id} onclick={() => pick(prompt)}>
              <span class="row tags">
                {#if prompt.tone}<span class="tag">{prompt.tone}</span>{/if}
                {#if prompt.party}<span class="faint">{prompt.party} players</span>{/if}
              </span>
              <strong class="title">{prompt.title}</strong>
              <span class="blurb muted">{prompt.blurb}</span>
            </button>
          {/each}
        </div>
      </section>
    {/if}

    <section class="card stack details" bind:this={details}>
      <div>
        <label for="premise">{picked ? "How it begins (change anything you like)" : "Or write how it begins"}</label>
        <textarea id="premise" rows="5" maxlength="1000" bind:value={premise} placeholder="Where are the characters, and what's going on?" required></textarea>
        {#if edited}<p class="faint hint">Your own version of {picked?.title}.</p>{/if}
      </div>
      <div>
        <span class="label">How the map looks</span>
        <TilesetPicker bind:value={tileset} note="Each player can switch it for themselves during the game." />
      </div>
      {#if error}<p class="error">{error}</p>{/if}
      <button class="primary" disabled={busy || !premise.trim()}>Create the game</button>
      <p class="faint hint">You'll get a link to invite your party before the story starts.</p>
    </section>
  </form>
</div>

<style>
  .new { max-width: 900px; }
  h2 { font-size: 1.1rem; }
  .library { display: grid; gap: 0.75rem; grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); }
  .prompt { text-align: left; display: flex; flex-direction: column; gap: 0.35rem; padding: 1rem; font: inherit; color: inherit; background: var(--surface); }
  .prompt:hover { border-color: var(--muted); }
  .prompt.chosen { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .tags { font-size: 0.75rem; gap: 0.5rem; }
  .tag { background: var(--surface-2); color: var(--accent); border-radius: 99px; padding: 0.05em 0.6em; text-transform: lowercase; }
  .title { font-family: var(--serif); font-size: 1.1rem; }
  .blurb { font-size: 0.9rem; line-height: 1.4; }
  .label { display: block; font-size: 0.9rem; color: var(--muted); margin-bottom: 0.35rem; }
  .hint { font-size: 0.85rem; margin: 0.35rem 0 0; }
  .details { scroll-margin-top: 0.75rem; }
</style>
