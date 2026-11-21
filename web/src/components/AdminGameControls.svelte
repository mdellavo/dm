<script lang="ts">
  // Unsticking and repairing a game: play its waiting round now, give it its own
  // budget, put its world right through the DM's own checked changes, or undo
  // rounds back to the world before one. Each says what happened.
  import { untrack } from "svelte";
  import { post } from "../lib/api";
  import type { AdminGameDetail } from "../lib/types";
  import ConfirmButton from "./ConfirmButton.svelte";

  let { detail, onchange }: { detail: AdminGameDetail; onchange: () => Promise<void> | void } = $props();
  const game = $derived(detail.game);
  let said = $state<string | null>(null);
  let error = $state<string | null>(null);
  let budget = $state(untrack(() => String(detail.game.cost_limit_usd ?? "")));
  let rewindTo = $state<number>(untrack(() => detail.rounds.at(-1)?.round ?? 0));
  let changes = $state('[{"op": "set_hp", "id": "", "hp": 10}]');

  async function run(what: () => Promise<string>) {
    said = null;
    error = null;
    try {
      said = await what();
      await onchange();
    } catch (e) {
      error = (e as Error).message;
    }
  }

  const play = () =>
    run(async () => {
      const answer = await post<{ started: boolean; reason: string | null }>(`/admin/games/${game.slug}/play`);
      return answer.started ? "The round is being played." : (answer.reason ?? "It can't be played now.");
    });

  function saveBudget(event: SubmitEvent) {
    event.preventDefault();
    const amount = budget.trim() === "" ? null : Number(budget);
    run(async () => {
      const answer = await post<{ cost_limit_usd: number | null; spent_usd: number }>(`/admin/games/${game.slug}/budget`, { cost_limit_usd: amount });
      const spent = `Spent $${answer.spent_usd.toFixed(2)}.`;
      return answer.cost_limit_usd === null ? `Back to the server's budget. ${spent}` : `Its budget is $${answer.cost_limit_usd}. ${spent}`;
    });
  }

  function fix(event: SubmitEvent) {
    event.preventDefault();
    let parsed: unknown;
    try {
      parsed = JSON.parse(changes);
    } catch {
      error = 'The changes aren\'t JSON: a list like [{"op": "move", "id": "alice", "x": 3, "y": 4}].';
      return;
    }
    run(async () => {
      await post(`/admin/games/${game.slug}/world`, { changes: parsed });
      return "The world is changed, and the party sees it.";
    });
  }

  const rewind = () =>
    run(async () => {
      await post(`/admin/games/${game.slug}/rewind`, { round: rewindTo });
      return `Back to before round ${rewindTo}.`;
    });
</script>

<section class="card stack controls">
  <h2>Repair</h2>
  <div class="row">
    <button type="button" onclick={play} disabled={game.status !== "active" || game.playing}>Play the waiting round</button>
    {#if game.paused}<span class="faint small">Paused: {game.paused}</span>{/if}
  </div>
  <form class="row" onsubmit={saveBudget}>
    <label for="budget">This game's budget ($)</label>
    <input id="budget" bind:value={budget} inputmode="decimal" placeholder={game.server_cost_limit_usd ? `server's: ${game.server_cost_limit_usd}` : "none"} />
    <button>Set</button>
  </form>
  {#if detail.rounds.length}
    <div class="row">
      <label for="rewind">Undo from round</label>
      <select id="rewind" bind:value={rewindTo}>
        {#each detail.rounds as round (round.round)}<option value={round.round}>{round.round}: {round.summary.slice(0, 50)}</option>{/each}
      </select>
      <ConfirmButton label="Undo" question="Undo round {rewindTo} and every round after it, for everyone?" yes="Undo them" onconfirm={rewind} />
    </div>
  {/if}
  <form class="stack fix" onsubmit={fix}>
    <label for="changes">Change the world (the DM's update_state ops, all or none)</label>
    <textarea id="changes" rows="3" bind:value={changes} spellcheck="false"></textarea>
    <div><button>Apply</button></div>
  </form>
  {#if said}<p class="said small">{said}</p>{/if}
  {#if error}<p class="error small">{error}</p>{/if}
</section>

<style>
  h2 { margin: 0; font-size: 1.1rem; }
  .row { display: flex; gap: 0.6rem; align-items: center; flex-wrap: wrap; }
  .row label, .fix label { font-size: 0.85rem; color: var(--muted); }
  .row input { width: 8rem; }
  .row select { max-width: 22rem; min-width: 0; }
  textarea { font-family: var(--mono); font-size: 0.8rem; width: 100%; }
  .small { font-size: 0.82rem; margin: 0; }
  .said { color: var(--good); }
  @media (pointer: coarse) { input, select, textarea { font-size: 16px; } }
</style>
