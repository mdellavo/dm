// The map in 3D, with three.js: floors as flat tiles, walls and rock as blocks with
// textures on every side, and trees, creatures and things as pictures that turn to
// face the camera. It turns, tilts, zooms and pans (`OrbitControls`).
//
// Light is the 2D map's: the same light texture (`lighting.ts`), two texels a
// square, multiplied into everything by a few lines added to three's shaders, so
// the sky, torches, fires and the fog's memory look as they do in 2D. A wall's side
// takes the light of the square it faces; a picture takes its own square's.
//
// The HTML over the map (badges, floating words) is placed each frame through
// `onFrame`, which can say where any point on the map is on the screen.

import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { colour, markers } from "../look";
import type { Tileset, TileRef } from "../tileset";
import type { Entity, GameState } from "../types";
import { happenings } from "./happenings";
import { LightMap } from "./lighting";
import { TWEEN_MS } from "./renderer";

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

/// Where something is on the screen, in CSS pixels from the map's top left, and
/// whether it's in front of the camera.
export type Project = (x: number, y: number, height?: number) => { left: number; top: number; shown: boolean };

interface Shown {
  entity: Entity;
  from: { x: number; y: number };
  to: { x: number; y: number };
  moved: number;
  born: number;
  gone: number | null;
  hit: { at: number; colour: THREE.Color } | null;
  seed: number;
  mesh: THREE.Mesh;
  material: THREE.MeshBasicMaterial;
  shadow: THREE.Mesh | null;
  ring: THREE.Mesh | null;
  /// The same picture drawn faintly through walls, so nobody is lost behind one.
  ghost: THREE.Mesh;
  size: number;
  /// How tall its picture stands: its size, or twice that for a two-cell sprite.
  height: number;
  /// What its picture was made from, to know when to make it again.
  key: string;
}

/// A wall or rock: one instance of its set, and how far it's cut down right now.
interface Block {
  mesh: THREE.InstancedMesh;
  index: number;
  x: number;
  y: number;
  height: number;
  cut: number;
}

interface Tree {
  mesh: THREE.Mesh;
  material: THREE.MeshBasicMaterial;
  x: number;
  z: number;
  fade: number;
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
  #lightMap: LightMap | null = null;
  #state: GameState | null = null;
  #me = "";
  #tone: string | null = null;
  #rows = "";
  #shown = new Map<string, Shown>();
  #trees: Tree[] = [];
  #blocks: Block[] = [];
  #picked: THREE.LineLoop | null = null;
  #frame = 0;
  #visible = true;
  #dirty = true;
  #lastLight = -1;
  #fitZoom = 1;
  #turn: { from: number; to: number; polarFrom: number; polarTo: number; start: number } | null = null;
  readonly #start = performance.now();
  readonly #ray = new THREE.Raycaster();
  readonly #ground = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);
  /// Called after each frame, to place the HTML over the map.
  onFrame: ((project: Project, positionOf: (id: string) => { x: number; y: number; height: number } | null) => void) | null = null;

  constructor(
    readonly canvas: HTMLCanvasElement,
    private tileset: Tileset,
  ) {
    this.#renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
    this.#renderer.setPixelRatio(Math.min(devicePixelRatio || 1, 2));
    // Colours are worked in the screen's own space, as the 2D map's are, so the
    // same light texture gives the same result.
    this.#renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
    this.#scene.background = new THREE.Color(tileset.manifest.background ?? "#0c0d10");
    this.#scene.add(this.#static, this.#things);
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
  }

