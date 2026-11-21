// Missiles and spells flying across the 3D map: what a round's `effects` say flew,
// from one thing to another. Arrows, rocks and thrown blades arc; shots and spells
// fly straight, glowing; lasers and lightning flash between the two at once. Each
// ends in a burst where it lands, beside its target if it missed. A blow in reach
// (`melee`) flies nothing: the attacker lunges (in the renderer) and it lands as a
// flash on the target.
//
// `shotTimes` says when each lands, so the map can hold a target's flinch, and the
// page its floating numbers, until then.

import * as THREE from "three";
import type { Effect } from "../types";

type Kind = Effect["kind"];

interface Style {
  /// Squares a second; 0 for one that's there at once, like a laser.
  speed: number;
  /// How high it arcs, as a share of the distance.
  arc: number;
  colour: number;
  /// It glows (and leaves a glowing trail) rather than being a solid thing.
  glow: number;
  /// How big the burst where it lands is, in squares.
  burst: number;
}

const STYLES: Record<Kind, Style> = {
  melee: { speed: 4, arc: 0, colour: 0xffffff, glow: 0, burst: 0.55 },
  arrow: { speed: 11, arc: 0.12, colour: 0xd8c39a, glow: 0, burst: 0.5 },
  thrown: { speed: 8, arc: 0.18, colour: 0xc9ced6, glow: 0, burst: 0.5 },
  rock: { speed: 7, arc: 0.3, colour: 0x8a847c, glow: 0, burst: 0.7 },
  bullet: { speed: 30, arc: 0, colour: 0xffe08a, glow: 0.35, burst: 0.45 },
  laser: { speed: 0, arc: 0, colour: 0xff4a5a, glow: 0.3, burst: 0.7 },
  lightning: { speed: 0, arc: 0, colour: 0xb8d8ff, glow: 0.35, burst: 1 },
  fire: { speed: 6, arc: 0.05, colour: 0xff8a30, glow: 0.75, burst: 1.3 },
  frost: { speed: 6, arc: 0.05, colour: 0x8fd8ff, glow: 0.65, burst: 1.1 },
  magic: { speed: 7, arc: 0.08, colour: 0xc08aff, glow: 0.65, burst: 1.1 },
};

/// How much brighter than white glowing things are drawn, so the map's bloom
/// picks them out.
const HDR = 2.2;

/// Each shot waits for things to finish moving, and they follow one another.
const START_MS = 650;
const BETWEEN_MS = 260;
/// A flash between two things lasts this long.
const FLASH_MS = 260;
const BURST_MS = 380;
const BEAM_MS = 1800;

/// When each effect starts and lands, in ms after the round arrives, for things
/// at `at` (squares apart). Flashes land as they start.
export function shotTimes(effects: Effect[], at: (id: string) => { x: number; y: number } | null): { start: number; impact: number }[] {
  return effects.map((effect, index) => {
    const start = START_MS + index * BETWEEN_MS;
    const style = STYLES[effect.kind] ?? STYLES.magic;
    const from = at(effect.from);
    const to = at(effect.to);
    const distance = from && to ? Math.hypot(to.x - from.x, to.y - from.y) : 0;
    const flight = effect.kind === "melee" ? 250 : style.speed ? THREE.MathUtils.clamp((distance / style.speed) * 1000, 140, 1100) : 0;
    return { start, impact: start + flight };
  });
}

interface Flying {
  object: THREE.Object3D;
  /// Faded in and out with it.
  materials: (THREE.Material & { opacity: number })[];
  from: THREE.Vector3;
  to: THREE.Vector3;
  start: number;
  impact: number;
  style: Style;
  kind: Kind;
  trail: THREE.Sprite[];
  burst: THREE.Sprite | null;
  missed: boolean;
  /// Whether it has left yet, for `onCast`.
  away: boolean;
  done: boolean;
}

/// Kinds that are spells, cast with a swirl round the caster.
const SPELLS = new Set<Kind>(["fire", "frost", "magic", "lightning"]);

