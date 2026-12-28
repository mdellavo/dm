<script lang="ts">
  // One player, whole, for admins: their account, activity and spend, where they're
  // signed in, the devices that get their notifications, and every game they're in.
  // From here an admin can turn the account off, which signs them out everywhere and
  // stops them signing in, or back on.
  import { onMount } from "svelte";
  import { get, post } from "../lib/api";
  import { relativeTime } from "../lib/format";
  import { link } from "../lib/router.svelte";
  import { session } from "../lib/session.svelte";
  import type { AdminUserDetail } from "../lib/types";
  import ConfirmButton from "../components/ConfirmButton.svelte";

  let { id }: { id: number } = $props();
  let detail = $state<AdminUserDetail | null>(null);
  let error = $state<string | null>(null);

  async function load() {
    try {
      detail = await get<AdminUserDetail>(`/admin/users/${id}`);
      error = null;
    } catch (e) {
      error = (e as Error).message;
    }
  }
  onMount(load);

  async function unban(slug: string) {
    await post(`/admin/games/${slug}/bans/${id}/remove`);
    await load();
  }

  let signedOut = $state<number | null>(null);

  async function signOut() {
    signedOut = (await post<{ sessions_ended: number }>(`/admin/users/${id}/sign-out`)).sessions_ended;
    await load();
  }

  // Their own daily budget for the DM, over everyone's.
  let budget = $state("");
  let budgetSaid = $state<string | null>(null);
  $effect(() => {
    budget = detail?.user.daily_cost_usd == null ? "" : String(detail.user.daily_cost_usd);
  });
  async function saveBudget(event: SubmitEvent) {
    event.preventDefault();
    budgetSaid = null;
    try {
      const amount = budget.trim() === "" ? null : Number(budget);
      const answer = await post<{ daily_cost_usd: number | null }>(`/admin/users/${id}/budget`, { daily_cost_usd: amount });
      budgetSaid = answer.daily_cost_usd === null ? "Back to everyone's." : `$${answer.daily_cost_usd} a day.`;
      await load();
    } catch (e) {
      budgetSaid = (e as Error).message;
    }
  }

  async function setDisabled(disabled: boolean) {
    await post(`/admin/users/${id}/disabled`, { disabled });
    await load();
  }

  function money(usd: number) {
    if (usd === 0) return "$0";
    return usd < 1 ? `${(usd * 100).toFixed(1)}¢` : `$${usd.toFixed(2)}`;
  }
  const when = (ms: number | null) => (ms ? new Date(ms).toLocaleString() : "–");
  const status = { lobby: "Gathering", active: "Playing", over: "Finished" } as const;
</script>

