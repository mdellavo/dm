<script lang="ts">
  // A fight's turn order, over the top of the map: everyone in it, quickest first,
  // as the DM rolled it. Players who have acted this round are ticked, those still
  // to act are lit (yours brightest), the fallen are struck through, and the
  // round's countdown shows at the end.
  import { colour, markers, playerColour } from "../lib/look";
  import { portraits } from "../lib/portraits.svelte";
  import type { GameState, MemberView, Pending } from "../lib/types";

  let {
    state: world,
    members,
    pending,
    me = null,
    playsAt = null,
    playing = false,
  }: { state: GameState; members: MemberView[]; pending: Pending[]; me?: string | null; playsAt?: number | null; playing?: boolean } = $props();

  const letters = $derived(markers(world));
  const order = $derived(
    (world.initiative ?? []).flatMap((id) => {
      const entity = world.entities.find((candidate) => candidate.id === id);
      if (!entity) return [];
      const member = members.find((candidate) => candidate.entity_id === id);
      const acted = !!member && pending.some((action) => action.user_id === member.user_id);
      return [{ entity, member, acted, down: entity.hp === 0 }];
    }),
  );

  let now = $state(Date.now());
  $effect(() => {
    if (!playsAt) return;
    const timer = setInterval(() => (now = Date.now()), 500);
    return () => clearInterval(timer);
  });
  const left = $derived(playsAt && !playing ? Math.max(0, Math.ceil((playsAt - now) / 1000)) : null);
</script>

{#if order.length}
  <ol class="turns" aria-label="Turn order">
    {#each order as turn, index (turn.entity.id)}
      {@const player = turn.entity.kind === "player"}
      <li
        class:player
        class:enemy={turn.entity.kind === "monster"}
        class:acted={turn.acted}
        class:waiting={player && !turn.acted && !turn.down && !playing}
        class:mine={turn.entity.id === me}
        class:down={turn.down}
        style:--who={player ? playerColour(world, turn.entity.id) : colour(world, turn.entity)}
        title="{index + 1}. {turn.entity.name}{turn.down ? ', fallen' : player ? (turn.acted ? ', ready' : ', still to act') : ''}"
      >
        <span class="face" aria-hidden="true">
          {#if portraits[turn.entity.id]}<img src={portraits[turn.entity.id]} alt="" />{:else}{letters.get(turn.entity.id) ?? turn.entity.name.slice(0, 1)}{/if}
        </span>
        <span class="name">{turn.entity.name}</span>
        {#if turn.acted}<span class="tick" aria-hidden="true">✓</span>{/if}
      </li>
    {/each}
    {#if left !== null}<li class="clock" aria-label="{left} seconds left to act">⏱ {left}s</li>{/if}
  </ol>
{/if}

<style>
  .turns {
    position: absolute; z-index: 3; top: 0.6rem; left: 50%; transform: translateX(-50%);
    max-width: calc(100% - 7rem); margin: 0; padding: 0.3rem; list-style: none;
    display: flex; gap: 0.3rem; overflow-x: auto; scrollbar-width: none;
    border-radius: 999px; background: rgb(10 10 14 / 0.72); backdrop-filter: blur(4px);
    border: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
  }
  li { flex: none; display: flex; align-items: center; gap: 0.3rem; padding: 0.15rem 0.55rem 0.15rem 0.15rem; border-radius: 999px; font-size: 0.78rem; color: var(--muted); border: 1px solid transparent; }
  .face {
    width: 1.6rem; height: 1.6rem; border-radius: 50%; overflow: hidden; display: grid; place-items: center;
    background: color-mix(in srgb, var(--who) 35%, var(--surface-2)); box-shadow: inset 0 0 0 2px var(--who);
    font-weight: 700; font-size: 0.72rem; color: var(--text);
  }
  .face img { width: 100%; height: 100%; object-fit: cover; }
  .name { max-width: 7rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .enemy .name { color: #ff9b8f; }
  .player .name { color: var(--text); }
  .waiting { border-color: color-mix(in srgb, var(--who) 70%, transparent); background: color-mix(in srgb, var(--who) 16%, transparent); }
  .waiting.mine { box-shadow: 0 0 0 1px var(--who), 0 0 14px color-mix(in srgb, var(--who) 60%, transparent); animation: breathe 1.6s ease-in-out infinite; }
  .acted { opacity: 0.75; }
  .tick { color: var(--good); font-weight: 700; }
  .down { opacity: 0.45; }
  .down .name { text-decoration: line-through; }
  .clock { padding: 0.15rem 0.6rem; color: var(--text); font-variant-numeric: tabular-nums; }
  @keyframes breathe { 50% { box-shadow: 0 0 0 1px var(--who), 0 0 4px color-mix(in srgb, var(--who) 30%, transparent); } }
  @media (prefers-reduced-motion: reduce) { .waiting.mine { animation: none; } }
  @media (max-width: 600px) { .name { display: none; } li { padding-right: 0.15rem; } .turns { top: 2.6rem; } }
</style>
