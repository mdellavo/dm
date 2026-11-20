"""Writes the 3D map's model kits (web/public/tilesets/models/*.json): which model
draws each kind of ground and each look, for each tileset that has models.

Every model is named once here, with its size. Each look has a list of models it
could be, best first, for fantasy games and for modern ones; a kit takes the first
its makers allow. A look no model draws is drawn from the tileset's pictures.

Run from anywhere, after build-models.mjs; then run add-model-tilesets.py if the
list of kits changed.
"""

import json
import os

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "public", "tilesets", "models")

RIGS = {
    "kaykit": {"idle": "Idle", "walk": "Walking_A", "hit": "Hit_A", "dead": "Death_A_Pose"},
    "kenney": {"idle": "idle", "walk": "walk", "hit": "emote-no", "dead": "die"},
    # Quaternius's: walkers, fliers (which fly in place, standing or moving), and
    # creatures with clips of their own.
    "q-monster": {"idle": "MonsterArmature|Idle", "walk": "MonsterArmature|Walk", "hit": "MonsterArmature|HitRecieve", "dead": "MonsterArmature|Death"},
    "q-flier": {"idle": "MonsterArmature|Flying", "hit": "MonsterArmature|HitRecieve", "dead": "MonsterArmature|Death"},
    "q-bat": {"idle": "BatArmature|Bat_Flying", "hit": "BatArmature|Bat_Hit", "dead": "BatArmature|Bat_Death"},
    "q-dragon": {"idle": "DragonArmature|Dragon_Flying", "hit": "DragonArmature|Dragon_Hit", "dead": "DragonArmature|Dragon_Death"},
    "q-slime": {"idle": "Armature|Slime_Idle", "walk": "Armature|Slime_Walk", "dead": "Armature|Slime_Death"},
    "q-wolf": {"idle": "WolfArmature|Idle", "walk": "WolfArmature|Walking"},
    "q-mech": {"idle": "RobotArmature|Idle", "walk": "RobotArmature|Walk", "hit": "RobotArmature|HitRecieve_1", "dead": "RobotArmature|Death"},
}

MODELS = {}


def model(name, src, scale=None, fit=None, rig=None, lift=None, turn=None):
    """A model, by the name kits use, from its GLB, scaled by `scale` or fitted to
    `fit` squares across."""
    d = {"src": src + ".glb"}
    if scale is not None:
        d["scale"] = scale
    if fit is not None:
        d["fit"] = fit
    if rig:
        d["rig"] = rig
    if lift is not None:
        d["lift"] = lift
    if turn is not None:
        d["turn"] = turn
    assert name not in MODELS, name
    MODELS[name] = d


# KayKit is built 4 units to a square.
for n in ["floor_tile_large", "floor_tile_large_rocks", "wall", "wall_cracked", "wall_doorway", "pillar", "table_medium_decorated_A", "chest", "chest_gold", "shrine_candles"]:
    model(n.replace("_", "-"), f"kaykit-{n}", 0.25)
for n, s in [("coin_stack_small", 0.4), ("sword_shield", 0.3), ("key", 0.5), ("bottle_A_brown", 0.5), ("bottle_A_labeled_green", 0.5), ("bottle_C_green", 0.5), ("grave_A", 0.3), ("gravestone", 0.35), ("shelf_A_big", 0.3)]:
    model(n.replace("_", "-"), f"kaykit-{n}", s)
for n in ["Knight", "Mage", "Rogue", "Rogue_Hooded", "Barbarian", "Skeleton_Warrior", "Skeleton_Mage"]:
    model(n.lower().replace("_", "-"), f"kaykit-{n}", 0.25, rig="kaykit")
for n, fit in [("bed_decorated", 0.8), ("chair", 0.35), ("stool", 0.3), ("crates_stacked", 0.6), ("barrel_small", 0.4), ("barrel_large", 0.5), ("keg_decorated", 0.55), ("shelf_large", 0.9)]:
    model(f"kk-{n}", f"kaykit-{n}", fit=fit)
