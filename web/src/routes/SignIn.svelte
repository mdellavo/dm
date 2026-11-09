<script lang="ts">
  import { post } from "../lib/api";
  import { router } from "../lib/router.svelte";
  import { rememberNext, session, takeNext } from "../lib/session.svelte";
  import type { User } from "../lib/types";

  let email = $state("");
  let code = $state("");
  let sent = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function send(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = null;
    try {
      rememberNext(location.pathname + location.search);
      await post("/auth/login", { email });
      sent = true;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  async function verify(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = null;
    try {
      session.user = await post<User>("/auth/verify", { email, code: code.replace(/\D/g, "") });
      const next = takeNext();
      if (next && next !== location.pathname + location.search) router.navigate(next, { replace: true });
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }
</script>

<div class="page narrow">
  <div class="card stack">
    <h1>Gather your party</h1>
    <p class="muted">A tabletop adventure for friends, with Claude as your Dungeon Master.</p>
    {#if !sent}
      <form class="stack" onsubmit={send}>
        <div>
          <label for="email">Email</label>
          <input id="email" type="email" bind:value={email} autocomplete="email" required />
        </div>
        {#if error}<p class="error">{error}</p>{/if}
        <button class="primary" disabled={busy}>Email me a sign-in link</button>
      </form>
    {:else}
      <form class="stack" onsubmit={verify}>
        <p>We sent a link and a code to <strong>{email}</strong>. Open the link, or type the code here.</p>
        <div>
          <label for="code">Six-digit code</label>
          <input id="code" bind:value={code} inputmode="numeric" autocomplete="one-time-code" maxlength="7" required />
        </div>
        {#if error}<p class="error">{error}</p>{/if}
        <div class="row">
          <button class="primary" disabled={busy || code.replace(/\D/g, "").length !== 6}>Sign in</button>
          <button type="button" class="quiet" onclick={() => ((sent = false), (code = ""))}>Use another email</button>
        </div>
      </form>
    {/if}
  </div>
</div>
