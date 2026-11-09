<script lang="ts">
  import { patch } from "../lib/api";
  import { session } from "../lib/session.svelte";
  import type { User } from "../lib/types";

  let name = $state("");
  let error = $state<string | null>(null);
  let saving = $state(false);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    saving = true;
    try {
      session.user = await patch<User>("/me", { display_name: name });
    } catch (e) {
      error = (e as Error).message;
    } finally {
      saving = false;
    }
  }
</script>

<div class="page narrow">
  <form class="card stack" onsubmit={save}>
    <h2>What should the party call you?</h2>
    <p class="muted">This is the name the DM and other players see. Your email stays private.</p>
    <div>
      <label for="name">Display name</label>
      <input id="name" bind:value={name} maxlength="40" autocomplete="nickname" required />
    </div>
    {#if error}<p class="error">{error}</p>{/if}
    <button class="primary" disabled={saving || !name.trim()}>Continue</button>
  </form>
</div>
