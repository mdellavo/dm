// The part of the map in view: how far it's zoomed, and which square is at the top
// left. Squares are the map's own units, so the same view works for the WebGL
// drawing and the HTML laid over it.

export interface View {
  /// 1 shows the whole map; 2 shows half its width and height.
  zoom: number;
  /// The square at the top left, in squares (fractions allowed).
  x: number;
  y: number;
}

export const WHOLE: View = { zoom: 1, x: 0, y: 0 };
export const MAX_ZOOM = 4;

/// The size of the map: how many squares across and down.
export interface Size {
  width: number;
  height: number;
}

/// The view kept within the map, and zoomed between all of it and MAX_ZOOM.
export function clamp(view: View, size: Size): View {
  const zoom = Math.min(MAX_ZOOM, Math.max(1, view.zoom));
  const across = size.width / zoom;
  const down = size.height / zoom;
  return {
    zoom,
    x: Math.min(size.width - across, Math.max(0, view.x)),
    y: Math.min(size.height - down, Math.max(0, view.y)),
  };
}

/// The square under a point on the map, given as fractions of its box (0 to 1).
export function squareAt(view: View, fx: number, fy: number, size: Size) {
  return { x: view.x + (fx * size.width) / view.zoom, y: view.y + (fy * size.height) / view.zoom };
}

/// Zooms by `factor`, keeping the square under the point (fractions of the box) where it is.
export function zoomAt(view: View, factor: number, fx: number, fy: number, size: Size): View {
  const zoom = Math.min(MAX_ZOOM, Math.max(1, view.zoom * factor));
  const under = squareAt(view, fx, fy, size);
  return clamp({ zoom, x: under.x - (fx * size.width) / zoom, y: under.y - (fy * size.height) / zoom }, size);
}

/// Moves the map with a drag of (dx, dy), as fractions of its box.
export function panBy(view: View, dx: number, dy: number, size: Size): View {
  return clamp({ ...view, x: view.x - (dx * size.width) / view.zoom, y: view.y - (dy * size.height) / view.zoom }, size);
}

/// Whether a square is fully in view.
export function shows(view: View, x: number, y: number, size: Size): boolean {
  return x >= view.x && y >= view.y && x + 1 <= view.x + size.width / view.zoom && y + 1 <= view.y + size.height / view.zoom;
}

/// The same zoom, moved so a square is in the middle.
export function centreOn(view: View, x: number, y: number, size: Size): View {
  return clamp({ ...view, x: x + 0.5 - size.width / view.zoom / 2, y: y + 0.5 - size.height / view.zoom / 2 }, size);
}