for n, fit in [("stove_multi", 0.5), ("fridge_A", 0.5), ("oven", 0.5), ("food_burger", 0.3), ("food_ingredient_steak", 0.35), ("food_ingredient_cheese", 0.3), ("food_dinner", 0.4), ("chair_A", 0.35), ("table_round_A", 0.7)]:
    model(f"kk-{n}", f"kaykit-{n}", fit=fit)
for n, fit in [("car_sedan", 0.95), ("car_police", 0.95), ("car_taxi", 0.95), ("car_hatchback", 0.9), ("building_A", 1.4), ("building_C", 1.4), ("building_E", 1.4), ("building_G", 1.5), ("streetlight", 0.35), ("dumpster", 0.6), ("bench", 0.7), ("firehydrant", 0.25)]:
    model(f"kk-{n}", f"kaykit-{n}", fit=fit)
for n, fit in [("spacetruck", 0.9), ("lander_A", 1.0), ("solarpanel", 0.9), ("cargo_A", 0.5)]:
    model(f"kk-{n}", f"kaykit-{n}", fit=fit)
for n, fit in [("home_A", 1.2), ("home_B", 1.2), ("tavern", 1.4), ("church", 1.4), ("tower_A", 1.0), ("windmill", 1.3), ("market", 1.0), ("well", 0.8), ("blacksmith", 1.3), ("castle", 2.0), ("tent", 0.9)]:
    model(f"kk-hex-{n}", f"kaykit-hex-{n}", fit=fit)
for n, fit in [("bed_double_A", 0.8), ("couch_pillows", 0.8), ("chair_A", 0.35), ("table_low", 0.6), ("lamp_standing", 0.3)]:
    model(f"kk-furniture-{n}", f"kaykit-furniture-{n}", fit=fit)

# Kenney is built a unit to a square; people stand about two thirds of one.
for n in ["character-zombie", "character-vampire", "character-ghost", "character-keeper"]:
    model(n.replace("character-", ""), f"graveyard-{n}", 0.8, rig="kenney")
for n in ["character-human", "character-orc"]:
    model(n.replace("character-", ""), f"dungeon-{n}", 0.8, rig="kenney")
for n in ["female-a", "female-b", "female-c", "female-d", "male-a", "male-b", "male-c", "male-d", "male-e", "worker", "soldier", "alien", "robot"]:
    model(n, f"people-character-{n}", 0.85, rig="kenney")
model("employee", "shop-character-employee", 0.85, rig="kenney")
for n in ["tree_oak", "tree_default", "tree_detailed", "tree_pineRoundC", "tree_pineTallA"]:
    model(n.replace("_", "-"), f"nature-{n}", 1.15)
for n, s in [("signpost", 0.8), ("workbench-anvil", 0.8), ("bucket", 0.8), ("tool-axe", 0.8), ("tool-hammer", 0.8)]:
    model(n, f"survival-{n}", s)
for n in ["floor", "wall", "wall-door", "wall-corner", "wall-window", "computer", "computer-system", "display-wall", "container-tall", "table", "bed-single"]:
    model("station-" + n, f"station-{n}", 1, lift=-0.28 if n == "floor" else None)
model("astronaut", "space-astronaut", 0.13)
for name, src, s in [("md-chest", "dungeon-chest", 1), ("md-coin", "dungeon-coin", 0.8), ("md-potion", "dungeon-potion", 1), ("md-key", "dungeon-key", 0.8),
                     ("md-table", "dungeon-table", 1.1), ("md-sword", "dungeon-weapon-sword", 1.4), ("md-shield", "dungeon-shield-round", 1.4),
                     ("altar-stone", "graveyard-altar-stone", 0.9), ("grave-kenney", "graveyard-grave", 0.9), ("gravestone-kenney", "graveyard-gravestone-round", 1.1),
                     ("pine", "graveyard-pine", 0.65), ("pine-crooked", "graveyard-pine-crooked", 0.65)]:
    model(name, src, s)
