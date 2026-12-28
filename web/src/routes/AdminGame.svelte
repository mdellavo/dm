<script lang="ts">
  // One game, whole, for admins: its story and settings, the party with each one's
  // account and character, every round and what it cost, what's waiting, and the
  // world as the DM sees it, its private notes included. From here an admin can
  // watch it, end it, or take a player out of it.
  import { onMount } from "svelte";
  import { get, post } from "../lib/api";
  import { relativeTime } from "../lib/format";
  import { link } from "../lib/router.svelte";
  import type { AdminGameDetail } from "../lib/types";
  import ConfirmButton from "../components/ConfirmButton.svelte";
  import AdminRoundLog from "../components/AdminRoundLog.svelte";
  import AdminGameControls from "../components/AdminGameControls.svelte";
  import AdminRoundStats from "../components/AdminRoundStats.svelte";

  let { slug }: { slug: string } = $props();
  let detail = $state<AdminGameDetail | null>(null);
  let error = $state<string | null>(null);
  let openRound = $state<number | null>(null);
  /// What the game log holds for each round, rounds tried but not played included.
  let logged = $state<{ round: number; entries: number; api_calls: number; bytes: number; at: number }[]>([]);
  /// A round tried but not played, whose log is open.
  let openAttempt = $state<number | null>(null);
  const unplayed = $derived(logged.filter((entry) => entry.api_calls > 0 && !detail?.rounds.some((round) => round.round === entry.round)));
  const calls = (round: number) => logged.find((entry) => entry.round === round)?.api_calls ?? 0;

  async function load() {
    try {
      detail = await get<AdminGameDetail>(`/admin/games/${slug}`);
      error = null;
    } catch (e) {
      error = (e as Error).message;
    }
  }
  onMount(() => {
    load();
    get<{ rounds: typeof logged }>(`/admin/games/${slug}/log`).then(
      (found) => (logged = found.rounds),
      () => (logged = []),
    );
  });

  async function end() {
    await post(`/admin/games/${slug}/end`);
    await load();
  }

  async function remove(userId: number) {
    await post(`/admin/games/${slug}/members/${userId}/remove`);
    await load();
  }

  async function unban(userId: number) {
    await post(`/admin/games/${slug}/bans/${userId}/remove`);
    await load();
  }

  function money(usd: number) {
    if (usd === 0) return "$0";
    return usd < 1 ? `${(usd * 100).toFixed(1)}¢` : `$${usd.toFixed(2)}`;
  }
  const when = (ms: number | null) => (ms ? new Date(ms).toLocaleString() : "–");
  const status = { lobby: "Gathering", active: "Playing", over: "Finished" } as const;
  const others = $derived(detail ? detail.world.entities.filter((entity) => !detail!.party.some((member) => member.character?.id === entity.id)) : []);
</script>

