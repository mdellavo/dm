<script lang="ts" module>
  const TUMBLE_MS = 650;
  const STAGGER_MS = 150;
  const FLICKER_MS = 70;

  /// How long a roll of `count` dice takes to land, from its start.
  export function landsAfter(count: number): number {
    return TUMBLE_MS + Math.max(0, count - 1) * STAGGER_MS;
  }
</script>

<script lang="ts">
  import { flashCrit } from "../lib/crit.svelte";
  import { onMount, untrack } from "svelte";
  import { BUZZ, buzz } from "../lib/device";
  import { sound } from "../lib/sound.svelte";
  import type { Roll } from "../lib/types";

  // `animate`: tumble before landing, for a round that's just been played. `delay`
  // (ms) staggers the rolls of one round. Both are read once, when the dice appear.
  let { roll, animate = false, delay = 0 }: { roll: Roll; animate?: boolean; delay?: number } = $props();

  const reduced = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  const faces = untrack(() => roll.faces);
  const tumbling = untrack(() => animate) && !reduced && faces.length > 0;

  // What each die shows: random faces while it tumbles, then its own.
  let shown = $state<number[]>(faces.slice());
  let landed = $state<boolean[]>(faces.map(() => !tumbling));
  const allLanded = $derived(landed.every(Boolean));

  onMount(() => {
    if (!tumbling) return;
    const sides = untrack(() => roll.sides);
    const start = untrack(() => delay);
    const timers: ReturnType<typeof setTimeout>[] = [];
    const flickers: ReturnType<typeof setInterval>[] = [];
    faces.forEach((face, index) => {
      timers.push(
        setTimeout(() => {
          flickers[index] = setInterval(() => (shown[index] = 1 + Math.floor(Math.random() * sides)), FLICKER_MS);
          if (index === 0) sound.effect("dice");
        }, start),
      );
      timers.push(
        setTimeout(() => {
          clearInterval(flickers[index]);
          shown[index] = face;
          landed[index] = true;
          // A phone buzzes as the roll's last die lands, more for a natural 20.
          if (index === faces.length - 1) buzz(sides === 20 && faces.includes(20) ? BUZZ.crit : BUZZ.landed);
          // A natural 20 rings out, and a 1 groans.
          if (sides === 20 && face === 20) {
            sound.effect("crit");
            flashCrit("crit");
          } else if (sides === 20 && face === 1) {
            sound.effect("fumble");
            flashCrit("fumble");
          }
        }, start + TUMBLE_MS + index * STAGGER_MS),
      );
    });
    return () => {
      timers.forEach(clearTimeout);
      flickers.forEach(clearInterval);
    };
  });

  const SHAPES = new Set([2, 4, 6, 8, 10, 12, 20, 100]);
  const shape = $derived(SHAPES.has(roll.sides) ? `d${roll.sides}` : "d6");
  const modifier = $derived(roll.modifier === 0 ? "" : `${roll.modifier > 0 ? "+" : "−"}${Math.abs(roll.modifier)}`);
  // The total says something new only with several dice, a modifier, or no faces.
  const showTotal = $derived(roll.faces.length !== 1 || roll.modifier !== 0);
  const label = $derived(
    `${roll.reason ? `${roll.reason}: ` : ""}${roll.dice}` +
      (roll.faces.length ? `, rolled ${roll.faces.join(", ")}${modifier ? `, ${modifier}` : ""}` : "") +
      `, total ${roll.total}`,
  );
</script>

