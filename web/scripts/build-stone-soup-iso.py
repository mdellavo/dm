# Builds the stone-soup-iso tileset: four sheets (floors, blocks, sprites, and the
# flat textures the 3D map builds its ground and walls from) and a manifest, from Isometric Stone Soup, Dungeon Crawl Stone Soup and a few Kenney
# props already in the repo. Needs ImageMagick (`magick`).
#
#   python3 web/scripts/build-stone-soup-iso.py <repo> <downloads>
#
# <downloads> holds the two packs unzipped from OpenGameArt:
#   stone-soup-iso/   sbs_-_isometric_stone_soup.zip
#   dcss-full/        "Dungeon Crawl Stone Soup Full_0.zip"
import json, os, subprocess, sys, tempfile, shutil

REPO, DL = sys.argv[1], sys.argv[2]
OUT = f"{REPO}/web/public/tilesets/stone-soup-iso"
SS = f"{DL}/stone-soup-iso/Tile-Sets"
DC = f"{DL}/dcss-full/Dungeon Crawl Stone Soup Full"
ROGUE = f"{REPO}/web/public/tilesets/kenney-roguelike"
WORK = tempfile.mkdtemp()
SPACING = 2


def magick(*args):
    subprocess.run(["magick", *args], check=True)


def cells(src, w, h, count, row=None):
    """Cuts the non-empty cells of an Isometric Stone Soup strip, magenta made clear."""
    width = int(subprocess.check_output(["magick", src, "-format", "%w", "info:"]))
    height = int(subprocess.check_output(["magick", src, "-format", "%h", "info:"]))
    found = []
    rows = [row] if row is not None else range(height // h)
    for r in rows:
        for c in range(width // w):
            path = f"{WORK}/{len(os.listdir(WORK)):04d}.png"
            magick(src, "-crop", f"{w}x{h}+{c * w}+{r * h}", "+repage", "-fuzz", "2%", "-transparent", "#ff00ff", path)
            cover = float(subprocess.check_output(["magick", path, "-alpha", "extract", "-format", "%[fx:mean]", "info:"]))
            if cover > 0.4:
                found.append(path)
            if len(found) == count:
                return found
    return found


def blocks(src, half):
    """The four full (or half height) blocks along the top row of a wall sheet."""
    out = []
    for i in range(4):
        path = f"{WORK}/{len(os.listdir(WORK)):04d}.png"
        magick(src, "-crop", f"64x64+{i * 128 + (64 if half else 0)}+0", "+repage", "-fuzz", "2%", "-transparent", "#ff00ff", path)
        out.append(path)
    return out


def dc(*parts):
    return f"{DC}/{'/'.join(parts)}"


def doll(*layers):
    """A character from Dungeon Crawl's layered player parts, bottom to top."""
    path = f"{WORK}/{len(os.listdir(WORK)):04d}.png"
    magick(*[dc("player", layer) for layer in layers], "-background", "none", "-flatten", path)
    return path


def recolour(src, hue):
    path = f"{WORK}/{len(os.listdir(WORK)):04d}.png"
    magick(src, "-modulate", f"100,110,{hue}", path)
    return path


def kenney(index):
    """A 16px Kenney roguelike prop, doubled to sit among the 32px sprites."""
    path = f"{WORK}/{len(os.listdir(WORK)):04d}.png"
    step = 17
    x, y = (index % 57) * step, (index // 57) * step
    magick(f"{ROGUE}/roguelike.png", "-crop", f"16x16+{x}+{y}", "+repage", "-filter", "point", "-resize", "200%", path)
    return path


def tiny(sheet_file, index):
    """A 16px Kenney Tiny prop (12 to a row, no gaps), doubled."""
    path = f"{WORK}/{len(os.listdir(WORK)):04d}.png"
    x, y = (index % 12) * 16, (index // 12) * 16
    magick(f"{REPO}/web/public/tilesets/kenney-tiny/{sheet_file}", "-crop", f"16x16+{x}+{y}", "+repage", "-filter", "point", "-resize", "200%", path)
    return path


def cell(src, w, h, column, row):
    path = f"{WORK}/{len(os.listdir(WORK)):04d}.png"
    magick(src, "-crop", f"{w}x{h}+{column * w}+{row * h}", "+repage", "-fuzz", "2%", "-transparent", "#ff00ff", path)
    return path


def sheet(name, tiles, w, h, columns):
    rows = (len(tiles) + columns - 1) // columns
    width, height = columns * (w + SPACING) - SPACING, rows * (h + SPACING) - SPACING
    args = ["-size", f"{width}x{height}", "xc:none"]
    for i, tile in enumerate(tiles):
        args += [tile, "-geometry", f"+{(i % columns) * (w + SPACING)}+{(i // columns) * (h + SPACING)}", "-composite"]
    magick(*args, f"PNG32:{OUT}/{name}.png")
    return {"src": f"{name}.png", "columns": columns, "rows": rows, "spacing": SPACING, "tile_width": w, "tile_height": h}


os.makedirs(OUT, exist_ok=True)

# Ground: 64x32 diamonds.
floors = {
    "grass": cells(f"{SS}/Floors/ISS_Floor_Grass-64x32.png", 64, 32, 4),
    "dirt": cells(f"{SS}/Floors/ISS_Floor_Dirt-64x32.png", 64, 32, 3),
    "stone": cells(f"{SS}/Floors/ISS_Floor_Limestone-64x32.png", 64, 32, 4),
    "water": cells(f"{SS}/Floors/ISS_Water_Shoals_Deep-64x32.png", 64, 32, 4),
    "cave": [cell(f"{SS}/Floors/ISS_Floor_Stairs-64x32.png", 64, 32, 0, 1), cell(f"{SS}/Floors/ISS_Floor_Stairs-64x32.png", 64, 32, 0, 2)],
}
floor_list, floor_at = [], {}
for name, tiles in floors.items():
    floor_at[name] = list(range(len(floor_list), len(floor_list) + len(tiles)))
    floor_list += tiles

# Blocks: 64x64, a full height and a half height of each.
block_list = blocks(f"{SS}/Walls/Block/ISS_Block_Brick_Gray-64x64.png", False) + blocks(f"{SS}/Walls/Block/ISS_Block_Brick_Gray-64x64.png", True) \
    + blocks(f"{SS}/Walls/Block/ISS_Block_Lab_Rock-64x64.png", False) + blocks(f"{SS}/Walls/Block/ISS_Block_Lab_Rock-64x64.png", True)

# Sprites: 32x32, standing on the diamonds.
looks = {
    # Monsters
    "bat": dc("monster/animals/giant_bat.png"),
    "bear": dc("monster/animals/grizzly_bear.png"),
    "beetle": dc("monster/animals/giant_beetle.png"),
    "boar": dc("monster/animals/hog_new.png"),
    "bog-monster": dc("monster/undead/bog_body.png"),
    "cultist": doll("base/human_male.png", "legs/pants_black.png", "body/robe_black_hood.png", "hand_right/" + "staff_mummy.png") if os.path.exists(dc("player/hand_right/staff_mummy.png")) else doll("base/human_male.png", "legs/pants_black.png", "body/robe_black_hood.png"),
    "cyclops": dc("monster/cyclops_new.png"),
    "demon": dc("monster/demons/blue_devil_new.png"),
    "dragon": dc("monster/dragons/dragon.png"),
    "floating-eye": dc("monster/eyes/floating_eye.png") if os.path.exists(dc("monster/eyes/floating_eye.png")) else dc("monster/eyes/great_orb_of_eyes.png"),
    "ghost": dc("monster/undead/phantom_new.png"),
    "giant-bee": dc("monster/animals/killer_bee.png"),
    "goblin": dc("monster/goblin_new.png"),
    "golem": dc("monster/nonliving/stone_golem.png"),
    "imp": dc("monster/demons/imp.png"),
    "minotaur": dc("monster/minotaur.png"),
    "mushroom": dc("monster/fungi_plants/wandering_mushroom_new.png"),
    "ogre": dc("monster/ogre_new.png"),
    "orc": dc("monster/orc_new.png"),
    "rat": dc("monster/animals/rat.png"),
    "scorpion": dc("monster/animals/scorpion_new.png"),
    "skeleton": dc("monster/undead/skeletons/skeleton_humanoid_large_new.png"),
    "slime": dc("monster/amorphous/ooze_new.png"),
    "snake": dc("monster/animals/snake.png"),
    "spider": dc("monster/animals/spider.png"),
    "treant": dc("monster/fungi_plants/treant.png"),
    "troll": dc("monster/troll.png"),
    "vampire": dc("monster/undead/vampire_new.png"),
    "werewolf": dc("monster/animals/warg.png"),
    "wolf": dc("monster/animals/wolf.png"),
    "wraith": dc("monster/undead/wraith.png"),
    "yeti": dc("monster/animals/polar_bear.png"),
    "zombie": dc("monster/undead/ghoul.png"),
    # People: the six that players get, then townsfolk.
    "knight": doll("base/human_male.png", "legs/leg_armor_1.png", "boots/middle_gray.png", "body/bplate_metal_1.png", "hand_left/shield_knight_blue.png", "hand_right/long_sword.png" if os.path.exists(dc("player/hand_right/long_sword.png")) else "hand_right/broadsword.png", "head/helm_plume.png"),
    "wizard": doll("base/human_male.png", "body/robe_blue.png", "beard/long_white.png", "head/wizard_blue.png", "hand_right/" + ("staff_wizard.png" if os.path.exists(dc("player/hand_right/staff_wizard.png")) else "great_staff.png")),
    "ranger": doll("base/elf_male.png", "legs/trouser_green.png", "boots/middle_brown.png", "body/leather_green.png", "cloak/green.png", "hair/elf_yellow.png", "hand_right/bow.png"),
    "dwarf": doll("base/dwarf_male.png", "legs/pants_brown.png", "boots/short_brown.png", "body/chainmail.png", "beard/long_red.png", "head/helm_gimli.png", "hand_right/axe.png"),
    "monk": doll("base/human_male.png", "body/monk_blue.png", "hair/short_black.png"),
    "villager": doll("base/human_male.png", "legs/pants_brown.png", "boots/short_brown.png", "body/shirt_white_1.png", "hair/brown_1.png"),
    "old-woman": doll("base/human_female.png", "body/robe_gray_2.png", "hair/fem_white.png"),
    "peasant": doll("base/human_male.png", "legs/pants_short_brown.png", "body/green_susp.png", "head/straw.png"),
    "woman": doll("base/human_female.png", "body/dress_green.png", "hair/fem_red.png"),
    # Items
    "axe": dc("item/weapon/hand_axe_1_old.png"),
    "bomb": None,
    "bottle": dc("item/misc/misc_bottle.png"),
    "bow": dc("item/weapon/ranged/longbow_1.png"),
    "bucket": None,
    "chest": dc("dungeon/chest.png"),
    "coin": dc("item/gold/gold_pile.png"),
    "dagger": dc("item/weapon/dagger_new.png"),
    "hammer": dc("item/weapon/hammer_1_new.png"),
    "key": dc("item/misc/key.png"),
    "mana-potion": dc("item/potion/potion_sky_blue.png"),
    "mimic": dc("dungeon/chest_2_open.png"),
    "potion": dc("item/potion/potion_puce.png"),
    "shield": dc("item/armor/shields/shield_3_round.png"),
    "spear": dc("item/weapon/spear_2_new.png"),
    "sword": dc("item/weapon/long_sword_1_old.png"),
    "wand": dc("item/wand/wand_silver.png"),
    # Places
    "altar": dc("dungeon/altars/altar_base.png"),
    "anvil": None,
    "bookshelf": dc("dungeon/shops/shop_books.png"),
    "crystal": dc("item/misc/misc_crystal_new.png"),
    "grave": None,
    "gravestone": None,
    "sign": None,
    "table": None,
    "well": dc("dungeon/blue_fountain.png"),
}
# Props Dungeon Crawl doesn't draw, from Kenney's roguelike sheet (CC0), doubled.
rogue = json.load(open(f"{ROGUE}/manifest.json"))["looks"]
for name in ["anvil", "sign", "table", "gravestone", "bookshelf"]:
    looks[name] = kenney(rogue[name]["index"])
looks["grave"] = dc("dungeon/vaults/sarcophagus_sealed.png")
looks["bomb"] = tiny("tiny-town.png", 105)
looks["bucket"] = tiny("tiny-town.png", 130)

extras = {
    "tree0": recolour(dc("dungeon/trees/tree_1_yellow.png"), 145),
    "tree1": recolour(dc("dungeon/trees/tree_2_yellow.png"), 145),
    "tree2": dc("dungeon/trees/mangrove_1.png"),
    "tree3": recolour(dc("dungeon/trees/tree_1_yellow.png"), 130),
    "door": dc("dungeon/doors/closed_door.png"),
}
missing = [name for name, path in {**looks, **extras}.items() if not path or not os.path.exists(path)]
if missing:
    sys.exit(f"missing: {missing}")
# Flat 32x32 textures for the 3D map: the tops of floors, and the sides of walls and
# rock, from Dungeon Crawl. The floors match the isometric ones: limestone, and
# pebbles brightened to read as a path.
def brighter(src, amount):
    path = f"{WORK}/{len(os.listdir(WORK)):04d}.png"
    magick(src, "-modulate", f"{amount},100,100", path)
    return path


solids = {
    "grass": [dc(f"dungeon/floor/grass/grass_{i}_new.png") for i in range(3)],
    "dirt": [brighter(dc(f"dungeon/floor/pebble_brown_{i}_new.png"), 170) for i in range(3)],
    "stone": [dc(f"dungeon/floor/limestone_{i}.png") for i in range(4)],
    "water": [dc("dungeon/water/deep_water.png"), dc("dungeon/water/deep_water_2.png")],
    "cave": [dc("dungeon/gateways/stone_stairs_down.png")],
    "brick": [dc(f"dungeon/wall/brick_gray_{i}.png") for i in range(4)],
    "rock": [dc(f"dungeon/wall/lab-rock_{i}.png") for i in range(4)],
    "door": [dc("dungeon/doors/closed_door.png")],
}
solid_list, solid_at = [], {}
for name, tiles in solids.items():
    solid_at[name] = [{"sheet": "solid", "index": i} for i in range(len(solid_list), len(solid_list) + len(tiles))]
    solid_list += tiles

sprite_names = list(looks) + list(extras)
sprite_list = [{**looks, **extras}[name] for name in sprite_names]
sprite_at = {name: i for i, name in enumerate(sprite_names)}

manifest = {
    "id": "stone-soup-iso",
    "name": "Stone Soup (isometric)",
    "projection": "iso",
    "tile_size": 64,
    "credit": "Screaming Brain Studios (Isometric Stone Soup), the Dungeon Crawl Stone Soup artists, and Kenney; all CC0",
    "background": "#0c0d10",
    "sheets": {
        "floors": sheet("floors", floor_list, 64, 32, 8),
        "blocks": sheet("blocks", block_list, 64, 64, 8),
        "sprites": sheet("sprites", sprite_list, 32, 32, 16),
        "solid": sheet("solid", solid_list, 32, 32, 8),
    },
    "palette": {"water": "#24508f", "ripple": "#5f8fd0", "rock": "#6d655c", "snow": "#eceef0", "rock_shade": "#8d857a", "dark": "#0c0d10", "glow": "#fae88c", "grass": "#3f6b2d"},
    "ground": {
        ".": {"tiles": [{"sheet": "floors", "index": i} for i in floor_at["grass"]]},
        ",": {"tiles": [{"sheet": "floors", "index": i} for i in floor_at["dirt"]]},
        "_": {"tiles": [{"sheet": "floors", "index": i} for i in floor_at["stone"]]},
        "#": {"tiles": [{"sheet": "floors", "index": floor_at["stone"][0]}],
              "block": [{"sheet": "blocks", "index": i} for i in range(0, 4)],
              "half": [{"sheet": "blocks", "index": i} for i in range(4, 8)]},
        "^": {"tiles": [{"sheet": "floors", "index": floor_at["dirt"][0]}],
              "block": [{"sheet": "blocks", "index": i} for i in range(8, 12)],
              "half": [{"sheet": "blocks", "index": i} for i in range(12, 16)]},
        "T": {"base": ".", "over": [{"sheet": "sprites", "index": sprite_at[f"tree{i}"], "weight": w, "scale": 1.5} for i, w in [(0, 4), (1, 3), (2, 1), (3, 2)]]},
        "~": {"tiles": [{"sheet": "floors", "index": i} for i in floor_at["water"]]},
        "+": {"base": "_", "over": [{"sheet": "sprites", "index": sprite_at["door"]}]},
        "c": {"tiles": [{"sheet": "floors", "index": i} for i in floor_at["cave"]]},
        "*": {"base": "_", "effect": "glow"},
        " ": {"effect": "dark"},
    },
    "looks": {name: {"sheet": "sprites", "index": sprite_at[name]} for name in looks},
    # The 3D map: each kind of ground's top, the sides of what stands up and how tall
    # (in squares), and a door's face. Trees and the like come from "over" above.
    "solid": {
        ".": {"top": solid_at["grass"]},
        ",": {"top": solid_at["dirt"]},
        "_": {"top": solid_at["stone"]},
        "#": {"top": solid_at["brick"], "side": solid_at["brick"], "height": 1.1},
        "^": {"top": solid_at["rock"], "side": solid_at["rock"], "height": 0.7},
        "T": {"top": solid_at["grass"]},
        "~": {"top": solid_at["water"]},
        "+": {"top": solid_at["stone"], "door": solid_at["door"]},
        "c": {"top": solid_at["cave"]},
        "*": {"top": solid_at["stone"]},
        " ": {},
    },
}
json.dump(manifest, open(f"{OUT}/manifest.json", "w"), indent=1)
# Looks without art here (sci-fi and modern ones) borrow the nearest that has some.
subprocess.run([sys.executable, f"{REPO}/web/scripts/add-look-fallbacks.py", f"{OUT}/manifest.json"], cwd=REPO, check=True)
# Its twin with 3D models (kaykit-kenney or kenney-scifi) borrows its sheets.
subprocess.run([sys.executable, f"{REPO}/web/scripts/add-model-tilesets.py"], cwd=REPO, check=True)
print("sprites:", len(sprite_list), "floors:", len(floor_list), "blocks:", len(block_list), "solid:", len(solid_list))
shutil.rmtree(WORK)
