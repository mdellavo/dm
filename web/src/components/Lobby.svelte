<script lang="ts">
  import type { LiveGame } from "../lib/game.svelte";
  import type { GameView } from "../lib/types";
  import Invite from "./Invite.svelte";
  import Requests from "./Requests.svelte";

  let { live, game }: { live: LiveGame; game: GameView } = $props();
  let starting = $state(false);
  let error = $state<string | null>(null);

  async function start() {
    starting = true;
    error = null;
    try {
      await live.start();
    } catch (e) {
      error = (e as Error).message;
      starting = false;
    }
  }

  const owner = $derived(game.members.find((member) => member.role === "owner"));
</script>

<div class="page narrow lobby">
  <div class="card stack">
    <p class="eyebrow">Gathering the party</p>
    <h1>{game.premise}</h1>
    <div>
      <h3>Party</h3>
      <ul class="party">
        {#each game.members as member (member.user_id)}
          <li>
            <span class="dot" class:on={live.online.includes(member.user_id)} title={live.online.includes(member.user_id) ? "Here now" : "Away"}></span>
            {member.name}
            {#if member.role === "owner"}<span class="faint">· started it</span>{/if}
            {#if member.user_id === game.me.user_id}<span class="faint">· you</span>{/if}
          </li>
        {/each}
      </ul>
    </div>
    <Requests {live} requests={game.requests} />
    <div>
      <h3>Invite your friends</h3>
      <p class="muted">Send a link or an email. Anyone else with the game's address can ask to join. Up to six players.</p>
      <Invite {live} prominent />
    </div>
    {#if game.me.role === "owner"}
      <div class="start">
        <button class="primary" onclick={start} disabled={starting}>{starting ? "Starting…" : "Begin the adventure"}</button>
        <p class="faint">Players can still join after it starts.</p>
      </div>
    {:else}
      <p class="muted">Waiting for {owner?.name ?? "the host"} to begin.</p>
    {/if}
    {#if error}<p class="error">{error}</p>{/if}
  </div>
</div>

<style>
  .lobby { max-width: 600px; }
  .eyebrow { text-transform: uppercase; letter-spacing: 0.08em; font-size: 0.75rem; color: var(--accent); margin: 0; }
  .party { list-style: none; padding: 0; margin: 0; display: grid; gap: 0.35rem; }
  .party li { display: flex; align-items: center; gap: 0.5rem; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--faint); flex-shrink: 0; }
  .dot.on { background: var(--good); }
  .start { border-top: 1px solid var(--line); padding-top: 1rem; }
  .start p { margin: 0.5rem 0 0; font-size: 0.85rem; }
</style>
