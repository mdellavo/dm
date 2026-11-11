<script lang="ts">
  // Ready-made actions for this round, so playing on a phone takes a tap or two
  // rather than a paragraph. A row of the likeliest sits above the action box, and
  // ⚡ (or Ctrl/⌘+K) opens all of them, grouped and searchable. Picking one adds it
  // to the action box to send or change; nothing is sent from here.
  import { commands, filter, GROUPS, type Command, type Group } from "../lib/commands";
  import { touch } from "../lib/device";
  import type { GameView } from "../lib/types";

  let { game, onpick }: { game: GameView; onpick: (text: string) => void } = $props();
  /// The row above the box: what the DM suggested, then what's nearest.
  const QUICK = 4;
  // ⌘K on a Mac, where Ctrl+K deletes to the end of the line; Ctrl+K elsewhere.
  const mac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.userAgent);
  const SHORTCUT = mac ? "⌘K" : "Ctrl+K";

  let open = $state(false);
  let query = $state("");
  let active = $state(0);
  let search: HTMLInputElement | undefined = $state();
  let list: HTMLElement | undefined = $state();

  const all = $derived(commands(game));
  const quick = $derived(all.filter((command) => command.group === "dm" || command.group === "near").slice(0, QUICK));
  const shown = $derived(filter(all, query));
  const groups = $derived(
    (Object.keys(GROUPS) as Group[]).map((group) => ({ group, items: shown.filter((command) => command.group === group) })).filter(({ items }) => items.length),
  );

  function show() {
    open = true;
    query = "";
    active = 0;
    // On a phone the keyboard would cover half the list; tapping is the point there.
    if (!touch) queueMicrotask(() => search?.focus());
  }

  function close() {
    open = false;
  }

  function pick(command: Command) {
    onpick(command.text);
    close();
  }

  // The shortcut opens and closes it from anywhere in the game.
  $effect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if ((mac ? event.metaKey : event.ctrlKey) && !event.altKey && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (open) close();
        else show();
      }
    };
    addEventListener("keydown", shortcut);
    return () => removeEventListener("keydown", shortcut);
  });

  $effect(() => {
    void query;
    active = 0;
  });

  function keydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      close();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!shown.length) return;
      active = (active + (event.key === "ArrowDown" ? 1 : shown.length - 1)) % shown.length;
      queueMicrotask(() => list?.querySelector(".active")?.scrollIntoView({ block: "nearest" }));
    } else if (event.key === "Enter" && !event.isComposing) {
      event.preventDefault();
      const command = shown[active];
      if (command) pick(command);
    }
  }
</script>

<div class="quick" role="group" aria-label="Quick actions">
  <button type="button" class="chip more" aria-haspopup="dialog" aria-expanded={open} onclick={() => (open ? close() : show())} title="All actions ({SHORTCUT})">
    <span aria-hidden="true">⚡</span> Actions
  </button>
  {#each quick as command (command.text)}
    <button type="button" class="chip" class:dm={command.group === "dm"} title={command.hint ?? command.text} onclick={() => onpick(command.text)}>
      <span aria-hidden="true">{command.icon}</span> {command.text}
    </button>
  {/each}
</div>

{#if open}
  <!-- The backdrop closes it; keyboard users have Escape. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={close}></div>
  <div class="palette" role="dialog" aria-label="Actions" tabindex="-1" onkeydown={keydown}>
    <div class="search">
      <input
        bind:this={search}
        bind:value={query}
        type="search"
        placeholder="Find an action…"
        aria-label="Find an action"
        aria-controls="palette-list"
        aria-activedescendant={shown[active] ? `command-${active}` : undefined}
        autocomplete="off"
      />
      <button type="button" class="quiet" aria-label="Close" onclick={close}>✕</button>
    </div>
    <div class="list" id="palette-list" role="listbox" bind:this={list}>
      {#each groups as { group, items } (group)}
        <p class="heading">{GROUPS[group]}</p>
        {#each items as command (command.text)}
          {@const index = shown.indexOf(command)}
          <button
            type="button"
            role="option"
            id="command-{index}"
            aria-selected={index === active}
            class="item"
            class:active={index === active}
            onpointermove={() => (active = index)}
            onclick={() => pick(command)}
          >
            <span class="icon" aria-hidden="true">{command.icon}</span>
            <span class="text">{command.text}{#if command.hint}<span class="hint">{command.hint}</span>{/if}</span>
          </button>
        {/each}
      {:else}
        <p class="none">Nothing like that here. Write it in the box instead.</p>
      {/each}
    </div>
    <p class="foot faint">Picking one adds it to your action, to change or send.</p>
  </div>
{/if}

<style>
  .quick { display: flex; gap: 0.4rem; overflow-x: auto; scrollbar-width: none; margin: 0 0 0.55rem; padding-bottom: 1px; }
  .quick::-webkit-scrollbar { display: none; }
  .chip {
    flex: none;
    min-height: 0;
    padding: 0.3em 0.75em;
    border-radius: 99px;
    font-size: 0.82rem;
    white-space: nowrap;
    max-width: 16rem;
    overflow: hidden;
    text-overflow: ellipsis;
    background: var(--surface-2);
    border: 1px solid var(--line);
    color: var(--text);
  }
  .chip.dm { border-color: color-mix(in srgb, var(--accent) 55%, var(--line)); }
  .chip.more { color: var(--accent); font-weight: 600; position: sticky; left: 0; z-index: 1; box-shadow: 6px 0 8px var(--surface); }
  .backdrop { position: fixed; inset: 0; z-index: 29; background: rgb(0 0 0 / 0.35); }
  .palette {
    position: fixed;
    z-index: 30;
    left: 50%;
    top: 12vh;
    transform: translateX(-50%);
    width: min(560px, calc(100vw - 32px));
    max-height: 70dvh;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: 0 20px 60px rgb(0 0 0 / 0.6);
    overflow: hidden;
  }
  .search { display: flex; gap: 0.4rem; align-items: center; padding: 0.6rem; border-bottom: 1px solid var(--line); }
  .search input { flex: 1; }
  .search button { min-height: 0; padding: 0 0.4rem; }
  .list { overflow-y: auto; padding: 0.3rem; overscroll-behavior: contain; }
  .heading { margin: 0.6rem 0.6rem 0.25rem; font-size: 0.72rem; text-transform: uppercase; letter-spacing: 0.08em; color: var(--accent); }
  .item { display: flex; gap: 0.6rem; align-items: flex-start; width: 100%; text-align: left; border: 0; background: none; padding: 0.55em 0.6em; border-radius: 6px; min-height: 0; }
  .item.active { background: var(--surface-2); }
  .icon { width: 1.4em; flex: none; text-align: center; }
  .text { display: grid; gap: 0.1rem; min-width: 0; }
  .hint { font-size: 0.78rem; color: var(--faint); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .none { margin: 1rem; color: var(--muted); font-size: 0.9rem; }
  .foot { margin: 0; padding: 0.45rem 0.8rem; border-top: 1px solid var(--line); font-size: 0.75rem; }
  /* On a phone, a sheet along the bottom with room for a thumb. */
  @media (max-width: 600px) {
    .palette { top: auto; bottom: 0; left: 0; right: 0; transform: none; width: auto; max-height: 75dvh; border-radius: var(--radius) var(--radius) 0 0; padding-bottom: env(safe-area-inset-bottom); }
    .item { padding: 0.75em 0.6em; }
  }
  @media (pointer: coarse) { .search input { font-size: 16px; } }
</style>
