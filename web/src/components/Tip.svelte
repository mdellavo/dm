<script lang="ts">
  // Something with a description that shows on hover, on keyboard focus, or on a
  // tap, and goes on Escape or a tap elsewhere. Without a description, just the thing.
  import type { Snippet } from "svelte";

  let { text, children }: { text: string | null | undefined; children: Snippet } = $props();
  let open = $state(false);
  let host: HTMLElement | undefined = $state();
  // Placed on the screen, not in the page, so lists that cut off long names don't
  // cut off the description too: above the thing if there's room, else below.
  let place = $state({ left: 0, top: 0, above: true });
  const id = `tip-${Math.random().toString(36).slice(2, 10)}`;
  const WIDTH = 260;

  function show() {
    if (!host) return;
    const box = host.getBoundingClientRect();
    const width = Math.min(WIDTH, innerWidth * 0.7);
    const above = box.top > 90;
    place = { left: Math.max(8, Math.min(box.left, innerWidth - width - 8)), top: above ? box.top - 6 : box.bottom + 6, above };
    open = true;
  }

  // A fixed bubble would drift from its thing as the page scrolls, so it closes.
  $effect(() => {
    if (!open) return;
    const close = () => (open = false);
    addEventListener("scroll", close, { capture: true, passive: true });
    return () => removeEventListener("scroll", close, { capture: true });
  });
</script>

{#if text}
  <button
    type="button"
    class="tip"
    aria-describedby={id}
    bind:this={host}
    onmouseenter={show}
    onmouseleave={() => (open = false)}
    onfocus={show}
    onblur={() => (open = false)}
    onclick={show}
    onkeydown={(event) => event.key === "Escape" && (open = false)}
  >
    {@render children()}
    <span class="bubble" class:open class:above={place.above} role="tooltip" {id} style:left="{place.left}px" style:top="{place.top}px">{text}</span>
  </button>
{:else}
  {@render children()}
{/if}

<style>
  /* Looks like the text it wraps, with a dotted underline to say there's more. */
  .tip {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: inherit;
    min-height: 0;
    padding: 0;
    border: 0;
    border-radius: 3px;
    background: none;
    color: inherit;
    font: inherit;
    text-align: inherit;
    cursor: help;
    text-decoration: underline dotted color-mix(in srgb, currentColor 45%, transparent);
    text-underline-offset: 3px;
  }
  .tip:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .bubble {
    position: fixed;
    z-index: 30;
    width: max-content;
    max-width: min(260px, 70vw);
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: rgb(20 20 24 / 0.97);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.45);
    color: var(--text);
    font: 400 0.82rem / 1.4 var(--sans);
    font-style: normal;
    text-align: left;
    text-decoration: none;
    white-space: normal;
    pointer-events: none;
    visibility: hidden;
    opacity: 0;
    transition: opacity 0.12s;
  }
  .bubble.above { transform: translateY(-100%); }
  .bubble.open { visibility: visible; opacity: 1; }
  @media (prefers-reduced-motion: reduce) { .bubble { transition: none; } }
</style>
