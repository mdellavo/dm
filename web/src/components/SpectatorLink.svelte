<script lang="ts">
  // The game's spectator link: anyone with it can watch the story, map and party
  // without joining, and never sees the party's chat. The owner turns it on and
  // off; everyone in the party can pass it on once it's on.
  import { canShare, share } from "../lib/device";
  import type { LiveGame } from "../lib/game.svelte";
  import type { GameView } from "../lib/types";

  let { live, game }: { live: LiveGame; game: GameView } = $props();
  let busy = $state(false);
  let copied = $state(false);
  let error = $state<string | null>(null);

  const owner = $derived(game.me.role === "owner");
  const ownerName = $derived(game.members.find((member) => member.role === "owner")?.name ?? "whoever made the game");
  const url = $derived(game.watch_url);

  async function set(on: boolean) {
    busy = true;
    error = null;
    try {
      const made = await live.setWatching(on);
      if (made && !(canShare && (await shareLink(made)))) await copy(made);
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  function shareLink(link: string) {
    return share({ title: "Watch our adventure", text: "Watch our party play in Dungeon Master:", url: link });
  }

  async function copy(link: string) {
    try {
      await navigator.clipboard.writeText(link);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      copied = false;
    }
  }
</script>

<div class="spectators">
  <p class="hint">Anyone with this link can watch the story, the map and the party as you play, without signing in. They can't act, and they never see your chat.</p>
  {#if url}
    <div class="line">
      <input readonly value={url} aria-label="Spectator link" onfocus={(event) => event.currentTarget.select()} />
      {#if canShare}<button onclick={() => shareLink(url)}>Share</button>{/if}
      <button onclick={() => copy(url)}>{copied ? "Copied" : "Copy"}</button>
    </div>
    {#if game.watching}<p class="hint">{game.watching === 1 ? "1 person is" : `${game.watching} people are`} watching now.</p>{/if}
    {#if owner}
      <div class="row actions">
        <button class="quiet" disabled={busy} onclick={() => set(true)} title="The old link stops working">New link</button>
        <button class="quiet danger" disabled={busy} onclick={() => set(false)}>Stop sharing</button>
      </div>
    {/if}
  {:else if owner}
    <button class="primary" disabled={busy} onclick={() => set(true)}>Make a spectator link</button>
  {:else}
    <p class="muted">Only {ownerName} can make a spectator link for this game.</p>
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  .spectators { display: grid; gap: 0.75rem; }
  .hint { font-size: 0.85rem; color: var(--muted); margin: 0; }
  .line { display: flex; gap: 0.5rem; }
  .line input[readonly] { font-family: var(--mono); font-size: 0.8rem; }
  @media (pointer: coarse) { .line input[readonly] { font-size: 16px; } }
  .actions { gap: 0.5rem; justify-content: flex-end; }
  .danger { color: var(--danger); }
  .muted, .error { margin: 0; }
  .error { font-size: 0.9rem; }
</style>
