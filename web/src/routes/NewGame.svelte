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
  /// The genre the library is showing, or all of them.
  let genre = $state<string | null>(null);
  // In the server's order, which lists the library by genre.
  const genres = $derived([...new Set(prompts.map((prompt) => prompt.genre).filter((genre): genre is string => !!genre))]);
  const shown = $derived(genre ? prompts.filter((prompt) => prompt.genre === genre) : prompts);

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
        {#if genres.length > 1}
          <div class="genres" role="group" aria-label="Kind of story">
            <button type="button" class="genre" aria-pressed={genre === null} onclick={() => (genre = null)}>All</button>
            {#each genres as each (each)}
              <button type="button" class="genre" aria-pressed={genre === each} onclick={() => (genre = each)}>{each}</button>
            {/each}
          </div>
        {/if}
        <div class="library">
          {#each shown as prompt (prompt.id)}
            <button type="button" class="prompt card" class:chosen={picked?.id === prompt.id} aria-pressed={picked?.id === prompt.id} onclick={() => pick(prompt)}>
              <span class="row tags">
                {#if prompt.genre && !genre}<span class="tag">{prompt.genre}</span>{/if}
                {#if prompt.tone && prompt.tone !== prompt.genre}<span class="tag">{prompt.tone}</span>{/if}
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
  .genres { display: flex; flex-wrap: wrap; gap: 0.4rem; margin-bottom: 0.75rem; }
  .genre {
    min-height: 0; padding: 0.3em 0.8em; border-radius: 99px; font: inherit; font-size: 0.85rem;
    background: var(--surface-2); border: 1px solid var(--line); color: var(--text);
  }
  .genre::first-letter { text-transform: uppercase; }
  .genre[aria-pressed="true"] { border-color: var(--accent); color: var(--accent); background: color-mix(in srgb, var(--accent) 10%, var(--surface-2)); }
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
