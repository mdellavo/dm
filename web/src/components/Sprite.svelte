<script lang="ts">
  // One tile as an HTML element, for the party cards and the key.
  import type { TileRef, Tileset } from "../lib/tileset";

  let { tiles, tile, scale = 2, index, grey = false, label }: { tiles: Tileset; tile: TileRef; scale?: number; index?: number; grey?: boolean; label?: string } = $props();
</script>

<span class={['sprite', { grey }]} style={tiles.sprite(tile, scale, index)} role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : "true"}></span>

<style>
  .sprite { display: inline-block; flex-shrink: 0; background-repeat: no-repeat; }
  .grey { filter: grayscale(1) brightness(0.7); }
</style>
