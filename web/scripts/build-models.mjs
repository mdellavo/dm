// Packs the 3D map's models (`web/public/tilesets/models`) from the KayKit and
// Kenney packs, all CC0: each one self-contained GLB, with only the animations the
// map plays, without the spare weapons KayKit's heroes carry, and with its vertices
// quantized to make it smaller.
//
// Usage, from web/: node scripts/build-models.mjs <downloads>
//
// <downloads> holds each pack as it comes: KayKit's as their GitHub repositories
// (https://github.com/KayKit-Game-Assets/<name>), Kenney's as their zips unpacked
// into folders of the zip's name (https://kenney.nl/assets).

import { NodeIO } from "@gltf-transform/core";
import { ALL_EXTENSIONS } from "@gltf-transform/extensions";
import { dedup, prune, quantize, resample } from "@gltf-transform/functions";
import fs from "node:fs";
import path from "node:path";

const [DL] = process.argv.slice(2);
if (!DL) {
  console.error("Usage: node scripts/build-models.mjs <downloads>");
  process.exit(1);
}
const OUT = new URL("../public/tilesets/models/", import.meta.url).pathname;

const kaykit = (pack, folder) => `${DL}/KayKit-${pack}-1.0/addons/kaykit_${folder}`;
const DUNGEON = `${kaykit("Dungeon-Remastered", "dungeon_remastered")}/Assets/gltf`;
const HEROES = `${kaykit("Character-Pack-Adventures", "character_pack_adventures")}/Characters/gltf`;
const SKELETONS = `${kaykit("Character-Pack-Skeletons", "character_pack_skeletons")}/Characters/gltf`;
const HALLOWEEN = `${kaykit("Halloween-Bits", "halloween_bits")}/Assets/gltf`;
const FURNITURE = `${kaykit("Furniture-Bits", "furniture_bits")}/Assets/gltf`;
const kenney = (pack, format = "GLB format") => `${DL}/${pack}/Models/${format}`;
const NATURE = kenney("Nature_Kit_2.1", "GLTF format");
const GRAVEYARD = kenney("kenney_graveyard-kit_5.0");
const DUNGEON_MINI = kenney("kenney_mini-dungeon_2.0");
const PEOPLE = kenney("kenney_mini-characters_2.0");
const SURVIVAL = kenney("kenney_survival-kit");
const STATION = kenney("kenney_space-station-kit");
const SPACE = `${DL}/space-kit-1.0/GLB`;

/// The animations each family of characters plays: standing, walking, hurt, fallen.
const KAYKIT_MOVES = ["Idle", "Walking_A", "Hit_A", "Death_A_Pose"];
const KENNEY_MOVES = ["idle", "walk", "die", "emote-no"];
/// KayKit's heroes carry every weapon they might use; each keeps one set.
const SPARE = {
  Knight: ["1H_Sword_Offhand", "Badge_Shield", "Rectangle_Shield", "Spike_Shield", "2H_Sword"],
  Mage: ["Spellbook", "Spellbook_open", "1H_Wand"],
  Rogue: ["Knife_Offhand", "1H_Crossbow", "2H_Crossbow", "Throwable"],
  Rogue_Hooded: ["Knife_Offhand", "1H_Crossbow", "Knife", "Throwable"],
  Barbarian: ["1H_Axe_Offhand", "Barbarian_Round_Shield", "1H_Axe", "Mug"],
};

