// The weather and the air on the 3D map: rain, storms, snow and fog over open
// ground, embers rising from fires and lava, and fireflies over grass at night.
// None of it is lit by the map's light; it glows or shows as it is, faintly.
//
// Particles live in squares, like everything else on the map, and only over ground
// the party knows, so nothing falls on darkness.

import * as THREE from "three";
import type { GameState } from "../types";
import { isOutdoors, lightOf, sky } from "./lighting";

/// How much falls, at most, over a whole map.
const RAIN = 1100;
const SNOW = 700;
const EMBERS_EACH = 10;
const FIREFLIES = 40;

interface Field {
  points: THREE.Points | THREE.LineSegments;
  positions: Float32Array;
  /// Each particle's own speed or phase.
  seeds: Float32Array;
  step: (field: Field, i: number, dt: number, t: number) => void;
}

export class Weather {
  readonly #group = new THREE.Group();
  readonly #soft: THREE.Texture;
  #fields: Field[] = [];
  #fog: THREE.Sprite[] = [];
  /// Where particles can be: open ground the party knows, and fires.
  #open: { x: number; y: number }[] = [];
  #fires: { x: number; y: number }[] = [];
  #grass: { x: number; y: number }[] = [];
  #key = "";

  constructor(scene: THREE.Object3D) {
    scene.add(this.#group);
    this.#soft = softTexture();
  }

  /// Makes the weather for a state of the world, keeping what's there if nothing
  /// that matters changed.
  set(state: GameState, tone: string | null) {
    const key = `${state.weather ?? ""}|${tone ?? ""}|${state.width}x${state.height}|${state.rows.join("")}|${JSON.stringify(state.props ?? [])}|${state.entities.map((entity) => `${entity.x},${entity.y},${entity.look ?? ""},${entity.name}`).join(";")}`;
    if (key === this.#key) return;
    this.#key = key;
    this.#clear();
    this.#open = [];
    this.#grass = [];
    for (let y = 0; y < state.height; y++) {
      for (let x = 0; x < state.width; x++) {
        const tile = state.rows[y]?.[x] ?? " ";
        if (tile === " " || !isOutdoors(tile)) continue;
        this.#open.push({ x, y });
        if (tile === "." || tile === "h" || tile === "m") this.#grass.push({ x, y });
      }
    }
    this.#fires = [
      ...state.entities.filter((entity) => lightOf(entity) === "fire"),
      ...(state.props ?? []).filter((prop) => /fire|lantern|lamp|candle|torch|brazier/.test(prop.look)),
    ].map(({ x, y }) => ({ x, y }));
    for (let y = 0; y < state.height; y++) for (let x = 0; x < state.width; x++) if (state.rows[y]?.[x] === "l" && (x * 7 + y * 3) % 5 === 0) this.#fires.push({ x, y });

    const share = Math.min(1, this.#open.length / Math.max(1, state.width * state.height));
    const weather = state.weather ?? "";
    if (this.#open.length && (weather === "rain" || weather === "storm")) this.#rain(Math.round(RAIN * share * (weather === "storm" ? 1.5 : 1)), weather === "storm");
    if (this.#open.length && weather === "snow") this.#snow(Math.round(SNOW * share));
    if (this.#open.length && weather === "fog") this.#mist(Math.min(48, Math.ceil(this.#open.length / 5)));
    if (this.#fires.length) this.#embers(Math.min(160, this.#fires.length * EMBERS_EACH));
    if (this.#grass.length > 8 && sky(tone, weather).level < 0.5 && weather !== "rain" && weather !== "storm" && weather !== "snow") this.#fireflies(FIREFLIES);
  }

  /// Moves everything on by `dt` seconds. True while there's anything to move.
  update(t: number, dt: number): boolean {
    for (const field of this.#fields) {
      const count = field.seeds.length;
      for (let i = 0; i < count; i++) field.step(field, i, dt, t);
      (field.points.geometry.getAttribute("position") as THREE.BufferAttribute).needsUpdate = true;
    }
    for (const [i, sprite] of this.#fog.entries()) {
      sprite.position.x += Math.sin(t * 0.07 + i) * dt * 0.12;
      sprite.position.z += Math.cos(t * 0.05 + i * 1.7) * dt * 0.1;
      (sprite.material as THREE.SpriteMaterial).opacity = 0.16 + Math.sin(t * 0.3 + i) * 0.05;
    }
    return this.#fields.length > 0 || this.#fog.length > 0;
  }

  dispose() {
    this.#clear();
    this.#soft.dispose();
    this.#group.removeFromParent();
  }

  #clear() {
    for (const field of this.#fields) {
      field.points.geometry.dispose();
      (field.points.material as THREE.Material).dispose();
    }
    for (const sprite of this.#fog) sprite.material.dispose();
    this.#fields = [];
    this.#fog = [];
    this.#group.clear();
  }

  /// A random point over a random square of `squares`, at height `y`.
  #over(squares: { x: number; y: number }[], y: number): [number, number, number] {
    const square = squares[Math.floor(Math.random() * squares.length)]!;
    return [square.x + Math.random(), y, square.y + Math.random()];
  }

  #rain(count: number, storm: boolean) {
    // Short streaks, two points each, falling fast and a little slanted.
    const positions = new Float32Array(count * 6);
    const seeds = new Float32Array(count);
    for (let i = 0; i < count; i++) {
      const [x, y, z] = this.#over(this.#open, Math.random() * 4);
      positions.set([x, y, z, x + 0.03, y + 0.22, z + 0.01], i * 6);
      seeds[i] = 7 + Math.random() * 3;
    }
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
    const lines = new THREE.LineSegments(geometry, new THREE.LineBasicMaterial({ color: 0xaecbe8, transparent: true, opacity: storm ? 0.55 : 0.4, depthWrite: false }));
    this.#add({
      points: lines,
      positions,
      seeds,
      step: (field, i, dt) => {
        const at = i * 6;
        const fall = field.seeds[i]! * dt;
        field.positions[at + 1]! -= fall;
        field.positions[at + 4]! -= fall;
        field.positions[at]! -= fall * 0.08;
        field.positions[at + 3]! -= fall * 0.08;
        if (field.positions[at + 1]! < 0) {
          const [x, , z] = this.#over(this.#open, 0);
          const y = 3.5 + Math.random();
          field.positions.set([x, y, z, x + 0.03, y + 0.22, z + 0.01], at);
        }
      },
    });
  }

  #snow(count: number) {
    const positions = new Float32Array(count * 3);
    const seeds = new Float32Array(count);
    for (let i = 0; i < count; i++) {
      positions.set(this.#over(this.#open, Math.random() * 4), i * 3);
      seeds[i] = Math.random() * 10;
    }
    this.#add({
      points: this.#dots(positions, 0xffffff, 3, 0.9),
      positions,
      seeds,
      step: (field, i, dt, t) => {
        const at = i * 3;
        const seed = field.seeds[i]!;
        field.positions[at + 1]! -= dt * (0.45 + (seed % 1) * 0.3);
        field.positions[at]! += Math.sin(t * 0.9 + seed) * dt * 0.25;
        field.positions[at + 2]! += Math.cos(t * 0.7 + seed) * dt * 0.2;
        if (field.positions[at + 1]! < 0) field.positions.set(this.#over(this.#open, 3.5 + Math.random()), at);
      },
    });
  }

  #mist(count: number) {
    for (let i = 0; i < count; i++) {
      const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: this.#soft, color: 0xc8d0d8, transparent: true, opacity: 0.16, depthWrite: false }));
      sprite.position.set(...this.#over(this.#open, 0.25 + Math.random() * 0.4));
      sprite.scale.set(3 + Math.random() * 2, 1.2 + Math.random() * 0.6, 1);
      sprite.renderOrder = 7;
      this.#fog.push(sprite);
      this.#group.add(sprite);
    }
  }

  #embers(count: number) {
    const positions = new Float32Array(count * 3);
    const seeds = new Float32Array(count);
    const fires = this.#fires;
    const respawn = (at: number) => {
      const fire = fires[Math.floor(Math.random() * fires.length)]!;
      positions.set([fire.x + 0.35 + Math.random() * 0.3, 0.2 + Math.random() * 0.3, fire.y + 0.35 + Math.random() * 0.3], at);
    };
    for (let i = 0; i < count; i++) {
      respawn(i * 3);
      positions[i * 3 + 1] = Math.random() * 1.6;
      seeds[i] = Math.random() * 10;
    }
    this.#add({
      points: this.#dots(positions, 0xffa040, 3, 0.85, true),
      positions,
      seeds,
      step: (field, i, dt, t) => {
        const at = i * 3;
        const seed = field.seeds[i]!;
        field.positions[at + 1]! += dt * (0.5 + (seed % 1) * 0.5);
        field.positions[at]! += Math.sin(t * 2 + seed) * dt * 0.15;
        if (field.positions[at + 1]! > 1.8) respawn(at);
      },
    });
  }

  #fireflies(count: number) {
    const positions = new Float32Array(count * 3);
    const seeds = new Float32Array(count);
    for (let i = 0; i < count; i++) {
      positions.set(this.#over(this.#grass, 0.2 + Math.random() * 0.6), i * 3);
      seeds[i] = Math.random() * 10;
    }
    const points = this.#dots(positions, 0xd8ff7a, 4, 0.9, true);
    const material = points.material as THREE.PointsMaterial;
    this.#add({
      points,
      positions,
      seeds,
      step: (field, i, dt, t) => {
        const at = i * 3;
        const seed = field.seeds[i]!;
        field.positions[at]! += Math.sin(t * 0.6 + seed * 3) * dt * 0.3;
        field.positions[at + 1]! += Math.sin(t * 1.3 + seed) * dt * 0.08;
        field.positions[at + 2]! += Math.cos(t * 0.5 + seed * 2) * dt * 0.3;
        if (i === 0) material.opacity = 0.55 + Math.sin(t * 2.4) * 0.35;
      },
    });
  }

  #dots(positions: Float32Array, colour: number, size: number, opacity: number, glow = false): THREE.Points {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
    return new THREE.Points(
      geometry,
      new THREE.PointsMaterial({ color: glow ? new THREE.Color(colour).multiplyScalar(2) : colour, size, sizeAttenuation: false, map: this.#soft, transparent: true, opacity, depthWrite: false, blending: glow ? THREE.AdditiveBlending : THREE.NormalBlending }),
    );
  }

  #add(field: Field) {
    field.points.frustumCulled = false;
    field.points.renderOrder = 7;
    this.#fields.push(field);
    this.#group.add(field.points);
  }
}

/// A soft round spot, white in the middle and clear at the edge.
function softTexture(): THREE.Texture {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 64;
  const context = canvas.getContext("2d")!;
  const gradient = context.createRadialGradient(32, 32, 0, 32, 32, 32);
  gradient.addColorStop(0, "rgba(255,255,255,1)");
  gradient.addColorStop(0.45, "rgba(255,255,255,0.5)");
  gradient.addColorStop(1, "rgba(255,255,255,0)");
  context.fillStyle = gradient;
  context.fillRect(0, 0, 64, 64);
  return new THREE.CanvasTexture(canvas);
}
