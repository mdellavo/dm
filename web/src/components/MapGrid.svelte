<script lang="ts">
  // A stand-in map drawn with CSS, until the WebGL one replaces it.
  import { remembered } from "../lib/fog";
  import { colour, markers, tile } from "../lib/look";
  import type { Entity, GameState } from "../lib/types";

  let { state, me }: { state: GameState; me: string } = $props();

  const marks = $derived(markers(state));
  const cells = $derived.by(() => {
    const at = new Map<string, Entity[]>();
    for (const entity of state.entities) {
      const key = `${entity.x},${entity.y}`;
      at.set(key, [...(at.get(key) ?? []), entity]);
    }
    const rows: { char: string; top: Entity | undefined; count: number; dim: boolean }[][] = [];
    for (let y = 0; y < state.height; y++) {
      const row = [];
      for (let x = 0; x < state.width; x++) {
        const here = at.get(`${x},${y}`) ?? [];
        // Living creatures show over items, places, and the fallen.
        const ranked = [...here].sort((a, b) => rank(b) - rank(a));
        row.push({ char: state.rows[y]?.[x] ?? " ", top: ranked[0], count: here.length, dim: remembered(state, x, y) });
      }
      rows.push(row);
    }
    return rows;
  });

  function rank(entity: Entity): number {
    const alive = entity.hp !== 0 ? 10 : 0;
    return alive + (entity.kind === "player" ? 3 : entity.kind === "monster" || entity.kind === "npc" ? 2 : 1);
  }

  function title(entities: Entity | undefined, char: string): string {
    return entities ? (entities.description ? `${entities.name}: ${entities.description}` : entities.name) : tile(char).name;
  }
</script>

<div class="map" style:--cols={state.width} role="img" aria-label="Map of the area">
  {#each cells as row, y (y)}
    {#each row as cell, x (x)}
      <div class="cell" class:dim={cell.dim} style:background={tile(cell.char).colour} title={title(cell.top, cell.char)}>
        {#if cell.top}
          <span
            class="token {cell.top.kind}"
            class:me={cell.top.id === me}
            class:down={cell.top.hp === 0}
            style:--token={colour(state, cell.top)}
          >{marks.get(cell.top.id)}</span>
          {#if cell.count > 1}<span class="more">+{cell.count - 1}</span>{/if}
        {:else if tile(cell.char).glyph}
          <span class="glyph">{tile(cell.char).glyph}</span>
        {/if}
      </div>
    {/each}
  {/each}
</div>

<style>
  /* Remembered, but out of sight now. */
  .cell.dim { filter: brightness(0.45) saturate(0.6); }
  .map {
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    gap: 1px;
    background: #0a0a0c;
    border-radius: 6px;
    overflow: hidden;
    container-type: inline-size;
  }
  .cell {
    aspect-ratio: 1;
    position: relative;
    display: grid;
    place-items: center;
    min-width: 0;
  }
  .glyph { color: rgb(255 255 255 / 0.28); font-size: clamp(8px, 2.6cqi, 18px); line-height: 1; }
  .token {
    width: 82%;
    height: 82%;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--token);
    color: #111;
    font-weight: 700;
    font-size: clamp(7px, 2.2cqi, 15px);
    line-height: 1;
    box-shadow: 0 0 0 1.5px rgb(0 0 0 / 0.55);
  }
  .token.item { border-radius: 3px; width: 64%; height: 64%; }
  .token.feature { border-radius: 2px; transform: rotate(45deg); width: 58%; height: 58%; }
  .token.feature { color: transparent; }
  .token.me { box-shadow: 0 0 0 2px #fff, 0 0 8px 2px rgb(255 255 255 / 0.4); }
  .token.down { filter: grayscale(1); opacity: 0.7; }
  .more { position: absolute; right: 1px; bottom: 0; font-size: clamp(6px, 1.5cqi, 10px); color: #fff; text-shadow: 0 0 2px #000; }
</style>
