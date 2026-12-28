<script lang="ts">
  // The map, in 3D (`lib/map/renderer3d.ts`): drag to turn and tilt it, right-drag
  // or two fingers to move it, pinch or Ctrl-scroll to zoom, or use the buttons.
  // Hovering (or tapping, on a touch screen) says what's on a square, creatures wear
  // their key's letter, and what a round did floats up from where it happened.
  // What's said aloud shows over the speaker's head, the hurt show how hurt they
  // are, and sounds come from where they happen, left or right. Picking a square
  // offers things to do there, sent at once as the player's action.
  // It's loaded on its own, so three.js isn't in the main bundle.
  import { portraits } from "../lib/portraits.svelte";
  import ItemIcon from "./ItemIcon.svelte";
  import { onDestroy, onMount, untrack } from "svelte";
  import { colour, conditionMark, markers, playerColour, tile } from "../lib/look";
  import { REACH, heading, reachable, route } from "../lib/map/path";
  import { happenings, type Happening } from "../lib/map/happenings";
  import { shotTimes } from "../lib/map/projectiles";
  import { Map3D, type Project } from "../lib/map/renderer3d";
  import { sound } from "../lib/sound.svelte";
  import type { Tileset } from "../lib/tileset";
  import type { Effect, Entity, GameState, Speech } from "../lib/types";

  // `onfail` is told when this browser can't draw in 3D (no WebGL), to show the
  // map another way. `effects` are the latest round's missiles and spells, drawn
  // flying when a new `round` arrives, and `speech` what was said in it. `onact`
  // (for players) takes an action picked on the map, to send.
  let {
    state: world,
    me,
    tiles,
    tone = null,
    round = 0,
    effects = [],
    speech = [],
    onact = null,
    onfail,
  }: {
    state: GameState;
    me: string;
    tiles: Tileset;
    tone?: string | null;
    round?: number;
    effects?: Effect[];
    speech?: Speech[];
    onact?: ((text: string) => void) | null;
    onfail: () => void;
  } = $props();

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
    map.onSound = heard;
    // Another game's characters may share these ids, so its portraits go.
    for (const id of Object.keys(portraits)) delete portraits[id];
    map.onPortrait = (id, url) => (portraits[id] = url);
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
    say(untrack(() => speech));
  });

  /// The last frame's projection, to tell where a sound comes from.
  let lastProject: Project | null = null;
  /// A sound from a square: panned by where it is across the map, and quieter off
  /// the screen.
  function heard(name: string, at: { x: number; y: number }, cue: { delay?: number; gain?: number }) {
    const width = box?.clientWidth ?? 0;
    const spot = lastProject?.(at.x + 0.5, at.y + 0.5, 0.5);
    const across = spot && width ? (spot.left / width) * 2 - 1 : 0;
    const off = !spot?.shown || Math.abs(across) > 1.1;
    sound.cue(name, { delay: cue.delay, gain: (cue.gain ?? 1) * (off ? 0.5 : 1), pan: Math.max(-1, Math.min(1, across)) * 0.75, rate: 0.94 + Math.random() * 0.12 });
  }

  // Words said aloud, over the speaker's head one after another, for a while.
  const SAY_MS = 5200;
  const SAY_GAP_MS = 1400;
  let bubbles = $state<{ key: number; id: string; line: string }[]>([]);
  let said = 0;
  function say(lines: Speech[]) {
    const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
    lines.forEach((line, index) => {
      const bubble = { key: ++said, id: line.id, line: line.line };
      setTimeout(() => {
        // One at a time over each head.
        bubbles = [...bubbles.filter((other) => other.id !== line.id), bubble];
        setTimeout(() => (bubbles = bubbles.filter((other) => other.key !== bubble.key)), SAY_MS);
      }, reduced ? 0 : 900 + index * SAY_GAP_MS);
    });
  }

  // A hard blow shakes the map for a moment, once it lands.
  let shaking = $state(false);
  function shake(after: number) {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    setTimeout(() => {
      shaking = false;
      requestAnimationFrame(() => {
        shaking = true;
        setTimeout(() => (shaking = false), 420);
      });
    }, after);
  }

  // The area's name, sweeping across the map as the party arrives somewhere new
  // (and once when the page opens), then fading.
  const TITLE_MS = 3200;
  let title = $state<{ key: number; text: string } | null>(null);
  let titled = "";
  let titles = 0;
  let titleTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const area = world.area?.trim() ?? "";
    if (!area || area === titled) return;
    titled = area;
    title = { key: ++titles, text: area };
    clearTimeout(titleTimer);
    titleTimer = setTimeout(() => (title = null), TITLE_MS);
  });
  onDestroy(() => clearTimeout(titleTimer));

  // Loot: each thing someone gains pops up over them, its picture and name, after
  // they've moved, one after another.
  const LOOT_MS = 2600;
  let loot = $state<{ key: number; id: string; item: string }[]>([]);
  let looted = 0;
  function showLoot(found: Happening[]) {
    const gained = found.flatMap((happening) => (happening.kind === "found" ? [{ key: ++looted, id: happening.entity.id, item: happening.item }] : [])).slice(0, 4);
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    gained.forEach((card, index) => {
      setTimeout(() => {
        loot = [...loot, card];
        map?.redraw();
        setTimeout(() => (loot = loot.filter((other) => other.key !== card.key)), LOOT_MS);
      }, still ? 0 : 700 + index * 550);
    });
  }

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
    const found = happenings(before, now);
    showLoot(found);
    const added = found.flatMap((happening) => {
      const text =
        happening.kind === "hurt"
          ? `−${happening.amount}`
          : happening.kind === "healed"
            ? `+${happening.amount}`
            : happening.kind === "levelled"
              ? `Level ${happening.level}!`
              : happening.kind === "condition"
                ? happening.condition
                : happening.kind === "gold"
                  ? `+${happening.amount} gold`
                  : null;
      return text ? [{ key: ++floated, x: happening.entity.x, y: happening.entity.y, lift: 0, text, kind: happening.kind }] : [];
    });
    if (!added.length) return;
    const stacked = added.map((float, index) => ({ ...float, lift: added.slice(0, index).filter((other) => other.x === float.x && other.y === float.y).length }));
    // A new round's shots land after it arrives; what they hit waits for them.
    const shots = untrack(() => (round !== floatedRound ? effects : []));
    floatedRound = untrack(() => round);
    const times = shotTimes(shots, (id) => now.entities.find((entity) => entity.id === id) ?? null);
    const landing = (float: { x: number; y: number }) =>
      Math.max(0, ...shots.flatMap((shot, i) => (!shot.missed && now.entities.some((entity) => entity.id === shot.to && entity.x === float.x && entity.y === float.y) ? [times[i]!.impact] : [])));
    // A big hit on anyone, or any hit on you, or someone falling.
    const hard = found.filter((happening) => (happening.kind === "hurt" && (happening.amount >= 6 || happening.entity.id === me)) || (happening.kind === "fell" && happening.entity.kind === "player"));
    if (hard.length) shake(Math.max(...hard.map((happening) => landing({ x: happening.entity.x, y: happening.entity.y }))));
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
  /// Over each head: how hurt a creature is, once it's hurt, and any conditions.
  const heads = $derived(
    world.entities
      .filter((entity) => entity.kind !== "item" && entity.kind !== "feature")
      .map((entity) => ({
        entity,
        health: entity.kind !== "player" && entity.hp !== undefined && entity.max_hp && entity.hp > 0 && entity.hp < entity.max_hp ? entity.hp / entity.max_hp : null,
        marks: (entity.sheet?.conditions ?? []).map(conditionMark).filter((mark, index, all) => mark && all.indexOf(mark) === index).slice(0, 3),
      }))
      .filter((head) => head.health !== null || head.marks.length),
  );


  // New HTML over the map needs a frame to be placed.
  $effect(() => {
    void badges.length;
    void floats.length;
    void bubbles.length;
    void heads.length;
    map?.redraw();
  });

  /// Puts the HTML over the map where its things are on the screen, after each frame.
  function place(project: Project, positionOf: Parameters<NonNullable<Map3D["onFrame"]>>[1]) {
    lastProject = project;
    for (const element of layer?.querySelectorAll<HTMLElement>("[data-entity]") ?? []) {
      const at = positionOf(element.dataset.entity!);
      // Badges sit at the feet; what's over a head, over it.
      const over = element.dataset.over === "1";
      const spot = at && (over ? project(at.x, at.y, at.base + at.height + 0.12) : project(at.x + 0.24, at.y, at.base + at.height * 0.1));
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
    const char = world.rows[spot.y]?.[spot.x] ?? " ";
    return { here, ground: tile(char).name, walkable: !"# ^T~W".includes(char) };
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
    else if (event.key === "Escape" && picked) picked = null;
    else return;
    event.preventDefault();
  }

  /// Moving the map with the on-screen arrows: a press moves it a step, and holding
  /// keeps it moving until let go.
  const HOLD_MS = 320;
  const REPEAT_MS = 45;
  let panning: { timer: ReturnType<typeof setTimeout> | ReturnType<typeof setInterval> } | null = null;
  function startPan(event: PointerEvent, right: number, forward: number) {
    event.preventDefault();
    try {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    } catch {
      // Without capture, letting go elsewhere still stops it (pointercancel or up).
    }
    stopPan();
    map?.pan(right, forward);
    const timer = setTimeout(() => {
      if (panning) panning.timer = setInterval(() => map?.pan(right * 0.5, forward * 0.5), REPEAT_MS);
    }, HOLD_MS);
    panning = { timer };
  }
  function stopPan() {
    if (!panning) return;
    clearTimeout(panning.timer as ReturnType<typeof setTimeout>);
    clearInterval(panning.timer as ReturnType<typeof setInterval>);
    panning = null;
  }
  onDestroy(stopPan);

  /// Whether the map has been touched yet: the hint for touch screens goes once it has.
  let touched = $state(false);

  function pointerDown(event: PointerEvent) {
    touched = true;
    // Clicking the map gives it the keys, without scrolling the page to it.
    box?.focus({ preventScroll: true });
    if ((event.target as HTMLElement).closest(".controls, .pad, .inspect")) return;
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
    if (event.pointerType === "mouse" && !event.buttons) hover = (event.target as HTMLElement).closest(".controls, .pad") ? null : squareAt(event);
  }

  function pointerUp(event: PointerEvent) {
    const tapped = down && down.id === event.pointerId && travel <= TAP_SLOP;
    down = null;
    if (!tapped) return;
    const spot = squareAt(event);
    // A click shows what's on the square (and what to do there) until another.
    if (event.pointerType === "mouse") hover = spot;
    picked = spot && !(picked && picked.x === spot.x && picked.y === spot.y) ? { x: spot.x, y: spot.y } : null;
  }

  $effect(() => {
    map?.pick(picked);
  });

  /// What a player might do with something on the map, said as they'd say it.
  function actionsFor(entity: Entity): string[] {
    if (entity.id === me) return [];
    const name = entity.kind === "player" ? entity.name : `the ${entity.name}`;
    if (entity.kind === "monster") return entity.hp === 0 ? [`Search ${name}`] : [`Attack ${name}`, `Sneak past ${name}`];
    if (entity.kind === "npc") return [`Talk to ${name}`, `Ask ${name} about the quest`];
    if (entity.kind === "player") return entity.hp === 0 ? [`Help ${name} up`] : [`Go to ${name}`];
    if (entity.kind === "item") return [`Pick up ${name}`];
    return [`Examine ${name}`];
  }
  // Moving by picking: once a square is picked, the squares your character can
  // reach this round show faintly, with a dotted way to it; a mouse over the map
  // previews the way to where it points.
  const mine = $derived(world.entities.find((entity) => entity.id === me && entity.hp !== 0) ?? null);
  const reach = $derived(onact && mine && picked ? reachable(world, me) : null);
  const goal = $derived(picked ?? (onact && hover ? hover : null));
  const way = $derived(onact && mine && goal && !(goal.x === mine.x && goal.y === mine.y) ? route(world, me, goal) : null);
  $effect(() => {
    const squares = reach ? [...reach.keys()].map((key) => key.split(",").map(Number)).map(([x, y]) => ({ x: x!, y: y! })) : null;
    map?.showRoute(way, squares, mine ? playerColour(world, mine.id) : "#ffffff");
  });

  /// "Go there", said as a player would: how far and which way, and whether it's
  /// within a round's move.
  function goThere(ground: string): string | null {
    if (!mine || !picked || !way) return null;
    const steps = way.length - 1;
    const where = `${heading(mine, picked)} to the ${ground.split(/:|,| or /)[0]}`;
    return steps <= REACH ? `Move ${steps} ${steps === 1 ? "square" : "squares"} ${where}` : `Head ${where}, ${steps} squares away`;
  }

  const pickedActions = $derived.by(() => {
    if (!picked || !pickedHere || !onact) return [];
    const go = pickedHere.here.length || !pickedHere.walkable ? null : goThere(pickedHere.ground);
    const fallback = pickedHere.here.length || !pickedHere.walkable ? [] : [`Go to the ${pickedHere.ground.split(/:|,| or /)[0]}`];
    return [...pickedHere.here.flatMap(actionsFor).slice(0, 4), ...(go ? [go] : fallback)];
  });
  function act(text: string) {
    onact?.(text);
    picked = null;
  }

  function describe(entity: Entity): string {
    const hp = entity.hp === undefined ? "" : entity.hp === 0 ? " · fallen" : ` · ${entity.hp}/${entity.max_hp ?? entity.hp} hp`;
    return `${entity.name}${hp}`;
  }
</script>

<!-- An application: it takes its own keys (arrows, +, −) once focused, which
     Svelte's checks don't count as interactive. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class={['map', { shaking }]}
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
    {#each heads as head (head.entity.id)}
      <span class="head" data-entity={head.entity.id} data-over="1" hidden>
        {#if head.marks.length}<span class="marks" title={(head.entity.sheet?.conditions ?? []).join(", ")}>{head.marks.join("")}</span>{/if}
        {#if head.health !== null}<span class={['health', { low: head.health <= 0.34 }]}><span style:width="{Math.round(head.health * 100)}%"></span></span>{/if}
      </span>
    {/each}
    {#each bubbles as bubble (bubble.key)}
      <span class="bubble" data-entity={bubble.id} data-over="1" style:--say="{SAY_MS}ms" hidden>{bubble.line}</span>
    {/each}
    {#each loot as card (card.key)}
      <span class="loot" data-entity={card.id} data-over="1" style:--loot="{LOOT_MS}ms" hidden>
        <ItemIcon item={card.item} {tiles} size={34} />
        <span class="found">{card.item}</span>
      </span>
    {/each}
    {#each floats as float (float.key)}
      <span class="float {float.kind}" aria-hidden="true" data-x={float.x} data-y={float.y} data-lift={float.lift} style:--float="{FLOAT_MS}ms" hidden>{float.text}</span>
    {/each}
  </div>
  {#if title}
    {#key title.key}
      <div class="title-card" style:--title="{TITLE_MS}ms" aria-live="polite">
        <span class="rule" aria-hidden="true"></span>
        <h2>{title.text}</h2>
        <span class="rule" aria-hidden="true"></span>
      </div>
    {/key}
  {/if}
  {#if hover && hovered && (hovered.here.length || hovered.ground)}
    <div class={['tip', { left: hover.left > 220 }]} style:left="{hover.left}px" style:top="{hover.top}px">
      {#each hovered.here as entity (entity.id)}
        <div class={{ you: entity.id === me }}>{describe(entity)}{entity.id === me ? " (you)" : ""}</div>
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
  <!-- Arrows for moving the map: what a phone has instead of two-finger dragging
       or the keyboard's arrows. -->
  <div class="pad" role="group" aria-label="Move the map">
    {#each [["up", "↑", 0, 1, "Move the map up"], ["left", "←", -1, 0, "Move the map left"], ["right", "→", 1, 0, "Move the map right"], ["down", "↓", 0, -1, "Move the map down"]] as const as [where, arrow, right, forward, label] (where)}
      <button
        class={where}
        aria-label={label}
        title={label}
        onpointerdown={(event) => startPan(event, right, forward)}
        onpointerup={stopPan}
        onpointercancel={stopPan}
        onlostpointercapture={stopPan}
        onclick={(event) => event.detail === 0 && map?.pan(right, forward)}>{arrow}</button
      >
    {/each}
  </div>
  {#if !pickedHere && !touched}
    <p class="hint">Tap to see what's there. Drag to turn, pinch to zoom, two fingers to move.</p>
  {/if}
  {#if pickedHere}
    <div class="inspect" aria-live="polite">
      <button class="close" aria-label="Close" onclick={() => (picked = null)}>✕</button>
      {#each pickedHere.here as entity (entity.id)}
        <div>
          <span class={{ you: entity.id === me }}>{describe(entity)}{entity.id === me ? " (you)" : ""}</span>
          {#if entity.description}<p class="about">{entity.description}</p>{/if}
        </div>
      {/each}
      <span class="ground">{pickedHere.ground}</span>
      {#if pickedActions.length}
        <div class="acts">
          {#each pickedActions as text (text)}
            <button onclick={() => act(text)}>{text}</button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>


<style>
  .title-card {
    position: absolute; left: 0; right: 0; top: 18%; z-index: 4; pointer-events: none;
    display: flex; align-items: center; justify-content: center; gap: 1rem; padding: 0.6rem 1rem;
    background: linear-gradient(90deg, transparent, rgba(8, 8, 12, 0.72) 25%, rgba(8, 8, 12, 0.72) 75%, transparent);
    animation: title-in var(--title) ease-out forwards;
  }
  .title-card h2 {
    margin: 0; font-family: var(--serif); font-weight: 700; font-size: clamp(1.4rem, 4.5vw, 2.6rem); letter-spacing: 0.06em;
    color: #f6e7c1; text-shadow: 0 2px 0 rgba(0, 0, 0, 0.6), 0 0 22px rgba(240, 190, 90, 0.45); text-align: center; text-wrap: balance;
    animation: title-words var(--title) ease-out forwards;
  }
  .title-card .rule { flex: 0 1 4rem; height: 1px; background: linear-gradient(90deg, transparent, #e0a84f, transparent); }
  @keyframes title-in { 0% { opacity: 0; } 12% { opacity: 1; } 80% { opacity: 1; } 100% { opacity: 0; } }
  @keyframes title-words { 0% { transform: translateX(-6%); letter-spacing: 0.3em; opacity: 0; } 18% { transform: none; letter-spacing: 0.06em; opacity: 1; } 100% { transform: translateX(2%); } }
  @media (prefers-reduced-motion: reduce) {
    .title-card, .title-card h2 { animation: none; }
  }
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
  .loot {
    position: absolute; left: 0; top: 0; pointer-events: none; z-index: 3;
    display: flex; align-items: center; gap: 0.35rem; padding: 0.25rem 0.6rem 0.25rem 0.3rem; border-radius: 999px;
    background: rgb(20 16 8 / 0.85); border: 1px solid #e0b54a; box-shadow: 0 0 18px rgb(240 190 80 / 0.45);
    color: #ffe39a; font: 600 clamp(10px, 2cqi, 14px) / 1.1 var(--sans); white-space: nowrap;
    animation: loot var(--loot) cubic-bezier(0.2, 1.4, 0.4, 1) forwards;
  }
  .loot .found { max-width: 12rem; overflow: hidden; text-overflow: ellipsis; }
  @keyframes loot {
    0% { opacity: 0; transform: translate(-50%, -40%) scale(0.4); }
    14% { opacity: 1; transform: translate(-50%, -110%) scale(1.08); }
    22% { transform: translate(-50%, -100%) scale(1); }
    80% { opacity: 1; transform: translate(-50%, -125%); }
    100% { opacity: 0; transform: translate(-50%, -150%); }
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
  .float.gold { color: #ffd65c; font-size: clamp(10px, 2.1cqi, 16px); }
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
  .pad {
    --key: 30px;
    position: absolute;
    right: 6px;
    bottom: 6px;
    z-index: 3;
    display: grid;
    grid-template: repeat(3, var(--key)) / repeat(3, var(--key));
    gap: 2px;
  }
  @media (pointer: coarse) { .pad { --key: 36px; } }
  .pad button {
    width: var(--key);
    height: var(--key);
    min-height: 0;
    padding: 0;
    display: grid;
    place-items: center;
    font-size: 1rem;
    line-height: 1;
    border-radius: 6px;
    background: rgb(20 20 24 / 0.72);
    border-color: rgb(255 255 255 / 0.14);
    color: var(--text);
    touch-action: none;
    -webkit-touch-callout: none;
  }
  .pad button:active { background: rgb(60 60 70 / 0.9); }
  .pad .up { grid-area: 1 / 2; }
  .pad .left { grid-area: 2 / 1; }
  .pad .right { grid-area: 2 / 3; }
  .pad .down { grid-area: 3 / 2; }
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
  .inspect {
    position: absolute;
    /* Clear of the full-screen button in the corner. */
    left: 48px;
    bottom: 8px;
    z-index: 3;
    /* Between the full-screen button and the arrows. */
    max-width: min(22rem, calc(100% - 56px - 3 * 36px - 14px));
    max-height: 60%;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    padding: 0.55rem 2rem 0.6rem 0.7rem;
    font-size: 0.85rem;
    background: rgb(20 20 24 / 0.92);
    border: 1px solid var(--line);
    border-radius: 8px;
    cursor: auto;
  }
  .inspect .close { position: absolute; top: 4px; right: 4px; min-height: 0; width: 24px; height: 24px; padding: 0; font-size: 0.75rem; line-height: 1; background: none; border: 0; color: var(--muted); }
  .acts { display: flex; flex-wrap: wrap; gap: 0.3rem; margin-top: 0.2rem; }
  .acts button { min-height: 0; padding: 0.25rem 0.55rem; font-size: 0.8rem; border-radius: 99px; }
  @media (pointer: coarse) { .acts button { padding: 0.45rem 0.7rem; font-size: 0.85rem; } }
  .head {
    position: absolute;
    left: 0;
    top: 0;
    transform: translate(-50%, -100%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
  }
  .marks { font: 700 clamp(9px, 1.7cqi, 13px) / 1 var(--sans); color: #e8dcff; text-shadow: 0 0 3px #000, 0 1px 0 #000; letter-spacing: 0.08em; }
  .health { display: block; width: clamp(22px, 4cqi, 36px); height: 4px; border-radius: 2px; background: rgb(0 0 0 / 0.7); box-shadow: 0 0 0 1px rgb(0 0 0 / 0.6); overflow: hidden; }
  .health > span { display: block; height: 100%; background: var(--good); transition: width 0.6s ease-out; }
  .health.low > span { background: var(--bad); }
  .bubble {
    position: absolute;
    left: 0;
    top: 0;
    transform: translate(-50%, calc(-100% - 14px));
    max-width: 14rem;
    width: max-content;
    padding: 0.3rem 0.55rem;
    border-radius: 10px;
    background: #f4efe6;
    color: #1b1a18;
    font: italic 500 clamp(11px, 1.8cqi, 14px) / 1.3 var(--serif);
    box-shadow: 0 3px 12px rgb(0 0 0 / 0.45);
    animation: say var(--say) ease-out forwards;
    z-index: 1;
  }
  .bubble::after { content: ""; position: absolute; left: 50%; bottom: -6px; translate: -50% 0; border: 6px solid transparent; border-bottom: 0; border-top-color: #f4efe6; }
  @keyframes say {
    0% { opacity: 0; scale: 0.85; }
    6% { opacity: 1; scale: 1; }
    88% { opacity: 1; }
    100% { opacity: 0; }
  }
  .map.shaking canvas { animation: shake 0.4s ease-out; }
  @keyframes shake {
    0%, 100% { translate: 0 0; }
    15% { translate: -5px 2px; }
    30% { translate: 4px -3px; }
    45% { translate: -3px 1px; }
    60% { translate: 2px 2px; }
    80% { translate: -1px -1px; }
  }
  .inspect .about { margin: 0.1rem 0 0; color: var(--muted); line-height: 1.4; }
  .inspect .you { color: var(--accent); }
  .inspect .ground { color: var(--muted); }
  /* Over the foot of the map, clear of the full-screen button, until it's touched. */
  .hint { display: none; position: absolute; left: 48px; right: calc(3 * 36px + 18px); bottom: 10px; z-index: 2; margin: 0; padding: 0.3rem 0.6rem; border-radius: 8px; background: rgb(20 20 24 / 0.78); font-size: 0.75rem; line-height: 1.35; color: var(--muted); pointer-events: none; }
  @media (pointer: coarse) { .hint { display: block; } }
  @media (prefers-reduced-motion: reduce) {
    .float { animation: none; transform: translate(-50%, -60%); }
    .loot { animation: none; transform: translate(-50%, -110%); }
    .bubble { animation: none; }
  }
</style>
