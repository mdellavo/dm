<script lang="ts">
  // A strip of a tileset's art: some ground with a party member, a monster, and a
  // chest on it, so tilesets can be compared at a glance.
  import { onMount } from "svelte";
  import { tileset, type TileRef, type Tileset } from "../lib/tileset";
  import Sprite from "./Sprite.svelte";

  let { id, scale = 2 }: { id: string; scale?: number } = $props();
  let tiles = $state<Tileset | null>(null);

  onMount(() => {
    tileset(id).then((loaded) => (tiles = loaded), () => {});
  });

  const cells = $derived.by(() => {
    if (!tiles) return [];
    const ground = (char: string, x: number) => tiles!.ground(char, x, 1);
    const looks = tiles.manifest.looks;
    const scene: [string, TileRef | undefined][] = [[".", undefined], [".", looks.knight], [",", looks.wizard], [",", undefined], [".", looks.wolf], ["T", undefined], ["_", looks.chest], ["#", undefined]];
    return scene.map(([char, look], x) => {
      const g = ground(char, x + 3);
      return { layers: g.layers, over: g.over, look, effect: g.effect };
    });
  });
</script>

<span class="strip" style:background={tiles?.background ?? "#111"} style:--size="{16 * scale}px" aria-hidden="true">
  {#if tiles}
    {#each cells as cell, index (index)}
      <span class="cell">
        {#each cell.layers as layer, layerIndex (layerIndex)}<span class="layer"><Sprite tiles={tiles} tile={layer} {scale} /></span>{/each}
        {#if cell.over}<span class="layer"><Sprite tiles={tiles} tile={cell.over} {scale} /></span>{/if}
        {#if cell.look}<span class="layer"><Sprite tiles={tiles} tile={cell.look} {scale} /></span>{/if}
      </span>
    {/each}
  {/if}
</span>

<style>
  .strip { display: inline-flex; border-radius: 6px; overflow: hidden; min-width: calc(var(--size) * 8); height: var(--size); }
  .cell { position: relative; width: var(--size); height: var(--size); flex-shrink: 0; }
  .layer { position: absolute; inset: 0; display: block; }
  .layer :global(.sprite) { display: block; }
</style>
