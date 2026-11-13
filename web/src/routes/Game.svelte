<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { LiveGame } from "../lib/game.svelte";
  import { link, router } from "../lib/router.svelte";
  import Lobby from "../components/Lobby.svelte";
  import MapGrid from "../components/MapGrid.svelte";
  import MapView from "../components/MapView.svelte";
  import { mapMode } from "../lib/map/mode.svelte";
  import { projection } from "../lib/map/projection";
  import { DEFAULT_TILESET, tileset, tilesets, type Tileset, type TilesetInfo } from "../lib/tileset";
  import MapKey from "../components/MapKey.svelte";
  import PartyCards from "../components/PartyCards.svelte";
  import Story from "../components/Story.svelte";
  import ActionBox from "../components/ActionBox.svelte";
  import GameMenu from "../components/GameMenu.svelte";
  import Requests from "../components/Requests.svelte";
  import Chat from "../components/Chat.svelte";
  import Presence from "../components/Presence.svelte";
  import Notify from "../components/Notify.svelte";
  import Spectating from "../components/Spectating.svelte";
  import Soundscape from "../components/Soundscape.svelte";
  import SoundButton from "../components/SoundButton.svelte";
  import { BUZZ, buzz, keepAwake, showUnread } from "../lib/device";

  // A game by its address, or, with `watch`, by its spectator link's token: then it's
  // shown read-only, without the party's chat, and needs no account.
  let { slug = null, invite = null, watch = null }: { slug?: string | null; invite?: string | null; watch?: string | null } = $props();
  // App keys this component by slug or token, so a new game is a new component.
  const live = new LiveGame(untrack(() => (watch ? { watch } : { slug: slug ?? "" })));
  const game = $derived(live.game ?? live.watched);
  let joinError = $state<string | null>(null);
  let tiles = $state<Tileset | null>(null);
  let tilesFailed = $state(false);
  // The map's shape as drawn: an isometric tileset draws it wider than it is tall.
  const drawn = $derived(game ? projection({ projection: tiles?.manifest.projection }, game.state.width, game.state.height) : { width: 1, height: 1 });
  let joining = $state(false);

  // Each player can draw the map their own way; the game's choice is the default.
  const choiceKey = `dm.tileset.${untrack(() => slug ?? "watching")}`;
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
  const tilesetId = $derived(chosen ?? game?.tileset ?? null);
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
    if (!slug) return;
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
    if (!view || view.member || "spectator" in view || view.request?.status !== "pending") return;
    const timer = setInterval(() => live.load(), 5000);
    return () => clearInterval(timer);
  });

  // What's on screen. On a wide screen the map and party are always there, and the
  // story and the party's chat share a column as tabs. On a phone a bar at the
  // bottom picks one of the four, and the action box stays docked above it.
  type View = "story" | "map" | "chat" | "party";
  let view = $state<View>("story");
  const phoneQuery = typeof matchMedia === "function" ? matchMedia("(max-width: 959px)") : null;
  let narrow = $state(phoneQuery?.matches ?? false);
  $effect(() => {
    if (!phoneQuery) return;
    const changed = () => (narrow = phoneQuery.matches);
    phoneQuery.addEventListener("change", changed);
    return () => phoneQuery.removeEventListener("change", changed);
  });
  const panel = $derived<View>(narrow ? view : view === "chat" ? "chat" : "story");

  // Each view counts what arrived while it wasn't showing.
  let chatSeen = $state(Infinity);
  let roundsSeen = $state(Infinity);
  $effect(() => {
    const newest = live.chat[live.chat.length - 1]?.id ?? 0;
    if (panel === "chat" || chatSeen === Infinity) chatSeen = newest;
  });
  $effect(() => {
    const rounds = game?.rounds.length ?? 0;
    if (panel === "story" || roundsSeen === Infinity) roundsSeen = rounds;
  });
  const unreadChat = $derived(live.chat.filter((message) => message.id > chatSeen && message.user_id !== live.game?.me.user_id).length);
  const newRounds = $derived(Math.max(0, (game?.rounds.length ?? 0) - roundsSeen));

  // While the page is out of sight, its title (and an installed app's icon) counts
  // new rounds and messages, so a glance at the tabs says it's your move.
  let away = $state<{ rounds: number; chat: number } | null>(null);
  $effect(() => {
    const changed = () => {
      away = document.hidden ? { rounds: game?.rounds.length ?? 0, chat: live.chat[live.chat.length - 1]?.id ?? 0 } : null;
    };
    document.addEventListener("visibilitychange", changed);
    return () => {
      document.removeEventListener("visibilitychange", changed);
      showUnread(0, TITLE);
    };
  });
  const TITLE = "Dungeon Master";
  $effect(() => {
    const missed = away
      ? Math.max(0, (game?.rounds.length ?? 0) - away.rounds) +
        live.chat.filter((message) => message.id > away!.chat && message.user_id !== live.game?.me.user_id).length
      : 0;
    showUnread(missed, TITLE);
  });

  // A buzz when a round comes back and it's the party's move again. A round with
  // dice buzzes as they land instead (see Dice).
  // A round shown as it was written had its dice land then, so it buzzes when done.
  let roundsKnown = -1;
  let rolledLive = -1;
  $effect(() => {
    if (live.draft?.rolls.length) rolledLive = live.draft.round;
  });
  $effect(() => {
    const rounds = game?.rounds ?? [];
    const latest = rounds[rounds.length - 1];
    if (roundsKnown >= 0 && rounds.length > roundsKnown && game?.status === "active" && (!latest?.rolls.length || latest.round === rolledLive)) buzz(BUZZ.yourMove);
    roundsKnown = rounds.length;
  });

  // On a phone, the screen stays on while the game is being played.
  onMount(() => keepAwake(() => game?.status === "active"));

  // The premise can run long, so it's one line until it's clicked.
  let premiseOpen = $state(false);

  // On a wide screen the story scrolls in its own column; on a phone, the page
  // scrolls. Either way, a button brings back the latest round after reading back.
  let storyPanel: HTMLElement | undefined = $state();
  let awayFromLatest = $state(false);
  function checkLatest() {
    if (narrow) {
      const story = storyPanel?.getBoundingClientRect();
      awayFromLatest = !!story && story.bottom > innerHeight + 400;
    } else if (storyPanel) {
      awayFromLatest = storyPanel.scrollHeight - storyPanel.scrollTop - storyPanel.clientHeight > 400;
    }
  }
  function toLatest() {
    const latest = storyPanel?.querySelector<HTMLElement>(".round:last-of-type");
    latest?.scrollIntoView({ behavior: "smooth", block: "start" });
  }
  $effect(() => {
    if (!narrow) return;
    addEventListener("scroll", checkLatest, { passive: true });
    return () => removeEventListener("scroll", checkLatest);
  });
  $effect(() => {
    void game?.rounds.length;
    queueMicrotask(checkLatest);
  });

  // The map can fill the screen, sideways, where the browser allows it.
  let mapCard: HTMLElement | undefined = $state();
  const canFullscreen = typeof document !== "undefined" && document.fullscreenEnabled;
  let fullscreen = $state(false);
  async function toggleFullscreen() {
    if (document.fullscreenElement) {
      await document.exitFullscreen().catch(() => {});
      return;
    }
    await mapCard?.requestFullscreen({ navigationUI: "hide" }).catch(() => {});
    const orientation = screen.orientation as ScreenOrientation & { lock?: (to: string) => Promise<void> };
    await orientation.lock?.("landscape").catch(() => {});
  }
  $effect(() => {
    const changed = () => {
      fullscreen = document.fullscreenElement === mapCard;
      if (!document.fullscreenElement) screen.orientation?.unlock?.();
    };
    document.addEventListener("fullscreenchange", changed);
    return () => document.removeEventListener("fullscreenchange", changed);
  });

  const DOCK: { id: View; icon: string; label: string }[] = [
    { id: "story", icon: "📜", label: "Story" },
    { id: "map", icon: "🗺️", label: "Map" },
    { id: "chat", icon: "💬", label: "Chat" },
    { id: "party", icon: "🛡️", label: "Party" },
  ];
  function show(next: View) {
    view = next;
    scrollTo({ top: 0 });
  }

  async function confirmEnd() {
    if (window.confirm("End this game for everyone? It can't be restarted.")) await live.end();
  }

  // An action picked on your character sheet goes in the action box, which on a
  // phone means going back to the story, where the box is.
  let actionBox: ActionBox | undefined = $state();
  function fromSheet(text: string) {
    if (narrow && view !== "story" && view !== "map") show("story");
    actionBox?.add(text);
  }

  const DOCKED = $derived(DOCK.filter((item) => live.game || item.id !== "chat"));
