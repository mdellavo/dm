# Gives a hand-made tileset manifest a picture for every look it lacks, borrowed
# from the nearest look it has: a robot drawn as a golem, a soldier as a knight.
# Run it after adding looks to assets/looks.json, then check the result by eye.
#
#   python3 web/scripts/add-look-fallbacks.py web/public/tilesets/stone-soup-iso/manifest.json ...
import json, sys

FALLBACKS = {
    "alien": ["spider", "scorpion", "slime"],
    "alien-flyer": ["giant-bee", "bat"],
    "mech": ["golem", "ogre"],
    "robot": ["golem", "ogre"],
    "astronaut": ["knight"],
    "builder": ["peasant", "villager"],
    "chef": ["villager"],
    "civilian": ["villager"],
    "detective": ["ranger", "villager"],
    "doctor": ["monk", "villager"],
    "firefighter": ["villager"],
    "guard": ["knight"],
    "medic": ["monk", "villager"],
    "officer": ["knight"],
    "official": ["villager"],
    "old-man": ["villager"],
    "pilot": ["ranger", "villager"],
    "police": ["knight"],
    "priest": ["monk", "wizard"],
    "soldier": ["knight"],
    "space-marine": ["knight"],
    "alien-brute": ["troll", "ogre"],
    "alien-tentacled": ["floating-eye", "slime"],
    "trooper": ["knight"],
    "pistol": ["wand", "dagger"],
    "blaster": ["wand", "dagger"],
    "rifle": ["bow", "spear"],
    "smg": ["bow", "spear"],
    "sniper-rifle": ["bow", "spear"],
    "shotgun": ["bow", "spear"],
    "rocket-launcher": ["bow", "spear"],
    "grenade": ["bomb"],
    "ammo": ["coin"],
    "armor-vest": ["shield"],
    "helmet": ["shield"],
    "briefcase": ["chest"],
    "stimpack": ["potion"],
    "crowbar": ["hammer"],
    "wrench": ["hammer"],
    "katana": ["sword"],
    "baton": ["hammer"],
    "computer": ["bookshelf", "table"],
    "cryo-pod": ["grave", "altar"],
    "server": ["bookshelf", "table"],
    "terminal": ["table", "sign"],
    # Things the 3D models draw, which these pictures stand in for until there's art.
    "apple": ["bucket", "chest"],
    "bread": ["bucket", "chest"],
    "burger": ["bucket", "chest"],
    "cake": ["bucket", "chest"],
    "cheese": ["bucket", "chest"],
    "fish": ["bucket", "chest"],
    "meat": ["bucket", "chest"],
    "coffee": ["bottle"],
    "lantern": ["bottle"],
    "gem": ["crystal", "coin"],
    "present": ["chest"],
    "pickaxe": ["hammer", "axe"],
    "shovel": ["hammer", "axe"],
    "ambulance": ["cryo-pod", "grave"],
    "car": ["cryo-pod", "grave"],
    "firetruck": ["cryo-pod", "grave"],
    "police-car": ["cryo-pod", "grave"],
    "rover": ["cryo-pod", "grave"],
    "taxi": ["cryo-pod", "grave"],
    "tractor": ["cryo-pod", "grave"],
    "truck": ["cryo-pod", "grave"],
    "boat": ["cryo-pod", "grave"],
    "rowboat": ["cryo-pod", "grave"],
    "ship": ["cryo-pod", "grave"],
    "pirate-ship": ["cryo-pod", "grave"],
    "spaceship": ["cryo-pod", "grave"],
    "lander": ["cryo-pod", "grave"],
    "cart": ["table"],
    "sled": ["table"],
    "chair": ["table"],
    "sofa": ["table"],
    "desk": ["table"],
    "bench": ["table"],
    "stall": ["table"],
    "catapult": ["anvil"],
    "cannon": ["anvil"],
    "stove": ["anvil"],
    "house": ["bookshelf"],
    "shop": ["bookshelf"],
    "tavern": ["bookshelf"],
    "church": ["bookshelf"],
    "tower": ["bookshelf"],
    "skyscraper": ["bookshelf"],
    "factory": ["bookshelf"],
    "windmill": ["bookshelf"],
    "shop-shelf": ["bookshelf"],
    "water-tower": ["well"],
    "fountain": ["well"],
    "bed": ["grave"],
    "bathtub": ["grave"],
    "fridge": ["server", "bookshelf"],
    "tv": ["computer", "terminal"],
    "cash-register": ["computer", "terminal"],
    "shopping-cart": ["bucket"],
    "dumpster": ["chest"],
    "barrel": ["bucket"],
    "crate": ["chest"],
    "haystack": ["chest"],
    "shipping-container": ["chest"],
    "campfire": ["altar"],
    "tent": ["sign"],
    "flag": ["sign"],
    "streetlight": ["sign"],
    "barrier": ["sign"],
    "christmas-tree": ["treant"],
    "palm-tree": ["treant"],
    "snowman": ["yeti"],
    "satellite-dish": ["terminal"],
    "castle": ["bookshelf"],
    "lamp": ["sign"],
    "fire-hydrant": ["bucket"],
    "solar-panel": ["terminal"],
}

# Kinds of ground a tileset has no art for borrow the nearest it has: the same tiles,
# and the same 3D textures. The 3D models draw them properly.
GROUND_FALLBACKS = {
    "s": ",", "S": "_", "m": ",", "l": "*", "f": ",", "=": "_", "w": "_", "r": "_", "b": "_", "W": "~", "h": ".",
}

names = json.load(open("assets/looks.json"))["looks"]
for path in sys.argv[1:]:
    manifest = json.load(open(path))
    looks = manifest["looks"]
    added = []
    for name in names:
        if name in looks:
            continue
        borrowed = next((looks[other] for other in FALLBACKS.get(name, []) if other in looks), None)
        if borrowed is None:
            sys.exit(f"{path}: nothing to draw {name} with")
        looks[name] = dict(borrowed)
        added.append(name)
    for char, nearest in GROUND_FALLBACKS.items():
        for section in ("ground", "solid"):
            table = manifest.get(section)
            if table is not None and char not in table and nearest in table:
                table[char] = json.loads(json.dumps(table[nearest]))
                added.append(f"ground {char}")
    # Keep the looks in the shared list's order.
    manifest["looks"] = {name: looks[name] for name in names if name in looks} | {k: v for k, v in looks.items() if k not in names}
    ending = "\n" if open(path).read().endswith("\n") else ""
    open(path, "w").write(json.dumps(manifest, indent=1) + ending)
    print(path, "added", len(added))