export class Projectiles {
  readonly #group = new THREE.Group();
  readonly #glow: THREE.Texture;
  #flying: Flying[] = [];
  /// Columns of light rising where someone levelled up.
  #beams: { mesh: THREE.Mesh; start: number }[] = [];
  /// A spell leaving its caster, from a point, of a kind.
  onCast: ((at: THREE.Vector3, kind: Kind) => void) | null = null;
  /// Something landing at a point (beside its target, if it missed).
  onLand: ((at: THREE.Vector3, kind: Kind, missed: boolean) => void) | null = null;

  constructor(scene: THREE.Object3D) {
    scene.add(this.#group);
    this.#glow = glowTexture();
  }

  /// Sets effects flying at `now`: each from one point to another (world units),
  /// timed by `times` (from `shotTimes`).
  fire(shots: { effect: Effect; from: THREE.Vector3; to: THREE.Vector3; start: number; impact: number }[], now: number) {
    for (const shot of shots) {
      const style = STYLES[shot.effect.kind] ?? STYLES.magic;
      const { object, materials } = this.#make(shot.effect.kind, style, shot.from, shot.to);
      object.visible = false;
      this.#group.add(object);
      this.#flying.push({ object, materials, from: shot.from, to: shot.to, start: now + shot.start, impact: now + shot.impact, style, kind: shot.effect.kind, trail: [], burst: null, missed: !!shot.effect.missed, away: false, done: false });
    }
  }

  /// A column of golden light rising at a point and fading, for a level gained.
  beam(at: THREE.Vector3, now: number) {
    const material = new THREE.MeshBasicMaterial({ color: new THREE.Color(0xffd65c).multiplyScalar(1.6), transparent: true, opacity: 0, blending: THREE.AdditiveBlending, depthWrite: false, side: THREE.DoubleSide });
    const mesh = new THREE.Mesh(new THREE.CylinderGeometry(0.32, 0.42, 3, 20, 1, true).translate(0, 1.5, 0), material);
    mesh.position.copy(at);
    mesh.renderOrder = 6;
    this.#group.add(mesh);
    this.#beams.push({ mesh, start: now });
  }

  /// Moves everything flying to where it is at `now`. True while any still is.
  update(now: number): boolean {
    for (const flying of this.#flying) this.#step(flying, now);
    const gone = this.#flying.filter((flying) => flying.done);
    for (const flying of gone) this.#remove(flying);
    this.#flying = this.#flying.filter((flying) => !flying.done);
    for (const beam of this.#beams) {
      const t = (now - beam.start) / BEAM_MS;
      const material = beam.mesh.material as THREE.MeshBasicMaterial;
      material.opacity = t < 0.15 ? (t / 0.15) * 0.55 : Math.max(0, 0.55 * (1 - (t - 0.15) / 0.85));
      beam.mesh.scale.set(1 + t * 0.4, 0.4 + Math.min(1, t * 3) * 0.6, 1 + t * 0.4);
      beam.mesh.rotation.y = t * 2;
    }
    const faded = this.#beams.filter((beam) => now - beam.start >= BEAM_MS);
    for (const beam of faded) {
      beam.mesh.removeFromParent();
      beam.mesh.geometry.dispose();
      (beam.mesh.material as THREE.Material).dispose();
    }
    this.#beams = this.#beams.filter((beam) => now - beam.start < BEAM_MS);
    return this.#flying.length > 0 || this.#beams.length > 0;
  }

  dispose() {
    for (const flying of this.#flying) this.#remove(flying);
    this.#flying = [];
    for (const beam of this.#beams) {
      beam.mesh.geometry.dispose();
      (beam.mesh.material as THREE.Material).dispose();
    }
    this.#beams = [];
    this.#glow.dispose();
    this.#group.removeFromParent();
  }

  #step(flying: Flying, now: number) {
    const { style } = flying;
    if (now < flying.start) return;
    if (!flying.away) {
      flying.away = true;
      if (SPELLS.has(flying.kind)) this.onCast?.(flying.from, flying.kind);
    }
    const flash = style.speed === 0;
    const landed = now >= flying.impact + (flash ? FLASH_MS : 0);
    if (!landed) {
      flying.object.visible = true;
      if (flash) {
        // A beam or a bolt between the two, fading.
        const fade = 1 - (now - flying.start) / FLASH_MS;
        for (const material of flying.materials) material.opacity = Math.max(0, fade);
        if (flying.kind === "lightning") flying.object.children.forEach((segment, i) => (segment.visible = (Math.floor(now / 50) + i) % 3 !== 0));
      } else {
        const t = (now - flying.start) / Math.max(1, flying.impact - flying.start);
        const here = this.#along(flying, t);
        const ahead = this.#along(flying, Math.min(1, t + 0.02));
        flying.object.position.copy(here);
        if (flying.kind === "rock" || flying.kind === "thrown") flying.object.rotation.set(now / 60, now / 90, 0);
        else flying.object.lookAt(ahead);
        if (style.glow) this.#trailAt(flying, here);
      }
    } else if (!flying.burst) {
      flying.object.visible = false;
      this.onLand?.(flying.to, flying.kind, flying.missed);
      flying.burst = this.#sprite(style.colour, style.burst * 0.3);
      flying.burst.position.copy(flying.to);
      this.#group.add(flying.burst);
    }
    for (const sprite of flying.trail) {
      const material = sprite.material as THREE.SpriteMaterial;
      material.opacity -= 0.06;
      sprite.scale.multiplyScalar(0.94);
    }
    if (flying.burst) {
      const t = (now - flying.impact - (flash ? FLASH_MS : 0)) / BURST_MS;
      flying.burst.scale.setScalar(style.burst * (0.3 + t * 0.9));
      (flying.burst.material as THREE.SpriteMaterial).opacity = Math.max(0, 1 - t);
      if (t >= 1) flying.done = true;
    }
  }

  /// Where along its path it is at `t` (0 to 1): a straight line lifted into an arc.
  #along(flying: Flying, t: number): THREE.Vector3 {
    const point = flying.from.clone().lerp(flying.to, t);
    point.y += Math.sin(Math.PI * t) * flying.style.arc * flying.from.distanceTo(flying.to);
    return point;
  }

  /// A glowing trail: a sprite left behind now and then, shrinking and fading.
  #trailAt(flying: Flying, at: THREE.Vector3) {
    const last = flying.trail[flying.trail.length - 1];
    if (last && last.position.distanceTo(at) < 0.12) return;
    const sprite = this.#sprite(flying.style.colour, flying.style.glow * 0.8);
    sprite.position.copy(at);
    (sprite.material as THREE.SpriteMaterial).opacity = 0.7;
    this.#group.add(sprite);
    flying.trail.push(sprite);
    if (flying.trail.length > 14) {
      const old = flying.trail.shift()!;
      old.removeFromParent();
      old.material.dispose();
    }
  }

