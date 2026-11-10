<script lang="ts">
  // The WebGL map, with HTML on top for what's better as text: letters on tokens,
  // labels on creatures, and a tooltip for whatever the pointer is over.
  import { onDestroy, onMount } from "svelte";
  import { colour, markers, tile } from "../lib/look";
  import { MapRenderer, TWEEN_MS } from "../lib/map/renderer";
  import type { Tileset } from "../lib/tileset";
  import type { Entity, GameState } from "../lib/types";
  import MapGrid from "./MapGrid.svelte";

  let { state: world, me, tiles }: { state: GameState; me: string; tiles: Tileset } = $props();

  let canvas: HTMLCanvasElement | undefined = $state();
  let renderer: MapRenderer | null = null;
  let failed = $state(false);
  let hover = $state<{ x: number; y: number; left: number; top: number } | null>(null);
  // On a touch screen there's no hovering: a tap marks a tile, and what's there is
  // shown under the map until the same tile is tapped again.
  let picked = $state<{ x: number; y: number } | null>(null);
  const observers: { disconnect(): void }[] = [];

  onMount(() => {
    if (!canvas) return;
    try {
      renderer = new MapRenderer(canvas, tiles);
    } catch (error) {
      console.warn("Falling back to the plain map:", error);
      failed = true;
      return;
    }
    renderer.update(world, me);
    const resize = new ResizeObserver(() => renderer?.update(world, me));
    resize.observe(canvas);
    const onScreen = new IntersectionObserver(([entry]) => {
      if (renderer && entry) renderer.visible = entry.isIntersecting;
    });
    onScreen.observe(canvas);
    observers.push(resize, onScreen);
    canvas.addEventListener("webglcontextlost", (event) => event.preventDefault());
    canvas.addEventListener("webglcontextrestored", () => renderer?.restore());
  });

  onDestroy(() => {
    observers.forEach((observer) => observer.disconnect());
    renderer?.destroy();
  });

  $effect(() => {
    renderer?.update(world, me);
  });

  const marks = $derived(markers(world));

  /// Labels for everything that isn't a place: a letter on a token, or a badge on a
  /// creature's sprite so it matches the key.
  const labels = $derived(
    world.entities
      .filter((entity) => entity.kind !== "feature")
      .map((entity) => {
        const look = tiles.lookOf(world, entity);
        const living = entity.kind === "monster" || entity.kind === "npc";
        return { entity, token: !look, badge: !!look && living };
      })
      .filter((label) => label.token || label.badge),
  );

  /// What's on a tile, and its ground.
  function at(spot: { x: number; y: number }) {
    const here = world.entities.filter((entity) => entity.x === spot.x && entity.y === spot.y);
    return { here, ground: tile(world.rows[spot.y]?.[spot.x] ?? " ").name };
  }
  const hovered = $derived(hover ? at(hover) : null);
  const pickedHere = $derived(picked ? at(picked) : null);

  /// The tile under the pointer, or null off the map.
  function tileAt(event: PointerEvent) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const x = Math.floor(((event.clientX - box.left) / box.width) * world.width);
    const y = Math.floor(((event.clientY - box.top) / box.height) * world.height);
    if (x < 0 || y < 0 || x >= world.width || y >= world.height) return null;
    return { x, y, left: event.clientX - box.left, top: event.clientY - box.top };
  }

  function point(event: PointerEvent) {
    if (event.pointerType === "mouse") hover = tileAt(event);
  }

  function press(event: PointerEvent) {
    if (event.pointerType === "mouse") {
      hover = tileAt(event);
      return;
    }
    const spot = tileAt(event);
    picked = spot && !(picked && picked.x === spot.x && picked.y === spot.y) ? { x: spot.x, y: spot.y } : null;
  }

  function describe(entity: Entity): string {
    const hp = entity.hp === undefined ? "" : entity.hp === 0 ? " · fallen" : ` · ${entity.hp}/${entity.max_hp ?? entity.hp} hp`;
    return `${entity.name}${hp}`;
  }
</script>

