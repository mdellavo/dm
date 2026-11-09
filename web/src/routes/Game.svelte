<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { LiveGame } from "../lib/game.svelte";
  import { link, router } from "../lib/router.svelte";
  import Lobby from "../components/Lobby.svelte";
  import MapGrid from "../components/MapGrid.svelte";
  import MapView from "../components/MapView.svelte";
  import { DEFAULT_TILESET, tileset, tilesets, type Tileset, type TilesetInfo } from "../lib/tileset";
  import MapKey from "../components/MapKey.svelte";
  import PartyCards from "../components/PartyCards.svelte";
  import Story from "../components/Story.svelte";
  import ActionBox from "../components/ActionBox.svelte";
  import Invite from "../components/Invite.svelte";
  import Requests from "../components/Requests.svelte";
  import Chat from "../components/Chat.svelte";
  import Presence from "../components/Presence.svelte";

  let { slug, invite }: { slug: string; invite: string | null } = $props();
  // App keys this component by slug, so a new game is a new component.
  const live = new LiveGame(untrack(() => slug));
  let joinError = $state<string | null>(null);
  let tiles = $state<Tileset | null>(null);
  let tilesFailed = $state(false);
  let joining = $state(false);

  // Each player can draw the map their own way; the game's choice is the default.
  const choiceKey = `dm.tileset.${untrack(() => slug)}`;
  let chosen = $state<string | null>(readChoice());
  let tilesetOptions = $state<TilesetInfo[]>([]);
  function readChoice(): string | null {
    try {
      return localStorage.getItem(choiceKey);
    } catch {
      return null;
    }
  }
  function choose(id: string) {
    chosen = id;
    try {
      localStorage.setItem(choiceKey, id);
    } catch {}
  }
  const tilesetId = $derived(chosen ?? live.game?.tileset ?? null);
  $effect(() => {
    const id = tilesetId;
    if (!id) return;
    tileset(id).then(
      (loaded) => {
        if (tilesetId === id) tiles = loaded;
      },
      () => (id === DEFAULT_TILESET ? (tilesFailed = true) : choose(DEFAULT_TILESET)),
    );
  });

  onMount(async () => {
    tilesets().then((index) => (tilesetOptions = index.tilesets), () => {});
    await live.load();
    if (invite && live.view && !live.view.member) await join();
    else if (invite) router.navigate(`/g/${slug}`, { replace: true });
  });
  onDestroy(() => live.close());

  async function join() {
    joining = true;
    joinError = null;
    try {
      await live.join(invite ?? undefined);
      if (invite) router.navigate(`/g/${slug}`, { replace: true });
    } catch (e) {
      joinError = (e as Error).message;
    } finally {
      joining = false;
    }
  }

  let asking = $state(false);
  async function ask() {
    asking = true;
    joinError = null;
    try {
      await live.requestToJoin();
    } catch (e) {
      joinError = (e as Error).message;
    } finally {
      asking = false;
    }
  }

  // While a request waits, look again now and then: someone outside the party
  // doesn't get the game's events.
  $effect(() => {
    const view = live.view;
    if (!view || view.member || view.request?.status !== "pending") return;
    const timer = setInterval(() => live.load(), 5000);
    return () => clearInterval(timer);
  });

  // The story and the party's chat share a column, as tabs. Each tab counts what
  // arrived while the other was open.
  let tab = $state<"story" | "chat">("story");
  let chatSeen = $state(Infinity);
  let roundsSeen = $state(Infinity);
  $effect(() => {
    const newest = live.chat[live.chat.length - 1]?.id ?? 0;
    if (tab === "chat" || chatSeen === Infinity) chatSeen = newest;
  });
  $effect(() => {
    const rounds = live.game?.rounds.length ?? 0;
    if (tab === "story" || roundsSeen === Infinity) roundsSeen = rounds;
  });
  const unreadChat = $derived(live.chat.filter((message) => message.id > chatSeen && message.user_id !== live.game?.me.user_id).length);
  const newRounds = $derived(Math.max(0, (live.game?.rounds.length ?? 0) - roundsSeen));

  async function confirmEnd() {
    if (window.confirm("End this game for everyone? It can't be restarted.")) await live.end();
  }

  const game = $derived(live.game);
