<script lang="ts">
  // A button for something that can't easily be undone: the first press asks, on the
  // page itself, and only "Yes" does it. (A browser confirm() blocks the page.)
  let {
    label,
    question,
    yes = "Yes",
    danger = true,
    onconfirm,
  }: { label: string; question: string; yes?: string; danger?: boolean; onconfirm: () => Promise<void> | void } = $props();

  let asking = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function confirm() {
    busy = true;
    error = null;
    try {
      await onconfirm();
      asking = false;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }
</script>

<span class="confirm">
  {#if asking}
    <span class="question">{question}</span>
    <button type="button" class={{ danger }} disabled={busy} onclick={confirm}>{busy ? "…" : yes}</button>
    <button type="button" class="quiet" disabled={busy} onclick={() => (asking = false)}>Cancel</button>
  {:else}
    <button type="button" class={{ 'danger-outline': danger }} onclick={() => ((asking = true), (error = null))}>{label}</button>
  {/if}
  {#if error}<span class="error">{error}</span>{/if}
</span>

<style>
  .confirm { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; }
  .question { font-size: 0.85rem; color: var(--text); }
  button { min-height: 0; padding: 0.3rem 0.7rem; font-size: 0.85rem; }
  .danger { background: var(--danger); border-color: var(--danger); color: #fff; }
  .danger-outline { border-color: color-mix(in srgb, var(--danger) 60%, var(--line)); color: var(--danger); }
  .error { font-size: 0.8rem; color: var(--danger); }
</style>