fitted = {
    "space-spaceCraft1": 1.6, "space-satelliteDish": 0.8,
    "castle-tower-square": 1.0, "castle-siege-catapult": 1.0, "castle-siege-ballista": 0.9, "castle-flag": 0.35,
    "town-cart": 0.9, "town-fountain-round": 1.0, "town-stall-red": 0.9, "town-stall-green": 0.9, "town-lantern": 0.3,
    "town-tree": 0.9, "town-tree-crooked": 0.9, "town-tree-high-round": 0.9,
    "pirate-ship-pirate-medium": 2.4, "pirate-boat-row-small": 0.9, "pirate-cannon": 0.7, "pirate-barrel": 0.45, "pirate-crate": 0.5,
    "pirate-flag-pirate": 0.4, "pirate-palm-straight": 0.8, "pirate-palm-bend": 0.8, "pirate-chest": 0.5, "pirate-tool-shovel": 0.45,
    "holiday-snowman": 0.6, "holiday-tree-decorated": 0.9, "holiday-present-a-cube": 0.35, "holiday-present-b-round": 0.35, "holiday-sled": 0.7, "holiday-lantern-hanging": 0.3,
    "platformer-jewel": 0.3, "platformer-crate": 0.5, "platformer-flag": 0.4, "platformer-coinGold": 0.3,
    "car-sedan": 0.95, "car-police": 0.95, "car-taxi": 0.95, "car-ambulance": 1.15, "car-firetruck": 1.3, "car-truck": 1.2, "car-tractor": 0.9, "car-van": 1.05, "car-suv": 1.0,
    "suburb-building-type-a": 1.4, "suburb-building-type-c": 1.4, "suburb-building-type-e": 1.4, "suburb-building-type-h": 1.4,
    "suburb-tree-large": 0.9, "suburb-tree-small": 0.7,
    "commercial-building-a": 1.4, "commercial-building-c": 1.4, "commercial-building-skyscraper-a": 1.4, "commercial-building-skyscraper-c": 1.4,
    "industrial-building-a": 1.6, "industrial-building-c": 1.6, "industrial-water-tower": 1.0, "industrial-windmill": 1.2,
    "industrial-shipping-container-a": 1.4, "industrial-solar-panel-flat": 0.9,
    "roads-road-square": 1.0, "roads-light-square": 0.35, "roads-construction-barrier": 0.8, "roads-construction-cone": 0.25, "roads-dumpster": 0.6,
    "food-apple": 0.25, "food-bread": 0.35, "food-burger": 0.3, "food-cake": 0.35, "food-cheese": 0.3, "food-cup-coffee": 0.2, "food-fish": 0.4, "food-meat-cooked": 0.35, "food-pizza": 0.4,
    "home-bedDouble": 0.8, "home-chair": 0.35, "home-loungeSofa": 0.8, "home-desk": 0.7, "home-bathtub": 0.7, "home-televisionModern": 0.5,
    "home-kitchenStove": 0.5, "home-kitchenFridge": 0.5, "home-tableCoffee": 0.6, "home-bookcaseOpen": 0.8,
    "shop-shelf-boxes": 0.9, "shop-cash-register": 0.5, "shop-shopping-cart": 0.5,
    "boats-boat-speed-a": 1.2, "boats-boat-fishing-small": 1.0, "boats-ship-large": 2.6, "boats-ship-small": 1.6,
    "survival-tent": 0.9, "survival-campfire-pit": 0.6, "survival-tool-pickaxe": 0.45, "survival-tool-shovel": 0.45, "survival-box": 0.5, "survival-barrel": 0.45,
    "graveyard-hay-bale": 0.6, "graveyard-bench": 0.7, "graveyard-lantern-candle": 0.3,
}
for src, fit in fitted.items():
    model(src, src, fit=fit)
# Scenery scattered over the ground, sized to fit beside whoever stands there.
for name, fit in [("grass", 0.3), ("grass_large", 0.35), ("grass_leafs", 0.3), ("flower_redA", 0.2), ("flower_yellowB", 0.2), ("flower_purpleC", 0.2),
                  ("mushroom_red", 0.15), ("mushroom_tanGroup", 0.22), ("plant_bushSmall", 0.3), ("plant_flatShort", 0.3), ("rock_smallA", 0.2),
                  ("rock_smallC", 0.18), ("rock_smallFlatA", 0.25), ("stone_smallA", 0.2), ("stump_round", 0.28), ("log", 0.45),
                  ("crops_cornStageC", 0.45), ("crops_wheatStageB", 0.45), ("crops_leafsStageB", 0.4), ("cactus_short", 0.3), ("cactus_tall", 0.3),
                  ("lily_large", 0.35), ("lily_small", 0.25)]:
    model(f"sc-{name}", f"nature-{name}", fit=fit)
