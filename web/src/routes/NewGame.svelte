<script lang="ts">
  // A new game: a browser of the library's beginnings, searched and filtered by
  // genre in a list of fixed height that scrolls on its own, beside (on a phone,
  // above) the chosen story and how it begins, which can be changed or written anew.
  import { onMount, tick } from "svelte";
  import { get, post } from "../lib/api";
  import { router } from "../lib/router.svelte";
  import type { GameView, Prompt } from "../lib/types";

  let prompts = $state<Prompt[]>([]);
  let loaded = $state(false);
  let picked = $state<Prompt | null>(null);
  let premise = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let query = $state("");
  /// The genre the library is showing, or all of them.
  let genre = $state<string | null>(null);
  let list: HTMLElement | undefined = $state();
  let box: HTMLTextAreaElement | undefined = $state();
  let details: HTMLElement | undefined = $state();

  const GENRES = ["fantasy", "horror", "sci-fi", "present day", "history", "other worlds"];
  const genres = $derived(
    [...new Set(prompts.map((prompt) => prompt.genre).filter((genre): genre is string => !!genre))].sort((a, b) => rank(a) - rank(b)),
  );
  const rank = (genre: string) => (GENRES.indexOf(genre) + GENRES.length + 1) % (GENRES.length + 1);
  /// What's shown: the genre's, matching every word searched for.
  const shown = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return prompts.filter((prompt) => {
      if (genre && prompt.genre !== genre) return false;
      const text = `${prompt.title} ${prompt.blurb} ${prompt.premise} ${prompt.genre ?? ""} ${prompt.tone}`.toLowerCase();
      return words.every((word) => text.includes(word));
    });
  });

  onMount(async () => {
    try {
      prompts = (await get<{ prompts: Prompt[] }>("/prompts")).prompts;
    } catch {
      prompts = [];
    }
    loaded = true;
  });

  /// How long a story takes, as players think of it (`prompts::LENGTHS`).
  const LENGTHS: Record<string, string> = { short: "Under an hour", medium: "An hour or two", long: "An evening or more" };
  const CONTENT: Record<string, string> = { family: "All ages", teen: "Teen", mature: "Mature" };

  function pick(prompt: Prompt) {
    picked = prompt;
    premise = prompt.premise;
    // On a phone the story is below the list: go on to it.
    if (matchMedia("(max-width: 819px)").matches) tick().then(() => details?.scrollIntoView({ behavior: "smooth", block: "start" }));
  }

  /// Leaves the library for a beginning of your own.
  function writeOwn() {
    picked = null;
    premise = "";
    box?.focus();
  }

  /// Up and down move through the list, as in any list.
  function keys(event: KeyboardEvent) {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const rows = [...(list?.querySelectorAll<HTMLButtonElement>(".row-button") ?? [])];
    const at = rows.indexOf(document.activeElement as HTMLButtonElement);
    const next = rows[Math.max(0, Math.min(rows.length - 1, at + (event.key === "ArrowDown" ? 1 : -1)))];
    if (!next) return;
    event.preventDefault();
    next.focus();
  }

  // Writing your own premise leaves the library behind.
  const edited = $derived(picked !== null && premise.trim() !== picked.premise.trim());

  async function create(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = null;
    try {
      const game = await post<GameView>("/games", { premise, prompt_id: picked && !edited ? picked.id : null });
      router.navigate(`/g/${game.slug}`);
    } catch (e) {
      error = (e as Error).message;
      busy = false;
    }
  }

  const facts = (prompt: Prompt) =>
    [
      prompt.party ? `${prompt.party.replace("-", "–")} players` : null,
      prompt.length ? LENGTHS[prompt.length] : null,
      prompt.content ? CONTENT[prompt.content] : null,
      prompt.level && prompt.level > 1 ? `Level ${prompt.level}` : null,
    ].filter(Boolean) as string[];
</script>

