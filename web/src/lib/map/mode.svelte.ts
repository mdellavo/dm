// Whether this browser shows the map in 3D, where the tileset can be built in 3D.
// Kept in `localStorage`, so the choice holds across games and visits.

const KEY = "dm.map";

function read(): boolean {
  try {
    return localStorage.getItem(KEY) === "3d";
  } catch {
    return false;
  }
}

export const mapMode = $state({ three: read() });

export function showIn3d(on: boolean) {
  mapMode.three = on;
  try {
    localStorage.setItem(KEY, on ? "3d" : "2d");
  } catch {}
}
