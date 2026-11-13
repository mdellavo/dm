<script lang="ts">
  import { onMount } from "svelte";
  import { get } from "../lib/api";
  import { relativeTime } from "../lib/format";
  import { link } from "../lib/router.svelte";
  import type { GameSummary } from "../lib/types";

  let games = $state<GameSummary[] | null>(null);
  let error = $state<string | null>(null);

  onMount(async () => {
    try {
      games = (await get<{ games: GameSummary[] }>("/games")).games;
    } catch (e) {
      error = (e as Error).message;
    }
  });

  const label = { lobby: "Gathering", active: "Playing", over: "Finished" } as const;
  // Finished games fold away below the ones still going, newest first in each.
  const going = $derived(games?.filter((game) => game.status !== "over") ?? []);
  const finished = $derived(games?.filter((game) => game.status === "over") ?? []);
</script>

{#snippet card(game: GameSummary)}
  <li>
    <a class="card game" href={`/g/${game.slug}`} onclick={link}>
      <div class="row top">
        <span class="status {game.status}">{label[game.status]}</span>
        {#if game.status !== "lobby"}<span class="faint">Round {game.round}</span>{/if}
        <span class="faint when">{relativeTime(game.updated_at)}</span>
      </div>
      <p class="premise">{game.premise}</p>
      {#if game.quest && game.status === "active"}<p class="muted quest">🎯 {game.quest}</p>{/if}
    </a>
  </li>
{/snippet}

<div class="page">
  <div class="head">
    <h1>Your games</h1>
    <a class="new" href="/new" onclick={link}>New game</a>
  </div>
  {#if error}
    <p class="error">{error}</p>
  {:else if !games}
    <p class="muted">Loading…</p>
  {:else if games.length === 0}
    <div class="card empty">
      <h2>No games yet</h2>
      <p class="muted">Start one and send the link to your friends, or open a link a friend sent you.</p>
      <a class="new" href="/new" onclick={link}>Start a game</a>
    </div>
  {:else}
    {#if going.length}
      <ul class="games">
        {#each going as game (game.slug)}{@render card(game)}{/each}
      </ul>
    {:else}
      <p class="muted">Nothing's being played right now. Start a new game, or look back at a finished one.</p>
    {/if}
    {#if finished.length}
      <details class="finished">
        <summary>Finished <span class="faint">({finished.length})</span></summary>
        <ul class="games">
          {#each finished as game (game.slug)}{@render card(game)}{/each}
        </ul>
      </details>
    {/if}
  {/if}
</div>

<style>
  .head { display: flex; justify-content: space-between; align-items: center; gap: 1rem; margin-bottom: 1rem; }
  .head h1 { margin: 0; }
  .new {
    background: var(--accent);
    color: var(--accent-ink);
    font-weight: 600;
    text-decoration: none;
    border-radius: 8px;
    padding: 0.5em 1em;
    white-space: nowrap;
  }
  .empty { text-align: center; padding: 2.5rem 1.25rem; }
  .empty .new { display: inline-block; margin-top: 0.5rem; }
  .games { list-style: none; padding: 0; margin: 0; display: grid; gap: 0.75rem; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); }
  .finished { margin-top: 1.5rem; }
  .finished summary { cursor: pointer; font-weight: 600; color: var(--muted); margin-bottom: 0.75rem; width: fit-content; }
  .finished summary:hover { color: var(--text); }
  .game { display: block; color: inherit; text-decoration: none; height: 100%; transition: border-color 0.15s; }
  .game:hover { border-color: var(--muted); }
  .top { font-size: 0.85rem; margin-bottom: 0.5rem; }
  .when { margin-left: auto; }
  .status { border-radius: 99px; padding: 0.1em 0.6em; font-weight: 600; background: var(--surface-2); }
  .status.active { color: var(--good); }
  .status.lobby { color: var(--accent); }
  .status.over { color: var(--faint); }
  .premise { font-family: var(--serif); font-size: 1.05rem; margin: 0; }
  .quest { margin: 0.5rem 0 0; font-size: 0.9rem; }
</style>
