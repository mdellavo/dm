<script lang="ts">
  // How the server is doing right now: its release and uptime, spend against the
  // server's limit, rounds being played, paused or waiting, who's online, rate
  // limits hit, and its latest warnings and errors (kept in memory since it
  // started).
  import { onMount } from "svelte";
  import { get } from "../lib/api";
  import { link } from "../lib/router.svelte";

  interface Status {
    version: string;
    release: string | null;
    uptime_secs: number;
    database_bytes: number | null;
    claude: { api_key: boolean; model: string; effort: string | null; spent_usd: number; cost_limit_usd: number | null; over_cost_limit: boolean; rate_limited_for_secs: number | null };
    rounds_playing: string[];
    paused: { game: string; why: string }[];
    timers: { game: string; round: number; plays_in_secs: number }[];
    online: { game: string; players: number[]; spectators: number }[];
    rate_limits_hit: { limit: string; times: number }[];
    last_hour: { warnings: number; errors: number };
  }
  interface Line {
    at: number;
    level: "warn" | "error";
    target: string;
    message: string;
  }

  let status = $state<Status | null>(null);
  let lines = $state<Line[] | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);

  async function load() {
    loading = true;
    try {
      [status, lines] = await Promise.all([get<Status>("/admin/status"), get<{ lines: Line[] }>("/admin/errors?limit=50").then((found) => found.lines)]);
      error = null;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      loading = false;
    }
  }
  onMount(load);

  function uptime(secs: number) {
    const days = Math.floor(secs / 86400);
    const hours = Math.floor((secs % 86400) / 3600);
    const minutes = Math.floor((secs % 3600) / 60);
    return days ? `${days} d ${hours} h` : hours ? `${hours} h ${minutes} min` : `${minutes} min`;
  }
  const megabytes = (bytes: number) => `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  const money = (usd: number) => `$${usd.toFixed(2)}`;
  const time = (ms: number) => new Date(ms).toLocaleString();
</script>

<section class="card stack">
  <div class="head">
    <h2>Server</h2>
    <button type="button" class="quiet" onclick={load} disabled={loading}>{loading ? "Checking…" : "Check again"}</button>
  </div>
  {#if error}
    <p class="error">{error}</p>
  {:else if status}
    {const claude = $derived(status.claude)}
    <dl class="facts">
      <dt>Running</dt>
      <dd>{status.release ?? `version ${status.version}`}, up {uptime(status.uptime_secs)}{status.database_bytes ? ` · database ${megabytes(status.database_bytes)}` : ""}</dd>
      <dt>Claude</dt>
      <dd>
        {#if !claude.api_key}<span class="bad">No API key.</span>{/if}
        {claude.model}, {claude.effort ?? "default"} effort · {money(claude.spent_usd)} spent of {claude.cost_limit_usd ? money(claude.cost_limit_usd) : "no limit"}
        {#if claude.over_cost_limit}<span class="bad">Over the limit: every game is paused.</span>{/if}
        {#if claude.rate_limited_for_secs}<span class="bad">Rate limited for {claude.rate_limited_for_secs}s.</span>{/if}
      </dd>
      <dt>Rounds</dt>
      <dd>
        {status.rounds_playing.length ? `Playing in ${status.rounds_playing.join(", ")}.` : "None playing."}
        {status.timers.length ? `${status.timers.length} waiting on a timer.` : ""}
      </dd>
      <dt>Online</dt>
      <dd>
        {#if status.online.length}
          {#each status.online as here, index (here.game)}{index ? ", " : ""}<a href="/admin/games/{here.game}" onclick={link}>{here.game}</a> ({here.players.length}{here.spectators ? ` + ${here.spectators} watching` : ""}){/each}
        {:else}Nobody.{/if}
      </dd>
      <dt>Last hour</dt>
      <dd class={{ bad: status.last_hour.errors > 0 }}>{status.last_hour.errors} errors, {status.last_hour.warnings} warnings</dd>
      {#if status.rate_limits_hit.length}
        <dt>Rate limits hit</dt>
        <dd>{status.rate_limits_hit.map((hit) => `${hit.limit} ×${hit.times}`).join(", ")}</dd>
      {/if}
    </dl>
    {#if status.paused.length}
      <ul class="plain">
        {#each status.paused as pause (pause.game)}
          <li><a href="/admin/games/{pause.game}" onclick={link}>{pause.game}</a> is paused: <span class="faint">{pause.why}</span></li>
        {/each}
      </ul>
    {/if}
    {#if lines}
      <details>
        <summary>Latest warnings and errors ({lines.length}, since the server started)</summary>
        {#if lines.length}
          <ul class="plain log">
            {#each lines as line, index (index)}
              <li class={line.level}><span class="faint">{time(line.at)} · {line.target}</span><code>{line.message}</code></li>
            {/each}
          </ul>
        {:else}
          <p class="muted small">None.</p>
        {/if}
      </details>
    {/if}
  {:else}
    <p class="muted">Loading…</p>
  {/if}
</section>

<style>
  .head { display: flex; justify-content: space-between; align-items: center; gap: 1rem; }
  h2 { margin: 0; font-size: 1.1rem; }
  .head button { min-height: 0; padding: 0.25rem 0.6rem; font-size: 0.85rem; }
  .facts { display: grid; grid-template-columns: max-content 1fr; gap: 0.3rem 1rem; margin: 0; font-size: 0.88rem; }
  .facts dt { color: var(--muted); }
  .facts dd { margin: 0; min-width: 0; overflow-wrap: anywhere; }
  .bad { color: var(--danger); font-weight: 600; }
  .plain { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.3rem; font-size: 0.86rem; }
  summary { cursor: pointer; font-size: 0.85rem; color: var(--muted); }
  .log { margin-top: 0.5rem; max-height: 22rem; overflow: auto; }
  .log li { display: grid; gap: 0.1rem; padding: 0.35rem 0.5rem; border-left: 3px solid var(--line); }
  .log li.error { border-left-color: var(--danger); }
  .log span { font-size: 0.75rem; }
  .log code { font-family: var(--mono); font-size: 0.78rem; white-space: pre-wrap; overflow-wrap: anywhere; }
  .small { font-size: 0.82rem; margin: 0.4rem 0 0; }
  @media (max-width: 600px) { .facts { grid-template-columns: 1fr; } .facts dt { margin-top: 0.3rem; } }
</style>
