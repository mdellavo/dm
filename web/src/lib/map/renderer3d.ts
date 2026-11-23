// The map in 3D, with three.js. A tileset with a model kit (`models.ts`) is built
// from 3D models: floors, walls along the edges of rooms, pillars where they meet,
// doors, rocks and trees, and animated characters that walk, flinch and fall.
// Anything the kit leaves out, or that hasn't loaded yet, is built as before from
// the tileset's pictures: floors as flat tiles, walls and rock as blocks with
// textures on every side, and trees, creatures and things as pictures that turn to
// face the camera. It turns, tilts, zooms and pans (`OrbitControls`).
//
// Light is the 2D map's: the same light texture (`lighting.ts`), two texels a
// square, multiplied into everything by a few lines added to three's shaders, so
// the sky, torches, fires and the fog's memory look as they do in 2D. A wall's side
// takes the light of the square it faces; a picture or a character takes its own
// square's. Models are also shaded a little by a light from above, so their shapes
// read.
//
// The HTML over the map (badges, floating words) is placed each frame through
// `onFrame`, which can say where any point on the map is on the screen.

import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { EffectComposer } from "three/examples/jsm/postprocessing/EffectComposer.js";
import { Pass } from "three/examples/jsm/postprocessing/Pass.js";
import { ShaderPass } from "three/examples/jsm/postprocessing/ShaderPass.js";
import { UnrealBloomPass } from "three/examples/jsm/postprocessing/UnrealBloomPass.js";
import { clone as cloneSkinned } from "three/examples/jsm/utils/SkeletonUtils.js";
import { colour, markers, playerColour } from "../look";
import { itemLook, lookName, type Tileset, type TileRef } from "../tileset";
import type { Effect, Entity, GameState } from "../types";
import { happenings } from "./happenings";
import { GRADE_SHADER, gradeFor } from "./grade";
import { LightMap, isOutdoors, lights, sky, waver, type Light } from "./lighting";
import { Models, shared, type KitGround, type Model, type Move } from "./models";
import { Particles } from "./particles";
import { Projectiles, shotTimes } from "./projectiles";
import { Weather } from "./weather";

/// How long a move takes to show.
const TWEEN_MS = 650;
const FADE_MS = 400;
const HIT_MS = 420;
/// A creature's picture, and an item's, in squares.
const CREATURE = 0.82;
const ITEM = 0.6;
/// Trees are drawn bigger than their square, as in 2D.
const TREE = 1.45;
/// How far a tree in front of someone fades.
const SEE_THROUGH = 0.3;
/// How low a wall or rock in front of someone is cut, as a share of its height.
const CUT_DOWN = 0.18;
/// The view from the side the isometric map is drawn from, tilted to match it.
const AZIMUTH = Math.PI / 4;
const POLAR = 1.1;
/// The layer everyone's model is also on, drawn faintly through walls.
const GHOSTS = 1;

/// Where something is on the screen, in CSS pixels from the map's top left, and
/// whether it's in front of the camera.
export type Project = (x: number, y: number, height?: number) => { left: number; top: number; shown: boolean };

type Shaded = THREE.MeshBasicMaterial | THREE.MeshLambertMaterial | THREE.MeshToonMaterial;

/// A character's model and what it's doing.
interface Acting {
  mixer: THREE.AnimationMixer;
  actions: Partial<Record<Move, THREE.AnimationAction>>;
  doing: Move | null;
  facing: number;
}

interface Shown {
  entity: Entity;
  from: { x: number; y: number };
  to: { x: number; y: number };
  moved: number;
  born: number;
  gone: number | null;
  /// A flash, from `at` (which a shot landing can put off), and for a hurt, a
  /// flinch once it comes.
  hit: { at: number; colour: THREE.Color; hurt: boolean; acted: boolean } | null;
  /// A lunge toward someone struck in reach: out and back, from `start` to `end`.
  lunge: { start: number; end: number; dx: number; dz: number } | null;
  seed: number;
  /// A picture (turned to face the camera each frame), or a model.
  object: THREE.Object3D;
  materials: Shaded[];
  billboard: boolean;
  acting: Acting | null;
  shadow: THREE.Mesh | null;
  ring: THREE.Mesh | null;
  /// A picture drawn faintly through walls, so nobody is lost behind one. Models
  /// are drawn so on their own layer instead.
  ghost: THREE.Mesh | null;
  /// A twinkle over loot lying about.
  sparkle: THREE.Sprite | null;
  /// It flies or floats, so it hovers above the ground, bobbing.
  hovers: boolean;
  size: number;
  /// How tall it stands: a picture's size (twice that for a two-cell sprite), or a
  /// model's height.
  height: number;
  /// What it was made from, to know when to make it again.
  key: string;
}

/// Something that's cut down when it stands in front of someone: a wall or rock,
/// and how far it's cut right now.
interface Cuttable {
  x: number;
  z: number;
  width: number;
  height: number;
  cut: number;
  apply: (cut: number) => void;
}

interface Tree {
  object: THREE.Object3D;
  materials: Shaded[];
  billboard: boolean;
  x: number;
  z: number;
  height: number;
  fade: number;
}

/// Where a copy of a model goes, and whether it's cut down in front of people.
interface Placement {
  matrix: THREE.Matrix4;
  cut?: { x: number; z: number; width: number; height: number };
}

export class Map3D {
  readonly #renderer: THREE.WebGLRenderer;
  readonly #scene = new THREE.Scene();
  readonly #camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 400);
  readonly #controls: OrbitControls;
  readonly #static = new THREE.Group();
  readonly #things = new THREE.Group();
  readonly #textures = new Map<string, THREE.Texture>();
  readonly #light = { value: null as THREE.DataTexture | null };
  /// The light texture's own copy of the light map, which it reads from.
  #lightData = new Uint8Array(0);
  readonly #size = { value: new THREE.Vector2(1, 1) };
  readonly #still: boolean;
  #models: Models | null = null;
  #destroyed = false;
  /// Models have loaded since the map was built, so it's built again.
  #stale = false;
  #lightMap: LightMap | null = null;
  #state: GameState | null = null;
  #me = "";
  #tone: string | null = null;
  #rows = "";
  #shown = new Map<string, Shown>();
  #trees: Tree[] = [];
  #cuttables: Cuttable[] = [];
  #picked: THREE.LineLoop | null = null;
  #frame = 0;
  #visible = true;
  #dirty = true;
  #lastLight = -1;
  #lastFrame = 0;
  #fitZoom = 1;
  #turn: { from: number; to: number; polarFrom: number; polarTo: number; start: number } | null = null;
  readonly #start = performance.now();
  readonly #ray = new THREE.Raycaster();
  readonly #ground = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);
  /// Drawn only where something stands in front, so nobody seen plainly is tinted.
  readonly #projectiles = new Projectiles(this.#scene);
  readonly #weather = new Weather(this.#scene);
  /// Sparks, dust, coins and swirls, for what happens (`particles.ts`).
  readonly #particles = new Particles(this.#scene);
  /// Seconds, for water moving and lava breathing.
  readonly #time = { value: 0 };
  /// Ground that glows, pulsing a little: its materials and their own colours.
  #glowing: { material: THREE.MeshBasicMaterial; base: THREE.Color }[] = [];
  #water = false;
  readonly #ghost = new THREE.MeshBasicMaterial({ color: 0xb8c4ff, transparent: true, opacity: 0.32, depthFunc: THREE.GreaterDepth, depthWrite: false });
  /// Each frame is drawn past white into a float buffer, bright things bloom, and
  /// the tone's grade finishes it (`grade.ts`).
  readonly #composer: EffectComposer;
  readonly #bloom: UnrealBloomPass;
  readonly #grade = new ShaderPass(GRADE_SHADER);
  /// Light on models from the sky and the ground, and from the sun, by tone.
  readonly #hemisphere = new THREE.HemisphereLight(0xffffff, 0x8a7560, Math.PI * 0.7);
  readonly #sun = new THREE.DirectionalLight(0xffffff, Math.PI * 0.5);
  /// The sky or dark behind the map, which the grade leaves alone.
  readonly #backdrop = new THREE.Color();
  /// Whether this frame has models on it, so it's drawn in three steps.
  #ghosts = false;
  /// Halos over what gives off light (a campfire, a crystal), flickering with it.
  readonly #halos = new THREE.Group();
  /// Where the player can go, and the way to where they're going (`showRoute`).
  readonly #route = new THREE.Group();
  #haloList: { sprite: THREE.Sprite; light: Light; size: number }[] = [];
  /// Characters' shading: a few hard steps of light, as a cartoon's.
  readonly #toonRamp = toonRamp();
  /// Called with a picture of each player's character, made from its model.
  onPortrait: ((id: string, url: string) => void) | null = null;
  readonly #portraitsMade = new Map<string, string>();
  /// Called for each sound something on the map makes: a file in `sfx` (a take at
  /// random for those with several), from a square, after `delay` ms.
  onSound: ((name: string, at: { x: number; y: number }, cue: { delay?: number; gain?: number }) => void) | null = null;
  /// Called after each frame, to place the HTML over the map.
  onFrame: ((project: Project, positionOf: (id: string) => { x: number; y: number; height: number; base: number } | null) => void) | null = null;

