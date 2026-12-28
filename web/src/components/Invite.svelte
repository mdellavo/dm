<script lang="ts">
  // Ways to bring someone in: a link to send however you like, or an email.
  import { canShare, share } from "../lib/device";
  import type { LiveGame } from "../lib/game.svelte";

  let { live, prominent = false }: { live: LiveGame; prominent?: boolean } = $props();
  let open = $state(false);
  let url = $state<string | null>(null);
  let copied = $state(false);
  let email = $state("");
  let sent = $state<string | null>(null);
  let sending = $state(false);
  let error = $state<string | null>(null);

  async function makeLink() {
    error = null;
    try {
      url = await live.invite();
      // On a phone, straight to the share sheet (messages, chat apps); elsewhere, the clipboard.
      if (!(canShare && (await shareLink()))) await copy();
    } catch (e) {
      error = (e as Error).message;
    }
  }

  function shareLink() {
    return url ? share({ title: "Join my adventure", text: "Join my party in Dungeon Master:", url }) : Promise.resolve(false);
  }

  async function copy() {
    if (!url) return;
    try {
      await navigator.clipboard.writeText(url);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      copied = false;
    }
  }

  async function sendEmail(event: SubmitEvent) {
    event.preventDefault();
    sending = true;
    error = null;
    try {
      await live.inviteEmail(email);
      sent = email.trim();
      email = "";
    } catch (e) {
      error = (e as Error).message;
    } finally {
      sending = false;
    }
  }
</script>

<!-- The button stays put while the panel is open, so nothing shifts under a finger
     (End game sits next to it). -->
{#if !prominent}
  <button aria-expanded={open} onclick={() => (open = !open)}>Invite players</button>
{/if}
{#if prominent || open}
  <div class={['invite', { popover: !prominent }]}>
    {#if !prominent}
      <div class="head"><strong>Invite players</strong><button class="quiet" aria-label="Close" onclick={() => (open = false)}>✕</button></div>
    {/if}
    <div class="part">
      <span class="label">Send a link</span>
      {#if url}
        <div class="line">
          <input readonly value={url} aria-label="Invite link" onfocus={(event) => event.currentTarget.select()} />
          {#if canShare}<button onclick={shareLink}>Share</button>{/if}
          <button onclick={copy}>{copied ? "Copied" : "Copy"}</button>
        </div>
        <p class="hint">Good for 5 people, for a week.</p>
      {:else}
        <button class={prominent ? "primary" : ""} onclick={makeLink}>Make an invite link</button>
      {/if}
    </div>
    <form class="part" onsubmit={sendEmail}>
      <label class="label" for="invite-email">Or email an invite</label>
      <div class="line">
        <input id="invite-email" type="email" placeholder="friend@example.com" bind:value={email} required />
        <button disabled={sending || !email.trim()}>Send</button>
      </div>
      {#if sent}<p class="hint">Invited {sent}. They join by signing in with that address.</p>{/if}
    </form>
    {#if error}<p class="error">{error}</p>{/if}
  </div>
{/if}

<style>
  .invite { display: grid; gap: 0.9rem; }
  .popover {
    position: absolute;
    right: 0;
    top: calc(100% + 0.5rem);
    z-index: 5;
    width: min(440px, calc(100vw - 32px));
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 1rem;
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.5);
  }
  .head { display: flex; justify-content: space-between; align-items: center; }
  .label { display: block; font-size: 0.85rem; color: var(--muted); margin-bottom: 0.35rem; }
  .line { display: flex; gap: 0.5rem; }
  .line input[readonly] { font-family: var(--mono); font-size: 0.8rem; }
  /* At least 16px on touch screens, or iPhones zoom the page in on focus. */
  @media (pointer: coarse) { .line input[readonly] { font-size: 16px; } }
  /* On a phone, a sheet along the bottom of the screen instead of a popover. */
  @media (max-width: 600px) {
    .popover { position: fixed; left: 12px; right: 12px; top: auto; bottom: calc(12px + env(safe-area-inset-bottom)); width: auto; z-index: 20; }
  }
  .hint { font-size: 0.8rem; color: var(--faint); margin: 0.35rem 0 0; }
  .error { margin: 0; font-size: 0.9rem; }
</style>