model("bridge-wood", "nature-bridge_wood", fit=1.0)
for name, src, fit in [("sc-rubble", "kaykit-rubble_half", 0.4), ("sc-candle", "kaykit-candle_lit", 0.1), ("sc-bone-a", "kaykit-bone_A", 0.22),
                       ("sc-bone-b", "kaykit-bone_B", 0.22), ("sc-skull", "kaykit-skull", 0.15), ("sc-trash-a", "kaykit-trash_A", 0.22),
                       ("sc-trash-b", "kaykit-trash_B", 0.22), ("sc-snow-rocks", "holiday-rocks-small", 0.3), ("sc-snow-pile", "holiday-snow-pile", 0.35),
                       ("tree-snow", "holiday-tree-snow-a", 0.9)]:
    model(name, src, fit=fit)
model("floor-wood", "kaykit-floor_wood_large", 0.25)

# Quaternius's monsters, mechs and wolf, and weapons, guns and treasures lying flat.
for n, fit, rig in [("Alien", 0.5, "q-monster"), ("Alien_Tall", 0.55, "q-monster"), ("Bee", 0.5, "q-flier"), ("Cthulhu", 0.6, "q-flier"),
                    ("Cyclops", 0.55, "q-monster"), ("Demon", 0.55, "q-monster"), ("GreenDemon", 0.45, "q-monster"), ("Mushroom", 0.45, "q-monster"),
                    ("Tree", 0.8, "q-monster"), ("Yeti", 0.65, "q-monster")]:
    model(f"q-cute-{n}", f"q-cute-{n}", fit=fit, rig=rig)
model("q-bat", "q-bat", fit=0.55, rig="q-bat")
model("q-dragon", "q-dragon", fit=1.4, rig="q-dragon")
model("q-slime", "q-slime", fit=0.5, rig="q-slime")
# The wolf is made facing along x; the others face the camera, along z.
model("q-wolf", "q-wolf", fit=0.8, rig="q-wolf", turn=-1.5708)
for n in ["George", "Leela", "Mike", "Stan"]:
    model(f"q-mech-{n}", f"q-mech-{n}", fit=0.8, rig="q-mech")
for n, fit in [("weapons-Dagger", 0.45), ("weapons-Spear", 0.9), ("weapons-Bow_Wooden", 0.65), ("weapons-Sword", 0.65), ("guns-Pistol_1", 0.45),
               ("guns-AssaultRifle_1", 0.75), ("guns-Shotgun_1", 0.75), ("guns-SubmachineGun_1", 0.55), ("guns-SniperRifle_1", 0.85),
               ("rpg-Crystal1", 0.25), ("rpg-Crystal3", 0.2), ("rpg-Armor_Leather", 0.4)]:
    model(f"q-{n}", f"q-{n}", fit=fit)

# The present day's rooms: Kenney's Mini Market, a unit to a square.
for n in ["floor", "floor-wood", "wall", "wall-window", "wall-door-rotate", "column"]:
    model(f"shop-{n}", f"shop-{n}", 1)


