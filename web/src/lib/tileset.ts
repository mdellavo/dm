// A tileset: sprite sheets plus a manifest saying which tile draws each kind of
// ground and each look. The game only ever names looks and ground, so any tileset
// can draw any game.

import shared from "../../../assets/looks.json";
import type { Entity, GameState } from "./types";

export interface TileRef {
  sheet: string;
  index: number;
  weight?: number;
  /// For a look two squares tall: the tile drawn in the square above.
  top?: number;
  /// Isometric only: drawn this many times its size, like a tree among people.
  scale?: number;
}

export interface Ground {
  /// Ground drawn underneath first, like grass under a tree.
  base?: string;
  tiles?: TileRef[];
  /// Drawn over the ground, like the tree itself.
  over?: TileRef[];
  /// Drawn by the map's shader instead of from a sheet.
  effect?: "water" | "mountain" | "glow" | "dark";
  /// Isometric only: a block standing on the square, like a wall, and a lower one
  /// used where the full one would hide what's behind it.
  block?: TileRef[];
  half?: TileRef[];
}

/// How a kind of ground is built on the 3D map, from flat square textures: its top,
/// the sides of anything that stands up, how tall that is (in squares), and a door.
export interface Solid {
  top?: TileRef[];
  side?: TileRef[];
  height?: number;
  door?: TileRef[];
}

export interface Manifest {
  id: string;
  name: string;
  /// Pixels across a square: a top-down tile, or an isometric diamond's width.
  tile_size: number;
  /// "iso" draws squares as diamonds, with walls and creatures standing up
  /// (`lib/map/projection.ts`). Top-down when missing.
  projection?: "flat" | "iso";
  credit: string;
  /// Behind the map, where nothing's drawn.
  background?: string;
  /// `spacing` is the gap in pixels between tiles on a sheet. A sheet's tiles are
  /// `tile_size` square unless it gives its own `tile_width` and `tile_height`.
  sheets: Record<string, Sheet>;
  palette: Record<string, string>;
  ground: Record<string, Ground>;
  looks: Record<string, TileRef>;
  /// For the 3D map. A tileset without it is drawn in 2D only.
  solid?: Record<string, Solid>;
  /// The 3D map's model kit (`lib/map/models.ts`), a path from the tileset's folder.
  models?: string;
}

export interface Sheet {
  src: string;
  columns: number;
  rows: number;
  spacing?: number;
  tile_width?: number;
  tile_height?: number;
}

/// Where a tile is in the combined atlas, in pixels.
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export const DEFAULT_TILESET = "stone-soup-iso";
const PLAYER_LOOKS: string[] = shared.player_looks;
const ITEM_WORDS: Record<string, string> = shared.item_words;

export class Tileset {
  /// Every sheet stacked into one image, so the map needs one texture.
  readonly atlas: HTMLCanvasElement;
  readonly #offsets: Record<string, number> = {};

