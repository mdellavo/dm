// Packs the 3D map's models (`web/public/tilesets/models`) from the KayKit and
// Kenney packs, all CC0: each one self-contained GLB, with only the animations the
// map plays, without the spare weapons KayKit's heroes carry, and with its vertices
// quantized to make it smaller.
//
// Usage, from web/: node scripts/build-models.mjs <downloads> [name...]
//
// <downloads> holds each pack as it comes: KayKit's as their GitHub repositories
// (https://github.com/KayKit-Game-Assets/<name>), Kenney's as their zips unpacked
// into folders of the zip's name (https://kenney.nl/assets), and Quaternius's as
// GLBs made by convert-fbx.mjs, in `quaternius-glb`. Naming models (as written to
// public/tilesets/models, without `.glb`) builds only those.

import { NodeIO } from "@gltf-transform/core";
import { ALL_EXTENSIONS } from "@gltf-transform/extensions";
import { dedup, prune, quantize, resample } from "@gltf-transform/functions";
import fs from "node:fs";
import path from "node:path";

const [DL, ...ONLY] = process.argv.slice(2);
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
const RESTAURANT = `${kaykit("Restaurant-Bits", "restaurant_bits")}/Assets/gltf`;
const CITY = `${kaykit("City-Builder-Bits", "city_builder_bits")}/Assets/gltf`;
const SPACE_BASE = `${kaykit("Space-Base-Bits", "space_base_bits")}/Assets/gltf`;
const HEXES = `${kaykit("Medieval-Hexagon-Pack", "medieval_hexagon_pack")}/Assets/gltf`;
const CASTLE = kenney("kenney_castle-kit");
const TOWN = kenney("kenney_fantasy-town-kit_2.0");
const PIRATE = kenney("kenney_pirate-kit");
const HOLIDAY = kenney("kenney_holiday-kit");
const PLATFORMER = kenney("kenney_platformerKit_0", "GLTF format");
const CARS = kenney("kenney_car-kit_3.1");
const SUBURB = kenney("kenney_city-kit-suburban_2.0");
const COMMERCIAL = kenney("kenney_city-kit-commercial_2.1");
const INDUSTRIAL = kenney("kenney_city-kit-industrial_2.0");
const ROADS = kenney("kenney_city-kit-roads_2.2");
const FOOD = kenney("kenney_food-kit");
const HOME = `${DL}/kenney_furniturePack/GLB`;
const SHOP = kenney("kenney_mini-shop_2.1");
const BOATS = kenney("kenney_watercraft_kit_0");
const QUATERNIUS = `${DL}/quaternius-glb`;

