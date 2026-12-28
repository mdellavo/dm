<script lang="ts">
  import { tick } from "svelte";
  import { draftNarration, narration } from "../lib/format";
  import { markNames, memberColour } from "../lib/look";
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
    tone = null,
    tileset = null,
  }: {
    rounds: PlayedRound[];
    members: MemberView[];
    thinking: number | null;
    over: boolean;
    draft?: Draft | null;
    acting?: Pending[];
    /// Reads a round aloud, for its 🔊 button; none where it can't be.
    onread?: ((round: PlayedRound) => void) | null;
    /// The world, for the players' colours and the names in the narration.
    state?: GameState | null;
    /// The game's tone and tileset, which set how the story looks: illuminated
    /// for fantasy, a terminal for sci-fi, plain print for the present day;
    /// typewritten for horror, brighter for comedy.
    tone?: string | null;
    tileset?: string | null;
  } = $props();

  const family = $derived(/scifi/.test(tileset ?? "") ? "scifi" : /present/.test(tileset ?? "") ? "modern" : "fantasy");
  const mood = $derived(tone === "horror" || tone === "eerie" ? "dread" : tone === "comedy" || tone === "whimsical" ? "bright" : "plain");

  // A name in the narration with a description shows it on hover, focus or a tap,
  // in a bubble fixed to the screen, as `Tip` does.
  let tip = $state<{ text: string; left: number; top: number; above: boolean } | null>(null);
  function named(event: Event): HTMLElement | null {
    return (event.target as HTMLElement | null)?.closest?.<HTMLElement>(".name[data-tip]") ?? null;
  }
  function showTip(event: Event) {
    const name = named(event);
    if (!name) return;
    const box = name.getBoundingClientRect();
    const width = Math.min(260, innerWidth * 0.7);
    const above = box.top > 90;
    tip = { text: name.dataset.tip ?? "", left: Math.max(8, Math.min(box.left, innerWidth - width - 8)), top: above ? box.top - 6 : box.bottom + 6, above };
  }
  function hideTip(event: Event) {
    if (named(event)) tip = null;
  }
  $effect(() => {
    if (!tip) return;
    const close = () => (tip = null);
    addEventListener("scroll", close, { capture: true, passive: true });
    return () => removeEventListener("scroll", close, { capture: true });
  });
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

<!-- svelte-ignore a11y_mouse_events_have_key_events, a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="story card {family} {mood}"
  bind:this={story}
  onmouseover={showTip}
  onmouseout={hideTip}
  onfocusin={showTip}
  onfocusout={hideTip}
  onclick={showTip}
  onkeydown={(event) => event.key === "Escape" && (tip = null)}
