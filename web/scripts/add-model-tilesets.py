"""Makes the tilesets whose 3D map is built from models (web/public/tilesets/models):
each is another tileset's manifest with a model kit added, drawing its 2D map and
anything the kit leaves out from that tileset's own sheets. So the picker offers
both, and each player chooses.

Run from the repository with no arguments; the build scripts of the tilesets these
borrow from run it themselves.
"""

import json
import os

TILESETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "public", "tilesets")

# id: (borrowed tileset, kit, name)
MODEL_TILESETS = {
    "kaykit-kenney": ("stone-soup-iso", "fantasy", "KayKit & Kenney (fantasy, 3D models)"),
    "kenney-scifi": ("station", "modern", "Kenney (sci-fi, 3D models)"),
    "present-day": ("station", "present", "KayKit & Kenney (present day, 3D models)"),
}

README = """# {name}

The 3D map built from models: {kit}. The 2D map, and anything without a model, is
drawn with the [{base}](../{base}/README.md) tileset's art, which this one borrows.

Made by `web/scripts/add-model-tilesets.py`. The models and their credits are in
[`../models`](../models/README.md); all are CC0.
"""

KITS = {
    "fantasy": "KayKit's dungeon, heroes, skeletons and buildings, with Kenney's trees, folk, ships, camps and the rest",
    "modern": "Kenney's space station, people, aliens and robots, KayKit's Space Base, and modern things besides",
    "present": "Kenney's Mini Market rooms, city streets, cars, homes, furniture, food and people, with KayKit's city and restaurant pieces",
}

MAKERS = {"fantasy": "KayKit (Kay Lousberg) and Kenney", "modern": "Kenney and KayKit (Kay Lousberg)", "present": "Kenney and KayKit (Kay Lousberg)"}

for tileset, (base, kit, name) in MODEL_TILESETS.items():
    manifest = json.load(open(os.path.join(TILESETS, base, "manifest.json")))
    manifest["id"] = tileset
    manifest["name"] = name
    manifest["credit"] = f"{MAKERS[kit]} 3D models, with {manifest['credit']}"
    for sheet in manifest["sheets"].values():
        sheet["src"] = f"../{base}/{sheet['src']}"
    manifest["models"] = f"../models/{kit}.json"
    folder = os.path.join(TILESETS, tileset)
    os.makedirs(folder, exist_ok=True)
    json.dump(manifest, open(os.path.join(folder, "manifest.json"), "w"), indent=1)
    open(os.path.join(folder, "README.md"), "w").write(README.format(name=name, kit=KITS[kit], base=base))
    print(f"{tileset}: {name}")
