// Little bursts on the map: sparks where a blow or shot lands, a puff of dust for a
// miss, coins leaping up for money gained, a swirl round someone casting a spell,
// green motes rising for healing, gold stars for a level gained, and embers, frost
// or magic where a spell lands. Each is a handful of points that fly, fall and fade
// within a second, drawn two ways: glowing (added to what's behind, bright enough
// to bloom) and dull (dust).

import * as THREE from "three";

export type Burst = "sparks" | "dust" | "coins" | "swirl" | "heal" | "stars" | "embers" | "frost" | "magic";

interface Particle {
  position: THREE.Vector3;
  velocity: THREE.Vector3;
  colour: THREE.Color;
  /// Seconds it lives, and when it starts (ms, `performance.now`).
  life: number;
  start: number;
  size: number;
  /// How much it grows over its life (dust spreads).
  grow: number;
  gravity: number;
  drag: number;
  /// The ground it bounces on, if it bounces.
  floor: number | null;
  /// Circling a point as it rises, for swirls.
  orbit: { x: number; z: number; radius: number; angle: number; speed: number } | null;
}

/// At most this many of each at once; more are dropped.
const CAPACITY = 600;

/// How each kind looks and moves. Colours past 1 bloom.
const KINDS: Record<Burst, { count: number; colour: [number, number, number]; life: [number, number]; size: number; glow: boolean }> = {
  sparks: { count: 16, colour: [2.4, 1.9, 1.1], life: [0.3, 0.55], size: 0.07, glow: true },
  dust: { count: 10, colour: [0.55, 0.5, 0.42], life: [0.6, 0.9], size: 0.14, glow: false },
  coins: { count: 12, colour: [2.1, 1.65, 0.45], life: [0.8, 1.1], size: 0.09, glow: true },
  swirl: { count: 20, colour: [1.6, 1.1, 2.4], life: [0.6, 0.9], size: 0.06, glow: true },
  heal: { count: 14, colour: [0.7, 2.2, 0.9], life: [0.8, 1.2], size: 0.07, glow: true },
  stars: { count: 26, colour: [2.4, 2, 0.9], life: [0.9, 1.4], size: 0.08, glow: true },
  embers: { count: 18, colour: [2.6, 1.1, 0.3], life: [0.5, 0.9], size: 0.07, glow: true },
  frost: { count: 16, colour: [1.1, 1.9, 2.6], life: [0.4, 0.7], size: 0.07, glow: true },
  magic: { count: 18, colour: [1.8, 1.1, 2.6], life: [0.45, 0.8], size: 0.07, glow: true },
};

export class Particles {
  readonly #glowing: Cloud;
  readonly #dull: Cloud;

  constructor(scene: THREE.Object3D) {
    this.#glowing = new Cloud(scene, THREE.AdditiveBlending);
    this.#dull = new Cloud(scene, THREE.NormalBlending);
  }

  /// A burst of `kind` at a point (world units), `delay` ms from `now`, standing on
  /// ground `floor` high. `colour` changes a swirl's.
  burst(kind: Burst, at: THREE.Vector3, now: number, options: { delay?: number; floor?: number; colour?: [number, number, number] } = {}) {
    const style = KINDS[kind];
    const cloud = style.glow ? this.#glowing : this.#dull;
    const start = now + (options.delay ?? 0);
    const floor = options.floor ?? 0;
    const colour = new THREE.Color(...(options.colour ?? style.colour));
    for (let i = 0; i < style.count; i++) {
      const angle = Math.random() * Math.PI * 2;
      const out = new THREE.Vector3(Math.cos(angle), 0, Math.sin(angle));
      const particle: Particle = {
        position: at.clone(),
        velocity: new THREE.Vector3(),
        colour: colour.clone().multiplyScalar(0.8 + Math.random() * 0.4),
        life: style.life[0] + Math.random() * (style.life[1] - style.life[0]),
        start,
        size: style.size * (0.7 + Math.random() * 0.6),
        grow: 0,
        gravity: 0,
        drag: 0,
        floor: null,
        orbit: null,
      };
      switch (kind) {
        case "sparks":
          particle.velocity.copy(out.multiplyScalar(1.6 + Math.random() * 2)).setY(1 + Math.random() * 2);
          particle.gravity = 7;
          particle.drag = 2;
          break;
        case "dust":
          particle.position.y = floor + 0.05;
          particle.velocity.copy(out.multiplyScalar(0.5 + Math.random() * 0.5)).setY(0.15 + Math.random() * 0.3);
          particle.drag = 2.5;
          particle.grow = 2.2;
          break;
        case "coins":
          particle.velocity.copy(out.multiplyScalar(0.5 + Math.random() * 0.8)).setY(2.6 + Math.random() * 1.4);
          particle.gravity = 9;
          particle.floor = floor + 0.04;
          break;
        case "swirl":
        case "heal":
        case "stars": {
          const radius = kind === "heal" ? 0.32 : kind === "stars" ? 0.4 : 0.45;
          particle.orbit = { x: at.x, z: at.z, radius: radius * (0.7 + Math.random() * 0.5), angle, speed: (kind === "heal" ? 2.5 : 6) * (Math.random() < 0.5 ? 1 : 1.15) };
          particle.position.y = floor + Math.random() * 0.25;
          particle.velocity.set(0, kind === "heal" ? 0.6 + Math.random() * 0.4 : 0.9 + Math.random() * 0.9, 0);
          break;
        }
        case "embers":
          particle.velocity.copy(out.multiplyScalar(0.6 + Math.random() * 1.2)).setY(0.8 + Math.random() * 1.4);
          particle.gravity = -0.6;
          particle.drag = 1.5;
          break;
        case "frost":
          particle.velocity.copy(out.multiplyScalar(1.4 + Math.random() * 1.6)).setY(0.6 + Math.random() * 1.2);
          particle.gravity = 5;
          particle.drag = 2.5;
          break;
        case "magic":
          particle.velocity.copy(out.multiplyScalar(1 + Math.random() * 1.6)).setY((Math.random() - 0.3) * 1.6);
          particle.drag = 3.5;
          break;
      }
      cloud.add(particle);
    }
  }