/// The animations each family of characters plays: standing, walking, hurt, fallen.
const KAYKIT_MOVES = ["Idle", "Walking_A", "Hit_A", "Death_A_Pose"];
const KENNEY_MOVES = ["idle", "walk", "die", "emote-no"];
/// Quaternius's creatures, by the animations each keeps.
const QUATERNIUS_MOVES = {
  monster: ["MonsterArmature|Idle", "MonsterArmature|Walk", "MonsterArmature|HitRecieve", "MonsterArmature|Death", "MonsterArmature|Flying"],
  bat: ["BatArmature|Bat_Flying", "BatArmature|Bat_Hit", "BatArmature|Bat_Death"],
  dragon: ["DragonArmature|Dragon_Flying", "DragonArmature|Dragon_Hit", "DragonArmature|Dragon_Death"],
  slime: ["Armature|Slime_Idle", "Armature|Slime_Walk", "Armature|Slime_Death"],
  wolf: ["WolfArmature|Idle", "WolfArmature|Walking"],
  mech: ["RobotArmature|Idle", "RobotArmature|Walk", "RobotArmature|HitRecieve_1", "RobotArmature|Death"],
};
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
  ...["chest", "coin", "potion", "key", "table", "weapon-sword", "shield-round"].map((name) => [`dungeon-${name}`, `${DUNGEON_MINI}/${name}.glb`]),
  ...["altar-stone", "grave", "gravestone-round", "pine", "pine-crooked"].map((name) => [`graveyard-${name}`, `${GRAVEYARD}/${name}.glb`]),
  ...["character-female-a", "character-female-b", "character-female-c", "character-female-d", "character-male-a", "character-male-b", "character-male-c", "character-male-d", "character-male-e", "character-worker", "character-soldier", "character-alien", "character-robot"].map((name) => [`people-${name}`, `${PEOPLE}/${name}.glb`, KENNEY_MOVES]),
  ...["signpost", "workbench-anvil", "bucket", "tool-axe", "tool-hammer"].map((name) => [`survival-${name}`, `${SURVIVAL}/${name}.glb`]),
  ...["floor", "wall", "wall-door", "wall-corner", "wall-window", "computer", "computer-system", "display-wall", "container-tall", "table", "bed-single"].map((name) => [`station-${name}`, `${STATION}/${name}.glb`]),
  ["space-astronaut", `${SPACE}/astronaut.glb`],
  ...["spaceCraft1", "satelliteDish"].map((name) => [`space-${name}`, `${SPACE}/${name}.glb`]),
  // Things the DM can place, from every other pack: buildings, vehicles, furniture,
  // food, shops, camps, ships, siege engines and the holidays.
  ...["bed_decorated", "chair", "stool", "crates_stacked", "barrel_small"].map((name) => [`kaykit-${name}`, `${DUNGEON}/${name}`]),
  ...["stove_multi", "fridge_A", "oven", "food_burger", "food_ingredient_steak", "food_ingredient_cheese", "food_dinner", "chair_A", "table_round_A"].map((name) => [`kaykit-${name}`, `${RESTAURANT}/${name}.gltf`]),
  ...["car_sedan", "car_police", "car_taxi", "car_hatchback", "building_A", "building_C", "building_E", "building_G", "streetlight", "dumpster", "bench", "firehydrant"].map((name) => [`kaykit-${name}`, `${CITY}/${name}.gltf`]),
  ...["spacetruck", "lander_A", "solarpanel", "cargo_A"].map((name) => [`kaykit-${name}`, `${SPACE_BASE}/${name}.gltf`]),
  ...["home_A", "home_B", "tavern", "church", "tower_A", "windmill", "market", "well", "blacksmith", "castle"].map((name) => [`kaykit-hex-${name}`, `${HEXES}/buildings/blue/building_${name}_blue.gltf`]),
  ["kaykit-hex-tent", `${HEXES}/decoration/props/tent.gltf`],
  ...["bed_double_A", "couch_pillows", "chair_A", "table_low", "lamp_standing"].map((name) => [`kaykit-furniture-${name}`, `${FURNITURE}/${name}.gltf`]),
  ...["tower-square", "siege-catapult", "siege-ballista", "flag"].map((name) => [`castle-${name}`, `${CASTLE}/${name}.glb`]),
  ...["cart", "fountain-round", "stall-red", "stall-green", "lantern", "tree", "tree-crooked", "tree-high-round"].map((name) => [`town-${name}`, `${TOWN}/${name}.glb`]),
  ...["ship-pirate-medium", "boat-row-small", "cannon", "barrel", "crate", "flag-pirate", "palm-straight", "palm-bend", "chest", "tool-shovel"].map((name) => [`pirate-${name}`, `${PIRATE}/${name}.glb`]),
  ...["snowman", "tree-decorated", "present-a-cube", "present-b-round", "sled", "lantern-hanging"].map((name) => [`holiday-${name}`, `${HOLIDAY}/${name}.glb`]),
  ...["jewel", "crate", "flag", "coinGold"].map((name) => [`platformer-${name}`, `${PLATFORMER}/${name}.glb`]),
  ...["sedan", "police", "taxi", "ambulance", "firetruck", "truck", "tractor", "van", "suv"].map((name) => [`car-${name}`, `${CARS}/${name}.glb`]),
  ...["building-type-a", "building-type-c", "building-type-e", "building-type-h", "tree-large", "tree-small"].map((name) => [`suburb-${name}`, `${SUBURB}/${name}.glb`]),
  ...["building-a", "building-c", "building-skyscraper-a", "building-skyscraper-c"].map((name) => [`commercial-${name}`, `${COMMERCIAL}/${name}.glb`]),
  ...["building-a", "building-c", "water-tower", "windmill", "shipping-container-a", "solar-panel-flat"].map((name) => [`industrial-${name}`, `${INDUSTRIAL}/${name}.glb`]),
  ...["road-square", "light-square", "construction-barrier", "construction-cone", "dumpster"].map((name) => [`roads-${name}`, `${ROADS}/${name}.glb`]),
  ...["apple", "bread", "burger", "cake", "cheese", "cup-coffee", "fish", "meat-cooked", "pizza"].map((name) => [`food-${name}`, `${FOOD}/${name}.glb`]),
  ...["bedDouble", "chair", "loungeSofa", "desk", "bathtub", "televisionModern", "kitchenStove", "kitchenFridge", "tableCoffee", "bookcaseOpen"].map((name) => [`home-${name}`, `${HOME}/${name}.glb`]),
  ...["shelf-boxes", "cash-register", "shopping-cart", "floor", "floor-wood", "wall", "wall-window", "wall-door-rotate", "column", "character-employee"].map((name) => [`shop-${name}`, `${SHOP}/${name}.glb`, name === "character-employee" ? KENNEY_MOVES : []]),
  ...["boat-speed-a", "boat-fishing-small", "ship-large", "ship-small"].map((name) => [`boats-${name}`, `${BOATS}/${name}.glb`]),
  ...["tent", "campfire-pit", "tool-pickaxe", "tool-shovel", "box", "barrel"].map((name) => [`survival-${name}`, `${SURVIVAL}/${name}.glb`]),
  ...["hay-bale", "bench", "lantern-candle"].map((name) => [`graveyard-${name}`, `${GRAVEYARD}/${name}.glb`]),
  // Scenery scattered over the ground: grass, flowers, stones, crops, lilies, rubble,
  // bones and litter, and the bridge.
  ...["grass", "grass_large", "grass_leafs", "flower_redA", "flower_yellowB", "flower_purpleC", "mushroom_red", "mushroom_tanGroup", "plant_bushSmall", "plant_flatShort", "rock_smallA", "rock_smallC", "rock_smallFlatA", "stone_smallA", "stump_round", "log", "crops_cornStageC", "crops_wheatStageB", "crops_leafsStageB", "cactus_short", "cactus_tall", "lily_large", "lily_small", "bridge_wood"].map((name) => [`nature-${name}`, `${NATURE}/${name}.glb`]),
  ...["rubble_half", "floor_wood_large", "candle_lit"].map((name) => [`kaykit-${name}`, `${DUNGEON}/${name}`]),
  ...["bone_A", "bone_B", "skull"].map((name) => [`kaykit-${name}`, `${HALLOWEEN}/${name}.gltf`]),
  ...["trash_A", "trash_B"].map((name) => [`kaykit-${name}`, `${CITY}/${name}.gltf`]),
  ...["rocks-small", "snow-pile", "tree-snow-a"].map((name) => [`holiday-${name}`, `${HOLIDAY}/${name}.glb`]),
  // Quaternius's monsters, animals, mechs, weapons, guns and treasures.
  ...["Alien", "Alien_Tall", "Bee", "Cthulhu", "Cyclops", "Demon", "GreenDemon", "Mushroom", "Tree", "Yeti"].map((name) => [`q-cute-${name}`, `${QUATERNIUS}/cute-${name}.glb`, QUATERNIUS_MOVES.monster]),
  ["q-bat", `${QUATERNIUS}/monsters-Bat.glb`, QUATERNIUS_MOVES.bat],
  ["q-dragon", `${QUATERNIUS}/monsters-Dragon.glb`, QUATERNIUS_MOVES.dragon],
  ["q-slime", `${QUATERNIUS}/monsters-Slime.glb`, QUATERNIUS_MOVES.slime],
  ["q-wolf", `${QUATERNIUS}/animals-Wolf.glb`, QUATERNIUS_MOVES.wolf],
  ...["George", "Leela", "Mike", "Stan"].map((name) => [`q-mech-${name}`, `${QUATERNIUS}/mech-${name}.glb`, QUATERNIUS_MOVES.mech]),
  ...["weapons-Dagger", "weapons-Spear", "weapons-Bow_Wooden", "weapons-Sword", "guns-Pistol_1", "guns-AssaultRifle_1", "guns-Shotgun_1", "guns-SubmachineGun_1", "guns-SniperRifle_1", "rpg-Crystal1", "rpg-Crystal3", "rpg-Armor_Leather"].map((name) => [`q-${name}`, `${QUATERNIUS}/${name}.glb`]),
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
  if (ONLY.length && !ONLY.includes(name)) continue;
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
console.log(`${ONLY.length || MODELS.length} models, ${(total / 1024 / 1024).toFixed(1)} MB`);
