<script lang="ts">
  // A notice from the people who run the server, shown at once to everyone with a
  // game open: one game by its slug, or every game being played (before
  // maintenance, say).
  import { post } from "../lib/api";

  const MAX = 300;
  let text = $state("");
  let slug = $state("");
  let sending = $state(false);
  let said = $state<string | null>(null);
  let error = $state<string | null>(null);

  async function send(event: SubmitEvent) {
    event.preventDefault();
    sending = true;
    said = null;
    error = null;
    try {
      const body: { text: string; slug?: string } = { text: text.trim() };
      if (slug.trim()) body.slug = slug.trim();
      const answer = await post<{ games: number }>("/admin/announce", body);
      said = `Shown in ${answer.games} ${answer.games === 1 ? "game" : "games"}.`;
      text = "";
    } catch (e) {
      error = (e as Error).message;
    } finally {
      sending = false;
    }
  }
</script>

<section class="card stack">
  <h2>Announce</h2>
  <form class="stack" onsubmit={send}>
    <textarea rows="2" maxlength={MAX} bind:value={text} placeholder="The server restarts in five minutes. Your game will pick up where it left off." aria-label="Announcement"></textarea>
    <div class="row">
      <input bind:value={slug} placeholder="One game's slug, or blank for every game being played" aria-label="Game" />
      <button class="primary" disabled={sending || !text.trim()}>{sending ? "Sending…" : "Announce"}</button>
    </div>
  </form>
  {#if said}<p class="said small">{said}</p>{/if}
  {#if error}<p class="error small">{error}</p>{/if}
</section>

<style>
  h2 { margin: 0; font-size: 1.1rem; }
  textarea { width: 100%; }
  .row { display: flex; gap: 0.6rem; flex-wrap: wrap; }
  .row input { flex: 1 1 16rem; min-width: 0; }
  .small { font-size: 0.82rem; margin: 0; }
  .said { color: var(--good); }
  @media (pointer: coarse) { input, textarea { font-size: 16px; } }
</style>
