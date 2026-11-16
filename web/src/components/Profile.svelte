<script lang="ts">
  // The signed-in player's name in the top bar, and their profile in a card that
  // opens on hover, focus or a tap: who they are, their games, and a way to change
  // the name the party sees. Their games are fetched the first time it opens.
  import { get, patch } from "../lib/api";
  import { link, router } from "../lib/router.svelte";
  import { session } from "../lib/session.svelte";
  import type { GameSummary, User } from "../lib/types";

  let open = $state(false);
  let host: HTMLElement | undefined = $state();
  let games = $state<GameSummary[] | null>(null);
  let renaming = $state(false);
  let name = $state("");
  let saving = $state(false);
  let error = $state<string | null>(null);
  /// A hover leaves a moment before closing, so the pointer can cross to the card.
  let closing: ReturnType<typeof setTimeout> | null = null;

  const user = $derived(session.user!);
  const shownName = $derived(user.display_name ?? user.email);
  const initial = $derived((shownName.trim()[0] ?? "?").toUpperCase());
  const active = $derived((games ?? []).filter((game) => game.status !== "over"));
  const finished = $derived((games ?? []).filter((game) => game.status === "over").length);

  function show() {
    if (closing) clearTimeout(closing);
    closing = null;
    if (open) return;
    open = true;
    if (games === null) {
      get<{ games: GameSummary[] }>("/games").then(
        (found) => (games = [...found.games].sort((a, b) => b.updated_at - a.updated_at)),
        () => (games = []),
      );
    }
  }

  function hide(soon = false) {
    if (renaming) return;
    if (closing) clearTimeout(closing);
    closing = soon ? setTimeout(() => (open = false), 250) : null;
    if (!soon) open = false;
  }

  // A tap elsewhere or Escape closes it, even mid-rename.
  $effect(() => {
    if (!open) return;
    const away = (event: PointerEvent) => {
      if (!host?.contains(event.target as Node)) {
        renaming = false;
        hide();
      }
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      renaming = false;
      hide();
    };
    addEventListener("pointerdown", away, true);
    addEventListener("keydown", escape);
    return () => {
      removeEventListener("pointerdown", away, true);
      removeEventListener("keydown", escape);
    };
  });

  function startRename() {
    name = user.display_name ?? "";
    error = null;
    renaming = true;
  }

  async function rename(event: SubmitEvent) {
    event.preventDefault();
    if (!name.trim() || saving) return;
    saving = true;
    error = null;
    try {
      session.user = await patch<User>("/me", { display_name: name.trim() });
      renaming = false;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      saving = false;
    }
  }

  function go(event: MouseEvent) {
    link(event);
    renaming = false;
    hide();
  }

  const ago = (ms: number) => {
    const minutes = Math.round((Date.now() - ms) / 60_000);
    if (minutes < 1) return "just now";
    if (minutes < 60) return `${minutes} min ago`;
    const hours = Math.round(minutes / 60);
    if (hours < 24) return `${hours} h ago`;
    return `${Math.round(hours / 24)} d ago`;
  };
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="profile" bind:this={host} onmouseenter={show} onmouseleave={() => hide(true)}>
  <button type="button" class="quiet who" aria-haspopup="dialog" aria-expanded={open} onclick={() => (open ? hide() : show())} onfocus={show}>
    <span class="avatar" aria-hidden="true">{initial}</span>
    <span class="name">{shownName}</span>
  </button>
  {#if open}
    <div class="card panel" role="dialog" aria-label="Your profile">
      <div class="me">
        <span class="avatar big" aria-hidden="true">{initial}</span>
        <div class="ident">
          {#if renaming}
            <form class="rename" onsubmit={rename}>
              <!-- svelte-ignore a11y_autofocus -->
              <input aria-label="Your name" maxlength="40" bind:value={name} autofocus />
              <button class="primary" disabled={saving || !name.trim()}>Save</button>
              <button type="button" class="quiet" onclick={() => (renaming = false)}>Cancel</button>
            </form>
            {#if error}<p class="error">{error}</p>{/if}
          {:else}
            <strong>{shownName}</strong>
            <span class="faint email">{user.email}</span>
            <span class="tags">
              {#if user.admin}<span class="tag">Admin</span>{/if}
              <button type="button" class="link" onclick={startRename}>Change name</button>
            </span>
          {/if}
        </div>
      </div>

      <div class="games">
        <h3>Your games</h3>
        {#if games === null}
          <p class="faint">Loading…</p>
        {:else if !games.length}
          <p class="faint">None yet. <a href="/new" onclick={go}>Start one</a>.</p>
        {:else}
          <p class="faint count">{active.length} under way{finished ? `, ${finished} finished` : ""}</p>
          <ul>
            {#each active.slice(0, 4) as game (game.slug)}
              <li>
                <a href="/g/{game.slug}" onclick={go}>
                  <span class="premise">{game.premise}</span>
                  <span class="faint meta">{game.status === "lobby" ? "Gathering" : `Round ${game.round}`} · {game.role === "owner" ? "yours" : "joined"} · {ago(game.updated_at)}</span>
                </a>
              </li>
            {/each}
          </ul>
        {/if}
      </div>

      <div class="actions">
        <a href="/" onclick={go}>All games</a>
        {#if user.admin}<a href="/admin" onclick={go}>Admin</a>{/if}
        <button type="button" class="quiet out" onclick={() => session.signOut().then(() => router.navigate("/"))}>Sign out</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .profile { position: relative; }
  .who { display: flex; align-items: center; gap: 0.45rem; min-height: 0; padding: 0.2rem 0.45rem; color: var(--muted); font-size: 0.9rem; }
  .who:hover, .who[aria-expanded="true"] { color: var(--text); }
  .name { max-width: 30vw; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .avatar {
    display: inline-grid; place-items: center; width: 1.6rem; height: 1.6rem; flex: none; border-radius: 50%;
    background: color-mix(in srgb, var(--accent) 22%, var(--surface-2)); color: var(--accent); font: 700 0.8rem/1 var(--sans);
  }
  .avatar.big { width: 2.6rem; height: 2.6rem; font-size: 1.15rem; }
  .panel {
    position: absolute; right: 0; top: calc(100% + 0.4rem); z-index: 30; width: min(20rem, calc(100vw - 2rem));
    padding: 0.9rem; display: grid; gap: 0.85rem; box-shadow: 0 14px 34px rgb(0 0 0 / 0.5); text-align: left;
  }
  .me { display: flex; gap: 0.7rem; align-items: center; }
  .ident { display: grid; gap: 0.1rem; min-width: 0; flex: 1; }
  .ident strong { font-family: var(--serif); font-size: 1.05rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .email { font-size: 0.8rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tags { display: flex; gap: 0.5rem; align-items: center; margin-top: 0.2rem; }
  .tag { font-size: 0.7rem; padding: 0.05em 0.55em; border-radius: 99px; background: var(--accent); color: var(--accent-ink); }
  .link { min-height: 0; padding: 0; border: 0; background: none; color: var(--accent); font-size: 0.8rem; text-decoration: underline; cursor: pointer; }
  .rename { display: flex; gap: 0.35rem; align-items: center; }
  .rename input { flex: 1; min-width: 0; padding: 0.3rem 0.45rem; }
  .rename button { min-height: 0; padding: 0.3rem 0.6rem; font-size: 0.82rem; }
  .error { margin: 0.2rem 0 0; font-size: 0.8rem; }
  h3 { margin: 0 0 0.3rem; font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.08em; color: var(--muted); font-family: var(--sans); }
  .games p { margin: 0; font-size: 0.85rem; }
  .count { margin-bottom: 0.35rem !important; font-size: 0.78rem !important; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.15rem; }
  li a { display: grid; gap: 0.05rem; padding: 0.35rem 0.45rem; border-radius: 6px; color: var(--text); text-decoration: none; }
  li a:hover, li a:focus-visible { background: var(--surface-2); }
  .premise { font-size: 0.85rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { font-size: 0.72rem; }
  .actions { display: flex; align-items: center; gap: 0.9rem; padding-top: 0.7rem; border-top: 1px solid var(--line); font-size: 0.85rem; }
  .out { margin-left: auto; min-height: 0; padding: 0.2rem 0.5rem; font-size: 0.85rem; }
  @media (pointer: coarse) { .rename input { font-size: 16px; } }
  /* On a small phone, just the initial. */
  @media (max-width: 480px) { .name { display: none; } }
</style>
