<script lang="ts">
  // The admin panel's players: searched by name or email, sorted by what matters
  // right now, in a list that scrolls on its own however many there are. Each opens
  // onto their own screen (`routes/AdminUser.svelte`).
  import { onMount } from "svelte";
  import { get } from "../lib/api";
  import { relativeTime } from "../lib/format";
  import { link, router } from "../lib/router.svelte";
  import type { AdminUser } from "../lib/types";

  let users = $state<AdminUser[] | null>(null);
  let error = $state<string | null>(null);
  let query = $state("");
  let filter = $state<"all" | "active" | "admins" | "never" | "disabled">("all");
  let sort = $state<"joined" | "seen" | "spend" | "games" | "name">("joined");

  onMount(async () => {
    try {
      users = (await get<{ users: AdminUser[] }>("/admin/users")).users;
    } catch (e) {
      error = (e as Error).message;
    }
  });

  const DAY = 86_400_000;
  const label = (user: AdminUser) => user.name ?? user.email;
  const shown = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const now = Date.now();
    const kept = (users ?? []).filter((user) => {
      if (filter === "active" && !(user.last_seen && now - user.last_seen < 7 * DAY)) return false;
      if (filter === "admins" && !user.admin) return false;
      if (filter === "never" && user.games_owned + user.games_joined > 0) return false;
      if (filter === "disabled" && !user.disabled_at) return false;
      const text = `${user.name ?? ""} ${user.email}`.toLowerCase();
      return words.every((word) => text.includes(word));
    });
    const by: Record<typeof sort, (a: AdminUser, b: AdminUser) => number> = {
      joined: (a, b) => b.created_at - a.created_at,
      seen: (a, b) => (b.last_seen ?? 0) - (a.last_seen ?? 0),
      spend: (a, b) => b.cost_usd - a.cost_usd,
      games: (a, b) => b.games_owned + b.games_joined - (a.games_owned + a.games_joined),
      name: (a, b) => label(a).localeCompare(label(b)),
    };
    return [...kept].sort(by[sort]);
  });
  const seenThisWeek = $derived((users ?? []).filter((user) => user.last_seen && Date.now() - user.last_seen < 7 * DAY).length);

  function money(usd: number) {
    if (usd === 0) return "$0";
    return usd < 1 ? `${(usd * 100).toFixed(1)}¢` : `$${usd.toFixed(2)}`;
  }
</script>

<section class="card stack users">
  <div class="top">
    <h2>Players</h2>
    {#if users}<p class="faint small">{users.length} in all, {seenThisWeek} seen this week</p>{/if}
  </div>
  {#if error}
    <p class="error">{error}</p>
  {:else if !users}
    <p class="muted">Loading…</p>
  {:else}
    <div class="controls">
      <input type="search" placeholder="Search by name or email" aria-label="Search players" bind:value={query} />
      <div class="chips" role="group" aria-label="Show">
        {#each [["all", "All"], ["active", "Seen this week"], ["never", "No games"], ["admins", "Admins"], ["disabled", "Disabled"]] as const as [id, text] (id)}
          <button type="button" class="chip" aria-pressed={filter === id} onclick={() => (filter = id)}>{text}</button>
        {/each}
      </div>
      <label class="sort">
        Sort
        <select bind:value={sort}>
          <option value="joined">Newest</option>
          <option value="seen">Last seen</option>
          <option value="spend">Spend</option>
          <option value="games">Games</option>
          <option value="name">Name</option>
        </select>
      </label>
    </div>
    <div class="list">
      <table>
        <thead>
          <tr><th>Player</th><th>Joined</th><th>Last seen</th><th class="num">Games</th><th class="num">Actions</th><th class="num">Spend</th><th class="num">Today</th></tr>
        </thead>
        <tbody>
          {#each shown as user (user.id)}
            <tr class={['player', { off: user.disabled_at }]} onclick={() => router.navigate(`/admin/users/${user.id}`)}>
              <td><div class="who">
                <a class="name" href="/admin/users/{user.id}" onclick={(event) => (event.stopPropagation(), link(event))}>
                  {label(user)}{#if user.admin}<span class="tag">admin</span>{/if}{#if user.disabled_at}<span class="tag off">disabled</span>{/if}
                </a>
                {#if user.name}<span class="faint email">{user.email}</span>{/if}
              </div></td>
              <td title={new Date(user.created_at).toLocaleString()}>{relativeTime(user.created_at)}</td>
              <td>{user.last_seen ? relativeTime(user.last_seen) : "never"}</td>
              <td class="num" title="{user.games_owned} started, {user.games_joined} joined, {user.games_active} under way">
                {user.games_owned + user.games_joined}{#if user.games_active}<span class="faint"> · {user.games_active} on</span>{/if}
              </td>
              <td class="num">{user.actions}</td>
              <td class="num">{money(user.cost_usd)}</td>
              <td class="num">{user.cost_day_usd ? money(user.cost_day_usd) : "–"}</td>
            </tr>
          {:else}
            <tr><td colspan="7" class="muted none">No players match.</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  .top { display: flex; align-items: baseline; justify-content: space-between; gap: 1rem; flex-wrap: wrap; }
  .top h2 { margin: 0; }
  .small { font-size: 0.85rem; margin: 0; }
  .controls { display: flex; flex-wrap: wrap; gap: 0.6rem; align-items: center; }
  .controls input { flex: 1 1 14rem; min-width: 0; }
  .chips { display: flex; gap: 0.35rem; flex-wrap: wrap; }
  .chip { min-height: 0; padding: 0.25em 0.7em; border-radius: 99px; font: inherit; font-size: 0.8rem; background: var(--surface-2); border: 1px solid var(--line); color: var(--text); }
  .chip[aria-pressed="true"] { border-color: var(--accent); color: var(--accent); }
  .sort { display: flex; align-items: center; gap: 0.4rem; margin: 0; font-size: 0.85rem; color: var(--muted); }
  .sort select { padding: 0.25rem 0.4rem; }
  /* However many players there are, the list keeps its height and scrolls. */
  .list { max-height: 32rem; overflow: auto; border: 1px solid var(--line); border-radius: 8px; overscroll-behavior: contain; }
  table { width: 100%; border-collapse: collapse; font-size: 0.88rem; }
  thead th { position: sticky; top: 0; z-index: 1; background: var(--surface); text-align: left; font-weight: 600; color: var(--muted); font-size: 0.78rem; padding: 0.5rem 0.6rem; border-bottom: 1px solid var(--line); white-space: nowrap; }
  td { padding: 0.45rem 0.6rem; border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent); white-space: nowrap; vertical-align: top; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .player { cursor: pointer; }
  .player:hover { background: var(--surface-2); }
  .player.off { opacity: 0.6; }
  .tag.off { background: var(--danger); color: #fff; }
  .who { display: grid; gap: 0.05rem; max-width: 18rem; }
  .name { color: var(--text); font-weight: 600; text-decoration: none; overflow: hidden; text-overflow: ellipsis; }
  .name:hover { text-decoration: underline; }
  .email { font-size: 0.78rem; overflow: hidden; text-overflow: ellipsis; }
  .tag { margin-left: 0.4rem; font-size: 0.68rem; font-weight: 500; padding: 0.05em 0.5em; border-radius: 99px; background: var(--accent); color: var(--accent-ink); }
  .none { padding: 1rem; }
</style>
