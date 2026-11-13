# Gives a hand-made tileset manifest a picture for every look it lacks, borrowed
# from the nearest look it has: a robot drawn as a golem, a soldier as a knight.
# Run it after adding looks to assets/looks.json, then check the result by eye.
#
#   python3 web/scripts/add-look-fallbacks.py web/public/tilesets/kenney-tiny/manifest.json ...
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
    # Keep the looks in the shared list's order.
    manifest["looks"] = {name: looks[name] for name in names if name in looks} | {k: v for k, v in looks.items() if k not in names}
    ending = "\n" if open(path).read().endswith("\n") else ""
    open(path, "w").write(json.dumps(manifest, indent=1) + ending)
    print(path, "added", len(added))