{#if failed}
  <MapGrid state={world} {me} />
{:else}
  <div
    class="map"
    style:aspect-ratio="{world.width} / {world.height}"
    style:background={tiles.background}
    style:--tween="{TWEEN_MS}ms"
    role="img"
    aria-label="Map of the area"
    onpointermove={point}
    onpointerdown={press}
    onpointerleave={() => (hover = null)}
  >
    <canvas bind:this={canvas}></canvas>
    {#each labels as { entity, token } (entity.id)}
      <span
        class="spot"
        style:left="{(entity.x / world.width) * 100}%"
        style:top="{(entity.y / world.height) * 100}%"
        style:width="{100 / world.width}%"
        style:height="{100 / world.height}%"
      >
        {#if token}
          <span class="letter" class:down={entity.hp === 0}>{marks.get(entity.id)}</span>
        {:else}
          <span class="badge" style:background={colour(world, entity)}>{marks.get(entity.id)}</span>
        {/if}
      </span>
    {/each}
    {#if picked}
      <span
        class="picked"
        style:left="{(picked.x / world.width) * 100}%"
        style:top="{(picked.y / world.height) * 100}%"
        style:width="{100 / world.width}%"
        style:height="{100 / world.height}%"
      ></span>
    {/if}
    {#if hover && hovered && (hovered.here.length || hovered.ground)}
      <div class="tip" class:left={hover.left > 220} style:left="{hover.left}px" style:top="{hover.top}px">
        {#each hovered.here as entity (entity.id)}
          <div class:you={entity.id === me}>{describe(entity)}{entity.id === me ? " (you)" : ""}</div>
        {/each}
        <div class="ground">{hovered.ground}</div>
      </div>
    {/if}
  </div>
  {#if pickedHere}
    <div class="inspect" aria-live="polite">
      {#each pickedHere.here as entity (entity.id)}
        <span class:you={entity.id === me}>{describe(entity)}{entity.id === me ? " (you)" : ""}</span>
      {/each}
      <span class="ground">{pickedHere.ground}</span>
    </div>
  {:else}
    <p class="hint">Tap the map to see what's there.</p>
  {/if}
{/if}

<style>
  .map {
    position: relative;
    width: 100%;
    border-radius: 6px;
    overflow: hidden;
    background: #0e0e10;
    container-type: inline-size;
    touch-action: manipulation;
  }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; image-rendering: pixelated; }
  .spot {
    position: absolute;
    pointer-events: none;
    transition: left var(--tween) ease-in-out, top var(--tween) ease-in-out;
  }
  .letter {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font: 700 clamp(7px, 2.1cqi, 15px) / 1 var(--sans);
    color: #111;
  }
  .letter.down { color: #333; }
  .badge {
    position: absolute;
    right: -6%;
    bottom: -4%;
    min-width: 46%;
    padding: 0 3%;
    border-radius: 99px;
    font: 700 clamp(6px, 1.45cqi, 11px) / 1.35 var(--sans);
    color: #111;
    text-align: center;
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.6);
  }
  .tip {
    position: absolute;
    transform: translate(12px, 12px);
    background: rgb(20 20 24 / 0.94);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 0.35rem 0.55rem;
    font-size: 0.8rem;
    pointer-events: none;
    white-space: nowrap;
    z-index: 2;
  }
  .tip.left { transform: translate(calc(-100% - 12px), 12px); }
  .tip .you { color: var(--accent); }
  .tip .ground { color: var(--muted); font-size: 0.75rem; }
  .picked { position: absolute; box-shadow: 0 0 0 2px var(--accent), 0 0 10px var(--accent); border-radius: 3px; pointer-events: none; }
  .inspect { display: flex; flex-wrap: wrap; gap: 0.25rem 0.75rem; margin-top: 0.5rem; font-size: 0.85rem; }
  .inspect .you { color: var(--accent); }
  .inspect .ground { color: var(--muted); }
  /* The hint is only for touch screens, where there's no hovering. */
  .hint { display: none; margin: 0.5rem 0 0; font-size: 0.8rem; color: var(--faint); }
  @media (pointer: coarse) { .hint { display: block; } }
  @media (prefers-reduced-motion: reduce) { .spot { transition: none; } }
</style>
