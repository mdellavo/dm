// Model kits for the 3D map: which 3D model (KayKit's and Kenney's, CC0) draws each
// kind of ground and each look. A tileset names its kit (`models` in its manifest);
// anything the kit leaves out is drawn from the tileset's pictures, as before.
//
// Models load one by one as the map first needs them; until one has, the picture
// stands in, and `onLoad` says when to draw again.

import * as THREE from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";

/// What a character can be doing, each a clip in its model.
export type Move = "idle" | "walk" | "hit" | "dead";

export interface KitModel {
  /// The GLB file, beside the kit.
  src: string;
  /// Squares to one of its units: KayKit's dungeon is built 4 units to a square.
  scale?: number;
  /// Or scaled so its footprint is this many squares across, whatever its units.
  fit?: number;
  /// Raised (or lowered) this many squares, after scaling.
  lift?: number;
  /// Turned this much (radians) to face the camera's way, +z.
  turn?: number;
  /// The family of rig it shares clip names with (`Kit.rigs`).
  rig?: string;
}

export interface KitPick {
  model: string;
  weight?: number;
}

/// How a kind of ground is built from models. Each part is optional.
export interface KitGround {
  /// Lying on the square.
  floor?: KitPick[];
  /// Standing along the square's edges where it meets open ground, like a room's walls.
  wall?: KitPick[];
  /// Where walls meet or end.
  pillar?: string;
  /// Standing across the square, turned to run along the wall it's in.
  door?: string;
  /// Filling the square, like a rock.
  block?: KitPick[];
  /// Standing on the square, like a tree.
  over?: KitPick[];
  /// How tall the square stands under its walls (in squares).
  height?: number;
  /// A flat top of this colour (as on screen), for ground drawn without a model.
  colour?: string;
  /// It glows whatever the light, like lava.
  glow?: boolean;
  /// Raised this far (in squares), with sides: a hill, a ledge, a stage. Whatever
  /// stands on it stands on top.
  raise?: number;
  /// Water of this colour, a little below the ground, moving.
  water?: string;
  /// Laid across the square, over its water, turned to join the land either side.
  bridge?: string;
  /// Scenery spread over its squares, about `density` pieces each, kept to the edges
  /// so whoever stands there isn't hidden.
  scatter?: KitPick[];
  density?: number;
}

export interface Kit {
  rigs?: Record<string, Partial<Record<Move, string>>>;
  models: Record<string, KitModel>;
  ground: Record<string, KitGround>;
  /// Each look's model, or several to vary among, picked by what's drawn.
  looks: Record<string, string | string[]>;
}

/// A loaded model, ready to place: `object` stands on the ground at the origin, a
/// square to a unit, facing +z.
export interface Model {
  name: string;
  object: THREE.Object3D;
  clips: THREE.AnimationClip[];
  moves: Partial<Record<Move, string>>;
  height: number;
  /// Its meshes, for drawing many copies at once (models without skeletons only).
  parts: { geometry: THREE.BufferGeometry; material: THREE.Material; matrix: THREE.Matrix4 }[];
  animated: boolean;
}

export class Models {
  readonly #loader = new GLTFLoader();
  readonly #models = new Map<string, Model | "loading" | "failed">();
  /// Called when a model has loaded, to draw again with it.
  onLoad: (() => void) | null = null;

  private constructor(
    readonly kit: Kit,
    private readonly base: string,
    /// Makes a model's material into one lit as the map is.
    private readonly dress: (material: THREE.Material) => THREE.Material,
  ) {}

  static async load(url: string, dress: (material: THREE.Material) => THREE.Material): Promise<Models> {
    const response = await fetch(url, { cache: "no-cache" });
    if (!response.ok) throw new Error(`Couldn't load the models (${response.status}).`);
    return new Models(await response.json(), new URL(".", new URL(url, location.href)).href, dress);
  }

  /// The ground for a map character, if the kit builds it.
  ground(char: string): KitGround | null {
    return this.kit.ground[char] ?? null;
  }

  /// The model for a look, once loaded; null if the kit has none, or not yet. A
  /// look with several is picked among by `seed`, so each thing keeps its own.
  look(name: string | null, seed = ""): Model | null {
    const models = name ? this.kit.looks[name] : undefined;
    if (!models) return null;
    const list = [models].flat();
    let hash = 0;
    for (const char of seed) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
    return this.get(list[hash % list.length]!);
  }

