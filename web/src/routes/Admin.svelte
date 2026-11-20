<script lang="ts">
  // The admin panel: how many people and games there are, what rounds have cost,
  // day by day, every player, and the latest games. Only admins get it; the server hides it from
  // everyone else.
  import { onMount } from "svelte";
  import { get } from "../lib/api";
  import { relativeTime } from "../lib/format";
  import { link } from "../lib/router.svelte";
  import type { AdminPanel, AdminDay } from "../lib/types";
  import AdminUsers from "../components/AdminUsers.svelte";
  import AdminTokens from "../components/AdminTokens.svelte";

  let panel = $state<AdminPanel | null>(null);
  let error = $state<string | null>(null);

  onMount(async () => {
    try {
      panel = await get<AdminPanel>("/admin");
    } catch (e) {
      error = (e as Error).message;
    }
  });

  type Measure = "cost_usd" | "rounds" | "users" | "games";
  const MEASURES: { key: Measure; label: string }[] = [
    { key: "cost_usd", label: "Cost" },
    { key: "rounds", label: "Rounds" },
    { key: "users", label: "New players" },
    { key: "games", label: "New games" },
  ];
  let measure = $state<Measure>("cost_usd");
  /// The day the readout shows: the one pointed at, or the latest.
  let pointed = $state<number | null>(null);

  const days = $derived(panel?.days ?? []);
  const top = $derived(Math.max(...days.map((day) => day[measure]), 0));
  const shown = $derived(days[pointed ?? days.length - 1]);
  const total30 = $derived(days.reduce((sum, day) => sum + day[measure], 0));
  const busy = $derived([...days].reverse().filter((day) => day.users || day.games || day.rounds || day.cost_usd));

  function money(usd: number) {
    if (usd === 0) return "$0";
    return usd < 1 ? `${(usd * 100).toFixed(1)}¢` : `$${usd.toFixed(2)}`;
  }

  function value(day: AdminDay, key: Measure) {
    return key === "cost_usd" ? money(day.cost_usd) : String(day[key]);
  }

  function shortDay(day: string) {
    return new Date(`${day}T00:00:00Z`).toLocaleDateString(undefined, { month: "short", day: "numeric", timeZone: "UTC" });
  }

  const status = { lobby: "Gathering", active: "Playing", over: "Finished" } as const;
</script>

