<script lang="ts">
  // A small picture of a carried item: its 3D model, once the map has drawn one
  // (`portraits`, under "item:" and its look), or the tileset's sprite, or nothing
  // for an item with no look.
  import { portraits } from "../lib/portraits.svelte";
  import { itemLook, type Tileset } from "../lib/tileset";
  import Sprite from "./Sprite.svelte";

  let { item, tiles, size = 20 }: { item: string; tiles: Tileset | null; size?: number } = $props();
  const look = $derived(itemLook(item));
  const model = $derived(look ? portraits[`item:${look}`] : undefined);
  const tile = $derived((tiles && look && tiles.manifest.looks[look]) || null);
</script>

{#if model}
  <img class="icon" src={model} alt="" width={size} height={size} />
{:else if tiles && tile}
  <Sprite {tiles} {tile} scale={size >= 28 ? 2 : 1} />
{/if}

<style>
  .icon { display: inline-block; flex: none; object-fit: contain; filter: drop-shadow(0 1px 1px rgb(0 0 0 / 0.6)); }
</style>
