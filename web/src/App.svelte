<script lang="ts">
  import { onMount } from "svelte";
  import { link, router } from "./lib/router.svelte";
  import { session } from "./lib/session.svelte";
  import SignIn from "./routes/SignIn.svelte";
  import Verify from "./routes/Verify.svelte";
  import Home from "./routes/Home.svelte";
  import NewGame from "./routes/NewGame.svelte";
  import Game from "./routes/Game.svelte";
  import Ending from "./routes/Ending.svelte";
  import Admin from "./routes/Admin.svelte";
  import AdminGame from "./routes/AdminGame.svelte";
  import AdminUser from "./routes/AdminUser.svelte";
  import NamePrompt from "./components/NamePrompt.svelte";
  import Profile from "./components/Profile.svelte";

  let failed = $state<string | null>(null);
  // The game screen fills the window below this bar, so it needs the bar's height.
  let barHeight = $state(0);

  onMount(() => {
    session.load().catch((error) => (failed = error.message));
  });

  const route = $derived(router.route);
</script>

<header class="bar" bind:clientHeight={barHeight}>
  <a class="brand" href="/" onclick={link}><span aria-hidden="true">🎲</span> Dungeon Master</a>
  {#if session.user}
    <div class="row">
      {#if session.user.admin}
        <a class="admin" href="/admin" onclick={link}>Admin</a>
      {/if}
      <Profile />
    </div>
  {/if}
</header>

<main style:--bar-height="{barHeight}px">
  {#if failed}
    <div class="page narrow card"><p class="error">{failed}</p></div>
  {:else if !session.loaded}
    <div class="page narrow muted">Loading…</div>
  {:else if route.name === "ending" && route.token}
    <!-- A shared ending, like watching, needs no account. -->
    {#key route.token}<Ending watch={route.token} />{/key}
  {:else if route.name === "watch"}
    <!-- Watching needs no account, so it comes before signing in. -->
    {#key route.token}
      <Game watch={route.token} />
    {/key}
  {:else if route.name === "login"}
    <Verify token={route.token} error={route.error} />
  {:else if !session.user}
    <SignIn />
  {:else if !session.user.display_name}
    <NamePrompt />
  {:else if route.name === "home"}
    <Home />
  {:else if route.name === "new"}
    <NewGame />
  {:else if route.name === "admin"}
    <Admin />
  {:else if route.name === "admin-game"}
    {#key route.slug}<AdminGame slug={route.slug} />{/key}
  {:else if route.name === "admin-user"}
    {#key route.id}<AdminUser id={route.id} />{/key}
  {:else if route.name === "admin-watch"}
    {#key route.slug}<Game spectate={route.slug} />{/key}
  {:else if route.name === "ending"}
    {#key route.slug}<Ending slug={route.slug} />{/key}
  {:else if route.name === "game"}
    {#key route.slug}
      <Game slug={route.slug} invite={route.invite} />
    {/key}
  {:else}
    <div class="page narrow card">
      <h2>Nothing here</h2>
      <p><a href="/" onclick={link}>Back to your games</a></p>
    </div>
  {/if}
</main>

<style>
  .bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;
    padding: max(0.75rem, env(safe-area-inset-top)) max(16px, env(safe-area-inset-right)) 0.75rem max(16px, env(safe-area-inset-left));
    border-bottom: 1px solid var(--line);
    background: var(--surface);
  }
  .brand {
    font-family: var(--serif);
    font-size: 1.15rem;
    font-weight: 600;
    color: var(--text);
    text-decoration: none;
  }
  .admin {
    font-size: 0.9rem;
  }
  /* On a phone, one slim line, so the game below gets the room. */
  @media (max-width: 959px) {
    .bar { padding-top: max(0.4rem, env(safe-area-inset-top)); padding-bottom: 0.4rem; gap: 0.5rem; }
    .brand { font-size: 1rem; white-space: nowrap; }
    .bar .row { flex-wrap: nowrap; gap: 0.6rem; }
    .bar :global(button) { min-height: 36px; padding: 0.2rem 0.4rem; }
  }
</style>