/// [name in the output, source file, animations to keep]
const MODELS = [
  ...["floor_tile_large", "floor_tile_large_rocks", "wall", "wall_cracked", "wall_doorway", "pillar", "chest", "chest_gold", "coin_stack_small", "sword_shield", "key", "bottle_A_brown", "bottle_A_labeled_green", "bottle_C_green", "table_medium_decorated_A", "shelf_large", "barrel_large", "keg_decorated"].map((name) => [`kaykit-${name}`, `${DUNGEON}/${name}`]),
  ...["Knight", "Mage", "Rogue", "Rogue_Hooded", "Barbarian"].map((name) => [`kaykit-${name}`, `${HEROES}/${name}.glb`, KAYKIT_MOVES]),
  ...["Skeleton_Warrior", "Skeleton_Mage"].map((name) => [`kaykit-${name}`, `${SKELETONS}/${name}.glb`, KAYKIT_MOVES]),
  ...["shrine_candles", "grave_A", "gravestone"].map((name) => [`kaykit-${name}`, `${HALLOWEEN}/${name}.gltf`]),
  ["kaykit-shelf_A_big", `${FURNITURE}/shelf_A_big.gltf`],
  ...["tree_oak", "tree_default", "tree_detailed", "tree_pineRoundC", "tree_pineTallA"].map((name) => [`nature-${name}`, `${NATURE}/${name}.glb`]),
  ...["character-zombie", "character-vampire", "character-ghost", "character-keeper"].map((name) => [`graveyard-${name}`, `${GRAVEYARD}/${name}.glb`, KENNEY_MOVES]),
  ...["character-human", "character-orc"].map((name) => [`dungeon-${name}`, `${DUNGEON_MINI}/${name}.glb`, KENNEY_MOVES]),
  ...["character-female-a", "character-female-b", "character-female-c", "character-female-d", "character-male-a", "character-male-b", "character-male-c", "character-male-d", "character-male-e", "character-worker", "character-soldier", "character-alien", "character-robot"].map((name) => [`people-${name}`, `${PEOPLE}/${name}.glb`, KENNEY_MOVES]),
  ...["signpost", "workbench-anvil", "bucket", "tool-axe", "tool-hammer"].map((name) => [`survival-${name}`, `${SURVIVAL}/${name}.glb`]),
  ...["floor", "wall", "wall-door", "wall-corner", "wall-window", "computer", "computer-system", "display-wall", "container-tall", "table", "bed-single"].map((name) => [`station-${name}`, `${STATION}/${name}.glb`]),
  ["space-astronaut", `${SPACE}/astronaut.glb`],
];

/// KayKit's dungeon pieces come as `name.gltf.glb`, a few as `name.glb`.
function source(file) {
  if (path.extname(file)) return file;
  return [`${file}.gltf.glb`, `${file}.glb`].find((candidate) => fs.existsSync(candidate)) ?? `${file}.gltf.glb`;
}

const io = new NodeIO().registerExtensions(ALL_EXTENSIONS);
fs.mkdirSync(OUT, { recursive: true });
let total = 0;
for (const [name, file, moves = []] of MODELS) {
  const doc = await io.read(source(file));
  const root = doc.getRoot();
  // An animation's keyframes go with it (disposing it alone leaves them behind),
  // except those it shares with one that stays.
  const kept = new Set(root.listAnimations().filter((animation) => moves.includes(animation.getName())).flatMap((animation) => animation.listSamplers().flatMap((sampler) => [sampler.getInput(), sampler.getOutput()])));
  for (const animation of root.listAnimations()) {
    if (moves.includes(animation.getName())) continue;
    for (const sampler of animation.listSamplers()) for (const accessor of [sampler.getInput(), sampler.getOutput()]) if (accessor && !kept.has(accessor)) accessor.dispose();
    animation.dispose();
  }
  const spare = SPARE[name.replace(/^kaykit-/, "")] ?? [];
  for (const node of root.listNodes()) if (spare.includes(node.getName())) node.dispose();
  await doc.transform(resample(), dedup(), quantize(), prune());
  const out = path.join(OUT, `${name}.glb`);
  await io.write(out, doc);
  const size = fs.statSync(out).size;
  total += size;
  const missing = moves.filter((move) => !root.listAnimations().some((animation) => animation.getName() === move));
  console.log(`${name.padEnd(36)} ${(size / 1024).toFixed(0).padStart(6)} KB${missing.length ? `  missing: ${missing.join(", ")}` : ""}`);
}
console.log(`${MODELS.length} models, ${(total / 1024 / 1024).toFixed(1)} MB`);
