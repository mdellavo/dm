// Whether this browser shows the map in 3D, where the tileset can be built in 3D.
// It does unless the player switched to 2D, or 3D couldn't start here. Kept in
// `localStorage`, so the choice holds across games and visits.

const KEY = "dm.map";

function read(): boolean {
  try {
    return localStorage.getItem(KEY) !== "2d";
  } catch {
    return true;
  }
}

export const mapMode = $state({ three: read() });

export function showIn3d(on: boolean) {
  mapMode.three = on;
  try {
    localStorage.setItem(KEY, on ? "3d" : "2d");
  } catch {}
}
