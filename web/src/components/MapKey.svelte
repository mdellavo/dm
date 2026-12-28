<script lang="ts">
  import { colour, markers, tile } from "../lib/look";
  import type { Tileset } from "../lib/tileset";
  import type { GameState } from "../lib/types";
  import Sprite from "./Sprite.svelte";
  import Tip from "./Tip.svelte";

  let { state, tiles }: { state: GameState; tiles: Tileset | null } = $props();

  /// A sample of a kind of ground: its tile, or what stands on it, like a tree or
  /// an isometric wall.
  function groundTile(char: string) {
    if (!tiles) return null;
    const ground = tiles.ground(char, 3, 2);
    return ground.block ?? ground.over ?? (ground.effect ? null : ground.layers[ground.layers.length - 1]) ?? null;
  }

  const marks = $derived(markers(state));
  const ground = $derived([...new Set(state.rows.join(""))].filter((char) => char !== " ").map((char) => ({ char, ...tile(char) })));
  const groups = $derived(
    [
      { title: "Party", kinds: ["player"] },
      { title: "Creatures", kinds: ["monster", "npc"] },
      { title: "Items and places", kinds: ["item", "feature"] },
    ]
      .map((group) => ({ ...group, entities: state.entities.filter((entity) => group.kinds.includes(entity.kind)) }))
      .filter((group) => group.entities.length > 0),
  );
</script>

<div class="key">
  {#each groups as group (group.title)}
    <div>
      <h3>{group.title}</h3>
      <ul>
        {#each group.entities as entity (entity.id)}
          {const look = $derived(tiles?.lookOf(state, entity))}
          <li class={{ down: entity.hp === 0 }}>
            {#if tiles && look}
              <span class="drawn"><Sprite {tiles} tile={look} scale={1.25} grey={entity.hp === 0} /></span>
            {:else}
              <span class="swatch {entity.kind}" style:--token={colour(state, entity)}>{entity.kind === "feature" ? "" : marks.get(entity.id)}</span>
            {/if}
            {#if look && entity.kind !== "player" && entity.kind !== "feature" && entity.kind !== "item"}<span class="mark" style:background={colour(state, entity)}>{marks.get(entity.id)}</span>{/if}
            <span class="name"><Tip text={entity.description}>{entity.name}</Tip></span>
            {#if entity.hp !== undefined && entity.kind !== "player"}
              <span class="faint hp">{entity.hp === 0 ? "fallen" : `${entity.hp}/${entity.max_hp ?? entity.hp}`}</span>
            {/if}
          </li>
        {/each}
      </ul>
    </div>
  {/each}
  <div>
    <h3>Ground</h3>
    <ul class="ground">
      {#each ground as cell (cell.char)}
        {const sample = $derived(groundTile(cell.char))}
        <li>
          {#if tiles && sample}<span class="drawn"><Sprite {tiles} tile={sample} scale={1.25} /></span>
          {:else}<span class="swatch tile" style:background={cell.colour}>{cell.glyph ?? ""}</span>{/if}
          {cell.name}
        </li>
      {/each}
    </ul>
  </div>
</div>

<style>
  .key { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 0.75rem 1rem; margin-top: 0.75rem; font-size: 0.85rem; }
  h3 { font-family: var(--sans); font-size: 0.72rem; text-transform: uppercase; letter-spacing: 0.08em; color: var(--faint); margin: 0 0 0.35rem; }
  ul { list-style: none; padding: 0; margin: 0; display: grid; gap: 0.25rem; }
  li { display: flex; align-items: center; gap: 0.45rem; min-width: 0; }
  li.down { opacity: 0.55; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hp { margin-left: auto; font-variant-numeric: tabular-nums; }
  .swatch {
    flex-shrink: 0; width: 18px; height: 18px; border-radius: 50%; display: grid; place-items: center;
    background: var(--token); color: #111; font-size: 0.6rem; font-weight: 700;
  }
  .swatch.item { border-radius: 3px; }
  .swatch.feature { border-radius: 2px; transform: rotate(45deg) scale(0.8); }
  .swatch.tile { border-radius: 3px; color: rgb(255 255 255 / 0.5); font-size: 0.7rem; }
  .drawn { width: 20px; height: 20px; display: grid; place-items: center; flex-shrink: 0; }
  .mark { border-radius: 99px; padding: 0 0.35em; font-size: 0.65rem; font-weight: 700; color: #111; flex-shrink: 0; }
</style>
