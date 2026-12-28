<script lang="ts">
  // Rounds across every game that stand out, over the last few days: the dearest,
  // the slowest, those that failed, and those with refused tool calls or issues
  // the checks found, with the totals they're out of. The quickest way to a
  // prompt problem.
  import { onMount } from "svelte";
  import { get } from "../lib/api";
  import type { RoundStat } from "../lib/types";
  import AdminRoundStats from "./AdminRoundStats.svelte";

  interface Outliers {
    totals: { attempts: number; cost_usd: number; average_cost_usd: number; average_ms: number; failed: number; cache_read_share: number; cache_write_share: number };
    dearest: RoundStat[];
    slowest: RoundStat[];
    failed: RoundStat[];
    refused: RoundStat[];
    issues: RoundStat[];
  }
  type List = Exclude<keyof Outliers, "totals">;
  const LISTS: { key: List; label: string }[] = [
    { key: "dearest", label: "Dearest" },
    { key: "issues", label: "Issues" },
    { key: "refused", label: "Refused calls" },
    { key: "failed", label: "Failed" },
    { key: "slowest", label: "Slowest" },
  ];

  let days = $state(7);
  let found = $state<Outliers | null>(null);
  let list = $state<List>("dearest");
  let error = $state<string | null>(null);

  async function load() {
    try {
      found = await get<Outliers>(`/admin/outliers?days=${days}&limit=15`);
      error = null;
    } catch (e) {
      error = (e as Error).message;
    }
  }
  onMount(load);
  const percent = (share: number) => `${Math.round(share * 100)}%`;
</script>

<section class="card stack">
  <div class="head">
    <h2>Rounds that stand out</h2>
    <select bind:value={days} onchange={load} aria-label="How far back">
      <option value={1}>Last day</option>
      <option value={7}>Last week</option>
      <option value={30}>Last 30 days</option>
    </select>
  </div>
  {#if error}
    <p class="error">{error}</p>
  {:else if found}
    {const totals = $derived(found.totals)}
    <p class="faint small">
      {totals.attempts} attempts, ${totals.cost_usd.toFixed(2)} (about {(totals.average_cost_usd * 100).toFixed(1)}¢ and {(totals.average_ms / 1000).toFixed(1)}s each) ·
      {percent(totals.cache_read_share)} of input read from the cache, {percent(totals.cache_write_share)} written to it · {totals.failed} failed
    </p>
    <div class="tabs" role="tablist">
      {#each LISTS as { key, label } (key)}
        <button type="button" role="tab" aria-selected={list === key} class={{ active: list === key }} onclick={() => (list = key)}>{label} ({found[key].length})</button>
      {/each}
    </div>
    <AdminRoundStats stats={found[list]} games />
  {:else}
    <p class="muted">Loading…</p>
  {/if}
</section>

<style>
  h2 { margin: 0; font-size: 1.1rem; }
  .head { display: flex; justify-content: space-between; align-items: center; gap: 1rem; }
  .small { font-size: 0.82rem; margin: 0; }
  .tabs { display: flex; gap: 0.3rem; flex-wrap: wrap; }
  .tabs button { min-height: 0; padding: 0.2rem 0.6rem; font-size: 0.8rem; }
  .tabs .active { border-color: var(--accent); color: var(--accent); }
</style>
