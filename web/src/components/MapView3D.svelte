<script lang="ts">
  // The map, in 3D (`lib/map/renderer3d.ts`): drag to turn and tilt it, right-drag
  // or two fingers to move it, pinch or Ctrl-scroll to zoom, or use the buttons.
  // Hovering (or tapping, on a touch screen) says what's on a square, creatures wear
  // their key's letter, and what a round did floats up from where it happened.
  // It's loaded on its own, so three.js isn't in the main bundle.
  import { onDestroy, onMount, untrack } from "svelte";
  import { colour, markers, tile } from "../lib/look";
  import { happenings, type Happening } from "../lib/map/happenings";
  import { shotTimes } from "../lib/map/projectiles";
  import { Map3D } from "../lib/map/renderer3d";
  import type { Tileset } from "../lib/tileset";
  import type { Effect, Entity, GameState } from "../lib/types";

  // `onfail` is told when this browser can't draw in 3D (no WebGL), to show the
  // map another way. `effects` are the latest round's missiles and spells, drawn
  // flying when a new `round` arrives.
  let {
    state: world,
    me,
    tiles,
    tone = null,
    round = 0,
    effects = [],
    onfail,
  }: { state: GameState; me: string; tiles: Tileset; tone?: string | null; round?: number; effects?: Effect[]; onfail: () => void } = $props();

  let canvas: HTMLCanvasElement | undefined = $state();
  let box: HTMLElement | undefined = $state();
  let layer: HTMLElement | undefined = $state();
  let map: Map3D | null = null;
  let hover = $state<{ x: number; y: number; left: number; top: number } | null>(null);
  let picked = $state<{ x: number; y: number } | null>(null);
  const observers: { disconnect(): void }[] = [];

  onMount(() => {
    if (!canvas) return;
    try {
      map = new Map3D(canvas, tiles);
    } catch (error) {
      console.warn("Can't draw the map in 3D:", error);
      onfail();
      return;
    }
    map.onFrame = place;
    map.update(world, me, tone);
    const resize = new ResizeObserver(() => map?.redraw());
    resize.observe(canvas);
    const onScreen = new IntersectionObserver(([entry]) => {
      if (map && entry) map.visible = entry.isIntersecting;
    });
    onScreen.observe(canvas);
    observers.push(resize, onScreen);
    // Scrolling moves the page; a trackpad pinch (a wheel with Ctrl) zooms the map.
    // This runs first, before the controls see the wheel.
    const wheel = (event: WheelEvent) => {
      if (map) map.wheelZooms = event.ctrlKey || event.metaKey;
    };
    box?.addEventListener("wheel", wheel, { capture: true, passive: true });
    return () => box?.removeEventListener("wheel", wheel, { capture: true });
  });

  onDestroy(() => {
    observers.forEach((observer) => observer.disconnect());
    map?.destroy();
  });

  $effect(() => {
    map?.update(world, me, tone);
  });

  // A new round's missiles and spells, fired once the map has its world. Rounds the
  // page opened with have flown already.
  let fired = untrack(() => round);
  $effect(() => {
    const next = round;
    if (next === fired) return;
    fired = next;
    map?.fire(untrack(() => effects));
  });

  // Words floating up from the squares where things happened, for a moment: for
  // something a shot hit, once it lands.
  const FLOAT_MS = 1600;
  let floats = $state<{ key: number; x: number; y: number; lift: number; text: string; kind: Happening["kind"] }[]>([]);
  let floated = 0;
  let previous: GameState | null = null;
  let floatedRound = untrack(() => round);
  $effect(() => {
    const now = world;
    const before = untrack(() => previous);
    previous = now;
    const added = happenings(before, now).flatMap((happening) => {
      const text = happening.kind === "hurt" ? `−${happening.amount}` : happening.kind === "healed" ? `+${happening.amount}` : happening.kind === "levelled" ? `Level ${happening.level}!` : happening.kind === "condition" ? happening.condition : null;
      return text ? [{ key: ++floated, x: happening.entity.x, y: happening.entity.y, lift: 0, text, kind: happening.kind }] : [];
    });
    if (!added.length) return;
    const stacked = added.map((float, index) => ({ ...float, lift: added.slice(0, index).filter((other) => other.x === float.x && other.y === float.y).length }));
    // A new round's shots land after it arrives; what they hit waits for them.
    const shots = untrack(() => (round !== floatedRound ? effects : []));
    floatedRound = untrack(() => round);
    const times = shotTimes(shots, (id) => now.entities.find((entity) => entity.id === id) ?? null);
    const landing = (float: (typeof stacked)[number]) =>
      Math.max(0, ...shots.flatMap((shot, i) => (!shot.missed && now.entities.some((entity) => entity.id === shot.to && entity.x === float.x && entity.y === float.y) ? [times[i]!.impact] : [])));
    for (const float of stacked) {
      const show = () => {
        floats = [...floats, float];
        setTimeout(() => (floats = floats.filter((other) => other.key !== float.key)), FLOAT_MS);
      };
      const wait = matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : landing(float);
      if (wait) setTimeout(show, wait);
      else show();
    }
  });

  const marks = $derived(markers(world));
  /// Badges for creatures with a picture, so they match the key. Tokens carry their
  /// letter in their own picture.
  const badges = $derived(world.entities.filter((entity) => (entity.kind === "monster" || entity.kind === "npc") && tiles.lookOf(world, entity)));

  // New HTML over the map needs a frame to be placed.
  $effect(() => {
    void badges.length;
    void floats.length;
    map?.redraw();
  });

  /// Puts the HTML over the map where its things are on the screen, after each frame.
  function place(project: Parameters<NonNullable<Map3D["onFrame"]>>[0], positionOf: Parameters<NonNullable<Map3D["onFrame"]>>[1]) {
    for (const element of layer?.querySelectorAll<HTMLElement>("[data-entity]") ?? []) {
      const at = positionOf(element.dataset.entity!);
      const spot = at && project(at.x + 0.24, at.y, at.base + at.height * 0.1);
      element.hidden = !spot?.shown;
      if (spot) element.style.translate = `${spot.left}px ${spot.top}px`;
    }
    for (const element of layer?.querySelectorAll<HTMLElement>("[data-x]") ?? []) {
      const x = Number(element.dataset.x);
      const y = Number(element.dataset.y);
      const spot = project(x + 0.5, y + 0.5, (map?.baseAt(x, y) ?? 0) + 0.95 + Number(element.dataset.lift) * 0.3);
      element.hidden = !spot.shown;
      element.style.translate = `${spot.left}px ${spot.top}px`;
    }
  }

  /// What's on a square, and its ground.
  function at(spot: { x: number; y: number }) {
    const here = world.entities.filter((entity) => entity.x === spot.x && entity.y === spot.y);
    return { here, ground: tile(world.rows[spot.y]?.[spot.x] ?? " ").name };
  }
  const hovered = $derived(hover ? at(hover) : null);
  const pickedHere = $derived(picked ? at(picked) : null);

  function squareAt(event: PointerEvent) {
    const rect = box!.getBoundingClientRect();
    const left = event.clientX - rect.left;
    const top = event.clientY - rect.top;
    const square = map?.squareAt(left, top);
    return square ? { ...square, left, top } : null;
  }

  // A pointer that goes up having barely moved is a tap; anything more turned or
  // moved the map.
  const TAP_SLOP = 8;
  let down: { x: number; y: number; id: number } | null = null;
  let travel = 0;

  /// Keys, once the map has focus (by a click or Tab): the arrows move it, Shift
  /// with ← or → turns it a quarter, and + and − zoom.
  function keyDown(event: KeyboardEvent) {
    if (!map || event.altKey || event.ctrlKey || event.metaKey) return;
    const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] };
    const arrow = arrows[event.key];
    if (arrow && event.shiftKey && arrow[0]) map.quarter(arrow[0]);
    else if (arrow && !event.shiftKey) map.pan(...arrow);
    else if (event.key === "+" || event.key === "=") map.zoomBy(1.4);
    else if (event.key === "-" || event.key === "_") map.zoomBy(1 / 1.4);
    else return;
    event.preventDefault();
  }

  function pointerDown(event: PointerEvent) {
    // Clicking the map gives it the keys, without scrolling the page to it.
    box?.focus({ preventScroll: true });
    if ((event.target as HTMLElement).closest(".controls")) return;
    down = { x: event.clientX, y: event.clientY, id: event.pointerId };
    travel = 0;
    hover = null;
  }

  function pointerMove(event: PointerEvent) {
    if (down && down.id === event.pointerId) {
      travel = Math.max(travel, Math.hypot(event.clientX - down.x, event.clientY - down.y));
      return;
    }
    // Over the buttons, nothing on the map is under the pointer.
    if (event.pointerType === "mouse" && !event.buttons) hover = (event.target as HTMLElement).closest(".controls") ? null : squareAt(event);
  }

  function pointerUp(event: PointerEvent) {
    const tapped = down && down.id === event.pointerId && travel <= TAP_SLOP;
    down = null;
    if (!tapped) return;
    if (event.pointerType === "mouse") {
      hover = squareAt(event);
      return;
    }
    const spot = squareAt(event);
    picked = spot && !(picked && picked.x === spot.x && picked.y === spot.y) ? { x: spot.x, y: spot.y } : null;
  }

  $effect(() => {
    map?.pick(picked);
  });

  function describe(entity: Entity): string {
    const hp = entity.hp === undefined ? "" : entity.hp === 0 ? " · fallen" : ` · ${entity.hp}/${entity.max_hp ?? entity.hp} hp`;
    return `${entity.name}${hp}`;
  }