<div class="page new">
  <h1>A new adventure</h1>
  <form class="layout" onsubmit={create}>
    {#if prompts.length}
      <section class="browser card" aria-label="The library">
        <div class="head">
          <input type="search" placeholder="Search {prompts.length} stories" aria-label="Search the stories" bind:value={query} />
          {#if genres.length > 1}
            <div class="genres" role="group" aria-label="Kind of story">
              <button type="button" class="genre" aria-pressed={genre === null} onclick={() => (genre = null)}>All</button>
              {#each genres as each (each)}
                <button type="button" class="genre" aria-pressed={genre === each} onclick={() => (genre = genre === each ? null : each)}>{each}</button>
              {/each}
            </div>
          {/if}
        </div>
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <ul class="list" bind:this={list} onkeydown={keys}>
          {#each shown as prompt (prompt.id)}
            <li>
              <button type="button" class={['row-button', { chosen: picked?.id === prompt.id }]} aria-pressed={picked?.id === prompt.id} onclick={() => pick(prompt)}>
                <span class="line">
                  <strong class="title">{prompt.title}</strong>
                  {#if prompt.new}<span class="tag new">new</span>{/if}
                  {#if prompt.difficulty && prompt.difficulty !== "normal"}<span class="tag {prompt.difficulty}">{prompt.difficulty}</span>{/if}
                </span>
                <span class="blurb muted">{prompt.blurb}</span>
                <span class="facts faint">
                  {#if !genre && prompt.genre}<span class="kind">{prompt.genre}</span>{/if}
                  <span class="kind">{prompt.tone}</span>
                  {#each facts(prompt) as fact (fact)}<span>{fact}</span>{/each}
                </span>
              </button>
            </li>
          {:else}
            <li class="none muted">No stories match. <button type="button" class="link" onclick={() => ((query = ""), (genre = null))}>Show them all</button></li>
          {/each}
        </ul>
      </section>
    {:else if !loaded}
      <section class="browser card loading" aria-busy="true"></section>
    {/if}

    <section class="details card" bind:this={details}>
      {#if picked}
        <div class="chosen-story">
          <p class="eyebrow">{picked.genre ?? "Story"} · {picked.tone}</p>
          <h2>{picked.title}</h2>
          <p class="facts faint">
            {#each facts(picked) as fact (fact)}<span>{fact}</span>{/each}
            {#if picked.difficulty && picked.difficulty !== "normal"}<span class="tag {picked.difficulty}">{picked.difficulty}</span>{/if}
          </p>
          {#if picked.credit}<p class="credit faint">By {picked.credit}</p>{/if}
        </div>
      {:else}
        <div class="chosen-story">
          <p class="eyebrow">Your own story</p>
          <h2>{prompts.length ? "Pick a story, or write your own" : "Write how it begins"}</h2>
        </div>
      {/if}
      <div>
        <label for="premise">{picked ? "How it begins (change anything you like)" : "How it begins"}</label>
        <textarea id="premise" rows="7" maxlength="1000" bind:this={box} bind:value={premise} placeholder="Where are the characters, and what's going on?" required></textarea>
        <p class="faint hint">
          {#if edited}Your own version of {picked?.title}. The DM won't have its secrets.
          {:else if picked}<button type="button" class="link" onclick={writeOwn}>Write my own instead</button>
          {:else}A few sentences: where the party is, and what's going wrong.{/if}
        </p>
      </div>
      {#if error}<p class="error">{error}</p>{/if}
      <button class="primary" disabled={busy || !premise.trim()}>Create the game</button>
      <p class="faint hint">You'll get a link to invite your party before the story starts.</p>
    </section>
  </form>
</div>

<style>
  .new { max-width: 1100px; }
  h1 { margin-bottom: 1rem; }
  /* The browser and the chosen story side by side; on a phone, one above the other. */
  .layout { display: grid; gap: 1rem; grid-template-columns: minmax(0, 1fr); align-items: start; }
  @media (min-width: 820px) {
    .layout { grid-template-columns: minmax(0, 1.15fr) minmax(300px, 0.85fr); }
    .details { position: sticky; top: 1rem; }
  }

  .browser { display: flex; flex-direction: column; padding: 0; overflow: hidden; height: min(620px, calc(100dvh - var(--bar-height, 3.4rem) - 7rem)); min-height: 360px; }
  .browser.loading { background: var(--surface); }
  @media (max-width: 819px) { .browser { height: min(520px, 58dvh); min-height: 300px; } }
  .head { display: grid; gap: 0.6rem; padding: 0.8rem; border-bottom: 1px solid var(--line); }
  .head input { width: 100%; }
  .genres { display: flex; gap: 0.4rem; overflow-x: auto; scrollbar-width: none; padding-bottom: 2px; }
  .genres::-webkit-scrollbar { display: none; }
  .genre {
    flex: none; min-height: 0; padding: 0.25em 0.75em; border-radius: 99px; font: inherit; font-size: 0.82rem; white-space: nowrap;
    background: var(--surface-2); border: 1px solid var(--line); color: var(--text);
  }
  .genre::first-letter { text-transform: uppercase; }
  .genre[aria-pressed="true"] { border-color: var(--accent); color: var(--accent); background: color-mix(in srgb, var(--accent) 10%, var(--surface-2)); }

  .list { list-style: none; margin: 0; padding: 0.35rem; overflow-y: auto; overscroll-behavior: contain; flex: 1; min-height: 0; }
  .row-button {
    width: 100%; min-height: 0; text-align: left; display: grid; gap: 0.2rem; padding: 0.6rem 0.7rem; border-radius: 8px;
    font: inherit; color: inherit; background: none; border: 1px solid transparent;
  }
  .row-button:hover { background: var(--surface-2); }
  .row-button.chosen { background: color-mix(in srgb, var(--accent) 9%, var(--surface-2)); border-color: color-mix(in srgb, var(--accent) 55%, transparent); }
  .line { display: flex; align-items: baseline; gap: 0.45rem; flex-wrap: wrap; }
  .title { font-family: var(--serif); font-size: 1.02rem; }
  .blurb { font-size: 0.86rem; line-height: 1.35; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .facts { display: flex; flex-wrap: wrap; gap: 0.1rem 0.6rem; font-size: 0.74rem; margin: 0; }
  .kind { color: var(--accent); text-transform: lowercase; }
  .tag { font-size: 0.68rem; border-radius: 99px; padding: 0.05em 0.55em; background: var(--surface-2); color: var(--muted); text-transform: lowercase; }
  .tag.new { color: var(--accent-ink); background: var(--accent); }
  .tag.easy { color: var(--good); }
  .tag.deadly { color: var(--danger); }
  .none { padding: 1rem; font-size: 0.9rem; }
  .link { min-height: 0; padding: 0; border: 0; background: none; color: var(--accent); font: inherit; text-decoration: underline; cursor: pointer; }

  .details { display: grid; gap: 0.9rem; scroll-margin-top: 0.75rem; }
  .chosen-story h2 { margin: 0.15rem 0 0.35rem; font-family: var(--serif); font-size: 1.3rem; text-wrap: balance; }
  .eyebrow { margin: 0; font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.08em; color: var(--accent); }
  .credit { margin: 0.3rem 0 0; font-size: 0.78rem; font-style: italic; }
  .hint { font-size: 0.85rem; margin: 0.35rem 0 0; }
</style>
