// Turns Quaternius's FBX models (CC0, from OpenGameArt) into GLB files that
// build-models.mjs can read like any other pack: three.js's own FBX loader and
// glTF exporter, run in Node, with each model's texture (if it has one) put back
// afterwards by glTF Transform, since the exporter needs a canvas to write images.
//
// Usage, from web/: node scripts/convert-fbx.mjs <downloads>
//
// <downloads> holds the packs' zips unpacked into folders of the zip's name (see
// PACKS). The GLBs are written to <downloads>/quaternius-glb, named
// `<pack>-<model>.glb`. Run with --list to print each model's animations instead.

import { NodeIO } from "@gltf-transform/core";
import fs from "node:fs";
import path from "node:path";
import sharp from "sharp";
import * as THREE from "three";
import { FBXLoader } from "three/examples/jsm/loaders/FBXLoader.js";
import { GLTFExporter } from "three/examples/jsm/exporters/GLTFExporter.js";

const args = process.argv.slice(2);
const list = args.includes("--list");
const [DL] = args.filter((arg) => !arg.startsWith("--"));
if (!DL) {
  console.error("Usage: node scripts/convert-fbx.mjs <downloads> [--list]");
  process.exit(1);
}

/// Each pack: its folder, the models wanted from it, how to find a texture its
/// FBX files don't name, and whether to lay its models down (weapons are made
/// standing on end, and lie flat on the map like other things dropped).
const PACKS = {
  cute: {
    dir: "cute/Cute Animated Monsters - Aug 2020",
    texture: (name) => `${name}_Texture.png`,
    models: ["Alien", "Alien_Tall", "Bee", "Cthulhu", "Cyclops", "Demon", "GreenDemon", "Mushroom", "Tree", "Yeti"],
  },
  monsters: { dir: "animated/Animated Monster Pack by @Quaternius", models: ["Bat", "Dragon", "Slime"] },
  animals: { dir: "animals2/Animal Pack Vol.2 by @Quaternius", models: ["Wolf"] },
  mech: { dir: "mech/Animated Mech Pack - March 2021", texture: (name) => `${name}_Texture.png`, models: ["George", "Leela", "Mike", "Stan"] },
  weapons: { dir: "weapons/Medieval Weapons Pack - Sept 2018", flat: true, models: ["Dagger", "Spear", "Bow_Wooden", "Sword"] },
  guns: { dir: "guns/Ultimate Gun Pack - July 2019", flat: true, models: ["Pistol_1", "AssaultRifle_1", "Shotgun_1", "SubmachineGun_1", "SniperRifle_1"] },
  rpg: { dir: "rpg/Ultimate RPG Items Pack - Aug 2019", models: ["Crystal1", "Crystal3", "Armor_Leather"] },
};
/// Textures are made smaller: they're drawn a few dozen pixels across.
const TEXTURE_SIZE = 256;

// The exporter reads its output through FileReader, which Node lacks.
globalThis.FileReader ??= class {
  readAsArrayBuffer(blob) {
    blob.arrayBuffer().then((buffer) => {
      this.result = buffer;
      this.onloadend?.();
    });
  }
};

/// Every file under a folder, by name in lower case.
function files(dir) {
  const found = new Map();
  for (const entry of fs.readdirSync(dir, { withFileTypes: true, recursive: true })) {
    if (entry.isFile()) found.set(entry.name.toLowerCase(), path.join(entry.parentPath ?? entry.path, entry.name));
  }
  return found;
}

const OUT = path.join(DL, "quaternius-glb");
fs.mkdirSync(OUT, { recursive: true });
const io = new NodeIO();

for (const [pack, { dir, models, texture: textureOf, flat }] of Object.entries(PACKS)) {
  const all = files(path.join(DL, dir));
  for (const name of models) {
    const fbx = all.get(`${name.toLowerCase()}.fbx`);
    if (!fbx) throw new Error(`${pack}: no ${name}.fbx`);
    // Textures are left out of the load and remembered by name, to add back later.
    const wanted = new Map();
    const manager = new THREE.LoadingManager();
    manager.addHandler(/\.(png|jpe?g|tga)$/i, {
      setPath() { return this; },
      load(url) {
        const texture = new THREE.Texture();
        texture.userData.file = decodeURIComponent(path.basename(url));
        return texture;
      },
    });
    const loader = new FBXLoader(manager);
    const data = fs.readFileSync(fbx);
    const scene = loader.parse(data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength), path.dirname(fbx) + "/");
    if (list) {
      console.log(`${pack}-${name}: ${scene.animations.map((clip) => clip.name).join(", ") || "(none)"}`);
      continue;
    }
    // FBX's Phong and Lambert materials become plain matte ones, keeping their
    // colour, vertex colours and texture.
    scene.traverse((node) => {
      if (!node.material) return;
      const swap = (material) => {
        const file = material.map?.userData.file ?? textureOf?.(name);
        if (file) wanted.set(material.name, file);
        return new THREE.MeshStandardMaterial({
          name: material.name,
          // The loader turns FBX colours linear; the map draws colours as given.
          color: file ? 0xffffff : material.color.clone().convertLinearToSRGB(),
          vertexColors: material.vertexColors,
          transparent: material.transparent,
          opacity: material.opacity,
          side: material.side,
          roughness: 0.9,
          metalness: 0,
        });
      };
      node.material = Array.isArray(node.material) ? node.material.map(swap) : swap(node.material);
    });
    if (flat) {
      scene.rotation.x = -Math.PI / 2;
      scene.updateMatrixWorld(true);
    }
    const exported = await new GLTFExporter().parseAsync(scene, { binary: true, animations: scene.animations, onlyVisible: false });
    const out = path.join(OUT, `${pack}-${name}.glb`);
    fs.writeFileSync(out, Buffer.from(exported));
    if (wanted.size) {
      const doc = await io.read(out);
      for (const material of doc.getRoot().listMaterials()) {
        const file = wanted.get(material.getName()) ?? [...wanted.values()][0];
        const png = all.get(file.toLowerCase());
        if (!png) throw new Error(`${pack}-${name}: no texture ${file}`);
        const image = await sharp(png).resize(TEXTURE_SIZE, TEXTURE_SIZE, { fit: "inside" }).png().toBuffer();
        const texture = doc.createTexture(path.basename(png)).setImage(image).setMimeType("image/png");
        material.setBaseColorTexture(texture).setBaseColorFactor([1, 1, 1, 1]);
      }
      await io.write(out, doc);
    }
    console.log(`${pack}-${name}`.padEnd(28), `${(fs.statSync(out).size / 1024).toFixed(0)} KB`, wanted.size ? "textured" : "", scene.animations.length ? `${scene.animations.length} clips` : "");
  }
}
