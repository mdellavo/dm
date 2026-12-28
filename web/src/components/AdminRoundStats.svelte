<script lang="ts">
  // Rounds in numbers: each attempt's model, cost, tokens (and how much of the
  // input came from the cache), requests, time, refused tool calls, and what the
  // checks found. With `games`, each row says which game, linking to it.
  import { link } from "../lib/router.svelte";
  import type { RoundStat } from "../lib/types";

  let { stats, games = false }: { stats: RoundStat[]; games?: boolean } = $props();

  const money = (usd: number) => (usd < 1 ? `${(usd * 100).toFixed(1)}¢` : `$${usd.toFixed(2)}`);
  const cached = (stat: RoundStat) => {
    const all = stat.input_tokens + stat.cache_read_tokens + stat.cache_write_tokens;
    return all ? `${Math.round((100 * stat.cache_read_tokens) / all)}%` : "–";
  };
  const thousands = (tokens: number) => (tokens >= 1000 ? `${(tokens / 1000).toFixed(1)}k` : String(tokens));
  const short = (model: string) => model.replace(/^claude-/, "");
</script>

{#if stats.length}
  <div class="scroll">
    <table>
      <thead>
        <tr>
          {#if games}<th>Game</th>{/if}
          <th>Round</th><th>Model</th><th class="n">Cost</th><th class="n">In</th><th class="n">Out</th><th class="n">Cached</th><th class="n">Calls</th><th class="n">Time</th><th class="n">Refused</th><th>Issues</th>
        </tr>
      </thead>
      <tbody>
        {#each stats as stat, index (index)}
          <tr class={{ failed: !stat.played }}>
            {#if games}<td><a href="/admin/games/{stat.game}" onclick={link}>{stat.game}</a></td>{/if}
            <td>{stat.round}{#if !stat.played} <span class="bad">failed</span>{/if}</td>
            <td class="faint">{short(stat.model)}</td>
            <td class="n">{money(stat.cost_usd)}</td>
            <td class="n">{thousands(stat.input_tokens + stat.cache_read_tokens + stat.cache_write_tokens)}</td>
            <td class="n">{thousands(stat.output_tokens)}</td>
            <td class="n">{cached(stat)}</td>
            <td class="n">{stat.requests}</td>
            <td class="n">{(stat.ms / 1000).toFixed(1)}s</td>
            <td class={['n', { bad: stat.refused > 0 }]}>{stat.refused}</td>
            <td class="issues">{stat.issues.join("; ")}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{:else}
  <p class="muted small">No numbers yet: they're kept for rounds played from now on.</p>
{/if}

<style>
  .scroll { overflow-x: auto; max-height: 24rem; overflow-y: auto; }
  table { width: 100%; border-collapse: collapse; font-size: 0.8rem; }
  th, td { padding: 0.3rem 0.5rem; text-align: left; border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent); white-space: nowrap; }
  th { color: var(--muted); font-weight: 600; position: sticky; top: 0; background: var(--surface); }
  .n { text-align: right; font-variant-numeric: tabular-nums; }
  .issues { white-space: normal; min-width: 14rem; color: var(--hurt); }
  .bad { color: var(--danger); font-weight: 600; }
  .failed td { background: color-mix(in srgb, var(--danger) 8%, transparent); }
  .small { font-size: 0.82rem; margin: 0; }
</style>