  #sprite(colour: number, size: number): THREE.Sprite {
    // Brighter than white, so it blooms.
    const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: this.#glow, color: new THREE.Color(colour).multiplyScalar(HDR), transparent: true, blending: THREE.AdditiveBlending, depthWrite: false }));
    sprite.scale.setScalar(size);
    sprite.renderOrder = 6;
    return sprite;
  }

  /// What flies: a solid thing, a glowing ball, or a beam or bolt between the two.
  #make(kind: Kind, style: Style, from: THREE.Vector3, to: THREE.Vector3): { object: THREE.Object3D; materials: (THREE.Material & { opacity: number })[] } {
    const solid = (colour: number) => new THREE.MeshBasicMaterial({ color: colour, transparent: true });
    // A blow: nothing in the air, only the flash where it lands.
    if (kind === "melee") return { object: new THREE.Group(), materials: [] };
    if (kind === "laser") {
      const length = from.distanceTo(to);
      const material = new THREE.MeshBasicMaterial({ color: new THREE.Color(style.colour).multiplyScalar(HDR), transparent: true, blending: THREE.AdditiveBlending, depthWrite: false });
      const beam = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.03, length, 6).rotateX(Math.PI / 2).translate(0, 0, length / 2), material);
      beam.position.copy(from);
      beam.lookAt(to);
      return { object: beam, materials: [material] };
    }
    if (kind === "lightning") {
      // A jagged bolt: short beams between points knocked sideways at random.
      const material = new THREE.MeshBasicMaterial({ color: new THREE.Color(style.colour).multiplyScalar(HDR), transparent: true, blending: THREE.AdditiveBlending, depthWrite: false });
      const bolt = new THREE.Group();
      const points = [from.clone()];
      for (let i = 1; i < 7; i++) points.push(from.clone().lerp(to, i / 7).add(new THREE.Vector3((Math.random() - 0.5) * 0.35, (Math.random() - 0.5) * 0.35, (Math.random() - 0.5) * 0.35)));
      points.push(to.clone());
      for (let i = 1; i < points.length; i++) {
        const a = points[i - 1]!;
        const b = points[i]!;
        const length = a.distanceTo(b);
        const segment = new THREE.Mesh(new THREE.CylinderGeometry(0.025, 0.025, length, 5).rotateX(Math.PI / 2).translate(0, 0, length / 2), material);
        segment.position.copy(a);
        segment.lookAt(b);
        bolt.add(segment);
      }
      return { object: bolt, materials: [material] };
    }
    if (style.glow) {
      // A bright core inside its glow.
      const group = new THREE.Group();
      const core = solid(kind === "bullet" ? 0xfff6d8 : 0xffffff);
      core.color.multiplyScalar(HDR);
      const ball = new THREE.Mesh(new THREE.SphereGeometry(kind === "bullet" ? 0.035 : 0.07, 10, 8), core);
      if (kind === "bullet") ball.scale.set(1, 1, 3);
      group.add(ball, this.#sprite(style.colour, style.glow));
      return { object: group, materials: [core] };
    }
    if (kind === "rock") {
      const material = new THREE.MeshLambertMaterial({ color: style.colour, transparent: true });
      return { object: new THREE.Mesh(new THREE.DodecahedronGeometry(0.1), material), materials: [material] };
    }
    if (kind === "thrown") {
      const material = solid(style.colour);
      return { object: new THREE.Mesh(new THREE.BoxGeometry(0.05, 0.03, 0.3), material), materials: [material] };
    }
    // An arrow: a shaft with a head, pointing the way it flies.
    const shaft = solid(style.colour);
    const head = solid(0x9aa2ad);
    const arrow = new THREE.Group();
    arrow.add(new THREE.Mesh(new THREE.CylinderGeometry(0.012, 0.012, 0.42, 5).rotateX(Math.PI / 2), shaft));
    arrow.add(new THREE.Mesh(new THREE.ConeGeometry(0.03, 0.08, 6).rotateX(Math.PI / 2).translate(0, 0, 0.24), head));
    return { object: arrow, materials: [shaft, head] };
  }

  #remove(flying: Flying) {
    for (const object of [flying.object, flying.burst, ...flying.trail]) {
      if (!object) continue;
      object.removeFromParent();
      object.traverse((child) => {
        // Sprites share one geometry across three.js, so only theirs is kept.
        if (child instanceof THREE.Mesh) child.geometry.dispose();
        if (child instanceof THREE.Mesh || child instanceof THREE.Sprite) (child.material as THREE.Material).dispose();
      });
    }
  }
}

function glowTexture(): THREE.Texture {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 64;
  const context = canvas.getContext("2d")!;
  const gradient = context.createRadialGradient(32, 32, 0, 32, 32, 32);
  gradient.addColorStop(0, "rgba(255,255,255,1)");
  gradient.addColorStop(0.3, "rgba(255,255,255,0.6)");
  gradient.addColorStop(1, "rgba(255,255,255,0)");
  context.fillStyle = gradient;
  context.fillRect(0, 0, 64, 64);
  return new THREE.CanvasTexture(canvas);
}
