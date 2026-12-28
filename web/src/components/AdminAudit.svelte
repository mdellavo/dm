<script lang="ts">
  // What admins have done, newest first: who, how (this page, or an API token, such
  // as Claude's through dm-mcp), what and to what.
  import { onMount } from "svelte";
  import { get } from "../lib/api";
  import { relativeTime } from "../lib/format";
  import { link } from "../lib/router.svelte";

  interface Entry {
    id: number;
    at: number;
    admin: string;
    via: string;
    action: string;
    target: string | null;
    detail: Record<string, unknown>;
  }

  const PAGE = 30;
  const ACTIONS: Record<string, string> = {
    end_game: "Ended a game",
    remove_player: "Removed a player",
    unban_player: "Let a player back in",
    disable_account: "Turned an account off",
    enable_account: "Turned an account on",
    sign_out_everywhere: "Signed a player out everywhere",
    change_settings: "Changed the limits",
    create_token: "Made an API token",
    revoke_token: "Revoked an API token",
  };

  let entries = $state<Entry[] | null>(null);
  let more = $state(false);
  let error = $state<string | null>(null);

  async function load(before?: number) {
    try {
      const found = (await get<{ entries: Entry[] }>(`/admin/audit?limit=${PAGE}${before ? `&before=${before}` : ""}`)).entries;
      entries = before ? [...(entries ?? []), ...found] : found;
      more = found.length === PAGE;
    } catch (e) {
      error = (e as Error).message;
    }
  }
  onMount(() => load());

  /// Where the target goes on this site, if anywhere.
  function href(target: string | null) {
    const [kind, id] = (target ?? "").split(" ");
    if (kind === "game" && id) return `/admin/games/${id}`;
    if (kind === "user" && id) return `/admin/users/${id}`;
    return null;
  }

  /// The detail worth a glance: what settings changed to, whose account, and so on.
  function summary(entry: Entry) {
    const detail = entry.detail;
    if (entry.action === "change_settings") {
      const set = Object.entries((detail.set as Record<string, unknown>) ?? {}).map(([key, value]) => `${key} → ${value ?? "none"}`);
      const reset = ((detail.reset as string[]) ?? []).map((key) => `${key} reset`);
      return [...set, ...reset].join(", ");
    }
    return [detail.email, detail.name, detail.sessions != null ? `${detail.sessions} sessions` : null].filter(Boolean).join(" · ");
  }
</script>

<section class="card stack">
  <h2>Admin log</h2>
  {#if error}
    <p class="error">{error}</p>
  {:else if !entries}
    <p class="muted">Loading…</p>
  {:else if !entries.length}
    <p class="muted small">Nothing yet.</p>
  {:else}
    <ul class="plain">
      {#each entries as entry (entry.id)}
        {const to = $derived(href(entry.target))}
        <li>
          <span><strong>{ACTIONS[entry.action] ?? entry.action}</strong>{#if entry.target}: {#if to}<a href={to} onclick={link}>{entry.target}</a>{:else}{entry.target}{/if}{/if}</span>
          {#if summary(entry)}<span class="detail">{summary(entry)}</span>{/if}
          <span class="faint small">{entry.admin} · {entry.via === "page" ? "admin page" : entry.via} · <span title={new Date(entry.at).toLocaleString()}>{relativeTime(entry.at)}</span></span>
        </li>
      {/each}
    </ul>
    {#if more}<button type="button" class="quiet" onclick={() => load(entries?.at(-1)?.id)}>Show older</button>{/if}
  {/if}
</section>

<style>
  h2 { margin: 0; font-size: 1.1rem; }
  .small { font-size: 0.78rem; margin: 0; }
  .plain { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.1rem; max-height: 26rem; overflow: auto; font-size: 0.88rem; }
  .plain li { display: grid; gap: 0.1rem; padding: 0.45rem 0; border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent); min-width: 0; }
  .detail { font-size: 0.8rem; color: var(--muted); overflow-wrap: anywhere; }
  button { justify-self: start; }
</style>
