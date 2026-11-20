# 3D map models

The models the map is built from, and the kits that say which model draws each
kind of ground and each look: `fantasy.json`, `modern.json` (sci-fi) and
`present.json` (the present day). Each is a tileset, made by
`web/scripts/add-model-tilesets.py`, and every game is drawn with one, by its
story. Anything a kit leaves out is drawn from the pictures of the tileset it
borrows.

The GLB files are built by `web/scripts/build-models.mjs`, and the kits by
`web/scripts/build-model-kits.py`, from these packs, all released under CC0
(public domain):

- KayKit, by Kay Lousberg (https://kaylousberg.com), from
  https://github.com/KayKit-Game-Assets: Dungeon Remastered, Character Pack:
  Adventurers, Character Pack: Skeletons, Halloween Bits, Furniture Bits,
  Restaurant Bits, City Builder Bits, Space Base Bits and the Medieval Hexagon
  Pack.
- Kenney (https://kenney.nl/assets): Nature Kit, Graveyard Kit, Mini Dungeon, Mini
  Characters, Survival Kit, Space Station Kit, Space Kit, Castle Kit, Fantasy Town
  Kit, Pirate Kit, Holiday Kit, Platformer Kit, Car Kit, City Kit (Suburban,
  Commercial, Industrial and Roads), Food Kit, Furniture Kit, Mini Market and
  Watercraft Kit.
- Quaternius (https://quaternius.com), from https://opengameart.org: Cute
  Animated Monsters, the Animated Monster Pack, Animal Pack Vol. 2, the Animated
  Mech Pack, the Medieval Weapons Pack, the Ultimate Gun Pack and the Ultimate RPG
  Items Pack (the `q-` models).

To rebuild them, download the packs into one folder (KayKit's as their GitHub
repositories, Kenney's zips unpacked into folders of the zip's name) and run, from
`web/`:

    node scripts/convert-fbx.mjs <that folder>     # Quaternius's FBX zips, unpacked
    node scripts/build-models.mjs <that folder>
    python3 scripts/build-model-kits.py
    python3 scripts/add-model-tilesets.py