<div class="page stack admin-detail">
  <p class="crumbs"><a href="/admin" onclick={link}>Admin</a> › Player</p>
  {#if error}
    <p class="error">{error}</p>
  {:else if !detail}
    <p class="muted">Loading…</p>
  {:else}
    {const user = $derived(detail.user)}
    <header class="head card">
      <span class="avatar" aria-hidden="true">{(user.name ?? user.email)[0]?.toUpperCase()}</span>
      <div class="title">
        <h1>
          {user.name ?? user.email}
          {#if user.admin}<span class="tag">admin</span>{/if}
          {#if user.disabled_at}<span class="tag off">disabled</span>{/if}
        </h1>
        <p class="faint">{user.email} · #{user.id}</p>
      </div>
      <div class="actions">
        {#if !user.disabled_at && detail.sessions.length}
          <ConfirmButton label="Sign out everywhere" question="End all their sessions? They can sign in again." yes="Sign out" danger={false} onconfirm={signOut} />
        {/if}
        {#if user.disabled_at}
          <ConfirmButton label="Turn back on" question="Let them sign in again?" yes="Turn on" danger={false} onconfirm={() => setDisabled(false)} />
        {:else if user.id !== session.user?.id}
          <ConfirmButton label="Disable account" question="Sign them out everywhere and stop them signing in?" yes="Disable" onconfirm={() => setDisabled(true)} />
        {/if}
      </div>
    </header>
    {#if signedOut !== null}
      <p class="faint">Signed out of {signedOut} {signedOut === 1 ? "session" : "sessions"}.</p>
    {/if}
    <form class="budget card" onsubmit={saveBudget}>
      <label for="daily">What their games may spend a day ($)</label>
      <input id="daily" bind:value={budget} inputmode="decimal" placeholder={user.server_daily_cost_usd ? `everyone's: ${user.server_daily_cost_usd}` : "no limit"} />
      <button>Set</button>
      {#if budgetSaid}<span class="faint">{budgetSaid}</span>{/if}
    </form>
    {#if user.disabled_at}
      <p class="notice">Turned off {relativeTime(user.disabled_at)} ({when(user.disabled_at)}). They can't sign in, and were signed out everywhere.</p>
    {/if}

    <section class="tiles">
      <div class="tile card"><span class="value">{money(user.cost_usd)}</span><span class="faint">their games have cost</span></div>
      <div class="tile card"><span class="value">{money(user.cost_day_usd)}</span><span class="faint">in the last day</span></div>
      <div class="tile card"><span class="value">{user.games_owned + user.games_joined}</span><span class="faint">games, {user.games_active} under way</span></div>
      <div class="tile card"><span class="value">{user.actions}</span><span class="faint">actions</span></div>
      <div class="tile card"><span class="value">{user.chat_messages}</span><span class="faint">chat messages</span></div>
    </section>

    <section class="card stack">
      <h2>Account</h2>
      <dl class="facts">
        <dt>Joined</dt><dd>{when(user.created_at)} ({relativeTime(user.created_at)})</dd>
        <dt>Last seen</dt><dd>{user.last_seen ? `${when(user.last_seen)} (${relativeTime(user.last_seen)})` : "Never signed in"}</dd>
        <dt>Games</dt><dd>{user.games_owned} started, {user.games_joined} joined</dd>
        <dt>Admin</dt><dd>{user.admin ? "Yes, by the admins file" : "No"}</dd>
      </dl>
    </section>

    <section class="card stack">
      <h2>Games</h2>
      {#if detail.games.length === 0}
        <p class="muted">No games yet.</p>
      {:else}
        <div class="scroll">
          <table>
            <thead><tr><th>Game</th><th>Status</th><th>Their part</th><th class="num">Round</th><th class="num">Players</th><th class="num">Cost</th><th>Last played</th><th></th></tr></thead>
            <tbody>
              {#each detail.games as game (game.slug)}
                <tr>
                  <td class="premise"><a href="/admin/games/{game.slug}" onclick={link} title={game.premise}>{game.premise}</a></td>
                  <td>{status[game.status]}</td>
                  <td>{game.role === "owner" ? "Started it" : "Joined"}</td>
                  <td class="num">{game.round}</td>
                  <td class="num">{game.players}</td>
                  <td class="num">{money(game.cost_usd)}</td>
                  <td>{relativeTime(game.updated_at)}</td>
                  <td><a href="/admin/games/{game.slug}/watch" onclick={link}>Watch</a></td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>

    <section class="card stack">
      <h2>Banned from</h2>
      {#if detail.banned.length === 0}
        <p class="muted">No games.</p>
      {:else}
        <p class="faint small">Removed from these games, and kept out of them: no invite or request lets them back in.</p>
        <ul class="plain bans">
          {#each detail.banned as ban (ban.slug)}
            <li>
              <span class="ban">
                <a href="/admin/games/{ban.slug}" onclick={link} title={ban.premise}>{ban.premise}</a>
                <span class="faint small">{status[ban.status]} · banned {relativeTime(ban.banned_at)}{ban.banned_by ? ` by ${ban.banned_by}` : ""}</span>
              </span>
              <ConfirmButton label="Let back in" question="Let them join this game again?" yes="Let back in" danger={false} onconfirm={() => unban(ban.slug)} />
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <div class="pair">
      <section class="card stack">
        <h2>Signed in</h2>
        {#if detail.sessions.length === 0}
          <p class="muted">Nowhere right now.</p>
        {:else}
          <ul class="plain">
            {#each detail.sessions as found, index (index)}
              <li>Since {when(found.created_at)} · last used {relativeTime(found.last_seen)} · ends {new Date(found.expires_at).toLocaleDateString()}</li>
            {/each}
          </ul>
        {/if}
      </section>
      <section class="card stack">
        <h2>Notification devices</h2>
        {#if detail.devices.length === 0}
          <p class="muted">None.</p>
        {:else}
          <ul class="plain">
            {#each detail.devices as device, index (index)}
              <li>{device.service} · since {relativeTime(device.created_at)}</li>
            {/each}
          </ul>
        {/if}
      </section>
    </div>
  {/if}
</div>

<style>
  .admin-detail { max-width: 1100px; }
  .crumbs { margin: 0; font-size: 0.85rem; color: var(--muted); }
  .head { display: flex; gap: 1rem; flex-wrap: wrap; align-items: center; }
  .avatar { display: grid; place-items: center; width: 3rem; height: 3rem; border-radius: 50%; background: color-mix(in srgb, var(--accent) 22%, var(--surface-2)); color: var(--accent); font: 700 1.3rem/1 var(--sans); flex: none; }
  .title { min-width: 0; flex: 1 1 16rem; }
  .title h1 { margin: 0; font-size: 1.5rem; display: flex; align-items: center; gap: 0.5rem; flex-wrap: wrap; }
  .title p { margin: 0.15rem 0 0; font-size: 0.85rem; }
  .actions { display: flex; gap: 0.6rem; align-items: center; flex-wrap: wrap; }
  .notice { margin: 0; padding: 0.7rem 0.9rem; border-left: 3px solid var(--danger); background: var(--surface-2); border-radius: 6px; font-size: 0.9rem; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(130px, 1fr)); gap: 0.75rem; }
  .tile { display: grid; gap: 0.15rem; padding: 0.8rem 1rem; }
  .value { font-size: 1.35rem; font-weight: 600; font-variant-numeric: tabular-nums; }
  .tile .faint { font-size: 0.8rem; }
  h2 { margin: 0; font-size: 1.1rem; }
  .facts { display: grid; grid-template-columns: max-content 1fr; gap: 0.3rem 1rem; margin: 0; font-size: 0.88rem; }
  .facts dt { color: var(--muted); }
  .facts dd { margin: 0; }
  .scroll { overflow: auto; max-height: 28rem; border: 1px solid var(--line); border-radius: 8px; }
  table { width: 100%; border-collapse: collapse; font-size: 0.86rem; }
  thead th { position: sticky; top: 0; background: var(--surface); text-align: left; color: var(--muted); font-weight: 600; font-size: 0.78rem; padding: 0.45rem 0.6rem; border-bottom: 1px solid var(--line); white-space: nowrap; }
  td { padding: 0.45rem 0.6rem; border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent); white-space: nowrap; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .premise { max-width: 26rem; overflow: hidden; text-overflow: ellipsis; }
  .tag { font-size: 0.7rem; font-weight: 500; padding: 0.05em 0.55em; border-radius: 99px; background: var(--accent); color: var(--accent-ink); }
  .tag.off { background: var(--danger); color: #fff; }
  .pair { display: grid; gap: 1rem; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)); }
  .plain { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.35rem; font-size: 0.86rem; }
  .small { font-size: 0.78rem; margin: 0; }
  .bans li { display: flex; justify-content: space-between; align-items: center; gap: 0.75rem; flex-wrap: wrap; padding: 0.35rem 0; border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent); }
  .ban { display: grid; gap: 0.05rem; min-width: 0; flex: 1 1 18rem; }
  .ban a { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (max-width: 600px) { .facts { grid-template-columns: 1fr; } .facts dt { margin-top: 0.3rem; } }
  .budget { display: flex; gap: 0.6rem; align-items: center; flex-wrap: wrap; font-size: 0.88rem; }
  .budget label { color: var(--muted); }
  .budget input { width: 8rem; }
  @media (pointer: coarse) { .budget input { font-size: 16px; } }
</style>
