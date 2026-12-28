<script lang="ts">
  // The party talking among themselves, out of character. None of it reaches the DM.
  import { tick } from "svelte";
  import type { LiveGame } from "../lib/game.svelte";
  import { memberColour } from "../lib/look";
  import type { ChatMessage, GameState, MemberView } from "../lib/types";

  let { live, me, members, state: world = null }: { live: LiveGame; me: number; members: MemberView[]; state?: GameState | null } = $props();
  let text = $state("");
  let sending = $state(false);
  let loadingOlder = $state(false);
  let error = $state<string | null>(null);
  let list: HTMLElement | undefined = $state();

  /// Runs of messages from one person, so their name shows once per run.
  const runs = $derived.by(() => {
    const runs: { user_id: number; name: string; messages: ChatMessage[] }[] = [];
    for (const message of live.chat) {
      const last = runs[runs.length - 1];
      if (last && last.user_id === message.user_id && message.at - last.messages[last.messages.length - 1]!.at < 5 * 60_000) last.messages.push(message);
      else runs.push({ user_id: message.user_id, name: message.name, messages: [message] });
    }
    return runs;
  });

  // Stays at the bottom as messages arrive, unless you've scrolled up to read.
  let lastCount = 0;
  $effect(() => {
    const count = live.chat.length;
    const newest = live.chat[count - 1]?.id;
    void newest;
    if (!list) return;
    const nearBottom = list.scrollHeight - list.scrollTop - list.clientHeight < 80;
    if (lastCount === 0 || nearBottom || live.chat[count - 1]?.user_id === me) tick().then(() => list && (list.scrollTop = list.scrollHeight));
    lastCount = count;
  });

  async function send(event?: Event) {
    event?.preventDefault();
    if (!text.trim() || sending) return;
    sending = true;
    error = null;
    try {
      await live.say(text.trim());
      text = "";
    } catch (e) {
      error = (e as Error).message;
    } finally {
      sending = false;
    }
  }

  async function older() {
    if (!list) return;
    loadingOlder = true;
    const from = list.scrollHeight - list.scrollTop;
    try {
      await live.loadOlderChat();
      await tick();
      list.scrollTop = list.scrollHeight - from;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      loadingOlder = false;
    }
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) send(event);
  }

  const time = (at: number) => new Date(at).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  const emote = (message: ChatMessage) => message.text.startsWith("/me ");
  const online = (userId: number) => live.online.includes(userId);
</script>

<div class="chat card">
  <p class="note">Out of character. The DM never sees this. Start with /me for an action.</p>
  <div class="list" bind:this={list} aria-live="polite">
    {#if live.olderChat && live.chat.length}
      <button class="quiet older" disabled={loadingOlder} onclick={older}>{loadingOlder ? "Loading…" : "Earlier messages"}</button>
    {/if}
    {#each runs as run (run.messages[0]!.id)}
      <div class={['run', { mine: run.user_id === me }]}>
        <div class="who">
          <span class={['dot', { on: online(run.user_id) }]}></span>
          <strong style:color={memberColour(world, members, run.user_id)}>{run.user_id === me ? "You" : run.name}</strong>
          <span class="faint">{time(run.messages[0]!.at)}</span>
        </div>
        {#each run.messages as message (message.id)}
          {#if emote(message)}
            <p class="emote">* {message.name} {message.text.slice(4)}</p>
          {:else}
            <p class={['bubble', { tinted: !!memberColour(world, members, run.user_id) }]} style:--who={memberColour(world, members, run.user_id)}>{message.text}</p>
          {/if}
        {/each}
      </div>
    {:else}
      <p class="empty muted">Nothing said yet. Plan your next move, or just say hello.</p>
    {/each}
  </div>
  <form class="say" onsubmit={send}>
    <label for="chat" class="sr-only">Message the party</label>
    <textarea id="chat" rows="1" maxlength="1000" bind:value={text} onkeydown={keydown} placeholder="Message the party…" enterkeyhint="send"></textarea>
    <button class="primary" disabled={sending || !text.trim()}>Send</button>
  </form>
  {#if error}<p class="error">{error}</p>{/if}
  <p class="faint members">{members.filter((member) => online(member.user_id)).length} of {members.length} here</p>
</div>

<style>
  .chat { padding: 0; display: flex; flex-direction: column; height: var(--chat-height, min(70vh, 640px)); min-height: 320px; }
  .note { margin: 0; padding: 0.6rem 1rem; font-size: 0.8rem; color: var(--muted); border-bottom: 1px solid var(--line); }
  .list { flex: 1; overflow-y: auto; padding: 0.75rem 1rem; display: flex; flex-direction: column; gap: 0.75rem; overscroll-behavior: contain; }
  .older { align-self: center; font-size: 0.85rem; }
  .run { display: flex; flex-direction: column; gap: 0.25rem; align-items: flex-start; max-width: 85%; }
  .run.mine { align-self: flex-end; align-items: flex-end; }
  .who { display: flex; align-items: center; gap: 0.4rem; font-size: 0.8rem; }
  .dot { width: 7px; height: 7px; border-radius: 50%; background: var(--faint); }
  .dot.on { background: var(--good); }
  .bubble { margin: 0; background: var(--surface-2); border-radius: 12px; padding: 0.4rem 0.7rem; white-space: pre-wrap; overflow-wrap: anywhere; }
  .bubble.tinted { border-left: 3px solid var(--who); }
  .mine .bubble { background: color-mix(in srgb, var(--accent) 22%, var(--surface-2)); }
  .emote { margin: 0; font-style: italic; color: var(--muted); }
  .empty { margin: auto; text-align: center; font-size: 0.9rem; }
  .say { display: flex; gap: 0.5rem; padding: 0.75rem; border-top: 1px solid var(--line); align-items: flex-end; }
  .say textarea { min-height: 2.5em; max-height: 8em; }
  .error { margin: 0 1rem 0.5rem; font-size: 0.9rem; }
  .members { margin: 0 1rem 0.6rem; font-size: 0.75rem; }
</style>
