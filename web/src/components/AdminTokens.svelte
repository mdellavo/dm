<script lang="ts">
  // Your API tokens, for running this server from Claude through dm-mcp (or any
  // tool): each works only for the admin API, only while you're an admin, and is
  // shown whole once, when it's made.
  import { onMount } from "svelte";
  import { get, post } from "../lib/api";
  import { relativeTime } from "../lib/format";
  import ConfirmButton from "./ConfirmButton.svelte";

  interface Token {
    id: number;
    name: string;
    created_at: number;
    last_used_at: number | null;
  }

  let tokens = $state<Token[] | null>(null);
  let name = $state("Claude");
  let made = $state<string | null>(null);
  let copied = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function load() {
    try {
      tokens = (await get<{ tokens: Token[] }>("/admin/tokens")).tokens;
    } catch (e) {
      error = (e as Error).message;
    }
  }
  onMount(load);

  async function make(event: SubmitEvent) {
    event.preventDefault();
    if (!name.trim() || busy) return;
    busy = true;
    error = null;
    try {
      made = (await post<{ token: string }>("/admin/tokens", { name: name.trim() })).token;
      copied = false;
      await load();
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  async function revoke(id: number) {
    await post(`/admin/tokens/${id}/revoke`);
    await load();
  }

  async function copy() {
    if (!made) return;
    try {
      await navigator.clipboard.writeText(made);
      copied = true;
    } catch {
      copied = false;
    }
  }
</script>

<section class="card stack">
  <h2>API tokens</h2>
  <p class="faint small">
    For running this server from Claude with <code>dm-mcp</code>, or from scripts: a token can do what this page can, and
    nothing else. It stops working if you revoke it or leave the admins file.
  </p>

  {#if made}
    <div class="made">
      <p class="small">Your new token. Copy it now: it won't be shown again.</p>
      <div class="row">
        <input readonly value={made} aria-label="The new token" onfocus={(event) => event.currentTarget.select()} />
        <button type="button" onclick={copy}>{copied ? "Copied" : "Copy"}</button>
        <button type="button" class="quiet" onclick={() => (made = null)}>Done</button>
      </div>
      <p class="faint small">Set it as <code>DM_ADMIN_TOKEN</code> where Claude runs <code>dm-mcp</code>.</p>
    </div>
  {/if}

  <form class="row" onsubmit={make}>
    <input aria-label="Token name" maxlength="60" placeholder="What it's for" bind:value={name} />
    <button class="primary" disabled={busy || !name.trim()}>Make a token</button>
  </form>
  {#if error}<p class="error">{error}</p>{/if}

  {#if tokens && tokens.length}
    <ul class="plain">
      {#each tokens as token (token.id)}
        <li>
          <span class="what">
            <strong>{token.name}</strong>
            <span class="faint small">made {relativeTime(token.created_at)} · {token.last_used_at ? `last used ${relativeTime(token.last_used_at)}` : "never used"}</span>
          </span>
          <ConfirmButton label="Revoke" question="Stop this token working?" yes="Revoke" onconfirm={() => revoke(token.id)} />
        </li>
      {/each}
    </ul>
  {:else if tokens}
    <p class="muted small">No tokens yet.</p>
  {/if}
</section>

<style>
  h2 { margin: 0; font-size: 1.1rem; }
  .small { font-size: 0.82rem; margin: 0; }
  code { font-family: var(--mono); font-size: 0.85em; }
  .row { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; }
  .row input { flex: 1 1 14rem; min-width: 0; }
  .made { display: grid; gap: 0.45rem; padding: 0.75rem 0.9rem; border-left: 3px solid var(--accent); background: var(--surface-2); border-radius: 6px; }
  .made input { font-family: var(--mono); font-size: 0.8rem; }
  .plain { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.2rem; }
  .plain li { display: flex; justify-content: space-between; align-items: center; gap: 0.75rem; flex-wrap: wrap; padding: 0.4rem 0; border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent); }
  .what { display: grid; gap: 0.05rem; min-width: 0; }
  @media (pointer: coarse) { .row input { font-size: 16px; } }
</style>
