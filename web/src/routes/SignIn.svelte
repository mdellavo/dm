<script lang="ts">
  import { onMount } from "svelte";
  import { get, post } from "../lib/api";
  import { router } from "../lib/router.svelte";
  import { rememberNext, session, takeNext } from "../lib/session.svelte";
  import type { User } from "../lib/types";

  let email = $state("");
  let code = $state("");
  let sent = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let google = $state(false);

  onMount(() => {
    get<{ google: boolean }>("/auth/methods")
      .then((methods) => (google = methods.google))
      .catch(() => {});
  });

  // Google sends the browser back to the server, which comes back here: to the
  // same page, signed in.
  const withGoogle = $derived(`/api/auth/google?next=${encodeURIComponent(location.pathname + location.search)}`);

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
      {#if google}
        <a class="google" href={withGoogle}>
          <svg viewBox="0 0 48 48" width="18" height="18" aria-hidden="true">
            <path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z" />
            <path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z" />
            <path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z" />
            <path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z" />
          </svg>
          Continue with Google
        </a>
        <p class="or muted"><span>or</span></p>
      {/if}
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

<style>
  .google {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.6em;
    padding: 0.55em 1em;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--text);
    font-weight: 600;
    text-decoration: none;
  }
  .google:hover {
    border-color: var(--muted);
  }
  .google:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .or {
    display: flex;
    align-items: center;
    gap: 0.75em;
    margin: 0.35rem 0;
    font-size: 0.85rem;
  }
  .or::before,
  .or::after {
    content: "";
    flex: 1;
    border-top: 1px solid var(--line);
  }
</style>
