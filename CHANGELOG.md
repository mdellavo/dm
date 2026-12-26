# Changelog

Changes by date, generated from the git history by `scripts/changelog.sh`.

## 2026-12-26

- Generate CHANGELOG.md from git history, and keep it current on push (4f4e81f)
- Trim the README, move the API reference to docs/api.md, and refresh AGENTS.md (bade9a4)

## 2026-11-23

- Click-to-move, the party's journal, and a page for how a game ended (f11eca2)
- Bring the wider Phish universe into the Gamehendge story (ede20c8)

## 2026-11-21

- Fight turn order, loot moments, round checks, cheaper rounds and admin repairs (e3086bf)
- Colour the story: names by kind, a look for each world and tone, item icons (4abec4a)
- Make the map brighter, more colourful and livelier (6896b78)
- Get the DM to give people and creatures a look (35b8d2f)
- Allow maps up to 50 by 50 (8e71234)
- Change limits live, see server status and errors, audit admin actions, sign players out (2fc9884)

## 2026-11-20

- Run an instance from Claude: admin API tokens and the dm-mcp server (6ae3995)
- Draw more of the map with 3D models instead of pictures (95977bc)
- Add The Door in the Wall, a Gamehendge story for Colonel Forbin (df09455)

## 2026-11-16

- Send a picked action at once instead of filling the action box (61a0454)
- Show each game's DM log in admin, and a player's bans (7317f43)
- Ban removed players from rejoining the game (20ba6eb)
- Add admin game and player screens, watching any game, and moderation (6b3f516)
- Add a profile card and a players browser for admins (2d6779d)
- Give the DM each story's secrets, a private notebook, and a better library (d310e86)
- Read aloud with the device's own voices, cast per character (101ba12)
- Fix static in the natural voices (17c73b9)

## 2026-11-15

- Read the story aloud in natural voices with Kokoro (f62644a)
- Add on-screen arrows for moving the map (23cc317)
- Move the game's premise, quest and tools into a Game tab (c75d9db)
- Keep the game header to one line on phones (47905b4)
- Add battle music, ambience, map sounds, speech and acting from the map (22f8c54)
- Richer maps: new ground, scenery, props, weather and bigger maps (8c6cca6)

## 2026-11-14

- Draw arrows, shots and spells flying across the map (c66f5c0)
- Pan the map with the arrow keys (3469819)
- Give the map most of the window, with the story, party and chat in a sidebar (8ec38ae)
- Draw every game in 3D from models, chosen by its story, with every pack (e295ec8)
- Build the 3D map from KayKit and Kenney models (0e0d823)

## 2026-11-13

- Add ten prompts about alien invasions, UFOs and the unexplained (893165f)
- Give the station troopers, more aliens, and modern weapons and gear (32e138b)
- Add a Station tileset for sci-fi and modern games, and looks to match (354bb2a)
- Show the map in 3D by default (a70dd8d)
- Hold the map back until the DM's opening is played (f76f53d)
- Add a 3D map that turns, tilts, zooms and pans (73fb64e)
- Fold finished games away on the home page (e524258)
- Stop the tileset picker widening the page (10803ab)
- Add sixteen prompts, and let the library be picked from by genre (4140a27)
- Fade trees and walls in front of items and places too (bd18467)
- Fade trees and walls that stand in front of a creature (8dcb45d)
- Always ask the server for the tileset list and manifests (44b2996)
- Show a finished round at once, without a blink (19efdf1)
- Close two races between loading a game and its events (24f839d)
- Check tilesets on every load instead of caching them for a day (de85be9)
- Say why a game is paused, and play its round once the pause has passed (9ad66c1)

## 2026-11-12

- Draw the map isometrically, with Stone Soup tiles (14eb844)
- Light the map, and show what each round did on it (47a29c8)
- Add an admin panel of players, games and spend (6d0a8a1)

## 2026-11-11

- Let the DM's effort be set, and default it to low on the server (4a867a8)
- Tell the DM what the party can see, without the fog's bits (0cc3f9a)
- Hide what the party can't see behind fog of war (fca17c5)
- Play music for each game's tone, and sound effects for what happens (5558016)
- Give every character a full sheet, kept by the DM (d568cae)
- Stream rounds as the DM writes them (a68b47a)
- Offer a command palette of actions for the round (ccd107e)

## 2026-11-10

- Let people watch a game through a spectator link (cac7200)
- Keep the latest round close: a fixed game screen, folded rounds, a quiet header (48ce619)
- Describe what's on the map and in packs, shown on hover or tap (f33c9f1)
- Notify players on their devices when a round is played (fdb993d)
- Pinch to zoom and pan the map (c2eca66)
- Make the game playable on a phone, and use what phones can do (10e68c7)
- deploy.sh: stop the build on Ctrl-C, and run one deploy at a time (8e33b70)
- Show every roll as dice in the story, and plan milestones 9 to 14 (d1b2eba)
- Sign in with Google (0579f26)

## 2026-11-09

- Deploy into an existing VPC and zone, and document logs and the SES sandbox (e6f1d74)
- Revalidate embedded files with ETags, and cache tilesets for a day (eb7eba1)
- README: link milestone 8's commit (11d7701)
- Finish milestone 8: rate limits, budgets, a single-binary release, safe restarts (331d3ea)
- Deploy to EC2 with Terraform, and send email through SES (534fd48)
- Give running the dev servers its own README section (544f9bf)
- Rewrite the README around the milestones, and add AGENTS.md and dev.sh (46d76bf)
- Add a prompt library and two more tilesets, with switching (dde4c48)
- Add party chat and show who's here (e8528e5)
- Let people ask to join, any member let them in, and invite by email (a4e9b31)
- Draw the map with WebGL2, from tileset manifests (b35a7d3)
- Add the web frontend (9176960)
- Add dm-server: email sign-in, games, rounds, and SSE (9f7362c)
- Read the API key from DM_ANTHROPIC_API_KEY first (5a0d16b)
- Stop each round at end_round, and keep damage true to the dice (a8391d9)
- Fork the dm engine from matrix-llm-bot into a workspace (8fb984c)
