# 3D map models

The models the 3D map is built from, and the two kits that say which model draws
each kind of ground and each look: `fantasy.json` (for Stone Soup) and
`modern.json` (for Station). Anything a kit leaves out is drawn from the tileset's
pictures.

The GLB files are built by `web/scripts/build-models.mjs` from these packs, all
released under CC0 (public domain):

- KayKit, by Kay Lousberg (https://kaylousberg.com), from
  https://github.com/KayKit-Game-Assets: Dungeon Remastered, Character Pack:
  Adventurers, Character Pack: Skeletons, Halloween Bits and Furniture Bits.
- Kenney (https://kenney.nl/assets): Nature Kit, Graveyard Kit, Mini Dungeon,
  Mini Characters, Survival Kit, Space Station Kit and Space Kit.

To rebuild them, download the packs into one folder (KayKit's as their GitHub
repositories, Kenney's zips unpacked into folders of the zip's name) and run, from
`web/`:

    node scripts/build-models.mjs <that folder>