# Each look's models, best first: in fantasy games, then in modern ones (the
# fantasy list after its own, when it has none).
FANTASY = {
    "knight": ["knight"], "wizard": ["mage", "keeper"], "ranger": ["rogue-hooded"], "dwarf": ["barbarian", "human"],
    "monk": ["rogue", "male-e"], "priest": ["keeper"], "villager": ["human"], "peasant": ["human"], "woman": ["female-a"], "old-woman": ["female-b"],
    "old-man": ["male-c"], "chef": ["employee"], "guard": ["soldier"],
    "skeleton": ["skeleton-warrior"], "wraith": ["skeleton-mage"], "zombie": ["zombie"], "vampire": ["vampire"], "ghost": ["ghost"],
    "orc": ["orc"], "robot": ["robot"], "alien": ["alien"],
    "chest": [["chest", "chest-gold", "pirate-chest", "md-chest"]], "coin": [["coin-stack-small", "md-coin", "platformer-coinGold"]], "sword": [["sword-shield", "md-sword"]], "shield": [["sword-shield", "md-shield"]],
    "key": [["key", "md-key"]], "bottle": ["bottle-A-brown"], "potion": [["bottle-A-labeled-green", "md-potion"]], "mana-potion": ["bottle-C-green"],
    "axe": ["tool-axe"], "hammer": ["tool-hammer"], "bucket": ["bucket"], "anvil": ["workbench-anvil"], "sign": ["signpost"],
    "grave": [["grave-A", "grave-kenney"]], "gravestone": [["gravestone", "gravestone-kenney"]], "altar": [["shrine-candles", "altar-stone"]],
    "table": [["table-medium-decorated-A", "md-table"]], "bookshelf": [["shelf-A-big", "kk-shelf_large"]], "well": ["kk-hex-well", "town-fountain-round"],
    "apple": ["food-apple"], "bread": ["food-bread"], "burger": [["kk-food_burger", "food-burger", "food-pizza"]], "cake": ["food-cake"], "cheese": [["kk-food_ingredient_cheese", "food-cheese"]],
    "coffee": ["food-cup-coffee"], "fish": ["food-fish"], "meat": [["kk-food_ingredient_steak", "kk-food_dinner", "food-meat-cooked"]], "gem": ["platformer-jewel"],
    "lantern": [["town-lantern", "graveyard-lantern-candle"]], "pickaxe": ["survival-tool-pickaxe"], "shovel": [["pirate-tool-shovel", "survival-tool-shovel"]],
    "present": [["holiday-present-a-cube", "holiday-present-b-round"]],
    "barrel": [["kk-barrel_small", "kk-barrel_large", "kk-keg_decorated", "pirate-barrel"]], "crate": [["kk-crates_stacked", "pirate-crate", "platformer-crate", "survival-box"]], "bed": ["kk-bed_decorated", "home-bedDouble"],
    "chair": [["kk-chair", "kk-stool"], "home-chair"], "bench": ["graveyard-bench", "kk-bench"], "boat": ["boats-boat-fishing-small"], "rowboat": ["pirate-boat-row-small"],
    "ship": ["boats-ship-small", "boats-ship-large"], "pirate-ship": ["pirate-ship-pirate-medium"], "cart": ["town-cart"], "sled": ["holiday-sled"],
    "cannon": ["pirate-cannon"], "catapult": [["castle-siege-catapult", "castle-siege-ballista"]], "campfire": ["survival-campfire-pit"], "tent": [["kk-hex-tent", "survival-tent"]],
    "flag": [["castle-flag", "pirate-flag-pirate"], "platformer-flag"], "fountain": ["town-fountain-round"], "stall": [["kk-hex-market", "town-stall-red", "town-stall-green"]],
    "haystack": ["graveyard-hay-bale"], "house": [["kk-hex-home_A", "kk-hex-home_B"]], "tavern": ["kk-hex-tavern"], "church": ["kk-hex-church"],
    "tower": [["kk-hex-tower_A", "castle-tower-square"]], "castle": [["kk-hex-castle"]], "windmill": ["kk-hex-windmill"], "shop": ["kk-hex-blacksmith"],
    "palm-tree": [["pirate-palm-straight", "pirate-palm-bend"]], "snowman": ["holiday-snowman"], "christmas-tree": ["holiday-tree-decorated"], "stove": ["kk-oven"],
}
MODERN = {
    "civilian": ["male-a"], "detective": ["male-b"], "doctor": ["female-c"], "medic": ["female-d"], "builder": ["worker"], "soldier": ["soldier"],
    "trooper": ["soldier"], "officer": ["male-d"], "official": ["male-e"], "police": ["male-d"], "astronaut": ["astronaut"], "villager": ["male-a"],
    "peasant": ["male-d"], "guard": ["soldier"], "chef": ["employee"], "firefighter": ["worker"], "pilot": ["male-b"],
    "computer": ["station-computer"], "server": ["station-computer-system"], "terminal": ["station-display-wall"], "cryo-pod": ["station-container-tall"],
    "table": [["station-table", "home-tableCoffee", "kk-table_round_A", "kk-furniture-table_low"]], "bookshelf": ["home-bookcaseOpen", "shelf-A-big"], "bed": [["home-bedDouble", "kk-furniture-bed_double_A", "station-bed-single"]],
    "chair": [["home-chair", "kk-furniture-chair_A", "kk-chair_A"]], "sofa": [["home-loungeSofa", "kk-furniture-couch_pillows"]], "lamp": [["kk-furniture-lamp_standing"]], "desk": ["home-desk"], "bathtub": ["home-bathtub"],
    "tv": ["home-televisionModern"], "stove": [["kk-stove_multi", "home-kitchenStove"]], "fridge": [["kk-fridge_A", "home-kitchenFridge"]],
    "shop-shelf": ["shop-shelf-boxes"], "cash-register": ["shop-cash-register"], "shopping-cart": ["shop-shopping-cart"],
    "car": [["car-sedan", "car-suv", "car-van", "kk-car_sedan", "kk-car_hatchback"]], "police-car": [["car-police", "kk-car_police"]], "taxi": [["car-taxi", "kk-car_taxi"]], "ambulance": ["car-ambulance"],
    "firetruck": ["car-firetruck"], "truck": ["car-truck"], "tractor": ["car-tractor"], "boat": ["boats-boat-speed-a"], "ship": [["boats-ship-large", "boats-ship-small"]],
    "rover": ["kk-spacetruck"], "lander": ["kk-lander_A"], "spaceship": ["space-spaceCraft1"], "satellite-dish": ["space-satelliteDish"],
    "solar-panel": [["kk-solarpanel", "industrial-solar-panel-flat"]], "shipping-container": ["industrial-shipping-container-a"], "crate": [["kk-cargo_A", "survival-box", "platformer-crate"]],
    "barrel": ["survival-barrel"], "house": [["suburb-building-type-a", "suburb-building-type-c", "suburb-building-type-e", "suburb-building-type-h"]], "shop": [["commercial-building-a", "commercial-building-c", "kk-building_C", "kk-building_E"]],
    "skyscraper": [["commercial-building-skyscraper-a", "commercial-building-skyscraper-c", "kk-building_G", "kk-building_A"]], "factory": [["industrial-building-a", "industrial-building-c"]], "water-tower": ["industrial-water-tower"],
    "windmill": ["industrial-windmill"], "streetlight": [["kk-streetlight", "roads-light-square"]], "dumpster": [["kk-dumpster", "roads-dumpster"]],
    "bench": ["kk-bench"], "barrier": [["roads-construction-barrier", "roads-construction-cone"]], "fire-hydrant": ["kk-firehydrant"], "lantern": ["holiday-lantern-hanging"], "flag": ["platformer-flag"],
}

