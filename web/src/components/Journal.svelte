<script lang="ts">
  // The party's journal: the areas it has been, and everyone, every place and
  // everything it has come across, with what's known of each and when it was seen,
  // kept after they're gone from sight. Fetched when shown, and again after each
  // round while it is.
  import type { LiveGame } from "../lib/game.svelte";
  import type { Tileset } from "../lib/tileset";
  import type { Journal, JournalEntry } from "../lib/types";
  import ItemIcon from "./ItemIcon.svelte";
  import Sprite from "./Sprite.svelte";

  let { live, tiles, active, rounds }: { live: LiveGame; tiles: Tileset | null; active: boolean; rounds: number } = $props();

  let journal = $state<Journal | null>(null);
  let error = $state<string | null>(null);
  let search = $state("");
  let fetched = -1;

  $effect(() => {
    if (!active || rounds === fetched) return;
    fetched = rounds;
    live.journal().then(
      (found) => {
        journal = found;
        error = null;
      },
      (e) => (error = (e as Error).message),
    );
  });

  const matches = (entry: JournalEntry) => {
    const words = search.trim().toLowerCase();
    return !words || `${entry.name} ${entry.description ?? ""} ${entry.area ?? ""}`.toLowerCase().includes(words);
  };
  const sections = $derived(
    journal
      ? [
          { title: "People and creatures", entries: journal.people.filter(matches) },
          { title: "Places", entries: journal.places.filter(matches) },
          { title: "Things", entries: journal.things.filter(matches) },
        ]
      : [],
  );
  const when = (entry: JournalEntry) =>
    entry.first_round === entry.last_round ? `Round ${entry.first_round}` : `Rounds ${entry.first_round}–${entry.last_round}`;
  const KINDS: Record<string, string> = { monster: "foe", npc: "person", feature: "place", item: "found", carried: "carried" };
</script>

<div class="journal card stack">
  {#if error}
    <p class="error">{error}</p>
  {:else if !journal}
    <p class="muted">Opening the journal…</p>
  {:else}
    {#if journal.areas.length}
      <ol class="areas" aria-label="Where the party has been">
        {#each journal.areas as area, index (area.name)}
          <li class={{ here: index === journal.areas.length - 1 }}><span class="faint">{area.first_round}</span> {area.name}</li>
        {/each}
      </ol>
    {/if}
    <input type="search" bind:value={search} placeholder="Search the journal" aria-label="Search the journal" />
    {#each sections as section (section.title)}
      {#if section.entries.length}
        <section>
          <h3>{section.title}</h3>
          <ul>
            <!-- Two creatures can share a name, like two goblins, so not keyed by it. -->
            {#each section.entries as entry, index (index)}
              {const tile = $derived(tiles && entry.look ? tiles.manifest.looks[entry.look] : null)}
              <li class={[entry.kind, { fallen: entry.fallen }]}>
                <span class="picture" aria-hidden="true">
                  {#if entry.kind === "item" || entry.kind === "carried"}<ItemIcon item={entry.name} {tiles} size={28} />
                  {:else if tiles && tile}<Sprite {tiles} {tile} scale={1} grey={entry.fallen} />{/if}
                </span>
                <div class="what">
                  <strong>{entry.name}</strong>
                  <span class="tag">{entry.fallen ? "fallen" : (KINDS[entry.kind] ?? entry.kind)}</span>
                  {#if entry.description}<p>{entry.description}</p>{/if}
                  <p class="faint seen">{when(entry)}{entry.area ? ` · ${entry.area}` : ""}{entry.held_by ? ` · ${entry.held_by} has it` : ""}</p>
                </div>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {:else}
      <p class="muted">Nothing yet.</p>
    {/each}
    {#if sections.every((section) => !section.entries.length) && search}<p class="muted">Nothing matches "{search}".</p>{/if}
  {/if}
</div>

<style>
  .journal { padding: 1rem 1.1rem; }
  .areas { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .areas li { font-size: 0.78rem; padding: 0.15rem 0.6rem; border-radius: 99px; border: 1px solid var(--line); color: var(--muted); }
  .areas li.here { border-color: var(--accent); color: var(--text); }
  input { width: 100%; }
  h3 { margin: 0 0 0.4rem; font-family: var(--sans); font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.1em; color: var(--accent); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.5rem; }
  li { display: flex; gap: 0.6rem; align-items: flex-start; padding: 0.5rem 0.6rem; border-radius: 8px; background: var(--surface-2); border-left: 3px solid var(--line); }
  li.monster { border-left-color: #ff7b6e; }
  li.npc { border-left-color: #f5a3c7; }
  li.feature { border-left-color: #c99af0; }
  li.item, li.carried { border-left-color: #e8c55a; }
  li.fallen { opacity: 0.6; }
  .picture { flex: none; width: 28px; min-height: 28px; display: grid; place-items: center; }
  .what { min-width: 0; flex: 1; }
  .what strong { font-weight: 600; }
  .tag { margin-left: 0.4rem; font-size: 0.68rem; padding: 0.05em 0.5em; border-radius: 99px; background: color-mix(in srgb, var(--line) 70%, transparent); color: var(--muted); }
  .what p { margin: 0.2rem 0 0; font-size: 0.86rem; overflow-wrap: anywhere; }
  .seen { font-size: 0.76rem !important; }
  @media (pointer: coarse) { input { font-size: 16px; } }
</style>
