# Builds the station tileset: a top-down tileset for sci-fi and present-day games,
# which also builds the 3D map. Two sheets (ground textures and sprites) and a
# manifest. Needs ImageMagick (`magick`).
#
#   python3 web/scripts/build-station.py <repo> <downloads>
#
# <downloads> holds three CC0 packs from OpenGameArt:
#   sbs/        "Top Down Dungeon Pack" by Screaming Brain Studios, unzipped
#   ansimuz/    "Sideview Sci-Fi - Patreon Collection" by ansimuz, unzipped
#   background6.png   "NPC Characters (20)" by Chasersgaming
#
# Looks it has no art of its own for (dragons, goblins, swords...) are copied from
# the stone-soup-iso sprites, and water, stairs and trees from its sheets, so the
# repo's copy of that tileset must be built first.
import json, os, subprocess, sys, tempfile, shutil

REPO, DL = sys.argv[1], sys.argv[2]
OUT = f"{REPO}/web/public/tilesets/station"
SOUP = f"{REPO}/web/public/tilesets/stone-soup-iso"
SBS = f"{DL}/sbs/Tiles"
ANS = f"{DL}/ansimuz/Sideview Sci-Fi - Patreon Collection"
NPCS = f"{DL}/background6.png"
WORK = tempfile.mkdtemp()
SPACING = 2
SIZE = 32


def magick(*args):
    subprocess.run(["magick", *args], check=True)


made = 0


def tmp():
    """A new file name in the work folder, never one already given out."""
    global made
    made += 1
    return f"{WORK}/{made:04d}.png"