<div class="page stack">
  <h1>Admin</h1>
  {#if error}
    <p class="error">{error}</p>
  {:else if !panel}
    <p class="muted">Loading…</p>
  {:else}
    {@const totals = panel.totals}
    <section class="tiles" aria-label="Totals">
      <div class="tile"><span class="label">Players</span><span class="number">{totals.users}</span></div>
      <div class="tile"><span class="label">Games</span><span class="number">{totals.games}</span><span class="note">{totals.running} not over</span></div>
      <div class="tile"><span class="label">Rounds</span><span class="number">{totals.rounds}</span></div>
      <div class="tile">
        <span class="label">Total cost</span><span class="number">{money(totals.cost_usd)}</span>
        <span class="note">{totals.rounds ? `${money(totals.cost_usd / totals.rounds)} a round` : "no rounds yet"}</span>
      </div>
    </section>

    <section class="card stack">
      <div class="chart-head">
        <h2>Last 30 days</h2>
        <div class="measures" role="tablist" aria-label="What to show">
          {#each MEASURES as option (option.key)}
            <button role="tab" aria-selected={measure === option.key} class:on={measure === option.key} onclick={() => (measure = option.key)}>{option.label}</button>
          {/each}
        </div>
      </div>
      {#if shown}
        <p class="readout">
          <strong>{value(shown, measure)}</strong>
          <span class="muted">on {shortDay(shown.day)} · {MEASURES.find((option) => option.key === measure)?.label.toLowerCase()} over 30 days: {measure === "cost_usd" ? money(total30) : total30}</span>
        </p>
      {/if}
      <div class="chart" role="group" onpointerleave={() => (pointed = null)} aria-label="{MEASURES.find((option) => option.key === measure)?.label} each day for the last 30 days. The table below has the numbers.">
        <span class="axis top">{top === 0 ? "" : measure === "cost_usd" ? money(top) : top}</span>
        <div class="bars">
          {#each days as day, index (day.day)}
            <button
              class="column"
              class:pointed={pointed === index}
              aria-label="{shortDay(day.day)}: {value(day, measure)}"
              onpointerenter={() => (pointed = index)}
              onfocus={() => (pointed = index)}
              onblur={() => (pointed = null)}
            >
              <span class="bar" style:height="{top ? (day[measure] / top) * 100 : 0}%"></span>
            </button>
          {/each}
        </div>
        <div class="dates muted">
          <span>{days[0] ? shortDay(days[0].day) : ""}</span>
          <span>Today (UTC)</span>
        </div>
      </div>
    </section>

    <section class="card stack">
      <h2>By day</h2>
      {#if busy.length === 0}
        <p class="muted">Nothing has happened in the last 30 days.</p>
      {:else}
        <div class="scroll">
          <table>
            <thead><tr><th>Day (UTC)</th><th class="num">New players</th><th class="num">New games</th><th class="num">Rounds</th><th class="num">Cost</th></tr></thead>
            <tbody>
              {#each busy as day (day.day)}
                <tr><td>{shortDay(day.day)}</td><td class="num">{day.users}</td><td class="num">{day.games}</td><td class="num">{day.rounds}</td><td class="num">{money(day.cost_usd)}</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
        <p class="faint small">Days with nothing in them are left out.</p>
      {/if}
    </section>

    <AdminUsers />

    <section class="card stack">
      <h2>Recent games</h2>
      {#if panel.recent_games.length === 0}
        <p class="muted">No games yet.</p>
      {:else}
        <div class="scroll">
          <table>
            <thead><tr><th>Game</th><th>Owner</th><th>Status</th><th class="num">Round</th><th class="num">Players</th><th class="num">Cost</th><th class="num">A round</th><th>Last played</th></tr></thead>
            <tbody>
              {#each panel.recent_games as game (game.slug)}
                <tr>
                  <td class="premise" title={game.premise}><a class="slug" href="/admin/games/{game.slug}" onclick={link}>{game.slug}</a><span class="muted">{game.premise}</span></td>
                  <td>{game.owner}</td>
                  <td>{status[game.status]}</td>
                  <td class="num">{game.round}</td>
                  <td class="num">{game.players}</td>
                  <td class="num">{money(game.cost_usd)}</td>
                  <td class="num">{game.round ? money(game.cost_usd / game.round) : "–"}</td>
                  <td>{relativeTime(game.updated_at)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>

    <p class="faint small">
      The DM plays with {panel.settings.model}, at {panel.settings.effort ?? "the model's default"} effort.
      Limits: {panel.settings.game_cost_limit_usd ? money(panel.settings.game_cost_limit_usd) : "none"} a game,
      {panel.settings.user_daily_cost_usd ? money(panel.settings.user_daily_cost_usd) : "none"} a player a day,
      {panel.settings.cost_limit_usd ? money(panel.settings.cost_limit_usd) : "none"} for the server.
      Costs are estimates, counted for every attempt at a round.
    </p>

    <AdminTokens />
  {/if}
</div>

<style>
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 0.75rem;
  }
  .tile {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    padding: 0.9rem 1rem;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .label,
  .note {
    font-size: 0.85rem;
    color: var(--muted);
  }
  .number {
    font-size: 1.8rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .chart-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    flex-wrap: wrap;
  }
  .chart-head h2 {
    margin: 0;
  }
  .measures {
    display: flex;
    gap: 0.25rem;
    flex-wrap: wrap;
  }
  .measures button {
    padding: 0.3em 0.75em;
    font-size: 0.9rem;
    background: none;
    color: var(--muted);
  }
  .measures button.on {
    background: var(--surface-2);
    color: var(--text);
    border-color: var(--muted);
  }
  .readout {
    margin: 0;
    display: flex;
    gap: 0.5rem;
    align-items: baseline;
    flex-wrap: wrap;
  }
  .readout strong {
    font-size: 1.3rem;
    font-variant-numeric: tabular-nums;
  }
  .chart {
    position: relative;
  }
  .axis.top {
    position: absolute;
    top: -0.2rem;
    left: 0;
    font-size: 0.75rem;
    color: var(--faint);
  }
  .bars {
    display: flex;
    align-items: stretch;
    gap: 2px;
    height: 160px;
    padding-top: 1rem;
    border-bottom: 1px solid var(--line);
    background: linear-gradient(var(--line), var(--line)) 0 1rem / 100% 1px no-repeat;
  }
  .column {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: flex-end;
    padding: 0;
    border: none;
    border-radius: 0;
    background: none;
  }
  .column:focus-visible {
    outline-offset: 0;
  }
  .bar {
    display: block;
    width: 100%;
    min-height: 0;
    background: var(--accent);
    opacity: 0.75;
    border-radius: 4px 4px 0 0;
  }
  .column.pointed .bar {
    opacity: 1;
  }
  .dates {
    display: flex;
    justify-content: space-between;
    font-size: 0.75rem;
    margin-top: 0.3rem;
  }
  .scroll {
    overflow-x: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.9rem;
  }
  th,
  td {
    text-align: left;
    padding: 0.45rem 0.6rem;
    border-bottom: 1px solid var(--line);
    white-space: nowrap;
  }
  th {
    color: var(--muted);
    font-weight: 500;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .premise {
    max-width: 22rem;
    white-space: normal;
  }
  .premise span {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .slug {
    font-family: var(--mono);
    font-size: 0.85rem;
  }
  .small {
    font-size: 0.85rem;
  }
</style>
