<script lang="ts">
  // The game's less frequent actions, behind one button so the header stays quiet:
  // inviting players, the spectator link, and for the owner, ending the game.
  // Ending sits apart in red. Once a game is over, only the spectator link is left.
  import type { LiveGame } from "../lib/game.svelte";
  import type { GameView } from "../lib/types";
  import Invite from "./Invite.svelte";
  import SpectatorLink from "./SpectatorLink.svelte";

  let { live, game, onend }: { live: LiveGame; game: GameView; onend: () => void } = $props();
  let open = $state(false);
  let sheet = $state<"invite" | "watch" | null>(null);
  let root: HTMLElement | undefined = $state();

  const owner = $derived(game.me.role === "owner");
  const active = $derived(game.status === "active");

  // Closes on Escape, or a click or tap anywhere else.
  $effect(() => {
    if (!open && !sheet) return;
    const away = (event: PointerEvent) => {
      if (root && !root.contains(event.target as Node)) close();
    };
    const escape = (event: KeyboardEvent) => event.key === "Escape" && close();
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", escape);
    };
  });

  function close() {
    open = false;
    sheet = null;
  }

  function show(which: "invite" | "watch") {
    sheet = which;
    open = false;
  }
</script>

<div class="menu" bind:this={root}>
  <button class="quiet more" aria-label="Game menu" aria-haspopup="menu" aria-expanded={open} onclick={() => ((open = !open), (sheet = null))}>⋯</button>
  {#if open}
    <div class="list" role="menu">
      {#if active}<button role="menuitem" onclick={() => show("invite")}>Invite players</button>{/if}
      <button role="menuitem" onclick={() => show("watch")}>Spectator link{#if game.watch_url}<span class="on">On</span>{/if}</button>
      {#if owner && active}
        <button role="menuitem" class="danger" onclick={() => ((open = false), onend())}>End game…</button>
      {/if}
    </div>
  {/if}
  {#if sheet}
    {const title = $derived(sheet === "invite" ? "Invite players" : "Spectator link")}
    <div class="sheet" role="dialog" aria-label={title}>
      <div class="head"><strong>{title}</strong><button class="quiet" aria-label="Close" onclick={close}>✕</button></div>
      {#if sheet === "invite"}
        <Invite {live} prominent />
      {:else}
        <SpectatorLink {live} {game} />
      {/if}
    </div>
  {/if}
</div>

<style>
  .menu { position: relative; }
  .more { font-size: 1.3rem; line-height: 1; padding: 0.15em 0.5em 0.35em; letter-spacing: 0.05em; }
  .list {
    position: absolute;
    right: 0;
    top: calc(100% + 0.35rem);
    z-index: 8;
    min-width: 190px;
    display: grid;
    padding: 0.3rem;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.5);
  }
  .list button { border: 0; background: none; text-align: left; padding: 0.55em 0.75em; border-radius: 6px; }
  .list button:hover:not(:disabled) { background: var(--surface-2); }
  .list .on { float: right; margin-left: 1rem; font-size: 0.75rem; color: var(--good); }
  .list .danger { color: var(--danger); border-top: 1px solid var(--line); border-radius: 0 0 6px 6px; margin-top: 0.2rem; }
  .sheet {
    position: absolute;
    right: 0;
    top: calc(100% + 0.35rem);
    z-index: 8;
    width: min(440px, calc(100vw - 32px));
    padding: 1rem;
    display: grid;
    gap: 0.75rem;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.5);
  }
  .head { display: flex; justify-content: space-between; align-items: center; }
  .head button { min-height: 0; padding: 0 0.35rem; }
  /* On a phone, sheets along the bottom of the screen. */
  @media (max-width: 600px) {
    .list,
    .sheet { position: fixed; left: 12px; right: 12px; top: auto; bottom: calc(12px + env(safe-area-inset-bottom)); width: auto; z-index: 20; }
  }
</style>
