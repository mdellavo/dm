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
}

export interface Ground {
  /// Ground drawn underneath first, like grass under a tree.
  base?: string;
  tiles?: TileRef[];
  /// Drawn over the ground, like the tree itself.
  over?: TileRef[];
  /// Drawn by the map's shader instead of from a sheet.
  effect?: "water" | "mountain" | "glow" | "dark";
}

export interface Manifest {
  id: string;
  name: string;
  tile_size: number;
  credit: string;
  /// Behind the map, where nothing's drawn.
  background?: string;
  /// `spacing` is the gap in pixels between tiles on a sheet.
  sheets: Record<string, { src: string; columns: number; rows: number; spacing?: number }>;
  palette: Record<string, string>;
  ground: Record<string, Ground>;
  looks: Record<string, TileRef>;
}

/// Where a tile is in the combined atlas, in pixels.
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export const DEFAULT_TILESET = "kenney-tiny";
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
    const response = await fetch(`${base}manifest.json`);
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

  rect(tile: TileRef, index = tile.index): Rect {
    const sheet = this.manifest.sheets[tile.sheet]!;
    const size = this.size;
    const step = size + (sheet.spacing ?? 0);
    return { x: (index % sheet.columns) * step, y: this.#offsets[tile.sheet]! + Math.floor(index / sheet.columns) * step, w: size, h: size };
  }

  /// How an entity looks: its own look, or for a player without one, a look by the
  /// order they joined.
  lookOf(state: GameState, entity: Entity): TileRef | null {
    let name = entity.look;
    if (!name && entity.kind === "player") {
      const index = state.entities.filter((other) => other.kind === "player").findIndex((other) => other.id === entity.id);
      name = PLAYER_LOOKS[Math.max(index, 0) % PLAYER_LOOKS.length];
    }
    return (name && this.manifest.looks[name]) || null;
  }

  /// The ground for a map character, with tile variety picked by position so a
  /// field isn't one tile repeated, but stays the same from one round to the next.
  ground(char: string, x: number, y: number): { layers: TileRef[]; over: TileRef | null; effect: Ground["effect"] | null } {
    const ground = this.manifest.ground[char] ?? this.manifest.ground[" "]!;
    const layers: TileRef[] = [];
    if (ground.base) {
      const base = this.manifest.ground[ground.base];
      if (base?.tiles) layers.push(pick(base.tiles, x, y, 0));
    }
    if (ground.tiles) layers.push(pick(ground.tiles, x, y, 0));
    return { layers, over: ground.over ? pick(ground.over, x, y, 1) : null, effect: ground.effect ?? null };
  }

  /// A tile as a CSS background, for HTML like the party cards. `scale` is how many
  /// screen pixels each of the tile's pixels gets.
  sprite(tile: TileRef, scale: number, index = tile.index): string {
    const sheet = this.manifest.sheets[tile.sheet]!;
    const size = this.size;
    const step = size + (sheet.spacing ?? 0);
    const column = index % sheet.columns;
    const row = Math.floor(index / sheet.columns);
    const width = sheet.columns * step - (sheet.spacing ?? 0);
    const height = sheet.rows * step - (sheet.spacing ?? 0);
    return [
      `background-image:url(${this.base}${sheet.src})`,
      `background-position:${-column * step * scale}px ${-row * step * scale}px`,
      `background-size:${width * scale}px ${height * scale}px`,
      `width:${size * scale}px`,
      `height:${size * scale}px`,
      "image-rendering:pixelated",
    ].join(";");
  }

  get background(): string {
    return this.manifest.background ?? "#0e0e10";
  }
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
  index ??= fetch("/tilesets/index.json").then((response) => {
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