</script>

{#if live.error}
  <div class="page narrow card">
    <h2>Couldn't open this game</h2>
    <p class="error">{live.error}</p>
    <p><a href="/" onclick={link}>Back to your games</a></p>
  </div>
{:else if !live.view}
  <div class="page narrow muted">Loading…</div>
{:else if !live.view.member}
  {@const lobby = live.view}
  <div class="page narrow card stack outsider">
    <p class="eyebrow">{lobby.status === "lobby" ? "Gathering a party" : lobby.status === "active" ? `An adventure in progress · round ${lobby.round}` : "A finished adventure"}</p>
    <h2>{lobby.premise}</h2>
    <p class="muted">Party: {lobby.party.join(", ")}</p>
    {#if joining}
      <p class="muted">Joining…</p>
    {:else if lobby.status === "over"}
      <p class="muted">This game is over.</p>
    {:else if lobby.invited_by}
      <p>{lobby.invited_by} invited you to play.</p>
      <button class="primary" onclick={() => join()}>Join the party</button>
    {:else if lobby.full}
      <p class="muted">The party is full.</p>
    {:else if lobby.request?.status === "pending"}
      <p><span class="waiting" aria-hidden="true"></span> You asked to join. Anyone in the party can let you in, and this page will open the game when they do.</p>
    {:else if lobby.request?.status === "denied"}
      <p class="muted">{lobby.request.decided_by ?? "The party"} turned down your request. You can ask again tomorrow.</p>
    {:else}
      <p>You need an invite to join this party. You can ask them to let you in.</p>
      <button class="primary" disabled={asking} onclick={ask}>Ask to join</button>
    {/if}
    {#if joinError}<p class="error">{joinError}</p>{/if}
  </div>
{:else if game && game.status === "lobby"}
  <Lobby {live} {game} />
{:else if game}
  <div class="page game">
    <header class="title">
      <div>
        <h1>{game.premise}</h1>
        {#if game.state.quest && game.status === "active"}<p class="quest">🎯 {game.state.quest}</p>{/if}
      </div>
      <div class="row tools">
        <Presence members={game.members} online={live.online} state={game.state} {tiles} me={game.me.user_id} />
        {#if live.connection !== "live"}<span class="faint conn">{live.connection === "polling" ? "Polling" : live.connection === "offline" ? "Offline" : "Connecting…"}</span>{/if}
        {#if game.status === "active"}<Invite {live} />{/if}
        {#if game.status === "active" && game.me.role === "owner"}
          <button class="quiet danger" onclick={() => confirmEnd()}>End game</button>
        {/if}
      </div>
    </header>
    <div class="layout">
      <section class="world">
        <div class="card map-card">
          {#if tiles}
            {#key tiles}
              <MapView state={game.state} me={game.me.entity_id} {tiles} />
            {/key}
          {:else if tilesFailed}
            <MapGrid state={game.state} me={game.me.entity_id} />
          {:else}
            <div class="map-loading" style:aspect-ratio="{game.state.width} / {game.state.height}"></div>
          {/if}
          <MapKey state={game.state} {tiles} />
          {#if tilesetOptions.length > 1}
            <label class="tileset-choice">
              <span>Tiles</span>
              <select value={tilesetId} onchange={(event) => choose(event.currentTarget.value)}>
                {#each tilesetOptions as option (option.id)}
                  <option value={option.id}>{option.name}{option.id === game.tileset ? " (the game's)" : ""}</option>
                {/each}
              </select>
            </label>
          {/if}
        </div>
        <PartyCards state={game.state} members={game.members} online={live.online} {tiles} />
      </section>
      <section class="play">
        <Requests {live} requests={game.requests} />
        <div class="tabs" role="tablist">
          <button role="tab" aria-selected={tab === "story"} class:active={tab === "story"} onclick={() => (tab = "story")}>
            Story
            {#if live.thinking !== null && tab !== "story"}<span class="badge thinking" title="The DM is playing a round">…</span>
            {:else if newRounds}<span class="badge">{newRounds}</span>{/if}
          </button>
          <button role="tab" aria-selected={tab === "chat"} class:active={tab === "chat"} onclick={() => (tab = "chat")}>
            Party chat {#if unreadChat}<span class="badge">{unreadChat}</span>{/if}
          </button>
        </div>
        {#if tab === "story"}
          <Story rounds={game.rounds} members={game.members} thinking={live.thinking} over={game.status === "over"} />
          {#if game.status === "active"}
            <ActionBox {live} {game} />
          {:else}
            <div class="card over"><strong>The end.</strong> <a href="/new" onclick={link}>Start another adventure</a></div>
          {/if}
        {:else}
          <Chat {live} me={game.me.user_id} members={game.members} />
        {/if}
      </section>
    </div>
  </div>
{/if}

<style>
  .game { max-width: 1280px; }
  .title { display: flex; justify-content: space-between; gap: 1rem; align-items: flex-start; margin-bottom: 1rem; flex-wrap: wrap; }
  .title > div:first-child { min-width: min(100%, 320px); flex: 1; }
  .title h1 { font-size: 1.5rem; margin-bottom: 0.25rem; }
  .quest { color: var(--accent); margin: 0; }
  .tools { flex-shrink: 0; position: relative; }
  .outsider { max-width: 560px; }
  .tabs { display: flex; gap: 0.25rem; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius); padding: 0.25rem; }
  .tabs button { flex: 1; border: none; background: none; color: var(--muted); padding: 0.45em 0.75em; display: inline-flex; justify-content: center; align-items: center; gap: 0.4rem; }
  .tabs button.active { background: var(--surface-2); color: var(--text); }
  .badge { background: var(--accent); color: var(--accent-ink); border-radius: 99px; font-size: 0.72rem; font-weight: 700; padding: 0 0.45em; line-height: 1.5; }
  .badge.thinking { background: var(--surface-2); color: var(--accent); }
  .eyebrow { text-transform: uppercase; letter-spacing: 0.08em; font-size: 0.75rem; color: var(--accent); margin: 0; }
  .waiting { display: inline-block; width: 8px; height: 8px; border-radius: 50%; background: var(--accent); margin-right: 0.3rem; animation: pulse 1.4s ease-in-out infinite; }
  @keyframes pulse { 50% { opacity: 0.3; } }
  @media (prefers-reduced-motion: reduce) { .waiting { animation: none; } }
  .conn { font-size: 0.85rem; }
  /* On a phone: the map, then the story and the action box, then the party. */
  .layout { display: flex; flex-direction: column; gap: 1rem; }
  .world { display: contents; }
  .map-card { order: 1; padding: 0.75rem; }
  .play { order: 2; }
  .world > :global(.party) { order: 3; }
  .play { display: flex; flex-direction: column; gap: 1rem; min-width: 0; }
  .over { text-align: center; }
  .map-loading { width: 100%; border-radius: 6px; background: #0e0e10; }
  .tileset-choice { display: flex; align-items: center; justify-content: flex-end; gap: 0.5rem; margin: 0.75rem 0 0; font-size: 0.8rem; }
  .tileset-choice select { background: var(--bg); color: var(--text); border: 1px solid var(--line); border-radius: 6px; padding: 0.2rem 0.4rem; font: inherit; }
  @media (min-width: 960px) {
    .layout { display: grid; grid-template-columns: minmax(0, 1.05fr) minmax(0, 1fr); align-items: start; }
    .world { display: flex; flex-direction: column; gap: 1rem; min-width: 0; position: sticky; top: 1rem; }
  }
</style>
