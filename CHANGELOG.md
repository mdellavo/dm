# Changelog

Notable changes by date. Add an entry under the date when you make a notable change.

## 2026-12-28

- Upgraded the Web Push crypto (p256 0.14, aes-gcm 0.11, hkdf 0.13, sha2 0.11), clearing the crypto-bigint advisory; the RFC 8291 test vector still passes byte for byte
- Upgraded threatflux-anthropic-sdk to 0.6.1, which drops the unmaintained chrono, and the release build's Rust to 1.99, which it needs
- Upgraded the frontend to Vite 8, @sveltejs/vite-plugin-svelte 7, Svelte 5.63 and three.js 0.188, which needs Node 20.19 or later
- Migrated the Svelte components off the deprecated `class:` directives and `{@const}` tags

## 2026-12-26

- Trimmed the README, linked the live game, and replaced the milestone table with a short roadmap
- Moved the API and event reference to docs/api.md, adding the journal, spectator and admin routes and the newer event kinds
- Fixed the README's Configuration table, which a paragraph had split in two
- Updated AGENTS.md with how to run the app, which docs track the code, and which secrets never to commit
- Added .DS_Store and .env files to .gitignore
- Licensed the project under the GNU General Public License v3.0 or later
- Added CI that runs the Rust tests, clippy and the frontend's check and build on pushes to main and on pull requests
- Added Dependabot for weekly Cargo, npm and GitHub Actions updates
- Fixed the high-severity sharp advisories by upgrading gltf-transform to 4.5.1, and declared sharp, which convert-fbx.mjs imports directly
- Upgraded the AWS SDK, rusqlite and other Rust dependencies to fix security advisories

## 2026-11-23

- Added click-to-move: picking a square shows where your character can reach this round and offers the move
- Added the party's journal tab, listing the areas, people, places and things the party has seen
- Added an ending page for finished games, with the party, the final map, highlights and the whole story, shareable through the spectator link
- Brought the wider Phish universe into the Gamehendge story, with more characters as detours on the road

## 2026-11-21

- Added a turn order for fights, set by the DM with set_initiative and shown in a bar over the map
- Added checks on each round for common DM mistakes, per-round numbers in round_stats, and dm eval, which plays scripted games with the real DM and reports the checks
- Made rounds cheaper with more prompt caching, smaller update_state replies and an optional quiet_model for rounds that aren't openings or fights
- Added admin powers to play a waiting round, set budgets, fix a game's world, undo rounds, announce, change limits while the server runs, see server status and recent errors, sign players out, and keep an audit log of admin changes
- Coloured names in the story by kind, gave the story a look for each world and tone, and made the 3D map brighter, with blooms, colour grades, lights, portraits and effects for blows, misses, money and spells
- Allowed maps up to 50 by 50, and got the DM to give every person and creature a look

## 2026-11-20

- Added admin API tokens and dm-mcp, an MCP server for running an instance from Claude through the admin API
- Drew thirty more looks with 3D models, including monsters, weapons and armour, so fewer fall back to flat pictures
- Added The Door in the Wall, a Gamehendge story for Colonel Forbin

## 2026-11-16

- Added admin screens for each game and player, watching any game, ending games, removing players and turning accounts off or on
- Banned removed players from rejoining a game, with a way for admins to let them back in
- Showed each game's DM log in admin, with the whole log as an NDJSON download
- Added a profile card in the top bar and a players browser for admins
- Gave the DM each library story's secrets and a private notebook, added six stories and new prompt front matter, and made the library searchable
- Changed a picked action to be sent at once, and replaced the Kokoro voices with the device's own voices, cast per character

## 2026-11-15

- Added battle music, ambience, sounds on the map, speech bubbles and melee blows, and a shorter round timer in fights
- Added new kinds of ground, scattered scenery, props and set pieces, weather on the 3D map, and bigger maps
- Moved the game's premise, quest and tools into a Game tab so the map gets the full height
- Added on-screen arrows for moving the map on phones
- Added reading rounds aloud with the Kokoro voice model

## 2026-11-14

- Drew every game in 3D from KayKit and Kenney models, with the tileset picked from the game's story, and removed the 2D renderer
- Added arrows, shots and spells flying across the map, sent only between things players can see
- Gave the map most of the window, with the story, party and chat in a sidebar
- Added panning the map with the arrow keys

## 2026-11-13

- Added a 3D map that turns, tilts, zooms and pans, and made it the default
- Added the Station tileset for sci-fi and modern games, with new looks for people, aliens, troopers and modern gear
- Added genres to the library and 26 new prompts, including ten about alien invasions and the unexplained
- Fixed races between loading a game and its events, and showed a finished round without a blink
- Explained why a game is paused, and retried paused games once the reason has passed
- Fixed stale tileset caching, the tileset picker widening the page, and trees and walls hiding things behind them

## 2026-11-12

- Added an isometric map with Stone Soup tiles, made the default for new games
- Lit the map with a light map, and showed each round's hits, heals and level-ups on it
- Added weather the DM can set
- Added an admin panel of players, games and spend, for addresses in DM_ADMINS_FILE

## 2026-11-11

- Added fog of war: players see only what their characters can see, and the server sends nothing hidden
- Streamed rounds as the DM writes them, with dice tumbling as they're rolled
- Gave every character a full sheet (class, level, armour, abilities, conditions, talents, equipped items), kept by the DM through checked changes
- Added music for each game's tone and sound effects for what happens
- Added a command palette of ready-made actions, including next moves the DM suggests
- Added DM_EFFORT to set how hard the DM thinks, set to low on the deployed server

## 2026-11-10

- Added signing in with Google, run on the server
- Added Web Push notifications when a round is played
- Added spectator links for watching a game without signing in
- Made the game playable on a phone, with a bottom bar of views, pinch to zoom and phone features like buzzing and installing
- Showed every roll as dice in the story, and descriptions of what's on the map and in packs on hover or tap
- Fixed deploy.sh so Ctrl-C stops the build, and only one deploy runs at a time

## 2026-11-09

- Forked the dm engine from matrix-llm-bot into a Cargo workspace with dm-engine, dm-claude and dm-cli
- Added dm-server with email sign-in, games, invites, the round scheduler and numbered events over SSE with long polling
- Added the Svelte web frontend, the WebGL2 map from tileset manifests, party chat, join requests, email invites and a prompt library
- Added deployment to EC2 with Terraform, email through SES, rate limits, per-game and per-owner budgets, a single-binary release and safe restarts
- Fixed rounds to stop at end_round, and read the API key from DM_ANTHROPIC_API_KEY first
- Added AGENTS.md and dev.sh, and rewrote the README