  /// Shows a new state of the world, moving what moved, in a game of `tone`.
  update(state: GameState, me: string, tone: string | null) {
    const now = performance.now();
    const before = this.#state;
    const toneChanged = tone !== this.#tone;
    this.#state = state;
    this.#me = me;
    this.#tone = tone;
    const rows = `${state.width}x${state.height}:${state.rows.join("")}`;
    const newArea = before === null || before.width !== state.width || before.height !== state.height;
    if (rows !== this.#rows) {
      this.#rows = rows;
      this.#build(state);
    }
    if (before !== state || toneChanged) {
      this.#lightMap = new LightMap(state, tone);
      this.#lastLight = -1;
    }
    if (newArea) this.reset(false);
    const hits = before && !this.#still ? happenings(before, state) : [];
    this.#place(state, now, newArea || before === null);
    for (const happening of hits) {
      const shown = this.#shown.get(happening.entity.id);
      if (shown && (happening.kind === "hurt" || happening.kind === "healed")) {
        shown.hit = { at: now, colour: new THREE.Color(happening.kind === "hurt" ? 0xff4a3a : 0x7cf08a) };
      }
    }
    this.#dirty = true;
    this.#loop();
  }

  /// Back to the whole map, seen from the isometric side.
  reset(animate = true) {
    const state = this.#state;
    if (!state) return;
    this.#controls.target.set(state.width / 2, 0, state.height / 2);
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
    const inward = hit?.face ? hit.face.normal.clone().multiplyScalar(-0.01) : new THREE.Vector3();
    const x = Math.floor(point.x + inward.x);
    const y = Math.floor(point.z + inward.z);
    if (x < 0 || y < 0 || x >= state.width || y >= state.height) return null;
    return { x, y };
  }

  /// Marks a square with an outline, or clears the mark.
  pick(square: { x: number; y: number } | null) {
    if (this.#picked) {
      this.#scene.remove(this.#picked);
      this.#picked.geometry.dispose();
      this.#picked = null;
    }
    if (square) {
      const height = this.#state ? this.tileset.solidAt(this.#state.rows[square.y]?.[square.x] ?? " ", square.x, square.y).height : 0;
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
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
    this.#visible = false;
    this.#controls.dispose();
    this.#clear(this.#static);
    this.#clear(this.#things);
    for (const texture of this.#textures.values()) texture.dispose();
    this.#light.value?.dispose();
    this.#renderer.dispose();
  }

  // Building the map.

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

  /// A material lit by the light texture: at each point's own square, or, for a
  /// picture standing up, at the square it stands on (`at`).
  #lit(parameters: THREE.MeshBasicMaterialParameters, at?: { x: number; y: number }): THREE.MeshBasicMaterial {
    const material = new THREE.MeshBasicMaterial(parameters);
    const fixed = { value: new THREE.Vector3(at?.x ?? 0, at?.y ?? 0, at ? 1 : 0) };
    material.userData.fixed = fixed;
    material.onBeforeCompile = (shader) => {
      shader.uniforms.uLight = this.#light;
      shader.uniforms.uSize = this.#size;
      shader.uniforms.uFixed = fixed;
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
        .replace("#include <common>", "#include <common>\nuniform sampler2D uLight;\nuniform vec2 uSize;\nvarying vec2 vLightAt;")
        .replace(
          "#include <opaque_fragment>",
          `vec4 lightHere = texture2D(uLight, vLightAt / uSize);
          vec3 seen = outgoingLight * lightHere.rgb * 2.0;
          float memory = clamp((1.0 - lightHere.a) * 2.0, 0.0, 1.0);
          float luma = dot(outgoingLight, vec3(0.3, 0.59, 0.11));
          outgoingLight = mix(seen, luma * vec3(0.24, 0.26, 0.34), memory);
          #include <opaque_fragment>`,
        );
    };
    material.customProgramCacheKey = () => "lit-by-map";
    return material;
  }

  #clear(group: THREE.Group) {
    group.traverse((object) => {
      if (object instanceof THREE.Mesh || object instanceof THREE.InstancedMesh) {
        object.geometry.dispose();
        for (const material of [object.material].flat()) (material as THREE.Material).dispose();
      }
    });
    group.clear();
  }

