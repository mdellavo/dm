import type { Box } from "./projection";

// The part of the map in view: how far it's zoomed, and what's at the top left. It's
// in the drawing's units (`projection.ts`: squares top-down, diamond widths
// isometric), so the same view works for the WebGL drawing and the HTML over it.

export interface View {
  /// 1 shows the whole map; 2 shows half its width and height.
  zoom: number;
  /// The point at the top left, in drawing units.
  x: number;
  y: number;
}

export const WHOLE: View = { zoom: 1, x: 0, y: 0 };
export const MAX_ZOOM = 4;

/// The size of the drawing, in its units.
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

/// The drawing's point under a point on the map, given as fractions of its box (0 to 1).
export function pointAt(view: View, fx: number, fy: number, size: Size) {
  return { x: view.x + (fx * size.width) / view.zoom, y: view.y + (fy * size.height) / view.zoom };
}

/// Zooms by `factor`, keeping what's under the point (fractions of the box) where it is.
export function zoomAt(view: View, factor: number, fx: number, fy: number, size: Size): View {
  const zoom = Math.min(MAX_ZOOM, Math.max(1, view.zoom * factor));
  const under = pointAt(view, fx, fy, size);
  return clamp({ zoom, x: under.x - (fx * size.width) / zoom, y: under.y - (fy * size.height) / zoom }, size);
}

/// Moves the map with a drag of (dx, dy), as fractions of its box.
export function panBy(view: View, dx: number, dy: number, size: Size): View {
  return clamp({ ...view, x: view.x - (dx * size.width) / view.zoom, y: view.y - (dy * size.height) / view.zoom }, size);
}

/// Whether a box (in drawing units) is fully in view.
export function shows(view: View, box: Box, size: Size): boolean {
  return box.x >= view.x && box.y >= view.y && box.x + box.w <= view.x + size.width / view.zoom && box.y + box.h <= view.y + size.height / view.zoom;
}

/// The same zoom, moved so a box is in the middle.
export function centreOn(view: View, box: Box, size: Size): View {
  return clamp({ ...view, x: box.x + box.w / 2 - size.width / view.zoom / 2, y: box.y + box.h / 2 - size.height / view.zoom / 2 }, size);
}
