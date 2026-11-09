<script lang="ts">
  import { tick } from "svelte";
  import { narration } from "../lib/format";
  import type { MemberView, PlayedRound } from "../lib/types";

  let { rounds, members, thinking, over }: { rounds: PlayedRound[]; members: MemberView[]; thinking: number | null; over: boolean } = $props();
  let end: HTMLElement | undefined = $state();

  const nameOf = (userId: string) => members.find((member) => String(member.user_id) === userId)?.name;

  // Brings the newest round into view when one arrives.
  let seen = 0;
  $effect(() => {
    const count = rounds.length + (thinking !== null ? 1 : 0);
    if (count > seen && seen > 0) tick().then(() => end?.scrollIntoView({ behavior: "smooth", block: "nearest" }));
    seen = count;
  });
</script>

<div class="story card">
  {#each rounds as round (round.round)}
    <section class="round">
      <h2>{round.round === 0 ? "The story begins" : `Round ${round.round + 1}`}</h2>
      {#if round.actions.some((action) => action.user_id !== "system")}
        <ul class="actions">
          {#each round.actions.filter((action) => action.user_id !== "system") as action, index (index)}
            <li><strong>{nameOf(action.user_id) ?? "Someone"}</strong> {action.text}</li>
          {/each}
        </ul>
      {/if}
      <div class="narration">{@html narration(round.narration)}</div>
      {#if round.rolls.length}
        <details class="rolls">
          <summary>🎲 {round.rolls.length} {round.rolls.length === 1 ? "roll" : "rolls"}</summary>
          <ul>{#each round.rolls as roll, index (index)}<li>{roll}</li>{/each}</ul>
        </details>
      {/if}
    </section>
  {:else}
    {#if thinking === null}<p class="muted">The story hasn't begun.</p>{/if}
  {/each}
  {#if thinking !== null}
    <section class="round thinking" aria-live="polite">
      <h2>{thinking === 0 ? "The story begins" : `Round ${thinking + 1}`}</h2>
      <p class="muted"><span class="quill">✒︎</span> The DM is thinking…</p>
    </section>
  {/if}
  {#if over}<p class="end">The end.</p>{/if}
  <div bind:this={end}></div>
</div>

<style>
  .story { padding: 1.25rem 1.4rem; }
  .round + .round { border-top: 1px solid var(--line); margin-top: 1.25rem; padding-top: 1.25rem; }
  h2 { font-size: 0.8rem; font-family: var(--sans); text-transform: uppercase; letter-spacing: 0.1em; color: var(--accent); margin-bottom: 0.75rem; }
  .actions { list-style: none; margin: 0 0 0.9rem; padding: 0 0 0 0.8rem; border-left: 2px solid var(--line); font-size: 0.9rem; color: var(--muted); display: grid; gap: 0.2rem; }
  .actions strong { color: var(--text); font-weight: 600; }
  .narration { font-family: var(--serif); font-size: 1.1rem; line-height: 1.65; }
  .narration :global(p) { margin: 0 0 0.85em; }
  .narration :global(strong) { color: #f3d79c; font-weight: 600; }
  .rolls { font-size: 0.85rem; color: var(--muted); }
  .rolls summary { cursor: pointer; width: fit-content; }
  .rolls ul { margin: 0.4rem 0 0; padding-left: 1.2rem; font-variant-numeric: tabular-nums; }
  .thinking .quill { display: inline-block; animation: write 1.2s ease-in-out infinite; }
  @keyframes write { 0%, 100% { transform: translateX(0) rotate(0); } 50% { transform: translateX(4px) rotate(-8deg); } }
  @media (prefers-reduced-motion: reduce) { .thinking .quill { animation: none; } }
  .end { font-family: var(--serif); font-size: 1.3rem; text-align: center; margin: 1.5rem 0 0; }
</style>