  /// Whether the kit has a model for a look, loaded or not.
  hasLook(name: string | null): boolean {
    return !!name && !!this.kit.looks[name];
  }

  /// A model by name, once loaded. Asking starts it loading.
  get(name: string): Model | null {
    const known = this.#models.get(name);
    if (known === undefined) this.#load(name);
    return typeof known === "object" ? known : null;
  }

  /// Whether every model named has loaded (or failed, so won't).
  settled(names: string[]): boolean {
    return names.every((name) => {
      const known = this.#models.get(name);
      if (known === undefined) this.#load(name);
      return known !== undefined && known !== "loading";
    });
  }

  /// A weighted choice that depends only on the square, so it never flickers.
  pick(list: KitPick[], x: number, y: number, salt: number): string {
    const total = list.reduce((sum, item) => sum + (item.weight ?? 1), 0);
    let roll = (x * 7 + y * 13 + x * y + salt * 5) % total;
    for (const item of list) {
      roll -= item.weight ?? 1;
      if (roll < 0) return item.model;
    }
    return list[list.length - 1]!.model;
  }

  dispose() {
    for (const model of this.#models.values()) {
      if (typeof model !== "object") continue;
      model.object.traverse((object) => {
        if (object instanceof THREE.Mesh) {
          object.geometry.dispose();
          for (const material of [object.material].flat()) disposeMaterial(material);
        }
      });
    }
    this.#models.clear();
    this.onLoad = null;
  }

  #load(name: string) {
    const def = this.kit.models[name];
    if (!def) {
      this.#models.set(name, "failed");
      return;
    }
    this.#models.set(name, "loading");
    this.#loader.loadAsync(this.base + def.src).then(
      (gltf) => {
        this.#models.set(name, this.#prepare(name, def, gltf.scene, gltf.animations));
        this.onLoad?.();
      },
      (error) => {
        console.warn(`Couldn't load the model ${name}:`, error);
        this.#models.set(name, "failed");
        this.onLoad?.();
      },
    );
  }

  /// Scales, turns and lifts a model to stand on its square, and dresses it.
  #prepare(name: string, def: KitModel, scene: THREE.Group, clips: THREE.AnimationClip[]): Model {
    let animated = false;
    scene.traverse((object) => {
      if (object instanceof THREE.SkinnedMesh) animated = true;
      if (object instanceof THREE.Mesh) {
        object.material = Array.isArray(object.material) ? object.material.map(this.dress) : this.dress(object.material);
        object.geometry.userData.kit = true;
      }
    });
    scene.scale.setScalar(def.scale ?? 1);
    scene.rotation.y = def.turn ?? 0;
    const object = new THREE.Group();
    object.add(scene);
    object.updateMatrixWorld(true);
    let box = new THREE.Box3().setFromObject(object);
    if (def.fit) {
      // Its footprint made `fit` squares across, centred and standing on the ground.
      const across = Math.max(box.max.x - box.min.x, box.max.z - box.min.z, 0.001);
      scene.scale.multiplyScalar(def.fit / across);
      object.updateMatrixWorld(true);
      box = new THREE.Box3().setFromObject(object);
      const middle = box.getCenter(new THREE.Vector3());
      scene.position.set(-middle.x, -box.min.y, -middle.z);
    }
    scene.position.y += def.lift ?? 0;
    object.updateMatrixWorld(true);
    box = new THREE.Box3().setFromObject(object);
    const parts: Model["parts"] = [];
    if (!animated) {
      object.traverse((child) => {
        if (child instanceof THREE.Mesh && !Array.isArray(child.material)) parts.push({ geometry: child.geometry, material: child.material, matrix: child.matrixWorld.clone() });
      });
    }
    const moves = (def.rig && this.kit.rigs?.[def.rig]) || {};
    return { name, object, clips, moves, height: Math.max(0.1, box.max.y), parts, animated };
  }
}

/// Whether a geometry or material belongs to a loaded model, shared by every copy,
/// and so mustn't be disposed with any one of them.
export function shared(thing: THREE.BufferGeometry | THREE.Material): boolean {
  return !!thing.userData.kit;
}

function disposeMaterial(material: THREE.Material) {
  for (const value of Object.values(material)) if (value instanceof THREE.Texture) value.dispose();
  material.dispose();
}
