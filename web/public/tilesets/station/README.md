# Station (sci-fi and modern)

A top-down tileset for sci-fi and present-day games, which the 3D map builds from
too (`solid` in `manifest.json`). Steel walls, deck plate, modern people, armoured
troopers, aliens, robots, computers, and guns and gear. The prompts for space stations, colony ships, cities and
the present day start with it.

Two sheets of 32×32 cells with a 2-pixel gap:

- `ground.png`: wall panels, deck plate, stone, grass and sand from the Top Down
  Dungeon Pack, halved from 64×64; water and a hatch (stairs down) from
  stone-soup-iso; and a door made from ansimuz's elevator.
- `sprites.png`: every look. People, the mech, the computer and the cryo pod are two
  cells high (`top` in the manifest is the cell above). The 13 modern people are
  Chasersgaming's, at 40%; the aliens, robots, space marine, detective and
  computers are ansimuz's, scaled to fit. The trooper is Master484's, and the brute
  and tentacled aliens Reemax's, two cells high. Guns, armour, grenades, ammo,
  stimpacks and tools are knekko's; long ones are turned corner to corner so they
  don't shrink to a line. Looks they don't draw (dragons, swords,
  altars) and the trees are copied from stone-soup-iso, so the station can still
  show anything the DM picks.

Everything is CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/), so credit
isn't required, but it's given here anyway.

- Top Down Dungeon Pack by Screaming Brain Studios
  (https://opengameart.org/content/top-down-dungeon-pack), CC0.
- Sideview Sci-Fi - Patreon Collection by ansimuz (Luis Zuno)
  (https://opengameart.org/node/97292), public domain / CC0.
- NPC Characters (20) by Chasersgaming
  (https://opengameart.org/content/npc-characters-20), CC0.
- Futuristic Guns, Weapons and Items by knekko
  (https://opengameart.org/content/futuristic-guns-weapons-and-items), CC0.
- Space Soldier by Master484 (https://opengameart.org/content/space-soldier-m484-games),
  public domain.
- Two alien races by Reemax, from surt's CC0 scraps
  (https://opengameart.org/content/two-alien-races), CC0.
- Dungeon Crawl Stone Soup tiles, by way of stone-soup-iso (see its README), CC0.

`web/scripts/build-station.py` builds the sheets and the manifest:
`python3 web/scripts/build-station.py . <folder with the downloads>` (the script
says which). It needs
stone-soup-iso built first. To change a look, change it there, run it again, and
check the sheet by eye.
