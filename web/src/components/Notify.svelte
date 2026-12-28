<script lang="ts">
  // "Notify me": a notification on this device whenever a round is played while the
  // game isn't open. On for one game at a time, per player.
  import { onMount } from "svelte";
  import { post } from "../lib/api";
  import { blocked, needsInstall, serverKey, supported, turnOnDevice } from "../lib/push";
  import type { GameView } from "../lib/types";

  // `compact`: just the bell, for a crowded header. The label stays for screen readers.
  let { game, compact = false }: { game: GameView; compact?: boolean } = $props();
  let available = $state(false);
  let busy = $state(false);
  let note = $state<string | null>(null);
  // What was just chosen here, until the game's next refresh says the same.
  let chosen = $state<boolean | null>(null);
  const on = $derived(chosen ?? game.me.notify);

  onMount(async () => {
    available = (supported || needsInstall) && (await serverKey()) !== null;
  });

  async function toggle() {
    note = null;
    if (!on && needsInstall) {
      note = "On iPhone and iPad, notifications need the game on your Home Screen: tap Share, then Add to Home Screen, and turn this on from there.";
      return;
    }
    busy = true;
    try {
      if (!on) {
        const turned = await turnOnDevice();
        if (turned !== "on") {
          note =
            turned === "blocked" || blocked()
              ? "Notifications are blocked for this site. Allow them in your browser's site settings, then try again."
              : "This browser can't show notifications from the game.";
          return;
        }
      }
      await post(`/games/${game.slug}/notify`, { on: !on });
      chosen = !on;
      if (chosen) note = "You'll get a notification here when a round is played and you're not looking.";
    } catch (e) {
      note = (e as Error).message;
    } finally {
      busy = false;
    }
  }
</script>

{#if available}
  <div class="notify">
    <button class={['quiet', { compact }]} aria-pressed={on} disabled={busy} onclick={toggle} title={on ? "Stop notifications for this game" : "Get a notification when a round is played"}>
      <span aria-hidden="true">{on ? "🔔" : "🔕"}</span>
      <span class={['label', { 'sr-only': compact }]}>{on ? "Notifying" : "Notify me"}</span>
    </button>
    {#if note}
      <div class="note" role="status">
        <p>{note}</p>
        <button class="quiet" aria-label="Close" onclick={() => (note = null)}>✕</button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .notify { position: relative; }
  button[aria-pressed="true"] { color: var(--accent); }
  .compact { font-size: 1.05rem; padding: 0.3em 0.45em; }
  .note {
    position: absolute;
    right: 0;
    top: calc(100% + 0.4rem);
    z-index: 6;
    width: min(320px, calc(100vw - 32px));
    display: flex;
    gap: 0.5rem;
    align-items: flex-start;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 0.7rem 0.8rem;
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.5);
    font-size: 0.85rem;
  }
  .note p { margin: 0; flex: 1; }
  .note button { padding: 0 0.3rem; min-height: 0; }
  /* On a phone, a sheet along the bottom, like the invite panel. */
  @media (max-width: 600px) {
    .note { position: fixed; left: 12px; right: 12px; top: auto; bottom: calc(12px + env(safe-area-inset-bottom)); width: auto; z-index: 20; }
  }
</style>
