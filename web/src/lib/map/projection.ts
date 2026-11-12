// Where the map's squares land in the drawing. A top-down tileset draws each square
// as a square, so the drawing's units are squares. An isometric one draws each as a
// diamond twice as wide as it is tall, so its units are diamond widths: the map
// turns 45° and squashes, with room left above it for walls and trees to stand up.
// The renderer, the HTML over the map, and the zoom all work in drawing units.

import type { Manifest } from "../tileset";

/// A rectangle in drawing units.
export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Projection {
  iso: boolean;
  /// The whole drawing, in its units.
  width: number;
  height: number;
  /// Where a point on the ground (in squares, fractions allowed) is drawn.
  toScreen(x: number, y: number): { x: number; y: number };
  /// The point on the ground under a point in the drawing.
  toGround(x: number, y: number): { x: number; y: number };
  /// The box a square's ground fills: the square itself, or its diamond's bounds.
  square(x: number, y: number): Box;
  /// The box something standing on a square is drawn in, `w` by `h` diamond widths
  /// (top-down, the square). Its feet are just below the diamond's middle.
  standing(x: number, y: number, w?: number, h?: number): Box;
}

/// Room above an isometric map, in diamond widths, for what stands on its back row.
const HEADROOM = 0.55;
/// How far below a diamond's centre a standing sprite's feet are, in diamond widths.
const FEET = 0.09;
/// A standing sprite's usual size: Dungeon Crawl's 32 pixels on a 64-pixel diamond.
export const SPRITE = 0.5;

export function projection(manifest: Pick<Manifest, "projection">, width: number, height: number): Projection {
  return manifest.projection === "iso" ? iso(width, height) : flat(width, height);
}

function flat(width: number, height: number): Projection {
  return {
    iso: false,
    width,
    height,
    toScreen: (x, y) => ({ x, y }),
    toGround: (x, y) => ({ x, y }),
    square: (x, y) => ({ x, y, w: 1, h: 1 }),
    standing: (x, y) => ({ x, y, w: 1, h: 1 }),
  };
}

function iso(width: number, height: number): Projection {
  // Square (0, height) is the leftmost corner, so x starts there.
  const left = height / 2;
  const toScreen = (x: number, y: number) => ({ x: left + (x - y) / 2, y: HEADROOM + (x + y) / 4 });
  return {
    iso: true,
    width: (width + height) / 2,
    height: HEADROOM + (width + height) / 4,
    toScreen,
    toGround(sx, sy) {
      const across = (sx - left) * 2;
      const down = (sy - HEADROOM) * 4;
      return { x: (across + down) / 2, y: (down - across) / 2 };
    },
    square(x, y) {
      const top = toScreen(x, y);
      return { x: top.x - 0.5, y: top.y, w: 1, h: 0.5 };
    },
    standing(x, y, w = SPRITE, h = w) {
      const centre = toScreen(x + 0.5, y + 0.5);
      return { x: centre.x - w / 2, y: centre.y + FEET - h, w, h };
    },
  };
}