  private constructor(
    readonly manifest: Manifest,
    readonly base: string,
    images: Record<string, HTMLImageElement>,
  ) {
    const width = Math.max(...Object.values(images).map((image) => image.naturalWidth));
    let height = 0;
    for (const name of Object.keys(manifest.sheets)) {
      this.#offsets[name] = height;
      height += images[name]!.naturalHeight;
    }
    this.atlas = document.createElement("canvas");
    this.atlas.width = width;
    this.atlas.height = height;
    const context = this.atlas.getContext("2d")!;
    for (const [name, image] of Object.entries(images)) context.drawImage(image, 0, this.#offsets[name]!);
  }

  static async load(id: string): Promise<Tileset> {
    const base = `/tilesets/${id}/`;
    // Always asked of the server (cheaply, with the ETag): a browser may still
    // hold a copy from before tilesets stopped being cached for a day.
    const response = await fetch(`${base}manifest.json`, { cache: "no-cache" });
    if (!response.ok) throw new Error(`There's no tileset called ${id}.`);
    const manifest: Manifest = await response.json();
    const images: Record<string, HTMLImageElement> = {};
    await Promise.all(
      Object.entries(manifest.sheets).map(async ([name, sheet]) => {
        const image = new Image();
        image.src = base + sheet.src;
        await image.decode();
        images[name] = image;
      }),
    );
    return new Tileset(manifest, base, images);
  }

  get size(): number {
    return this.manifest.tile_size;
  }

  get iso(): boolean {
    return this.manifest.projection === "iso";
  }

  /// Whether the 3D map can be built from this tileset.
  get solid(): boolean {
    return !!this.manifest.solid;
  }

  /// A square on the 3D map: the textures of its top and sides (picked as the 2D
  /// map picks, so a wall keeps its look), how tall it stands, a door's face, and
  /// anything standing on it, like a tree.
  solidAt(char: string, x: number, y: number): { top: TileRef | null; side: TileRef | null; height: number; door: TileRef | null; over: TileRef | null } {
    const solid = this.manifest.solid?.[char] ?? {};
    const ground = this.manifest.ground[char];
    return {
      top: solid.top?.length ? pick(solid.top, x, y, 0) : null,
      side: solid.side?.length ? pick(solid.side, x, y, 2) : null,
      height: solid.height ?? 0,
      door: solid.door?.length ? pick(solid.door, x, y, 1) : null,
      over: ground?.over?.length && !solid.door ? pick(ground.over, x, y, 1) : null,
    };
  }

  /// A sheet's tiles' width and height, in pixels.
  tileSize(sheet: Sheet): { w: number; h: number } {
    return { w: sheet.tile_width ?? this.size, h: sheet.tile_height ?? this.size };
  }

  rect(tile: TileRef, index = tile.index): Rect {
    const sheet = this.manifest.sheets[tile.sheet]!;
    const { w, h } = this.tileSize(sheet);
    const spacing = sheet.spacing ?? 0;
    return { x: (index % sheet.columns) * (w + spacing), y: this.#offsets[tile.sheet]! + Math.floor(index / sheet.columns) * (h + spacing), w, h };
  }

  /// How an entity looks: its own look, or for a player without one, a look by the
  /// order they joined.
  lookOf(state: GameState, entity: Entity): TileRef | null {
    const name = lookName(state, entity);
    return (name && this.manifest.looks[name]) || null;
  }

  /// The ground for a map character, with tile variety picked by position so a
  /// field isn't one tile repeated, but stays the same from one round to the next.
  ground(char: string, x: number, y: number): { layers: TileRef[]; over: TileRef | null; effect: Ground["effect"] | null; block: TileRef | null; half: TileRef | null } {
    const ground = this.manifest.ground[char] ?? this.manifest.ground[" "]!;
    const layers: TileRef[] = [];
    if (ground.base) {
      const base = this.manifest.ground[ground.base];
      if (base?.tiles) layers.push(pick(base.tiles, x, y, 0));
    }
    if (ground.tiles) layers.push(pick(ground.tiles, x, y, 0));
    return {
      layers,
      over: ground.over ? pick(ground.over, x, y, 1) : null,
      effect: ground.effect ?? null,
      block: ground.block ? pick(ground.block, x, y, 2) : null,
      half: ground.half ? pick(ground.half, x, y, 2) : null,
    };
  }

  /// A tile as a CSS background, for HTML like the party cards. It's `16 * scale`
  /// pixels wide whatever the tileset's tile size, so a 16-pixel tile gets `scale`
  /// screen pixels per pixel; its height keeps the tile's shape.
  sprite(tile: TileRef, scale: number, index = tile.index): string {
    const sheet = this.manifest.sheets[tile.sheet]!;
    const { w, h } = this.tileSize(sheet);
    const spacing = sheet.spacing ?? 0;
    const pixel = (16 * scale) / w;
    const column = index % sheet.columns;
    const row = Math.floor(index / sheet.columns);
    const width = sheet.columns * (w + spacing) - spacing;
    const height = sheet.rows * (h + spacing) - spacing;
    return [
      `background-image:url(${this.base}${sheet.src})`,
      `background-position:${-column * (w + spacing) * pixel}px ${-row * (h + spacing) * pixel}px`,
      `background-size:${width * pixel}px ${height * pixel}px`,
      `width:${w * pixel}px`,
      `height:${h * pixel}px`,
      "image-rendering:pixelated",
    ].join(";");
  }

  get background(): string {
    return this.manifest.background ?? "#0e0e10";
  }
}

/// The name of an entity's look: its own, or for a player without one, a look by
/// the order they joined.
export function lookName(state: GameState, entity: Entity): string | null {
  if (entity.look) return entity.look;
  if (entity.kind !== "player") return null;
  const index = state.entities.filter((other) => other.kind === "player").findIndex((other) => other.id === entity.id);
  return PLAYER_LOOKS[Math.max(index, 0) % PLAYER_LOOKS.length] ?? null;
}

/// A weighted choice that depends only on the square, so it never flickers.
function pick(tiles: TileRef[], x: number, y: number, salt: number): TileRef {
  const total = tiles.reduce((sum, tile) => sum + (tile.weight ?? 1), 0);
  let roll = (x * 7 + y * 13 + x * y + salt * 5) % total;
  for (const tile of tiles) {
    roll -= tile.weight ?? 1;
    if (roll < 0) return tile;
  }
  return tiles[tiles.length - 1]!;
}

/// The look for an inventory item, from a word in its name, like the sword for
/// "rusty sword". The last such word wins, since English puts the noun last.
export function itemLook(item: string): string | null {
  const words = item.toLowerCase().split(/[^\p{L}\p{N}]+/u).reverse();
  for (const word of words) if (ITEM_WORDS[word]) return ITEM_WORDS[word]!;
  return null;
}

export interface TilesetInfo {
  id: string;
  name: string;
}

let index: Promise<{ default: string; tilesets: TilesetInfo[] }> | null = null;

/// The tilesets there are to choose from.
export function tilesets(): Promise<{ default: string; tilesets: TilesetInfo[] }> {
  index ??= fetch("/tilesets/index.json", { cache: "no-cache" }).then((response) => {
    if (!response.ok) throw new Error("Couldn't load the list of tilesets.");
    return response.json();
  });
  index.catch(() => (index = null));
  return index;
}

const loaded = new Map<string, Promise<Tileset>>();

export function tileset(id = DEFAULT_TILESET): Promise<Tileset> {
  let promise = loaded.get(id);
  if (!promise) {
    promise = Tileset.load(id);
    loaded.set(id, promise);
    promise.catch(() => loaded.delete(id));
  }
  return promise;
}