</script>

{#if live.error}
  <div class="page narrow card">
    <h2>{watch ? "Can't watch this game" : "Couldn't open this game"}</h2>
    <p class="error">{live.error}</p>
    <p><a href="/" onclick={link}>{watch ? "Play an adventure of your own" : "Back to your games"}</a></p>
  </div>
{:else if !live.view}
  <div class="page narrow muted">Loading…</div>
{:else if !live.view.member && !("spectator" in live.view)}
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
{:else if live.game && live.game.status === "lobby"}
  <Lobby {live} game={live.game} />
{:else if game && game.status === "lobby"}
  <div class="page narrow card stack outsider">
    <p class="eyebrow">Gathering a party</p>
    <h2>{game.premise}</h2>
    <p class="muted">Party: {game.members.map((member) => member.name).join(", ")}</p>
    <p>The adventure hasn't started yet. This page shows it as soon as it does.</p>
  </div>
{:else if game}
  <Soundscape {live} {game} me={live.game?.me.entity_id ?? null} />
  <div class="page game" class:docked={narrow}>
    <header class="title">
      <div class="about">
        <button class="premise" class:open={premiseOpen} aria-expanded={premiseOpen} title={premiseOpen ? "" : game.premise} onclick={() => (premiseOpen = !premiseOpen)}>
          {game.premise}
        </button>
        {#if game.state.quest && game.status === "active"}<p class="quest">🎯 {game.state.quest}</p>{/if}
      </div>
      <div class="row tools">
        {#if !live.game}<span class="watching-tag" title="You're watching through a spectator link">👁 Watching</span>{/if}
        <SoundButton />
        <Presence members={game.members} online={live.online} state={game.state} {tiles} me={live.game?.me.user_id} watching={live.watching} />
        {#if live.connection !== "live"}<span class="faint conn">{live.connection === "polling" ? "Polling" : live.connection === "offline" ? "Offline" : "Connecting…"}</span>{/if}
        {#if live.game}
          {#if live.game.status === "active"}<Notify game={live.game} compact />{/if}
          <GameMenu {live} game={live.game} onend={confirmEnd} />
        {/if}
      </div>
    </header>
    <div class="layout view-{panel}">
      <section class="world">
        <div class="card map-card" class:fullscreen bind:this={mapCard} style:--aspect="{drawn.width} / {drawn.height}">
          {#if game.rounds.length === 0}
            <!-- Until the opening is played, the world is only the server's blank
                 starting field, so the map waits for the DM's. -->
            <div class="map-loading map-waiting" style:aspect-ratio="{drawn.width} / {drawn.height}">
              <p>{game.status === "lobby" ? "The map appears when the story begins." : "The DM is setting the scene…"}</p>
            </div>
          {:else if tiles}
            {#key tiles}
              {#if tiles.solid && mapMode.three}
                <!-- three.js loads only for those who pick 3D. -->
                {#await import("../components/MapView3D.svelte")}
                  <div class="map-loading" style:aspect-ratio="{drawn.width} / {drawn.height}"></div>
                {:then { default: MapView3D }}
                  <MapView3D state={game.state} me={live.game?.me.entity_id ?? ""} {tiles} tone={game.tone} />
                {:catch}
                  <MapView state={game.state} me={live.game?.me.entity_id ?? ""} {tiles} tone={game.tone} />
                {/await}
              {:else}
                <MapView state={game.state} me={live.game?.me.entity_id ?? ""} {tiles} tone={game.tone} />
              {/if}
            {/key}
          {:else if tilesFailed}
            <MapGrid state={game.state} me={live.game?.me.entity_id ?? ""} />
          {:else}
            <div class="map-loading" style:aspect-ratio="{drawn.width} / {drawn.height}"></div>
          {/if}
          {#if game.rounds.length > 0}<MapKey state={game.state} {tiles} />{/if}
          <div class="map-tools">
            {#if canFullscreen}
              <button class="quiet" onclick={toggleFullscreen}>{fullscreen ? "Exit full screen" : "⛶ Full screen"}</button>
            {/if}
            {#if tilesetOptions.length > 1 && !fullscreen}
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
        </div>
        <PartyCards
          state={game.state}
          members={game.members}
          online={live.online}
          {tiles}
          me={live.game?.me.user_id ?? null}
          onact={live.game && game.status === "active" ? fromSheet : null}
        />
      </section>
      <section class="play">
        {#if live.game}<Requests {live} requests={live.game.requests} />{/if}
        {#if !narrow && live.game}
          <div class="tabs" role="tablist">
            <button role="tab" aria-selected={panel === "story"} class:active={panel === "story"} onclick={() => (view = "story")}>
              Story
              {#if live.thinking !== null && panel !== "story"}<span class="badge thinking" title="The DM is playing a round">…</span>
              {:else if newRounds}<span class="badge">{newRounds}</span>{/if}
            </button>
            <button role="tab" aria-selected={panel === "chat"} class:active={panel === "chat"} onclick={() => (view = "chat")}>
              Party chat {#if unreadChat}<span class="badge">{unreadChat}</span>{/if}
            </button>
          </div>
        {/if}
        <!-- Both stay mounted, so switching doesn't lose a round's dice or the chat's place. -->
        <div class="story-panel" hidden={panel !== "story"} bind:this={storyPanel} onscroll={checkLatest}>
          <Story rounds={game.rounds} members={game.members} thinking={live.thinking} draft={live.draft} acting={live.playing} over={game.status === "over"} />
          {#if awayFromLatest}
            <button class="latest" onclick={toLatest}>Latest <span aria-hidden="true">↓</span></button>
          {/if}
        </div>
        {#if live.game}
          <div class="chat-panel" hidden={panel !== "chat"}>
            <Chat {live} me={live.game.me.user_id} members={game.members} />
          </div>
        {/if}
        {#if game.status === "active"}
          <div class="act" hidden={!(panel === "story" || (narrow && panel === "map"))}>
            {#if live.game}
              <ActionBox {live} game={live.game} bind:this={actionBox} />
            {:else if live.watched}
              <Spectating {live} game={live.watched} />
            {/if}
          </div>
        {:else}
          <div class="card over" hidden={panel !== "story"}><strong>The end.</strong> <a href="/new" onclick={link}>Start another adventure</a></div>
        {/if}
      </section>
    </div>
    {#if narrow}
      <nav class="dock" aria-label="Game">
        {#each DOCKED as item (item.id)}
          <button aria-current={view === item.id ? "page" : undefined} class:active={view === item.id} onclick={() => show(item.id)}>
            <span class="icon" aria-hidden="true">{item.icon}</span>
            <span class="label">{item.label}</span>
            {#if item.id === "story" && view !== "story"}
              {#if live.thinking !== null}<span class="badge thinking" title="The DM is playing a round">…</span>
              {:else if newRounds}<span class="badge">{newRounds}</span>{/if}
            {:else if item.id === "chat" && unreadChat}
              <span class="badge">{unreadChat}</span>
            {/if}
          </button>
        {/each}
      </nav>
    {/if}
  </div>
{/if}

<style>
  .game { max-width: 1280px; }
  /* One quiet line: the premise (click for all of it), the quest, and the tools. */
  .title { display: flex; justify-content: space-between; gap: 0.5rem 1rem; align-items: center; margin-bottom: 0.75rem; }
  .about { flex: 1; min-width: 0; display: flex; align-items: baseline; gap: 0.25rem 1rem; flex-wrap: wrap; }
  .premise {
    flex: 1 1 22rem;
    min-width: 0;
    min-height: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text);
    text-align: left;
    font: 600 1.15rem / 1.35 var(--serif);
    cursor: pointer;
    display: -webkit-box;
    -webkit-line-clamp: 1;
    line-clamp: 1;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .premise.open { display: block; font-size: 1.05rem; font-weight: 500; }
  .quest { color: var(--accent); margin: 0; font-size: 0.9rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }
  .tools { flex-shrink: 0; position: relative; gap: 0.25rem; flex-wrap: nowrap; }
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
  .watching-tag { font-size: 0.78rem; color: var(--accent); border: 1px solid var(--line); border-radius: 99px; padding: 0.1em 0.6em; white-space: nowrap; margin-right: 0.25rem; }
  /* On a phone: the map, then the story and the action box, then the party. */
  .layout { display: flex; flex-direction: column; gap: 1rem; }
  .world { display: contents; }
  .map-card { order: 1; padding: 0.75rem; }
  .play { order: 2; }
  .world > :global(.party) { order: 3; }
  .play { display: flex; flex-direction: column; gap: 1rem; min-width: 0; }
  .over { text-align: center; }
  .map-loading { width: 100%; border-radius: 6px; background: #0e0e10; }
  .map-waiting { display: grid; place-items: center; padding: 1rem; text-align: center; }
  .map-waiting p { margin: 0; color: var(--muted); font-family: var(--serif); font-size: 1.05rem; }
  .map-tools { display: flex; align-items: center; justify-content: flex-end; gap: 0.75rem; margin: 0.75rem 0 0; flex-wrap: wrap; }
  .map-tools > button { font-size: 0.8rem; margin-right: auto; padding-left: 0; }
  .tileset-choice { display: flex; align-items: center; gap: 0.5rem; margin: 0; font-size: 0.8rem; }
  .tileset-choice select { background: var(--bg); color: var(--text); border: 1px solid var(--line); border-radius: 6px; padding: 0.2rem 0.4rem; font: inherit; }
  [hidden] { display: none !important; }
  .story-panel { position: relative; }
  .latest {
    position: sticky;
    bottom: 0.75rem;
    float: right;
    margin: -3rem 0.75rem 0 0;
    z-index: 4;
    border-radius: 99px;
    padding: 0.35em 0.9em;
    background: var(--accent);
    color: var(--accent-ink);
    border-color: var(--accent);
    font-weight: 600;
    font-size: 0.85rem;
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.45);
  }
  /* Just a switch for showing it: the action box stays sticky within the column. */
  .act { display: contents; }

  /* The map filling the screen: as big as fits, centred, with its key below. */
  .map-card.fullscreen { display: flex; flex-direction: column; justify-content: center; align-items: center; gap: 0.5rem; background: var(--bg); border: 0; border-radius: 0; padding: max(0.75rem, env(safe-area-inset-top)) max(0.75rem, env(safe-area-inset-right)) max(0.75rem, env(safe-area-inset-bottom)) max(0.75rem, env(safe-area-inset-left)); }
  .map-card.fullscreen > :global(.map), .map-card.fullscreen > :global(.grid) { width: min(100%, calc((100dvh - 6.5rem) * var(--aspect))); }
  .map-card.fullscreen .map-tools { margin: 0; }

  /* On a phone: one view at a time, picked in the bar at the bottom. */
  .docked { --dock: 3.6rem; --act-bottom: calc(var(--dock) + env(safe-area-inset-bottom) + 0.5rem); --chat-height: max(320px, calc(100dvh - 15rem - var(--dock))); padding-bottom: calc(var(--dock) + env(safe-area-inset-bottom) + 1.5rem); }
  .docked .title { align-items: flex-start; }
  /* On a phone, centred just above the docked action box. */
  .docked .latest { position: fixed; bottom: calc(var(--act-bottom) + 9.25rem); left: 50%; transform: translateX(-50%); float: none; margin: 0; }
  .docked .premise { font-size: 1.02rem; }
  .docked .tileset-choice select { font-size: 16px; }
  .docked .layout:not(.view-map) .map-card:not(.fullscreen) { display: none; }
  .docked .layout:not(.view-party) .world > :global(.party) { display: none; }
  .docked .layout.view-party .play { display: none; }
  .docked .map-card { padding: 0.5rem; }
  .dock {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 10;
    display: flex;
    background: color-mix(in srgb, var(--surface) 94%, transparent);
    backdrop-filter: blur(8px);
    border-top: 1px solid var(--line);
    padding: 0 env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);
  }
  .dock button {
    flex: 1;
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.1rem;
    height: var(--dock);
    border: 0;
    border-radius: 0;
    background: none;
    color: var(--muted);
    font-size: 0.72rem;
  }
  .dock button.active { color: var(--accent); }
  .dock .icon { font-size: 1.25rem; line-height: 1; filter: grayscale(0.7); }
  .dock button.active .icon { filter: none; }
  .dock .badge { position: absolute; top: 0.35rem; left: calc(50% + 0.55rem); }
  /* While typing, the keyboard needs the room; the bar comes back after. */
  :global(body:has(textarea:focus, input:focus)) .dock { display: none; }
  :global(body:has(textarea:focus, input:focus)) .docked { --act-bottom: 0.5rem; }
  /* On a wide screen the game fills the window and never scrolls as a page: the map
     and party scroll in their column, and the story in its own, with the action box
     always at the bottom of it. */
  @media (min-width: 960px) {
    .game { height: calc(100dvh - var(--bar-height, 3.4rem)); display: flex; flex-direction: column; padding-top: 1rem; padding-bottom: 1rem; }
    .title { flex: none; }
    .layout { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1.05fr) minmax(0, 1fr); align-items: stretch; }
    .world { display: flex; flex-direction: column; gap: 1rem; min-width: 0; min-height: 0; overflow-y: auto; scrollbar-gutter: stable; padding-right: 0.25rem; }
    .world > * { flex: none; }
    .play { min-height: 0; gap: 0.75rem; }
    .play > :global(*) { flex: none; }
    .story-panel { flex: 1 1 auto; min-height: 0; overflow-y: auto; overscroll-behavior: contain; border-radius: var(--radius); scrollbar-gutter: stable; }
    .chat-panel { flex: 1 1 auto; min-height: 0; display: flex; flex-direction: column; --chat-height: 100%; }
    .play :global(.box) { position: static; box-shadow: none; }
  }
</style>
