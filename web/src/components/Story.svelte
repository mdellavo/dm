<script lang="ts">
  import { tick } from "svelte";
  import { narration } from "../lib/format";
  import type { MemberView, PlayedRound, Roll } from "../lib/types";
  import Dice, { landsAfter } from "./Dice.svelte";

  let { rounds, members, thinking, over }: { rounds: PlayedRound[]; members: MemberView[]; thinking: number | null; over: boolean } = $props();
  let end: HTMLElement | undefined = $state();

  const nameOf = (userId: string) => members.find((member) => String(member.user_id) === userId)?.name;

  // The round being waited for. When it arrives its dice tumble, one roll after
  // another, and the narration follows once they've landed. Rounds already played
  // when the page opened just show their dice.
  let awaited = $state<number | null>(null);
  $effect(() => {
    if (thinking !== null) awaited = thinking;
  });

  // Long lists of rolls are cut to the first few, with a button for the rest.
  const FIRST_ROLLS = 6;
  let opened = $state<Set<number>>(new Set());
  const shownRolls = (round: PlayedRound) => (opened.has(round.round) ? round.rolls : round.rolls.slice(0, FIRST_ROLLS));

  /// When each roll starts tumbling, and when the last one has landed (ms).
  function timing(rolls: Roll[]): { starts: number[]; done: number } {
    const step = Math.min(300, 1800 / Math.max(1, rolls.length));
    const starts = rolls.map((_, index) => index * step);
    const done = Math.max(0, ...rolls.map((roll, index) => starts[index]! + landsAfter(roll.faces.length)));
    return { starts, done: done + 150 };
  }

  // Opens at the newest round, not the beginning, once a game has a few: that's
  // where play is. Then brings each new round into view as it arrives.
  let story: HTMLElement | undefined = $state();
  let startedAtLatest = false;
  $effect(() => {
    if (startedAtLatest || !story || rounds.length < 2) return;
    startedAtLatest = true;
    tick().then(() => story?.querySelector<HTMLElement>(".round:last-of-type")?.scrollIntoView({ block: "start" }));
  });
  // A round that's just been played scrolls to its heading, so it's read from the
  // top, above the docked action box; "The DM is thinking" just comes into view.
  let seen = 0;
  let seenRounds = 0;
  $effect(() => {
    const count = rounds.length + (thinking !== null ? 1 : 0);
    if (count > seen && seen > 0) {
      const played = rounds.length > seenRounds;
      tick().then(() => {
        const target = played ? story?.querySelector<HTMLElement>(".round:not(.thinking):last-of-type") : end;
        target?.scrollIntoView({ behavior: "smooth", block: played ? "start" : "nearest" });
      });
    }
    seen = count;
    seenRounds = rounds.length;
  });
</script>

<div class="story card" bind:this={story}>
  {#each rounds as round (round.round)}
    {@const live = round.round === awaited}
    {@const times = timing(round.rolls.slice(0, FIRST_ROLLS))}
    <section class="round">
      <h2>{round.round === 0 ? "The story begins" : `Round ${round.round + 1}`}</h2>
      {#if round.actions.some((action) => action.user_id !== "system")}
        <ul class="actions">
          {#each round.actions.filter((action) => action.user_id !== "system") as action, index (index)}
            <li><strong>{nameOf(action.user_id) ?? "Someone"}</strong> {action.text}</li>
          {/each}
        </ul>
      {/if}
      {#if round.rolls.length}
        <div class="rolls">
          {#each shownRolls(round) as roll, index (index)}
            <Dice {roll} animate={live && index < FIRST_ROLLS} delay={times.starts[index] ?? 0} />
          {/each}
          {#if round.rolls.length > FIRST_ROLLS && !opened.has(round.round)}
            <button class="quiet more" onclick={() => (opened = new Set(opened).add(round.round))}>
              {round.rolls.length - FIRST_ROLLS} more {round.rolls.length - FIRST_ROLLS === 1 ? "roll" : "rolls"}
            </button>
          {/if}
        </div>
      {/if}
      <div class="narration" class:after-dice={live && round.rolls.length > 0} style:--after="{times.done}ms">{@html narration(round.narration)}</div>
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
  .round { scroll-margin-top: 0.75rem; }
  /* Room for the docked action box when the end comes into view. */
  .story > div:last-child { scroll-margin-bottom: 11rem; }
  .round + .round { border-top: 1px solid var(--line); margin-top: 1.25rem; padding-top: 1.25rem; }
  h2 { font-size: 0.8rem; font-family: var(--sans); text-transform: uppercase; letter-spacing: 0.1em; color: var(--accent); margin-bottom: 0.75rem; }
  .actions { list-style: none; margin: 0 0 0.9rem; padding: 0 0 0 0.8rem; border-left: 2px solid var(--line); font-size: 0.9rem; color: var(--muted); display: grid; gap: 0.2rem; }
  .actions strong { color: var(--text); font-weight: 600; }
  .narration { font-family: var(--serif); font-size: 1.1rem; line-height: 1.65; }
  .narration :global(p) { margin: 0 0 0.85em; }
  .narration :global(strong) { color: #f3d79c; font-weight: 600; }
  .rolls { display: grid; grid-template-columns: auto 1fr; gap: 0.45rem 0.9rem; margin: 0 0 1rem; }
  .more { grid-column: 1 / -1; justify-self: start; font-size: 0.85rem; padding-left: 0; }
  .after-dice { animation: appear 0.5s ease-out both; animation-delay: var(--after); }
  @keyframes appear { from { opacity: 0; transform: translateY(4px); } to { opacity: 1; transform: none; } }
  .thinking .quill { display: inline-block; animation: write 1.2s ease-in-out infinite; }
  @keyframes write { 0%, 100% { transform: translateX(0) rotate(0); } 50% { transform: translateX(4px) rotate(-8deg); } }
  @media (prefers-reduced-motion: reduce) { .thinking .quill, .after-dice { animation: none; } }
  .end { font-family: var(--serif); font-size: 1.3rem; text-align: center; margin: 1.5rem 0 0; }
</style>