>
  {#if tip}<span class={['name-tip', { above: tip.above }]} role="tooltip" style:left="{tip.left}px" style:top="{tip.top}px">{tip.text}</span>{/if}
  {#if hidden > 0}
    <button class="quiet whole" aria-expanded={wholeStory} onclick={() => ((wholeStory = !wholeStory), (unfolded = new Set()))}>
      {wholeStory ? "Fold the earlier rounds" : `Show the whole story (${hidden} earlier ${hidden === 1 ? "round" : "rounds"})`}
    </button>
  {/if}
  {#each rounds as round, index (round.round)}
    {const live = $derived(round.round === awaited && round.round !== streamed)}
    {const times = $derived(timing(round.rolls.slice(0, FIRST_ROLLS)))}
    {const html = $derived(markNames(narration(round.narration), world))}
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
      <div class={["narration", { "after-dice": live && round.rolls.length > 0, "named-start": html.startsWith('<p><span class="name') }]} style:--after="{times.done}ms">{@html html}</div>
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
        <div class="narration writing" aria-hidden="true">{@html markNames(draftNarration(drafting.text), world)}</div>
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
  /* Names in the narration, by kind; players' carry their own colour. */
  .narration :global(.name) { font-weight: 600; }
  .narration :global(.name.monster) { color: #ff7b6e; }
  .narration :global(.name.npc) { color: #f5a3c7; }
  .narration :global(.name.item) { color: #e8c55a; }
  .narration :global(.name.feature) { color: #c99af0; }
  .narration :global(.name[data-tip]) { cursor: help; text-decoration: underline dotted color-mix(in srgb, currentColor 45%, transparent); text-underline-offset: 3px; border-radius: 3px; }
  .narration :global(.name[data-tip]:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .name-tip {
    position: fixed; z-index: 30; width: max-content; max-width: min(260px, 70vw); padding: 0.45rem 0.6rem;
    border: 1px solid var(--line); border-radius: 6px; background: rgb(20 20 24 / 0.97); box-shadow: 0 8px 24px rgb(0 0 0 / 0.45);
    color: var(--text); font: 400 0.82rem / 1.4 var(--sans); pointer-events: none;
  }
  .name-tip.above { transform: translateY(-100%); }

  /* Fantasy: warm, like old paper, each round opening on an illuminated letter. */
  .story.fantasy { background: radial-gradient(120% 80% at 50% 0%, rgb(243 215 156 / 0.07), transparent 70%), var(--surface); }
  .fantasy .round:not(.recap):not(.thinking) .narration:not(.named-start) :global(p:first-child::first-letter) {
    float: left; font-size: 3.2em; line-height: 0.85; padding: 0.06em 0.12em 0 0; font-weight: 700;
    color: #f0c46a; text-shadow: 0 0 14px rgb(240 180 80 / 0.35), 0 2px 0 rgb(0 0 0 / 0.5);
  }
  .fantasy h2::before { content: "✦"; color: #e0a84f; font-size: 0.85em; }

  /* Sci-fi: a terminal, cool and lit. */
  .story.scifi { background: repeating-linear-gradient(0deg, rgb(120 220 255 / 0.025) 0 1px, transparent 1px 3px), radial-gradient(120% 80% at 50% 0%, rgb(80 200 255 / 0.07), transparent 70%), var(--surface); }
  .scifi .narration { font-family: var(--mono); font-size: 0.95rem; line-height: 1.7; color: #d4ecf4; }
  .scifi .narration :global(strong) { color: #7fe3ff; }
  .scifi h2 { color: #5fd4ff; }
  .scifi h2::before { content: "▸"; }
  .scifi .unfold .when { color: #5fd4ff; }

  /* The present day: plain print. */
  .modern .narration { font-family: var(--sans); font-size: 1.02rem; line-height: 1.65; }
  .modern .narration :global(strong) { color: #ffd27a; }

  /* Horror and eerie stories: typewritten, colder, with red where it matters. */
  .story.dread { background: radial-gradient(130% 90% at 50% 40%, transparent 50%, rgb(0 0 0 / 0.35)), var(--surface); }
  .dread .narration { font-family: "American Typewriter", "Courier Prime", "Courier New", monospace; font-size: 1rem; line-height: 1.75; color: #d8d3cc; letter-spacing: 0.01em; }
  .dread .narration :global(strong) { color: #e06a5a; }
  .dread h2 { color: #c25a4c; }
  .dread.fantasy .round:not(.recap):not(.thinking) .narration:not(.named-start) :global(p:first-child::first-letter) { color: #c25a4c; text-shadow: 0 2px 0 rgb(0 0 0 / 0.6); }
  .dread.fantasy h2::before { content: "†"; color: #c25a4c; }

  /* Comedy and whimsy: brighter colours. */
  .bright .narration :global(strong) { color: #ffd65c; }
  .bright.fantasy .round:not(.recap):not(.thinking) .narration:not(.named-start) :global(p:first-child::first-letter) { color: #ff8ad8; text-shadow: 0 0 14px rgb(255 138 216 / 0.4), 0 2px 0 rgb(0 0 0 / 0.5); }
  .bright.fantasy h2::before { content: "✿"; color: #ff8ad8; }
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