def piece(sheet, index):
    """One 64x64 piece of a Screaming Brain sheet (8 by 6), halved to 32x32."""
    path = tmp()
    x, y = (index % 8) * 64, (index // 8) * 64
    magick(sheet, "-crop", f"64x64+{x}+{y}", "+repage", "-filter", "Box", "-resize", f"{SIZE}x{SIZE}", path)
    return path


def soup(sheet, index, size=SIZE, columns=None):
    """A cell of one of the stone-soup-iso sheets, as it is."""
    manifest = json.load(open(f"{SOUP}/manifest.json"))
    info = manifest["sheets"][sheet]
    w, h = info.get("tile_width", size), info.get("tile_height", size)
    x, y = (index % info["columns"]) * (w + SPACING), (index // info["columns"]) * (h + SPACING)
    path = tmp()
    magick(f"{SOUP}/{info['src']}", "-crop", f"{w}x{h}+{x}+{y}", "+repage", path)
    return path


def fit(src, tall=False, crop=None, scale=None):
    """A sprite trimmed, scaled down to fit a cell (two cells high if `tall`), and
    set on the cell's bottom middle. Scaling keeps edges hard. Returns the bottom
    cell and, for a tall one, the top."""
    path = tmp()
    args = [src] + (["-crop", crop, "+repage"] if crop else []) + ["-trim", "+repage"]
    height = SIZE * 2 if tall else SIZE
    if scale:
        args += ["-filter", "Triangle", "-resize", f"{scale}%"]
    args += ["-filter", "Triangle", "-resize", f"{SIZE}x{height}>", "-channel", "A", "-threshold", "50%", "+channel"]
    args += ["-background", "none", "-gravity", "south", "-extent", f"{SIZE}x{height}", path]
    magick(*args)
    if not tall:
        return path, None
    top, bottom = tmp(), tmp()
    magick(path, "-crop", f"{SIZE}x{SIZE}+0+0", "+repage", top)
    magick(path, "-crop", f"{SIZE}x{SIZE}+0+{SIZE}", "+repage", bottom)
    return bottom, top


def person(column, row):
    """One of Chasersgaming's people (96x96 cells, five to a row), at 40%."""
    return fit(NPCS, tall=True, crop=f"96x96+{column * 96}+{row * 96}", scale=40)


def sheet(name, tiles, columns):
    rows = (len(tiles) + columns - 1) // columns
    width, height = columns * (SIZE + SPACING) - SPACING, rows * (SIZE + SPACING) - SPACING
    args = ["-size", f"{width}x{height}", "xc:none"]
    for i, tile in enumerate(tiles):
        args += [tile, "-geometry", f"+{(i % columns) * (SIZE + SPACING)}+{(i // columns) * (SIZE + SPACING)}", "-composite"]
    magick(*args, f"PNG32:{OUT}/{name}.png")
    return {"src": f"{name}.png", "columns": columns, "rows": rows, "spacing": SPACING}


os.makedirs(OUT, exist_ok=True)
soup_manifest = json.load(open(f"{SOUP}/manifest.json"))
soup_solid = soup_manifest["solid"]

# Ground: steel panels, deck plate, stone, grass and sand from Screaming Brain;
# water, stairs and grass's partner from stone-soup-iso's flat textures.
ground = {
    "wall": [piece(f"{SBS}/Walls/Wall - Metal 1 64x64.png", i) for i in (14, 6, 9, 22)],
    "deck": [piece(f"{SBS}/Floors/Floor-Metal_02-64x64.png", i) for i in (16, 17, 24, 25)],
    "rock": [piece(f"{SBS}/Walls/Wall-Stone_02-64x64.png", i) for i in (14, 6, 9)],
    "grass": [piece(f"{SBS}/Floors/Floor-Grass_01-64x64.png", i) for i in (16, 17, 24)],
    "sand": [piece(f"{SBS}/Floors/Floor-Dirt_01-64x64.png", i) for i in (16, 17, 24)],
    "water": [soup("solid", ref["index"]) for ref in soup_solid["~"]["top"]],
    "hatch": [soup("solid", ref["index"]) for ref in soup_solid["c"]["top"]],
}
# The door: ansimuz's elevator, squeezed onto a square face.
door = tmp()
magick(f"{ANS}/Environments/cyberpunk-detective-prop-files/PNG/elevator.png", "-trim", "+repage", "-filter", "Triangle", "-resize", f"{SIZE}x{SIZE}!", door)
ground["door"] = [door]
ground_list, ground_at = [], {}
for name, tiles in ground.items():
    ground_at[name] = [{"sheet": "ground", "index": i} for i in range(len(ground_list), len(ground_list) + len(tiles))]
    ground_list += tiles

# Sprites: (bottom, top) pairs; a top of None is one cell high.
sprites = {
    # Sci-fi, from ansimuz.
    "alien": fit(f"{ANS}/Sprites/alien-walking-enemy/PNG/alien-enemy-idle.png", crop="48x48+0+0"),
    "alien-flyer": fit(f"{ANS}/Sprites/alien-flying-enemy/sprites/alien-enemy-flying1.png"),
    "robot": fit(f"{ANS}/Sprites/bipedal-Unit/PNG/sprites/bipedal-unit1.png"),
    "mech": fit(f"{ANS}/Sprites/mech-unit/sprites/mech-unit-export1.png", tall=True),
    "space-marine": fit(f"{ANS}/Sprites/space-marine/PNG/space-marine-idle.png", crop="48x48+0+0"),
    "detective": fit(f"{ANS}/Sprites/cyberpunk-detective/PNG/sprites/walk/Layer-1.png"),
    # People, from Chasersgaming's sheet (column, row).
    "astronaut": person(1, 0),
    "chef": person(2, 0),
    "builder": person(3, 0),
    "doctor": person(0, 1),
    "firefighter": person(1, 1),
    "official": person(2, 1),
    "medic": person(3, 1),
    "pilot": person(4, 1),
    "police": person(0, 2),
    "civilian": person(1, 2),
    "old-man": person(2, 2),
    "guard": person(4, 2),
    "priest": person(0, 3),
    "officer": person(1, 3),
    "soldier": person(2, 3),
    # Places, from ansimuz's cyberpunk props.
    "cryo-pod": fit(f"{ANS}/Environments/cyberpunk-detective-prop-files/PNG/cryo-pod.png", tall=True),
    "computer": fit(f"{ANS}/Environments/cyberpunk-detective-prop-files/PNG/big-computer.png", tall=True),
    "terminal": fit(f"{ANS}/Environments/cyberpunk-detective-prop-files/PNG/small-terminal.png"),
    "server": fit(f"{ANS}/Environments/cyberpunk-detective-prop-files/PNG/server-gabinetes.png"),
}
# Everything else is drawn as in stone-soup-iso, from its sprites.
names = json.load(open(f"{REPO}/assets/looks.json"))["looks"]
for name in names:
    if name not in sprites:
        sprites[name] = (soup("sprites", soup_manifest["looks"][name]["index"]), None)
# Trees, from stone-soup-iso too.
trees = [soup("sprites", ref["index"]) for ref in soup_manifest["ground"]["T"]["over"]]
missing = [name for name in names if name not in sprites]
if missing:
    sys.exit(f"missing: {missing}")

sprite_list, look_refs = [], {}
for name in names:
    bottom, top = sprites[name]
    ref = {"sheet": "sprites", "index": len(sprite_list)}
    sprite_list.append(bottom)
    if top:
        ref["top"] = len(sprite_list)
        sprite_list.append(top)
    look_refs[name] = ref
tree_refs = []
for path in trees:
    tree_refs.append({"sheet": "sprites", "index": len(sprite_list)})
    sprite_list.append(path)

g = ground_at
manifest = {
    "id": "station",
    "name": "Station (sci-fi and modern)",
    "tile_size": SIZE,
    "credit": "Screaming Brain Studios (Top Down Dungeon Pack), ansimuz (Sideview Sci-Fi), Chasersgaming (NPC Characters), and the Dungeon Crawl Stone Soup artists; all CC0",
    "background": "#0b0d10",
    "sheets": {
        "ground": sheet("ground", ground_list, 8),
        "sprites": sheet("sprites", sprite_list, 16),
    },
    "palette": {"water": "#24508f", "ripple": "#5f8fd0", "rock": "#5a5d63", "snow": "#eceef0", "rock_shade": "#7d8188", "dark": "#0b0d10", "glow": "#9fe8ff", "grass": "#3f6b2d"},
    "ground": {
        ".": {"tiles": g["grass"]},
        ",": {"tiles": g["sand"]},
        "_": {"tiles": g["deck"]},
        "#": {"tiles": g["wall"]},
        "^": {"tiles": g["rock"]},
        "T": {"base": ".", "over": [{**ref, "weight": w} for ref, w in zip(tree_refs, [4, 3, 1, 2])]},
        "~": {"tiles": g["water"], "effect": "water"},
        "+": {"base": "_", "tiles": g["door"]},
        "c": {"tiles": g["hatch"]},
        "*": {"base": "_", "effect": "glow"},
        " ": {"effect": "dark"},
    },
    "looks": look_refs,
    # The 3D map, as in stone-soup-iso.
    "solid": {
        ".": {"top": g["grass"]},
        ",": {"top": g["sand"]},
        "_": {"top": g["deck"]},
        "#": {"top": g["wall"], "side": g["wall"], "height": 1.1},
        "^": {"top": g["rock"], "side": g["rock"], "height": 0.7},
        "T": {"top": g["grass"]},
        "~": {"top": g["water"]},
        "+": {"top": g["deck"], "door": g["door"]},
        "c": {"top": g["hatch"]},
        "*": {"top": g["deck"]},
        " ": {},
    },
}
json.dump(manifest, open(f"{OUT}/manifest.json", "w"), indent=1)
print("ground:", len(ground_list), "sprites:", len(sprite_list))
shutil.rmtree(WORK)