# Looks the same in every kit: Quaternius's creatures and things, and the nearest
# model for creatures that have none of their own, since a model suits the map
# better than a picture. Each kit tries its own list first.
EVERY = {
    "bat": ["q-bat"], "dragon": ["q-dragon"], "slime": ["q-slime"], "wolf": ["q-wolf"], "werewolf": ["q-wolf"],
    "giant-bee": ["q-cute-Bee"], "cyclops": ["q-cute-Cyclops"], "demon": ["q-cute-Demon"], "imp": ["q-cute-GreenDemon"],
    "mushroom": ["q-cute-Mushroom"], "treant": ["q-cute-Tree"], "yeti": ["q-cute-Yeti"], "alien-tentacled": ["q-cute-Cthulhu"],
    "alien-brute": ["q-cute-Alien_Tall"], "alien-flyer": ["q-cute-Alien"], "mech": [["q-mech-Leela", "q-mech-Mike", "q-mech-Stan", "q-mech-George"]],
    "goblin": ["orc"], "troll": ["orc"], "ogre": ["orc"], "cultist": ["rogue-hooded"], "space-marine": ["soldier", "astronaut"], "mimic": ["chest", "md-chest"],
    "dagger": ["q-weapons-Dagger"], "spear": ["q-weapons-Spear"], "bow": ["q-weapons-Bow_Wooden"], "katana": ["q-weapons-Sword"],
    "pistol": ["q-guns-Pistol_1"], "blaster": ["q-guns-Pistol_1"], "rifle": ["q-guns-AssaultRifle_1"], "shotgun": ["q-guns-Shotgun_1"],
    "smg": ["q-guns-SubmachineGun_1"], "sniper-rifle": ["q-guns-SniperRifle_1"], "crystal": [["q-rpg-Crystal1", "q-rpg-Crystal3"]],
    "armor-vest": ["q-rpg-Armor_Leather"],
}