<div class="page stack admin-detail">
  <p class="crumbs"><a href="/admin" onclick={link}>Admin</a> › Game</p>
  {#if error}
    <p class="error">{error}</p>
  {:else if !detail}
    <p class="muted">Loading…</p>
  {:else}
    {const game = $derived(detail.game)}
    <header class="head card">
      <div class="title">
        <p class="eyebrow">{status[game.status]} · round {game.round} · {game.tone}</p>
        <h1>{game.prompt?.title ?? game.premise}</h1>
        <p class="slug faint">{game.slug}</p>
      </div>
      <div class="actions">
        <a class="button" href="/admin/games/{game.slug}/watch" onclick={link}>👁 Watch</a>
        {#if game.status !== "over"}
          <ConfirmButton label="End game" question="End it for everyone?" yes="End it" onconfirm={end} />
        {/if}
      </div>
    </header>

    <AdminGameControls {detail} onchange={load} />

    <section class="tiles">
      <div class="tile card"><span class="value">{money(detail.cost_usd)}</span><span class="faint">spent, {detail.tries} tries</span></div>
      <div class="tile card"><span class="value">{detail.rounds.length}</span><span class="faint">rounds played</span></div>
      <div class="tile card"><span class="value">{detail.party.length}</span><span class="faint">players</span></div>
      <div class="tile card"><span class="value">{detail.counts.chat_messages}</span><span class="faint">chat messages</span></div>
      <div class="tile card"><span class="value">{game.watching}</span><span class="faint">spectators now</span></div>
    </section>

    <section class="card stack">
      <h2>Story</h2>
      <p class="premise">{game.premise}</p>
      <dl class="facts">
        <dt>Library story</dt><dd>{game.prompt ? `${game.prompt.title} (${[game.prompt.length, game.prompt.difficulty, game.prompt.content].filter(Boolean).join(", ")})` : "Custom premise"}</dd>
        <dt>Map style</dt><dd>{game.tileset}</dd>
        <dt>Started</dt><dd>{when(detail.counts.created_at)}</dd>
        <dt>Last played</dt><dd>{when(game.updated_at)} ({relativeTime(game.updated_at)})</dd>
        <dt>Right now</dt><dd>{game.playing ? "A round is being played" : game.paused ? `Paused: ${game.paused}` : game.plays_at ? `Next round plays ${relativeTime(game.plays_at)}` : "Waiting for players"}</dd>
        <dt>Spectator link</dt><dd>{game.watch_link ? "On" : "Off"}</dd>
        <dt>Invites, join requests</dt><dd>{detail.counts.invites}, {detail.counts.join_requests}</dd>
        <dt>Log entries</dt><dd>{detail.counts.log_entries}</dd>
        <dt>Quest</dt><dd>{detail.world.quest || "–"}</dd>
        <dt>Weather</dt><dd>{detail.world.weather ?? "clear"}</dd>
        <dt>Map</dt><dd>{detail.world.width} × {detail.world.height}, {detail.world.props} props, {detail.world.entities.length} things</dd>
      </dl>
    </section>

    <section class="card stack">
      <h2>Party</h2>
      <div class="scroll">
        <table>
          <thead><tr><th>Player</th><th>Character</th><th class="num">HP</th><th>Class</th><th>Joined</th><th>Notifications</th><th></th></tr></thead>
          <tbody>
            {#each detail.party as member (member.user_id)}
              <tr>
                <td>
                  <a href="/admin/users/{member.user_id}" onclick={link}><strong>{member.name}</strong></a>
                  {#if member.online}<span class="tag on">here</span>{/if}
                  {#if member.role === "owner"}<span class="tag">owner</span>{/if}
                  {#if member.admin}<span class="tag">admin</span>{/if}
                  {#if member.disabled}<span class="tag off">disabled</span>{/if}
                  <div class="faint small">{member.email ?? ""}</div>
                </td>
                <td>{member.character?.name ?? "–"}{#if member.character?.look}<span class="faint"> · {member.character.look}</span>{/if}</td>
                <td class="num">{member.character?.hp ?? "–"}{#if member.character?.max_hp}/{member.character.max_hp}{/if}</td>
                <td>{member.character?.sheet?.class ?? "–"}{#if member.character?.sheet?.level} · L{member.character.sheet.level}{/if}</td>
                <td title={when(member.joined_at)}>{relativeTime(member.joined_at)}</td>
                <td>{member.notify ? "On" : "Off"}</td>
                <td class="end">
                  {#if member.role !== "owner"}
                    <ConfirmButton label="Remove" question="Take {member.name} out and ban them from this game?" yes="Remove and ban" onconfirm={() => remove(member.user_id)} />
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>

    {#if detail.banned.length}
      <section class="card stack">
        <h2>Banned</h2>
        <p class="faint small">Removed from this game, and kept out of it: no invite or request lets them back in.</p>
        <ul class="plain banned">
          {#each detail.banned as banned (banned.user_id)}
            <li>
              <span>
                <a href="/admin/users/{banned.user_id}" onclick={link}><strong>{banned.name ?? banned.email}</strong></a>
                <span class="faint small">{banned.email} · banned {relativeTime(banned.banned_at)}{banned.banned_by ? ` by ${banned.banned_by}` : ""}</span>
              </span>
              <ConfirmButton label="Let back in" question="Let them join again?" yes="Let back in" danger={false} onconfirm={() => unban(banned.user_id)} />
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    {#if detail.pending.length}
      <section class="card stack">
        <h2>Waiting for the next round</h2>
        <ul class="plain">
          {#each detail.pending as action, index (index)}
            <li><strong>{action.name ?? "Someone"}</strong> {action.text}</li>
          {/each}
        </ul>
      </section>
    {/if}

    <section class="card stack">
      <h2>The DM's notes</h2>
      {#if detail.world.notes}
        <p class="notes">{detail.world.notes}</p>
      {:else}
        <p class="muted">None yet.</p>
      {/if}
      <p class="faint small">Only the DM and admins see these.</p>
    </section>

    <section class="card stack">
      <div class="rounds-head">
        <h2>Rounds</h2>
        <a class="small" href="/api/admin/games/{slug}/log.ndjson" download>Download the whole log</a>
      </div>
      <p class="faint small">Open a round for its narration, and the DM's log: its prompt, every request to Claude and response, whole, and each tool call.</p>
      {#if detail.rounds.length === 0}
        <p class="muted">None played yet.</p>
      {:else}
        <div class="scroll">
          <table>
            <thead><tr><th class="num">#</th><th>Summary</th><th class="num">Actions</th><th class="num">Rolls</th><th class="num">Tries</th><th class="num">Calls</th><th class="num">Cost</th><th>Played</th></tr></thead>
            <tbody>
              {#each [...detail.rounds].reverse() as round (round.round)}
                <tr class={['round', { open: openRound === round.round }]} onclick={() => (openRound = openRound === round.round ? null : round.round)}>
                  <td class="num">{round.round}</td>
                  <td class="summary"><button type="button" class="link" aria-expanded={openRound === round.round}>{round.summary || "–"}</button></td>
                  <td class="num">{round.actions}</td>
                  <td class="num">{round.rolls}</td>
                  <td class="num">{round.tries}</td>
                  <td class="num">{calls(round.round)}</td>
                  <td class="num">{money(round.cost_usd)}</td>
                  <td>{round.played_at ? relativeTime(round.played_at) : "–"}</td>
                </tr>
                {#if openRound === round.round}
                  <tr class="narration"><td colspan="8">{round.narration}</td></tr>
                  <tr class="logrow"><td colspan="8"><AdminRoundLog {slug} round={round.round} /></td></tr>
                {/if}
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>

    <section class="card stack">
      <h2>Rounds in numbers</h2>
      <p class="faint small">Every attempt: its model, cost, tokens and how much came from the cache, requests, time, refused tool calls, and what the checks found.</p>
      <AdminRoundStats stats={[...detail.stats].reverse()} />
    </section>

    {#if unplayed.length}
      <section class="card stack">
        <h2>Tried but not played</h2>
        <p class="faint small">Rounds the DM was asked to play that failed or were paused, with their logs.</p>
        <ul class="plain">
          {#each unplayed as attempt (attempt.round)}
            <li>
              <button type="button" class="link" aria-expanded={openAttempt === attempt.round} onclick={() => (openAttempt = openAttempt === attempt.round ? null : attempt.round)}>
                Round {attempt.round}: {attempt.api_calls} {attempt.api_calls === 1 ? "call" : "calls"} to Claude, {relativeTime(attempt.at)}
              </button>
              {#if openAttempt === attempt.round}<div class="attempt"><AdminRoundLog {slug} round={attempt.round} /></div>{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    <section class="card stack">
      <h2>Everything on the map</h2>
      <p class="faint small">As the DM sees it, out of the party's sight too.</p>
      <div class="scroll tall">
        <table>
          <thead><tr><th>Name</th><th>Kind</th><th>Look</th><th class="num">HP</th><th>Where</th><th>Carrying</th></tr></thead>
          <tbody>
            {#each others as entity (entity.id)}
              <tr>
                <td title={entity.description ?? ""}>{entity.name}</td>
                <td>{entity.kind}</td>
                <td>{entity.look ?? "–"}</td>
                <td class="num">{entity.hp ?? "–"}{#if entity.max_hp}/{entity.max_hp}{/if}</td>
                <td>{entity.x}, {entity.y}</td>
                <td class="items">{(entity.items ?? []).join(", ") || "–"}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  {/if}
</div>

<style>
  .admin-detail { max-width: 1100px; }
  .crumbs { margin: 0; font-size: 0.85rem; color: var(--muted); }
  .head { display: flex; justify-content: space-between; gap: 1rem; flex-wrap: wrap; align-items: flex-start; }
  .title { min-width: 0; flex: 1 1 20rem; }
  .title h1 { margin: 0.15rem 0 0.2rem; font-size: 1.5rem; text-wrap: balance; }
  .eyebrow { margin: 0; font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.08em; color: var(--accent); }
  .slug { margin: 0; font-family: var(--mono); font-size: 0.8rem; }
  .actions { display: flex; gap: 0.6rem; align-items: center; flex-wrap: wrap; }
  .button { display: inline-block; padding: 0.3rem 0.8rem; border: 1px solid var(--line); border-radius: 8px; color: var(--text); text-decoration: none; font-size: 0.85rem; background: var(--surface-2); }
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(130px, 1fr)); gap: 0.75rem; }
  .tile { display: grid; gap: 0.15rem; padding: 0.8rem 1rem; }
  .value { font-size: 1.35rem; font-weight: 600; font-variant-numeric: tabular-nums; }
  .tile .faint { font-size: 0.8rem; }
  h2 { margin: 0; font-size: 1.1rem; }
  .premise { margin: 0; font-family: var(--serif); line-height: 1.5; }
  .facts { display: grid; grid-template-columns: max-content 1fr; gap: 0.3rem 1rem; margin: 0; font-size: 0.88rem; }
  .facts dt { color: var(--muted); }
  .facts dd { margin: 0; min-width: 0; overflow-wrap: anywhere; }
  .scroll { overflow: auto; border: 1px solid var(--line); border-radius: 8px; }
  .scroll.tall { max-height: 28rem; }
  table { width: 100%; border-collapse: collapse; font-size: 0.86rem; }
  thead th { position: sticky; top: 0; background: var(--surface); text-align: left; color: var(--muted); font-weight: 600; font-size: 0.78rem; padding: 0.45rem 0.6rem; border-bottom: 1px solid var(--line); white-space: nowrap; }
  td { padding: 0.45rem 0.6rem; border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent); vertical-align: top; }
  .num { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .end { text-align: right; white-space: nowrap; }
  .small { font-size: 0.78rem; margin: 0; }
  .tag { margin-left: 0.35rem; font-size: 0.68rem; padding: 0.05em 0.5em; border-radius: 99px; background: var(--surface-2); color: var(--muted); }
  .tag.on { color: var(--good); }
  .tag.off { color: var(--danger); }
  .round { cursor: pointer; }
  .round:hover, .round.open { background: var(--surface-2); }
  .summary { min-width: 16rem; }
  .link { min-height: 0; padding: 0; border: 0; background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; }
  .narration td { background: var(--surface-2); font-family: var(--serif); line-height: 1.5; white-space: pre-wrap; }
  .logrow td { background: var(--surface-2); padding: 0.4rem 0.8rem 0.9rem; }
  .rounds-head { display: flex; justify-content: space-between; align-items: baseline; gap: 1rem; flex-wrap: wrap; }
  .attempt { margin: 0.5rem 0 0.8rem; }
  .items { max-width: 18rem; }
  .notes { margin: 0; white-space: pre-wrap; font-size: 0.9rem; line-height: 1.5; background: var(--surface-2); padding: 0.7rem 0.9rem; border-radius: 8px; }
  .plain { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.3rem; font-size: 0.9rem; }
  .banned li { display: flex; justify-content: space-between; align-items: center; gap: 0.75rem; flex-wrap: wrap; padding: 0.35rem 0; border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent); }
  .banned li > span { display: grid; gap: 0.05rem; }
  @media (max-width: 600px) { .facts { grid-template-columns: 1fr; } .facts dt { margin-top: 0.3rem; } }
</style>