  /// Moves everything by `delta` seconds, at `now`; `pixels` is how many pixels a
  /// world unit is on screen. True while anything is still flying.
  update(now: number, delta: number, pixels: number): boolean {
    const a = this.#glowing.update(now, delta, pixels);
    const b = this.#dull.update(now, delta, pixels);
    return a || b;
  }

  dispose() {
    this.#glowing.dispose();
    this.#dull.dispose();
  }
}

/// One set of points, drawn one way.
class Cloud {
  readonly #particles: Particle[] = [];
  readonly #positions = new Float32Array(CAPACITY * 3);
  readonly #colours = new Float32Array(CAPACITY * 4);
  readonly #sizes = new Float32Array(CAPACITY);
  readonly #geometry = new THREE.BufferGeometry();
  readonly #material: THREE.ShaderMaterial;
  readonly #points: THREE.Points;

  constructor(scene: THREE.Object3D, blending: THREE.Blending) {
    this.#geometry.setAttribute("position", new THREE.BufferAttribute(this.#positions, 3).setUsage(THREE.DynamicDrawUsage));
    this.#geometry.setAttribute("aColour", new THREE.BufferAttribute(this.#colours, 4).setUsage(THREE.DynamicDrawUsage));
    this.#geometry.setAttribute("aSize", new THREE.BufferAttribute(this.#sizes, 1).setUsage(THREE.DynamicDrawUsage));
    this.#geometry.setDrawRange(0, 0);
    this.#material = new THREE.ShaderMaterial({
      uniforms: { uPixels: { value: 100 } },
      vertexShader: /* glsl */ `
        attribute vec4 aColour;
        attribute float aSize;
        uniform float uPixels;
        varying vec4 vColour;
        void main() {
          vColour = aColour;
          gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
          gl_PointSize = max(1.0, aSize * uPixels);
        }`,
      fragmentShader: /* glsl */ `
        varying vec4 vColour;
        void main() {
          float fall = smoothstep(0.5, 0.1, length(gl_PointCoord - 0.5));
          if (fall <= 0.0) discard;
          gl_FragColor = vec4(vColour.rgb, vColour.a * fall);
        }`,
      transparent: true,
      depthWrite: false,
      blending,
    });
    this.#points = new THREE.Points(this.#geometry, this.#material);
    this.#points.frustumCulled = false;
    this.#points.renderOrder = 7;
    scene.add(this.#points);
  }

  add(particle: Particle) {
    if (this.#particles.length < CAPACITY) this.#particles.push(particle);
  }

  update(now: number, delta: number, pixels: number): boolean {
    this.#material.uniforms.uPixels!.value = pixels;
    let shown = 0;
    for (let i = this.#particles.length - 1; i >= 0; i--) {
      const particle = this.#particles[i]!;
      const age = (now - particle.start) / 1000;
      if (age > particle.life) {
        this.#particles.splice(i, 1);
        continue;
      }
      if (age < 0) continue;
      this.#move(particle, delta);
      const t = age / particle.life;
      const at = shown * 3;
      this.#positions[at] = particle.position.x;
      this.#positions[at + 1] = particle.position.y;
      this.#positions[at + 2] = particle.position.z;
      const colour = shown * 4;
      this.#colours[colour] = particle.colour.r;
      this.#colours[colour + 1] = particle.colour.g;
      this.#colours[colour + 2] = particle.colour.b;
      // In fast, out slowly.
      this.#colours[colour + 3] = Math.min(1, t * 12) * (1 - t) ** 1.4 * (particle.grow ? 0.55 : 1);
      this.#sizes[shown] = particle.size * (1 + particle.grow * t);
      shown++;
    }
    this.#geometry.setDrawRange(0, shown);
    for (const name of ["position", "aColour", "aSize"]) this.#geometry.getAttribute(name).needsUpdate = true;
    return this.#particles.length > 0;
  }

  #move(particle: Particle, delta: number) {
    const { velocity, position } = particle;
    velocity.y -= particle.gravity * delta;
    if (particle.drag) velocity.multiplyScalar(Math.max(0, 1 - particle.drag * delta));
    position.addScaledVector(velocity, delta);
    if (particle.orbit) {
      const orbit = particle.orbit;
      orbit.angle += orbit.speed * delta;
      orbit.radius *= 1 - 0.6 * delta;
      position.x = orbit.x + Math.cos(orbit.angle) * orbit.radius;
      position.z = orbit.z + Math.sin(orbit.angle) * orbit.radius;
    }
    if (particle.floor !== null && position.y < particle.floor) {
      position.y = particle.floor;
      velocity.y = Math.abs(velocity.y) * 0.35;
      velocity.x *= 0.6;
      velocity.z *= 0.6;
    }
  }

  dispose() {
    this.#points.removeFromParent();
    this.#geometry.dispose();
    this.#material.dispose();
  }
}
