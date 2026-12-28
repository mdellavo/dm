<script lang="ts">
  import type { LiveGame } from "../lib/game.svelte";
  import { addTo } from "../lib/commands";
  import { touch } from "../lib/device";
  import type { GameView } from "../lib/types";
  import CommandPalette from "./CommandPalette.svelte";

  const MAX = 500;
  let { live, game }: { live: LiveGame; game: GameView } = $props();
  let text = $state("");
  let sending = $state(false);
  let error = $state<string | null>(null);
  let box: HTMLTextAreaElement | undefined = $state();

  /// A ready-made action, picked from the palette, the map or a character sheet: sent
  /// at once as its own action, leaving anything being written in the box.
  export async function sendCommand(command: string) {
    const text = command.trim().slice(0, MAX);
    if (!text) return;
    error = null;
    try {
      await live.act(text);
      sent = text;
      clearTimeout(sentTimer);
      sentTimer = setTimeout(() => (sent = null), 3500);
    } catch (e) {
      error = (e as Error).message;
    }
  }
  /// The last ready-made action sent, said for a moment so the tap is seen to work.
  let sent = $state<string | null>(null);
  let sentTimer: ReturnType<typeof setTimeout> | undefined;

  /// A command added to what's written, to change before sending. On a phone the
  /// keyboard stays away, so Act is one more tap; elsewhere, the cursor waits at the
  /// end.
  export function add(command: string) {
    text = addTo(text, command).slice(0, MAX);
    if (touch) return;
    queueMicrotask(() => {
      box?.focus();
      box?.setSelectionRange(text.length, text.length);
    });
  }

  const mine = $derived(game.pending.filter((action) => action.user_id === game.me.user_id));
  const waitingFor = $derived(
    game.members.filter((member) => live.online.includes(member.user_id) && !game.pending.some((action) => action.user_id === member.user_id)).map((member) => member.name),
  );

  /// The clock, ticking once a second while a round's timer runs.
  let now = $state(Date.now());
  $effect(() => {
    if (!game.plays_at) return;
    now = Date.now();
    const tick = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(tick);
  });
  const left = $derived(game.plays_at && game.pending.length && live.thinking === null ? Math.max(0, Math.ceil((game.plays_at - now) / 1000)) : null);
  const clock = $derived(left === null ? "" : `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`);

  async function send(event?: Event) {
    event?.preventDefault();
    if (!text.trim() || sending) return;
    sending = true;
    error = null;
    try {
      await live.act(text.trim());
      text = "";
    } catch (e) {
      error = (e as Error).message;
    } finally {
      sending = false;
    }
  }

  async function go() {
    error = null;
    try {
      await live.go();
    } catch (e) {
      error = (e as Error).message;
    }
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) send(event);
  }
</script>

<form class="card box" onsubmit={send}>
  {#if game.pending.length}
    <ul class="pending">
      {#each game.pending as action, index (index)}
        <li><strong>{action.user_id === game.me.user_id ? "You" : action.name}</strong> {action.text}</li>
      {/each}
    </ul>
  {/if}
  <CommandPalette {game} onpick={sendCommand} />
  <label for="action" class="sr-only">What does your character do?</label>
  <textarea
    id="action"
    bind:this={box}
    rows="2"
    enterkeyhint="send"
    maxlength={MAX}
    bind:value={text}
    onkeydown={keydown}
    placeholder={mine.length ? "Add something else…" : "What does your character do?"}
  ></textarea>
  <div class="row foot">
    <span class="faint status">
      {#if sent}
        <span class="sent">Sent: {sent}</span>
      {:else if live.thinking !== null}
        The DM is playing the round. Anything you send now waits for the next.
      {:else if live.notice}
        <span class="error">{live.notice}</span>
      {:else if game.pending.length && waitingFor.length}
        Waiting for {waitingFor.join(", ")}.{#if clock} <span class={['clock', { soon: left !== null && left <= 10 }]}>Plays in {clock}.</span>{/if}
      {:else if game.pending.length}
        Everyone here has acted.
      {:else}
        The round plays once everyone here has acted.
      {/if}
    </span>
    <span class={['faint count', { near: text.length > MAX - 50 }]}>{MAX - text.length}</span>
    {#if game.pending.length && live.thinking === null}
      <button type="button" onclick={go}>Play now</button>
    {/if}
    <button class="primary" disabled={sending || !text.trim()}>Act</button>
  </div>
  {#if error}<p class="error">{error}</p>{/if}
</form>

<style>
  .box { padding: 0.9rem; position: sticky; bottom: var(--act-bottom, 0.75rem); box-shadow: 0 8px 30px rgb(0 0 0 / 0.45); }
  .pending { list-style: none; margin: 0 0 0.6rem; padding: 0; font-size: 0.88rem; color: var(--muted); display: grid; gap: 0.2rem; }
  .pending strong { color: var(--text); }
  textarea { min-height: 3.2em; font-family: var(--serif); font-size: 1.02rem; }
  .foot { margin-top: 0.6rem; }
  .status { flex: 1; font-size: 0.85rem; min-width: 12rem; }
  .clock { font-variant-numeric: tabular-nums; color: var(--text); }
  .sent { color: var(--good); }
  .clock.soon { color: var(--accent); }
  .count { font-size: 0.75rem; font-variant-numeric: tabular-nums; }
  .count:not(.near) { visibility: hidden; }
  .error { margin: 0.5rem 0 0; font-size: 0.9rem; }
  .status .error { margin: 0; }
  /* On a phone the box is docked over the story, so it takes as little room as it can. */
  @media (max-width: 959px) {
    .box { padding: 0.6rem; }
    textarea { min-height: 2.6em; }
    .foot { margin-top: 0.4rem; gap: 0.4rem; }
    .status { font-size: 0.78rem; min-width: 0; line-height: 1.3; }
    .pending { font-size: 0.82rem; max-height: 4.5em; overflow-y: auto; }
  }
</style>
