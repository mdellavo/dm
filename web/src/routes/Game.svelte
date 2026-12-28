<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { LiveGame } from "../lib/game.svelte";
  import { link, router } from "../lib/router.svelte";
  import Lobby from "../components/Lobby.svelte";
  import MapGrid from "../components/MapGrid.svelte";
  import { drawnWith, tileset, type Tileset } from "../lib/tileset";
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
  import Celebration from "../components/Celebration.svelte";
  import CritFlash from "../components/CritFlash.svelte";
  import TurnOrder from "../components/TurnOrder.svelte";
  import Journal from "../components/Journal.svelte";
  import SoundButton from "../components/SoundButton.svelte";
  import { readRound } from "../lib/voice/read";
  import { speaker } from "../lib/voice/speaker.svelte";
  import { BUZZ, buzz, keepAwake, showUnread } from "../lib/device";

  // A game by its address, or, with `watch`, by its spectator link's token: then it's
  // shown read-only, without the party's chat, and needs no account. With
  // `spectate`, an admin watches any game the same way, by its address.
  let {
    slug = null,
    invite = null,
    watch = null,
    spectate = null,
  }: { slug?: string | null; invite?: string | null; watch?: string | null; spectate?: string | null } = $props();
  // App keys this component by slug or token, so a new game is a new component.
  const live = new LiveGame(untrack(() => (spectate ? { admin: spectate } : watch ? { watch } : { slug: slug ?? "" })));
  const game = $derived(live.game ?? live.watched);
  let joinError = $state<string | null>(null);
  let tiles = $state<Tileset | null>(null);
  // The map in 3D, or, where that can't load or start, drawn plainly.
  let plain = $state(false);
  let joining = $state(false);

  // Every game is drawn with models, by the tileset its story set.
  const tilesetId = $derived(game ? drawnWith(game.tileset) : null);
  $effect(() => {
    const id = tilesetId;
    if (!id) return;
    tileset(id).then(
      (loaded) => {
        if (tilesetId === id) tiles = loaded;
      },
      () => (plain = true),
    );
  });

  onMount(async () => {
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

  // What's on screen. On a wide screen the map fills the window, and the story, the
  // party and the party's chat share a sidebar as tabs, with the action box at its
  // foot. On a phone a bar at the bottom picks one of the four, and the action box
  // stays docked above it.
  type View = "story" | "map" | "chat" | "party" | "journal" | "game";
  let view = $state<View>("story");
  const phoneQuery = typeof matchMedia === "function" ? matchMedia("(max-width: 959px)") : null;
  let narrow = $state(phoneQuery?.matches ?? false);
  $effect(() => {
    if (!phoneQuery) return;
    const changed = () => (narrow = phoneQuery.matches);
    phoneQuery.addEventListener("change", changed);
    return () => phoneQuery.removeEventListener("change", changed);
  });
  // On a wide screen the map is always there, so it isn't a tab.
  const panel = $derived<View>(narrow || view !== "map" ? view : "story");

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

  /// The party's goal, while the game is on.
  const quest = $derived(game?.status === "active" ? game.state.quest || null : null);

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
    { id: "journal", icon: "📖", label: "Journal" },
    { id: "game", icon: "🎲", label: "Game" },
  ];
  function show(next: View) {
    view = next;
    scrollTo({ top: 0 });
  }

  async function confirmEnd() {
    if (window.confirm("End this game for everyone? It can't be restarted.")) await live.end();
  }

  // An action picked on your character sheet or the map is sent at once, and the
  // story shows it waiting: on a phone that means going back to the story.
  let actionBox: ActionBox | undefined = $state();
  function fromSheet(text: string) {
    if (narrow && view !== "story" && view !== "map") show("story");
    else if (!narrow && view === "chat") view = "story";
    actionBox?.sendCommand(text);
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
  {const lobby = $derived(live.view)}
  <div class="page narrow card stack outsider">
    <p class="eyebrow">{lobby.status === "lobby" ? "Gathering a party" : lobby.status === "active" ? `An adventure in progress · round ${lobby.round}` : "A finished adventure"}</p>
    <h2>{lobby.premise}</h2>
    <p class="muted">Party: {lobby.party.join(", ")}</p>
    {#if joining}
      <p class="muted">Joining…</p>
    {:else if lobby.status === "over"}
      <p class="muted">This game is over.</p>
    {:else if lobby.banned}
      <p class="muted">You were removed from this game and can't join it again.</p>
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
  <Celebration {game} />
  <CritFlash />
  {#if live.announcement}
    <div class="announcement" role="status">
      <span aria-hidden="true">📣</span>
      <p>{live.announcement.text}</p>
      <button type="button" class="quiet" aria-label="Put the notice away" onclick={() => (live.announcement = null)}>✕</button>
    </div>
  {/if}
  <div class={['page game', { docked: narrow }]}>
    <div class="layout view-{panel}">
      <section class={['world card', { fullscreen }]} bind:this={mapCard}>
        {#if quest && game.rounds.length}<p class="map-quest">🎯 {quest}</p>{/if}
        {#if game.state.initiative?.length}
          <TurnOrder
            state={game.state}
            members={game.members}
            pending={live.thinking !== null ? live.playing : game.pending}
            me={live.game?.me.entity_id ?? null}
            playsAt={game.plays_at ?? null}
            playing={live.thinking !== null}
          />
        {/if}
        {#if game.rounds.length === 0}
          <!-- Until the opening is played, the world is only the server's blank
               starting field, so the map waits for the DM's. -->
          <div class="map-loading map-waiting">
            <p>{game.status === "lobby" ? "The map appears when the story begins." : "The DM is setting the scene…"}</p>
          </div>
        {:else if plain}
          <div class="plain"><MapGrid state={game.state} me={live.game?.me.entity_id ?? ""} /></div>
        {:else if tiles}
          {#key tiles}
            <!-- three.js loads on its own, after the rest of the page. -->
            {#await import("../components/MapView3D.svelte")}
              <div class="map-loading"></div>
            {:then { default: MapView3D }}
              <MapView3D
                  state={game.state}
                  me={live.game?.me.entity_id ?? ""}
                  {tiles}
                  tone={game.tone}
                  round={game.rounds.length}
                  effects={game.rounds[game.rounds.length - 1]?.effects ?? []}
                  speech={game.rounds[game.rounds.length - 1]?.speech ?? []}
                  onact={live.game && game.status === "active" ? fromSheet : null}
                  onfail={() => (plain = true)}
                />
            {:catch}
              <div class="plain"><MapGrid state={game.state} me={live.game?.me.entity_id ?? ""} /></div>
            {/await}
          {/key}
        {:else}
          <div class="map-loading"></div>
        {/if}
        {#if canFullscreen}
          <button class="fullscreen-toggle" onclick={toggleFullscreen} aria-label={fullscreen ? "Exit full screen" : "Full screen"} title={fullscreen ? "Exit full screen" : "Full screen"}>{fullscreen ? "✕" : "⛶"}</button>
        {/if}
      </section>
      <section class="play">
        {#if live.game}<Requests {live} requests={live.game.requests} />{/if}
        {#if !narrow}
          <div class="tabs" role="tablist">
            <button role="tab" aria-selected={panel === "story"} class={{ active: panel === "story" }} onclick={() => (view = "story")}>
              Story
              {#if live.thinking !== null && panel !== "story"}<span class="badge thinking" title="The DM is playing a round">…</span>
              {:else if newRounds}<span class="badge">{newRounds}</span>{/if}
            </button>
            <button role="tab" aria-selected={panel === "party"} class={{ active: panel === "party" }} onclick={() => (view = "party")}>Party</button>
            {#if live.game}
              <button role="tab" aria-selected={panel === "chat"} class={{ active: panel === "chat" }} onclick={() => (view = "chat")}>
                Chat {#if unreadChat}<span class="badge">{unreadChat}</span>{/if}
              </button>
            {/if}
            <button role="tab" aria-selected={panel === "journal"} class={{ active: panel === "journal" }} onclick={() => (view = "journal")}>Journal</button>
            <button role="tab" aria-selected={panel === "game"} class={{ active: panel === "game" }} onclick={() => (view = "game")}>Game</button>
          </div>
        {/if}
        <!-- All stay mounted, so switching doesn't lose a round's dice or the chat's place. -->
        <div class="story-panel" hidden={panel !== "story"} bind:this={storyPanel} onscroll={checkLatest}>
          {#if quest && narrow}<p class="story-quest">🎯 {quest}</p>{/if}
          <Story
            rounds={game.rounds}
            members={game.members}
            thinking={live.thinking}
            draft={live.draft}
            acting={live.playing}
            over={game.status === "over"}
            state={game.state}
            tone={game.tone}
            tileset={game.tileset}
            onread={speaker.supported ? (round) => game && readRound(round, game.state, game.tone) : null}
          />
          {#if game.status === "over" && !spectate}
            <a class="button primary ending-link" href={slug ? `/g/${slug}/ending` : `/watch/${watch}/ending`} onclick={link}>📜 See how it ended</a>
          {/if}
          {#if awayFromLatest}
            <button class="latest" onclick={toLatest}>Latest <span aria-hidden="true">↓</span></button>
          {/if}
        </div>
        <div class="journal-panel" hidden={panel !== "journal"}>
          <Journal {live} {tiles} active={panel === "journal"} rounds={game.rounds.length} />
        </div>
        <div class="party-panel" hidden={panel !== "party"}>
          <PartyCards
            state={game.state}
            members={game.members}
            online={live.online}
            {tiles}
            me={live.game?.me.user_id ?? null}
            onact={live.game && game.status === "active" ? fromSheet : null}
          />
          {#if game.rounds.length > 0}<MapKey state={game.state} {tiles} />{/if}
        </div>
        <!-- The game's premise, quest and tools have a tab of their own, so nothing
             above the map pushes it and the story down. -->
        <div class="game-panel card" hidden={panel !== "game"}>
            <h2 class="premise-whole">{game.premise}</h2>
            {#if quest}<p class="quest whole">🎯 {quest}</p>{/if}
            <div class="row game-tools">
              {#if spectate}<a class="watching-tag" href="/admin/games/{spectate}" onclick={link} title="Watching as an admin, unseen by the party">👁 Admin view · details</a>
              {:else if !live.game}<span class="watching-tag" title="You're watching through a spectator link">👁 Watching</span>{/if}
              <Presence members={game.members} online={live.online} state={game.state} {tiles} me={live.game?.me.user_id} watching={live.watching} />
              <!-- Their menus open leftwards, so they keep to the right. -->
              <span class="spacer"></span>
              <SoundButton />
              {#if live.game}
                {#if live.game.status === "active"}<Notify game={live.game} compact />{/if}
                <GameMenu {live} game={live.game} onend={confirmEnd} />
              {/if}
            </div>
            {#if live.connection !== "live"}<p class="faint conn">{live.connection === "polling" ? "Polling for news." : live.connection === "offline" ? "Offline. The game catches up when you're back." : "Connecting…"}</p>{/if}
          </div>
        {#if live.game}
          <div class="chat-panel" hidden={panel !== "chat"}>
            <Chat {live} me={live.game.me.user_id} members={game.members} state={game.state} />
          </div>
        {/if}
        {#if game.status === "active"}
          <div class="act" hidden={panel === "chat" || (narrow && (panel === "party" || panel === "game" || panel === "journal"))}>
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
          <button aria-current={view === item.id ? "page" : undefined} class={{ active: view === item.id }} onclick={() => show(item.id)}>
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
  .quest.whole { white-space: normal; font: 0.92rem / 1.4 var(--sans); }
  /* The quest over the map's corner, on a phone or full screen: it takes no room. */
  .map-quest {
    position: absolute;
    top: 0.85rem;
    left: 0.85rem;
    z-index: 4;
    max-width: calc(100% - 4.5rem);
    margin: 0;
    padding: 0.25rem 0.6rem;
    border-radius: 99px;
    background: rgb(20 20 24 / 0.8);
    color: var(--accent);
    font-size: 0.8rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
  }
  .game-panel { display: grid; gap: 0.75rem; padding: 1rem; }
  .premise-whole { margin: 0; font: 500 1.08rem / 1.5 var(--serif); }
  .game-tools { gap: 0.5rem 0.75rem; flex-wrap: wrap; align-items: center; padding-top: 0.75rem; border-top: 1px solid var(--line); }
  .game-tools .spacer { flex: 1; }
  .game-panel .conn { margin: 0; font-size: 0.85rem; }
  .story-quest { margin: 0 0 0.6rem; color: var(--accent); font-size: 0.88rem; line-height: 1.4; }
  .quest { color: var(--accent); margin: 0; font-size: 0.9rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }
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
  /* On a phone: one view at a time (see .docked); the map, when shown, fills the
     screen above the action box. */
  .layout { display: flex; flex-direction: column; gap: 1rem; }
  .play { display: flex; flex-direction: column; gap: 1rem; min-width: 0; }
  .over { text-align: center; }

  /* The map: as big as its box, whatever the map's own shape. */
  .world { position: relative; display: flex; flex-direction: column; padding: 0.5rem; min-width: 0; min-height: 0; }
  .world > :global(.map), .world > .map-loading, .world > .plain { flex: 1 1 auto; min-height: 0; }
  .map-loading { width: 100%; border-radius: 6px; background: #0e0e10; }
  .map-waiting { display: grid; place-items: center; padding: 1rem; text-align: center; }
  .map-waiting p { margin: 0; color: var(--muted); font-family: var(--serif); font-size: 1.05rem; }
  .plain { overflow: auto; }
  .fullscreen-toggle {
    position: absolute;
    left: 1rem;
    bottom: 1rem;
    z-index: 3;
    width: 2.1rem;
    height: 2.1rem;
    padding: 0;
    border-radius: 8px;
    background: color-mix(in srgb, var(--surface) 85%, transparent);
    backdrop-filter: blur(4px);
    font-size: 1rem;
    line-height: 1;
  }
  /* The map filling the screen. */
  .world.fullscreen { height: 100dvh; background: var(--bg); border: 0; border-radius: 0; padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left); }
  .world.fullscreen .fullscreen-toggle { left: max(1rem, env(safe-area-inset-left)); bottom: max(1rem, env(safe-area-inset-bottom)); }

  .party-panel { display: flex; flex-direction: column; gap: 1rem; min-width: 0; }
  .party-panel > :global(.key) { margin-top: 0; padding: 0.9rem; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius); }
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

  /* On a phone: one view at a time, picked in the bar at the bottom. */
  .docked { padding-top: 0.5rem; --dock: 3.6rem; --act-bottom: calc(var(--dock) + env(safe-area-inset-bottom) + 0.5rem); --chat-height: max(320px, calc(100dvh - 15rem - var(--dock))); padding-bottom: calc(var(--dock) + env(safe-area-inset-bottom) + 1.5rem); }
  /* On a phone, centred just above the docked action box. */
  .docked .latest { position: fixed; bottom: calc(var(--act-bottom) + 9.25rem); left: 50%; transform: translateX(-50%); float: none; margin: 0; }
  .docked .layout:not(.view-map) .world:not(.fullscreen) { display: none; }
  /* The map takes all the height the bar above, the action box and the dock leave. */
  .docked .world:not(.fullscreen) { height: max(280px, calc(100dvh - var(--bar-height, 3rem) - var(--dock) - env(safe-area-inset-bottom) - 12.75rem)); padding: 0.35rem; }
  .docked .fullscreen-toggle { left: 0.75rem; bottom: 0.75rem; }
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
     takes all but a sidebar, which holds the story, the party and the chat as tabs,
     each scrolling on its own, with the action box always at its foot. */
  @media (min-width: 960px) {
    .game { max-width: none; height: calc(100dvh - var(--bar-height, 3.4rem)); display: flex; flex-direction: column; padding-top: 0.75rem; padding-bottom: 0.75rem; }
    .layout { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) clamp(360px, 30vw, 460px); gap: 0.75rem; align-items: stretch; }
    .world { height: 100%; }
    .play { min-height: 0; gap: 0.6rem; }
    .play > :global(*) { flex: none; }
    .story-panel { flex: 1 1 auto; min-height: 0; overflow-y: auto; overscroll-behavior: contain; border-radius: var(--radius); scrollbar-gutter: stable; }
    .game-panel { flex: 1 1 auto; min-height: 0; overflow-y: auto; align-content: start; }
    .party-panel, .journal-panel { flex: 1 1 auto; min-height: 0; overflow-y: auto; overscroll-behavior: contain; scrollbar-gutter: stable; }
    .party-panel > :global(.party) { grid-template-columns: 1fr; }
    .chat-panel { flex: 1 1 auto; min-height: 0; display: flex; flex-direction: column; --chat-height: 100%; }
    .play :global(.box) { position: static; box-shadow: none; }
  }
  .ending-link { display: block; margin: 1rem auto 0; width: fit-content; }
  .announcement {
    position: fixed; z-index: 55; top: calc(env(safe-area-inset-top, 0px) + 0.75rem); left: 50%; transform: translateX(-50%);
    width: min(36rem, calc(100vw - 2rem)); display: flex; align-items: flex-start; gap: 0.6rem; padding: 0.7rem 0.8rem 0.7rem 1rem;
    border: 1px solid color-mix(in srgb, var(--accent) 60%, var(--line)); border-radius: 10px;
    background: color-mix(in srgb, var(--accent) 16%, var(--surface)); box-shadow: 0 10px 30px rgb(0 0 0 / 0.45);
  }
  .announcement p { margin: 0; flex: 1; min-width: 0; font-size: 0.92rem; }
  .announcement button { min-height: 0; padding: 0 0.3rem; }
</style>