  /// The ground, walls, rock, doors and trees: everything that doesn't move.
  #build(state: GameState) {
    this.#clear(this.#static);
    this.#trees = [];
    this.#blocks = [];
    const tops = new Map<string, { x: number; y: number }[]>();
    const blocks = new Map<string, { x: number; y: number; height: number }[]>();
    const add = <T>(map: Map<string, T[]>, key: string, value: T) => map.set(key, [...(map.get(key) ?? []), value]);

    for (let y = 0; y < state.height; y++) {
      for (let x = 0; x < state.width; x++) {
        const char = state.rows[y]?.[x] ?? " ";
        if (char === " ") continue;
        const square = this.tileset.solidAt(char, x, y);
        if (square.side && square.height > 0) {
          // Rock is uneven; walls are all one height.
          const height = char === "^" ? square.height * (0.75 + ((x * 3 + y * 5) % 4) * 0.12) : square.height;
          add(blocks, `${square.side.sheet}:${square.side.index}|${square.top?.sheet}:${square.top?.index}`, { x, y, height });
        } else if (square.top) {
          add(tops, `${square.top.sheet}:${square.top.index}`, { x, y });
        }
        if (square.door) this.#door(state, x, y, square.door);
        if (square.over) this.#tree(x, y, square.over);
        if (char === "*") this.#glow(x, y);
      }
    }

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
        mesh.setMatrixAt(i, blockMatrix(square.x, square.y, square.height));
        this.#blocks.push({ mesh, index: i, x: square.x, y: square.y, height: square.height, cut: 1 });
      });
      this.#static.add(mesh);
    }
    this.#size.value.set(state.width, state.height);
  }

  /// A door: a slab across the gap, turned to run along the wall it sits in.
  #door(state: GameState, x: number, y: number, face: TileRef) {
    const wall = (dx: number, dy: number) => state.rows[y + dy]?.[x + dx] === "#";
    const across = wall(-1, 0) || wall(1, 0);
    const slab = new THREE.Mesh(new THREE.BoxGeometry(across ? 1 : 0.14, 1.05, across ? 0.14 : 1).translate(0, 0.525, 0), this.#lit({ map: this.#texture(face) }));
    slab.position.set(x + 0.5, 0, y + 0.5);
    this.#static.add(slab);
  }

  #tree(x: number, y: number, over: TileRef) {
    const size = TREE * ((over.scale ?? 1) / 1.5);
    const material = this.#lit({ map: this.#texture(over), transparent: true, alphaTest: 0.4, side: THREE.DoubleSide }, { x: x + 0.5, y: y + 0.5 });
    const mesh = new THREE.Mesh(new THREE.PlaneGeometry(size, size).translate(0, size / 2, 0), material);
    // A little off centre, so a wood doesn't look planted in rows.
    const tx = x + 0.5 + (((x * 17) % 5) - 2) * 0.04;
    const tz = y + 0.5 + (((y * 11) % 5) - 2) * 0.04;
    mesh.position.set(tx, 0, tz);
    this.#static.add(mesh);
    this.#static.add(blob(tx, tz, size * 0.7));
    this.#trees.push({ mesh, material, x: tx, z: tz, fade: 1 });
  }

  /// A glowing spot: a soft light lying on the ground, drawn bright whatever the light.
  #glow(x: number, y: number) {
    const glow = new THREE.Mesh(new THREE.PlaneGeometry(1.4, 1.4).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ map: radial("rgba(250,232,140,0.9)"), transparent: true, depthWrite: false, blending: THREE.AdditiveBlending }));
    glow.position.set(x + 0.5, 0.02, y + 0.5);
    glow.userData.glow = true;
    this.#static.add(glow);
  }

  // What's on the map.

  /// Places the things on the map, moving what moved and fading in what's new.
  #place(state: GameState, now: number, jump: boolean) {
    const letters = markers(state);
    const seen = new Set<string>();
    for (const entity of state.entities) {
      seen.add(entity.id);
      const look = this.tileset.lookOf(state, entity);
      const key = `${look ? `${look.sheet}:${look.index}` : `token:${entity.kind}:${colour(state, entity)}:${letters.get(entity.id) ?? ""}`}|${entity.id === this.#me}`;
      let shown = this.#shown.get(entity.id);
      if (shown && shown.key !== key) {
        this.#remove(shown);
        shown = undefined;
      }
      const at = { x: entity.x, y: entity.y };
      if (!shown || shown.gone !== null) {
        if (shown) this.#remove(shown);
        this.#shown.set(entity.id, this.#make(state, entity, look, letters.get(entity.id) ?? "", key, at, jump || this.#still ? 0 : now));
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

  #make(state: GameState, entity: Entity, look: TileRef | null, letter: string, key: string, at: { x: number; y: number }, born: number): Shown {
    const living = entity.kind === "player" || entity.kind === "monster" || entity.kind === "npc";
    const size = living ? CREATURE : ITEM;
    // A sprite two cells high, like a person or a cryo pod, stands twice as tall.
    const tall = look?.top !== undefined;
    const height = tall ? size * 2 : size;
    const texture = look ? (tall ? this.#tallTexture(look) : this.#texture(look)) : token(entity, colour(state, entity), letter);
    const material = this.#lit({ map: texture, transparent: true, alphaTest: 0.35, side: THREE.DoubleSide }, at);
    // A place without a picture is a mark lying on the ground; the rest stand.
    const flat = !look && entity.kind === "feature";
    const geometry = flat ? new THREE.PlaneGeometry(0.7, 0.7).rotateX(-Math.PI / 2).translate(0, 0.015, 0) : new THREE.PlaneGeometry(size, height).translate(0, height / 2, 0);
    const mesh = new THREE.Mesh(geometry, material);
    mesh.renderOrder = 2;
    this.#things.add(mesh);
    const ghost = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial({ map: texture, transparent: true, opacity: flat ? 0 : 0.32, depthTest: false, depthWrite: false, color: 0xb8c4ff }));
    ghost.renderOrder = 5;
    this.#things.add(ghost);
    const shadow = living ? blob(0, 0, size * 0.75) : null;
    if (shadow) this.#things.add(shadow);
    let ring: THREE.Mesh | null = null;
    if (entity.kind === "player") {
      const me = entity.id === this.#me;
      ring = new THREE.Mesh(new THREE.RingGeometry(me ? 0.36 : 0.38, 0.45, 40).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ color: new THREE.Color(colour(state, entity)), transparent: true, opacity: me ? 0.95 : 0.6, depthWrite: false }));
      this.#things.add(ring);
    }
    return { entity, from: at, to: at, moved: 0, born, gone: null, hit: null, seed: Math.random() * 10, mesh, material, shadow, ring, ghost, size: flat ? 0 : size, height: flat ? 0 : height, key };
  }

  #remove(shown: Shown) {
    for (const object of [shown.mesh, shown.ghost, shown.shadow, shown.ring]) {
      if (!object) continue;
      this.#things.remove(object);
      if (object !== shown.ghost) object.geometry.dispose();
      (object.material as THREE.Material).dispose();
    }
    this.#shown.delete(shown.entity.id);
  }

  #position(shown: Shown, now: number) {
    const t = Math.min(1, (now - shown.moved) / TWEEN_MS);
    const eased = t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
    return { x: shown.from.x + (shown.to.x - shown.from.x) * eased, y: shown.from.y + (shown.to.y - shown.from.y) * eased };
  }

  // The camera.

  #aim(azimuth: number, polar: number) {
    const target = this.#controls.target;
    const distance = 60;
    this.#camera.position.set(target.x + distance * Math.sin(polar) * Math.sin(azimuth), target.y + distance * Math.cos(polar), target.z + distance * Math.sin(polar) * Math.cos(azimuth));
    this.#camera.lookAt(target);
    this.#controls.update();
  }

  /// The zoom that shows the whole map from where the camera is.
  #fit() {
    const state = this.#state;
    if (!state) return;
    this.#resize();
    this.#camera.updateMatrixWorld();
    const corner = new THREE.Vector3();
    let [minX, maxX, minY, maxY] = [Infinity, -Infinity, Infinity, -Infinity];
    for (const [x, z] of [[0, 0], [state.width, 0], [0, state.height], [state.width, state.height]] as const) {
      for (const y of [0, 1.2]) {
        corner.set(x, y, z).applyMatrix4(this.#camera.matrixWorldInverse);
        [minX, maxX, minY, maxY] = [Math.min(minX, corner.x), Math.max(maxX, corner.x), Math.min(minY, corner.y), Math.max(maxY, corner.y)];
      }
    }
    const width = this.#camera.right - this.#camera.left;
    const height = this.#camera.top - this.#camera.bottom;
    this.#fitZoom = Math.min(width / (maxX - minX), height / (maxY - minY)) * 0.96;
    this.#controls.minZoom = this.#fitZoom * 0.7;
    this.#controls.maxZoom = this.#fitZoom * 6;
  }

  #resize() {
    const width = Math.max(1, this.canvas.clientWidth);
    const height = Math.max(1, this.canvas.clientHeight);
    const size = this.#renderer.getSize(new THREE.Vector2());
    if (size.x !== width || size.y !== height) {
      this.#renderer.setSize(width, height, false);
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
    this.#resize();
    let busy = false;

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

    // Pictures turn about their upright to face the camera; seen from high above
    // they lean back so they still show.
    const yaw = Math.atan2(this.#camera.position.x - this.#controls.target.x, this.#camera.position.z - this.#controls.target.z);
    const lean = Math.max(0, 0.95 - this.#controls.getPolarAngle()) * 0.95;
    const living = [] as { x: number; z: number; size: number; height: number }[];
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
      const moving = now - shown.moved < TWEEN_MS || alpha < 1;
      const isLiving = shown.entity.kind !== "item" && shown.entity.kind !== "feature";
      const bob = this.#still || !isLiving || moving || shown.entity.hp === 0 ? 0 : Math.max(0, Math.sin(seconds * 2.2 + shown.seed)) * 0.025;
      const x = at.x + 0.5;
      const z = at.y + 0.5;
      shown.mesh.position.set(x, bob, z);
      shown.ghost.position.copy(shown.mesh.position);
      if (shown.size > 0) {
        shown.mesh.rotation.set(-lean, yaw, 0, "YXZ");
        shown.ghost.rotation.copy(shown.mesh.rotation);
      }
      shown.shadow?.position.set(x, 0.012, z);
      shown.ring?.position.set(x, 0.02, z);
      (shown.material.userData.fixed as { value: THREE.Vector3 }).value.set(x, z, 1);
      shown.material.opacity = alpha;
      (shown.ghost.material as THREE.MeshBasicMaterial).opacity = shown.size > 0 ? 0.32 * alpha : 0;
      // A hit flashes; the fallen are grey.
      const down = shown.entity.hp === 0;
      shown.material.color.setRGB(down ? 0.55 : 1, down ? 0.55 : 1, down ? 0.6 : 1);
      if (shown.hit) {
        const t = (now - shown.hit.at) / HIT_MS;
        if (t < 1) {
          shown.material.color.lerp(shown.hit.colour, 0.8 * (1 - t));
          busy = true;
        } else {
          shown.hit = null;
        }
      }
      if (shown.size > 0) living.push({ x, z, size: shown.size, height: shown.height });
      if (moving || bob) busy = true;
    }

    // Trees turn to the camera too, and fade where they stand in front of someone.
    const v = new THREE.Vector3();
    const w = new THREE.Vector3();
    const aspect = this.canvas.clientWidth / Math.max(1, this.canvas.clientHeight);
    const toCamera = (x: number, z: number) => v.set(x, 0.4, z).distanceTo(this.#camera.position);
    for (const tree of this.#trees) {
      tree.mesh.rotation.set(-lean, yaw, 0, "YXZ");
      v.set(tree.x, TREE / 2, tree.z).project(this.#camera);
      const middle = { x: v.x, y: v.y };
      const reach = Math.abs(v.set(tree.x, TREE, tree.z).project(this.#camera).y - middle.y) * 2;
      let covered = false;
      for (const someone of living) {
        w.set(someone.x, someone.height / 2, someone.z).project(this.#camera);
        if (Math.abs(middle.x - w.x) * aspect < reach * 0.5 && Math.abs(middle.y - w.y) < reach * 0.6 && toCamera(tree.x, tree.z) < toCamera(someone.x, someone.z)) covered = true;
      }
      const goal = covered ? SEE_THROUGH : 1;
      if (Math.abs(tree.fade - goal) > 0.01) {
        tree.fade += (goal - tree.fade) * (this.#still ? 1 : 0.2);
        busy = true;
      } else {
        tree.fade = goal;
      }
      tree.material.opacity = tree.fade;
      tree.material.alphaTest = tree.fade < 0.95 ? 0.05 : 0.4;
      tree.material.depthWrite = tree.fade > 0.95;
    }

    // Walls and rock between the camera and someone are cut down to stubs, so a
    // room shows from any side.
    const boxes = living.map((someone) => ({ ...screenBox(this.#camera, someone.x, someone.z, someone.size, someone.height), distance: toCamera(someone.x, someone.z) }));
    const changed = new Set<THREE.InstancedMesh>();
    for (const block of this.#blocks) {
      const x = block.x + 0.5;
      const z = block.y + 0.5;
      const near = toCamera(x, z);
      const wall = screenBox(this.#camera, x, z, 1, block.height);
      const covers = boxes.some((someone) => someone.distance > near + 0.2 && overlap(wall, someone));
      const goal = covers ? CUT_DOWN : 1;
      if (Math.abs(block.cut - goal) < 0.01) {
        if (block.cut === goal) continue;
        block.cut = goal;
      } else {
        block.cut += (goal - block.cut) * (this.#still ? 1 : 0.25);
        busy = true;
      }
      block.mesh.setMatrixAt(block.index, blockMatrix(block.x, block.y, block.height * block.cut));
      changed.add(block.mesh);
    }
    for (const mesh of changed) mesh.instanceMatrix.needsUpdate = true;

    if (busy) this.#dirty = true;
    if (this.#dirty) {
      this.#renderer.render(this.#scene, this.#camera);
      this.#dirty = false;
      this.onFrame?.(this.#project, this.#positionOf);
    }
    return busy || this.#turn !== null;
  }

  readonly #project: Project = (x, y, height = 0) => {
    const point = new THREE.Vector3(x, height, y).project(this.#camera);
    return { left: ((point.x + 1) / 2) * this.canvas.clientWidth, top: ((1 - point.y) / 2) * this.canvas.clientHeight, shown: point.z < 1 && point.z > -1 };
  };

  readonly #positionOf = (id: string) => {
    const shown = this.#shown.get(id);
    if (!shown) return null;
    const at = this.#position(shown, performance.now());
    return { x: at.x + 0.5, y: at.y + 0.5, height: shown.height };
  };
}

function blockMatrix(x: number, y: number, height: number): THREE.Matrix4 {
  return new THREE.Matrix4().makeTranslation(x + 0.5, 0, y + 0.5).multiply(new THREE.Matrix4().makeScale(1, Math.max(height, 0.001), 1));
}

/// Where something a square wide and `height` tall, standing at (x, z), is on the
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
function blob(x: number, z: number, size: number): THREE.Mesh {
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(size, size * 0.6).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ map: radial("rgba(0,0,0,0.5)"), transparent: true, depthWrite: false }));
  mesh.position.set(x, 0.012, z);
  return mesh;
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