  constructor(
    readonly canvas: HTMLCanvasElement,
    private tileset: Tileset,
  ) {
    // Smoothed in the composer's buffer (`samples`), so not here.
    this.#renderer = new THREE.WebGLRenderer({ canvas, antialias: false });
    this.#renderer.setPixelRatio(Math.min(devicePixelRatio || 1, 2));
    // Colours are worked in the screen's own space, as the 2D map's are, so the
    // same light texture gives the same result.
    this.#renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
    this.#backdrop.set(tileset.manifest.background ?? "#0c0d10");
    this.#scene.add(this.#static, this.#things, this.#halos, this.#route);
    // Light for the models' shapes only (pictures aren't lit): from the sky and
    // the ground, and a little more from the sun. Three divides by pi, so these are
    // multiples of it.
    this.#sun.position.set(-0.6, 1, 0.9);
    this.#scene.add(this.#hemisphere, this.#sun);
    const target = new THREE.WebGLRenderTarget(1, 1, { type: THREE.HalfFloatType, samples: 4 });
    this.#composer = new EffectComposer(this.#renderer, target);
    this.#composer.addPass(new Draw(() => this.#drawScene()));
    // Only what's brighter than white blooms: fires, spells, glowing ground.
    this.#bloom = new UnrealBloomPass(new THREE.Vector2(256, 256), 0.7, 0.45, 0.95);
    (this.#bloom.highPassUniforms as { smoothWidth: { value: number } }).smoothWidth.value = 0.4;
    this.#composer.addPass(this.#bloom);
    this.#composer.addPass(this.#grade);
    this.#still = matchMedia("(prefers-reduced-motion: reduce)").matches;

    this.#controls = new OrbitControls(this.#camera, canvas);
    this.#controls.enableDamping = !this.#still;
    this.#controls.dampingFactor = 0.14;
    this.#controls.screenSpacePanning = false;
    this.#controls.minPolarAngle = 0.08;
    this.#controls.maxPolarAngle = 1.3;
    this.#controls.zoomToCursor = true;
    this.#controls.mouseButtons = { LEFT: THREE.MOUSE.ROTATE, MIDDLE: THREE.MOUSE.DOLLY, RIGHT: THREE.MOUSE.PAN };
    this.#controls.touches = { ONE: THREE.TOUCH.ROTATE, TWO: THREE.TOUCH.DOLLY_PAN };
    this.#controls.addEventListener("change", () => (this.#dirty = true));

    this.#projectiles.onCast = (at, kind) => {
      if (this.#still) return;
      const state = this.#state;
      const floor = state ? this.#baseAt(state, Math.floor(at.x), Math.floor(at.z)) : 0;
      this.#particles.burst("swirl", new THREE.Vector3(at.x, floor, at.z), performance.now(), { floor, colour: SWIRLS[kind] });
    };
    this.#projectiles.onLand = (at, kind, missed) => {
      if (this.#still) return;
      const state = this.#state;
      const floor = state ? this.#baseAt(state, Math.floor(at.x), Math.floor(at.z)) : 0;
      const now = performance.now();
      if (missed) this.#particles.burst("dust", at, now, { floor });
      else if (kind === "fire") this.#particles.burst("embers", at, now, { floor });
      else if (kind === "frost") this.#particles.burst("frost", at, now, { floor });
      else if (kind === "magic" || kind === "lightning") this.#particles.burst("magic", at, now, { floor, colour: SWIRLS[kind] });
    };

    const kit = tileset.manifest.models;
    if (kit) {
      Models.load(tileset.base + kit, (material) => this.#dress(material)).then(
        (models) => {
          if (this.#destroyed) return models.dispose();
          this.#models = models;
          models.onLoad = () => this.#refresh();
          this.#refresh();
        },
        (error) => console.warn("Drawing the 3D map without models:", error),
      );
    }
  }

  /// Shows a new state of the world, moving what moved, in a game of `tone`.
  update(state: GameState, me: string, tone: string | null) {
    const now = performance.now();
    const before = this.#state;
    const toneChanged = tone !== this.#tone;
    this.#state = state;
    this.#me = me;
    this.#tone = tone;
    const rows = `${state.width}x${state.height}:${state.rows.join("")}|${JSON.stringify(state.props ?? [])}`;
    const newArea = before === null || before.width !== state.width || before.height !== state.height;
    if (rows !== this.#rows) {
      this.#rows = rows;
      this.#build(state);
    }
    if (toneChanged || before === null) this.#applyGrade(tone);
    if (before !== state || toneChanged) {
      this.#lightMap = new LightMap(state, tone);
      this.#makeHalos(state);
      this.#lastLight = -1;
      this.#background(state, tone);
      if (!this.#still) this.#weather.set(state, tone);
    }
    if (newArea) this.reset(false);
    const hits = before && !this.#still ? happenings(before, state) : [];
    if (before && !newArea) this.#sounds(before, state);
    this.#place(state, now, newArea || before === null);
    this.#portraits(state);
    for (const happening of hits) {
      const shown = this.#shown.get(happening.entity.id);
      if (shown && (happening.kind === "hurt" || happening.kind === "healed")) {
        const hurt = happening.kind === "hurt";
        shown.hit = { at: now, colour: new THREE.Color(hurt ? 0xff4a3a : 0x7cf08a), hurt, acted: false };
      }
      if (shown && happening.kind === "levelled") this.#projectiles.beam(new THREE.Vector3(shown.to.x + 0.5, this.#baseAt(state, shown.to.x, shown.to.y), shown.to.y + 0.5), now + TWEEN_MS);
      if (!shown || this.#still) continue;
      // Money leaps up, a level rises in stars, and the fallen land in dust.
      const floor = this.#baseAt(state, shown.to.x, shown.to.y);
      const feet = new THREE.Vector3(shown.to.x + 0.5, floor + 0.1, shown.to.y + 0.5);
      if (happening.kind === "gold") this.#particles.burst("coins", feet.clone().setY(floor + Math.max(0.3, shown.height * 0.6)), now, { delay: TWEEN_MS, floor });
      if (happening.kind === "levelled") this.#particles.burst("stars", feet, now, { delay: TWEEN_MS, floor });
      if (happening.kind === "found") this.#particles.burst("coins", feet.clone().setY(floor + Math.max(0.3, shown.height * 0.7)), now, { delay: TWEEN_MS, floor, colour: [2.4, 2.1, 1.2] });
      if (happening.kind === "fell") this.#particles.burst("dust", feet, now, { delay: TWEEN_MS + 250, floor });
    }
    this.#dirty = true;
    this.#loop();
  }

  /// Back to the whole map the party knows, seen from the isometric side.
  reset(animate = true) {
    const state = this.#state;
    if (!state) return;
    const known = knownArea(state);
    this.#controls.target.set((known.left + known.right) / 2, 0, (known.top + known.bottom) / 2);
    if (animate && !this.#still) {
      this.#turn = { from: this.#controls.getAzimuthalAngle(), to: nearest(this.#controls.getAzimuthalAngle(), AZIMUTH), polarFrom: this.#controls.getPolarAngle(), polarTo: POLAR, start: performance.now() };
    } else {
      this.#aim(AZIMUTH, POLAR);
    }
    this.#fit();
    this.#camera.zoom = this.#fitZoom;
    this.#camera.updateProjectionMatrix();
    this.#dirty = true;
    this.#loop();
  }

  /// Turns the map a quarter, left (-1) or right (1), to the next square-on corner.
  quarter(direction: number) {
    const now = this.#controls.getAzimuthalAngle();
    const snapped = Math.round((now - AZIMUTH) / (Math.PI / 2)) * (Math.PI / 2) + AZIMUTH;
    const polar = this.#controls.getPolarAngle();
    this.#turn = { from: now, to: snapped + direction * (Math.PI / 2), polarFrom: polar, polarTo: polar, start: this.#still ? 0 : performance.now() };
    this.#loop();
  }

  /// Moves the view across the map: `right` and `forward` as the camera faces, in
  /// steps of a sixteenth of what's shown, so a step looks the same at any zoom.
  /// It stays over the map.
  pan(right: number, forward: number) {
    const state = this.#state;
    if (!state) return;
    const step = ((this.#camera.right - this.#camera.left) / this.#camera.zoom) / 16;
    const yaw = this.#controls.getAzimuthalAngle();
    const target = this.#controls.target;
    const x = THREE.MathUtils.clamp(target.x + (Math.cos(yaw) * right - Math.sin(yaw) * forward) * step, 0, state.width);
    const z = THREE.MathUtils.clamp(target.z + (-Math.sin(yaw) * right - Math.cos(yaw) * forward) * step, 0, state.height);
    this.#camera.position.add(new THREE.Vector3(x - target.x, 0, z - target.z));
    target.set(x, target.y, z);
    this.#controls.update();
    this.#dirty = true;
    this.#loop();
  }

  /// Sets a round's missiles and spells flying, between where things stand now. A
  /// target hit holds its flash and flinch until the shot lands.
  fire(effects: Effect[]) {
    if (this.#still || !effects.length) return;
    const now = performance.now();
    const at = (id: string) => this.#shown.get(id)?.to ?? null;
    const times = shotTimes(effects, at);
    const shots = effects.flatMap((effect, index) => {
      const from = this.#shown.get(effect.from);
      const to = this.#shown.get(effect.to);
      if (!from || !to) return [];
      const state = this.#state!;
      const start = new THREE.Vector3(from.to.x + 0.5, this.#baseAt(state, from.to.x, from.to.y) + Math.max(0.25, from.height * 0.6), from.to.y + 0.5);
      let end = new THREE.Vector3(to.to.x + 0.5, this.#baseAt(state, to.to.x, to.to.y) + Math.max(0.2, to.height * 0.5), to.to.y + 0.5);
      if (effect.missed) {
        // Past them, to one side, and into the ground.
        const along = end.clone().sub(start).setY(0).normalize();
        end = end.add(new THREE.Vector3(-along.z * 0.55 + along.x * 0.4, 0, along.x * 0.55 + along.z * 0.4)).setY(0.05);
      } else if (to.hit && to.hit.at > now - 200) {
        to.hit.at = Math.max(to.hit.at, now + times[index]!.impact);
      }
      const time = times[index]!;
      if (effect.kind === "melee") {
        // A step toward them and back, landing as the blow does.
        const dx = to.to.x - from.to.x;
        const dz = to.to.y - from.to.y;
        const length = Math.hypot(dx, dz) || 1;
        from.lunge = { start: now + time.start, end: now + time.impact + 180, dx: dx / length, dz: dz / length };
        this.onSound?.(effect.missed ? "miss" : "melee", to.to, { delay: time.impact, gain: 0.8 });
      } else {
        this.onSound?.(`shot-${effect.kind}`, from.to, { delay: time.start, gain: 0.7 });
        this.onSound?.(effect.missed ? "miss" : `hit-${effect.kind === "thrown" ? "rock" : effect.kind}`, to.to, { delay: time.impact, gain: 0.8 });
      }
      return [{ effect, from: start, to: end, ...time }];
    });
    this.#projectiles.fire(shots, now);
    this.#dirty = true;
    this.#loop();
  }

  /// Draws again soon, for HTML over the map that has just appeared.
  redraw() {
    this.#dirty = true;
    this.#loop();
  }

  zoomBy(factor: number) {
    this.#camera.zoom = THREE.MathUtils.clamp(this.#camera.zoom * factor, this.#controls.minZoom, this.#controls.maxZoom);
    this.#camera.updateProjectionMatrix();
    this.#dirty = true;
    this.#loop();
  }

  /// Wheel zooming on, or off so the page scrolls.
  set wheelZooms(on: boolean) {
    this.#controls.enableZoom = on;
  }

  /// The square under a point in the canvas (CSS pixels), or null off the map.
  squareAt(left: number, top: number): { x: number; y: number } | null {
    const state = this.#state;
    if (!state) return null;
    const rect = this.canvas.getBoundingClientRect();
    this.#ray.setFromCamera(new THREE.Vector2((left / rect.width) * 2 - 1, -(top / rect.height) * 2 + 1), this.#camera);
    // Something standing up is hit first; otherwise the ground.
    const hit = this.#ray.intersectObjects(this.#static.children, false)[0];
    const point = hit?.point ?? this.#ray.ray.intersectPlane(this.#ground, new THREE.Vector3());
    if (!point) return null;
    const normal = hit?.face?.normal.clone().transformDirection(hit.object.matrixWorld);
    const inward = normal ? normal.multiplyScalar(-0.01) : new THREE.Vector3();
    const x = Math.floor(point.x + inward.x);
    const y = Math.floor(point.z + inward.z);
    if (x < 0 || y < 0 || x >= state.width || y >= state.height) return null;
    return { x, y };
  }

  /// Shows where someone can go: the squares they reach this round, faintly in
  /// `colour`, and a dotted way to where they're going. Null clears each.
  showRoute(path: { x: number; y: number }[] | null, reach: { x: number; y: number }[] | null, colour: string) {
    this.#clearRoute();
    const state = this.#state;
    if (!state) return;
    const tint = new THREE.Color(colour);
    if (reach?.length) {
      const material = new THREE.MeshBasicMaterial({ color: tint, transparent: true, opacity: 0.16, depthWrite: false });
      const mesh = new THREE.InstancedMesh(new THREE.PlaneGeometry(0.9, 0.9).rotateX(-Math.PI / 2), material, reach.length);
      reach.forEach((square, i) => mesh.setMatrixAt(i, new THREE.Matrix4().makeTranslation(square.x + 0.5, this.#baseAt(state, square.x, square.y) + 0.025, square.y + 0.5)));
      mesh.renderOrder = 3;
      this.#route.add(mesh);
    }
    if (path && path.length > 1) {
      // Dots between the squares' middles, a few to a square, brighter than white
      // so they glow a little.
      const points: THREE.Vector3[] = [];
      for (let i = 1; i < path.length; i++) {
        const a = path[i - 1]!;
        const b = path[i]!;
        for (let t = 0; t < 1; t += 0.34) {
          const x = a.x + (b.x - a.x) * t + 0.5;
          const z = a.y + (b.y - a.y) * t + 0.5;
          points.push(new THREE.Vector3(x, this.#baseAt(state, Math.round(x - 0.5), Math.round(z - 0.5)) + 0.05, z));
        }
      }
      const material = new THREE.MeshBasicMaterial({ color: tint.clone().multiplyScalar(1.4), transparent: true, opacity: 0.9, depthWrite: false });
      const dots = new THREE.InstancedMesh(new THREE.CircleGeometry(0.065, 12).rotateX(-Math.PI / 2), material, points.length);
      points.forEach((point, i) => dots.setMatrixAt(i, new THREE.Matrix4().makeTranslation(point.x, point.y, point.z)));
      dots.renderOrder = 4;
      this.#route.add(dots);
      const end = path[path.length - 1]!;
      const ring = new THREE.Mesh(new THREE.RingGeometry(0.22, 0.3, 32).rotateX(-Math.PI / 2), material.clone());
      ring.position.set(end.x + 0.5, this.#baseAt(state, end.x, end.y) + 0.05, end.y + 0.5);
      ring.renderOrder = 4;
      this.#route.add(ring);
    }
    this.#dirty = true;
    this.#loop();
  }

  #clearRoute() {
    for (const child of this.#route.children) {
      if (child instanceof THREE.Mesh) {
        child.geometry.dispose();
        (child.material as THREE.Material).dispose();
      }
    }
    this.#route.clear();
  }

  /// Marks a square with an outline, or clears the mark.
  pick(square: { x: number; y: number } | null) {
    if (this.#picked) {
      this.#scene.remove(this.#picked);
      this.#picked.geometry.dispose();
      this.#picked = null;
    }
    if (square) {
      const height = this.#state ? this.#heightAt(this.#state.rows[square.y]?.[square.x] ?? " ", square.x, square.y) : 0;
      const y = height + 0.03;
      const points = [new THREE.Vector3(square.x, y, square.y), new THREE.Vector3(square.x + 1, y, square.y), new THREE.Vector3(square.x + 1, y, square.y + 1), new THREE.Vector3(square.x, y, square.y + 1)];
      this.#picked = new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints(points), new THREE.LineBasicMaterial({ color: 0xe0a84f, depthTest: false }));
      this.#picked.renderOrder = 10;
      this.#scene.add(this.#picked);
    }
    this.#dirty = true;
    this.#loop();
  }

  /// Whether the map is on screen; off screen, it stops drawing.
  set visible(visible: boolean) {
    this.#visible = visible;
    if (visible) this.#loop();
  }

  destroy() {
    this.#destroyed = true;
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
    this.#visible = false;
    this.#state = null;
    this.#controls.dispose();
    for (const shown of [...this.#shown.values()]) this.#remove(shown);
    this.#clear(this.#static);
    this.#clear(this.#things);
    this.#models?.dispose();
    this.#projectiles.dispose();
    this.#weather.dispose();
    this.#particles.dispose();
    for (const texture of this.#textures.values()) texture.dispose();
    this.#light.value?.dispose();
    this.#ghost.dispose();
    this.#clearHalos();
    this.#clearRoute();
    this.#toonRamp.dispose();
    this.#bloom.dispose();
    this.#grade.dispose();
    this.#composer.dispose();
    this.#renderer.dispose();
  }

  // Materials.

  /// A texture for one cell of the tileset, cut from its atlas, pixels kept sharp.
  #texture(tile: TileRef, index = tile.index): THREE.Texture {
    const key = `${tile.sheet}:${index}`;
    let texture = this.#textures.get(key);
    if (!texture) {
      const r = this.tileset.rect(tile, index);
      const canvas = document.createElement("canvas");
      canvas.width = r.w;
      canvas.height = r.h;
      canvas.getContext("2d")!.drawImage(this.tileset.atlas, r.x, r.y, r.w, r.h, 0, 0, r.w, r.h);
      texture = new THREE.CanvasTexture(canvas);
      texture.magFilter = THREE.NearestFilter;
      texture.minFilter = THREE.LinearMipmapLinearFilter;
      texture.anisotropy = 4;
      this.#textures.set(key, texture);
    }
    return texture;
  }

  /// A texture for a sprite two cells high: its top cell over its bottom one.
  #tallTexture(tile: TileRef): THREE.Texture {
    const key = `${tile.sheet}:${tile.index}+${tile.top}`;
    let texture = this.#textures.get(key);
    if (!texture) {
      const bottom = this.tileset.rect(tile);
      const top = this.tileset.rect(tile, tile.top);
      const canvas = document.createElement("canvas");
      canvas.width = bottom.w;
      canvas.height = bottom.h + top.h;
      const context = canvas.getContext("2d")!;
      context.drawImage(this.tileset.atlas, top.x, top.y, top.w, top.h, 0, 0, top.w, top.h);
      context.drawImage(this.tileset.atlas, bottom.x, bottom.y, bottom.w, bottom.h, 0, top.h, bottom.w, bottom.h);
      texture = new THREE.CanvasTexture(canvas);
      texture.magFilter = THREE.NearestFilter;
      texture.minFilter = THREE.LinearMipmapLinearFilter;
      texture.anisotropy = 4;
      this.#textures.set(key, texture);
    }
    return texture;
  }

  /// A picture's material, lit by the light texture: at each point's own square,
  /// or, for a picture standing up, at the square it stands on (`at`).
  #lit(parameters: THREE.MeshBasicMaterialParameters, at?: { x: number; y: number }): THREE.MeshBasicMaterial {
    return this.#shade(new THREE.MeshBasicMaterial(parameters), at);
  }

  /// Makes a material take the light texture, as `#lit` says. With `rim`, its
  /// edges are lit in that colour, so a character stands out from the ground; a
  /// kit material that glows (`userData.glows`) shines whatever the light.
  #shade<T extends THREE.Material>(material: T, at?: { x: number; y: number }, rim?: THREE.Color): T {
    const fixed = { value: new THREE.Vector3(at?.x ?? 0, at?.y ?? 0, at ? 1 : 0) };
    material.userData.fixed = fixed;
    const glows = !!material.userData.glows;
    const rimmed = rim ? { value: rim.clone() } : null;
    material.userData.rim = rimmed;
    material.userData.rimBase = rim?.clone() ?? null;
    material.defines = { ...(material.defines ?? {}) };
    delete material.defines.MAP_RIM;
    delete material.defines.MAP_GLOW;
    if (rimmed) material.defines.MAP_RIM = "";
    if (glows) material.defines.MAP_GLOW = "";
    material.onBeforeCompile = (shader) => {
      shader.uniforms.uLight = this.#light;
      shader.uniforms.uSize = this.#size;
      shader.uniforms.uFixed = fixed;
      if (rimmed) shader.uniforms.uRim = rimmed;
      shader.vertexShader = shader.vertexShader
        .replace("#include <common>", "#include <common>\nuniform vec3 uFixed;\nvarying vec2 vLightAt;")
        .replace(
          "#include <project_vertex>",
          `#include <project_vertex>
          vec4 lightWorld = vec4(transformed, 1.0);
          vec3 lightNormal = normal;
          #ifdef USE_INSTANCING
            lightWorld = instanceMatrix * lightWorld;
            lightNormal = mat3(instanceMatrix) * lightNormal;
          #endif
          lightWorld = modelMatrix * lightWorld;
          lightNormal = mat3(modelMatrix) * lightNormal;
          // A side takes the light of the square it faces, a top its own.
          vec2 facing = length(lightNormal.xz) > 0.001 ? normalize(lightNormal.xz) * 0.45 : vec2(0.0);
          vLightAt = uFixed.z > 0.5 ? uFixed.xy : lightWorld.xz + facing;`,
        );
      shader.fragmentShader = shader.fragmentShader
        .replace("#include <common>", "#include <common>\nuniform sampler2D uLight;\nuniform vec2 uSize;\nvarying vec2 vLightAt;\n#ifdef MAP_RIM\nuniform vec3 uRim;\n#endif")
        .replace(
          "#include <opaque_fragment>",
          `vec4 lightHere = texture2D(uLight, vLightAt / uSize);
          vec3 seen = outgoingLight * lightHere.rgb * 2.0;
          #ifdef MAP_RIM
            vec3 rimView = isOrthographic ? vec3(0.0, 0.0, 1.0) : normalize(vViewPosition);
            float rim = pow(1.0 - clamp(dot(normal, rimView), 0.0, 1.0), 2.5);
            seen += uRim * rim * (0.5 + 0.5 * clamp(dot(lightHere.rgb, vec3(0.667)), 0.0, 1.0));
          #endif
          #ifdef MAP_GLOW
            seen += totalEmissiveRadiance * 1.8;
          #endif
          float memory = clamp((1.0 - lightHere.a) * 2.0, 0.0, 1.0);
          float luma = dot(outgoingLight, vec3(0.3, 0.59, 0.11));
          outgoingLight = mix(seen, luma * vec3(0.24, 0.26, 0.34), memory);
          #include <opaque_fragment>`,
        );
    };
    material.customProgramCacheKey = () => `lit-by-map${rimmed ? "-rim" : ""}${glows ? "-glow" : ""}`;
    material.needsUpdate = true;
    return material;
  }

  /// A model's material made into one lit as the map is. Its colours are taken as
  /// they look on screen, as the pictures' are.
  #dress(original: THREE.Material): THREE.Material {
    const source = original as THREE.MeshStandardMaterial;
    const map = source.map ?? null;
    if (map) map.colorSpace = THREE.NoColorSpace;
    const emissive = source.emissive?.clone().convertLinearToSRGB() ?? new THREE.Color(0, 0, 0);
    if (source.emissiveMap) source.emissiveMap.colorSpace = THREE.NoColorSpace;
    const material = new THREE.MeshLambertMaterial({
      map,
      color: (source.color ?? new THREE.Color(1, 1, 1)).clone().convertLinearToSRGB(),
      vertexColors: source.vertexColors,
      transparent: source.transparent,
      opacity: source.opacity,
      alphaTest: source.alphaTest,
      side: source.side,
      emissive,
      emissiveMap: source.emissiveMap ?? null,
    });
    material.name = source.name;
    material.userData.kit = true;
    // A skeleton's eyes, say: they shine in the dark, and bloom.
    material.userData.glows = emissive.r + emissive.g + emissive.b > 0.05;
    original.dispose();
    return this.#shade(material);
  }

  #clear(group: THREE.Group) {
    group.traverse((object) => {
      if (object instanceof THREE.Mesh) {
        if (!shared(object.geometry)) object.geometry.dispose();
        for (const material of [object.material].flat() as THREE.Material[]) if (!shared(material)) material.dispose();
      }
    });
    group.clear();
  }

  /// Builds the map again once models it's waiting for have loaded.
  #refresh() {
    this.#stale = true;
    this.#dirty = true;
    this.#loop();
  }

  // Building the map.

  /// The model kit's ground for a map character, if it has one.
  #kitGround(char: string): KitGround | null {
    return this.#models?.ground(char) ?? null;
  }

  /// A model by name, if it has loaded.
  #model(name: string | undefined): Model | null {
    return name && this.#models ? this.#models.get(name) : null;
  }

  /// How tall a square stands: its wall's height, from the kit or the tileset.
  #heightAt(char: string, x: number, y: number): number {
    const kit = this.#kitGround(char);
    if (kit?.wall && kit.height !== undefined) return kit.height;
    return this.tileset.solidAt(char, x, y).height;
  }

  /// The ground, walls, rock, doors and trees: everything that doesn't move.
  #build(state: GameState) {
    this.#clear(this.#static);
    this.#trees = [];
    this.#cuttables = [];
    const tops = new Map<string, { x: number; y: number }[]>();
    const blocks = new Map<string, { x: number; y: number; height: number }[]>();
    const placements = new Map<string, Placement[]>();
    const colours = new Map<string, { x: number; y: number }[]>();
    const waters = new Map<string, { x: number; y: number }[]>();
    const models = this.#models;
    this.#glowing = [];

    for (let y = 0; y < state.height; y++) {
      for (let x = 0; x < state.width; x++) {
        const char = state.rows[y]?.[x] ?? " ";
        if (char === " ") continue;
        const square = this.tileset.solidAt(char, x, y);
        const kit = this.#kitGround(char);
        const floor = kit?.floor && models ? models.pick(kit.floor, x, y, 0) : null;
        const block = kit?.block && models ? models.pick(kit.block, x, y, 2) : null;
        const over = kit?.over && models ? models.pick(kit.over, x, y, 1) : null;
        if (kit?.water) {
          add(waters, kit.water, { x, y });
          if (kit.bridge && this.#model(kit.bridge)) add(placements, kit.bridge, { matrix: at(x + 0.5, y + 0.5, this.#bridgeRuns(state, x, y) ? 0 : Math.PI / 2) });
        } else if (kit?.colour) {
          add(colours, `${kit.colour}|${kit.raise ?? 0}|${kit.glow ? 1 : 0}`, { x, y });
        } else if (block && this.#model(block)) {
          // Rock is uneven, and turned every which way; walls stand level and square.
          const rock = char === "^";
          const height = rock ? 0.8 + ((x * 3 + y * 5) % 4) * 0.12 : 1;
          add(placements, block, { matrix: at(x + 0.5, y + 0.5, rock ? ((x + y) % 4) * (Math.PI / 2) : 0, height), cut: { x: x + 0.5, z: y + 0.5, width: 1, height } });
        } else if (square.side && square.height > 0) {
          // Rock is uneven; walls are all one height, or the kit's.
          const height = char === "^" ? square.height * (0.75 + ((x * 3 + y * 5) % 4) * 0.12) : kit?.wall && kit.height !== undefined ? kit.height : square.height;
          add(blocks, `${square.side.sheet}:${square.side.index}|${square.top?.sheet}:${square.top?.index}`, { x, y, height });
        } else if (floor && this.#model(floor)) {
          add(placements, floor, { matrix: at(x + 0.5, y + 0.5, ((x * y) % 4) * (Math.PI / 2)) });
        } else if (square.top) {
          add(tops, `${square.top.sheet}:${square.top.index}`, { x, y });
        }
        if (kit?.door && this.#model(kit.door)) add(placements, kit.door, { matrix: at(x + 0.5, y + 0.5, this.#across(state, x, y) ? 0 : Math.PI / 2) });
        else if (square.door) this.#door(state, x, y, square.door);
        const tree = over ? this.#model(over) : null;
        if (tree) this.#modelTree(x, y, tree);
        else if (square.over) this.#tree(x, y, square.over);
        if (char === "*") this.#glow(x, y);
        if (kit?.scatter?.length && kit.density && models) this.#scatter(kit, x, y, kit.water ? -0.1 : (kit.raise ?? 0), placements);
      }
    }
    this.#walls(state, placements);
    this.#props(state, placements);
    this.#colourTops(colours);
    this.#waterTops(state, waters);

    // Floors: one instanced set of flat squares for each texture.
    const flat = new THREE.PlaneGeometry(1, 1).rotateX(-Math.PI / 2);
    for (const [key, squares] of tops) {
      const [sheet, index] = key.split(":");
      const mesh = new THREE.InstancedMesh(flat, this.#lit({ map: this.#texture({ sheet: sheet!, index: Number(index) }) }), squares.length);
      squares.forEach((square, i) => mesh.setMatrixAt(i, new THREE.Matrix4().makeTranslation(square.x + 0.5, 0, square.y + 0.5)));
      this.#static.add(mesh);
    }

    // Walls and rock: boxes, their sides shaded a little by which way they face.
    const box = new THREE.BoxGeometry(1, 1, 1).translate(0, 0.5, 0);
    for (const [key, squares] of blocks) {
      const [side, top] = key.split("|").map((ref) => {
        const [sheet, index] = ref!.split(":");
        return { sheet: sheet!, index: Number(index) };
      });
      const sideTexture = this.#texture(side!);
      const topTexture = top!.sheet !== "undefined" ? this.#texture(top!) : sideTexture;
      const faces = [0.82, 0.82, 1.08, 0.5, 0.68, 0.68].map((shade, face) => this.#lit({ map: face === 2 ? topTexture : sideTexture, color: new THREE.Color(shade, shade, shade) }));
      const mesh = new THREE.InstancedMesh(box, faces, squares.length);
      squares.forEach((square, i) => {
        const apply = (cut: number) => {
          mesh.setMatrixAt(i, blockMatrix(square.x, square.y, square.height * cut));
          mesh.instanceMatrix.needsUpdate = true;
        };
        apply(1);
        this.#cuttables.push({ x: square.x + 0.5, z: square.y + 0.5, width: 1, height: square.height, cut: 1, apply });
      });
      this.#static.add(mesh);
    }

    // Models: many copies of each at once.
    for (const [name, list] of placements) this.#instances(this.#model(name)!, list);
    this.#size.value.set(state.width, state.height);
  }

  /// Walls along the edges where a kit's wall meets open ground, and pillars where
  /// they meet or end.
  #walls(state: GameState, placements: Map<string, Placement[]>) {
    const models = this.#models;
    if (!models) return;
    const corners = new Map<string, { x: number; y: number; h: number; v: number; pillar: string }>();
    const corner = (x: number, y: number, horizontal: boolean, pillar: string | undefined) => {
      if (!pillar) return;
      const key = `${x},${y}`;
      const known = corners.get(key) ?? { x, y, h: 0, v: 0, pillar };
      if (horizontal) known.h++;
      else known.v++;
      corners.set(key, known);
    };
    for (let y = 0; y < state.height; y++) {
      for (let x = 0; x < state.width; x++) {
        const char = state.rows[y]?.[x] ?? " ";
        // Open ground, but not a doorway, which its door fills.
        if (char === " " || char === "+" || this.#kitGround(char)?.wall) continue;
        for (const [dx, dy] of [[0, -1], [1, 0], [0, 1], [-1, 0]] as const) {
          const kit = this.#kitGround(state.rows[y + dy]?.[x + dx] ?? " ");
          if (!kit?.wall) continue;
          const name = models.pick(kit.wall, x * 2 + dx, y * 2 + dy, 3);
          const height = kit.height ?? 1;
          const ex = x + 0.5 + dx / 2;
          const ez = y + 0.5 + dy / 2;
          if (this.#model(name)) add(placements, name, { matrix: at(ex, ez, dy ? 0 : Math.PI / 2), cut: { x: ex, z: ez, width: 1, height } });
          if (dy) {
            const cy = y + (dy > 0 ? 1 : 0);
            corner(x, cy, true, kit.pillar);
            corner(x + 1, cy, true, kit.pillar);
          } else {
            const cx = x + (dx > 0 ? 1 : 0);
            corner(cx, y, false, kit.pillar);
            corner(cx, y + 1, false, kit.pillar);
          }
        }
      }
    }
    for (const { x, y, h, v, pillar } of corners.values()) {
      // A corner, or the end of a run of wall; not the middle of a straight one.
      if (!((h && v) || h + v === 1) || !this.#model(pillar)) continue;
      add(placements, pillar, { matrix: at(x, y, 0), cut: { x, z: y, width: 0.4, height: 1 } });
    }
  }

  /// Whether a doorway runs across, from east to west, between walls.
  #across(state: GameState, x: number, y: number): boolean {
    const solid = (dx: number, dy: number) => {
      const char = state.rows[y + dy]?.[x + dx] ?? " ";
      const kit = this.#kitGround(char);
      return char === "#" || !!kit?.wall || (!!kit?.block && char !== "^");
    };
    return solid(-1, 0) || solid(1, 0);
  }

  /// Copies of a model, all drawn at once: one instanced mesh for each of its parts.
  #instances(model: Model, list: Placement[]) {
    const meshes = model.parts.map((part) => {
      const mesh = new THREE.InstancedMesh(part.geometry, part.material, list.length);
      this.#static.add(mesh);
      return { mesh, part };
    });
    const matrix = new THREE.Matrix4();
    list.forEach((placement, i) => {
      const apply = (cut: number) => {
        for (const { mesh, part } of meshes) {
          matrix.copy(placement.matrix).multiply(squash(cut)).multiply(part.matrix);
          mesh.setMatrixAt(i, matrix);
          mesh.instanceMatrix.needsUpdate = true;
        }
      };
      apply(1);
      if (placement.cut) this.#cuttables.push({ ...placement.cut, cut: 1, apply });
    });
    for (const { mesh } of meshes) mesh.computeBoundingSphere();
  }

  /// A door: a slab across the gap, turned to run along the wall it sits in.
  #door(state: GameState, x: number, y: number, face: TileRef) {
    const across = this.#across(state, x, y);
    const slab = new THREE.Mesh(new THREE.BoxGeometry(across ? 1 : 0.14, 1.05, across ? 0.14 : 1).translate(0, 0.525, 0), this.#lit({ map: this.#texture(face) }));
    slab.position.set(x + 0.5, 0, y + 0.5);
    this.#static.add(slab);
  }

  #tree(x: number, y: number, over: TileRef) {
    const { tx, tz } = offCentre(x, y);
    this.#picture(tx, tz, 0, over, TREE * ((over.scale ?? 1) / 1.5));
  }

  /// A picture standing at (x, z), `base` up, turned to the camera like a tree, and
  /// fading like one in front of someone.
  #picture(x: number, z: number, base: number, tile: TileRef, size: number) {
    const tall = tile.top !== undefined;
    const height = tall ? size * 2 : size;
    const material = this.#lit({ map: tall ? this.#tallTexture(tile) : this.#texture(tile), transparent: true, alphaTest: 0.4, side: THREE.DoubleSide }, { x, y: z });
    const mesh = new THREE.Mesh(new THREE.PlaneGeometry(size, height).translate(0, height / 2, 0), material);
    mesh.position.set(x, base, z);
    this.#static.add(mesh);
    this.#static.add(blob(x, z, size * 0.7, base));
    this.#trees.push({ object: mesh, materials: [material], billboard: true, x, z, height, fade: 1 });
  }

  /// The scenery spread over a square: a few small things round its middle, chosen
  /// and placed by the square alone, so they stay put from round to round.
  #scatter(kit: KitGround, x: number, y: number, base: number, placements: Map<string, Placement[]>) {
    const density = kit.density ?? 0;
    const count = Math.floor(density) + (noise(x, y, 0, 1) < density % 1 ? 1 : 0);
    for (let i = 0; i < count; i++) {
      const name = this.#models!.pick(kit.scatter!, Math.floor(noise(x, y, i, 2) * 997), x * 31 + y + i, 4);
      if (!this.#model(name)) continue;
      // Kept off the square's middle, where whoever stands there stands.
      const angle = noise(x, y, i, 3) * Math.PI * 2;
      const reach = 0.24 + noise(x, y, i, 4) * 0.2;
      const px = x + 0.5 + Math.cos(angle) * reach;
      const pz = y + 0.5 + Math.sin(angle) * reach;
      add(placements, name, { matrix: placedAt(px, base, pz, noise(x, y, i, 5) * Math.PI * 2, 0.8 + noise(x, y, i, 6) * 0.45) });
    }
  }

  /// The map's props: models where the kit has them, pictures where not. Several on
  /// one square stand round its middle.
  #props(state: GameState, placements: Map<string, Placement[]>) {
    const counts = new Map<string, number>();
    for (const prop of state.props ?? []) {
      const key = `${prop.x},${prop.y}`;
      const n = counts.get(key) ?? 0;
      counts.set(key, n + 1);
      const angle = n * 2.4;
      const reach = n ? 0.3 : 0;
      const px = prop.x + 0.5 + Math.cos(angle) * reach;
      const pz = prop.y + 0.5 + Math.sin(angle) * reach;
      const base = this.#baseAt(state, prop.x, prop.y);
      const model = this.#models?.look(prop.look, `${prop.x},${prop.y},${n}`) ?? null;
      if (model && !model.animated) {
        add(placements, model.name, { matrix: placedAt(px, base, pz, ((prop.x * 3 + prop.y * 5 + n) % 8) * (Math.PI / 4), 1) });
        continue;
      }
      // A picture until its model loads, or for good if there's none to draw it still.
      const tile = this.tileset.manifest.looks[prop.look];
      if (tile) this.#picture(px, pz, base, tile, ITEM);
    }
  }

  /// Ground drawn as flat colours: tops, raised into blocks for high ground, and
  /// glowing for lava.
  #colourTops(colours: Map<string, { x: number; y: number }[]>) {
    for (const [key, squares] of colours) {
      const [colour, raise, glow] = key.split("|");
      const height = Number(raise);
      const tint = screenColour(colour!);
      let top: THREE.Material;
      if (glow === "1") {
        const material = this.#molten(new THREE.MeshBasicMaterial({ color: tint }));
        this.#glowing.push({ material, base: tint.clone() });
        top = material;
      } else {
        top = this.#shade(new THREE.MeshLambertMaterial({ color: tint }));
      }
      let material: THREE.Material | THREE.Material[] = top;
      let geometry: THREE.BufferGeometry = new THREE.PlaneGeometry(1, 1).rotateX(-Math.PI / 2);
      if (height > 0) {
        // High ground's sides are earth, darker where they face away.
        geometry = new THREE.BoxGeometry(1, height, 1).translate(0, height / 2, 0);
        material = [0.72, 0.72, 1, 0.5, 0.6, 0.6].map((shade, face) => (face === 2 ? top : this.#shade(new THREE.MeshLambertMaterial({ color: screenColour("#6e5638").multiplyScalar(shade) }))));
      }
      const mesh = new THREE.InstancedMesh(geometry, material, squares.length);
      squares.forEach((square, i) => mesh.setMatrixAt(i, new THREE.Matrix4().makeTranslation(square.x + 0.5, 0, square.y + 0.5)));
      this.#static.add(mesh);
    }
  }

  /// Water: a surface a little below the ground, rippling, with earth banks where it
  /// meets the land.
  #waterTops(state: GameState, waters: Map<string, { x: number; y: number }[]>) {
    const DEPTH = 0.1;
    this.#water = waters.size > 0;
    const wet = (x: number, y: number) => !!this.#kitGround(state.rows[y]?.[x] ?? " ")?.water;
    const banks: THREE.Matrix4[] = [];
    for (const [colour, squares] of waters) {
      const material = this.#ripple(this.#shade(new THREE.MeshLambertMaterial({ color: screenColour(colour) })));
      const mesh = new THREE.InstancedMesh(new THREE.PlaneGeometry(1, 1).rotateX(-Math.PI / 2), material, squares.length);
      squares.forEach((square, i) => {
        mesh.setMatrixAt(i, new THREE.Matrix4().makeTranslation(square.x + 0.5, -DEPTH, square.y + 0.5));
        for (const [dx, dy] of [[0, -1], [1, 0], [0, 1], [-1, 0]] as const) {
          const char = state.rows[square.y + dy]?.[square.x + dx];
          if (!char || char === " " || wet(square.x + dx, square.y + dy)) continue;
          // A bank on this edge, facing into the water.
          banks.push(new THREE.Matrix4().makeTranslation(square.x + 0.5 + dx / 2, -DEPTH / 2, square.y + 0.5 + dy / 2).multiply(new THREE.Matrix4().makeRotationY(Math.atan2(-dx, -dy))));
        }
      });
      this.#static.add(mesh);
    }
    if (banks.length) {
      const mesh = new THREE.InstancedMesh(new THREE.PlaneGeometry(1, DEPTH), this.#shade(new THREE.MeshLambertMaterial({ color: screenColour("#5a4632") })), banks.length);
      banks.forEach((matrix, i) => mesh.setMatrixAt(i, matrix));
      this.#static.add(mesh);
    }
  }

  /// Water's surface moves: its light rises and falls in slow waves.
  #ripple<T extends THREE.Material>(material: T): T {
    const lit = material.onBeforeCompile;
    material.onBeforeCompile = (shader, renderer) => {
      lit.call(material, shader, renderer);
      shader.uniforms.uTime = this.#time;
      shader.fragmentShader = shader.fragmentShader.replace("uniform sampler2D uLight;", "uniform sampler2D uLight;\nuniform float uTime;").replace(
        "vec4 lightHere = texture2D(uLight, vLightAt / uSize);",
        `float wave = sin(vLightAt.x * 5.3 + uTime * 1.6) * sin(vLightAt.y * 4.1 - uTime * 1.2) + 0.5 * sin((vLightAt.x + vLightAt.y) * 9.0 + uTime * 2.3);
          outgoingLight *= 0.9 + 0.1 * wave;
          vec4 lightHere = texture2D(uLight, vLightAt / uSize);`,
      );
    };
    material.customProgramCacheKey = () => "lit-by-map-water";
    return material;
  }

  /// Lava moves: bright channels through a darker crust, shifting slowly.
  #molten(material: THREE.MeshBasicMaterial): THREE.MeshBasicMaterial {
    material.onBeforeCompile = (shader) => {
      shader.uniforms.uTime = this.#time;
      shader.vertexShader = shader.vertexShader.replace("#include <common>", "#include <common>\nvarying vec2 vFlow;").replace(
        "#include <project_vertex>",
        `#include <project_vertex>
        vec4 flowWorld = vec4(transformed, 1.0);
        #ifdef USE_INSTANCING
          flowWorld = instanceMatrix * flowWorld;
        #endif
        vFlow = (modelMatrix * flowWorld).xz;`,
      );
      shader.fragmentShader = shader.fragmentShader.replace("#include <common>", "#include <common>\nuniform float uTime;\nvarying vec2 vFlow;").replace(
        "#include <opaque_fragment>",
        `float flow = sin(vFlow.x * 3.1 + uTime * 0.6 + sin(vFlow.y * 2.3 + uTime * 0.4) * 1.5) * sin(vFlow.y * 3.7 - uTime * 0.5 + sin(vFlow.x * 1.9) * 1.2);
        outgoingLight *= mix(0.5, 2.1, smoothstep(-0.6, 0.8, flow));
        #include <opaque_fragment>`,
      );
    };
    material.customProgramCacheKey = () => "molten";
    return material;
  }

  /// Whether a bridge on a square runs east to west: with land, not water, either side.
  #bridgeRuns(state: GameState, x: number, y: number): boolean {
    const land = (dx: number, dy: number) => {
      const char = state.rows[y + dy]?.[x + dx] ?? " ";
      return char !== " " && !this.#kitGround(char)?.water;
    };
    return land(-1, 0) || land(1, 0);
  }

  /// How high a square's ground stands: high ground's raise, or nothing.
  #baseAt(state: GameState, x: number, y: number): number {
    return this.#kitGround(state.rows[y]?.[x] ?? " ")?.raise ?? 0;
  }

  /// How high the ground stands at a square, for the HTML laid over the map.
  baseAt(x: number, y: number): number {
    return this.#state ? this.#baseAt(this.#state, x, y) : 0;
  }

  /// The sky behind an outdoor map: dim, in the sky's colour; indoors, the dark.
  #background(state: GameState, tone: string | null) {
    let open = 0;
    let known = 0;
    for (const row of state.rows) {
      for (const char of row) {
        if (char === " ") continue;
        known++;
        if (isOutdoors(char)) open++;
      }
    }
    const dark = new THREE.Color(this.tileset.manifest.background ?? "#0c0d10");
    if (!known || open / known < 0.4) {
      this.#backdrop.copy(dark);
      return;
    }
    const { level, tint } = sky(tone, state.weather);
    const above = new THREE.Color(tint[0] * 0.32, tint[1] * 0.4, tint[2] * 0.55).multiplyScalar(Math.min(1, level));
    this.#backdrop.copy(dark.lerp(above, 0.85));
  }

  /// A tree from the kit, with its own materials so it can fade on its own.
  #modelTree(x: number, y: number, model: Model) {
    const object = model.object.clone(true);
    const materials = this.#ownMaterials(object, null);
    const { tx, tz } = offCentre(x, y);
    object.position.set(tx, 0, tz);
    object.rotation.y = ((x * 5 + y * 3) % 8) * (Math.PI / 4);
    this.#static.add(object);
    this.#static.add(blob(tx, tz, 0.8));
    this.#trees.push({ object, materials, billboard: false, x: tx, z: tz, height: model.height, fade: 1 });
  }

  /// Gives each mesh of a copied model its own copy of its materials, lit at a
  /// fixed square if `at` says one. A character (`rim`) is drawn in a cartoon's
  /// few steps of light, its edges lit in its rim colour.
  #ownMaterials(object: THREE.Object3D, at: { x: number; y: number } | null, rim: THREE.Color | null = null): (THREE.MeshLambertMaterial | THREE.MeshToonMaterial)[] {
    const materials: (THREE.MeshLambertMaterial | THREE.MeshToonMaterial)[] = [];
    object.traverse((child) => {
      if (!(child instanceof THREE.Mesh)) return;
      const own = (material: THREE.Material) => {
        const source = material as THREE.MeshLambertMaterial;
        const copy = this.#shade(rim ? toon(source, this.#toonRamp) : source.clone(), at ?? undefined, rim ?? undefined);
        copy.userData.kit = false;
        copy.userData.base = copy.color.clone();
        materials.push(copy);
        return copy;
      };
      child.material = Array.isArray(child.material) ? child.material.map(own) : own(child.material);
    });
    return materials;
  }

  /// A glowing spot: a soft light lying on the ground, drawn bright whatever the light.
  #glow(x: number, y: number) {
    const glow = new THREE.Mesh(new THREE.PlaneGeometry(1.4, 1.4).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ map: radial("rgba(250,232,140,0.9)"), color: new THREE.Color(1.2, 1.05, 1.4), transparent: true, depthWrite: false, blending: THREE.AdditiveBlending }));
    glow.position.set(x + 0.5, 0.02, y + 0.5);
    glow.userData.glow = true;
    this.#static.add(glow);
  }

  /// What the map hears in a round: doors opening and closing, and footsteps of
  /// those who moved, on the ground they walk on.
  #sounds(before: GameState, state: GameState) {
    if (!this.onSound) return;
    let doors = 0;
    for (let y = 0; y < state.height && doors < 2; y++) {
      for (let x = 0; x < state.width && doors < 2; x++) {
        const was = before.rows[y]?.[x];
        const now = state.rows[y]?.[x];
        if (was !== now && was !== " " && now !== " " && (was === "+" || now === "+")) {
          this.onSound("creak", { x, y }, { delay: 150 + doors * 300, gain: 0.7 });
          doors++;
        }
      }
    }
    const was = new Map(before.entities.map((entity) => [entity.id, entity]));
    let walkers = 0;
    for (const entity of state.entities) {
      const old = was.get(entity.id);
      if (!old || (old.x === entity.x && old.y === entity.y) || entity.kind === "item" || entity.kind === "feature" || entity.hp === 0) continue;
      if (walkers++ >= 4) break;
      const steps = Math.min(3, Math.max(1, Math.round(Math.hypot(entity.x - old.x, entity.y - old.y))));
      for (let i = 0; i < steps + 1; i++) {
        const t = (i + 0.5) / (steps + 1);
        const x = Math.round(old.x + (entity.x - old.x) * t);
        const y = Math.round(old.y + (entity.y - old.y) * t);
        this.onSound(stepOn(state.rows[y]?.[x] ?? "."), { x, y }, { delay: walkers * 60 + (i * TWEEN_MS) / (steps + 1), gain: entity.id === this.#me ? 0.4 : 0.25 });
      }
    }
  }

  // The look: the tone's grade, halos, sparkles and portraits.

  /// The tone's colour grade, bloom and light on models (`grade.ts`).
  #applyGrade(tone: string | null) {
    const grade = gradeFor(tone);
    const uniforms = this.#grade.uniforms;
    uniforms.uExposure!.value = grade.exposure;
    uniforms.uSaturation!.value = grade.saturation;
    uniforms.uContrast!.value = grade.contrast;
    (uniforms.uLift!.value as THREE.Vector3).set(...grade.lift);
    (uniforms.uGain!.value as THREE.Vector3).set(...grade.gain);
    uniforms.uVignette!.value = grade.vignette;
    this.#bloom.strength = grade.bloom;
    this.#hemisphere.color.setRGB(...grade.sky);
    this.#hemisphere.groundColor.setRGB(...grade.ground);
    this.#sun.color.setRGB(...grade.sky);
  }

  /// A halo over each thing that gives off light, in its light's colour, bright
  /// enough to bloom.
  #makeHalos(state: GameState) {
    this.#clearHalos();
    for (const light of lights(state)) {
      if (!light.source) continue;
      const fire = light.kind === "fire";
      const size = fire ? 0.75 : 0.7;
      const material = new THREE.SpriteMaterial({ map: radial("rgba(255,255,255,0.6)"), color: new THREE.Color(...light.colour).multiplyScalar(fire ? 1.15 : 1.25), transparent: true, opacity: 0.6, blending: THREE.AdditiveBlending, depthWrite: false });
      const sprite = new THREE.Sprite(material);
      sprite.position.set(light.x + 0.5, this.#baseAt(state, light.x, light.y) + (fire ? 0.38 : 0.45), light.y + 0.5);
      sprite.scale.setScalar(size);
      sprite.renderOrder = 6;
      this.#halos.add(sprite);
      this.#haloList.push({ sprite, light, size });
    }
  }

  #clearHalos() {
    for (const { sprite } of this.#haloList) sprite.material.dispose();
    this.#halos.clear();
    this.#haloList = [];
  }

  /// Halos waver as their light does.
  #flicker(seconds: number) {
    for (const { sprite, light, size } of this.#haloList) {
      const strength = waver(light, seconds);
      sprite.scale.setScalar(size * (0.7 + 0.3 * strength));
      sprite.material.opacity = 0.45 + 0.3 * (strength - 0.8);
    }
  }

  /// A twinkle for loot on the ground.
  #sparkle(entity: Entity): THREE.Sprite | null {
    if (entity.kind !== "item") return null;
    const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: star(), color: new THREE.Color(2.2, 1.9, 1.2), transparent: true, blending: THREE.AdditiveBlending, depthWrite: false }));
    sprite.renderOrder = 6;
    this.#things.add(sprite);
    return sprite;
  }

  /// A picture of each player's character from its model, once it has loaded,
  /// and again whenever its model changes; and an icon of each thing they carry
  /// that has a model, under "item:" and its look.
  #portraits(state: GameState) {
    const models = this.#models;
    if (!this.onPortrait || !models) return;
    const make = (key: string, model: Model | null, draw: () => string) => {
      if (!model || this.#portraitsMade.get(key) === model.name) return;
      this.#portraitsMade.set(key, model.name);
      try {
        this.onPortrait?.(key, draw());
      } catch (error) {
        console.warn("No picture of", key, error);
      }
    };
    for (const entity of state.entities) {
      if (entity.kind !== "player") continue;
      const model = models.look(lookName(state, entity), entity.id);
      make(entity.id, model, () => this.#portrait(model!, new THREE.Color(playerColour(state, entity.id))));
      for (const item of entity.items ?? []) {
        const look = itemLook(item);
        if (!look) continue;
        const icon = models.look(look, look);
        if (icon?.animated) continue;
        make(`item:${look}`, icon, () => this.#portrait(icon!, new THREE.Color(0xffd890), true));
      }
    }
  }

  /// A model's head and shoulders, standing idle, lit from the front and edged in
  /// `colour` from behind, on a clear ground: a PNG data URL.
  #portrait(model: Model, colour: THREE.Color, whole = false): string {
    const SIZE = whole ? 64 : 112;
    const DRAWN = SIZE * 3;
    const scene = new THREE.Scene();
    const object = model.animated ? cloneSkinned(model.object) : model.object.clone(true);
    const made: THREE.Material[] = [];
    object.traverse((child) => {
      if (!(child instanceof THREE.Mesh)) return;
      const swap = (material: THREE.Material) => {
        // Smooth shading, so the coloured light from behind only edges it.
        const source = material as THREE.MeshLambertMaterial;
        const copy = new THREE.MeshLambertMaterial({ map: source.map, color: source.color, vertexColors: source.vertexColors, transparent: source.transparent, opacity: source.opacity, alphaTest: source.alphaTest, side: source.side, emissive: source.emissive, emissiveMap: source.emissiveMap });
        made.push(copy);
        return copy;
      };
      child.material = Array.isArray(child.material) ? child.material.map(swap) : swap(child.material);
    });
    let mixer: THREE.AnimationMixer | null = null;
    const idle = model.clips.find((clip) => clip.name === model.moves.idle);
    if (idle) {
      mixer = new THREE.AnimationMixer(object);
      mixer.clipAction(idle).play();
      mixer.update(0.4);
    }
    object.rotation.y = whole ? 0.6 : 0.45;
    const key = new THREE.DirectionalLight(0xffffff, Math.PI * 0.9);
    key.position.set(1.5, 2, 3);
    const back = new THREE.DirectionalLight(colour, Math.PI * 1.8);
    back.position.set(-1.2, 1.5, -2.5);
    scene.add(object, new THREE.HemisphereLight(0xffffff, 0x806a58, Math.PI * 0.6), key, back);
    // Its head and shoulders, from where it really reaches, with a little room above.
    object.updateMatrixWorld(true);
    const box = new THREE.Box3().setFromObject(object);
    const top = Number.isFinite(box.max.y) ? box.max.y : model.height;
    const height = Math.max(0.3, top - (Number.isFinite(box.min.y) ? box.min.y : 0));
    const camera = new THREE.PerspectiveCamera(30, 1, 0.01, 50);
    if (whole) {
      // The whole thing, seen a little from above.
      const centre = box.getCenter(new THREE.Vector3());
      const size = box.getSize(new THREE.Vector3());
      const across = Math.max(0.05, size.x, size.y, size.z) * 0.62;
      const away = across / Math.tan(THREE.MathUtils.degToRad(15));
      camera.position.copy(centre).add(new THREE.Vector3(0, 0.5, 1).normalize().multiplyScalar(away));
      camera.lookAt(centre);
    } else {
      const reach = Math.max(0.2, height * 0.46);
      const focus = top - reach * 0.86;
      camera.position.set(0, focus + height * 0.06, reach / Math.tan(THREE.MathUtils.degToRad(15)));
      camera.lookAt(0, focus, 0);
    }

    const renderer = this.#renderer;
    const target = new THREE.WebGLRenderTarget(DRAWN, DRAWN);
    const previous = renderer.getRenderTarget();
    const clear = renderer.getClearColor(new THREE.Color());
    const clearAlpha = renderer.getClearAlpha();
    const pixels = new Uint8Array(DRAWN * DRAWN * 4);
    try {
      renderer.setRenderTarget(target);
      renderer.setClearColor(0x000000, 0);
      renderer.clear();
      renderer.render(scene, camera);
      renderer.readRenderTargetPixels(target, 0, 0, DRAWN, DRAWN, pixels);
    } finally {
      renderer.setRenderTarget(previous);
      renderer.setClearColor(clear, clearAlpha);
      target.dispose();
      for (const material of made) material.dispose();
      mixer?.stopAllAction();
    }
    // The pixels come bottom row first.
    const big = document.createElement("canvas");
    big.width = big.height = DRAWN;
    const context = big.getContext("2d")!;
    const image = context.createImageData(DRAWN, DRAWN);
    const row = DRAWN * 4;
    for (let y = 0; y < DRAWN; y++) image.data.set(pixels.subarray((DRAWN - 1 - y) * row, (DRAWN - y) * row), y * row);
    context.putImageData(image, 0, 0);
    const small = document.createElement("canvas");
    small.width = small.height = SIZE;
    const shrink = small.getContext("2d")!;
    shrink.imageSmoothingQuality = "high";
    shrink.drawImage(big, 0, 0, SIZE, SIZE);
    return small.toDataURL("image/png");
  }

  // What's on the map.

  /// Places the things on the map, moving what moved and fading in what's new.
  #place(state: GameState, now: number, jump: boolean) {
    const letters = markers(state);
    const seen = new Set<string>();
    for (const entity of state.entities) {
      seen.add(entity.id);
      const name = lookName(state, entity);
      const model = this.#models?.look(name, entity.id) ?? null;
      const look = this.tileset.lookOf(state, entity);
      const drawn = model ? `model:${model.name}` : look ? `${look.sheet}:${look.index}` : `token:${entity.kind}:${colour(state, entity)}:${letters.get(entity.id) ?? ""}`;
      const key = `${drawn}|${entity.id === this.#me}`;
      let shown = this.#shown.get(entity.id);
      if (shown && shown.key !== key) {
        this.#remove(shown);
        shown = undefined;
      }
      const at = { x: entity.x, y: entity.y };
      if (!shown || shown.gone !== null) {
        if (shown) this.#remove(shown);
        const made = model ? this.#makeModel(state, entity, model, key, at) : this.#make(state, entity, look, letters.get(entity.id) ?? "", key, at);
        made.born = jump || this.#still ? 0 : now;
        this.#shown.set(entity.id, made);
        continue;
      }
      const current = this.#position(shown, now);
      shown.entity = entity;
      shown.from = jump || this.#still ? at : current;
      shown.to = at;
      shown.moved = now;
    }
    for (const shown of this.#shown.values()) {
      if (!seen.has(shown.entity.id) && shown.gone === null) {
        if (this.#still) this.#remove(shown);
        else shown.gone = now;
      }
    }
  }

  /// Something drawn as a picture.
  #make(state: GameState, entity: Entity, look: TileRef | null, letter: string, key: string, at: { x: number; y: number }): Shown {
    const living = entity.kind === "player" || entity.kind === "monster" || entity.kind === "npc";
    const size = living ? CREATURE : ITEM;
    // A sprite two cells high, like a person or a cryo pod, stands twice as tall.
    const tall = look?.top !== undefined;
    const height = tall ? size * 2 : size;
    const texture = look ? (tall ? this.#tallTexture(look) : this.#texture(look)) : token(entity, colour(state, entity), letter);
    const material = this.#lit({ map: texture, transparent: true, alphaTest: 0.35, side: THREE.DoubleSide }, at);
    material.userData.base = new THREE.Color(1, 1, 1);
    // A place without a picture is a mark lying on the ground; the rest stand.
    const flat = !look && entity.kind === "feature";
    const geometry = flat ? new THREE.PlaneGeometry(0.7, 0.7).rotateX(-Math.PI / 2).translate(0, 0.015, 0) : new THREE.PlaneGeometry(size, height).translate(0, height / 2, 0);
    const mesh = new THREE.Mesh(geometry, material);
    mesh.renderOrder = 2;
    this.#things.add(mesh);
    const ghost = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial({ map: texture, transparent: true, opacity: flat ? 0 : 0.32, depthTest: false, depthWrite: false, color: 0xb8c4ff }));
    ghost.renderOrder = 5;
    this.#things.add(ghost);
    return { ...this.#marks(state, entity, living, size), entity, from: at, to: at, moved: 0, born: 0, gone: null, hit: null, lunge: null, seed: Math.random() * 10, object: mesh, materials: [material], billboard: !flat, acting: null, ghost, sparkle: this.#sparkle(entity), hovers: false, size: flat ? 0 : size, height: flat ? 0 : height, key };
  }

  /// Something drawn as a model, animated if it has a skeleton.
  #makeModel(state: GameState, entity: Entity, model: Model, key: string, at: { x: number; y: number }): Shown {
    const living = entity.kind === "player" || entity.kind === "monster" || entity.kind === "npc";
    const object = model.animated ? cloneSkinned(model.object) : model.object.clone(true);
    const materials = this.#ownMaterials(object, { x: at.x + 0.5, y: at.y + 0.5 }, living ? rimColour(state, entity) : null);
    object.traverse((child) => child.layers.enable(GHOSTS));
    this.#things.add(object);
    let acting: Acting | null = null;
    if (model.clips.length) {
      const mixer = new THREE.AnimationMixer(object);
      const actions: Acting["actions"] = {};
      for (const move of ["idle", "walk", "hit", "dead"] as const) {
        const clip = model.clips.find((candidate) => candidate.name === model.moves[move]);
        if (!clip) continue;
        const action = mixer.clipAction(clip);
        if (move === "hit" || move === "dead") {
          action.setLoop(THREE.LoopOnce, 1);
          action.clampWhenFinished = move === "dead";
        }
        actions[move] = action;
      }
      // Facing the camera's side to begin with, as the pictures do.
      acting = { mixer, actions, doing: null, facing: AZIMUTH };
      mixer.addEventListener("finished", (event) => {
        if (acting && event.action === actions.hit) acting.doing = null;
      });
    }
    const hovers = living && HOVERS.test(`${lookName(state, entity) ?? ""} ${model.name}`);
    const shown: Shown = { ...this.#marks(state, entity, living, 0.6), entity, from: at, to: at, moved: 0, born: 0, gone: null, hit: null, lunge: null, seed: Math.random() * 10, object, materials, billboard: false, acting, ghost: null, sparkle: this.#sparkle(entity), hovers, size: 0.6, height: model.height, key };
    object.rotation.y = living ? AZIMUTH : ((at.x * 3 + at.y) % 4) * (Math.PI / 2);
    return shown;
  }

  /// A creature's shadow, and a player's ring.
  #marks(state: GameState, entity: Entity, living: boolean, size: number): { shadow: THREE.Mesh | null; ring: THREE.Mesh | null } {
    const shadow = living ? blob(0, 0, size * 0.75) : null;
    if (shadow) this.#things.add(shadow);
    let ring: THREE.Mesh | null = null;
    if (entity.kind === "player") {
      const me = entity.id === this.#me;
      // Yours is brighter than white, so it glows, and it breathes (`#things3d`).
      const tint = new THREE.Color(colour(state, entity)).multiplyScalar(me ? 1.5 : 1);
      ring = new THREE.Mesh(new THREE.RingGeometry(me ? 0.35 : 0.38, 0.45, 40).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ color: tint, transparent: true, opacity: me ? 0.95 : 0.65, depthWrite: false }));
      ring.userData.me = me;
      this.#things.add(ring);
    }
    return { shadow, ring };
  }

  #remove(shown: Shown) {
    shown.acting?.mixer.stopAllAction();
    for (const object of [shown.object, shown.ghost, shown.shadow, shown.ring, shown.sparkle]) {
      if (!object) continue;
      this.#things.remove(object);
    }
    shown.sparkle?.material.dispose();
    for (const object of [shown.ghost, shown.shadow, shown.ring]) {
      if (!object) continue;
      if (object !== shown.ghost) object.geometry.dispose();
      (object.material as THREE.Material).dispose();
    }
    if (shown.billboard || !shown.acting) {
      shown.object.traverse((child) => {
        if (child instanceof THREE.Mesh && !shared(child.geometry)) child.geometry.dispose();
      });
    }
    for (const material of shown.materials) material.dispose();
    this.#shown.delete(shown.entity.id);
  }

  #position(shown: Shown, now: number) {
    const t = Math.min(1, (now - shown.moved) / TWEEN_MS);
    const eased = t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
    return { x: shown.from.x + (shown.to.x - shown.from.x) * eased, y: shown.from.y + (shown.to.y - shown.from.y) * eased };
  }

  /// Starts a character doing something, fading from what it was doing.
  #act(shown: Shown, move: Move) {
    const acting = shown.acting;
    if (!acting || acting.doing === move) return;
    const next = acting.actions[move] ?? (move === "dead" ? null : acting.actions.idle);
    if (!next) return;
    const previous = acting.doing ? acting.actions[acting.doing] : null;
    next.reset().play();
    if (previous && previous !== next) next.crossFadeFrom(previous, this.#still ? 0 : 0.2, false);
    acting.doing = move;
  }

  // The camera.

  #aim(azimuth: number, polar: number) {
    const target = this.#controls.target;
    const distance = 60;
    this.#camera.position.set(target.x + distance * Math.sin(polar) * Math.sin(azimuth), target.y + distance * Math.cos(polar), target.z + distance * Math.sin(polar) * Math.cos(azimuth));
    this.#camera.lookAt(target);
    this.#controls.update();
  }

  /// The zoom that shows the whole map the party knows, from where the camera is.
  #fit() {
    const state = this.#state;
    if (!state) return;
    this.#resize();
    this.#camera.updateMatrixWorld();
    const corner = new THREE.Vector3();
    const known = knownArea(state);
    let [minX, maxX, minY, maxY] = [Infinity, -Infinity, Infinity, -Infinity];
    for (const [x, z] of [[known.left, known.top], [known.right, known.top], [known.left, known.bottom], [known.right, known.bottom]] as const) {
      for (const y of [0, 1.2]) {
        corner.set(x, y, z).applyMatrix4(this.#camera.matrixWorldInverse);
        [minX, maxX, minY, maxY] = [Math.min(minX, corner.x), Math.max(maxX, corner.x), Math.min(minY, corner.y), Math.max(maxY, corner.y)];
      }
    }
    const width = this.#camera.right - this.#camera.left;
    const height = this.#camera.top - this.#camera.bottom;
    this.#fitZoom = Math.min(width / (maxX - minX), height / (maxY - minY)) * 0.96;
    this.#controls.minZoom = this.#fitZoom * 0.4;
    this.#controls.maxZoom = this.#fitZoom * 6;
  }

  #resize() {
    const width = Math.max(1, this.canvas.clientWidth);
    const height = Math.max(1, this.canvas.clientHeight);
    const size = this.#renderer.getSize(new THREE.Vector2());
    if (size.x !== width || size.y !== height) {
      this.#renderer.setSize(width, height, false);
      this.#composer.setPixelRatio(this.#renderer.getPixelRatio());
      this.#composer.setSize(width, height);
      this.#dirty = true;
    }
    const aspect = width / height;
    if (this.#camera.right !== aspect) {
      this.#camera.left = -aspect;
      this.#camera.right = aspect;
      this.#camera.top = 1;
      this.#camera.bottom = -1;
      this.#camera.updateProjectionMatrix();
      const zoomed = this.#camera.zoom / (this.#fitZoom || 1);
      this.#fit();
      this.#camera.zoom = this.#fitZoom * zoomed;
      this.#camera.updateProjectionMatrix();
    }
  }

  // Drawing.

  #loop() {
    if (this.#frame || !this.#visible) return;
    const tick = (time: number) => {
      this.#frame = 0;
      if (!this.#visible || document.hidden) return;
      const busy = this.#draw(time);
      if (busy || !this.#still) this.#frame = requestAnimationFrame(tick);
    };
    this.#frame = requestAnimationFrame(tick);
  }

  /// Draws a frame if anything changed. True while something is still moving.
  #draw(now: number): boolean {
    const state = this.#state;
    if (!state) return false;
    if (this.#stale) {
      this.#stale = false;
      this.#build(state);
      this.#place(state, now, false);
      this.#portraits(state);
    }
    this.#resize();
    let busy = false;
    const delta = this.#lastFrame ? Math.min(0.1, (now - this.#lastFrame) / 1000) : 0;
    this.#lastFrame = now;

    if (this.#turn) {
      const t = this.#turn.start === 0 ? 1 : Math.min(1, (now - this.#turn.start) / 420);
      const e = 1 - (1 - t) ** 3;
      this.#aim(this.#turn.from + (this.#turn.to - this.#turn.from) * e, this.#turn.polarFrom + (this.#turn.polarTo - this.#turn.polarFrom) * e);
      if (t >= 1) this.#turn = null;
      busy = true;
      this.#dirty = true;
    }
    if (this.#controls.update()) busy = true;

    // The light, again whenever it flickers: about 30 times a second.
    const map = this.#lightMap;
    const seconds = (now - this.#start) / 1000;
    if (map && (this.#lastLight < 0 || (map.moving && !this.#still && seconds - this.#lastLight > 1 / 30))) {
      const data = map.frame(seconds, this.#still);
      const texture = this.#light.value;
      if (!texture || this.#lightData.length !== data.length) {
        texture?.dispose();
        this.#lightData = new Uint8Array(data.length);
        this.#lightData.set(data);
        const fresh = new THREE.DataTexture(this.#lightData, map.width, map.height, THREE.RGBAFormat);
        fresh.magFilter = THREE.LinearFilter;
        fresh.minFilter = THREE.LinearFilter;
        fresh.needsUpdate = true;
        this.#light.value = fresh;
      } else {
        this.#lightData.set(data);
        texture.needsUpdate = true;
      }
      this.#lastLight = seconds;
      this.#dirty = true;
    }
    if (map?.moving && !this.#still) busy = true;
    if (this.#haloList.length && !this.#still) this.#flicker(seconds);

    const living = this.#things3d(now, seconds, delta);
    if (living.busy) busy = true;
    if (this.#fadeTrees(living.list)) busy = true;
    if (this.#cutWalls(living.list)) busy = true;
    if (this.#projectiles.update(now)) busy = true;
    if (this.#particles.update(now, delta, this.#pixelsPerUnit())) busy = true;
    // Water moves, lava breathes, and the weather falls.
    if (!this.#still) {
      this.#time.value = seconds;
      if (this.#water) busy = true;
      for (const { material, base } of this.#glowing) material.color.copy(base).multiplyScalar(0.85 + 0.15 * Math.sin(seconds * 1.7));
      if (this.#glowing.length) busy = true;
      if (this.#weather.update(seconds, delta)) busy = true;
    }

    if (busy) this.#dirty = true;
    if (this.#dirty) {
      this.#render(living.list.some((someone) => !someone.billboard));
      this.#dirty = false;
      this.onFrame?.(this.#project, this.#positionOf);
    }
    return busy || this.#turn !== null;
  }

  /// The scene. With models on the map, in three steps: the map; then everyone's
  /// model faintly, only where the map hides them; then everyone as they are.
  #render(ghosts: boolean) {
    this.#ghosts = ghosts;
    this.#composer.render();
  }

  /// Draws the scene into the composer's buffer: the steps `#render` describes.
  #drawScene() {
    const ghosts = this.#ghosts;
    // The backdrop is cleared to with no alpha, so the grade leaves it as it is.
    this.#renderer.setClearColor(this.#backdrop, 0);
    if (!ghosts) {
      this.#renderer.render(this.#scene, this.#camera);
      return;
    }
    this.#things.visible = false;
    this.#renderer.render(this.#scene, this.#camera);
    this.#things.visible = true;
    this.#renderer.autoClear = false;
    this.#scene.overrideMaterial = this.#ghost;
    this.#camera.layers.set(GHOSTS);
    this.#renderer.render(this.#scene, this.#camera);
    this.#camera.layers.set(0);
    this.#scene.overrideMaterial = null;
    this.#static.visible = false;
    this.#renderer.render(this.#scene, this.#camera);
    this.#static.visible = true;
    this.#renderer.autoClear = true;
  }

  /// Moves, turns, animates and fades everything on the map for this frame. Says
  /// where the living stand, for the trees and walls in front of them.
  #things3d(now: number, seconds: number, delta: number): { busy: boolean; list: { x: number; z: number; size: number; height: number; billboard: boolean }[] } {
    // Pictures turn about their upright to face the camera; seen from high above
    // they lean back so they still show.
    const yaw = Math.atan2(this.#camera.position.x - this.#controls.target.x, this.#camera.position.z - this.#controls.target.z);
    const lean = Math.max(0, 0.95 - this.#controls.getPolarAngle()) * 0.95;
    const list: { x: number; z: number; size: number; height: number; billboard: boolean }[] = [];
    let busy = false;
    for (const shown of [...this.#shown.values()]) {
      const at = this.#position(shown, now);
      let alpha = Math.min(1, (now - shown.born) / FADE_MS);
      if (shown.gone !== null) {
        alpha = 1 - (now - shown.gone) / FADE_MS;
        if (alpha <= 0) {
          this.#remove(shown);
          continue;
        }
      }
      const moving = now - shown.moved < TWEEN_MS && (shown.from.x !== shown.to.x || shown.from.y !== shown.to.y);
      const isLiving = shown.entity.kind !== "item" && shown.entity.kind !== "feature";
      const down = shown.entity.hp === 0;
      const bob = this.#still || !isLiving || moving || down || !shown.billboard ? 0 : Math.max(0, Math.sin(seconds * 2.2 + shown.seed)) * 0.025;
      let x = at.x + 0.5;
      let z = at.y + 0.5;
      if (shown.lunge) {
        const t = (now - shown.lunge.start) / (shown.lunge.end - shown.lunge.start);
        if (t >= 1) shown.lunge = null;
        else if (t > 0) {
          const reach = Math.sin(Math.PI * t) * 0.38;
          x += shown.lunge.dx * reach;
          z += shown.lunge.dz * reach;
        }
        busy = true;
      }
      // On high ground, a step up; flying, well up, bobbing.
      const base = this.#baseAt(this.#state!, Math.round(at.x), Math.round(at.y));
      const hover = shown.hovers && !down ? 0.22 + (this.#still ? 0 : Math.sin(seconds * 1.8 + shown.seed) * 0.06) : 0;
      if (hover && !this.#still) busy = true;
      shown.object.position.set(x, base + bob + hover, z);
      shown.ghost?.position.copy(shown.object.position);
      if (shown.billboard) {
        shown.object.rotation.set(-lean, yaw, 0, "YXZ");
        shown.ghost?.rotation.copy(shown.object.rotation);
      }
      if (shown.acting) {
        if (this.#animate(shown, moving, down, delta)) busy = true;
      }
      shown.shadow?.position.set(x, base + 0.012, z);
      shown.ring?.position.set(x, base + 0.02, z);
      if (shown.ring?.userData.me && !this.#still) {
        shown.ring.scale.setScalar(1 + Math.sin(seconds * 2.6) * 0.06);
        busy = true;
      }
      if (shown.sparkle) {
        const twinkle = this.#still ? 1 : Math.max(0, Math.sin(seconds * 2.3 + shown.seed * 3));
        shown.sparkle.position.set(x + 0.12, base + Math.max(0.25, shown.height) + 0.08, z);
        shown.sparkle.scale.setScalar(0.08 + 0.2 * twinkle);
        shown.sparkle.material.opacity = alpha * twinkle;
        shown.sparkle.material.rotation = seconds * 0.8 + shown.seed;
        if (!this.#still) busy = true;
      }
      if (shown.ghost) (shown.ghost.material as THREE.MeshBasicMaterial).opacity = shown.size > 0 ? 0.32 * alpha : 0;
      if (this.#colour(shown, now, x, z, alpha, down && !shown.acting?.actions.dead)) busy = true;
      if (shown.size > 0 || !shown.billboard) list.push({ x, z, size: shown.billboard ? shown.size : 0.6, height: shown.height, billboard: shown.billboard });
      if (alpha < 1 || moving || bob) busy = true;
    }
    return { busy, list };
  }

  /// Turns a character the way it's going, and plays what it's doing: walking,
  /// flinching, fallen or standing. True while it's still moving.
  #animate(shown: Shown, moving: boolean, down: boolean, delta: number): boolean {
    const acting = shown.acting!;
    if (moving) {
      const goal = Math.atan2(shown.to.x - shown.from.x, shown.to.y - shown.from.y);
      acting.facing = nearest(acting.facing, goal);
      acting.facing += (goal + Math.round((acting.facing - goal) / (Math.PI * 2)) * Math.PI * 2 - acting.facing) * (this.#still ? 1 : 0.25);
    }
    shown.object.rotation.y = acting.facing;
    if (down) this.#act(shown, "dead");
    else if (moving) this.#act(shown, "walk");
    else if (acting.doing !== "hit") this.#act(shown, "idle");
    acting.mixer.update(this.#still ? 0 : delta);
    return !this.#still;
  }

  /// A thing's colour and light this frame: a hit flashes, the fallen are grey, and
  /// it fades in and out. True while a flash lasts.
  #colour(shown: Shown, now: number, x: number, z: number, alpha: number, grey: boolean): boolean {
    let flash: { colour: THREE.Color; amount: number } | null = null;
    if (shown.hit) {
      const t = (now - shown.hit.at) / HIT_MS;
      if (t >= 0 && !shown.hit.acted) {
        shown.hit.acted = true;
        // Sparks fly from a blow; healing rises round the feet.
        const at = shown.object.position;
        if (shown.hit.hurt) {
          this.#act(shown, "hit");
          if (!this.#still) this.#particles.burst("sparks", new THREE.Vector3(at.x, at.y + Math.max(0.25, shown.height * 0.55), at.z), now, { floor: at.y });
        } else if (!this.#still) {
          this.#particles.burst("heal", at.clone(), now, { floor: at.y });
        }
      }
      if (t < 0) flash = { colour: shown.hit.colour, amount: 0 };
      else if (t < 1) flash = { colour: shown.hit.colour, amount: 0.8 * (1 - t) };
      else shown.hit = null;
    }
    const { tint, faded } = conditionLook(shown.entity);
    const shownAlpha = alpha * faded;
    for (const material of shown.materials) {
      (material.userData.fixed as { value: THREE.Vector3 }).value.set(x, z, 1);
      material.opacity = shownAlpha;
      if (!shown.billboard) material.transparent = shownAlpha < 1;
      const base = material.userData.base as THREE.Color;
      material.color.copy(base);
      if (grey) material.color.multiply(new THREE.Color(0.55, 0.55, 0.6));
      else if (tint) material.color.lerp(tint, 0.35);
      if (flash) material.color.lerp(flash.colour, flash.amount);
      const rim = material.userData.rim as { value: THREE.Color } | null;
      if (rim) rim.value.copy(material.userData.rimBase as THREE.Color).multiplyScalar(grey ? 0 : shownAlpha);
    }
    return flash !== null;
  }

  /// Trees fade where they stand in front of someone; pictures of them turn to the
  /// camera. True while one is still fading.
  #fadeTrees(living: { x: number; z: number; height: number }[]): boolean {
    const yaw = Math.atan2(this.#camera.position.x - this.#controls.target.x, this.#camera.position.z - this.#controls.target.z);
    const lean = Math.max(0, 0.95 - this.#controls.getPolarAngle()) * 0.95;
    const v = new THREE.Vector3();
    const w = new THREE.Vector3();
    const aspect = this.canvas.clientWidth / Math.max(1, this.canvas.clientHeight);
    let busy = false;
    for (const tree of this.#trees) {
      if (tree.billboard) tree.object.rotation.set(-lean, yaw, 0, "YXZ");
      v.set(tree.x, tree.height / 2, tree.z).project(this.#camera);
      const middle = { x: v.x, y: v.y };
      const reach = Math.abs(v.set(tree.x, tree.height, tree.z).project(this.#camera).y - middle.y) * 2;
      let covered = false;
      for (const someone of living) {
        w.set(someone.x, someone.height / 2, someone.z).project(this.#camera);
        if (Math.abs(middle.x - w.x) * aspect < reach * 0.5 && Math.abs(middle.y - w.y) < reach * 0.6 && this.#toCamera(tree.x, tree.z) < this.#toCamera(someone.x, someone.z)) covered = true;
      }
      const goal = covered ? SEE_THROUGH : 1;
      if (Math.abs(tree.fade - goal) > 0.01) {
        tree.fade += (goal - tree.fade) * (this.#still ? 1 : 0.2);
        busy = true;
      } else {
        tree.fade = goal;
      }
      for (const material of tree.materials) {
        material.opacity = tree.fade;
        material.depthWrite = tree.fade > 0.95;
        if (tree.billboard) material.alphaTest = tree.fade < 0.95 ? 0.05 : 0.4;
        else material.transparent = tree.fade < 0.99;
      }
    }
    return busy;
  }

  /// Walls and rock between the camera and someone are cut down to stubs, so a
  /// room shows from any side. True while one is still moving.
  #cutWalls(living: { x: number; z: number; size: number; height: number }[]): boolean {
    const boxes = living.map((someone) => ({ ...screenBox(this.#camera, someone.x, someone.z, someone.size, someone.height), distance: this.#toCamera(someone.x, someone.z) }));
    let busy = false;
    for (const block of this.#cuttables) {
      const near = this.#toCamera(block.x, block.z);
      const wall = screenBox(this.#camera, block.x, block.z, block.width, block.height);
      const covers = boxes.some((someone) => someone.distance > near + 0.2 && overlap(wall, someone));
      const goal = covers ? CUT_DOWN : 1;
      if (Math.abs(block.cut - goal) < 0.01) {
        if (block.cut === goal) continue;
        block.cut = goal;
      } else {
        block.cut += (goal - block.cut) * (this.#still ? 1 : 0.25);
        busy = true;
      }
      block.apply(block.cut);
    }
    return busy;
  }

  /// How many pixels of the drawing buffer one map unit is, at this zoom.
  #pixelsPerUnit(): number {
    const height = this.#renderer.getDrawingBufferSize(new THREE.Vector2()).y;
    return (height * this.#camera.zoom) / Math.max(0.001, this.#camera.top - this.#camera.bottom);
  }

  #toCamera(x: number, z: number): number {
    return new THREE.Vector3(x, 0.4, z).distanceTo(this.#camera.position);
  }

  readonly #project: Project = (x, y, height = 0) => {
    const point = new THREE.Vector3(x, height, y).project(this.#camera);
    return { left: ((point.x + 1) / 2) * this.canvas.clientWidth, top: ((1 - point.y) / 2) * this.canvas.clientHeight, shown: point.z < 1 && point.z > -1 };
  };

  readonly #positionOf = (id: string) => {
    const shown = this.#shown.get(id);
    if (!shown) return null;
    const at = this.#position(shown, performance.now());
    return { x: at.x + 0.5, y: at.y + 0.5, height: shown.height, base: this.#state ? this.#baseAt(this.#state, Math.round(at.x), Math.round(at.y)) : 0 };
  };
}

/// The squares the party knows, in map units: everything but darkness, or the
/// whole map if that's all there is.
function knownArea(state: GameState): { left: number; top: number; right: number; bottom: number } {
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity];
  state.rows.forEach((row, y) => {
    for (let x = 0; x < row.length; x++) {
      if (row[x] === " ") continue;
      [left, top, right, bottom] = [Math.min(left, x), Math.min(top, y), Math.max(right, x + 1), Math.max(bottom, y + 1)];
    }
  });
  return left === Infinity ? { left: 0, top: 0, right: state.width, bottom: state.height } : { left, top, right, bottom };
}

function add<T>(map: Map<string, T[]>, key: string, value: T) {
  map.set(key, [...(map.get(key) ?? []), value]);
}

/// Standing at (x, z), turned by `turn`, and `height` times as tall.
function at(x: number, z: number, turn: number, height = 1): THREE.Matrix4 {
  return new THREE.Matrix4().makeTranslation(x, 0, z).multiply(new THREE.Matrix4().makeRotationY(turn)).multiply(new THREE.Matrix4().makeScale(1, height, 1));
}

/// Squashed to `cut` of its height.
function squash(cut: number): THREE.Matrix4 {
  return new THREE.Matrix4().makeScale(1, Math.max(cut, 0.001), 1);
}

/// A little off a square's centre, so a wood doesn't look planted in rows.
function offCentre(x: number, y: number): { tx: number; tz: number } {
  return { tx: x + 0.5 + (((x * 17) % 5) - 2) * 0.04, tz: y + 0.5 + (((y * 11) % 5) - 2) * 0.04 };
}

function blockMatrix(x: number, y: number, height: number): THREE.Matrix4 {
  return new THREE.Matrix4().makeTranslation(x + 0.5, 0, y + 0.5).multiply(new THREE.Matrix4().makeScale(1, Math.max(height, 0.001), 1));
}

/// Where something `width` across and `height` tall, standing at (x, z), is on the
/// screen, in the camera's -1 to 1 units.
function screenBox(camera: THREE.Camera, x: number, z: number, width: number, height = width): { left: number; right: number; top: number; bottom: number } {
  const point = new THREE.Vector3();
  let [left, right, top, bottom] = [Infinity, -Infinity, -Infinity, Infinity];
  const half = width / 2;
  for (const [dx, dz] of [[-half, -half], [half, -half], [-half, half], [half, half]] as const) {
    for (const y of [0, height]) {
      point.set(x + dx, y, z + dz).project(camera);
      [left, right, top, bottom] = [Math.min(left, point.x), Math.max(right, point.x), Math.max(top, point.y), Math.min(bottom, point.y)];
    }
  }
  return { left, right, top, bottom };
}

/// Whether two screen boxes overlap by more than a sliver.
function overlap(a: ReturnType<typeof screenBox>, b: ReturnType<typeof screenBox>): boolean {
  const width = Math.min(a.right, b.right) - Math.max(a.left, b.left);
  const height = Math.min(a.top, b.top) - Math.max(a.bottom, b.bottom);
  return width > (b.right - b.left) * 0.15 && height > (b.top - b.bottom) * 0.15;
}

/// The angle nearest `from` that faces the same way as `to`, so a turn back to
/// the start never goes the long way round.
function nearest(from: number, to: number): number {
  const turn = Math.PI * 2;
  return to + Math.round((from - to) / turn) * turn;
}

/// A soft round shadow lying on the ground.
function blob(x: number, z: number, size: number, base = 0): THREE.Mesh {
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(size, size * 0.6).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ map: radial("rgba(0,0,0,0.5)"), transparent: true, depthWrite: false }));
  mesh.position.set(x, base + 0.012, z);
  return mesh;
}

/// How a character's conditions show on the map: a tint (green for poison, blue for
/// frozen, and so on), and faded when hidden or invisible.
const TINTS: [RegExp, THREE.Color][] = [
  [/poison|sick|diseas/, new THREE.Color(0x6fdc4a)],
  [/frozen|chill|slow/, new THREE.Color(0x8fd0ff)],
  [/burn|fire|on fire/, new THREE.Color(0xff7a2a)],
  [/charm|enthrall/, new THREE.Color(0xff8ad8)],
  [/fright|fear|terrif/, new THREE.Color(0xb59aff)],
  [/stun|daze|paraly|petrif|restrain|grappl|asleep|sleep|unconscious/, new THREE.Color(0xd8d8a0)],
  [/bless|inspir|haste|shield|protect|rage/, new THREE.Color(0xffe08a)],
];
function conditionLook(entity: Entity): { tint: THREE.Color | null; faded: number } {
  const conditions = (entity.sheet?.conditions ?? []).join(" ").toLowerCase();
  if (!conditions) return { tint: null, faded: 1 };
  const tint = TINTS.find(([pattern]) => pattern.test(conditions))?.[1] ?? null;
  return { tint, faded: /hidden|invisib|stealth|sneak/.test(conditions) ? 0.45 : 1 };
}

/// The footstep for a kind of ground: on wood, splashing, or plain.
function stepOn(char: string): string {
  if (char === "w" || char === "r" || char === "b") return "wood";
  if (char === "~" || char === "W" || char === "m" || char === "S" || char === "s") return "wet";
  return "step";
}

/// Standing at (x, y, z), turned by `turn`, at `scale` times its size.
function placedAt(x: number, y: number, z: number, turn: number, scale: number): THREE.Matrix4 {
  return new THREE.Matrix4().makeTranslation(x, y, z).multiply(new THREE.Matrix4().makeRotationY(turn)).multiply(new THREE.Matrix4().makeScale(scale, scale, scale));
}

/// A number from 0 to 1 that depends only on its arguments, for scenery that stays
/// where it is.
function noise(x: number, y: number, i: number, salt: number): number {
  const value = Math.sin(x * 12.9898 + y * 78.233 + i * 37.719 + salt * 4.581) * 43758.5453;
  return value - Math.floor(value);
}

/// A colour as written, taken as it should look on screen, as the map's colours are.
function screenColour(hex: string): THREE.Color {
  return new THREE.Color().setStyle(hex, THREE.LinearSRGBColorSpace);
}

/// Draws the scene into the composer's buffer, as the first of its passes.
class Draw extends Pass {
  readonly #draw: () => void;
  constructor(draw: () => void) {
    super();
    this.#draw = draw;
    this.needsSwap = false;
  }
  override render(renderer: THREE.WebGLRenderer, _write: THREE.WebGLRenderTarget, read: THREE.WebGLRenderTarget) {
    renderer.setRenderTarget(read);
    this.#draw();
  }
}

/// Three hard steps of light, for characters drawn as a cartoon's.
function toonRamp(): THREE.DataTexture {
  const texture = new THREE.DataTexture(new Uint8Array([120, 120, 120, 255, 190, 190, 190, 255, 255, 255, 255, 255]), 3, 1, THREE.RGBAFormat);
  texture.minFilter = THREE.NearestFilter;
  texture.magFilter = THREE.NearestFilter;
  texture.generateMipmaps = false;
  texture.needsUpdate = true;
  return texture;
}

/// A cartoon-shaded copy of a kit material.
function toon(source: THREE.MeshLambertMaterial, ramp: THREE.Texture): THREE.MeshToonMaterial {
  const material = new THREE.MeshToonMaterial({
    map: source.map,
    color: source.color,
    vertexColors: source.vertexColors,
    transparent: source.transparent,
    opacity: source.opacity,
    alphaTest: source.alphaTest,
    side: source.side,
    emissive: source.emissive,
    emissiveMap: source.emissiveMap,
    gradientMap: ramp,
  });
  material.name = source.name;
  material.userData.glows = source.userData.glows;
  return material;
}

/// The colour a character's edges are lit in: a player's own colour, a monster's
/// a warning red, anyone else's a soft warm white.
function rimColour(state: GameState, entity: Entity): THREE.Color {
  if (entity.kind === "player") return new THREE.Color(playerColour(state, entity.id)).multiplyScalar(0.8);
  if (entity.kind === "monster") return new THREE.Color(0xff5040).multiplyScalar(0.6);
  return new THREE.Color(0xfff2d8).multiplyScalar(0.35);
}

/// The colour of a spell's swirl and burst, by its kind (past 1, so it blooms).
const SWIRLS: Partial<Record<Effect["kind"], [number, number, number]>> = {
  fire: [2.6, 1.2, 0.35],
  frost: [1.1, 1.9, 2.6],
  magic: [1.8, 1.1, 2.6],
  lightning: [1.6, 1.9, 2.8],
};

/// Creatures that fly or float, by their look or model, so they hover.
const HOVERS = /\b(bat|bats|ghost|wisp|spirit|wraith|phantom|spectre|specter|eye|flier|flyer|fairy|pixie|sprite|drone|harpy|imp|gargoyle|dragon|wyvern|bird|owl|crow|raven|eagle|hawk|bee|wasp|butterfly|moth|jellyfish|beholder)\b/i;

let stars: THREE.Texture | null = null;
/// A four-pointed twinkle.
function star(): THREE.Texture {
  if (stars) return stars;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 64;
  const context = canvas.getContext("2d")!;
  const glow = context.createRadialGradient(32, 32, 0, 32, 32, 14);
  glow.addColorStop(0, "rgba(255,255,255,1)");
  glow.addColorStop(1, "rgba(255,255,255,0)");
  context.fillStyle = glow;
  context.fillRect(0, 0, 64, 64);
  context.fillStyle = "rgba(255,255,255,0.95)";
  context.beginPath();
  for (let i = 0; i < 8; i++) {
    const angle = (i / 8) * Math.PI * 2;
    const reach = i % 2 ? 5 : 30;
    context.lineTo(32 + Math.cos(angle) * reach, 32 + Math.sin(angle) * reach);
  }
  context.closePath();
  context.fill();
  stars = new THREE.CanvasTexture(canvas);
  return stars;
}

const radials = new Map<string, THREE.Texture>();
/// A round gradient, from `colour` in the middle to clear at the edge.
function radial(colour: string): THREE.Texture {
  let texture = radials.get(colour);
  if (!texture) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 64;
    const context = canvas.getContext("2d")!;
    const gradient = context.createRadialGradient(32, 32, 0, 32, 32, 32);
    gradient.addColorStop(0, colour);
    gradient.addColorStop(1, "rgba(0,0,0,0)");
    context.fillStyle = gradient;
    context.fillRect(0, 0, 64, 64);
    texture = new THREE.CanvasTexture(canvas);
    radials.set(colour, texture);
  }
  return texture;
}

/// A token for something without a picture: a coloured circle for creatures, a
/// square for items, a diamond for places, with its letter from the key.
function token(entity: Entity, fill: string, letter: string): THREE.Texture {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 64;
  const context = canvas.getContext("2d")!;
  context.fillStyle = fill;
  context.strokeStyle = "rgba(0,0,0,0.6)";
  context.lineWidth = 3;
  context.beginPath();
  if (entity.kind === "item") context.rect(14, 14, 36, 36);
  else if (entity.kind === "feature") context.moveTo(32, 6), context.lineTo(58, 32), context.lineTo(32, 58), context.lineTo(6, 32), context.closePath();
  else context.arc(32, 36, 22, 0, Math.PI * 2);
  context.fill();
  context.stroke();
  context.fillStyle = "#111";
  context.font = "bold 26px system-ui, sans-serif";
  context.textAlign = "center";
  context.textBaseline = "middle";
  context.fillText(letter, 32, entity.kind === "feature" ? 33 : 37);
  return new THREE.CanvasTexture(canvas);
}
