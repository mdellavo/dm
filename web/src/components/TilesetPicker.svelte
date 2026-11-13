<script lang="ts">
  // Choosing how the map is drawn: a preview of each tileset to pick from.
  import { onMount } from "svelte";
  import { tilesets, type TilesetInfo } from "../lib/tileset";
  import TilesetPreview from "./TilesetPreview.svelte";

  let { value = $bindable(), note }: { value: string; note?: string } = $props();
  let options = $state<TilesetInfo[]>([]);

  onMount(() => {
    tilesets().then((index) => (options = index.tilesets), () => {});
  });
</script>

<div class="picker" role="radiogroup" aria-label="Tileset">
  {#each options as option (option.id)}
    <label class="option" class:chosen={value === option.id}>
      <input type="radio" name="tileset" value={option.id} bind:group={value} />
      <span class="name">{option.name}</span>
      <TilesetPreview id={option.id} />
    </label>
  {/each}
  {#if note}<p class="faint note">{note}</p>{/if}
</div>

<style>
  .picker { display: grid; gap: 0.5rem; }
  .option {
    display: flex; align-items: center; justify-content: space-between; gap: 0.75rem; flex-wrap: wrap;
    border: 1px solid var(--line); border-radius: 8px; padding: 0.5rem 0.75rem; cursor: pointer; margin: 0; color: var(--text); font-size: 0.95rem;
    /* Holds its hidden radio button, which would otherwise widen the page. */
    position: relative;
  }
  .option.chosen { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 8%, transparent); }
  .option input { position: absolute; opacity: 0; pointer-events: none; }
  .option:focus-within { outline: 2px solid var(--accent); outline-offset: 1px; }
  .name { font-weight: 600; }
  .note { font-size: 0.8rem; margin: 0; }
</style>