</script>

<!-- An application: it takes its own keys (arrows, +, −) once focused, which
     Svelte's checks don't count as interactive. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="map"
  bind:this={box}
  style:background={tiles.background}
  role="application"
  tabindex="0"
  aria-label="Map of the area, in 3D. Arrow keys move it, Shift with left or right turns it, and plus and minus zoom."
  onkeydown={keyDown}
  onpointerdown={pointerDown}
  onpointermove={pointerMove}
  onpointerup={pointerUp}
  onpointercancel={() => (down = null)}
  onpointerleave={(event) => event.pointerType === "mouse" && (hover = null)}
>
  <canvas bind:this={canvas}></canvas>
  <div class="layer" bind:this={layer}>
    {#each badges as entity (entity.id)}
      <span class="badge" data-entity={entity.id} style:background={colour(world, entity)} hidden>{marks.get(entity.id)}</span>
    {/each}
    {#each floats as float (float.key)}
      <span class="float {float.kind}" aria-hidden="true" data-x={float.x} data-y={float.y} data-lift={float.lift} style:--float="{FLOAT_MS}ms" hidden>{float.text}</span>
    {/each}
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
  <div class="controls">
    <button aria-label="Zoom in" onclick={() => map?.zoomBy(1.4)}>+</button>
    <button aria-label="Zoom out" onclick={() => map?.zoomBy(1 / 1.4)}>−</button>
    <button aria-label="Turn left" title="Turn left" onclick={() => map?.quarter(-1)}>⟲</button>
    <button aria-label="Turn right" title="Turn right" onclick={() => map?.quarter(1)}>⟳</button>
    <button aria-label="Show the whole map" title="Show the whole map" onclick={() => map?.reset()}>⤢</button>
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
  <p class="hint">Tap the map to see what's there. Drag to turn it, pinch to zoom, and use two fingers to move it.</p>
{/if}

<style>
  /* It fills the box it's given, whatever its shape; the camera fits the map in. */
  .map {
    position: relative;
    width: 100%;
    height: 100%;
    border-radius: 6px;
    overflow: hidden;
    overflow: clip;
    background: #0e0e10;
    container-type: inline-size;
    /* Every drag turns or moves the map. */
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
    cursor: grab;
  }
  .map:active { cursor: grabbing; }
  .map:focus { outline: none; }
  .map:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; display: block; }
  .layer { position: absolute; inset: 0; pointer-events: none; }
  .badge {
    position: absolute;
    left: 0;
    top: 0;
    transform: translate(-50%, -50%);
    min-width: 1.35em;
    padding: 0 0.3em;
    border-radius: 99px;
    font: 700 clamp(8px, 1.6cqi, 12px) / 1.35 var(--sans);
    color: #111;
    text-align: center;
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.6);
  }
  .float {
    position: absolute;
    left: 0;
    top: 0;
    transform: translate(-50%, -20%);
    font: 800 clamp(10px, 2.4cqi, 18px) / 1 var(--sans);
    white-space: nowrap;
    color: #fff;
    text-shadow: 0 1px 0 #000, 0 0 3px #000, 0 0 6px rgb(0 0 0 / 0.7);
    animation: float var(--float) ease-out forwards;
  }
  .float.hurt { color: #ff6b5e; }
  .float.healed { color: #7cf08a; }
  .float.levelled { color: #ffd65c; font-size: clamp(11px, 2.8cqi, 20px); }
  .float.condition { color: #d9c2ff; font-weight: 700; font-size: clamp(9px, 1.9cqi, 14px); }
  @keyframes float {
    0% { opacity: 0; transform: translate(-50%, 10%) scale(0.7); }
    12% { opacity: 1; transform: translate(-50%, -30%) scale(1.15); }
    25% { transform: translate(-50%, -45%) scale(1); }
    75% { opacity: 1; }
    100% { opacity: 0; transform: translate(-50%, -160%); }
  }
  .controls { position: absolute; top: 6px; right: 6px; z-index: 3; display: flex; flex-direction: column; gap: 4px; }
  .controls button {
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
  @media (pointer: coarse) { .controls button { width: 36px; height: 36px; } }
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
  .tip .about { white-space: normal; width: max-content; max-width: 240px; color: var(--muted); margin: 0.1rem 0 0.3rem; line-height: 1.35; }
  .tip.left { transform: translate(calc(-100% - 12px), 12px); }
  .tip .you { color: var(--accent); }
  .tip .ground { color: var(--muted); font-size: 0.75rem; }
  .inspect { display: flex; flex-direction: column; gap: 0.35rem; margin-top: 0.5rem; font-size: 0.85rem; }
  .inspect .about { margin: 0.1rem 0 0; color: var(--muted); line-height: 1.4; }
  .inspect .you { color: var(--accent); }
  .inspect .ground { color: var(--muted); }
  .hint { display: none; margin: 0.5rem 0 0; font-size: 0.8rem; color: var(--faint); }
  @media (pointer: coarse) { .hint { display: block; } }
  @media (prefers-reduced-motion: reduce) {
    .float { animation: none; transform: translate(-50%, -60%); }
  }
</style>