def looks_for(style, allowed):
    """Each look's first choice that `allowed` lets through: one model, or, for a
    group, every model in it allowed, to vary among. A kit's own era comes first,
    then the other's: a car in a fantasy game is better drawn as a model than as
    a picture."""
    first, then = (MODERN, FANTASY) if style == "modern" else (FANTASY, MODERN)
    out = {}
    for look in sorted(set(FANTASY) | set(MODERN) | set(EVERY)):
        choices = first.get(look, []) + EVERY.get(look, []) + then.get(look, [])
        for choice in choices:
            group = [m for m in ([choice] if isinstance(choice, str) else choice) if allowed(m)]
            if group:
                out[look] = group[0] if len(group) == 1 else group
                break
    return out


def picks(*names, weights=None):
    return [{"model": n, **({"weight": weights[i]} if weights and weights[i] != 1 else {})} for i, n in enumerate(names)]


def scatter(density, *names, weights=None):
    """Scenery spread over a kind of ground: about `density` pieces a square."""
    return {"scatter": picks(*names, weights=weights), "density": density}


GRASS = scatter(0.9, "sc-grass", "sc-grass_large", "sc-grass_leafs", "sc-flower_redA", "sc-flower_yellowB", "sc-flower_purpleC", "sc-mushroom_red",
                "sc-plant_bushSmall", "sc-rock_smallA", "sc-stump_round", weights=[5, 3, 4, 1, 1, 1, 1, 2, 1, 1])
# The new kinds of ground, the same in every kit: flat colours, with scenery.
LANDS = {
    ",": scatter(0.3, "sc-rock_smallFlatA", "sc-stone_smallA", "sc-rock_smallC", "sc-grass", weights=[2, 2, 1, 1]),
    "s": {"colour": "#d8c08a", **scatter(0.12, "sc-rock_smallA", "sc-rock_smallFlatA", "sc-cactus_short", "sc-cactus_tall")},
    "S": {"colour": "#e8eef4", **scatter(0.25, "sc-snow-pile", "sc-snow-rocks", "tree-snow", weights=[3, 3, 1])},
    "m": {"colour": "#4a3c28", **scatter(0.6, "sc-plant_flatShort", "sc-grass_leafs", "sc-lily_small", weights=[3, 2, 1])},
    "l": {"colour": "#ff5a14", "glow": True, **scatter(0.15, "sc-rock_smallFlatA")},
    "f": {"colour": "#5a3d22", **scatter(1.6, "sc-crops_wheatStageB", "sc-crops_cornStageC", "sc-crops_leafsStageB", weights=[3, 2, 2])},
    "=": {"colour": "#8a8781"},
    "w": {"floor": picks("floor-wood")},
    "r": {"colour": "#7a2632"},
    "~": {"water": "#3a78b8", **scatter(0.12, "sc-lily_large", "sc-lily_small")},
    "W": {"water": "#1c4682"},
    "b": {"water": "#3a78b8", "bridge": "bridge-wood"},
    "h": {"colour": "#5d8a3e", "raise": 0.5, **scatter(0.6, "sc-grass", "sc-grass_leafs", "sc-rock_smallA", "sc-flower_yellowB", weights=[4, 3, 1, 1])},
}

