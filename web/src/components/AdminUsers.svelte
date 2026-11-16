<script lang="ts">
  // The admin panel's players: searched by name or email, sorted by what matters
  // right now, in a list that scrolls on its own however many there are. Opening a
  // player shows their games and what each has cost.
  import { onMount } from "svelte";
  import { get } from "../lib/api";
  import { relativeTime } from "../lib/format";
  import type { AdminUser, AdminUserGame } from "../lib/types";

  let users = $state<AdminUser[] | null>(null);
  let error = $state<string | null>(null);
  let query = $state("");
  let filter = $state<"all" | "active" | "admins" | "never">("all");
  let sort = $state<"joined" | "seen" | "spend" | "games" | "name">("joined");
  let opened = $state<number | null>(null);
  let games = $state<Record<number, AdminUserGame[] | "loading" | "failed">>({});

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

  async function toggle(user: AdminUser) {
    opened = opened === user.id ? null : user.id;
    if (opened === null || games[user.id]) return;
    games[user.id] = "loading";
    try {
      games[user.id] = (await get<{ games: AdminUserGame[] }>(`/admin/users/${user.id}`)).games;
    } catch {
      games[user.id] = "failed";
    }
  }

  function money(usd: number) {
    if (usd === 0) return "$0";
    return usd < 1 ? `${(usd * 100).toFixed(1)}¢` : `$${usd.toFixed(2)}`;
  }
  const status = { lobby: "Gathering", active: "Playing", over: "Finished" } as const;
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
        {#each [["all", "All"], ["active", "Seen this week"], ["never", "No games"], ["admins", "Admins"]] as const as [id, text] (id)}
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
            <tr class="player" class:open={opened === user.id} onclick={() => toggle(user)}>
              <td><div class="who">
                <button type="button" class="name" aria-expanded={opened === user.id} onclick={(event) => (event.stopPropagation(), toggle(user))}>
                  {label(user)}{#if user.admin}<span class="tag">admin</span>{/if}
                </button>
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
            {#if opened === user.id}
              <tr class="detail">
                <td colspan="7">
                  <p class="facts faint">
                    #{user.id} · {user.email} · {user.games_owned} started, {user.games_joined} joined · {user.chat_messages} chat messages ·
                    {user.devices} {user.devices === 1 ? "device" : "devices"} for notifications
                  </p>
                  {#if games[user.id] === "loading"}
                    <p class="muted">Loading their games…</p>
                  {:else if games[user.id] === "failed"}
                    <p class="error">Couldn't load their games.</p>
                  {:else if Array.isArray(games[user.id])}
                    {@const theirs = games[user.id] as AdminUserGame[]}
                    {#if theirs.length === 0}
                      <p class="muted">No games yet.</p>
                    {:else}
                      <ul class="games">
                        {#each theirs as game (game.slug)}
                          <li>
                            <span class="premise" title={game.premise}>{game.premise}</span>
                            <span class="faint">{status[game.status]} · round {game.round} · {game.role === "owner" ? "started it" : "joined"} · {game.players} players · {money(game.cost_usd)} · {relativeTime(game.updated_at)}</span>
                          </li>
                        {/each}
                      </ul>
                    {/if}
                  {/if}
                </td>
              </tr>
            {/if}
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
  .player:hover, .player.open { background: var(--surface-2); }
  .who { display: grid; gap: 0.05rem; max-width: 18rem; }
  .name { min-height: 0; padding: 0; border: 0; background: none; color: var(--text); font: inherit; font-weight: 600; text-align: left; overflow: hidden; text-overflow: ellipsis; cursor: pointer; }
  .email { font-size: 0.78rem; overflow: hidden; text-overflow: ellipsis; }
  .tag { margin-left: 0.4rem; font-size: 0.68rem; font-weight: 500; padding: 0.05em 0.5em; border-radius: 99px; background: var(--accent); color: var(--accent-ink); }
  .detail td { background: var(--surface-2); white-space: normal; padding: 0.6rem 0.8rem 0.8rem; }
  .facts { margin: 0 0 0.5rem; font-size: 0.8rem; }
  .games { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.4rem; }
  .games li { display: grid; gap: 0.05rem; }
  .premise { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 52rem; }
  .games .faint { font-size: 0.78rem; }
  .none { padding: 1rem; }
</style>