<div class="roll" role="group" aria-label={label}>
  <span class="dice" aria-hidden="true">
    {#if roll.faces.length}
      {#each shown as face, index (index)}
        <span
          class="die {shape}"
          class:rolling={!landed[index]}
          class:landed={tumbling && landed[index]}
          class:crit={landed[index] && roll.sides === 20 && face === 20}
          class:fumble={landed[index] && roll.sides === 20 && face === 1}
        >
          <span class="face">{face}</span>
        </span>
      {/each}
      {#if modifier}<span class="modifier">{modifier}</span>{/if}
    {:else}
      <span class="spec">{roll.dice}</span>
    {/if}
    {#if showTotal}<span class="total" class:waiting={!allLanded}>= {roll.total}</span>{/if}
  </span>
  {#if roll.reason}<span class="reason">{roll.reason}</span>{/if}
</div>

<style>
  /* A row of the story's grid of rolls: dice in the first column, the reason in the
     second, so rows line up. */
  .roll {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: subgrid;
    align-items: center;
    font-size: 0.85rem;
  }
  .dice {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
    font-variant-numeric: tabular-nums;
  }
  .reason {
    color: var(--muted);
  }
  .spec,
  .modifier,
  .total {
    font-weight: 600;
  }
  .modifier {
    color: var(--muted);
  }
  .total {
    transition: opacity 0.2s;
  }
  .total.waiting {
    opacity: 0;
  }

  /* A die: an edge and a face, both cut to its shape, with the number on top. */
  .die {
    --shape: inset(0 round 22%);
    --edge: var(--muted);
    --fill: var(--surface-2);
    --ink: var(--text);
    position: relative;
    isolation: isolate;
    display: inline-grid;
    place-items: center;
    width: 2rem;
    height: 2rem;
  }
  .die::before,
  .die::after {
    content: "";
    position: absolute;
    clip-path: var(--shape);
  }
  .die::before {
    inset: 0;
    background: var(--edge);
  }
  .die::after {
    inset: 2px;
    background: var(--fill);
  }
  .face {
    position: relative;
    z-index: 1;
    font-weight: 700;
    font-size: 0.8rem;
    color: var(--ink);
  }
  .d2,
  .d100 {
    --shape: circle(50%);
  }
  .d4 {
    --shape: polygon(50% 4%, 97% 94%, 3% 94%);
  }
  .d4 .face {
    transform: translateY(22%);
    font-size: 0.7rem;
  }
  .d8 {
    --shape: polygon(50% 0, 100% 50%, 50% 100%, 0 50%);
  }
  .d10 {
    --shape: polygon(50% 0, 100% 45%, 50% 100%, 0 45%);
  }
  .d12 {
    --shape: polygon(50% 0, 97% 35%, 79% 96%, 21% 96%, 3% 35%);
  }
  .d20 {
    --shape: polygon(50% 0, 93% 25%, 93% 75%, 50% 100%, 7% 75%, 7% 25%);
  }
  .d100 .face {
    font-size: 0.7rem;
  }
  .crit {
    --edge: var(--accent);
    --fill: var(--accent);
    --ink: var(--accent-ink);
    filter: drop-shadow(0 0 6px var(--accent));
  }
  .fumble {
    --edge: var(--danger);
    --ink: var(--danger);
  }

  .rolling {
    animation: tumble 0.4s linear infinite;
  }
  .rolling .face {
    opacity: 0.7;
  }
  .landed {
    animation: land 0.3s ease-out;
  }
  @keyframes tumble {
    0% { transform: translateY(0) rotate(0); }
    25% { transform: translateY(-5px) rotate(90deg); }
    50% { transform: translateY(0) rotate(180deg); }
    75% { transform: translateY(-3px) rotate(270deg); }
    100% { transform: translateY(0) rotate(360deg); }
  }
  @keyframes land {
    0% { transform: scale(1.3); }
    100% { transform: scale(1); }
  }
  /* A natural 20 lands bigger, in a burst of gold. */
  .landed.crit {
    animation: crit-land 0.9s ease-out;
  }
  @keyframes crit-land {
    0% { transform: scale(1.7); filter: drop-shadow(0 0 18px var(--accent)) brightness(1.6); }
    40% { transform: scale(1.1); }
    100% { transform: scale(1); filter: drop-shadow(0 0 6px var(--accent)); }
  }
  .landed.fumble {
    animation: fumble-land 0.5s ease-out;
  }
  @keyframes fumble-land {
    0%, 100% { transform: translateX(0); }
    25% { transform: translateX(-3px) rotate(-6deg); }
    60% { transform: translateX(3px) rotate(4deg); }
  }
</style>
