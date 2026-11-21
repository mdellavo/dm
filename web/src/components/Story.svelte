<script lang="ts">
  import { tick } from "svelte";
  import { draftNarration, narration } from "../lib/format";
  import { colourNames, memberColour } from "../lib/look";
  import type { Draft, GameState, MemberView, Pending, PlayedRound, Roll } from "../lib/types";
  import Dice, { landsAfter } from "./Dice.svelte";

  // `draft`: the round being played as the DM writes it, when it's streamed.
  let {
    rounds,
    members,
    thinking,
    over,
    draft = null,
    acting = [],
    onread = null,
    state: world = null,
  }: {
    rounds: PlayedRound[];
    members: MemberView[];
    thinking: number | null;
    over: boolean;
    draft?: Draft | null;
    acting?: Pending[];
    /// Reads a round aloud, for its 🔊 button; none where it can't be.
    onread?: ((round: PlayedRound) => void) | null;
    /// The world, for the players' colours.
    state?: GameState | null;
  } = $props();
  let end: HTMLElement | undefined = $state();

  const nameOf = (userId: string) => members.find((member) => String(member.user_id) === userId)?.name;

  // The round being waited for. When it arrives its dice tumble, one roll after
  // another, and the narration follows once they've landed. Rounds already played
  // when the page opened just show their dice.
  let awaited = $state<number | null>(null);
  $effect(() => {
    if (thinking !== null) awaited = thinking;
  });
  // A round that was shown as it was written has had its dice tumble and its
  // narration arrive already, so when it's done it just stays put.
  let streamed = $state<number | null>(null);
  $effect(() => {
    if (draft && (draft.rolls.length || draft.text)) streamed = draft.round;
  });
  const drafting = $derived(draft && thinking !== null && draft.round === thinking ? draft : null);

  // While the narration is written, the story follows it down, unless the
  // reader has scrolled away to read something else.
  let following = false;
  $effect.pre(() => {
    void drafting?.text;
    void drafting?.rolls.length;
    following = nearEnd();
    tick().then(() => {
      if (following && drafting) end?.scrollIntoView({ block: "nearest" });
    });
  });
  function nearEnd(): boolean {
    if (!end) return false;
    const panel = story?.parentElement?.getBoundingClientRect();
    const visibleBottom = Math.min(innerHeight, panel?.bottom ?? innerHeight);
    return end.getBoundingClientRect().top <= visibleBottom + 240;
  }

  // Only the latest few rounds are told in full; earlier ones fold down to their
  // one-line summary, so the latest is never far. Any can be opened again, or all.
  const RECENT = 3;
  let wholeStory = $state(false);
  let unfolded = $state<Set<number>>(new Set());
  const hidden = $derived(Math.max(0, rounds.length - RECENT));
  const folded = (index: number, round: PlayedRound) => !wholeStory && index < hidden && !unfolded.has(round.round);
  const heading = (round: PlayedRound) => (round.round === 0 ? "The story begins" : `Round ${round.round + 1}`);
  const sentence = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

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
  {#if hidden > 0}
    <button class="quiet whole" aria-expanded={wholeStory} onclick={() => ((wholeStory = !wholeStory), (unfolded = new Set()))}>
      {wholeStory ? "Fold the earlier rounds" : `Show the whole story (${hidden} earlier ${hidden === 1 ? "round" : "rounds"})`}
    </button>
  {/if}
  {#each rounds as round, index (round.round)}
    {@const live = round.round === awaited && round.round !== streamed}
    {@const times = timing(round.rolls.slice(0, FIRST_ROLLS))}
    {#if folded(index, round)}
      <section class="round recap">
        <button class="unfold" aria-expanded="false" onclick={() => (unfolded = new Set(unfolded).add(round.round))}>
          <span class="when">{heading(round)}</span>
          <span class="what">{sentence(round.summary)}</span>
        </button>
      </section>
    {:else}
    <section class="round">
      <h2>
        {heading(round)}
        {#if onread && round.narration}<button class="quiet listen" aria-label="Read aloud: {heading(round)}" title="Read aloud" onclick={() => onread?.(round)}>🔊</button>{/if}
      </h2>
      {#if round.actions.some((action) => action.user_id !== "system")}
        <ul class="actions">
          {#each round.actions.filter((action) => action.user_id !== "system") as action, index (index)}
            <li><strong style:color={memberColour(world, members, action.user_id)}>{nameOf(action.user_id) ?? "Someone"}</strong> {action.text}</li>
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
      <div class="narration" class:after-dice={live && round.rolls.length > 0} style:--after="{times.done}ms">{@html colourNames(narration(round.narration), world)}</div>
    </section>
    {/if}
  {:else}
    {#if thinking === null}<p class="muted">The story hasn't begun.</p>{/if}
  {/each}
  {#if thinking !== null}
    <section class="round thinking" aria-live="polite" aria-busy="true">
      <h2>{thinking === 0 ? "The story begins" : `Round ${thinking + 1}`}</h2>
      {#if acting.length}
        <ul class="actions">
          {#each acting as action, index (index)}
            <li><strong style:color={memberColour(world, members, action.user_id)}>{action.name ?? "Someone"}</strong> {action.text}</li>
          {/each}
        </ul>
      {/if}
      {#if drafting?.rolls.length}
        <div class="rolls">
          <!-- Each roll tumbles as the DM makes it. -->
          {#each drafting.rolls.slice(0, FIRST_ROLLS) as roll, index (index)}
            <Dice {roll} animate />
          {/each}
          {#if drafting.rolls.length > FIRST_ROLLS}<span class="faint more">and {drafting.rolls.length - FIRST_ROLLS} more</span>{/if}
        </div>
      {/if}
      {#if drafting?.text}
        <!-- Screen readers hear the round once it's done, not every few words. -->
        <div class="narration writing" aria-hidden="true">{@html colourNames(draftNarration(drafting.text), world)}</div>
      {:else}
        <p class="muted"><span class="quill">✒︎</span> The DM is {drafting?.rolls.length ? "rolling the dice" : "thinking"}…</p>
      {/if}
    </section>
  {/if}
  {#if over}<p class="end">The end.</p>{/if}
  <div bind:this={end}></div>
</div>

<style>
  .story { padding: 1.25rem 1.4rem; }
  .round { scroll-margin-top: 0.75rem; }
  .whole { font-size: 0.82rem; padding: 0 0 0.75rem; min-height: 0; }
  /* A folded round: one line, its summary, opened with a click. */
  .round.recap + .round.recap { border-top: 0; margin-top: 0.15rem; padding-top: 0; }
  .unfold { width: 100%; display: grid; grid-template-columns: 8.75rem minmax(0, 1fr); gap: 0.75rem; align-items: baseline; text-align: left; border: 0; background: none; padding: 0.3rem 0; min-height: 0; color: var(--muted); }
  .unfold:hover .what { color: var(--text); }
  .unfold .when { flex: none; font-size: 0.72rem; text-transform: uppercase; letter-spacing: 0.1em; color: var(--accent); opacity: 0.75; }
  .unfold .what { font-family: var(--serif); font-size: 0.98rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* Room for the docked action box when the end comes into view. */
  .story > div:last-child { scroll-margin-bottom: 11rem; }
  .round + .round { border-top: 1px solid var(--line); margin-top: 1.25rem; padding-top: 1.25rem; }
  h2 { font-size: 0.8rem; font-family: var(--sans); text-transform: uppercase; letter-spacing: 0.1em; color: var(--accent); margin-bottom: 0.75rem; display: flex; align-items: center; gap: 0.4rem; }
  .listen { min-height: 0; padding: 0 0.25rem; font-size: 0.85rem; line-height: 1; opacity: 0.55; text-transform: none; }
  .listen:hover, .listen:focus-visible { opacity: 1; }
  @media (pointer: coarse) { .listen { min-height: 32px; min-width: 32px; opacity: 0.8; } }
  .actions { list-style: none; margin: 0 0 0.9rem; padding: 0 0 0 0.8rem; border-left: 2px solid var(--line); font-size: 0.9rem; color: var(--muted); display: grid; gap: 0.2rem; }
  .actions strong { color: var(--text); font-weight: 600; }
  .narration { font-family: var(--serif); font-size: 1.1rem; line-height: 1.65; }
  .narration :global(p) { margin: 0 0 0.85em; }
  .narration :global(strong) { color: #f3d79c; font-weight: 600; }
  .narration :global(.pc) { font-weight: 600; }
  .rolls { display: grid; grid-template-columns: auto 1fr; gap: 0.45rem 0.9rem; margin: 0 0 1rem; }
  .more { grid-column: 1 / -1; justify-self: start; font-size: 0.85rem; padding-left: 0; }
  .after-dice { animation: appear 0.5s ease-out both; animation-delay: var(--after); }
  @keyframes appear { from { opacity: 0; transform: translateY(4px); } to { opacity: 1; transform: none; } }
  /* A caret at the end of the narration while it's being written. */
  .writing :global(p:last-child)::after { content: "▍"; color: var(--accent); margin-left: 0.1em; animation: blink 1s steps(2, start) infinite; }
  @keyframes blink { to { visibility: hidden; } }
  .thinking .quill { display: inline-block; animation: write 1.2s ease-in-out infinite; }
  @keyframes write { 0%, 100% { transform: translateX(0) rotate(0); } 50% { transform: translateX(4px) rotate(-8deg); } }
  @media (prefers-reduced-motion: reduce) { .thinking .quill, .after-dice, .writing :global(p:last-child)::after { animation: none; } }
  .end { font-family: var(--serif); font-size: 1.3rem; text-align: center; margin: 1.5rem 0 0; }
</style>
