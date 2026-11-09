<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { LiveGame } from "../lib/game.svelte";
  import { link, router } from "../lib/router.svelte";
  import Lobby from "../components/Lobby.svelte";
  import MapGrid from "../components/MapGrid.svelte";
  import MapView from "../components/MapView.svelte";
  import { tileset, type Tileset } from "../lib/tileset";
  import MapKey from "../components/MapKey.svelte";
  import PartyCards from "../components/PartyCards.svelte";
  import Story from "../components/Story.svelte";
  import ActionBox from "../components/ActionBox.svelte";
  import Invite from "../components/Invite.svelte";

  let { slug, invite }: { slug: string; invite: string | null } = $props();
  // App keys this component by slug, so a new game is a new component.
  const live = new LiveGame(untrack(() => slug));
  let joinError = $state<string | null>(null);
  let tiles = $state<Tileset | null>(null);
  let tilesFailed = $state(false);
  let joining = $state(false);

  onMount(async () => {
    tileset().then((loaded) => (tiles = loaded), () => (tilesFailed = true));
    await live.load();
    if (invite && live.view && !live.view.member) await join();
    else if (invite) router.navigate(`/g/${slug}`, { replace: true });
  });
  onDestroy(() => live.close());

  async function join() {
    if (!invite) return;
    joining = true;
    try {
      await live.join(invite);
      router.navigate(`/g/${slug}`, { replace: true });
    } catch (e) {
      joinError = (e as Error).message;
    } finally {
      joining = false;
    }
  }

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
  <div class="page narrow card stack">
    <h2>{live.view.premise}</h2>
    <p class="muted">Party: {live.view.party.join(", ")}</p>
    {#if joining}
      <p class="muted">Joining…</p>
    {:else if joinError}
      <p class="error">{joinError}</p>
    {:else if live.view.status === "over"}
      <p class="muted">This game is over.</p>
    {:else}
      <p>You need an invite to join this party. Ask one of them to send you an invite link.</p>
    {/if}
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
            <MapView state={game.state} me={game.me.entity_id} {tiles} />
          {:else if tilesFailed}
            <MapGrid state={game.state} me={game.me.entity_id} />
          {:else}
            <div class="map-loading" style:aspect-ratio="{game.state.width} / {game.state.height}"></div>
          {/if}
          <MapKey state={game.state} {tiles} />
        </div>
        <PartyCards state={game.state} members={game.members} online={live.online} {tiles} />
      </section>
      <section class="play">
        <Story rounds={game.rounds} members={game.members} thinking={live.thinking} over={game.status === "over"} />
        {#if game.status === "active"}
          <ActionBox {live} {game} />
        {:else}
          <div class="card over"><strong>The end.</strong> <a href="/new" onclick={link}>Start another adventure</a></div>
        {/if}
      </section>
    </div>
  </div>
{/if}

<style>
  .game { max-width: 1280px; }
  .title { display: flex; justify-content: space-between; gap: 1rem; align-items: flex-start; margin-bottom: 1rem; flex-wrap: wrap; }
  .title h1 { font-size: 1.5rem; margin-bottom: 0.25rem; }
  .quest { color: var(--accent); margin: 0; }
  .tools { flex-shrink: 0; }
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
  @media (min-width: 960px) {
    .layout { display: grid; grid-template-columns: minmax(0, 1.05fr) minmax(0, 1fr); align-items: start; }
    .world { display: flex; flex-direction: column; gap: 1rem; min-width: 0; position: sticky; top: 1rem; }
  }
</style>
