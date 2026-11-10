<script lang="ts">
  import { onMount } from "svelte";
  import { post } from "../lib/api";
  import { link, router } from "../lib/router.svelte";
  import { session, takeNext } from "../lib/session.svelte";
  import type { User } from "../lib/types";

  // `error` is set when a Google sign-in comes back here having failed.
  let { token, error: failed }: { token: string | null; error: string | null } = $props();
  let error = $state<string | null>(null);

  // The link is used here, by a POST, so a mail scanner that only fetches the
  // page doesn't use it up.
  onMount(async () => {
    if (failed) {
      error = failed;
      return;
    }
    if (!token) {
      error = "This sign-in link is missing its token.";
      return;
    }
    try {
      session.user = await post<User>("/auth/verify", { token });
      router.navigate(takeNext() ?? "/", { replace: true });
    } catch (e) {
      error = (e as Error).message;
    }
  });
</script>

<div class="page narrow card">
  {#if error}
    <h2>Couldn't sign in</h2>
    <p class="error">{error}</p>
    <p><a href="/" onclick={link}>Try signing in again</a></p>
  {:else}
    <p class="muted">Signing you in…</p>
  {/if}
</div>