KAYKIT_DUNGEON = {
    "_": {"floor": picks("floor-tile-large", "floor-tile-large-rocks", weights=[4, 1]),
          **scatter(0.12, "sc-rubble", "sc-bone-a", "sc-bone-b", "sc-skull", "sc-candle", weights=[3, 2, 2, 1, 1])},
    "*": {"floor": picks("floor-tile-large")},
    "+": {"floor": picks("floor-tile-large"), "door": "wall-doorway"},
    "#": {"wall": picks("wall", "wall-cracked", weights=[6, 1]), "pillar": "pillar", "height": 1},
}
NATURE_TREES = picks("tree-oak", "tree-default", "tree-detailed", "tree-pineRoundC", "tree-pineTallA")
KITS = {
    "fantasy": ("KayKit and Kenney together: KayKit's dungeon, heroes, skeletons and buildings, Kenney's trees, folk, ships and the rest.",
                "fantasy", lambda m: True,
                {**LANDS, **KAYKIT_DUNGEON, ".": GRASS,
                 "T": {"over": NATURE_TREES + picks("pine", "pine-crooked", "town-tree", "town-tree-crooked", "town-tree-high-round"), **scatter(0.5, "sc-grass_leafs", "sc-mushroom_tanGroup", "sc-log", "sc-plant_bushSmall", weights=[3, 1, 1, 2])}}),
    "modern": ("Sci-fi: Kenney's Space Station Kit and people, with KayKit's Space Base and everything modern besides.",
               "modern", lambda m: True,
               {**LANDS, ".": GRASS, "=": {"colour": "#5a5f66"},
                "_": {"floor": picks("station-floor")}, "*": {"floor": picks("station-floor")},
                "+": {"floor": picks("station-floor"), "door": "station-wall-door"},
                "#": {"wall": picks("station-wall", "station-wall-window", weights=[5, 1]), "pillar": "station-wall-corner", "height": 1},
                "T": {"over": NATURE_TREES}}),
    "present": ("The present day: Kenney's Mini Market rooms, city streets, cars, homes, food and people, with KayKit's city and restaurant pieces.",
                "modern", lambda m: True,
                {**LANDS, ".": GRASS, "=": {"colour": "#43474d", **scatter(0.05, "sc-trash-a", "sc-trash-b")},
                 "w": {"floor": picks("shop-floor-wood")},
                 "_": {"floor": picks("shop-floor", "shop-floor-wood")}, "*": {"floor": picks("shop-floor")},
                 "+": {"floor": picks("shop-floor"), "door": "shop-wall-door-rotate"},
                 "#": {"wall": picks("shop-wall", "shop-wall-window", weights=[4, 1]), "pillar": "shop-column", "height": 1},
                 ",": {"floor": picks("roads-road-square"), **scatter(0.04, "sc-trash-a", "sc-trash-b")},
                 "T": {"over": picks("suburb-tree-large", "suburb-tree-small", "tree-oak", "tree-default")}}),
}

for name, (comment, style, allowed, ground) in KITS.items():
    looks = looks_for(style, allowed)
    used = {m for value in looks.values() for m in ([value] if isinstance(value, str) else value)}
    for parts in ground.values():
        for key, value in parts.items():
            if isinstance(value, list):
                used |= {p["model"] for p in value}
            elif isinstance(value, str) and key in ("door", "pillar", "bridge"):
                used.add(value)
    rigs = {MODELS[m]["rig"] for m in used if "rig" in MODELS[m]}
    kit = {
        "_comment": f"The 3D map's models: {comment} Written by web/scripts/build-model-kits.py; read by web/src/lib/map/models.ts.",
        "rigs": {r: RIGS[r] for r in sorted(rigs)},
        "models": {m: MODELS[m] for m in sorted(used)},
        "ground": ground,
        "looks": looks,
    }
    json.dump(kit, open(os.path.join(OUT, f"{name}.json"), "w"), indent=1)
    print(f"{name}: {len(kit['models'])} models, {len(looks)} looks")
