# Stone Soup (isometric)

The map's default tileset. It draws squares as diamonds, with walls, trees and
creatures standing up on them (`"projection": "iso"` in `manifest.json`).

Four sheets, each with its own tile size and a 2-pixel gap between tiles:

- `floors.png`: 64×32 ground diamonds (grass, dirt, stone, water, stairs for cave
  mouths), cut from Isometric Stone Soup.
- `blocks.png`: 64×64 blocks for walls and rock, a full-height and a half-height
  version of each, from Isometric Stone Soup. The half-height ones are drawn where a
  full block would hide the ground behind it.
- `solid.png`: 32×32 flat textures for the 3D map (the `solid` section of the
  manifest): grass, path, limestone, water and stairs for floors, and gray brick,
  rock and a door for what stands up. All Dungeon Crawl tiles; the path is
  brightened.
- `sprites.png`: 32×32 creatures, people, items, places, trees and the door. Most are
  Dungeon Crawl Stone Soup tiles as they are. The six player looks and the
  townsfolk are put together from its layered player parts (body, armour, hair,
  weapon). The trees are its autumn trees turned green.

Everything is CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/), so credit
isn't required, but it's given here anyway.

- Isometric Stone Soup by Screaming Brain Studios
  (https://opengameart.org/content/isometric-stone-soup), CC0.
- Dungeon Crawl Stone Soup tiles, by the Dungeon Crawl artists
  (https://opengameart.org/content/dungeon-crawl-32x32-tiles), CC0.
- The anvil, sign, table, gravestone and bookshelf are from Kenney's Roguelike pack, and
  the bomb and bucket from Kenney's Tiny Town, all doubled to 32×32 (see
  `../kenney-roguelike` and `../kenney-tiny`), CC0. Dungeon Crawl doesn't draw them.

`web/scripts/build-stone-soup-iso.py` builds the sheets and the manifest from the
downloaded packs: `python3 web/scripts/build-stone-soup-iso.py . <folder with the
unzipped packs>`. It names each tile by file, so to change a look, change its file
there and run it again, then check the sheet by eye.
