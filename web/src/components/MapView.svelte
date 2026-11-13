<script lang="ts">
  // The WebGL map, with HTML on top for what's better as text: letters on tokens,
  // labels on creatures, and a tooltip for whatever the pointer is over. It zooms:
  // pinch or double-tap on a phone, a trackpad pinch or double-click on a computer,
  // or the + and − buttons, and a zoomed map drags around. What a round did floats
  // up from where it happened: damage, healing, levels, and conditions.
  import { onDestroy, onMount, untrack } from "svelte";
  import { happenings, type Happening } from "../lib/map/happenings";
  import { colour, markers, tile } from "../lib/look";
  import { MapRenderer, TWEEN_MS } from "../lib/map/renderer";
  import { projection, type Box } from "../lib/map/projection";
  import { MAX_ZOOM, WHOLE, centreOn, panBy, shows, pointAt, zoomAt, type View } from "../lib/map/view";
  import { showIn3d } from "../lib/map/mode.svelte";
  import type { Tileset } from "../lib/tileset";
  import type { Entity, GameState } from "../lib/types";
  import MapGrid from "./MapGrid.svelte";

  let { state: world, me, tiles, tone = null }: { state: GameState; me: string; tiles: Tileset; tone?: string | null } = $props();

  let canvas: HTMLCanvasElement | undefined = $state();
  let box: HTMLElement | undefined = $state();
  let renderer: MapRenderer | null = null;
  let failed = $state(false);
  let hover = $state<{ x: number; y: number; left: number; top: number } | null>(null);
  // On a touch screen there's no hovering: a tap marks a tile, and what's there is
  // shown under the map until the same tile is tapped again.
  let picked = $state<{ x: number; y: number } | null>(null);
  let view = $state<View>(WHOLE);
  // Where squares are drawn: as squares, or as diamonds for an isometric tileset.
  // The view, the zoom and everything laid over the map work in its units.
  const drawing = $derived(projection(tiles.manifest, world.width, world.height));
  const size = $derived({ width: drawing.width, height: drawing.height });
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
    renderer.update(world, me, tone);
    draw(view);
    const resize = new ResizeObserver(() => renderer?.update(world, me, tone));
    resize.observe(canvas);
    const onScreen = new IntersectionObserver(([entry]) => {
      if (renderer && entry) renderer.visible = entry.isIntersecting;
    });
    onScreen.observe(canvas);
    observers.push(resize, onScreen);
    canvas.addEventListener("webglcontextlost", (event) => event.preventDefault());
    canvas.addEventListener("webglcontextrestored", () => renderer?.restore());
    // Not passive, so a trackpad pinch zooms the map rather than the page.
    box?.addEventListener("wheel", wheel, { passive: false });
    return () => box?.removeEventListener("wheel", wheel);
  });

  onDestroy(() => {
    observers.forEach((observer) => observer.disconnect());
    renderer?.destroy();
  });

  $effect(() => {
    renderer?.update(world, me, tone);
  });

  // Words floating up from the squares where things happened, for a moment.
  const FLOAT_MS = 1600;
  let floats = $state<{ key: number; x: number; y: number; lift: number; text: string; kind: Happening["kind"] }[]>([]);
  let floated = 0;
  let previous: GameState | null = null;
  $effect(() => {
    const now = world;
    const before = untrack(() => previous);
    previous = now;
    const added = happenings(before, now).flatMap((happening) => {
      const text = happening.kind === "hurt" ? `−${happening.amount}` : happening.kind === "healed" ? `+${happening.amount}` : happening.kind === "levelled" ? `Level ${happening.level}!` : happening.kind === "condition" ? happening.condition : null;
      return text ? [{ key: ++floated, x: happening.entity.x, y: happening.entity.y, lift: 0, text, kind: happening.kind }] : [];
    });
    if (!added.length) return;
    // Several on one square stack upwards instead of covering each other.
    const stacked = added.map((float, index) => ({ ...float, lift: added.slice(0, index).filter((other) => other.x === float.x && other.y === float.y).length }));
    floats = [...untrack(() => floats), ...stacked];
    const keys = new Set(stacked.map((float) => float.key));
    setTimeout(() => (floats = floats.filter((float) => !keys.has(float.key))), FLOAT_MS);
  });

  function draw(view: View) {
    renderer?.setView(view.zoom === 1 ? null : { x: view.x, y: view.y, width: size.width / view.zoom, height: size.height / view.zoom });
  }
  $effect(() => draw(view));

  // A new area starts out whole. Zoomed in, the view follows your character when
  // they move out of it.
  let area = "";
  $effect(() => {
    const key = `${world.width}x${world.height}:${world.rows.join("")}`;
    if (area && key !== area) view = WHOLE;
    area = key;
    const mine = world.entities.find((entity) => entity.id === me);
    const current = untrack(() => view);
    if (mine && current.zoom > 1 && !shows(current, spot(mine), size)) view = centreOn(current, spot(mine), size);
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

  /// Where something on the map is drawn: its square top-down, or isometric, the box
  /// its sprite stands in.
  function spot(entity: Entity): Box {
    if (!drawing.iso) return drawing.square(entity.x, entity.y);
    const look = tiles.lookOf(world, entity);
    const sheet = look ? tiles.manifest.sheets[look.sheet] : undefined;
    if (!look || !sheet) return drawing.standing(entity.x, entity.y);
    const { w, h } = tiles.tileSize(sheet);
    const scale = (look.scale ?? 1) / tiles.size;
    return drawing.standing(entity.x, entity.y, w * scale, h * scale);
  }

  /// A box in drawing units as CSS percentages of the map's box.
  function placed(box: Box) {
    return { left: `${(box.x / size.width) * 100}%`, top: `${(box.y / size.height) * 100}%`, width: `${(box.w / size.width) * 100}%`, height: `${(box.h / size.height) * 100}%` };
  }

  /// What's on a tile, and its ground.
  function at(spot: { x: number; y: number }) {
    const here = world.entities.filter((entity) => entity.x === spot.x && entity.y === spot.y);
    return { here, ground: tile(world.rows[spot.y]?.[spot.x] ?? " ").name };
  }
  const hovered = $derived(hover ? at(hover) : null);
  const pickedHere = $derived(picked ? at(picked) : null);

  /// Where a point on the screen is on the map, as fractions of its box.
  function fraction(clientX: number, clientY: number) {
    const rect = box!.getBoundingClientRect();
    return { fx: (clientX - rect.left) / rect.width, fy: (clientY - rect.top) / rect.height, rect };
  }

  /// The tile under the pointer, or null off the map.
  function tileAt(event: PointerEvent) {
    const { fx, fy, rect } = fraction(event.clientX, event.clientY);
    if (fx < 0 || fy < 0 || fx >= 1 || fy >= 1) return null;
    const point = pointAt(view, fx, fy, size);
    const ground = drawing.toGround(point.x, point.y);
    const x = Math.floor(ground.x);
    const y = Math.floor(ground.y);
    if (x < 0 || y < 0 || x >= world.width || y >= world.height) return null;
    return { x, y, left: event.clientX - rect.left, top: event.clientY - rect.top };
  }

  // Gestures: the pointers that are down, how far they've moved, and whether two
  // were down at once. A pointer that goes up having barely moved is a tap.
  const TAP_SLOP = 8;
  const pointers = new Map<number, { x: number; y: number }>();
  let travel = 0;
  let pinched = false;
  let lastTap: { time: number; x: number; y: number; picked: typeof picked } | null = null;

  function down(event: PointerEvent) {
    if ((event.target as HTMLElement).closest(".zoom") || (event.pointerType === "mouse" && event.button !== 0)) return;
    pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    if (pointers.size === 1) {
      travel = 0;
      pinched = false;
    } else {
      pinched = true;
    }
    // Keeps a drag going when it strays off the map. The pointer can already be gone.
    try {
      box?.setPointerCapture(event.pointerId);
    } catch {}
  }

  function move(event: PointerEvent) {
    const last = pointers.get(event.pointerId);
    if (!last) {
      if (event.pointerType === "mouse") hover = tileAt(event);
      return;
    }
    const { rect } = fraction(event.clientX, event.clientY);
    const now = { x: event.clientX, y: event.clientY };
    travel += Math.hypot(now.x - last.x, now.y - last.y);
    if (pointers.size >= 2) {
      // Two fingers: the map follows their midpoint, and zooms as they spread.
      const before = pair();
      pointers.set(event.pointerId, now);
      const after = pair();
      if (before && after && before.spread > 0) {
        const moved = panBy(view, (after.x - before.x) / rect.width, (after.y - before.y) / rect.height, size);
        view = zoomAt(moved, after.spread / before.spread, (after.x - rect.left) / rect.width, (after.y - rect.top) / rect.height, size);
      }
    } else {
      pointers.set(event.pointerId, now);
      if (view.zoom > 1) view = panBy(view, (now.x - last.x) / rect.width, (now.y - last.y) / rect.height, size);
    }
    hover = event.pointerType === "mouse" && travel <= TAP_SLOP ? tileAt(event) : null;
  }

  /// The first two pointers' midpoint and how far apart they are.
  function pair() {
    const [a, b] = [...pointers.values()];
    if (!a || !b) return null;
    return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, spread: Math.hypot(a.x - b.x, a.y - b.y) };
  }

  function up(event: PointerEvent) {
    if (!pointers.delete(event.pointerId) || pointers.size > 0) return;
    if (pinched || travel > TAP_SLOP) return;
    tap(event);
  }

  function cancel(event: PointerEvent) {
    pointers.delete(event.pointerId);
  }

  /// A tap marks a tile (on a touch screen). Two quick taps zoom in there, or back
  /// out to the whole map, and leave the marked tile as it was.
  function tap(event: PointerEvent) {
    const now = performance.now();
    const double = lastTap && now - lastTap.time < 320 && Math.hypot(event.clientX - lastTap.x, event.clientY - lastTap.y) < 30;
    if (double && lastTap) {
      picked = lastTap.picked;
      lastTap = null;
      const { fx, fy } = fraction(event.clientX, event.clientY);
      view = view.zoom >= 2 ? WHOLE : zoomAt(view, 2.5 / view.zoom, fx, fy, size);
      return;
    }
    lastTap = { time: now, x: event.clientX, y: event.clientY, picked };
    if (event.pointerType === "mouse") return;
    const spot = tileAt(event);
    picked = spot && !(picked && picked.x === spot.x && picked.y === spot.y) ? { x: spot.x, y: spot.y } : null;
  }

  /// A trackpad pinch (which browsers send as a wheel with Ctrl) zooms; once zoomed
  /// in, scrolling moves the map.
  function wheel(event: WheelEvent) {
    if (!event.ctrlKey && view.zoom === 1) return;
    event.preventDefault();
    const { fx, fy, rect } = fraction(event.clientX, event.clientY);
    view = event.ctrlKey ? zoomAt(view, Math.exp(-event.deltaY * 0.01), fx, fy, size) : panBy(view, -event.deltaX / rect.width, -event.deltaY / rect.height, size);
    hover = null;
  }

  function zoomBy(factor: number) {
    view = zoomAt(view, factor, 0.5, 0.5, size);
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
    class:zoomed={view.zoom > 1}
    bind:this={box}
    style:aspect-ratio="{size.width} / {size.height}"
    style:background={tiles.background}
    style:--tween="{TWEEN_MS}ms"
    role="img"
    aria-label="Map of the area"
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={cancel}
    onpointerleave={(event) => event.pointerType === "mouse" && (hover = null)}
    onscroll={(event) => event.currentTarget.scrollTo(0, 0)}
  >
    <canvas bind:this={canvas}></canvas>
    <!-- Zoomed and moved with the map, so labels stay on their squares. -->
    <div class="layer" style:transform="scale({view.zoom}) translate({(-view.x / size.width) * 100}%, {(-view.y / size.height) * 100}%)">
      {#each labels as { entity, token } (entity.id)}
        {@const where = placed(spot(entity))}
        <span class="spot" style:left={where.left} style:top={where.top} style:width={where.width} style:height={where.height}>
          {#if token}
            <span class="letter" class:down={entity.hp === 0}>{marks.get(entity.id)}</span>
          {:else}
            <span class="badge" style:background={colour(world, entity)}>{marks.get(entity.id)}</span>
          {/if}
        </span>
      {/each}
      {#each floats as float (float.key)}
        {@const over = drawing.iso ? drawing.standing(float.x, float.y) : drawing.square(float.x, float.y)}
        <span
          class="float {float.kind}"
          aria-hidden="true"
          style:left="{((over.x + over.w / 2) / size.width) * 100}%"
          style:top="{((over.y - float.lift * 0.45 * over.h) / size.height) * 100}%"
          style:--float="{FLOAT_MS}ms"
        >{float.text}</span>
      {/each}
      {#if picked}
        {@const where = placed(drawing.square(picked.x, picked.y))}
        {#if drawing.iso}
          <svg class="picked-diamond" style:left={where.left} style:top={where.top} style:width={where.width} style:height={where.height} viewBox="0 0 2 1" preserveAspectRatio="none" aria-hidden="true">
            <polygon points="1,0.02 1.98,0.5 1,0.98 0.02,0.5" />
          </svg>
        {:else}
          <span class="picked" style:left={where.left} style:top={where.top} style:width={where.width} style:height={where.height}></span>
        {/if}
      {/if}
    </div>
    {#if hover && hovered && (hovered.here.length || hovered.ground)}
      <div class="tip" class:left={hover.left > 220} style:left="{hover.left}px" style:top="{hover.top}px">
        {#each hovered.here as entity (entity.id)}
          <div class:you={entity.id === me}>{describe(entity)}{entity.id === me ? " (you)" : ""}</div>
          {#if entity.description}<div class="about">{entity.description}</div>{/if}
        {/each}
        <div class="ground">{hovered.ground}</div>
      </div>
    {/if}
    <div class="zoom">
      <button aria-label="Zoom in" disabled={view.zoom >= MAX_ZOOM} onclick={() => zoomBy(1.5)}>+</button>
      <button aria-label="Zoom out" disabled={view.zoom <= 1} onclick={() => zoomBy(1 / 1.5)}>−</button>
      {#if view.zoom > 1}<button aria-label="Show the whole map" onclick={() => (view = WHOLE)}>⤢</button>{/if}
      {#if tiles.solid}<button class="mode" title="Show the map in 3D, to turn it around" onclick={() => showIn3d(true)}>3D</button>{/if}
    </div>
  </div>
  {#if pickedHere}
    <div class="inspect" aria-live="polite">
      {#each pickedHere.here as entity (entity.id)}
        <div>
          <span class:you={entity.id === me}>{describe(entity)}{entity.id === me ? " (you)" : ""}</span>
          {#if entity.description}<p class="about">{entity.description}</p>{/if}
        </div>
      {/each}
      <span class="ground">{pickedHere.ground}</span>
    </div>
  {:else}
    <p class="hint">Tap the map to see what's there. Pinch or double-tap to zoom.</p>
  {/if}
{/if}

<style>
  .map {
    position: relative;
    width: 100%;
    border-radius: 6px;
    /* Clip, not just hide: the zoomed layer overhangs the box, and a box that hides
       overflow can still be scrolled (by a drag), sliding the canvas aside. */
    overflow: hidden;
    overflow: clip;
    background: #0e0e10;
    container-type: inline-size;
    /* The page still scrolls past the whole map; a pinch is the map's to handle. */
    touch-action: pan-x pan-y;
    user-select: none;
    -webkit-user-select: none;
  }
  /* Zoomed in, a drag moves the map instead of the page. */
  .map.zoomed { touch-action: none; cursor: grab; }
  .map.zoomed:active { cursor: grabbing; }
  .layer { position: absolute; inset: 0; transform-origin: 0 0; pointer-events: none; }
  .float {
    position: absolute;
    transform: translate(-50%, -20%);
    font: 800 clamp(9px, 2.4cqi, 18px) / 1 var(--sans);
    white-space: nowrap;
    color: #fff;
    text-shadow: 0 1px 0 #000, 0 0 3px #000, 0 0 6px rgb(0 0 0 / 0.7);
    animation: float var(--float) ease-out forwards;
  }
  .float.hurt { color: #ff6b5e; }
  .float.healed { color: #7cf08a; }
  .float.levelled { color: #ffd65c; font-size: clamp(10px, 2.8cqi, 20px); }
  .float.condition { color: #d9c2ff; font-weight: 700; font-size: clamp(8px, 1.9cqi, 14px); }
  @keyframes float {
    0% { opacity: 0; transform: translate(-50%, 10%) scale(0.7); }
    12% { opacity: 1; transform: translate(-50%, -30%) scale(1.15); }
    25% { transform: translate(-50%, -45%) scale(1); }
    75% { opacity: 1; }
    100% { opacity: 0; transform: translate(-50%, -160%); }
  }
  .zoom { position: absolute; top: 6px; right: 6px; z-index: 3; display: flex; flex-direction: column; gap: 4px; }
  .zoom button {
    width: 30px;
    height: 30px;
    min-height: 0;
    padding: 0;
    display: grid;
    place-items: center;
    font-size: 1.05rem;
    line-height: 1;
    border-radius: 6px;
    background: rgb(20 20 24 / 0.78);
    border-color: rgb(255 255 255 / 0.14);
    color: var(--text);
  }
  .zoom button:disabled { opacity: 0.35; }
  .zoom .mode { font-size: 0.7rem; font-weight: 700; letter-spacing: 0.02em; }
  @media (pointer: coarse) { .zoom button { width: 36px; height: 36px; } }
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
  /* A description wraps, at a width that's easy to read. */
  .tip .about { white-space: normal; width: max-content; max-width: 240px; color: var(--muted); margin: 0.1rem 0 0.3rem; line-height: 1.35; }
  .tip.left { transform: translate(calc(-100% - 12px), 12px); }
  .tip .you { color: var(--accent); }
  .tip .ground { color: var(--muted); font-size: 0.75rem; }
  .picked { position: absolute; box-shadow: 0 0 0 2px var(--accent), 0 0 10px var(--accent); border-radius: 3px; pointer-events: none; }
  .picked-diamond { position: absolute; overflow: visible; pointer-events: none; filter: drop-shadow(0 0 4px var(--accent)); }
  .picked-diamond polygon { fill: none; stroke: var(--accent); stroke-width: 2px; vector-effect: non-scaling-stroke; }
  .inspect { display: flex; flex-direction: column; gap: 0.35rem; margin-top: 0.5rem; font-size: 0.85rem; }
  .inspect .about { margin: 0.1rem 0 0; color: var(--muted); line-height: 1.4; }
  .inspect .you { color: var(--accent); }
  .inspect .ground { color: var(--muted); }
  /* The hint is only for touch screens, where there's no hovering. */
  .hint { display: none; margin: 0.5rem 0 0; font-size: 0.8rem; color: var(--faint); }
  @media (pointer: coarse) { .hint { display: block; } }
  @media (prefers-reduced-motion: reduce) {
    .spot { transition: none; }
    .float { animation: none; transform: translate(-50%, -60%); }
  }
</style>
